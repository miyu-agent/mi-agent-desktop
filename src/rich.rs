//! Text with several styles in it, set in lines: where each part goes, what's under a point, and what's selected. All of it in pixels.

use std::ops::Range;

use qingqi::area::{across, lines};
use qingqi::el::Color;
use qingqi::font::Style;
use qingqi::paint::Painter;

/// How a part of it looks. It goes on up to a byte of the text, from where the one before it ended.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span { pub to: u32, pub style: Style, pub color: Color, /** Behind it, with some room at both ends, unless nothing would be seen of it. */ pub back: Color, pub under: bool, pub gone: bool, /** Which link it is, from 1. */ pub link: u16 }
impl Span { pub fn new(to: usize, style: Style, color: Color) -> Self { Span { to: to as u32, style, color, back: [0; 4], under: false, gone: false, link: 0 } } }
/// The height of a line, the room beside what has something behind it, and how round that is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set { pub high: f32, pub pad: f32, pub round: f32 }

pub struct Rich { pub text: Box<str>, spans: Vec<Span>, /** The first byte of each line, and the one after its last. */ rows: Vec<(u32, u32)>, set: Set, /** Of the widest line. */ pub wide: f32, /** Where links were painted, from its corner: a line, from where to where, and which. */ links: std::cell::RefCell<Vec<(usize, f32, f32, u16)>> }

/// Text without what can't be seen: colours of a terminal, and other such signs. What a carriage return wrote over isn't there any more. Tabs are spaces.
pub fn plain(s: &str) -> String {
    if !s.contains(|c: char| c.is_control() && c != '\n') { return s.into(); }
    let mut out = String::with_capacity(s.len());
    let mut from = 0;
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\n' => { out.push(c); from = out.len(); }
            '\r' => if it.peek().is_some_and(|c| *c != '\n') { out.truncate(from); },
            '\t' => { let n = out[from..].chars().count(); out.extend(std::iter::repeat_n(' ', 4 - n % 4)); }
            '\u{1b}' => match it.next() {
                Some('[') => { while it.next().is_some_and(|c| !('\u{40}'..='\u{7e}').contains(&c)) {} }
                Some(']') => { while let Some(c) = it.next() { if c == '\u{7}' { break; } if c == '\u{1b}' { it.next(); break; } } }
                _ => {}
            },
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

impl Rich {
    /// Sets it into lines that are at most this wide.
    pub fn new(p: &mut Painter, text: String, spans: Vec<Span>, room: f32, set: Set) -> Self {
        let mut r = Rich { text: text.into(), spans, rows: vec![], set, wide: 0.0, links: Default::default() };
        let (mut at, mut stops, mut g) = (0, vec![], vec![]);
        for line in r.text.split('\n') {
            stops.clear();
            let end = at + line.len();
            let mut x = 0.0;
            for (part, s) in parts(&r.spans, at..end) {
                g.clear();
                let pad = if s.back[3] > 0 { r.set.pad } else { 0.0 };
                let wide = p.fonts.shape(&r.text[part.clone()], s.style, &mut g);
                // Letters written from right to left come in another order.
                let from = stops.len();
                stops.extend(g.iter().map(|g| ((part.start - at) as u32 + g.at, x + g.x + if g.at == 0 { 0.0 } else { pad })));
                if stops[from..].windows(2).any(|w| w[0].0 > w[1].0) { stops[from..].sort_by_key(|s| s.0); let mut far = x; for s in &mut stops[from..] { s.1 = s.1.max(far); far = s.1; } }
                x += wide + pad * 2.0;
            }
            stops.push((line.len() as u32, x));
            let v = lines(line, &stops, room);
            for (i, a) in v.iter().enumerate() { r.rows.push((at as u32 + a, at as u32 + v.get(i + 1).copied().unwrap_or(line.len() as u32))); }
            let far = |b: u32| stops.get(stops.partition_point(|s| s.0 < b)).map_or(x, |s| s.1);
            for (i, a) in v.iter().enumerate() { r.wide = r.wide.max((v.get(i + 1).map_or(x, |b| far(*b)) - far(*a)).min(room)); }
            at = end + 1;
        }
        r
    }
    /// All in one style.
    pub fn one(p: &mut Painter, text: String, style: Style, color: Color, room: f32, high: f32) -> Self { let n = text.len(); Rich::new(p, text, vec![Span::new(n, style, color)], room, Set { high, pad: 0.0, round: 0.0 }) }
    pub fn rows(&self) -> usize { self.rows.len() }
    pub fn high(&self) -> f32 { self.rows.len() as f32 * self.set.high }
    pub fn line(&self) -> f32 { self.set.high }
    /// Where a line begins in the text.
    pub fn begins(&self, n: usize) -> usize { self.rows[n].0 as usize }

    /// Paints it with its corner there, and what's selected of it. Only lines within the clip.
    pub fn paint(&self, p: &mut Painter, x: f32, y: f32, sel: Range<usize>, select: Color) {
        let Some(first) = self.spans.first() else { return };
        let (up, tall) = p.fonts.line(first.style);
        let high = self.set.high;
        let (a, z) = (((p.clip[1] - y) / high).floor().max(0.0) as usize, ((p.clip[3] - y) / high).ceil().max(0.0) as usize);
        self.links.borrow_mut().clear();
        for n in a..z.min(self.rows.len()) {
            let (from, to) = (self.rows[n].0 as usize, self.rows[n].1 as usize);
            let (top, end) = ((y + n as f32 * high).round(), (y + (n + 1) as f32 * high).round());
            let base = top + up + (high - tall) / 2.0;
            let mut at = x;
            let mut lit: Option<(f32, f32)> = None;
            let mut later = vec![];
            for (r, s) in parts(&self.spans, from..to) {
                let l = p.line(&self.text[r.clone()], s.style);
                let pad = if s.back[3] > 0 { self.set.pad } else { 0.0 };
                if pad > 0.0 { p.rect([at.round(), (base - up - high * 0.03).round(), (l.width + pad * 2.0).round(), (tall + high * 0.06).round()], self.set.round, s.back); }
                let (b, e) = (sel.start.max(r.start), sel.end.min(r.end));
                if b < e {
                    let f = |b: usize| if b == r.start { at } else if b == r.end { at + l.width + pad * 2.0 } else { at + pad + across(&l, b - r.start) };
                    lit = Some((lit.map_or(f(b), |l| l.0), f(e)));
                }
                let w = l.width;
                if s.link > 0 { self.links.borrow_mut().push((n, at - x, at - x + w + pad * 2.0, s.link)); }
                later.push((l, s, at + pad));
                at += w + pad * 2.0;
            }
            // A line break that's selected too shows as a little more.
            let more = if sel.start <= to && sel.end > to && self.rows.get(n + 1).is_none_or(|r| r.0 as usize > to) { high * 0.2 } else { 0.0 };
            if let Some((b, e)) = lit.or((more > 0.0).then_some((at, at))) { p.rect([b, top, e - b + more, end - top], 0.0, select); }
            for (l, s, x) in later {
                p.text(&l, s.style, x, base, s.color);
                let thin = (high / 22.0).round().max(1.0);
                if s.under { p.rect([x, (base + tall * 0.1).round(), l.width, thin], 0.0, [s.color[0], s.color[1], s.color[2], s.color[3] / 2]); }
                if s.gone { p.rect([x, (base - tall * 0.22).round(), l.width, thin], 0.0, s.color); }
            }
        }
    }

    /// Whether a point from its corner is on it, and on which link of those that were painted, or 0.
    pub fn on(&self, x: f32, y: f32) -> Option<u16> {
        if x < -2.0 || x > self.wide + 2.0 || y < 0.0 || y >= self.high() { return None; }
        let n = (y / self.set.high) as usize;
        Some(self.links.borrow().iter().find(|l| l.0 == n && x >= l.1 && x < l.2).map_or(0, |l| l.3))
    }
    /// The byte nearest to a point from its corner, and the link that's right there.
    pub fn at(&self, p: &mut Painter, x: f32, y: f32) -> (usize, u16) {
        if self.rows.is_empty() { return (0, 0); }
        let n = ((y / self.set.high).max(0.0) as usize).min(self.rows.len() - 1);
        let (from, to) = (self.rows[n].0 as usize, self.rows[n].1 as usize);
        let inside = y >= 0.0 && y < self.high();
        let (mut at, mut best, mut link) = (0.0, (f32::MAX, from), 0);
        for (r, s) in parts(&self.spans, from..to) {
            let l = p.line(&self.text[r.clone()], s.style);
            let pad = if s.back[3] > 0 { self.set.pad } else { 0.0 };
            if inside && x >= at && x < at + l.width + pad * 2.0 { link = s.link; }
            for (b, gx) in l.glyphs.iter().map(|g| (r.start + g.at as usize, at + pad + g.x)).chain([(r.end, at + pad + l.width)]) { let d = (gx - x).abs(); if d < best.0 { best = (d, b); } }
            at += l.width + pad * 2.0;
        }
        // The last place of a line that goes on below is the next one's first.
        let goes_on = self.rows.get(n + 1).is_some_and(|r| r.0 as usize == to);
        let b = if goes_on && best.1 == to { self.text[from..to].char_indices().next_back().map_or(from, |c| from + c.0) } else { best.1 };
        (b, link)
    }
}

/// The styles within some bytes.
fn parts(spans: &[Span], r: Range<usize>) -> impl Iterator<Item = (Range<usize>, Span)> {
    let i = spans.partition_point(|s| s.to as usize <= r.start);
    let mut at = r.start;
    spans[i..].iter().map_while(move |s| { if at >= r.end { return None; } let to = (s.to as usize).min(r.end); let q = at..to; at = to; Some((q, *s)) })
}

#[cfg(test)]
mod tests {
    use super::*;
    const PLAIN: Style = Style { size: 14 * 64, bold: false, mono: false };
    const MONO: Style = Style { size: 14 * 64, bold: false, mono: true };
    const INK: Color = [255; 4];
    fn painter() -> Painter { let mut p = Painter::new("sans-serif"); p.begin(400.0, 400.0); p }
    fn rows(r: &Rich) -> Vec<&str> { r.rows.iter().map(|(a, b)| &r.text[*a as usize..*b as usize]).collect() }

    #[test]
    fn lines_go_on_across_styles() {
        let mut p = painter();
        let s = "一二三code四五六七八九\n\n完";
        let at = s.find("code").unwrap();
        let v = vec![Span::new(at, PLAIN, INK), Span { back: [9; 4], link: 1, ..Span::new(at + 4, MONO, INK) }, Span::new(s.len(), PLAIN, INK)];
        let r = Rich::new(&mut p, s.into(), v, 110.0, Set { high: 22.0, pad: 5.0, round: 6.0 });
        assert_eq!(rows(&r).concat(), s.replace('\n', ""));
        assert!(r.rows() >= 4 && r.wide <= 110.5 && r.high() == r.rows() as f32 * 22.0);
        r.paint(&mut p, 0.0, 0.0, 0..s.len(), INK);
        // Whatever is hit is a place between letters, and the link only where it is.
        for y in 0..5 { for x in 0..24 { let (b, _) = r.at(&mut p, x as f32 * 5.0, y as f32 * 22.0 + 3.0); assert!(s.is_char_boundary(b)); } }
        assert_eq!((r.at(&mut p, 50.0, 5.0).1, r.at(&mut p, 2.0, 5.0), r.at(&mut p, 300.0, 1000.0).0), (1, (0, 0), s.len()));
    }
    #[test]
    fn where_lines_begin() {
        let mut p = painter();
        let r = Rich::one(&mut p, "1\n二二二二二二\n3".into(), PLAIN, INK, 60.0, 20.0);
        let all: Vec<usize> = (0..r.rows()).map(|n| r.begins(n)).collect();
        // Also where one goes on because it's too long.
        assert!(all.len() > 3 && all[..2] == [0, 2] && all.last() == Some(&21) && all.iter().all(|i| r.text.is_char_boundary(*i)), "{all:?}");
    }
    #[test]
    fn what_cannot_be_seen_is_left_out() {
        assert_eq!(plain("\u{1b}[1;31mred\u{1b}[0m \u{1b}]0;t\u{7}x\r\n10%\r20%\ta\u{8}"), "red x\n20% a");
        assert_eq!(plain("一\t二"), "一   二");
        assert_eq!(plain("plain"), "plain");
    }
    #[test]
    fn empty_and_odd() {
        let mut p = painter();
        let r = Rich::one(&mut p, String::new(), PLAIN, INK, 100.0, 20.0);
        assert_eq!((r.rows(), r.at(&mut p, 9.0, 9.0)), (1, (0, 0)));
        r.paint(&mut p, 0.0, 0.0, 0..0, INK);
        for s in ["שלום עולם abc", "👩‍👩‍👧 🇯🇵 é", "a\u{301}b"] { let r = Rich::one(&mut p, s.into(), PLAIN, INK, 30.0, 20.0); assert_eq!(rows(&r).concat(), *s); r.paint(&mut p, 0.0, 0.0, 0..s.len(), INK); for x in 0..10 { r.at(&mut p, x as f32 * 6.0, 5.0); } }
    }
}
