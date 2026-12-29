//! The text input and the time zone list.

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::style::{self, bold, pill};
use super::tile::{Tile, blank, column, line, span, text};

/// A one-line text field.
#[derive(Default)]
pub struct TextInput {
    value: Vec<char>,
    cursor: usize,
}

const INPUT_LIMIT: usize = 64;

impl TextInput {
    pub fn value(&self) -> String {
        self.value.iter().collect()
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    /// Handles an editing key; false if the key is not one.
    pub fn key(&mut self, key: &str) -> bool {
        let mut chars = key.chars();
        match key {
            "left" => self.cursor = self.cursor.saturating_sub(1),
            "right" => self.cursor = (self.cursor + 1).min(self.value.len()),
            "home" | "ctrl+a" => self.cursor = 0,
            "end" | "ctrl+e" => self.cursor = self.value.len(),
            "backspace" if self.cursor > 0 => {
                self.cursor -= 1;
                self.value.remove(self.cursor);
            }
            "delete" if self.cursor < self.value.len() => {
                self.value.remove(self.cursor);
            }
            "ctrl+u" => {
                self.value.drain(..self.cursor);
                self.cursor = 0;
            }
            _ => match (chars.next(), chars.next()) {
                (Some(c), None) if !c.is_control() => {
                    if self.value.len() < INPUT_LIMIT {
                        self.value.insert(self.cursor, c);
                        self.cursor += 1;
                    }
                }
                _ => return false,
            },
        }
        true
    }

    /// The field with its cursor, scrolled to at most `w` columns.
    pub fn view(&self, prompt: Span<'static>, placeholder: &str, w: usize) -> Tile {
        let (chars, style): (Vec<char>, Style) = if self.value.is_empty() {
            (placeholder.chars().collect(), style::MUTED)
        } else {
            (self.value.clone(), style::TEXT)
        };
        let start = (self.cursor + 1).saturating_sub(w.max(1));
        let part = |from: usize, to: usize| -> String {
            chars.iter().skip(from).take(to.saturating_sub(from)).collect()
        };
        let under = chars.get(self.cursor).copied().unwrap_or(' ');
        line([
            prompt,
            span(part(start, self.cursor), style),
            span(under, style.add_modifier(Modifier::REVERSED)),
            span(part(self.cursor + 1, start + w), style),
        ])
    }
}

/// One row of the zone picker; without a name it opens manual entry.
pub struct Zone {
    pub name: Option<String>,
    /// "detected online", "system", or empty.
    pub tag: &'static str,
    pub offset: String,
}

impl Zone {
    fn title(&self) -> &str {
        self.name.as_deref().unwrap_or("Enter manually…")
    }

    fn description(&self) -> String {
        match (&self.name, self.tag) {
            (None, _) => "type any IANA zone name".into(),
            (_, "") => self.offset.clone(),
            (_, tag) => format!("{} · {tag}", self.offset),
        }
    }

    /// How well the zone matches a lowercase query; lower is better.
    fn rank(&self, query: &str) -> Option<usize> {
        let hay = format!("{} {}", self.title(), self.tag).to_lowercase().replace('_', " ");
        if let Some(at) = hay.find(query) {
            let word_start = hay[..at].chars().last().is_none_or(|c| !c.is_alphanumeric());
            return Some(if word_start { 0 } else { 1 });
        }
        let mut rest = hay.chars();
        query.chars().all(|q| rest.any(|c| c == q)).then_some(2)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Filter {
    Off,
    /// The query is being typed.
    Typing,
    Applied,
}

/// A paged, searchable list of zones.
pub struct ZoneList {
    zones: Vec<Zone>,
    shown: Vec<usize>,
    cursor: usize,
    query: TextInput,
    filter: Filter,
}

/// Rows of a list of height `h`: (two-line items, items per page).
fn layout(h: usize) -> (bool, usize) {
    if h >= 12 { (true, (h - 5) / 3) } else { (false, h.saturating_sub(2).max(1)) }
}

impl ZoneList {
    pub fn new(zones: Vec<Zone>) -> Self {
        let shown = (0..zones.len()).collect();
        Self { zones, shown, cursor: 0, query: TextInput::default(), filter: Filter::Off }
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.zones.len()
    }

    pub fn filter(&self) -> Filter {
        self.filter
    }

    pub fn selected(&self) -> Option<&Zone> {
        self.shown.get(self.cursor).map(|i| &self.zones[*i])
    }

    /// Drops the search and puts the cursor on `name`.
    pub fn select(&mut self, name: &str) {
        self.reset_filter();
        self.cursor = self.zones.iter().position(|z| z.name.as_deref() == Some(name)).unwrap_or(0);
    }

    fn reset_filter(&mut self) {
        self.filter = Filter::Off;
        self.query.clear();
        self.search();
    }

    fn search(&mut self) {
        let query = self.query.value().trim().to_lowercase().replace('_', " ");
        let mut found: Vec<(usize, usize)> =
            self.zones.iter().enumerate().filter_map(|(i, z)| Some((z.rank(&query)?, i))).collect();
        if !query.is_empty() {
            found.sort();
        } else {
            found.sort_by_key(|(_, i)| *i);
        }
        self.shown = found.into_iter().map(|(_, i)| i).collect();
        self.cursor = 0;
    }

    /// Handles a key for a list shown `h` rows high.
    pub fn key(&mut self, key: &str, h: usize) {
        if self.filter == Filter::Typing {
            match key {
                "esc" => self.reset_filter(),
                "enter" | "tab" | "up" | "down" => {
                    if self.query.value().trim().is_empty() || self.shown.is_empty() {
                        self.reset_filter();
                    } else {
                        self.filter = Filter::Applied;
                    }
                }
                _ => {
                    if self.query.key(key) {
                        self.search();
                    }
                }
            }
            return;
        }
        let page = layout(h).1;
        let last = self.shown.len().saturating_sub(1);
        match key {
            "up" | "k" => self.cursor = self.cursor.saturating_sub(1),
            "down" | "j" => self.cursor = (self.cursor + 1).min(last),
            "left" | "h" | "pgup" | "b" | "u" => self.cursor = self.cursor.saturating_sub(page),
            "right" | "l" | "pgdown" | "f" | "d" => self.cursor = (self.cursor + page).min(last),
            "home" | "g" => self.cursor = 0,
            "end" | "G" => self.cursor = last,
            "/" => {
                self.reset_filter();
                self.filter = Filter::Typing;
            }
            "esc" => self.reset_filter(),
            _ => {}
        }
    }

    /// Renders exactly `h` rows.
    pub fn view(&self, w: usize, h: usize) -> Tile {
        let w = w.min(100);
        let (roomy, per_page) = layout(h);
        let head = if self.filter == Filter::Typing {
            self.query.view(span("Filter: ", style::SPINNER), "", w.saturating_sub(12))
        } else {
            line([pill("Choose your time zone", style::LOGO, 1)])
        };
        let mut parts = vec![head.indent(2), blank()];
        if roomy {
            let n = self.shown.len();
            let status = match self.filter {
                _ if n == 0 => "Nothing matched".to_string(),
                Filter::Applied => format!("“{}”  {n} of {} zones", self.query.value().trim(), self.zones.len()),
                _ => format!("{n} zones"),
            };
            parts.extend([text(status, style::MUTED).indent(2), blank()]);
        }

        let page = self.cursor / per_page;
        let on_page = self.shown.iter().enumerate().skip(page * per_page).take(per_page);
        for (i, zone) in on_page {
            let zone = &self.zones[*zone];
            let selected = i == self.cursor && self.filter != Filter::Typing;
            let (mark, title) =
                if selected { ("│ ", bold(style::PRIMARY)) } else { ("  ", style::TEXT) };
            let row = |s: &str, st: Style| line([span(mark, style::SPINNER), span(s, st)]).clip(w, 1);
            parts.push(row(zone.title(), title));
            if roomy {
                parts.extend([row(&zone.description(), style::MUTED), blank()]);
            }
        }

        let mut out = column(parts);
        if roomy {
            out.0.resize(h - 1, Line::default());
            let pages = self.shown.len().div_ceil(per_page).max(1);
            let pager = if pages <= 20 {
                let dot = |i| span("•", if i == page { style::TEXT } else { style::FAINT });
                Tile(vec![Line::from((0..pages).map(dot).collect::<Vec<_>>())])
            } else {
                text(format!("{}/{pages}", page + 1), style::MUTED)
            };
            out.0.extend(pager.indent(2).0);
        }
        out.0.resize(h, Line::default());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_edits_at_the_cursor() {
        let mut i = TextInput::default();
        for k in ["A", "s", "a", "left", "i", "end", "/", "ж", "backspace", "home", "delete", "a"] {
            assert!(i.key(k), "{k}");
        }
        assert_eq!(i.value(), "asia/");
        assert!(!i.key("enter") && !i.key("f1"));
        assert_eq!(i.view(span("> ", Style::new()), "", 3).to_text(), "> asi");
        i.key("end");
        assert_eq!(i.view(span("> ", Style::new()), "", 3).to_text(), "> a/ ");
        (0..100).for_each(|_| assert!(i.key("x")));
        assert_eq!(i.value().len(), INPUT_LIMIT);
    }

    #[test]
    fn list_pages_and_heights() {
        let zone = |i| Zone { name: Some(format!("Area/City_{i}")), tag: "", offset: "UTC".into() };
        let mut l = ZoneList::new((0..50).map(zone).collect());
        for h in [2, 5, 11, 12, 16, 30] {
            assert_eq!(l.view(40, h).height(), h);
        }
        l.key("pgdown", 16);
        assert_eq!(l.selected().unwrap().title(), "Area/City_3");
        l.key("G", 16);
        assert!(l.view(40, 16).to_text().contains("Area/City_49"));
        for k in ["/", "c", "i", "t", "y", " ", "4", "2"] {
            l.key(k, 16);
        }
        l.key("enter", 16);
        assert_eq!(l.selected().unwrap().title(), "Area/City_42");
        l.key("esc", 16);
        assert_eq!((l.filter(), l.shown.len()), (Filter::Off, 50));
    }
}
