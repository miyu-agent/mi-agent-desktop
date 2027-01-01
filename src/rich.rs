//! Text with several styles in it, set in lines: where each part goes, what's under a point, and what's selected. All of it in pixels.

use std::ops::Range;
use std::rc::Rc;

use qingqi::area::{across, lines};
use qingqi::el::Color;
use qingqi::font::Style;
use qingqi::paint::{Line, Painter};

use crate::figs::Fig;
use crate::pics::Shot;

/// How a part of it looks. It goes on up to a byte of the text, from where the one before it ended.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Span { pub to: u32, pub style: Style, pub color: Color, /** Behind it, with some room at both ends, unless nothing would be seen of it. */ pub back: Color, pub under: bool, pub gone: bool, /** Which link it is, from 1. */ pub link: u16, /** How far above the others it stands. */ pub lift: f32, /** Which thing stands there instead of letters, from 1. */ pub thing: u16 }
impl Span { pub fn new(to: usize, style: Style, color: Color) -> Self { Span { to: to as u32, style, color, back: [0; 4], under: false, gone: false, link: 0, lift: 0.0, thing: 0 } } }
/// The height of a line, the room beside what has something behind it, and how round that is.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Set { pub high: f32, pub pad: f32, pub round: f32 }

/// Something in a line that isn't text, as a formula: how wide it is, and how far it reaches above and below what letters stand on. The text has `THING` in its place, and `said` is what's copied.
#[derive(Clone)]
pub enum What { Fig(Rc<Fig>), /** A link, as a sign with the name of its page. */ Chip(Rc<Chip>), /** The same with all that's known of it, in a place of its own. */ Card(Rc<Card>) }
/// Its name, and where that begins and stands, from the corner of it. The icon is in the middle of a place that's `side` wide.
pub struct Chip { pub name: Rc<Line>, pub style: Style, pub color: Color, pub back: Color, pub over: Color, pub round: f32, pub at: [f32; 2], /** How wide the round ground of its icon is, and how far from its edges. */ pub side: f32, pub pad: f32, pub icon: Option<Rc<Shot>>, pub sign: Color }
/// Its lines and where they stand, from the corner of it. The picture fills its place, and what's too much of it isn't seen.
pub struct Card { pub lines: Vec<(Rc<Line>, Style, [f32; 2], Color)>, pub back: Color, pub over: Color, pub round: f32, pub icon: Option<Rc<Shot>>, /** Where that is, and how wide. */ pub at: [f32; 3], pub sign: Color, pub shot: Option<(Rc<Shot>, [f32; 4])>, /** It's something to watch: how wide the sign for that is, and how long it lasts. */ pub play: Option<(f32, Option<(Rc<Line>, Style, [f32; 4], [f32; 2])>)> }
#[derive(Clone)]
pub struct Thing { pub what: What, pub w: f32, pub up: f32, pub down: f32, pub said: Box<str> }
pub const THING: char = '\u{fffc}';

pub struct Rich { /** Where files are named in it, and where on a line one of them was painted. */ files: Vec<Range<usize>>, spots: std::cell::RefCell<Vec<(usize, f32, f32, usize)>>, pub text: Box<str>, spans: Vec<Span>, /** The first byte of each line, and the one after its last. */ rows: Vec<(u32, u32)>, set: Set, things: Vec<Thing>, /** Where each line begins, how high it is and where its letters stand, if there's one that's higher than the others. */ tall: Vec<(f32, f32, f32)>, /** Where things were painted. */ pub put: std::cell::RefCell<Vec<(usize, [f32; 4])>>, /** Of the widest line. */ pub wide: f32, /** Where links were painted, from its corner: a line, from where to where, and which. */ links: std::cell::RefCell<Vec<(usize, f32, f32, u16)>> }

/// Text without what can't be seen: colours of a terminal, and other such signs. What a carriage return wrote over isn't there any more. Tabs are spaces.
pub fn plain(s: &str) -> String {
    // Those that turn the order of letters around could make a command look like another one.
    let turns = |c: char| matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    if !s.contains(|c: char| c.is_control() && c != '\n' || turns(c)) { return s.into(); }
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
            c if c.is_control() || turns(c) => {}
            c => out.push(c),
        }
    }
    out
}

impl Rich {
    /// Sets it into lines that are at most this wide.
    pub fn new(p: &mut Painter, text: String, spans: Vec<Span>, room: f32, set: Set) -> Self { Rich::with(p, text, spans, vec![], room, set) }
    pub fn with(p: &mut Painter, text: String, spans: Vec<Span>, things: Vec<Thing>, room: f32, set: Set) -> Self {
        let mut r = Rich { files: crate::paths::spans(&text), spots: Default::default(), text: text.into(), spans, rows: vec![], set, things, tall: vec![], put: Default::default(), wide: 0.0, links: Default::default() };
        let (mut at, mut stops, mut g) = (0, vec![], vec![]);
        for line in r.text.split('\n') {
            stops.clear();
            let end = at + line.len();
            let mut x = 0.0;
            for (part, s) in parts(&r.spans, at..end) {
                g.clear();
                if let Some(t) = r.thing(&s) { stops.push(((part.start - at) as u32, x)); x += t.w; continue; }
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
        r.rise(p);
        r
    }
    fn thing(&self, s: &Span) -> Option<&Thing> { self.things.get((s.thing as usize).checked_sub(1)?) }
    /// Makes room for things that are higher than a line.
    fn rise(&mut self, p: &mut Painter) {
        let Some(first) = self.spans.first().filter(|_| !self.things.is_empty()) else { return };
        let (up, tall) = p.fonts.line(first.style);
        let (high, base) = (self.set.high, up + (self.set.high - tall) / 2.0);
        // Two that are high still don't touch.
        let gap = high * 0.08;
        let mut y = 0.0;
        let v: Vec<_> = self.rows.iter().map(|(a, b)| {
            let (mut above, mut below) = (base, high - base);
            for (_, s) in parts(&self.spans, *a as usize..*b as usize) { if let Some(t) = self.thing(&s) { if t.up + gap > above { above = t.up + gap; } if t.down + gap > below { below = t.down + gap; } } }
            let r = (y, (above + below).round(), above);
            y += r.1;
            r
        }).collect();
        if v.iter().any(|r| r.1 > high.round()) { self.tall = v; }
    }
    /// Where a line begins, how high it is, and where its letters stand in it if that's its own.
    fn row(&self, n: usize) -> (f32, f32, Option<f32>) { self.tall.get(n).map_or((n as f32 * self.set.high, self.set.high, None), |r| (r.0, r.1, Some(r.2))) }
    /// The line at a height, which may be past the last.
    fn line_at(&self, y: f32) -> usize { if self.tall.is_empty() { (y / self.set.high).max(0.0) as usize } else { self.tall.partition_point(|r| r.0 + r.1 <= y) } }
    /// What some of it is when it's copied.
    pub fn said(&self, r: Range<usize>) -> String {
        if self.things.is_empty() { return self.text[r].into(); }
        parts(&self.spans, r).map(|(r, s)| self.thing(&s).map_or(&self.text[r], |t| &t.said)).collect()
    }
    pub fn things(&self) -> &[Thing] { &self.things }
    /// All in one style.
    pub fn one(p: &mut Painter, text: String, style: Style, color: Color, room: f32, high: f32) -> Self { let n = text.len(); Rich::new(p, text, vec![Span::new(n, style, color)], room, Set { high, pad: 0.0, round: 0.0 }) }
    pub fn rows(&self) -> usize { self.rows.len() }
    pub fn high(&self) -> f32 { self.tall.last().map_or(self.rows.len() as f32 * self.set.high, |r| r.0 + r.1) }
    pub fn line(&self) -> f32 { self.set.high }
    /// Where a row begins.
    pub fn top(&self, n: usize) -> f32 { self.tall.get(n).map_or(n as f32 * self.set.high, |r| r.0) }
    /// Where a line begins in the text.
    pub fn begins(&self, n: usize) -> usize { self.rows[n].0 as usize }

    /// Paints it with its corner there, and what's selected of it. Only lines within the clip.
    pub fn paint(&self, p: &mut Painter, x: f32, y: f32, sel: Range<usize>, select: Color) {
        let Some(first) = self.spans.first() else { return };
        let (up, tall) = p.fonts.line(first.style);
        let high = self.set.high;
        let (a, z) = (self.line_at(p.clip[1] - y), self.line_at(p.clip[3] - y) + 1);
        self.links.borrow_mut().clear();
        self.spots.borrow_mut().clear();
        self.put.borrow_mut().clear();
        for n in a..z.min(self.rows.len()) {
            let (from, to) = (self.rows[n].0 as usize, self.rows[n].1 as usize);
            let q = self.row(n);
            let (top, end) = ((y + q.0).round(), (y + q.0 + q.1).round());
            let base = top + q.2.unwrap_or(up + (high - tall) / 2.0);
            let mut at = x;
            let mut lit: Option<(f32, f32)> = None;
            let mut later = vec![];
            for (r, s) in parts(&self.spans, from..to) {
                if let Some(t) = self.thing(&s) {
                    if sel.start < r.end && sel.end > r.start { lit = Some((lit.map_or(at, |l| l.0), at + t.w)); }
                    if s.link > 0 { self.links.borrow_mut().push((n, at - x, at - x + t.w, s.link)); }
                    self.put.borrow_mut().push((s.thing as usize - 1, [at.round(), (base - t.up).round(), t.w.round(), (t.up + t.down).round()]));
                    at += t.w;
                    continue;
                }
                let l = p.line(&self.text[r.clone()], s.style);
                let pad = if s.back[3] > 0 { self.set.pad } else { 0.0 };
                if pad > 0.0 { p.rect([at.round(), (base - up - high * 0.03).round(), (l.width + pad * 2.0).round(), (tall + high * 0.06).round()], self.set.round, s.back); }
                let (b, e) = (sel.start.max(r.start), sel.end.min(r.end));
                if b < e {
                    let f = |b: usize| if b == r.start { at } else if b == r.end { at + l.width + pad * 2.0 } else { at + pad + across(&l, b - r.start) };
                    lit = Some((lit.map_or(f(b), |l| l.0), f(e)));
                }
                let w = l.width;
                for (i, f) in self.files.iter().enumerate().filter(|f| f.1.start < r.end && f.1.end > r.start) {
                    let to = |b: usize| if b <= r.start { at } else if b >= r.end { at + w + pad * 2.0 } else { at + pad + across(&l, b - r.start) };
                    self.spots.borrow_mut().push((n, to(f.start) - x, to(f.end) - x, i));
                }
                if s.link > 0 { self.links.borrow_mut().push((n, at - x, at - x + w + pad * 2.0, s.link)); }
                later.push((l, s, at + pad));
                at += w + pad * 2.0;
            }
            // A line break that's selected too shows as a little more.
            let more = if sel.start <= to && sel.end > to && self.rows.get(n + 1).is_none_or(|r| r.0 as usize > to) { high * 0.2 } else { 0.0 };
            if let Some((b, e)) = lit.or((more > 0.0).then_some((at, at))) { p.rect([b, top, e - b + more, end - top], 0.0, select); }
            for (l, s, x) in later {
                let base = base - s.lift;
                p.text(&l, s.style, x, base, s.color);
                let thin = (high / 22.0).round().max(1.0);
                if s.under { p.rect([x, (base + tall * 0.1).round(), l.width, thin], 0.0, [s.color[0], s.color[1], s.color[2], s.color[3] / 2]); }
                if s.gone { p.rect([x, (base - tall * 0.22).round(), l.width, thin], 0.0, s.color); }
            }
        }
    }

    /// The files that are named at a point from its corner.
    pub fn files_at(&self, x: f32, y: f32) -> Vec<usize> {
        if y < 0.0 || y >= self.high() { return vec![]; }
        let n = self.line_at(y);
        self.spots.borrow().iter().filter(|s| s.0 == n && x >= s.1 && x < s.2).map(|s| s.3).collect()
    }
    pub fn file(&self, i: usize) -> &str { &self.text[self.files[i].clone()] }
    /// The line of it that's named along with it.
    pub fn line_of(&self, i: usize) -> Option<u32> { crate::paths::line_after(&self.text[self.files[i].end..]) }
    /// Those that were painted.
    pub fn seen(&self) -> Vec<usize> { let mut v: Vec<usize> = self.spots.borrow().iter().map(|s| s.3).collect(); v.dedup(); v }
    /// A line below one of them, from the corner.
    pub fn below(&self, i: usize) -> Vec<[f32; 4]> {
        let thin = (self.set.high / 22.0).round().max(1.0);
        self.spots.borrow().iter().filter(|s| s.3 == i).map(|s| { let q = self.row(s.0); [s.1, (q.0 + q.1 / 2.0 + self.set.high * 0.31).round(), s.2 - s.1, thin] }).collect()
    }
    /// Where the line is that this link begins on, and how high that is.
    pub fn link_row(&self, n: u16) -> (f32, f32) {
        let mut from = 0;
        for s in &self.spans { if s.link == n { break; } from = s.to; }
        let q = self.row(self.rows.partition_point(|r| r.1 <= from).min(self.rows.len().saturating_sub(1)));
        (q.0, q.1)
    }
    /// The link at a point from its corner, and where that is on its line.
    pub fn link_at(&self, x: f32, y: f32) -> Option<(u16, [f32; 4])> {
        if y < 0.0 || y >= self.high() { return None; }
        let (n, q) = (self.line_at(y), self.row(self.line_at(y)));
        self.links.borrow().iter().find(|l| l.0 == n && x >= l.1 && x < l.2).map(|l| (l.3, [l.1, q.0, l.2 - l.1, q.1]))
    }
    /// Whether a point from its corner is on it, and on which link of those that were painted, or 0.
    pub fn on(&self, x: f32, y: f32) -> Option<u16> {
        if x < -2.0 || x > self.wide + 2.0 || y < 0.0 || y >= self.high() { return None; }
        let n = self.line_at(y);
        Some(self.links.borrow().iter().find(|l| l.0 == n && x >= l.1 && x < l.2).map_or(0, |l| l.3))
    }
    /// The byte nearest to a point from its corner, and the link that's right there.
    pub fn at(&self, p: &mut Painter, x: f32, y: f32) -> (usize, u16) {
        if self.rows.is_empty() { return (0, 0); }
        let n = self.line_at(y).min(self.rows.len() - 1);
        let (from, to) = (self.rows[n].0 as usize, self.rows[n].1 as usize);
        let inside = y >= 0.0 && y < self.high();
        let (mut at, mut best, mut link) = (0.0, (f32::MAX, from), 0);
        for (r, s) in parts(&self.spans, from..to) {
            if let Some(t) = self.thing(&s) { for (b, gx) in [(r.start, at), (r.end, at + t.w)] { let d = (gx - x).abs(); if d < best.0 { best = (d, b); } } if inside && x >= at && x < at + t.w { link = s.link; } at += t.w; continue; }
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
    fn things_in_a_line_have_room() {
        let mut p = painter();
        let s = format!("一二{THING}三四五六七八九");
        let shot = Rc::new(crate::pics::Shot { id: 1, file: "/f.svg".into(), w: 1, h: 1, any: true });
        let thing = Thing { what: What::Fig(Rc::new(Fig { shot, w: 1.0, h: 1.0, down: 0.0 })), w: 40.0, up: 30.0, down: 12.0, said: "$x$".into() };
        let v = vec![Span::new(6, PLAIN, INK), Span { thing: 1, ..Span::new(9, PLAIN, INK) }, Span::new(s.len(), PLAIN, INK)];
        let r = Rich::with(&mut p, s.clone(), v, vec![thing], 100.0, Set { high: 22.0, pad: 0.0, round: 0.0 });
        // Only its own line is higher.
        assert!(r.rows() == 2 && r.high() > 22.0 + 42.0 && r.high() < 22.0 + 52.0, "{} {}", r.rows(), r.high());
        r.paint(&mut p, 0.0, 0.0, 0..s.len(), INK);
        let q = r.put.borrow()[0].1;
        assert!(q[2..] == [40.0, 42.0] && q[1] >= 0.0 && q[1] + q[3] <= r.high() - 22.0 + 0.5, "{q:?}");
        assert_eq!((r.at(&mut p, q[0] + 5.0, 20.0).0, r.at(&mut p, q[0] + 35.0, 20.0).0, r.at(&mut p, 0.0, r.high() - 5.0).0 > 9), (6, 9, true));
        assert_eq!((r.said(0..s.len()), r.said(3..9)), ("一二$x$三四五六七八九".into(), "二$x$".into()));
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
