//! Screens. Every screen offers several layouts, from the richest to the most
//! compact, and shows the first one that fits the window.

use jiff::SignedDuration;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

use super::format::{self, compact, date, milestone, short};
use super::style::*;
use super::tile::*;
use super::widgets::Filter;
use super::{Model, Screen};
use crate::achievements::{self, ALL, Achievement};
use crate::art::{self, Rgb, Sprite};
use crate::store::{Event, EventKind, Habit, HabitState};

/// Below this size nothing useful fits, so the app asks for a larger window.
pub const MIN_W: usize = 34;
pub const MIN_H: usize = 10;
/// Pages stop growing here and are centered in larger windows.
const MAX_PAGE_W: usize = 144;
const MAX_PAGE_H: usize = 44;
/// Shorter windows drop outer spacing and informational lines.
const TIGHT_H: usize = 18;

type Keys = Vec<(&'static str, &'static str)>;

const GALLERY_KEYS: [(&str, &str); 3] = [("←↑↓→", "browse"), ("esc", "back"), ("q", "quit")];
const GALLERY_CARD_W: usize = 26;

/// Renders pixel art with half blocks: each cell shows two pixels, the upper
/// one as the foreground of "▀" and the lower one as the background.
fn sprite(s: &Sprite, pal: impl Fn(u8) -> Option<Rgb>) -> Tile {
    let color = |(r, g, b)| Color::Rgb(r, g, b);
    let rows = s.chunks(2).map(|pair| {
        let cells = pair[0].iter().enumerate().map(|(x, top)| {
            let bottom = pair.get(1).and_then(|r| pal(r[x]));
            match (pal(*top), bottom) {
                (Some(t), Some(b)) => span("▀", Style::new().fg(color(t)).bg(color(b))),
                (Some(t), None) => span("▀", Style::new().fg(color(t))),
                (None, Some(b)) => span("▄", Style::new().fg(color(b))),
                (None, None) => Span::raw(" "),
            }
        });
        Line::from(cells.collect::<Vec<_>>())
    });
    Tile(rows.collect())
}

/// Ray with the name underneath.
fn owl(s: &Sprite) -> Tile {
    stack(Align::Center, [sprite(s, art::owl_palette), text(art::NAME, OWL)])
}

/// Puts Ray to the right of content.
fn beside_owl(content: Tile, s: &Sprite) -> Tile {
    row(Align::Center, [content, text("    ", TEXT), owl(s)])
}

fn medal(badge: usize, frame: usize, got: bool) -> Tile {
    let metal = rgb(tier(badge, frame));
    sprite(&art::medal(), |c| if got { art::medal_color(c, metal) } else { art::locked_medal_palette(c) })
}

fn star(badge: usize, frame: usize, got: bool) -> Span<'static> {
    if got { span("★", bold(tier(badge, frame))) } else { span("☆", MUTED) }
}

/// Key help, continuing on new lines instead of being cut.
fn help(keys: &[(&'static str, &'static str)], w: usize) -> Tile {
    let mut lines: Vec<Line<'static>> = vec![];
    for (key, what) in keys {
        let item = [span(*key, ACCENT), span(format!(" {what}"), MUTED)];
        let item_w: usize = item.iter().map(Span::width).sum();
        match lines.last_mut() {
            Some(l) if l.width() + 5 + item_w <= w => {
                l.spans.push(span("  •  ", FAINT));
                l.spans.extend(item);
            }
            _ => lines.push(Line::from(item.to_vec())),
        }
    }
    Tile(lines)
}

fn buttons(yes: &str, no: &str, on_yes: bool, danger: bool) -> Tile {
    let (y, n) = match (on_yes, danger) {
        (true, true) => (BUTTON_DANGER, BUTTON),
        (true, false) => (BUTTON_ON, BUTTON),
        (false, _) => (BUTTON, BUTTON_ON),
    };
    line([pill(yes, y, 3), Span::raw("  "), pill(no, n, 3)])
}

fn title(s: impl AsRef<str>) -> Tile {
    text(s, TITLE)
}

/// Wraps to `w` and centers every line.
fn centered(t: Tile, w: usize) -> Tile {
    if t.width() <= w { t } else { t.sized(w, Align::Center) }
}

/// One way to arrange the dashboard.
#[derive(Clone, Copy)]
struct DashLayout {
    /// Digit size.
    scale: usize,
    /// Ray's card on the right.
    owl: bool,
    /// Timer and next badge side by side.
    side: bool,
    /// 0 no spacers, 1 around the cards, 2 also inside the timer.
    air: u8,
}

const fn dash(scale: usize, owl: bool, side: bool, air: u8) -> DashLayout {
    DashLayout { scale, owl, side, air }
}

/// From the richest to the most compact.
const DASH_LAYOUTS: [DashLayout; 15] = [
    dash(2, true, false, 2),
    dash(2, true, false, 1),
    dash(2, true, false, 0),
    dash(1, true, false, 2),
    dash(1, true, false, 1),
    dash(1, true, false, 0),
    dash(2, false, false, 2),
    dash(2, false, false, 1),
    dash(1, false, false, 2),
    dash(1, false, false, 1),
    dash(2, false, true, 1),
    dash(1, false, true, 1),
    dash(1, false, false, 0),
    dash(2, false, true, 0),
    dash(1, false, true, 0),
];

fn card_cols(w: usize) -> usize {
    (w / (GALLERY_CARD_W + 1)).clamp(1, 4)
}

/// The height of the badge grid with its title and detail text.
fn grid_height(w: usize) -> usize {
    // In narrow windows both detail lines may wrap.
    let detail = if w < 56 { 4 } else { 2 };
    ALL.len().div_ceil(card_cols(w)) * 4 + 3 + detail
}

impl Model {
    pub(super) fn view(&self) -> Tile {
        if let Some(h) = self.finale {
            return match self.view_finale(h) {
                Some(v) => v.place(self.w, self.h),
                None => self.too_small("Your final message is here. Enlarge the window to read it."),
            };
        }
        if self.w < MIN_W || self.h < MIN_H {
            return self.too_small(&format!("Window too small. Need at least {MIN_W}×{MIN_H}."));
        }
        if self.overlays_allowed()
            && let Some((h, badge)) = self.popup()
        {
            return self.view_popup(h, badge).place(self.w, self.h);
        }
        let no_footer = |_, _| Tile::default();
        match self.screen {
            Screen::Sync => {
                let mut keys = vec![("q", "quit")];
                if !self.syncing {
                    keys.insert(0, ("r", "retry now"));
                }
                self.page(|w, h| self.view_sync(w, h), no_footer, &keys)
            }
            Screen::Zones => self.page(|w, h| self.view_zones(w, h), no_footer, &self.zone_keys()),
            Screen::ZoneInput => {
                let keys = [("enter", "save"), ("esc", "back")];
                self.page(|w, h| self.view_zone_input(w, h), no_footer, &keys)
            }
            Screen::Habits => {
                self.page(|w, h| self.habit_grid(w, h).0, no_footer, &self.habit_keys())
            }
            Screen::ConfirmStart | Screen::ConfirmRelapse => {
                let keys = [("←/→", "choose"), ("enter", "confirm"), ("y/n", "yes/no"), ("esc", "cancel")];
                self.page(|w, h| self.view_confirm(w, h), no_footer, &keys)
            }
            Screen::Dashboard => {
                let log = |w, h| self.view_log(w, h);
                match self.habit(self.active) {
                    Some(hs) => {
                        let keys =
                            [("tab", "habit"), ("a", "badges"), ("t", "time zone"), ("r", "relapsed"), ("q", "quit")];
                        self.page(|w, h| self.view_dash(hs, w, h), log, &keys)
                    }
                    None => {
                        let keys = [("tab", "habit"), ("enter", "start"), ("t", "time zone"), ("q", "quit")];
                        self.page(|w, h| self.view_idle(w, h), log, &keys)
                    }
                }
            }
            Screen::Gallery => self.page(|w, h| self.view_gallery(w, h), no_footer, &GALLERY_KEYS),
        }
    }

    // ---------- page frame ----------

    fn too_small(&self, s: &str) -> Tile {
        text(s, WARN).wrap(self.w.max(1)).place(self.w, self.h)
    }

    fn tight(&self) -> bool {
        self.h < TIGHT_H
    }

    fn side_pad(&self) -> usize {
        if self.w < 50 { 1 } else { 2 }
    }

    /// The width available to everything on a page.
    fn page_w(&self) -> usize {
        self.w.min(MAX_PAGE_W).saturating_sub(2 * self.side_pad())
    }

    /// What surrounds the body: header with status, and help.
    fn page_parts(&self, keys: &[(&'static str, &'static str)]) -> (Tile, Tile) {
        let w = self.page_w();
        let mut head = vec![self.view_header(w)];
        head.extend(self.status_lines().into_iter().map(|t| {
            if self.tight() { t.clip(w, 1) } else { t.wrap(w) }
        }));
        let mut foot = vec![help(keys, w)];
        if !self.tight() {
            head.insert(0, blank());
            head.push(blank());
            foot.insert(0, blank());
        }
        (column(head), column(foot))
    }

    /// The room a page leaves for its body.
    fn body_size(&self, keys: &[(&'static str, &'static str)]) -> (usize, usize) {
        let (top, bottom) = self.page_parts(keys);
        let h = self.h.min(MAX_PAGE_H).saturating_sub(top.height() + bottom.height());
        (self.page_w(), h.max(1))
    }

    /// Frames a screen: header, status lines, body and key help. The body is
    /// told how much room it has; the footer gets the rows left under the help.
    fn page(
        &self,
        body: impl Fn(usize, usize) -> Tile,
        footer: impl Fn(usize, usize) -> Tile,
        keys: &[(&'static str, &'static str)],
    ) -> Tile {
        let (top, bottom) = self.page_parts(keys);
        let (w, h) = self.body_size(keys);
        let mut out = column([top, body(w, h).clip(w, h), bottom]);
        let room = self.h.min(MAX_PAGE_H).saturating_sub(out.height() + 1);
        if room > 0 {
            let foot = footer(w, room).clip(w, room);
            if foot.height() > 0 {
                out = column([out, blank(), foot]);
            }
        }
        let mut out = out.indent(self.side_pad());
        if self.w > MAX_PAGE_W || self.h > MAX_PAGE_H {
            // A frame of constant size keeps content still when screens change.
            out.0.resize(self.h.min(MAX_PAGE_H), Line::default());
            return out.sized(self.w.min(MAX_PAGE_W), Align::Start).place(self.w, self.h);
        }
        out.0.resize(self.h, Line::default());
        out
    }

    fn view_header(&self, w: usize) -> Tile {
        let (dot, status) = if !self.synced {
            (span("● ", WARN), "syncing time")
        } else if self.offline {
            (span("● ", BAD), "offline")
        } else {
            (span("● ", GOOD), if self.exchanged() { "synced" } else { "network time" })
        };
        let zone = if self.tz_name.is_empty() { "UTC" } else { &self.tz_name };
        let utc = jiff::tz::TimeZone::UTC;
        let tz = if self.tz_name.is_empty() { &utc } else { &self.tz };
        let at = |layout| span(date(self.now, tz, layout), TEXT);
        let (full, clock) = (at("%a %b %d  %H:%M:%S"), at("%H:%M:%S"));

        let logo = || pill("LAST DOSE", LOGO, 1);
        let named = || vec![logo(), span("  freedom counter", MUTED)];
        let status = || span(status, MUTED);
        let zone = || span(zone.to_string(), MUTED);
        let sep = || span("  ·  ", MUTED);
        let long = || vec![dot.clone(), status(), sep(), zone(), sep(), full.clone()];

        // From the richest header to the most compact one that fits the width.
        let variants: Vec<(Vec<Span>, Vec<Span>)> = if self.synced {
            vec![
                (named(), long()),
                (vec![logo()], long()),
                (vec![logo()], vec![dot.clone(), zone(), sep(), clock.clone()]),
                (vec![logo()], vec![dot.clone(), clock]),
            ]
        } else {
            vec![(named(), vec![dot.clone(), status()]), (vec![logo()], vec![dot.clone(), status()])]
        };
        first_fit(
            w,
            1,
            variants.into_iter().map(|(left, right)| {
                let used: usize = left.iter().chain(&right).map(Span::width).sum();
                let gap = " ".repeat(w.saturating_sub(used).max(2));
                Tile(vec![Line::from([left, vec![gap.into()], right].concat())])
            }),
        )
    }

    /// Whether the last exchange with the sync server worked.
    fn exchanged(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.known.is_some() && r.err.is_empty())
    }

    fn status_lines(&self) -> Vec<Tile> {
        let mut out = vec![];
        if let Some(offset) = self.clock.offset().map(|o| o.abs())
            && offset.as_secs() >= 60
            && !self.tight()
        {
            let s = format!(
                "System clock is off by {}. Ignored: LastDose runs on network time.",
                short(offset)
            );
            out.push(text(s, MUTED));
        }
        if self.offline {
            let s = "Time servers unreachable. Counting on the internal clock until they are back.";
            out.push(text(s, WARN));
        }
        if let Some(r) = self.remote.as_ref().filter(|r| !r.err.is_empty() && !self.offline) {
            let s = format!("Sync: {}. Changes stay here and will be sent later.", r.err);
            out.push(text(s, WARN));
        }
        for (what, err) in [
            ("", &self.warn),
            ("Could not save: ", &self.save_err),
            ("Could not write the event log: ", &self.log_err),
        ] {
            if !err.is_empty() {
                out.push(text(format!("! {what}{err}"), BAD));
            }
        }
        out
    }

    // ---------- network sync ----------

    fn view_sync(&self, w: usize, h: usize) -> Tile {
        const SPINNER_FRAMES: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
        let brief = if self.syncing {
            let spin = SPINNER_FRAMES[self.frame % SPINNER_FRAMES.len()];
            column([
                line([span(spin, SPINNER), span(format!(" {} is checking the time…", art::NAME), TITLE)]),
                blank(),
                text("Talking to network time servers.", MUTED),
            ])
        } else {
            let wait = self.retry_at.saturating_duration_since(std::time::Instant::now());
            column([
                text(format!("✗ {} could not reach any time server.", art::NAME), BAD),
                blank(),
                text("Check your internet connection.", TEXT),
                text(format!("Retrying in {}s.", wait.as_secs_f64().round()), MUTED),
            ])
        };
        let why = "LastDose never trusts the computer clock:\ntime comes from NTP servers, so changing\nthe system date cannot fake progress.";
        let full = column([brief.clone(), blank(), text(why, MUTED)]);
        let card = CARD.pad(1, 3).wrap(full.clone());
        let ray = owl(&art::owl(self.frame));
        first_fit(
            w,
            h,
            [row(Align::Center, [ray, text("   ", TEXT), card.clone()]), card, full.wrap(w), brief.wrap(w)],
        )
    }

    // ---------- time zone ----------

    fn zone_keys(&self) -> Keys {
        let mut keys = vec![("↑/↓", "choose"), ("/", "search"), ("enter", "select")];
        if self.back.is_some() || self.zones.filter() != Filter::Off {
            keys.push(("esc", "back"));
        }
        if self.zones.filter() != Filter::Typing {
            keys.push(("q", "quit"));
        }
        keys
    }

    /// The text above the zone list; short windows only keep errors.
    fn zone_intro(&self, w: usize, h: usize) -> Tile {
        let mut parts = vec![];
        if h >= 14 {
            let s = "Time is counted in network time; the zone only changes how dates are shown.";
            parts.push(text(s, MUTED).wrap(w));
        }
        if !self.tz_err.is_empty() {
            parts.push(text(&self.tz_err, BAD).wrap(w));
        }
        if !parts.is_empty() {
            parts.push(blank());
        }
        column(parts)
    }

    pub(super) fn zone_list_height(&self) -> usize {
        let (w, h) = self.body_size(&self.zone_keys());
        h.saturating_sub(self.zone_intro(w, h).height()).max(1)
    }

    fn view_zones(&self, w: usize, h: usize) -> Tile {
        let intro = self.zone_intro(w, h);
        let list = self.zones.view(w, h.saturating_sub(intro.height()).max(1));
        column([intro, list])
    }

    fn view_zone_input(&self, w: usize, h: usize) -> Tile {
        let head = title("Enter an IANA time zone");
        let hint = text(
            format!(
                "For example Europe/Berlin, Asia/Tokyo, America/New_York. Empty = {}",
                self.tz_default
            ),
            MUTED,
        );
        let mut field =
            self.tz_input.view(Span::raw("> "), &self.tz_default, w.saturating_sub(12).min(40));
        if !self.tz_err.is_empty() {
            field = column([field, text(&self.tz_err, BAD).wrap(w - 8)]);
        }
        let all = |w| column([head.clone(), hint.clone().wrap(w), blank(), field.clone()]);
        first_fit(
            w,
            h,
            [CARD.pad(1, 3).wrap(all(w - 8)), all(w), column([head.clone(), field.clone()])],
        )
    }

    // ---------- habit choice & confirmations ----------

    fn habit_keys(&self) -> Keys {
        let mut keys = vec![("←↑↓→", "choose"), ("enter", "select")];
        if self.tracked().next().is_some() {
            keys.push(("esc", "back"));
        }
        keys.extend([("t", "time zone"), ("q", "quit")]);
        keys
    }

    /// The number of card columns on the habit screen as shown now.
    pub(super) fn habit_cols(&self) -> usize {
        let (w, h) = self.body_size(&self.habit_keys());
        self.habit_grid(w, h).1
    }

    /// Renders the habit choice and reports how many columns it has.
    fn habit_grid(&self, w: usize, h: usize) -> (Tile, usize) {
        let status = |hab| match self.habit(hab) {
            Some(hs) => span(format!("clean for {}", compact(hs.elapsed(self.now))), GOOD),
            None => span("not tracked yet", MUTED),
        };
        let name = |i, hab: Habit, other: &str| {
            if i == self.habit_cursor {
                span(format!("› {}", hab.title()), SELECTED)
            } else {
                span(format!("{other}{}", hab.title()), TEXT)
            }
        };

        let mut head = vec![];
        if !self.flash.is_empty() {
            head.push(text(&self.flash, BAD).wrap(w));
            if !self.tight() {
                head.push(blank());
            }
        }
        let head = column(head);
        let h = h.saturating_sub(head.height());
        let question = title("Which habit are you quitting?");
        let ray = art::owl(self.frame);
        for with_owl in [true, false] {
            for cols in (1..=3).rev() {
                for pad_y in [1, 0] {
                    let cards: Vec<Tile> = Habit::ALL
                        .into_iter()
                        .enumerate()
                        .map(|(i, hab)| {
                            let selected = i == self.habit_cursor;
                            let name = name(i, hab, "").patch_style(BOLD);
                            CARD.pad(pad_y, 2)
                                .width(28)
                                .color(if selected { PRIMARY } else { SUBTLE })
                                .wrap(column([line([name]), blank(), line([status(hab)])]))
                        })
                        .collect();
                    let rows = cards.chunks(cols).map(|r| row(Align::Start, r.to_vec()));
                    let mut v = column([question.clone(), blank(), column(rows)]);
                    if with_owl {
                        v = beside_owl(v, &ray);
                    }
                    if v.fits(w, h) {
                        return (column([head, v]), cols);
                    }
                }
            }
        }

        // The plain list scrolls, so it works for any number of habits.
        let lines: Vec<Tile> = Habit::ALL
            .into_iter()
            .enumerate()
            .map(|(i, hab)| line([name(i, hab, "  "), span(" · ", MUTED), status(hab)]).clip(w, 1))
            .collect();
        let shown = window(&lines, self.habit_cursor, h.saturating_sub(1)).to_vec();
        let plain = column([question, column(shown)]);
        (column([head, first_fit(w, h, [beside_owl(plain.clone(), &ray), plain])]), 1)
    }

    fn view_confirm(&self, w: usize, h: usize) -> Tile {
        let danger = self.screen == Screen::ConfirmRelapse;
        let (head, body, brief, yes, no);
        if danger {
            let elapsed = self.habit(self.active).map(|s| s.elapsed(self.now)).unwrap_or_default();
            let (lasted, earned) = (compact(elapsed), self.badges(self.active).0);
            let all = ALL.len();
            head = format!("Relapsed? {}", self.active.title());
            body = column([
                text("This wipes everything for this habit:", TEXT),
                blank(),
                line([span("  • the counter (", TEXT), span(lasted.clone(), ACCENT), span(") goes back to zero", TEXT)]),
                text(format!("  • every badge is taken away ({earned}/{all} earned)"), TEXT),
                blank(),
                text("Only the event log stays. You will have to start again.", TEXT),
            ]);
            brief = format!("Wipes {lasted} and {earned}/{all} badges. Only the log stays.");
            (yes, no) = ("Yes, I relapsed", "No, go back");
        } else {
            let now = date(self.now, &self.tz, format::DATE_TIME_SECONDS);
            head = format!("Start the counter: {}", self.pending.title());
            body = column([
                text("The timer starts this very second:", TEXT),
                line([span(now, ACCENT), Span::raw("  "), span(self.tz_name.clone(), MUTED)]),
                blank(),
                text("Closing the app never stops it: time is\nalways counted from this moment.", TEXT),
            ]);
            brief = "The timer starts now and never stops.".to_string();
            (yes, no) = ("Start", "Cancel");
        }
        let mut choice = buttons(yes, no, self.yes, danger);
        if choice.width() > w.saturating_sub(8) {
            choice = buttons("Yes", "No", self.yes, danger);
        }
        let head = title(head);
        let content = |w: usize| {
            column([head.clone().wrap(w), blank(), body.clone().wrap(w), blank(), choice.clone()])
        };
        let style = CARD.color(if danger { BAD_COLOR } else { ACCENT_COLOR });
        let card = style.pad(1, 3).wrap(content(w - 8));
        let ray = if danger { art::sleeping() } else { art::owl(self.frame) };
        first_fit(
            w,
            h,
            [
                beside_owl(card.clone(), &ray),
                card,
                style.pad(0, 1).wrap(content(w - 4)),
                content(w),
                column([head.clone().wrap(w), text(brief, TEXT).wrap(w), choice.clone()]),
            ],
        )
    }

    // ---------- dashboard ----------

    /// Every habit, or only the active one when they do not fit.
    fn view_tabs(&self, w: usize) -> Tile {
        let tab = |h: Habit, pad| {
            let dot = if self.habit(h).is_some() { "●" } else { "○" };
            let style = if h == self.active { TAB_ON } else { TAB_OFF };
            pill(&format!("{} {dot}", h.title()), style, pad)
        };
        let all = |pad| {
            let mut spans = vec![];
            for h in Habit::ALL {
                spans.extend([tab(h, pad), Span::raw(" ")]);
            }
            spans.pop();
            Tile(vec![Line::from(spans)])
        };
        let nr = Habit::ALL.iter().position(|h| *h == self.active).unwrap_or(0) + 1;
        let active = line([
            Span::raw("‹ "),
            tab(self.active, 2),
            span(format!(" › {nr}/{}", Habit::ALL.len()), MUTED),
        ]);
        first_fit(w, 1, [all(2), all(1), active])
    }

    /// Days, hours, minutes and seconds as big digits.
    fn timer_blocks(&self, d: SignedDuration, scale: usize) -> Tile {
        let (days, h, m, s) = format::split(d);
        let day_label = if days == 1 { "day" } else { "days" };
        // Digits are two and a half rows tall, so the divider ends with a half
        // line. Four-digit days leave less room around it.
        let bar = if scale == 1 && days >= 1000 { "│\n│\n╵" } else { " │ \n │ \n ╵ " };
        let mut parts = vec![];
        for (value, label) in [
            (days.to_string(), day_label),
            (format!("{h:02}"), "hours"),
            (format!("{m:02}"), "minutes"),
            (format!("{s:02}"), "seconds"),
        ] {
            if !parts.is_empty() {
                parts.push(text(bar, MUTED));
            }
            let digits = text(art::big_digits(&value, scale).join("\n"), DIGITS);
            parts.push(stack(Align::Center, [digits, text(label, MUTED)]));
        }
        row(Align::Start, parts)
    }

    fn view_dash(&self, hs: &HabitState, w: usize, h: usize) -> Tile {
        DASH_LAYOUTS
            .iter()
            .map(|l| self.dash_cards(*l, hs, w))
            .find(|v| v.fits(w, h))
            .unwrap_or_else(|| self.dash_plain(hs, w, h))
    }

    fn dash_cards(&self, l: DashLayout, hs: &HabitState, w: usize) -> Tile {
        const OWL_CARD_W: usize = 26;
        const FRAME: usize = 6; // a card's border and padding
        let elapsed = hs.elapsed(self.now);

        let gap = || (l.air == 2).then(blank);
        let since = format!("since {}", date(hs.started_at, &self.tz, format::DATE_TIME));
        let mut timer = vec![text(self.active.free().to_uppercase(), LABEL)];
        timer.extend(gap());
        timer.push(self.timer_blocks(elapsed, l.scale));
        timer.extend(gap());
        timer.push(text(since, MUTED));
        let timer = column(timer);

        let avail = if l.owl { w.saturating_sub(OWL_CARD_W + 1) } else { w };
        let timer_w = timer.width() + FRAME;
        let mut cards = if l.side {
            let next_w = avail.saturating_sub(timer_w + 1).max(44);
            let timer = CARD.width(timer_w).wrap(timer);
            let next = Card { height: timer.height(), ..CARD.width(next_w) }
                .wrap(column(self.next_badge(hs, next_w - FRAME)));
            row(Align::Start, [timer, text(" ", TEXT), next])
        } else {
            let width = timer_w.max(avail);
            let next = column(self.next_badge(hs, width - FRAME));
            column([CARD.width(width).wrap(timer), CARD.width(width).wrap(next)])
        };
        if l.owl {
            let ray = Card { height: cards.height(), center: true, ..CARD.width(OWL_CARD_W) }
                .wrap(owl(&art::owl(self.frame)));
            cards = row(Align::Start, [cards, text(" ", TEXT), ray]);
        }

        let mut parts = vec![self.view_tabs(w), cards, self.badge_line(elapsed, w)];
        if l.air > 0 {
            parts.insert(1, blank());
            parts.insert(3, blank());
        }
        if !self.notice.is_empty() {
            parts.push(text(&self.notice, MUTED).wrap(w));
        }
        column(parts)
    }

    /// The next step in lines at most `w` wide: name, progress and time left.
    fn next_badge(&self, hs: &HabitState, w: usize) -> Vec<Tile> {
        let elapsed = hs.elapsed(self.now);
        let Some(a) = achievements::next(elapsed) else {
            let done = ["Every badge collected. You walked the whole road.", "Every badge collected."];
            return vec![first_fit(w, 1, done.map(|s| text(s, ACCENT)))];
        };
        let progress = achievements::progress(elapsed);
        let at = date(hs.started_at + a.threshold(), &self.tz, format::SHORT_DATE_TIME);
        let named = |label: &str, tail: String| {
            line([
                span(label, LABEL),
                star(a.index, self.frame, true),
                span(format!(" {}", a.name), TITLE),
                span(tail, MUTED),
            ])
        };
        let mut bar = bar(w.saturating_sub(5).max(5), progress);
        bar.push(span(format!(" {:3.0}%", progress * 100.0), TEXT));
        let left = |tail: String| {
            line([span(compact(a.threshold() - elapsed), TEXT), span(format!(" to go{tail}"), MUTED)])
        };
        vec![
            first_fit(
                w,
                1,
                [
                    named("NEXT BADGE  ", format!(" · {}", milestone(a.threshold()))),
                    named("NEXT BADGE  ", String::new()),
                    named("NEXT  ", String::new()),
                ],
            ),
            Tile(vec![Line::from(bar)]),
            first_fit(w, 1, [left(format!(" · unlocks {at}")), left(String::new())]),
        ]
    }

    fn badge_line(&self, elapsed: SignedDuration, w: usize) -> Tile {
        let earned = achievements::unlocked(elapsed);
        let with = |sep: &'static str| {
            let mut spans = vec![span("BADGES ", LABEL), span(format!("{earned}/{}  ", ALL.len()), TEXT)];
            for i in 0..ALL.len() {
                spans.extend([star(i, self.frame, i < earned), Span::raw(sep)]);
            }
            spans.pop();
            Tile(vec![Line::from(spans)])
        };
        first_fit(w, 1, [with(" "), with("")])
    }

    /// The dashboard without cards, for the smallest windows.
    fn dash_plain(&self, hs: &HabitState, w: usize, h: usize) -> Tile {
        let elapsed = hs.elapsed(self.now);
        let next = self.next_badge(hs, w);
        let big = self.timer_blocks(elapsed, 1);
        let digits = if h >= 8 && big.fits(w, h - 8) {
            big
        } else {
            text(format::clock(elapsed), bold(TEAL))
        };
        let timer = column([text(self.active.free().to_uppercase(), LABEL), digits]);
        let (tabs, badges) = (self.view_tabs(w), self.badge_line(elapsed, w));
        let all = column(next.clone());
        first_fit(
            w,
            h,
            [
                column([
                    tabs.clone(),
                    blank(),
                    timer.clone(),
                    blank(),
                    all.clone(),
                    blank(),
                    badges.clone(),
                ]),
                column([tabs.clone(), timer.clone(), all.clone(), badges]),
                column([tabs.clone(), timer.clone(), all]),
                column([tabs, timer, next[0].clone()]),
            ],
        )
    }

    /// The dashboard of a habit that is not tracked yet.
    fn view_idle(&self, w: usize, h: usize) -> Tile {
        let head = title(format!("Not tracking {} yet", self.active.title().to_lowercase()));
        let button = line([pill("Start counter  ⏎", BUTTON_ON, 3)]);
        let content = column([
            head.clone(),
            blank(),
            text("Start the counter whenever you are ready.", TEXT),
            text("Time comes from the network, not from this computer.", MUTED),
            blank(),
            button.clone(),
        ]);
        let card = CARD.pad(1, 3).wrap(content.clone());
        let ray = stack(Align::Center, [owl(&art::sleeping()), text("waiting on the branch", MUTED)]);
        let with = |body: Tile| column([self.view_tabs(w), blank(), body]);
        first_fit(
            w,
            h,
            [
                with(row(Align::Center, [card.clone(), text("    ", TEXT), ray])),
                with(card),
                with(content.wrap(w)),
                column([self.view_tabs(w), head.wrap(w), button]),
            ],
        )
    }

    // ---------- event log ----------

    /// The active habit's events, newest first, in at most `h` rows.
    fn view_log(&self, w: usize, h: usize) -> Tile {
        let events = self.store.log.events(self.active);
        let total = events.len();
        if total == 0 || h < 2 {
            return Tile::default();
        }
        let mut lines = vec![text("LOG", LABEL)];
        for (i, e) in events.into_iter().rev().enumerate() {
            let left = total - i;
            if lines.len() == h - 1 && left > 1 {
                lines.push(text(format!("… {left} earlier"), MUTED));
                break;
            }
            let at = date(e.time, &self.tz, format::DATE_TIME_SECONDS);
            let mut l = vec![span(format!("{at}  "), MUTED)];
            l.extend(self.event_text(e));
            lines.push(Tile(vec![Line::from(l)]).clip(w, 1));
        }
        column(lines)
    }

    fn event_text(&self, e: &Event) -> Vec<Span<'static>> {
        match e.kind {
            EventKind::Start => vec![span("▶ Counter started", GOOD)],
            EventKind::Badge => {
                let known = ALL.iter().find(|a| a.name == e.badge);
                let color = known.map_or(TEXT, |a| Style::new().fg(tier(a.index, self.frame)));
                let goal = known.map(|a| format!(" · {}", milestone(a.threshold())));
                vec![
                    span("★ ", color),
                    span(format!("Badge earned: {}", e.badge), TEXT),
                    span(goal.unwrap_or_default(), MUTED),
                ]
            }
            EventKind::Relapse => vec![span("✗ Relapsed", BAD)],
            EventKind::Reset => vec![
                span("○ Counter reset to zero", WARN),
                span(format!(" · it ran for {}", compact(e.lasted())), MUTED),
            ],
        }
    }

    // ---------- gallery ----------

    /// The number of card columns, or 1 in compact list mode.
    pub(super) fn gallery_cols(&self) -> usize {
        let (w, h) = self.body_size(&GALLERY_KEYS);
        if grid_height(w) > h { 1 } else { card_cols(w) }
    }

    fn view_gallery(&self, w: usize, h: usize) -> Tile {
        let Some(hs) = self.habit(self.active) else { return Tile::default() };
        let elapsed = hs.elapsed(self.now);
        let earned = achievements::unlocked(elapsed);
        let head = line([
            span(format!("Badges · {}", self.active.title()), TITLE),
            span(format!("  {earned} of {} earned", ALL.len()), MUTED),
        ]);
        let status = |a: &Achievement| {
            if a.index < earned {
                let at = date(hs.started_at + a.threshold(), &self.tz, format::DATE);
                span(format!("✓ {at}"), GOOD)
            } else {
                span(format!("in {}", short(a.threshold() - elapsed)), MUTED)
            }
        };
        let current = &ALL[self.gallery_cursor];
        let motto = text(format!("“{}”", current.motto), ITALIC);

        if grid_height(w) > h {
            // Small terminals get one line per badge, scrolled to the selected
            // one when they do not all fit.
            let lines: Vec<Tile> = ALL
                .iter()
                .map(|a| {
                    let selected = a.index == self.gallery_cursor;
                    let style = match selected {
                        true => SELECTED,
                        false if a.index < earned => TEXT,
                        false => MUTED,
                    };
                    let base = vec![
                        span(if selected { "› " } else { "  " }, SELECTED),
                        star(a.index, self.frame, a.index < earned),
                        span(format!(" {:<19}", a.name), style),
                        span(format!("{:<6}", format::short_milestone(a.threshold())), MUTED),
                    ];
                    let full = [base.clone(), vec![status(a)]].concat();
                    first_fit(w, 1, [Tile(vec![Line::from(full)]), Tile(vec![Line::from(base)])])
                })
                .collect();
            let motto = motto.wrap(w);
            let gaps = if motto.height() + lines.len() + 3 > h { 0 } else { 1 };
            let room = h.saturating_sub(1 + motto.height() + 2 * gaps);
            let shown = window(&lines, self.gallery_cursor, room).to_vec();
            let mut parts = vec![head.clip(w, 1), column(shown), motto];
            if gaps > 0 {
                parts.insert(1, blank());
                parts.insert(3, blank());
            }
            return column(parts);
        }

        let cards: Vec<Tile> = ALL
            .iter()
            .map(|a| {
                let got = a.index < earned;
                let mut card = CARD.pad(0, 1).width(GALLERY_CARD_W);
                card.color = if got { tier(a.index, self.frame) } else { SUBTLE };
                if a.index == self.gallery_cursor {
                    (card.border, card.color) = (THICK, PRIMARY);
                }
                let name = span(format!(" {}", a.name), if got { TITLE } else { MUTED });
                let goal = format!("{} · ", format::short_milestone(a.threshold()));
                card.wrap(column([
                    line([star(a.index, self.frame, got), name]),
                    line([span(goal, MUTED), status(a)]),
                ]))
            })
            .collect();
        let rows = cards.chunks(card_cols(w)).map(|r| row(Align::Start, r.to_vec()));

        let got = current.index < earned;
        let mut detail = column([
            line([
                star(current.index, self.frame, got),
                span(format!(" {}", current.name), TITLE),
                span(format!(" · {}", milestone(current.threshold())), MUTED),
            ]),
            motto,
        ]);
        let picture = medal(current.index, self.frame, got);
        let with_medal = row(Align::Center, [picture, text("   ", TEXT), detail.clone()]);
        if with_medal.fits(w, h - grid_height(w) + 2) {
            detail = with_medal;
        }
        column([head, blank(), column(rows), blank(), detail.wrap(w)])
    }

    // ---------- overlays ----------

    fn view_popup(&self, h: Habit, badge: usize) -> Tile {
        let a = &ALL[badge];
        let color = tier(badge, self.frame);
        let banner = bold(if self.frame / 3 % 2 == 1 { PRIMARY } else { ACCENT_COLOR });
        let accept_all = format!("accept all ({} more)", self.pending_count() - 1);
        let w = self.w - 4;
        let mut keys = help(&[("enter", "accept")], w);
        if self.pending_count() > 1 {
            let more = [span("s", ACCENT), span(format!(" {accept_all}"), MUTED)];
            keys = if keys.width() + 5 + more.iter().map(Span::width).sum::<usize>() <= w {
                row(Align::Start, [keys, text("  •  ", FAINT), line(more)])
            } else {
                column([keys, line(more)])
            };
        }
        let started = self.habit(h).map(|s| s.started_at).unwrap_or_default();
        let when = date(started + a.threshold(), &self.tz, format::DATE_TIME);

        let head = text("✦  ACHIEVEMENT UNLOCKED  ✦", banner);
        let pictures = row(
            Align::Center,
            [
                medal(badge, self.frame, true),
                text("     ", TEXT),
                sprite(&art::party(self.frame), art::owl_palette),
            ],
        );
        let name = text(a.name, bold(color));
        let info = text(format!("{} · {} · {when}", milestone(a.threshold()), h.title()), MUTED);
        let motto = text(format!("“{}”", a.motto), ITALIC);
        let center = |parts: Vec<Tile>| {
            stack(Align::Center, parts.into_iter().map(|p| centered(p, w)))
        };
        let rest = [name.clone(), info, blank(), motto.clone(), blank(), keys.clone()];
        let words = center([vec![head.clone(), blank()], rest.to_vec()].concat());
        let full = center([vec![head.clone(), blank(), pictures, blank()], rest.to_vec()].concat());
        let card = CARD.color(color);
        first_fit(
            self.w,
            self.h,
            [
                card.pad(0, 4).wrap(full),
                card.pad(1, 4).wrap(words.clone()),
                card.pad(0, 1).wrap(words),
                center(vec![head, name, motto, keys]),
            ],
        )
    }

    /// `None` when the window cannot show the whole message.
    pub(super) fn view_finale(&self, h: Habit) -> Option<Tile> {
        let elapsed = self.habit(h).map(|s| s.elapsed(self.now)).unwrap_or_default();
        let last = ALL.len() - 1;
        let color = tier(last, self.frame);
        let content = |w: usize| {
            stack(
                Align::Center,
                [
                    text("✦  L A S T   D O S E  ✦", bold(color)),
                    text(format!("{} · {}", h.title(), compact(elapsed)), MUTED),
                    blank(),
                    text(&self.final_text, TEXT).sized(w.clamp(1, 64), Align::Center),
                    blank(),
                    help(&[("enter", "close")], w),
                ],
            )
        };
        let pictures = row(
            Align::Center,
            [
                medal(last, self.frame, true),
                text("     ", TEXT),
                sprite(&art::party(self.frame), art::owl_palette),
            ],
        );
        let card = Card { border: DOUBLE, ..CARD.color(color).pad(1, 4) };
        let words = content(self.w.saturating_sub(10));
        // The message matters more than the pictures on small terminals.
        let v = first_fit(
            self.w,
            self.h,
            [
                card.wrap(stack(Align::Center, [pictures, blank(), words.clone()])),
                card.wrap(words),
                content(self.w),
            ],
        );
        v.fits(self.w, self.h).then_some(v)
    }
}
