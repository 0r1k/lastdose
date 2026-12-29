//! Colors and styles.

use std::env;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::tile::{Card, ROUNDED, Tile, span};
use crate::achievements;
use crate::art::Rgb;

const fn hex(c: u32) -> Color {
    Color::Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub const PRIMARY: Color = hex(0x8B7CF6);
pub const TEAL: Color = hex(0x2DD4BF);
pub const ACCENT_COLOR: Color = hex(0xF5C242);
pub const SUBTLE: Color = hex(0x3D444D);
pub const BAD_COLOR: Color = hex(0xFF7B72);
const TEXT_COLOR: Color = hex(0xE6EDF3);
const MUTED_COLOR: Color = hex(0x8B949E);
const INK: Color = hex(0x16161E);

const fn fg(c: Color) -> Style {
    Style::new().fg(c)
}

pub const fn bold(c: Color) -> Style {
    fg(c).add_modifier(Modifier::BOLD)
}

pub const BOLD: Style = Style::new().add_modifier(Modifier::BOLD);
pub const TITLE: Style = bold(TEXT_COLOR);
pub const ACCENT: Style = bold(ACCENT_COLOR);
pub const SELECTED: Style = bold(PRIMARY);
pub const TEXT: Style = fg(TEXT_COLOR);
pub const MUTED: Style = fg(MUTED_COLOR);
pub const FAINT: Style = fg(SUBTLE);
pub const LABEL: Style = bold(MUTED_COLOR);
pub const GOOD: Style = fg(hex(0x7EE787));
pub const WARN: Style = fg(hex(0xE3B341));
pub const BAD: Style = bold(BAD_COLOR);
pub const OWL: Style = bold(hex(0xDEBE8C));
pub const DIGITS: Style = fg(TEAL);
pub const ITALIC: Style = fg(TEXT_COLOR).add_modifier(Modifier::ITALIC);
pub const SPINNER: Style = fg(PRIMARY);

pub const LOGO: Style = bold(INK).bg(PRIMARY);
pub const TAB_ON: Style = LOGO;
pub const TAB_OFF: Style = fg(MUTED_COLOR).bg(hex(0x262A33));
pub const BUTTON: Style = fg(TEXT_COLOR).bg(hex(0x30363D));
pub const BUTTON_ON: Style = bold(INK).bg(ACCENT_COLOR);
pub const BUTTON_DANGER: Style = bold(INK).bg(BAD_COLOR);

pub const CARD: Card =
    Card { border: ROUNDED, color: SUBTLE, pad_y: 0, pad_x: 2, width: None, height: 0, center: false };

/// Text on a colored background with `pad` columns around it.
pub fn pill(s: &str, style: Style, pad: usize) -> Span<'static> {
    let pad = " ".repeat(pad);
    span(format!("{pad}{s}{pad}"), style)
}

/// Cycles through the final badge's colors.
const RAINBOW: [u32; 7] = [0xFF6B6B, 0xFFA94D, 0xFFD43B, 0x69DB7C, 0x4DABF7, 0x9775FA, 0xF783AC];

/// Bronze, silver and gold tiers; the final badge shimmers.
pub fn tier(badge: usize, frame: usize) -> Color {
    match badge {
        _ if badge == achievements::ALL.len() - 1 => hex(RAINBOW[frame / 2 % RAINBOW.len()]),
        8.. => hex(0xFFD24A),
        4.. => hex(0xC9D1D9),
        _ => hex(0xD8894B),
    }
}

pub fn rgb(c: Color) -> Rgb {
    match c {
        Color::Rgb(r, g, b) => (r, g, b),
        _ => (0, 0, 0),
    }
}

/// A progress bar of `w` columns with a color gradient.
pub fn bar(w: usize, progress: f64) -> Vec<Span<'static>> {
    let full = ((w as f64 * progress).round() as usize).min(w);
    let (from, to) = (rgb(PRIMARY), rgb(TEAL));
    let mix = |a: u8, b: u8, p: f64| (f64::from(a) + (f64::from(b) - f64::from(a)) * p).round() as u8;
    let mut out: Vec<_> = (0..full)
        .map(|i| {
            let p = i as f64 / (w.max(2) - 1) as f64;
            span("█", fg(Color::Rgb(mix(from.0, to.0, p), mix(from.1, to.1, p), mix(from.2, to.2, p))))
        })
        .collect();
    out.push(span("░".repeat(w - full), fg(hex(0x606060))));
    out
}

/// What the terminal can show.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Colors {
    True,
    Indexed,
    Off,
}

impl Colors {
    pub fn detect() -> Self {
        let var = |n| env::var(n).unwrap_or_default().to_lowercase();
        Self::from_env(&var("NO_COLOR"), &var("COLORTERM"), &var("TERM"))
    }

    fn from_env(no_color: &str, colorterm: &str, term: &str) -> Self {
        const TRUE_TERMS: [&str; 6] = ["kitty", "ghostty", "wezterm", "alacritty", "contour", "direct"];
        if !no_color.is_empty() || term == "dumb" {
            Self::Off
        } else if ["truecolor", "24bit"].contains(&colorterm)
            || TRUE_TERMS.iter().any(|t| term.contains(t))
            || cfg!(windows)
        {
            Self::True
        } else {
            Self::Indexed
        }
    }

    /// Adapts the colors of a finished screen.
    pub fn apply(self, mut t: Tile) -> Vec<Line<'static>> {
        if self != Self::True {
            for s in t.0.iter_mut().flat_map(|l| &mut l.spans) {
                s.style.fg = s.style.fg.and_then(|c| self.convert(c));
                s.style.bg = s.style.bg.and_then(|c| self.convert(c));
            }
        }
        t.0
    }

    fn convert(self, c: Color) -> Option<Color> {
        match (self, c) {
            (Self::Off, _) => None,
            (Self::Indexed, Color::Rgb(r, g, b)) => Some(Color::Indexed(nearest_indexed((r, g, b)))),
            _ => Some(c),
        }
    }
}

/// The nearest color of the 256-color cube or its grey ramp.
fn nearest_indexed(c: Rgb) -> u8 {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    let dist = |a: Rgb| {
        let d = |x: u8, y: u8| (i32::from(x) - i32::from(y)).pow(2);
        d(a.0, c.0) + d(a.1, c.1) + d(a.2, c.2)
    };
    let level = |v: u8| (0..6).min_by_key(|i| LEVELS[*i].abs_diff(v)).unwrap_or(0);
    let (r, g, b) = (level(c.0), level(c.1), level(c.2));
    let cube = ((16 + 36 * r + 6 * g + b) as u8, dist((LEVELS[r], LEVELS[g], LEVELS[b])));
    let greys = (0..24u8).map(|i| (232 + i, dist((8 + 10 * i, 8 + 10 * i, 8 + 10 * i))));
    greys.chain([cube]).min_by_key(|(_, d)| *d).map_or(0, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_support() {
        assert_eq!(Colors::from_env("", "truecolor", "xterm-256color"), Colors::True);
        assert_eq!(Colors::from_env("", "", "xterm-kitty"), Colors::True);
        assert_eq!(Colors::from_env("1", "truecolor", "xterm"), Colors::Off);
        assert_eq!(nearest_indexed((255, 0, 0)), 196);
        assert_eq!(nearest_indexed((8, 8, 8)), 232);
        assert_eq!(nearest_indexed((0, 0, 0)), 16);
    }

    #[test]
    fn bar_is_always_full_width() {
        for p in [0.0, 0.03, 0.5, 1.0, 7.0] {
            let w: usize = bar(20, p).iter().map(Span::width).sum();
            assert_eq!(w, 20);
        }
    }
}
