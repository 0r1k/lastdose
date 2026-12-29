//! Styled text blocks and the operations layouts are built from. A layout is
//! composed as a [`Tile`] first, so its size can be measured before choosing it.

use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Start,
    Center,
}

/// Lines of styled text.
#[derive(Clone, Default)]
pub struct Tile(pub Vec<Line<'static>>);

pub fn span(s: impl Into<String>, style: Style) -> Span<'static> {
    Span::styled(s.into(), style)
}

/// A one-line tile.
pub fn line<const N: usize>(spans: [Span<'static>; N]) -> Tile {
    Tile(vec![Line::from(spans.to_vec())])
}

/// A tile of one style; `s` may have several lines.
pub fn text(s: impl AsRef<str>, style: Style) -> Tile {
    Tile(s.as_ref().split('\n').map(|l| Line::from(span(l, style))).collect())
}

/// An empty line.
pub fn blank() -> Tile {
    Tile(vec![Line::default()])
}

fn pad(l: &mut Line<'static>, left: usize, right: usize) {
    if left > 0 {
        l.spans.insert(0, " ".repeat(left).into());
    }
    if right > 0 {
        l.spans.push(" ".repeat(right).into());
    }
}

impl Tile {
    pub fn width(&self) -> usize {
        self.0.iter().map(Line::width).max().unwrap_or(0)
    }

    pub fn height(&self) -> usize {
        self.0.len()
    }

    pub fn fits(&self, w: usize, h: usize) -> bool {
        self.width() <= w && self.height() <= h
    }

    /// Cuts off what does not fit.
    pub fn clip(mut self, w: usize, h: usize) -> Self {
        self.0.truncate(h);
        for l in self.0.iter_mut().filter(|l| l.width() > w) {
            let mut left = w;
            let spans = std::mem::take(&mut l.spans);
            for s in spans {
                let mut kept = String::new();
                let mut full = false;
                for c in s.content.chars() {
                    let cw = Span::raw(c.to_string()).width();
                    if cw > left {
                        full = true;
                        break;
                    }
                    left -= cw;
                    kept.push(c);
                }
                l.spans.push(Span::styled(kept, s.style));
                if full {
                    break;
                }
            }
        }
        self
    }

    /// Makes every line `w` wide, wrapping longer ones at spaces and hyphens.
    pub fn sized(self, w: usize, align: Align) -> Self {
        let mut out: Vec<Line<'static>> =
            self.0.into_iter().flat_map(|l| if l.width() > w { wrap_line(&l, w) } else { vec![l] }).collect();
        for l in &mut out {
            let short = w.saturating_sub(l.width());
            let left = if align == Align::Center { short / 2 } else { 0 };
            pad(l, left, short - left);
        }
        Self(out)
    }

    /// Breaks lines only when the tile is wider than `w`.
    pub fn wrap(self, w: usize) -> Self {
        if self.width() <= w { self } else { self.sized(w, Align::Start) }
    }

    /// Centers the tile in a box; a larger tile is cut.
    pub fn place(self, w: usize, h: usize) -> Self {
        let mut t = self.clip(w, h);
        let own = t.width();
        for l in &mut t.0 {
            let short = own - l.width();
            pad(l, (w - own + short) / 2, 0);
        }
        let top = (h - t.height()) / 2;
        t.0.splice(0..0, vec![Line::default(); top]);
        t.0.resize(h, Line::default());
        t
    }

    /// Adds `n` columns on the left.
    pub fn indent(mut self, n: usize) -> Self {
        self.0.iter_mut().for_each(|l| pad(l, n, 0));
        self
    }

    #[cfg(test)]
    pub fn to_text(&self) -> String {
        self.0.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
    }
}

/// Stacks tiles and makes all lines equally wide.
pub fn stack(align: Align, tiles: impl IntoIterator<Item = Tile>) -> Tile {
    let mut out = Tile(tiles.into_iter().flat_map(|t| t.0).collect());
    let w = out.width();
    for l in &mut out.0 {
        let short = w - l.width();
        let left = if align == Align::Center { short.div_ceil(2) } else { 0 };
        pad(l, left, short - left);
    }
    out
}

/// Stacks tiles aligned to the left.
pub fn column(tiles: impl IntoIterator<Item = Tile>) -> Tile {
    stack(Align::Start, tiles)
}

/// Puts tiles side by side.
pub fn row(align: Align, tiles: impl IntoIterator<Item = Tile>) -> Tile {
    let tiles: Vec<Tile> = tiles.into_iter().collect();
    let h = tiles.iter().map(Tile::height).max().unwrap_or(0);
    let mut out = vec![Line::default(); h];
    for t in tiles {
        let w = t.width();
        let top = if align == Align::Center { (h - t.height()).div_ceil(2) } else { 0 };
        let mut lines = t.0.into_iter();
        for (y, l) in out.iter_mut().enumerate() {
            let mut own = if y < top { Line::default() } else { lines.next().unwrap_or_default() };
            let short = w - own.width();
            pad(&mut own, 0, short);
            l.spans.extend(own.spans);
        }
    }
    Tile(out)
}

/// The first variant that fits, or the last one. Order them from the richest to
/// the most compact.
pub fn first_fit(w: usize, h: usize, variants: impl IntoIterator<Item = Tile>) -> Tile {
    let mut last = Tile::default();
    for v in variants {
        if v.fits(w, h) {
            return v;
        }
        last = v;
    }
    last
}

/// At most `h` lines, scrolled so that the cursor line is visible.
pub fn window<T: Clone>(lines: &[T], cursor: usize, h: usize) -> &[T] {
    let h = h.clamp(1, lines.len().max(1));
    let start = cursor.saturating_sub(h / 2).min(lines.len().saturating_sub(h));
    &lines[start..(start + h).min(lines.len())]
}

fn wrap_line(l: &Line<'static>, w: usize) -> Vec<Line<'static>> {
    type Run = Vec<(char, Style)>;
    fn width(r: &Run) -> usize {
        Span::raw(r.iter().map(|(c, _)| *c).collect::<String>()).width()
    }
    fn to_line(r: &Run) -> Line<'static> {
        let mut spans: Vec<Span<'static>> = vec![];
        for (c, style) in r {
            match spans.last_mut() {
                Some(s) if s.style == *style => s.content.to_mut().push(*c),
                _ => spans.push(Span::styled(c.to_string(), *style)),
            }
        }
        Line::from(spans)
    }

    let w = w.max(1);
    let (mut out, mut cur, mut gap, mut word) = (vec![], Run::new(), Run::new(), Run::new());
    let chars = l.spans.iter().flat_map(|s| s.content.chars().map(move |c| (c, s.style)));
    for (c, style) in chars {
        if c == ' ' {
            if !word.is_empty() {
                cur.append(&mut gap);
                cur.append(&mut word);
            }
            gap.push((c, style));
            continue;
        }
        word.push((c, style));
        if width(&cur) + width(&gap) + width(&word) > w {
            if !cur.is_empty() {
                out.push(to_line(&cur));
                cur.clear();
            }
            gap.clear();
            if width(&word) > w {
                // The word alone is too long: break it.
                let rest = word.split_off(word.len() - 1);
                out.push(to_line(&word));
                word = rest;
            }
        }
        if c == '-' {
            cur.append(&mut gap);
            cur.append(&mut word);
        }
    }
    cur.append(&mut gap);
    cur.append(&mut word);
    while width(&cur) > w {
        cur.pop(); // only trailing spaces can stick out
    }
    out.push(to_line(&cur));
    out
}

/// Border characters: horizontal, vertical, then corners from the top left,
/// clockwise.
#[derive(Clone, Copy)]
pub struct Border([&'static str; 6]);

pub const ROUNDED: Border = Border(["─", "│", "╭", "╮", "╯", "╰"]);
pub const THICK: Border = Border(["━", "┃", "┏", "┓", "┛", "┗"]);
pub const DOUBLE: Border = Border(["═", "║", "╔", "╗", "╝", "╚"]);

/// A bordered box around a tile.
#[derive(Clone, Copy)]
pub struct Card {
    pub border: Border,
    pub color: Color,
    pub pad_y: usize,
    pub pad_x: usize,
    /// Outer width; `None` takes the width of the content.
    pub width: Option<usize>,
    /// Smallest outer height.
    pub height: usize,
    /// Centers the content both ways.
    pub center: bool,
}

impl Card {
    pub fn pad(self, pad_y: usize, pad_x: usize) -> Self {
        Self { pad_y, pad_x, ..self }
    }

    pub fn width(self, w: usize) -> Self {
        Self { width: Some(w), ..self }
    }

    pub fn color(self, color: Color) -> Self {
        Self { color, ..self }
    }

    pub fn wrap(self, content: Tile) -> Tile {
        let frame = 2 + 2 * self.pad_x;
        let w = self.width.map_or_else(|| content.width(), |w| w.saturating_sub(frame));
        let mut lines = content.sized(w, if self.center { Align::Center } else { Align::Start }).0;

        let short = self.height.saturating_sub(2 + 2 * self.pad_y + lines.len());
        let top = self.pad_y + if self.center { short / 2 } else { 0 };
        let bottom = self.pad_y + short - (top - self.pad_y);
        let empty = || Line::from(" ".repeat(w));
        lines.splice(0..0, std::iter::repeat_with(empty).take(top));
        lines.extend(std::iter::repeat_with(empty).take(bottom));

        let style = Style::new().fg(self.color);
        let [h, v, tl, tr, br, bl] = self.border.0;
        let edge = |l: &str, r: &str| Line::from(span(format!("{l}{}{r}", h.repeat(w + 2 * self.pad_x)), style));
        for l in &mut lines {
            pad(l, self.pad_x, self.pad_x);
            l.spans.insert(0, span(v, style));
            l.spans.push(span(v, style));
        }
        lines.insert(0, edge(tl, tr));
        lines.push(edge(bl, br));
        Tile(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(s: &str) -> Tile {
        text(s, Style::new())
    }

    #[test]
    fn wraps_words_and_breaks_long_ones() {
        assert_eq!(plain("one two  three-four").wrap(9).to_text(), "one two  \nthree-   \nfour     ");
        assert_eq!(plain("abcdefgh ij").wrap(3).to_text(), "abc\ndef\ngh \nij ");
        assert_eq!(plain("a b   ").wrap(4).to_text(), "a b ");
        assert_eq!(plain("fits").wrap(4).to_text(), "fits");
    }

    #[test]
    fn joins_and_cards() {
        let two = plain("a\nbbb");
        assert_eq!(row(Align::Center, [two.clone(), plain("|\n|\n|\n|")]).to_text(), "   |\na  |\nbbb|\n   |");
        let card = Card { border: ROUNDED, color: Color::Reset, pad_y: 0, pad_x: 1, width: None, height: 0, center: false };
        assert_eq!(card.wrap(two.clone()).to_text(), "╭─────╮\n│ a   │\n│ bbb │\n╰─────╯");
        assert_eq!(two.place(5, 4).to_text(), "\n  a\n bbb\n");
        assert_eq!(plain("★abc").clip(2, 1).to_text(), "★a");
        assert_eq!(window(&[0, 1, 2, 3, 4], 4, 2), [3, 4]);
        assert_eq!(window(&[0, 1], 1, 9), [0, 1]);
    }
}
