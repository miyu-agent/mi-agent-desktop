//! What a turn looks like: its message, the line of time with its steps, the answer, and what came of it. Each part is laid out once
//! and kept for as long as nothing in it changes, in pixels from its own corner.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

use qingqi::el::{Color, Cut, fit};
use qingqi::font::Style;
use qingqi::paint::{Line, Painter};

use crate::changes::{LETTER, ink_of};
use crate::git::How;
use crate::figs::{Figs, Ink, Kind as Draws, Now};
use crate::look::{Look, Nums, Set, Tone, a, mix, over};
use crate::md::{self, Block, Tint};
use crate::pics::{Net, Pics, Shot, is_far};
use crate::rich::{self, Chip, THING, Thing, Rich, Span, What, plain};
use crate::sides::{FILES, PICS, Row, Seen, rows};
use crate::signs::Sign;
use crate::say::{self, SEP};
use crate::talk::{File, From, Kind, Part, State, Step, Tell, Turn, span};
use crate::turns::{Item, Made};
use crate::words::{known, tr};

/// What a press on something in the conversation does.
#[derive(Clone, PartialEq, Debug)]
pub enum Act { /** To the message that's named above the text. */ Asked, /** To what a sign for a note says, or back, in this part. */ Jump(u32, Box<str>), /** The steps of a part are shown or not. */ Group(u32), /** So is everything about one of them. */ Step(u32, u32), Link(Box<str>), Copy(Rc<str>), /** A picture, as large as there's room for. */ Show(std::path::PathBuf), /** One from the net. */ Fetch(Box<str>), /** Something that's folded, or the source of a diagram. */ Turn(u64), /** A file that's opened with the program for it. */ File(std::path::PathBuf), /** One at a line of it. */ Line(std::path::PathBuf, u32), /** The folder one is in. */ Place(std::path::PathBuf), /** How the files of a turn have changed: that one, or all. */ Diff(Option<u32>), /** All of what came in from elsewhere: the part, and which of that. */ Note(u32, u32), CopyAsk, CopyTurn, Undo, /** Has the message answered once more. */ Redo, Edit, Again, Model }
/// Whether something pressed is all there is to one that's open, or what's seen of it while it isn't.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Body { No, Shut, Open }
/// Something that can be pressed.
pub struct Hit { pub at: [f32; 4], pub act: Act, pub hint: &'static str, /** Which sign it has, how large, where, and its colour otherwise and under the pointer. Without the first it's only there under the pointer. */ pub sign: Option<(Sign, [f32; 4], Option<Color>, Color)>, /** Behind it under the pointer. */ pub over: Color, pub round: f32, /** Only there while the pointer is on the part it's in. */ pub shy: bool, /** All that belongs to something that's open, or what's seen of it while it isn't. There's text on it that can be selected as well. */ pub body: Body }
pub enum Put {
    /// Text that can be selected. `lead` is what's before it when it's copied from its start, and `next` what's between it and what follows.
    Text { at: [f32; 2], ord: u64, rich: Rich, lead: String, next: &'static str, /** It says what a press beside it does as well, and is brighter while the pointer is there. */ soft: bool },
    /// A line that can't. `soft` is brighter while the pointer is on its step.
    Label { at: [f32; 2], line: Rc<Line>, style: Style, color: Color, soft: bool },
    /// One that a light runs along.
    Glow { at: [f32; 2], line: Rc<Line>, style: Style },
    Fill { at: [f32; 4], round: f32, color: Color },
    Sign { at: [f32; 4], sign: Sign, color: Color },
    /// A sign that's filled: its outline.
    Logo { at: [f32; 4], d: &'static str, color: Color },
    Shot { at: [f32; 4], shot: Rc<Shot>, round: f32 },
    /// One that comes and goes.
    Breath { at: [f32; 2], line: Rc<Line>, style: Style, color: Color },
    /// One that turns.
    Spin { at: [f32; 4], color: Color },
    /// How long something has been going on, and what follows.
    Clock { at: [f32; 2], since: Instant, tail: String, style: Style, color: Color },
    /// The numbers of lines, which end at `at` across and begin there from above. For each: the row it's on, the number, and the line it is in the file as it is now, which is `file` unless it's what is being read.
    Gutter { at: [f32; 2], high: f32, rows: usize, lines: Vec<(u32, u32, u32)>, file: Option<Rc<std::path::Path>>, style: Style, color: Color },
    /** What became of a line, beside it: its row, and the sign. `at` is the middle of the column. */ Marks { at: [f32; 2], high: f32, lines: Vec<(u32, char)>, style: Style, new: Color, old: Color },
    /// Text in a place that scrolls. Which one it is outlasts what's laid out.
    Pane { at: [f32; 4], id: u64, ord: u64, rich: Rich },
}
impl Put {
    fn y(&mut self) -> &mut f32 {
        match self {
            Put::Text { at, .. } | Put::Label { at, .. } | Put::Glow { at, .. } | Put::Breath { at, .. } | Put::Clock { at, .. } | Put::Gutter { at, .. } | Put::Marks { at, .. } => &mut at[1],
            Put::Fill { at, .. } | Put::Sign { at, .. } | Put::Logo { at, .. } | Put::Shot { at, .. } | Put::Spin { at, .. } | Put::Pane { at, .. } => &mut at[1],
        }
    }
}
/// Only the end of something is in sight, which moves up as more is written: how much of it is above, where the first line begins that's there as a whole, and how high one is.
pub struct Tail { pub id: u64, pub past: f32, pub from: f32, pub line: f32 }
/// What a chunk is only shown as far as. All steps of a part open together, and what there is to one of them opens within that.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fold { No, /** It takes its place slowly when it's new. */ Grows, Steps, Body(u32), /** What's there while that isn't: the end of a thought, or that a command goes on. */ Shut(u32), /** All of what came in from elsewhere, of which only a line is there otherwise. */ Note(u32) }
impl Fold {
    /// Which of a part's folds it is.
    pub fn key(self) -> u32 { match self { Fold::Body(j) => j * 2 + 1, Fold::Shut(j) => j * 2 + 2, Fold::Note(j) => 1 << 20 | j * 2 + 1, _ => 0 } }
    pub fn is_steps(self) -> bool { matches!(self, Fold::Steps | Fold::Body(_) | Fold::Shut(_)) }
}
/// Whether all there is to a step is to be seen. Thoughts may be from the beginning, and then a press closes one.
pub fn is_wide(s: &Step, set: &Set) -> bool { s.open != (s.kind == Kind::Think && set.own.whole) }
/// Whether something is there while a step isn't open.
pub fn has_shut(s: &Step, set: &Set, n: &Nums) -> bool { !is_wide(s, set) && if s.kind == Kind::Think { n.think >= 1.0 && !s.text.trim().is_empty() } else { shows(s) || has_command(s) && n.lines >= 1.0 || has_out(s, n) } }
/// There's a command that isn't its title.
fn has_command(s: &Step) -> bool { !s.command.is_empty() && s.state != State::Prepares && s.kind != Kind::Agent }
/// The end of what it wrote is there as well.
fn has_out(s: &Step, n: &Nums) -> bool { n.outs >= 1.0 && s.kind == Kind::Command && !s.text.trim().is_empty() && s.state != State::Cut }
/// There are pictures that belong to it, once it's over.
fn shows(s: &Step) -> bool { !s.pics.is_empty() && s.state == State::Done }
/// Others may still follow these steps.
pub fn goes_on(t: &Turn, part: usize, live: bool) -> bool { live && part + 1 == t.parts.len() || matches!(&t.parts[part], Part::Steps { v, .. } if v.iter().any(Step::is_on)) }
pub struct Chunk { of: u64, /** Which part of the turn it's of. */ pub part: u32, /** Which of that part's. */ pub sub: u32, pub h: f32, pub puts: Vec<Put>, pub hits: Vec<Hit>, pub fold: Fold, /** Where the links of its texts lead to, with the text's number. */ pub links: Vec<(u64, Box<str>)>, /** The pages that signs in it stand for, as far as somebody is to be asked what they're called. */ pub pages: Vec<Box<str>>, /** The link that's all there is of it, and that may be shown with what's known of its page. */ pub card: Option<Box<str>>, /** That's so by now. */ pub full: bool, /** It isn't before the answer is over, and nobody is asked about it. */ pub waits: bool, /** An answer begins with it. */ pub answer: bool, /** It's a title, and an address calls it that. */ pub title: Option<Box<str>>, /** It's what the user said: from where to where that is, in pixels. */ pub asks: Option<[f32; 2]>, pub tail: Option<Tail> }

/// Everything that how things are laid out depends on.
pub struct Way<'a> { /** They're only to be read: nothing can be taken back or asked again. */ pub plain: bool, pub p: &'a mut Painter, /** Pixels per point. */ pub k: f32, /** In pixels. */ pub w: f32, pub look: &'a Look, pub tone: &'a Tone, pub set: &'a Set, pub pics: &'a Pics, pub figs: &'a Figs, /** Where the session is. */ pub dir: &'a std::path::Path, /** Which files of the turn are only gone because earlier ones had made them. */ pub temp: &'a [usize], /** How thoughts look: all of it as small and as dark. */ pub calm: &'a (Look, Tone), /** Links that stay as signs for now, as what's known of them has come late and would move what's read. */ pub still: &'a [Box<str>] }
/// The same with everything in it as small and as dark as what's said beside the steps.
pub fn calm(l: &Look, t: &Tone) -> (Look, Tone) { (Look { t1: l.t4, t2: l.t4, t3: l.t4, ..*l }, Tone { ink: t.faint, dim: t.faint, link: t.faint, ..*t }) }
impl Way<'_> {
    fn ink(&self) -> Ink { Ink { ink: self.tone.ink, view: self.tone.view, accent: self.tone.accent } }
    /// On the ground that code has.
    fn drawn(&self) -> Ink { Ink { view: over(self.tone.view, self.tone.code), ..self.ink() } }
    fn is(&self, k: Draws, s: &str) -> u8 { match self.figs.get(k, s, if k == Draws::Diagram { self.drawn() } else { self.ink() }) { Now::Waits => 1, Now::Here(_) => 2, Now::Bad(_) => 3 } }
    fn marks(&self, w: &md::Words) -> u64 {
        let chips = w.marks.iter().filter(|m| m.1.chip).fold(0, |n: u64, (_, m)| n.rotate_left(5) ^ hash(&self.pics.cards.get(&w.links[m.link as usize - 1]).map(|c| (c.name.clone(), c.icon.clone()))));
        chips ^ w.marks.iter().filter(|m| m.1.math).fold(0, |n, (r, _)| n * 4 + self.is(Draws::Inline, &w.text[r.clone()]) as u64)
    }
    /// Changes with the pictures in an answer, as they're now.
    fn state(&self, b: &Block) -> u64 {
        match b {
            Block::Pics(v) => hash(&v.iter().map(|(_, s)| (self.pics.net(s), self.pics.named(s, self.dir).map(|s| s.id))).collect::<Vec<_>>()),
            Block::Text(w) | Block::Title(_, w) => self.marks(w),
            Block::Notes(v) => v.iter().fold(0, |n, w| n.rotate_left(3) ^ self.marks(&w.1)),
            Block::Table { head, rows, .. } => rows.iter().flatten().chain(head).fold(0, |n, w| n.rotate_left(3) ^ self.marks(w)),
            Block::Math { text, done: true } => self.is(Draws::Math, text) as u64,
            Block::Code { text, done: true, .. } if is_diagram(b) => self.is(Draws::Diagram, text) as u64 + 8 * self.figs.is_open(hash(b)) as u64,
            // What's folded doesn't matter until it's shown.
            Block::Fold(t, v) => self.marks(t) ^ if self.figs.is_open(hash(b)) { v.iter().fold(1 << 40, |n: u64, b| n.rotate_left(1) ^ self.state(b)) } else { 0 },
            Block::Quote(v) | Block::Call(_, _, v) => v.iter().fold(0, |n: u64, b| n.rotate_left(1) ^ self.state(b)),
            Block::List(v) => v.iter().flat_map(|v| &v.1).fold(0, |n, b| n.rotate_left(1) ^ self.state(b)),
            _ => 0,
        }
    }
    fn ids(&self, s: &Step) -> Vec<Option<u64>> { if shows(s) { s.pics.iter().map(|p| self.pics.named(p, self.dir).map(|s| s.id)).collect() } else { vec![] } }
}

fn is_diagram(b: &Block) -> bool { matches!(b, Block::Code { lang, .. } if lang.eq_ignore_ascii_case("mermaid") || lang == "mmd") }

/// More of what a command wrote isn't laid out.
const MOST: usize = 200_000;

struct Pen<'a, 'b> { w: &'a mut Way<'b>, c: Chunk, ord: u64, /** Links at the end of a paragraph are signs, and how many of them come before those in here. */ chips: bool, asked: usize, /** It's nothing but a link. */ lone: Option<Lone>, /** It's a thought, and which one. */ calm: Option<u64> }
/// What a paragraph that's only a link is shown as: a sign for good, one until the answer is over, one for now, or all that's known of the page.
#[derive(Clone, Copy, PartialEq, Hash)]
enum Lone { Sign, Waits, Still, Card }
/// The pages of so many links in an answer are asked for what they're called.
const CHIPS: usize = 8;
/// A message with more lines than the first is folded up to as many as the second.
const LONG: (usize, usize) = (16, 10);

fn hash(v: &impl Hash) -> u64 { let mut h = DefaultHasher::new(); v.hash(&mut h); h.finish() }

/// Whether the steps of a part are shown: as the user wants, or until the answer begins.
pub fn is_open(t: &Turn, part: usize, live: bool, set: &Set) -> bool { let Part::Steps { open, .. } = &t.parts[part] else { return true }; open.unwrap_or(!set.tucks() || live && part + 1 == t.parts.len()) }

/// Where a part of a turn goes: the part, which of that, what it depends on, what it's shown as far as, and how it's laid out.
type Puts<'p, 'w> = dyn FnMut(&mut Way<'w>, u32, u32, u64, Fold, &mut dyn FnMut(&mut Pen)) + 'p;
/// Something that came in from elsewhere: a line of it, and the rest once that's wanted.
fn came<'w>(w: &mut Way<'w>, put: &mut Puts<'_, 'w>, t: &Turn, part: u32, sub: u32, s: &str, shown: bool) {
    let open = t.is_wide(part, sub);
    put(w, part, sub * 2, hash(&(1, s, open)), Fold::No, &mut |p| p.line(part, sub, s, open));
    if shown { put(w, part, sub * 2 + 1, hash(&(8, s)), Fold::Note(sub), &mut |p| p.rest(part, sub, s)); }
}
/// Lays out a turn. What hasn't changed is taken from `old`. `shown` says whether anything is to be seen of a part's steps, or of what there is to one of them, and `live` whether the turn is still going on.
pub fn turn(w: &mut Way, t: &Turn, last: bool, live: bool, waits: bool, shown: impl Fn(usize, Fold) -> bool, old: &[Rc<Chunk>]) -> Vec<Rc<Chunk>> {
    let mut out: Vec<Rc<Chunk>> = vec![];
    let mut next = 0;
    let mut put = |w: &mut Way, part: u32, sub: u32, of: u64, fold: Fold, f: &mut dyn FnMut(&mut Pen)| {
        // They mostly come in the order they had.
        let same = |c: &Rc<Chunk>| c.of == of && c.part == part;
        let i = if old.get(next).is_some_and(same) { Some(next) } else { old.iter().position(same) };
        if let Some(i) = i && old[i].sub == sub { next = i + 1; out.push(old[i].clone()); return; }
        let mut pen = Pen { w, c: Chunk { of, part, sub, h: 0.0, puts: vec![], hits: vec![], fold, links: vec![], pages: vec![], card: None, full: false, waits: false, answer: false, title: None, asks: None, tail: None }, ord: (part as u64) << 40 | (sub as u64) << 20, chips: false, asked: 0, lone: None, calm: None };
        f(&mut pen);
        out.push(Rc::new(pen.c));
    };
    let mine = t.id.is_some() && !w.plain;
    match &t.from {
        From::User { text, files } => put(w, 0, 0, hash(&(text, files.iter().map(|f| (&f.name, f.picture, f.src.as_ref().and_then(|p| w.pics.of(p)).map(|s| s.id))).collect::<Vec<_>>(), mine, w.figs.is_open(long(t.key, 0)))), Fold::No, &mut |p| p.asked(text, files, mine, 0.0, long(t.key, 0))),
        From::Woke(v) => for (i, s) in v.iter().enumerate() { came(w, &mut put, t, 0, i as u32, s, shown(usize::MAX, Fold::Note(i as u32))); },
        From::Nobody => {}
    }
    let (mut links, mut sheets) = (0, vec![]);
    for (i, part) in t.parts.iter().enumerate() {
        let n = i as u32 + 1;
        match part {
            Part::Say(s) => {
                let on = live && i + 1 == t.parts.len();
                let v = md::read(&if on { md::mend(s) } else { s.as_str().into() });
                let last = v.len();
                for (j, b) in v.iter().enumerate() {
                    // A link that may still go on isn't a sign yet.
                    let (from, chips) = (links, !w.plain && !(on && j + 1 == last));
                    let own = b.chips();
                    links += own;
                    // One that's all there is of a paragraph is shown with what's known of it, the first time.
                    let lone = if let Block::Text(w) = b && chips { w.lone() } else { None };
                    let lone = lone.map(|u| { let first = sheets.len() < SHEETS && !sheets.iter().any(|s| s == crate::cards::bare(u)); if first { sheets.push(crate::cards::bare(u).to_owned()); } if first && !live { w.pics.cards.recall(u); } (u, if !first { Lone::Sign } else if live { Lone::Waits } else if w.still.iter().any(|s| **s == *u) { Lone::Still } else { Lone::Card }) });
                    let known = lone.map(|(u, how)| (how, w.pics.cards.get(u).map(|c| (c.name.clone(), c.icon.clone(), c.picture.clone()))));
                    put(w, n, j as u32, hash(&(b, j == 0, j + 1 == last, w.state(b), chips && own > 0, known)), Fold::No, &mut |p| { (p.chips, p.asked, p.lone) = (chips, from, lone.map(|l| l.1)); p.answer(b, j == 0, j + 1 == last) });
                }
            }
            // What was said meanwhile is as far below an answer that it cut off as below one that's over.
            Part::User(s, f) => { let above = if i > 0 && !matches!(t.parts[i - 1], Part::User(..)) { 20.0 } else { 0.0 }; put(w, n, 0, hash(&(2, above as u8, s, f.iter().map(|f| (&f.name, f.src.as_ref().and_then(|p| w.pics.of(p)).map(|s| s.id))).collect::<Vec<_>>(), w.figs.is_open(long(t.key, n)))), Fold::No, &mut |p| p.asked(s, f, false, above, long(t.key, n))) }
            Part::Note { how: Tell::Woke, text, .. } => came(w, &mut put, t, n, 0, text, shown(i, Fold::Note(0))),
            Part::Note { how, text, .. } => put(w, n, 0, hash(&(how, text)), Fold::No, &mut |p| p.note(*how, known(text))),
            Part::Steps { v, span: s, .. } => {
                let (now, open) = (goes_on(t, i, live), is_open(t, i, live, w.set));
                // One step that's always there needs nothing that stands for it.
                if !now && !(open && v.len() == 1 && !w.set.tucks()) {
                    let line = say::steps(v, span(v, *s));
                    put(w, n, 0, hash(&(3, open, &line)), Fold::Grows, &mut |p| p.sum(i as u32, &line, open));
                }
                if shown(i, Fold::Steps) { for (j, s) in v.iter().enumerate() {
                    let (j, first, end) = (j as u32, j == 0, j + 1 == v.len());
                    let of = hash(&(4, s.kind, &s.title, &s.about, &s.command, (s.state, s.back), s.took.map(f32::to_bits), is_wide(s, w.set), first, end, now));
                    // Only a thought says something about itself before it's opened.
                    let of = if s.kind == Kind::Think { hash(&(of, &s.text)) } else { of } ^ hash(&s.since.map(|t| format!("{t:?}")));
                    put(w, n, j * 3 + 1, of, Fold::Steps, &mut |p| p.step(i as u32, j, s, first, end, now));
                    // What isn't to be there any more stays as it was until it's folded up.
                    let drawn = if s.kind == Kind::Think && ["<details", "```mermaid", "$", "\\(", "\\["].iter().any(|m| s.text.contains(m)) { w.figs.stamp() } else { 0 };
                    if shown(i, Fold::Shut(j)) { put(w, n, j * 3 + 2, hash(&(7, now, drawn, s.is_on(), &s.command, if s.kind == Kind::Think || has_out(s, &w.look.n) { &s.text } else { "" }, w.ids(s))), Fold::Shut(j), &mut |p| p.shut(t.key, i as u32, j, s, now)); }
                    if shown(i, Fold::Body(j)) { put(w, n, j * 3 + 3, hash(&(5, s.kind, &s.command, &s.text, s.state, w.ids(s), drawn)), Fold::Body(j), &mut |p| p.body(t.key, i as u32, j, s)); }
                } }
                put(w, n, 1 << 19, 5, Fold::No, &mut |p| p.c.h = p.px(10.0));
            }
        }
    }
    let n = t.parts.len() as u32 + 1;
    // The first step takes its place.
    if live && t.parts.is_empty() && !waits { put(w, n, 1, 6, Fold::No, &mut |p| p.first()); }
    if let Some(f) = &t.fail { 
        // Only the last one: sending an earlier one again would take what came after it away.
        let again = last && !w.plain && matches!(t.from, From::User { .. });
        put(w, n, 1, hash(&(&f.class, &f.title, &f.about, again)), Fold::No, &mut |p| p.fail(&f.title, &f.about, &f.class, again));
    }
    if let Some(m) = t.made.as_ref().filter(|m| !m.is_empty()) { let open = w.figs.is_open(rest_of(t.key)); put(w, n, 3, hash(&(m, open, w.temp)), Fold::No, &mut |p| p.made(m, t.key, open)); }
    if let Some(e) = t.end.as_ref().filter(|e| e.cut || !e.line.is_empty()) { let said = t.parts.iter().any(|p| matches!(p, Part::Say(_))); let again = mine && matches!(t.from, From::User { .. }); put(w, n, 2, hash(&(e.cut, &e.line, said, again)), Fold::No, &mut |p| p.end(&e.line, said, again)); }
    out
}

/// What a long message is known by when it's shown whole.
fn long(turn: u32, part: u32) -> u64 { hash(&("asked", turn, part)) }
/// Without the space before what stands for the rest.
fn trim(s: String) -> String { match s.strip_suffix('…') { Some(a) if a.ends_with(' ') => format!("{}…", a.trim_end()), _ => s } }
/// The line below an answer, and what it is with ever less in it: how fast it was goes first, then who the model is from, how much it took, and how long.
fn shorter(line: &str) -> Vec<String> {
    let mut v: Vec<String> = line.split(SEP).map(Into::into).collect();
    let mut out = vec![line.to_owned()];
    if v.len() < 3 { return out; }
    let mut say = |v: &[String]| { let s = v.join(SEP); if out.last() != Some(&s) { out.push(s); } };
    if v.last().is_some_and(|s| s.ends_with("tok/s")) { v.pop(); say(&v); }
    if let Some(n) = v[1].rfind('/') { v[1].drain(..=n); say(&v); }
    while v.len() > 2 { v.pop(); say(&v); }
    out
}
/// How many lines are new and gone, where there are some.
fn counts(n: (u32, u32), t: &Tone) -> Vec<(String, Color)> { [(n.0, '+', t.ok), (n.1, '−', t.bad)].into_iter().filter(|n| n.0 > 0).map(|(n, c, ink)| (format!("{c}{n}"), ink)).collect() }
/// What's at the end of a file's row: how many lines, or how large it is if it has none.
fn tail(f: &Item, t: &Tone) -> Vec<(String, Color)> { match (f.change.as_ref().and_then(|c| c.lines), f.size) { (Some(n), _) => counts(n, t), (None, Some(n)) => vec![(crate::paths::size(n), t.dim)], _ => vec![] } }
/// By which the files that aren't shown at once are unfolded.
pub fn rest_of(turn: u32) -> u64 { hash(&(turn, "made")) }
/// So many cards are there at once.
const CARDS: usize = 6;
/// What's known of a page, once it's enough for a card: what it's called and whether it has a picture, so that it's only once that something moves.
pub fn told_of(cards: &crate::cards::Cards, url: &str) -> Option<std::sync::Arc<crate::cards::Card>> { cards.get(url).filter(|c| !c.is_elsewhere(url) && !c.title.is_empty() && c.picture != crate::cards::Shot::Waits) }
/// So many links of an answer are shown with all that's known of them.
const SHEETS: usize = 3;

impl Pen<'_, '_> {
    fn px(&self, v: f32) -> f32 { v * self.w.k }
    fn style(&self, size: f32, bold: bool, mono: bool) -> Style { Style { size: (crate::look::whole(size, self.w.k) * self.w.k * 64.0) as i32, bold, mono } }
    fn base(&self) -> Style { self.style(self.w.look.t3, false, false) }
    fn text(&mut self, at: [f32; 2], rich: Rich, lead: String, next: &'static str) { let ord = self.ord; self.ord += 1; self.c.puts.push(Put::Text { at, ord, rich, lead, next, soft: false }); }
    /// Parts of one line, one after the other, that can be selected. Says how wide all of it is.
    fn parts(&mut self, v: &[(String, Style, Color)], x: f32, high: f32, soft: bool, next: &'static str) -> f32 {
        let mut n = 0;
        let spans = v.iter().map(|(s, st, c)| { n += s.len(); Span::new(n, *st, *c) }).collect();
        let r = Rich::new(self.w.p, v.iter().map(|v| v.0.as_str()).collect(), spans, f32::MAX, rich::Set { high, pad: 0.0, round: 0.0 });
        let wide = r.wide;
        self.text([x, 0.0], r, String::new(), next);
        if let Some(Put::Text { soft: s, .. }) = self.c.puts.last_mut() { *s = soft; }
        wide
    }
    fn wide(&mut self, s: &str, st: Style) -> f32 { self.w.p.line(s, st).width }
    /// As much of it as there's room for, in one line.
    fn cut(&mut self, s: &str, st: Style, room: f32, how: Cut) -> String { trim(fit(self.w.p, &s.replace('\n', " "), st, room, how).pop().unwrap_or_default()) }
    /// A line that's cut to its room. Says how wide it is.
    fn label(&mut self, s: &str, st: Style, color: Color, x: f32, y: f32, high: f32, room: f32) -> f32 {
        let s = self.cut(s, st, room, Cut::End);
        let line = self.w.p.line(&s, st);
        let wide = line.width;
        let (up, tall) = self.w.p.fonts.line(st);
        self.c.puts.push(Put::Label { at: [x, y + (high - tall) / 2.0 + up], line, style: st, color, soft: false });
        wide
    }
    /// What was just put there is brighter under the pointer.
    fn soft(&mut self) { if let Some(Put::Label { soft, .. }) = self.c.puts.last_mut() { *soft = true; } }
    fn sign(&mut self, sign: Sign, size: f32, x: f32, y: f32, high: f32, color: Color) { let s = self.px(size); self.c.puts.push(Put::Sign { at: [x, y + (high - s) / 2.0, s, s], sign, color }); }
    /// What a file is, where a sign would be. What isn't there any more is paler.
    fn logo(&mut self, p: &std::path::Path, size: f32, x: f32, y: f32, high: f32, gone: bool) {
        let o = crate::logo::of(p);
        let c = o.color(self.w.tone);
        let color = if gone { a(c, 0.55) } else { c };
        match o { crate::logo::Of::Sign(s) => self.sign(s, size, x, y, high, color), _ => { let s = self.px(size).round(); self.c.puts.push(Put::Logo { at: [x, y + ((high - s) / 2.0).round(), s, s], d: o.outline().unwrap(), color }); } }
    }
    /// A sign that's a letter, in the middle of its column. Returns what it's drawn with.
    /// The second one is for when no font has the first.
    fn glyph(&mut self, c: [char; 2], y: f32, high: f32) -> ([f32; 2], Rc<Line>, Style) {
        let st = self.style(self.w.look.t3, false, true);
        let mut line = |c: char| self.w.p.line(c.encode_utf8(&mut [0; 4]), st);
        let there = |l: &Rc<Line>| l.glyphs.first().is_some_and(|g| g.id != 0);
        let line = Some(line(c[0])).filter(there).or_else(|| Some(line(c[1])).filter(there)).unwrap_or_else(|| line('•'));
        // Many reach far out of the place they take up in a line, so it's what is drawn that's put in the middle.
        let (x, up) = line.glyphs.first().and_then(|g| self.w.p.fonts.draw(g.face, g.id, st.size, 0)).map_or((0.0, 0.0), |d| ((d.left as f32 + d.w as f32 / 2.0) * d.scale, (d.top as f32 - d.h as f32 / 2.0) * d.scale));
        ([(self.px(7.5).floor() + self.w.k.round().max(1.0) / 2.0 - x).round(), (y + high / 2.0 + up).round()], line, st)
    }
    /// A small button that's only a sign.
    fn button(&mut self, sign: Sign, x: f32, y: f32, act: Act, hint: &'static str, shy: bool) {
        let (s, t, i) = (self.px(28.0), self.w.tone, self.px(14.0));
        self.c.hits.push(Hit { at: [x, y, s, s], act, hint, sign: Some((sign, [x + (s - i) / 2.0, y + (s - i) / 2.0, i, i], Some(t.faint), t.ink)), over: t.over, round: self.px(self.w.look.r6), shy, body: Body::No });
    }

    /// Pictures beside each other, each no larger than that, and in as many rows as it takes. Says how high all of it is.
    fn shots(&mut self, v: &[Rc<Shot>], x: f32, y: f32, w: f32, (most, high): (f32, f32), end: bool) -> f32 {
        let l = *self.w.look;
        let (gap, round) = (self.px(8.0), self.px(l.r10));
        let mut rows: Vec<Vec<(Rc<Shot>, (f32, f32))>> = vec![];
        let mut used = f32::MAX;
        for s in v {
            // One that's drawn is as large as it says, but a small sign is still worth a look.
            let own = if s.any { (self.px(l.n.thumb) / s.h.max(1) as f32).max(self.w.k) } else { f32::MAX };
            let d = s.fit(most.min(w).min(s.w as f32 * own), high.min(s.h as f32 * own));
            if used + d.0 > w { rows.push(vec![]); used = 0.0; }
            used += d.0 + gap;
            rows.last_mut().unwrap().push((s.clone(), d));
        }
        let mut at = 0.0;
        for r in rows {
            let tall = r.iter().map(|s| s.1.1).fold(0.0, f32::max);
            let mut x = if end { x + w - r.iter().map(|s| s.1.0 + gap).sum::<f32>() + gap } else { x };
            for (s, d) in r {
                let q = [x.round(), (y + at).round(), d.0, d.1];
                self.c.hits.push(Hit { at: q, act: Act::Show(s.file.clone()), hint: tr("查看大图"), sign: None, over: [0; 4], round, shy: false, body: Body::No });
                self.c.puts.push(Put::Shot { at: q, shot: s, round });
                x += d.0 + gap;
            }
            at += tall + gap;
        }
        (at - gap).max(0.0)
    }
    fn of(&self, s: &Step) -> Vec<Rc<Shot>> { if shows(s) { s.pics.iter().filter_map(|p| self.w.pics.named(p, self.w.dir)).collect() } else { vec![] } }

    /// What the user wrote, at the right.
    fn asked(&mut self, text: &str, files: &[File], known: bool, above: f32, id: u64) {
        let (w, t, l) = (self.w.w, self.w.tone, *self.w.look);
        let most = (w * 0.78).min(self.px(620.0));
        let mut y = self.px(above);
        let from = y;
        let (mut shots, mut rest) = (vec![], vec![]);
        for f in files { match f.src.as_ref().and_then(|p| self.w.pics.of(p)) { Some(s) => shots.push(s), None => rest.push(f) } }
        let files = rest;
        if !shots.is_empty() { y += self.shots(&shots, w - most, y, most, (self.px(360.0), self.px(l.n.sent)), true) + self.px(6.0); }
        if !files.is_empty() {
            let (high, pad, gap, i) = (self.px(32.0), self.px(10.0), self.px(6.0), self.px(14.0));
            // From the right, and on to another line when there's no more room.
            let mut rows: Vec<Vec<(String, &File, f32)>> = vec![vec![]];
            let mut used = 0.0;
            for f in files {
                let st = self.base();
                let name = fit(self.w.p, f.said(), st, most - pad * 2.0 - i - gap, Cut::Middle).pop().unwrap_or_default();
                let wide = self.w.p.line(&name, st).width + pad * 2.0 + i + gap;
                if used + wide > most && used > 0.0 { rows.push(vec![]); used = 0.0; }
                used += wide + gap;
                rows.last_mut().unwrap().push((name, f, wide));
            }
            for r in rows {
                let mut x = w - r.iter().map(|f| f.2 + gap).sum::<f32>() + gap;
                for (name, f, wide) in r {
                    self.c.puts.push(Put::Fill { at: [x, y, wide, high], round: self.px(l.r10), color: t.soft });
                    if f.picture { self.sign(Sign::Pic, 14.0, x + pad, y, high, t.dim); } else { self.logo(std::path::Path::new(&f.name), 14.0, x + pad, y, high, false); }
                    let st = self.base();
                    self.label(&name, st, t.ink, x + pad + i + gap, y, high, f32::MAX);
                    if let Some(p) = f.src.as_ref().filter(|_| !f.picture) { self.c.hits.push(Hit { at: [x, y, wide, high], act: Act::File(p.as_path().into()), hint: "", sign: None, over: t.press, round: self.px(l.r10), shy: false, body: Body::No }); }
                    x += wide + gap;
                }
                y += high + gap;
            }
        }
        if !text.trim().is_empty() {
            let (px, py, st) = (self.px(16.0), self.px(10.0), self.base());
            let r = Rich::one(self.w.p, plain(text.trim_end()), st, t.ink, most - px * 2.0, self.px(l.t3 * 1.65));
            let (rows, open, small) = (r.rows(), self.w.figs.is_open(id), self.style(l.t4, false, false));
            let long = rows > LONG.0;
            let r = if long && !open { let s = r.text[..r.begins(LONG.1)].trim_end().to_owned(); Rich::one(self.w.p, s, st, t.ink, most - px * 2.0, self.px(l.t3 * 1.65)) } else { r };
            let more = if long { self.px(l.t4 * 1.9) } else { 0.0 };
            let word = if open { tr("收起").into() } else { tr!("⋮ 已省略 {} 行", rows - LONG.1.min(rows)) };
            let (bw, bh) = (r.wide.max(if long { self.wide(&word, small) } else { 0.0 }).ceil() + px * 2.0, r.high() + more + py * 2.0);
            self.c.puts.push(Put::Fill { at: [w - bw, y, bw, bh], round: self.px(l.r14), color: t.soft });
            if long {
                self.c.hits.push(Hit { at: [w - bw, y, bw, bh], act: Act::Turn(id), hint: "", sign: None, over: [0; 4], round: self.px(l.r14), shy: false, body: if open { Body::Open } else { Body::Shut } });
                self.label(&word, small, t.faint, w - bw + px, y + py + r.high() + self.px(2.0), more, f32::MAX);
                self.soft();
            }
            self.text([w - bw + px, y + py], r, String::new(), "\n\n");
            y += bh;
        }
        self.c.asks = Some([from, y]);
        let s = self.px(28.0);
        let mut x = w;
        if known { for (sign, act, hint) in [(Sign::Undo, Act::Undo, tr("撤回到此处")), (Sign::Pen, Act::Edit, tr("编辑后重新发送"))] { x -= s; self.button(sign, x, y, act, hint, true); } }
        if !text.is_empty() { self.button(Sign::Copy, x - s, y, Act::CopyAsk, tr("复制"), true); }
        self.c.h = y + self.px(28.0);
    }

    /// Something that isn't a step, in the same form.
    fn note(&mut self, how: Tell, s: &str) {
        let (t, l) = (self.w.tone, *self.w.look);
        let (i, x) = (self.px(14.0), self.px(LEFT));
        let st = self.style(l.t4, false, false);
        let r = Rich::one(self.w.p, plain(s), st, t.dim, self.w.w - x, self.px(l.t4 * 1.5));
        let high = (r.high() + self.px(8.0)).max(self.px(row(&l)));
        let top = (high - r.high()) / 2.0;
        let line = r.line();
        match how {
            Tell::Busy => self.c.puts.push(Put::Spin { at: [self.px(1.0), top + (line - i) / 2.0, i, i], color: t.dim }),
            _ => { let (s, c) = if how == Tell::Warn { (say::sign(Kind::Other, true), t.warn) } else { (say::DONE, t.dim) }; let (at, line, style) = self.glyph(s, top, line); self.c.puts.push(Put::Label { at, line, style, color: c, soft: false }); }
        }
        self.text([x, top], r, String::new(), "\n");
        self.c.h = high + self.px(8.0);
    }

    /// Something from elsewhere in one line, with what comes after it cut off. Once it's open only who it's from is there, and the rest is below.
    fn line(&mut self, part: u32, sub: u32, s: &str, open: bool) {
        let (t, l, w) = (self.w.tone, *self.w.look, self.w.w);
        let (x, high, st) = (self.px(LEFT), self.px(row(&l)), self.style(l.t4, false, false));
        let (sign, color) = match say::ended(s) { Some(false) => (say::sign(Kind::Other, true), t.bad), Some(true) => (say::DONE, t.dim), None => (say::DONE, t.dim) };
        let (at, line, style) = self.glyph(sign, 0.0, high);
        self.c.puts.push(Put::Label { at, line, style, color, soft: false });
        let one = plain(s.trim()).split_whitespace().collect::<Vec<_>>().join(" ");
        let more = s.trim().contains('\n') || self.wide(&one, st) > w - x - self.px(20.0);
        let (who, _) = split(s);
        let shown = if open && more { who.to_owned() } else { self.cut(&one, st, w - x - self.px(if more { 20.0 } else { 0.0 }), Cut::End) };
        let end = x + self.parts(&[(shown, st, t.dim)], x, high, more, "\n");
        if more { let i = self.px(12.0); self.c.hits.push(Hit { at: [0.0, 0.0, end + i + self.px(8.0), high], act: Act::Note(part, sub), hint: "", sign: Some((if open { Sign::Below } else { Sign::Right }, [end + self.px(6.0), (high - i) / 2.0, i, i], Some(t.faint), t.ink)), over: [0; 4], round: 0.0, shy: false, body: Body::No }); }
        self.c.h = high + if open { 0.0 } else { self.px(4.0) };
    }
    /// All of it.
    fn rest(&mut self, part: u32, sub: u32, s: &str) {
        let (t, l, x) = (self.w.tone, *self.w.look, self.px(LEFT));
        let r = Rich::one(self.w.p, plain(clip(split(s).1.trim_end()).0), self.style(l.t4, false, false), t.dim, self.w.w - x, self.px(l.t4 * 1.6));
        let h = r.high();
        self.text([x, 0.0], r, String::new(), "\n");
        self.c.h = (h + self.px(10.0)).ceil();
        self.body_of(Act::Note(part, sub), self.w.w, Body::Open);
    }

    /// A press on any of it does that, as far across as that.
    fn body_of(&mut self, act: Act, w: f32, body: Body) { let h = self.c.h; self.c.hits.insert(0, Hit { at: [0.0, 0.0, w, h], act, hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body }); }
    /// The steps in one line. It has no sign of its own, and an arrow only under the pointer.
    fn sum(&mut self, part: u32, line: &[(String, bool)], open: bool) {
        let (t, l) = (self.w.tone, *self.w.look);
        let (st, high) = (self.style(l.t4, false, false), self.px(row(&l)));
        // It isn't what was said, and so it's darker than that, and what follows its first words even more.
        let quiet = [if open { t.dim } else { mix(t.dim, t.faint, 0.45) }, t.faint];
        let (mut x, i) = (0.0, self.px(12.0));
        let room = self.w.w - i - self.px(8.0);
        let mut v = vec![];
        for (n, (s, bad)) in line.iter().enumerate() {
            if room - x < self.px(20.0) { break; }
            // What it was for may be long, and the numbers after it are wanted.
            let rest: f32 = if n == 0 { line[1..].iter().map(|s| self.w.p.line(&format!("{SEP}{}", s.0), st).width).sum() } else { 0.0 };
            // The point before what went wrong is like the others.
            let apart = *bad && n > 0 && !line[n - 1].1;
            if apart { x += self.wide(SEP, st); v.push((SEP.into(), st, quiet[1])); }
            let s = self.cut(&if n > 0 && !apart { format!("{SEP}{s}") } else { s.clone() }, st, (room - x - rest).max(self.px(60.0)), Cut::End);
            x += self.wide(&s, st);
            v.push((s, st, if *bad { mix(t.bad, t.dim, 0.25) } else { quiet[(n > 0) as usize] }));
        }
        let x = self.parts(&v, 0.0, high, true, if open { "\n" } else { "\n\n" });
        if open { self.c.hits.push(Hit { at: [0.0, 0.0, self.w.w, high], act: Act::Group(part), hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::No }); }
        self.c.hits.push(Hit { at: [0.0, 0.0, x + i + self.px(8.0), high], act: Act::Group(part), hint: "", sign: Some((if open { Sign::Below } else { Sign::Right }, [x + self.px(6.0), (high - i) / 2.0, i, i], None, t.ink)), over: [0; 4], round: 0.0, shy: false, body: Body::No });
        self.c.h = high;
    }

    /// The line that leads from one sign to the next: down to the sign, unless it's the first one, and from there to the end of this.
    fn rail(&mut self, from: f32, to: f32) { let (at, thin) = (self.px(7.5).floor(), self.w.k.round().max(1.0)); if to > from { self.c.puts.push(Put::Fill { at: [at, from, thin, to - from], round: 0.0, color: self.w.tone.rail }); } }

    /// A step: its sign, what it is, and what can be seen of it without opening it. `now` when others may still follow.
    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, part: u32, n: u32, s: &Step, first: bool, last: bool, now: bool) {
        let (t, l, w) = (self.w.tone, *self.w.look, self.w.w);
        let (left, row, st, mono) = (self.px(LEFT), self.px(row(&l)), self.style(l.t4, false, false), self.style(l.t4, false, true));
        let (think, on, bad) = (s.kind == Kind::Think, s.is_on(), s.state == State::Failed);
        let can = s.state != State::Prepares && !(think && s.text.trim().is_empty());
        let i = self.px(14.0);
        let at = [self.px(1.0), (row - i) / 2.0, i, i];
        if on && !think || s.back { self.c.puts.push(Put::Spin { at, color: t.dim }); }
        else {
            let (at, line, style) = self.glyph(say::sign(s.kind, bad), 0.0, row);
            self.c.puts.push(if on { Put::Breath { at, line, style, color: t.ink } } else { Put::Label { at, line, style, color: if bad { t.bad } else { t.dim }, soft: !bad } });
        }
        // What it's called, what it's about, how long it took and how much it was, with a point between them.
        // A command that nobody has said anything about is called what it is, unless it's there below.
        let line = s.command.trim_start().lines().next().unwrap_or("").trim_end();
        let bare = s.kind == Kind::Command && !s.told && s.state != State::Prepares && !line.is_empty() && l.n.lines < 1.0 && !is_wide(s, self.w.set);
        let line = if bare { plain(line) } else { String::new() };
        let title = if think { if on { tr("思考中") } else { tr("已思考") } } else if bare { &line } else { s.name() };
        let long = if s.back { tr("后台运行中").into() } else if !s.job.is_empty() { String::new() } else if s.state == State::Cut { tr("已中断").into() } else { s.took.filter(|t| !on && (think || *t >= 0.05)).map(say::took).unwrap_or_default() };
        let many = if think { say::tokens(&s.text) } else { String::new() };
        let after = [&long, &many].iter().filter(|s| !s.is_empty()).map(|s| format!("{SEP}{s}")).collect::<String>();
        let arrow = self.px(20.0);
        let rest = self.w.p.line(&after, st).width + if on { self.px(60.0) } else { 0.0 } + arrow;
        let mut x = left;
        // A time for something, unlike a file, is said in words.
        let (about_st, how) = if s.kind == Kind::Wait { (st, Cut::End) } else { (mono, Cut::Path) };
        let title = self.cut(title, st, w - x - rest, Cut::End);
        let wide = self.wide(&title, st);
        let about = if s.about.is_empty() || w - x - wide - rest <= self.px(40.0) { String::new() } else { let room = w - x - wide - rest - self.wide(SEP, st); self.cut(&s.about, about_st, room, how) };
        let dim = if bad { t.bad } else { t.dim };
        if on {
            let g = self.c.puts.len();
            x += self.label(&title, st, t.ink, x, 0.0, row, f32::MAX);
            if let Some(Put::Label { at, line, style, .. }) = self.c.puts.pop() { self.c.puts.insert(g, Put::Glow { at, line, style }); }
            if !about.is_empty() { x += self.label(SEP, st, t.faint, x, 0.0, row, f32::MAX); x += self.label(&about, about_st, dim, x, 0.0, row, f32::MAX); if !bad { self.soft(); } }
            let tail = if many.is_empty() { many } else { format!("{SEP}{many}") };
            if let Some(since) = s.since {
                x += self.label(SEP, st, t.faint, x, 0.0, row, f32::MAX);
                let (up, tall) = self.w.p.fonts.line(st);
                // It's laid out again whenever something is added to a thought, but not while a command runs.
                let wide = self.w.p.line(&(say::clock(since.elapsed().as_secs()) + &tail), st).width;
                self.c.puts.push(Put::Clock { at: [x, (row - tall) / 2.0 + up], since, tail, style: st, color: t.faint });
                x += wide;
            }
        } else {
            let mut v = vec![(title, st, if bad { t.bad } else { t.ink })];
            if !about.is_empty() { v.extend([(SEP.into(), st, t.faint), (about, about_st, dim)]); }
            if !after.is_empty() { v.push((after, st, t.faint)); }
            x += self.parts(&v, x, row, true, "\n");
        }
        let (mut y, mut far) = (row, 0f32);
        let wide = is_wide(s, self.w.set);
        if has_command(s) && l.n.lines >= 1.0 {
            let (r, _) = self.command(s);
            let h = r.high();
            far = left + r.wide;
            self.text([left, y - self.px(3.0)], r, String::new(), "\n");
            y += h - self.px(3.0);
        }
        // On whole pixels, so that the line has no gaps between one step and the next.
        let y = y.ceil();
        // The sign stands in a gap of that line.
        let gap = self.px(4.0);
        if !first { self.rail(0.0, at[1] - gap); }
        if !last || y > row || wide || has_shut(s, self.w.set, &l.n) { self.rail(at[1] + i + gap, y); }
        if can {
            let i = self.px(12.0);
            // What's open is all of one piece. Beside the others, a press folds up all of them, once they can be.
            if !wide && !now { self.c.hits.push(Hit { at: [0.0, 0.0, w, y], act: Act::Group(part), hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::No }); }
            if !wide && y > row { self.c.hits.push(Hit { at: [0.0, row, far, y - row], act: Act::Step(part, n), hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::Shut }); }
            self.c.hits.push(Hit { at: [0.0, 0.0, if wide { w } else { x + arrow }, if wide { y } else { row }], act: Act::Step(part, n), hint: "", sign: (!on || think).then_some((if wide { Sign::Below } else { Sign::Right }, [x + self.px(6.0), (row - i) / 2.0, i, i], wide.then_some(t.faint), t.ink)), over: [0; 4], round: 0.0, shy: false, body: Body::No });
        }
        self.c.h = y;
    }

    /// The lines of a command that are always there, and what comes after them.
    fn command<'s>(&mut self, s: &'s Step) -> (Rich, &'s str) {
        let l = *self.w.look;
        let (all, st, most) = (clip(&s.command).0, self.style(l.t4, false, true), l.n.lines as usize);
        // Only the title is there, and all of it once it's open.
        if most == 0 { return (Rich::one(self.w.p, String::new(), st, self.w.tone.dim, self.px(100.0), 0.0), all); }
        // It's darker than what the steps are called, as thoughts are.
        let (w, high, dim) = (self.w.w - self.px(LEFT), self.px(l.t4 * 1.6), if !is_wide(s, self.w.set) { self.w.tone.faint } else if s.state == State::Failed { self.w.tone.bad } else { self.w.tone.dim });
        let r = Rich::one(self.w.p, plain(all), st, dim, w, high);
        if r.rows() <= most { return (r, ""); }
        let (a, b) = all.split_at(r.begins(most));
        (Rich::one(self.w.p, plain(a.strip_suffix('\n').unwrap_or(a)), st, dim, w, high), b)
    }
    /// What's below a step while it isn't open: the newest of a thought, or how much of a command isn't there.
    fn shut(&mut self, turn: u32, part: u32, n: u32, s: &Step, now: bool) {
        let (t, l, w) = (self.w.tone, *self.w.look, self.w.w);
        let (left, st) = (self.px(LEFT), self.style(l.t4, false, false));
        let (mut y, mut far) = (0.0, 0f32);
        if s.kind == Kind::Think {
            // No more than could be seen of it is laid out. Where that begins changes seldom, and it's the beginning of a line.
            let begin = |one: usize| {
                let from = (s.text.len() / one).saturating_sub(1) * one;
                let from = (from..s.text.len()).find(|i| s.text.is_char_boundary(*i)).unwrap_or(0);
                (from, s.text[from..s.text.floor_char_boundary(from + one / 4)].find('\n').map(|i| from + i + 1).filter(|i| from > 0 && !s.text[*i..].trim().is_empty()))
            };
            // It's laid out again with all that comes, so then it's less of it, where that can begin with a line.
            let (much, few) = (begin(3000.max(l.n.think as usize * 300)), begin(1000.max(l.n.think as usize * 130)));
            let from = few.1.filter(|_| s.is_on()).unwrap_or(much.1.unwrap_or(much.0));
            // It may begin in the middle of some code.
            let code = from > 0 && s.text[..from].lines().filter(|l| l.trim_start().starts_with("```")).count() % 2 == 1;
            let said = format!("{}{}", if code { "```\n" } else { "" }, plain(s.text[from..].trim_end()));
            let v = md::read(&if s.is_on() { md::mend(&said) } else { said.as_str().into() });
            // It's laid out as when it's open, so that nothing in it moves when that begins or ends.
            let id = hash(&(turn, part, n));
            let above = self.px(3.0);
            let full = self.quiet(id, |p| p.blocks(&v, left, -above, w - left - p.px(10.0)));
            let line = self.px(l.t4 * 1.7);
            let (all, most) = ((full + self.px(7.0)).ceil(), line * l.n.think.floor());
            let (mut past, mut from) = (0.0, -above);
            if full > most + 1.0 {
                // It begins with a whole line. While more comes it's as high as it can be, whatever that line is.
                let top = full - above - most;
                let tops = self.c.puts.iter().flat_map(|p| match p { Put::Text { at, rich, .. } => (0..rich.rows()).map(|i| at[1] + rich.top(i)).collect(), Put::Pane { at, rich, .. } => (0..rich.rows()).map(|i| at[1] + rich.top(i)).take_while(|y| *y < at[1] + at[3]).collect(), _ => vec![] });
                let first = tops.filter(|y| *y >= top - 0.5).fold(f32::MAX, f32::min);
                let first = if first < full - above { first } else { top };
                past = (if s.is_on() { top } else { first } + above).floor();
                for p in &mut self.c.puts { *p.y() -= past; }
                from = first - past;
            }
            // Any of it opens all of it.
            (self.c.hits, self.c.links, self.c.pages) = (vec![], vec![], vec![]);
            self.c.tail = Some(Tail { id, past, from, line });
            y = all - past;
            far = w;
        } else {
            let shots = self.of(s);
            if !shots.is_empty() && l.n.thumb >= 1.0 { y += self.shots(&shots, left, 0.0, w - left, (self.px(l.n.thumb * 2.0), self.px(l.n.thumb)), false) + self.px(4.0); far = left; }
            let rest = self.command(s).1;
            if !rest.is_empty() && l.n.lines >= 1.0 {
                let (high, mono) = (self.px(l.t4 * 1.6), self.style(l.t4, false, true));
                let more = Rich::one(self.w.p, plain(rest), mono, t.dim, w - left, high).rows();
                far = far.max(left + self.label(&tr!("⋮ 已省略 {} 行", more), st, t.faint, left, y, high, w - left));
                y += high;
            }
            if has_out(s, &l.n) {
                let (high, mono) = (self.px(l.t4 * 1.6), self.style(l.t4, false, true));
                let used = if l.n.lines >= 1.0 { self.command(s).0.rows() } else { 0 };
                let most = (l.n.outs as usize).saturating_sub(used).max((l.n.outs as usize).div_ceil(2));
                let end = s.text.trim_end();
                let from = (end.len().saturating_sub(4096)..end.len()).find(|i| end.is_char_boundary(*i)).unwrap_or(0);
                let r = Rich::one(self.w.p, plain(&end[from..]), mono, t.faint, w - left, high);
                let rows = r.rows();
                let r = if rows > most { let at = r.begins(rows - most); let s = r.text[at..].to_owned(); Rich::one(self.w.p, s, mono, t.faint, w - left, high) } else { r };
                if used > 0 { y += high * 0.5; }
                let h = r.high();
                far = far.max(left + r.wide);
                self.text([left, y], r, String::new(), "\n");
                y += h;
            }
            y += self.px(5.0);
        }
        let y = y.ceil();
        // Beyond both ends while it moves.
        if self.c.tail.is_some() { self.rail(-y, 2.0 * y) } else { self.rail(0.0, y) }
        self.c.h = y;
        self.body_of(Act::Step(part, n), far, Body::Shut);
        if !now { self.c.hits.insert(0, Hit { at: [0.0, 0.0, w, y], act: Act::Group(part), hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::No }); }
    }

    /// All there is to a step: the whole thought, or what came out, after the rest of the command.
    fn body(&mut self, turn: u32, part: u32, n: u32, s: &Step) {
        let (t, l, w) = (self.w.tone, *self.w.look, self.w.w);
        let (left, st, mono) = (self.px(LEFT), self.style(l.t4, false, false), self.style(l.t4, false, true));
        let bad = s.state == State::Failed;
        let mut y = 0.0;
        if s.kind == Kind::Think {
            let said = plain(clip(s.text.trim_end()).0);
            let v = md::read(&if s.is_on() { md::mend(&said) } else { said.as_str().into() });
            y += self.quiet(hash(&(turn, part, n)), |p| p.blocks(&v, left, -p.px(3.0), w - left - p.px(10.0))) + self.px(7.0);
        } else {
            if s.kind != Kind::Agent && !s.command.is_empty() {
                let rest = self.command(s).1.to_owned();
                if !rest.is_empty() {
                    let r = Rich::one(self.w.p, plain(&rest), self.style(l.t4, false, true), if bad { t.bad } else { t.dim }, w - left, self.px(l.t4 * 1.6));
                    let h = r.high();
                    self.text([left, y], r, String::new(), "\n");
                    y += h;
                }
                y += self.px(5.0);
            }
            let shots = self.of(s);
            if !shots.is_empty() { y += self.shots(&shots, left, y, w - left, (w - left, self.px(l.n.picture)), false) + self.px(8.0); }
            let (px, py) = (self.px(12.0), self.px(9.0));
            let body = if !s.job.is_empty() { String::new() } else if s.kind == Kind::Agent && !s.command.is_empty() { format!("{}\n\n{}", s.command, s.text) } else { s.text.clone() };
            let (body, rest) = clip(body.trim_end());
            // A picture is all that came of it.
            if body.is_empty() && !shots.is_empty() { let y = y.ceil(); self.rail(0.0, y); self.c.h = y; return self.body_of(Act::Step(part, n), w, Body::Open); }
            y += self.px(2.0);
            let back = self.c.puts.len();
            let h = if body.is_empty() {
                let line = self.px(l.t4 * 1.6);
                self.label(if !s.job.is_empty() { tr("在右栏的“后台”中查看输出") } else if s.is_on() { tr("运行中") } else { tr("无输出") }, st, t.dim, left + px, y + py, line, f32::MAX);
                line
            } else {
                let r = Rich::one(self.w.p, plain(body), mono, if bad { t.bad } else { t.ink }, w - left - px * 2.0, self.px(l.t4 * 1.6));
                let (h, most) = (r.high(), self.px(l.n.output));
                let ord = self.ord;
                self.ord += 1;
                if h <= most { self.c.puts.push(Put::Text { at: [left + px, y + py], ord, rich: r, lead: String::new(), next: "\n", soft: false }); h }
                else { self.c.puts.push(Put::Pane { at: [left + px, y + py, w - left - px * 2.0, most], id: hash(&(turn, part, n)), ord, rich: r }); most }
            };
            let mut h = h + py * 2.0;
            if rest > 0 { let line = self.px(l.t4 * 1.6); self.label(&tr!("还有 {} KB 未显示", rest.div_ceil(1000)), st, t.faint, left + px, y + h - py + self.px(4.0), line, f32::MAX); h += line + self.px(4.0); }
            self.c.puts.insert(back, Put::Fill { at: [left, y, w - left, h], round: self.px(l.r10), color: t.code });
            y += h + self.px(8.0);
        }
        let y = y.ceil();
        self.rail(0.0, y);
        self.c.h = y;
        self.body_of(Act::Step(part, n), w, Body::Open);
    }
    /// What's laid out in there looks like a thought.
    fn quiet<R>(&mut self, id: u64, f: impl FnOnce(&mut Self) -> R) -> R {
        let old = (self.w.look, self.w.tone, self.calm.replace(id));
        (self.w.look, self.w.tone) = (&self.w.calm.0, &self.w.calm.1);
        let r = f(self);
        (self.w.look, self.w.tone, self.calm) = old;
        r
    }
    fn first(&mut self) { let (i, h) = (self.px(14.0), self.px(row(self.w.look))); self.c.puts.push(Put::Spin { at: [self.px(1.0), (h - i) / 2.0, i, i], color: self.w.tone.dim }); self.c.h = h; }

    fn fail(&mut self, title: &str, about: &str, class: &str, again: bool) {
        let (t, l, x) = (self.w.tone, *self.w.look, self.px(26.0));
        let (st, mono) = (self.base(), self.style(l.t4, false, true));
        let mut y = self.px(2.0);
        let r = Rich::one(self.w.p, plain(title), st, t.bad, self.w.w - x, self.px(l.t3 * 1.5));
        self.sign(Sign::Bad, 16.0, 0.0, y, r.line(), t.bad);
        let h = r.high();
        self.text([x, y], r, String::new(), "\n");
        y += h;
        if !about.is_empty() {
            let r = Rich::one(self.w.p, plain(clip(about).0), mono, t.dim, self.w.w - x, self.px(l.t4 * 1.5));
            y += self.px(2.0);
            let h = r.high();
            self.text([x, y], r, String::new(), "\n");
            y += h;
        }
        if class == "context_too_long" {
            let r = Rich::one(self.w.p, tr("可压缩或清空上下文，或换用窗口更大的模型").into(), self.style(l.t4, false, false), t.dim, self.w.w - x, self.px(l.t4 * 1.6));
            y += self.px(4.0);
            let h = r.high();
            self.text([x, y], r, String::new(), "\n");
            y += h;
        }
        y += self.px(10.0);
        let (mut at, high) = (x, self.px(l.h36));
        for (s, act) in [(tr("重新发送"), Act::Again), (tr("更换模型"), Act::Model)].into_iter().skip(!again as usize) {
            let w = self.w.p.line(s, st).width + self.px(28.0);
            let r = [at, y, w, high];
            self.c.puts.push(Put::Fill { at: r, round: self.px(l.r10), color: t.soft });
            self.label(s, st, t.ink, at + self.px(14.0), y, high, f32::MAX);
            self.c.hits.push(Hit { at: r, act, hint: "", sign: None, over: t.over, round: self.px(l.r10), shy: false, body: Body::No });
            at += w + self.px(8.0);
        }
        self.c.h = y + high + self.px(6.0);
    }
    /// The files that were written: a card with a line for each, in the order they have at the right, and one for all of them.
    fn made(&mut self, m: &Made, turn: u32, open: bool) {
        let (t, l) = (self.w.tone, *self.w.look);
        let (st, small) = (self.base(), self.style(l.t4, false, false));
        let w = self.w.w;
        let (pad, row, b) = (self.px(12.0), self.px(l.t3 * 1.5 + 15.0).round(), self.px(28.0));
        let y0 = self.px(4.0);
        let mut y = y0;
        let mut later = vec![];
        let temp = self.w.temp;
        let all: Vec<usize> = crate::leaf::order(m, self.w.dir).into_iter().filter(|i| !temp.contains(i)).collect();
        let many = all.len() > 1;
        // One more takes no more room than saying that there's one more.
        let shown = if all.len() > CARDS + 1 && !open { CARDS } else { all.len().min(200) };
        let end = w - pad;
        // How wide what's at the end of a row is at most, and the letter after that.
        let mut cols = [0f32; 2];
        for f in all[..shown].iter().map(|i| &m.items[*i]) { cols[0] = cols[0].max(self.tail(&tail(f, t), small)); if f.change.is_some() { cols[1] = self.px(LETTER + 8.0); } }
        if many {
            let word = if m.trees.is_some() { tr!("改动了 {} 个文件", all.len()) } else { tr!("写入了 {} 个文件", all.len()) };
            self.label(&word, st, t.ink, pad, y, row, w * 0.6);
            let lines = all.iter().filter_map(|i| m.items[*i].change.as_ref()?.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1)).map(|n| counts(n, t)).unwrap_or_default();
            let end = end - cols[1];
            let n = self.ends(&lines, end, y, row);
            if m.trees.is_some() {
                let s = "Diff";
                let bw = self.wide(s, small) + self.px(16.0);
                let x = if n > 0.0 { end - n - self.px(6.0) - bw } else { end + cols[1] + self.px(8.0) - bw };
                self.label(s, small, t.dim, x + self.px(8.0), y, row, f32::MAX);
                self.c.hits.push(Hit { at: [x, y + (row - b) / 2.0, bw, b], act: Act::Diff(None), hint: tr("查看全部改动"), sign: None, over: t.over, round: self.px(l.r6), shy: false, body: Body::No });
            }
            y += row;
            later.push(Put::Fill { at: [pad, y, w - pad * 2.0, self.px(1.0).round().max(1.0)], round: 0.0, color: t.line });
            y += self.px(4.0);
        }
        for i in &all[..shown] { self.file(&m.items[*i], *i, cols, w, y, row); y += row; }
        if all.len() > CARDS + 1 {
            let said = if open { tr("收起").into() } else { tr!("另外 {} 个文件", all.len() - CARDS) };
            self.label(&said, small, t.dim, pad + self.px(26.0), y, row, f32::MAX);
            let s = self.px(12.0);
            self.c.hits.push(Hit { at: [0.0, y, w, row], act: Act::Turn(rest_of(turn)), hint: "", sign: Some((if open { Sign::Below } else { Sign::Right }, [pad + self.px(2.0), y + (row - s) / 2.0, s, s], Some(t.faint), t.ink)), over: t.over, round: self.px(l.r12), shy: false, body: Body::No });
            y += row;
        }
        if !temp.is_empty() { self.label(&tr!("已清理的临时文件 {} 个", temp.len()), small, t.dim, if all.is_empty() { pad } else { pad + self.px(26.0) }, y, row, w - pad * 2.0); y += row; }
        if many { y += self.px(4.0); }
        let ground = Put::Fill { at: [0.0, y0, w, y - y0], round: self.px(l.r14), color: t.code };
        self.c.puts.splice(0..0, std::iter::once(ground).chain(later));
        self.c.h = y + self.px(6.0);
    }
    /// How wide what's at the end of a row is.
    fn tail(&mut self, v: &[(String, Color)], st: Style) -> f32 { v.iter().map(|s| self.wide(&s.0, st)).sum::<f32>() + self.px(6.0) * v.len().saturating_sub(1) as f32 }
    /// Puts it there, up to `end`. Says how wide it is.
    fn ends(&mut self, v: &[(String, Color)], end: f32, y: f32, high: f32) -> f32 {
        let st = self.style(self.w.look.t4, false, false);
        let all = self.tail(v, st);
        let mut x = end - all;
        for (s, c) in v { x += self.label(s, st, *c, x, y, high, f32::MAX) + self.px(6.0); }
        all
    }
    /// A file that a turn has written: what it is and where, how it changed, and by how much. The numbers are its `n`th place among all, and `cols` is how much room the ends of the rows need.
    fn file(&mut self, f: &Item, n: usize, cols: [f32; 2], w: f32, y: f32, high: f32) {
        let (t, l) = (self.w.tone, *self.w.look);
        let (pad, st, small) = (self.px(12.0), self.base(), self.style(l.t4, false, false));
        let dir = self.w.dir.to_path_buf();
        let place = f.path.parent().filter(|d| *d != dir).map(|d| d.strip_prefix(&dir).map_or_else(|_| crate::keep::short(&d.to_string_lossy()), |d| d.to_string_lossy().into_owned())).unwrap_or_default();
        // What it was called before comes first.
        let was = f.change.as_ref().filter(|c| c.how == How::Moved).and_then(|c| { let (a, b) = (std::path::Path::new(c.was.as_ref()?), std::path::Path::new(&c.path)); Some(if a.parent() == b.parent() { a.file_name()?.to_string_lossy().into_owned() } else { a.to_string_lossy().into_owned() }) });
        let place = match was { Some(w) if place.is_empty() => format!("← {w}"), Some(w) => format!("← {w}  {place}"), None => place };
        let name = f.path.file_name().map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let gone = f.size.is_none();
        let how = f.change.as_ref().map(|c| c.how);
        // However it's come to, how it has changed is what's shown, if there's something to be seen of that.
        let diff = crate::leaf::differs(f);
        let act = Act::Diff(Some(n as u32));
        let hint = if diff { "Diff" } else { tr("打开") };
        self.c.hits.push(Hit { at: [0.0, y, w, high], act: act.clone(), hint, sign: None, over: t.over, round: self.px(l.r12), shy: false, body: Body::No });
        let i = self.px(16.0);
        self.logo(&f.path, 16.0, pad, y, high, gone);
        let (b, end) = (self.px(28.0), w - pad);
        if let Some(h) = how {
            let (c, st) = (self.px(LETTER), self.style(l.t4, false, true));
            let s = h.letter();
            let sw = self.wide(s, st);
            self.label(s, st, ink_of(h, &t), end - (c + sw) / 2.0, y, high, f32::MAX);
            // The letter stands for a word.
            self.c.hits.push(Hit { at: [end - c - self.px(4.0), y + (high - b) / 2.0, c + self.px(8.0), b], act, hint: h.word(), sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::No });
        }
        let end = end - cols[1];
        self.ends(&tail(f, t), end, y, high);
        let mut stop = end - cols[0] - self.px(10.0);
        stop -= b;
        if !gone { self.button(Sign::Dir, stop, y + (high - b) / 2.0, Act::Place(f.path.clone()), tr("打开所在目录"), true); }
        // A web page is made to be looked at.
        if !gone && crate::webview::is_page(&f.path) { stop -= b; self.button(Sign::Web, stop, y + (high - b) / 2.0, Act::File(f.path.clone()), tr("打开网页"), true); }
        let mut x = pad + i + self.px(10.0);
        let place_w = self.wide(&place, small).min((stop - x) * 0.45);
        let n = self.cut(&name, st, (stop - x - place_w - self.px(18.0)).max(self.px(56.0)), Cut::Middle);
        x += self.label(&n, st, if gone { t.dim } else { t.ink }, x, y, high, f32::MAX) + self.px(10.0);
        let room = stop - x - self.px(8.0);
        if room > self.px(24.0) { let s = self.cut(&place, small, room, Cut::Path); self.label(&s, small, t.dim, x, y, high, f32::MAX); }
    }
    fn end(&mut self, line: &str, said: bool, again: bool) {
        let (t, st, high) = (self.w.tone, self.style(self.w.look.t4, false, false), self.px(28.0));
        let room = self.w.w - self.px(64.0);
        let line = if line.is_empty() { tr("已中断") } else { line };
        // As many of its parts as there's room for, each of them whole.
        let line = shorter(line).into_iter().find(|s| self.w.p.line(s, st).width <= room).unwrap_or_else(|| self.cut(line, st, room, Cut::End));
        let mut x = self.parts(&[(line, st, t.faint)], 0.0, high, false, "\n\n") + self.px(4.0);
        if said { self.button(Sign::Copy, x, 0.0, Act::CopyTurn, tr("复制回答"), false); x += high; }
        if again { self.button(Sign::Again, x, 0.0, Act::Redo, tr("重新运行"), false); }
        self.c.h = high;
    }

    // ---------- What's written in Markdown ----------

    fn answer(&mut self, b: &Block, first: bool, last: bool) {
        self.c.answer = first;
        if let Block::Title(_, w) = b { self.c.title = Some(crate::paths::slug(&w.text).into()); }
        // Above a title there's more room than below what's before it.
        let above = if first { 0.0 } else { match b { Block::Title(1..=2, _) => 9.0, Block::Title(..) => 7.0, _ => 0.0 } };
        let y = self.px(above);
        let h = match (b, self.lone) { (Block::Text(w), Some(how)) => self.alone(w, how, y), _ => self.block(b, 0.0, y, self.w.w) };
        self.c.h = y + h + self.px(if last { 12.0 } else { 11.0 });
    }
    fn words(&mut self, w: &md::Words, size: f32, bold: bool, color: Color, line: f32, room: f32) -> Rich {
        let k = self.w.k;
        if w.marks.iter().any(|m| m.1.math || m.1.chip && self.chips) { return self.mixed(w, size, bold, color, line, room); }
        let spans = w.marks.iter().map(|(r, m)| self.span(m, w.is_back(m), r.end, size, bold, color)).collect();
        Rich::new(self.w.p, w.text.clone(), spans, room, rich::Set { high: line * k, pad: 5.0 * k, round: self.w.look.r6 * k })
    }
    fn span(&self, m: &md::Mark, back: bool, to: usize, size: f32, bold: bool, color: Color) -> Span {
        let t = self.w.tone;
        // A number that leads to a note has no line below it.
        let (small, lift) = match m.rise { 0 => (size, 0.0), 1 => (size * 0.8, size * 0.32), _ => (size * 0.8, -size * 0.16) };
        Span { back: if m.code { t.soft } else if m.lit { a(t.warn, 0.28) } else { [0; 4] }, under: m.under || m.link > 0 && m.rise == 0 && !back, gone: m.gone, link: m.link, lift: self.px(lift).round(), ..Span::new(to, self.style(small, bold || m.bold, m.code), if m.link > 0 { t.link } else { color }) }
    }
    /// The same with formulas and signs for links in it.
    fn mixed(&mut self, w: &md::Words, size: f32, bold: bool, color: Color, line: f32, room: f32) -> Rich {
        let mut known = false;
        if self.chips {
            let mut was = 0;
            for (_, m) in w.marks.iter().filter(|m| m.1.chip && std::mem::replace(&mut was, m.1.link) != m.1.link) {
                let u = &w.links[m.link as usize - 1];
                if self.asked < CHIPS && !self.c.waits { self.c.pages.push(u.as_str().into()); }
                self.asked += 1;
                known |= self.w.pics.cards.get(u).is_some();
            }
        }
        let first = self.filled(w, size, bold, color, line, room, None);
        // What a page is called comes later than the text, which isn't to be any higher then.
        if known { for most in [18.0, 12.0, 8.0] { let r = self.filled(w, size, bold, color, line, room, Some(most)); if r.high() <= first.high() + 0.5 { return r; } } }
        first
    }
    /// A formula that isn't drawn yet, or can't be, shows as it was written. `most` is how long the name of a page may be, if it's known.
    #[allow(clippy::too_many_arguments)]
    fn filled(&mut self, w: &md::Words, size: f32, bold: bool, color: Color, line: f32, room: f32, most: Option<f32>) -> Rich {
        let (t, k, ink) = (self.w.tone, self.w.k, self.w.ink());
        let (mut text, mut spans, mut things) = (String::new(), vec![], vec![]);
        // Its letters look as large as those around it.
        let em = size * k * 1.12;
        let mut at = 0;
        while let Some((r, m)) = w.marks.get(at) {
            at += 1;
            let s = &w.text[r.clone()];
            if m.chip && self.chips {
                // One link may be in several styles.
                let mut said = s.to_owned();
                while let Some((r, _)) = w.marks.get(at).filter(|n| n.1.chip && n.1.link == m.link) { said += &w.text[r.clone()]; at += 1; }
                text.push(THING);
                things.push(self.chip(&w.links[m.link as usize - 1], said, size, line, room, most));
                spans.push(Span { thing: things.len() as u16, link: m.link, ..Span::new(text.len(), self.style(size, false, false), color) });
                continue;
            }
            let fig = if m.math { match self.w.figs.get(Draws::Inline, s, ink) { Now::Here(f) => Some(f), _ => None } } else { None };
            let color = if m.link > 0 { t.link } else { color };
            if let Some(f) = fig {
                let em = em * (room / (f.w * em)).min(1.0);
                text.push(THING);
                things.push(Thing { w: f.w * em, up: (f.h - f.down) * em, down: f.down * em, said: format!("${s}$").into(), what: What::Fig(f) });
                spans.push(Span { thing: things.len() as u16, link: m.link, ..Span::new(text.len(), self.style(size, false, false), color) });
            } else {
                if m.math { text += &format!("${s}$"); } else { text += s; }
                spans.push(if m.math { Span { style: self.style(size, bold || m.bold, true), color: t.dim, back: [0; 4], ..self.span(m, w.is_back(m), text.len(), size, bold, color) } } else { self.span(m, w.is_back(m), text.len(), size, bold, color) });
            }
        }
        Rich::with(self.w.p, text, spans, things, room, rich::Set { high: line * k, pad: 5.0 * k, round: self.w.look.r6 * k })
    }
    /// The sign for a link: the icon of its site, and what its page is called.
    fn chip(&mut self, url: &str, said: String, size: f32, line: f32, room: f32, most: Option<f32>) -> Thing {
        let (t, k) = (self.w.tone, self.w.k);
        let card = self.w.pics.cards.get(url);
        // One that leads on to somewhere else isn't called what it's called there.
        let card = card.filter(|c| !c.is_elsewhere(url));
        let known = card.as_ref().filter(|c| most.is_some() && !c.title.is_empty()).map(|c| c.name.clone());
        // What it's called in the text is better than only whose it is.
        let own = Some(said.trim()).filter(|s| !s.is_empty() && !s.contains("://") && !(s.contains('.') && url.contains(*s)));
        let name = known.or_else(|| own.map(str::to_owned)).or_else(|| card.as_ref().filter(|_| most.is_some()).map(|c| c.name.clone())).unwrap_or_else(|| crate::cards::name_of(url));
        // All in whole pixels. The icon is as far from the end as from above and below, and so in the middle of the round end.
        let h = ((size * 1.5).min(line * 0.88) * k).round();
        let pad = (2.0 * k).round().max(2.0);
        let (st, side, gap, end) = (self.style(self.w.look.t4, false, false), h - pad * 2.0, self.px(5.0).round(), self.px(9.0).round());
        let around = pad + side + gap + end;
        let name = self.cut(&name, st, (most.unwrap_or(18.0) * size * k).min(room - around).max(self.px(24.0)), Cut::End);
        let name = self.w.p.line(&name, st);
        let ((up, tall), own) = (self.w.p.fonts.line(self.style(size, false, false)), self.w.p.fonts.line(st));
        let top = up - tall / 2.0 + h / 2.0;
        let icon = card.and_then(|c| self.w.pics.of(c.icon.as_ref()?));
        let w = (name.width + around).ceil();
        let chip = Chip { at: [pad + side + gap, (h - own.1) / 2.0 + own.0], name, style: st, color: t.ink, back: t.soft, over: t.press, round: h / 2.0, side, pad, icon, sign: t.dim };
        Thing { w, up: top, down: h - top, said: said.into(), what: What::Chip(Rc::new(chip)) }
    }
    /// A paragraph that's only a link: what's known of that, or its sign.
    fn alone(&mut self, w: &md::Words, how: Lone, y: f32) -> f32 {
        let Some(u) = w.lone() else { return self.block(&Block::Text(w.clone()), 0.0, y, self.w.w) };
        if how != Lone::Sign {
            self.c.card = Some(u.into());
            self.c.waits = how == Lone::Waits;
            if how == Lone::Card && let Some(s) = self.sheet(u, w.text.trim()) {
                self.c.full = true;
                let link = w.links.iter().position(|l| l == u).map_or(1, |i| i as u16 + 1);
                let span = Span { link, thing: 1, ..Span::new(THING.len_utf8(), self.base(), self.w.tone.link) };
                let r = Rich::with(self.w.p, THING.into(), vec![span], vec![s], f32::MAX, rich::Set { high: 1.0, pad: 0.0, round: 0.0 });
                let h = r.high();
                self.say(0.0, y, r, &w.links, String::new(), "\n\n");
                return h;
            }
        }
        self.chips = true;
        self.block(&Block::Text(w.signed()), 0.0, y, self.w.w)
    }
    /// All that's known of a page.
    fn sheet(&mut self, url: &str, said: &str) -> Option<Thing> {
        let (t, l) = (self.w.tone, *self.w.look);
        let c = told_of(&self.w.pics.cards, url)?;
        let shot = match &c.picture { crate::cards::Shot::Here(p) => self.w.pics.of(p), _ => None };
        let (w, pad) = (self.px(520.0).min(self.w.w).floor(), self.px(14.0).round());
        // One that's wide is above the text, and one that isn't, as somebody's sign, beside it.
        let wide = shot.as_ref().is_some_and(|s| { let r = s.w as f32 / s.h.max(1) as f32; s.w >= 280 && (1.2..=3.6).contains(&r) });
        let side = self.px(72.0).round();
        let place = shot.as_ref().map(|_| if wide { [0.0, 0.0, w, (w / 1.91).round()] } else { [w - pad - side, pad, side, side] });
        let mut y = if wide { place.map_or(0.0, |p| p[3]) + self.px(11.0).round() } else { self.px(12.0).round() };
        let from = y;
        let room = w - pad * 2.0 - if place.is_some() && !wide { side + self.px(14.0) } else { 0.0 };
        let (big, small) = (self.base(), self.style(l.t4, false, false));
        let mut lines = vec![];
        let mut write = |p: &mut Self, s: &str, st: Style, size: f32, most: usize, x: f32, room: f32, color: Color, y: &mut f32| {
            let high = p.px(size * 1.5).round();
            for s in fit(p.w.p, s, st, room, Cut::Wrap(most)) { let (up, tall) = p.w.p.fonts.line(st); lines.push((p.w.p.line(&s, st), st, [x, (*y + (high - tall) / 2.0 + up).round()], color)); *y += high; }
        };
        write(self, c.title(), big, l.t3, 2, pad, room, t.ink, &mut y);
        if !c.about.is_empty() && c.about != c.title { y += self.px(2.0).round(); write(self, &c.about, small, l.t4, 2, pad, room, t.dim, &mut y); }
        y += self.px(5.0).round();
        let (mark, gap) = (self.px(16.0).round(), self.px(6.0).round());
        let at = [pad, y + ((self.px(l.t4 * 1.5).round() - mark) / 2.0).round(), mark];
        let whose = if c.by.is_empty() || !c.video || c.by == c.site { c.site.clone() } else { format!("{}{SEP}{}", c.site, c.by) };
        write(self, &whose, small, l.t4, 1, pad + mark + gap, room - mark - gap, t.faint, &mut y);
        if place.is_some() && !wide { y = y.max(from + side + self.px(2.0)); }
        let play = place.filter(|_| wide && c.video).map(|p| {
            let long = (c.long > 0).then(|| {
                let (m, s) = (c.long / 60, c.long % 60);
                let line = self.w.p.line(&if m < 60 { format!("{m}:{s:02}") } else { format!("{}:{:02}:{s:02}", m / 60, m % 60) }, small);
                let (bw, bh, out) = ((line.width + self.px(12.0)).ceil(), self.px(20.0).round(), self.px(8.0).round());
                let (up, tall) = self.w.p.fonts.line(small);
                let q = [p[2] - out - bw, p[3] - out - bh, bw, bh];
                (line, small, q, [q[0] + self.px(6.0).round(), (q[1] + (bh - tall) / 2.0 + up).round()])
            });
            (self.px(48.0).round(), long)
        });
        let icon = c.icon.as_ref().and_then(|p| self.w.pics.of(p));
        let h = (y + self.px(12.0)).round();
        let card = rich::Card { lines, back: t.soft, over: t.press, round: self.px(l.r12), icon, at, sign: t.dim, shot: shot.zip(place), play };
        Some(Thing { w, up: h, down: 0.0, said: said.into(), what: What::Card(Rc::new(card)) })
    }
    /// Puts it there with what its links do.
    fn say(&mut self, x: f32, y: f32, r: Rich, links: &[String], lead: String, next: &'static str) {
        let ord = self.ord;
        self.c.links.extend(links.iter().map(|l| (ord, l.as_str().into())));
        self.text([x, y], r, lead, next);
    }
    fn block(&mut self, b: &Block, x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        if self.calm.is_some() { match b {
            Block::Code { text, .. } => return self.small_code(text, x, y, w),
            Block::Pics(v) => { let own = md::words(&v.iter().map(|p| if p.0.trim().is_empty() { p.1.as_str() } else { p.0.as_str() }).collect::<Vec<_>>().join(" ")); let r = self.words(&own, l.t3, false, t.ink, l.t3 * 1.72, w); let h = r.high(); self.text([x, y], r, String::new(), "\n\n"); return h; }
            _ => {}
        } }
        match b {
            Block::Text(v) => { let r = self.words(v, l.t3, false, t.ink, l.t3 * 1.72, w); let h = r.high(); self.say(x, y, r, &v.links, String::new(), "\n\n"); h }
            Block::Title(n, v) => {
                let size = match n { 1 => (l.t1 + l.t2) / 2.0, 2 => l.t2, _ => l.t3 };
                let r = self.words(v, size, true, t.ink, size * if *n > 2 { 1.72 } else { 1.4 }, w);
                let h = r.high();
                self.say(x, y, r, &v.links, format!("{} ", "#".repeat(*n as usize)), "\n\n");
                h
            }
            Block::Line => { let h = self.w.k.round().max(1.0); self.c.puts.push(Put::Fill { at: [x, y + self.px(4.0), w, h], round: 0.0, color: t.line }); self.px(8.0) + h }
            Block::Quote(v) => {
                let h = self.blocks(v, x + self.px(15.0), y, w - self.px(15.0));
                let bar = self.px(3.0).round();
                self.c.puts.push(Put::Fill { at: [x, y, bar, h], round: bar / 2.0, color: t.rail });
                h
            }
            Block::List(v) => {
                let (mut at, line, st) = (0.0, self.px(l.t3 * 1.72), self.base());
                // Room for the longest number.
                let room = self.px(7.0);
                let most = v.iter().map(|(s, _)| match s { md::Sign::Number(n) => self.w.p.line(&format!("{n}."), st).width + room, _ => 0.0 }).fold(0.0, f32::max).max(self.px(22.0)).min(w / 2.0);
                for (i, (s, v)) in v.iter().enumerate() {
                    if i > 0 { at += self.px(4.0); }
                    let n = self.c.puts.len();
                    let lead = match s {
                        md::Sign::Dot => { let d = self.px(4.5); self.c.puts.push(Put::Fill { at: [x + most - self.px(14.0), y + at + (line - d) / 2.0, d, d], round: d / 2.0, color: t.faint }); "- ".into() }
                        md::Sign::Number(n) => { let s = format!("{n}."); let wide = self.w.p.line(&s, st).width; self.label(&s, st, t.faint, x + most - self.px(7.0) - wide, y + at, line, f32::MAX); format!("{s} ") }
                        md::Sign::Box(on) => {
                            let s = self.px(14.0);
                            let r = [x + most - self.px(20.0), y + at + (line - s) / 2.0, s, s];
                            self.c.puts.push(Put::Fill { at: r, round: self.px(4.0), color: if *on { t.faint } else { a(t.ink, 0.2) } });
                            if *on { self.sign(Sign::Tick, 11.0, r[0] + self.px(1.5), y + at, line, t.view); }
                            format!("- [{}] ", if *on { "x" } else { " " })
                        }
                    };
                    let h = self.blocks(v, x + most, y + at, w - most);
                    // What's in a list is one line after another when it's copied.
                    if let Some(Put::Text { lead: o, .. }) = self.c.puts[n..].iter_mut().find(|p| matches!(p, Put::Text { .. })) { *o = lead + o; }
                    if let Some(Put::Text { next, .. }) = self.c.puts[n..].iter_mut().rev().find(|p| matches!(p, Put::Text { .. })) { *next = "\n"; }
                    at += h.max(line);
                }
                if let Some(Put::Text { next, .. }) = self.c.puts.iter_mut().rev().find(|p| matches!(p, Put::Text { .. })) { *next = "\n\n"; }
                at
            }
            Block::Math { text, done } => {
                let now = if *done { self.w.figs.get(Draws::Math, text, self.w.ink()) } else { Now::Waits };
                if let Now::Here(f) = now {
                    let em = self.px(l.t3) * 1.2;
                    let em = em * (w / (f.w * em)).min(1.0);
                    let (fw, fh, pad) = ((f.w * em).round(), (f.h * em).round(), self.px(5.0));
                    let at = [(x + (w - fw) / 2.0).round(), y + pad, fw, fh];
                    // It's text as well: what it was written as can be selected with what's around it.
                    let thing = Thing { what: What::Fig(f), w: fw, up: fh, down: 0.0, said: format!("$$\n{text}\n$$").into() };
                    let st = self.base();
                    let r = Rich::with(self.w.p, THING.into(), vec![Span { thing: 1, ..Span::new(THING.len_utf8(), st, t.ink) }], vec![thing], f32::MAX, rich::Set { high: 1.0, pad: 0.0, round: 0.0 });
                    let h = r.high();
                    self.text([at[0], at[1]], r, String::new(), "\n\n");
                    return h + pad * 2.0;
                }
                let bad = matches!(now, Now::Bad(_));
                let st = self.style(l.t3, false, true);
                let r = Rich::one(self.w.p, plain(text), st, if bad { t.ink } else { t.dim }, w, self.px(l.t3 * 1.62));
                let mut h = r.high();
                self.text([x, y], r, "$$\n".into(), "\n$$\n\n");
                if let Now::Bad(e) = &now { h += self.why(e, x, y + h, w); }
                h
            }
            Block::Call(k, title, v) => {
                use md::Call::*;
                let (sign, name, c) = match k { Note => (Sign::Info, tr("注意"), t.dim), Tip => (Sign::Bulb, tr("提示"), t.dim), Important => (Sign::Star, tr("重要"), t.ink), Warning => (Sign::Bad, tr("警告"), t.warn), Caution => (Sign::No, tr("小心"), t.bad) };
                let (px, py, i) = (self.px(14.0), self.px(11.0), self.px(23.0));
                let n = self.c.puts.len();
                let own = md::words(name);
                let r = self.words(if title.text.is_empty() { &own } else { title }, l.t3, true, t.ink, l.t3 * 1.6, w - px * 2.0 - i);
                let mut h = py + r.high();
                self.sign(sign, 15.0, x + px, y + py, self.px(l.t3 * 1.6), c);
                self.say(x + px + i, y + py, r, &title.links, "> ".into(), "\n");
                if !v.is_empty() { h += self.px(3.0); h += self.blocks(v, x + px, y + h, w - px * 2.0); }
                h += py;
                self.c.puts.insert(n, Put::Fill { at: [x, y, w, h], round: self.px(l.r12), color: t.code });
                h
            }
            Block::Fold(title, v) => {
                let id = hash(b);
                let open = self.w.figs.is_open(id);
                let (high, i) = (self.px(l.h32), self.px(22.0));
                let r = self.words(title, l.t3, true, t.ink, l.t3 * 1.6, w - i - self.px(12.0));
                let h = r.high().max(high);
                self.c.hits.push(Hit { at: [x - self.px(6.0), y, w + self.px(6.0), h], act: Act::Turn(id), hint: "", sign: None, over: t.over, round: self.px(l.r10), shy: false, body: Body::No });
                self.sign(if open { Sign::Down } else { Sign::Right }, 14.0, x, y, h, t.dim);
                let up = (h - r.high()) / 2.0;
                self.say(x + i, y + up, r, &title.links, String::new(), "\n\n");
                if !open || v.is_empty() { return h; }
                let (g, n) = (h + self.px(6.0), self.c.hits.len());
                let all = g + self.blocks(v, x + i, y + g, w - i);
                self.c.hits.insert(n, Hit { at: [x - self.px(6.0), y + h, w + self.px(6.0), all - h], act: Act::Turn(id), hint: "", sign: None, over: [0; 4], round: 0.0, shy: false, body: Body::Open });
                all
            }
            Block::Notes(v) => {
                self.chips = false;
                let (st, line, thin) = (self.style(l.t4, false, false), l.t4 * 1.6, self.w.k.round().max(1.0));
                self.c.puts.push(Put::Fill { at: [x, y + self.px(6.0), w, thin], round: 0.0, color: t.line });
                let i = v.iter().map(|n| self.wide(&format!("{}.", n.0), st)).fold(0.0, f32::max) + self.px(7.0);
                let mut at = self.px(14.0);
                for (n, said, on) in v {
                    self.label(&format!("{n}."), st, t.faint, x, y + at, self.px(line), i);
                    let mut said = said.clone();
                    if *on { said.back(*n); }
                    let r = self.words(&said, l.t4, false, t.dim, line, w - i);
                    let h = r.high();
                    self.say(x + i, y + at, r, &said.links, format!("[^{n}]: "), "\n");
                    at += h + self.px(3.0);
                }
                at
            }
            Block::Code { text, done, .. } if is_diagram(b) && *done && !self.w.figs.is_open(hash(b)) && let Now::Here(f) = self.w.figs.get(Draws::Diagram, text, self.w.drawn()) => {
                let (head, pad) = (self.px(38.0), self.px(16.0));
                // As large as its letters want it, unless there's less room.
                let size = self.px(l.t3) / 14.0;
                let size = size.min((w - pad * 2.0) / f.w).min(self.px(l.n.diagram) / f.h);
                let (fw, fh) = ((f.w * size).round().max(1.0), (f.h * size).round().max(1.0));
                let h = head + fh + pad;
                self.c.puts.push(Put::Fill { at: [x, y, w, h], round: self.px(l.r14), color: t.code });
                self.top("mermaid", text, x, y, w, Some((hash(b), false)));
                let q = [(x + (w - fw) / 2.0).round(), (y + head).round(), fw, fh];
                self.c.hits.push(Hit { at: q, act: Act::Show(f.shot.file.clone()), hint: tr("查看大图"), sign: None, over: [0; 4], round: self.px(l.r6), shy: false, body: Body::No });
                self.c.puts.push(Put::Shot { at: q, shot: f.shot.clone(), round: 0.0 });
                h
            }
            Block::Code { lang, text, .. } if lang == "diff" || lang == "patch" || lang.starts_with(md::PATCH) => self.patch(lang, text, x, y, w),
            Block::Code { lang, text, .. } if lang.starts_with(PICS) => self.pictures(&rows(text), x, y, w),
            Block::Code { lang, text, .. } if lang.starts_with(FILES) => self.others(&rows(text), x, y, w),
            Block::Code { lang, text, done } => {
                let (lang, lined) = lang.strip_prefix(md::LINED).map_or((&**lang, false), |l| (l, true));
                let (head, px, st) = (self.px(38.0), self.px(16.0), self.style(l.t3, false, true));
                let s = plain(text);
                let shown = s.clone();
                let f = mix(t.ink, t.accent, 0.45);
                let spans = if s.len() > MOST { vec![Span::new(s.len(), st, t.ink)] } else { md::tint(lang, &s).into_iter().map(|(r, c)| Span::new(r.end, st, match c { Tint::Plain => t.ink, Tint::Word => t.link, Tint::Text => t.ok, Tint::Number => t.warn, Tint::Note => t.faint, Tint::Call => f })).collect() };
                let all = if lined { s.split('\n').count() } else { 0 };
                let gutter = if lined { self.wide(&"0".repeat(all.to_string().len().max(2)), st) + self.px(6.0) } else { 0.0 };
                let r = Rich::new(self.w.p, s, spans, w - px * 2.0 - gutter, rich::Set { high: self.px(l.t3 * 1.62), pad: 0.0, round: 0.0 });
                // A diagram that can't be drawn says why, and one that is can be seen again.
                let now = if is_diagram(b) && *done { Some(self.w.figs.get(Draws::Diagram, text, self.w.drawn())) } else { None };
                let n = self.c.puts.len();
                let mut h = head + self.px(2.0) + r.high();
                if lined {
                    // A line that's too long goes on in another row, without a number.
                    let (mut lines, mut n) = (vec![(0, 1, 1)], 1);
                    for i in 1..r.rows() { if r.text.as_bytes()[r.begins(i) - 1] == b'\n' { n += 1; lines.push((i as u32, n, n)); } }
                    self.c.puts.push(Put::Gutter { at: [x + px + gutter - self.px(14.0), y + head + self.px(2.0)], high: r.line(), rows: r.rows(), lines, file: None, style: st, color: t.faint });
                }
                // What kind of file it is stands above it already.
                self.top(if lined { "" } else { lang }, &shown, x, y, w, matches!(now, Some(Now::Here(_))).then(|| (hash(b), true)));
                self.text([x + px + gutter, y + head + self.px(2.0)], r, String::new(), "\n\n");
                if let Some(Now::Bad(e)) = &now { h += self.px(6.0); h += self.why(e, x + px, y + h, w - px * 2.0); }
                h += self.px(14.0);
                self.c.puts.insert(n, Put::Fill { at: [x, y, w, h], round: self.px(l.r14), color: t.code });
                h
            }
            Block::Table { head, rows, end } => self.table(head, rows, end, x, y, w),
            Block::Pics(v) => {
                let shots: Vec<_> = v.iter().map(|(_, s)| self.w.pics.named(s, self.w.dir)).collect();
                let there: Vec<_> = shots.iter().flatten().cloned().collect();
                let mut at = if there.is_empty() { 0.0 } else { self.shots(&there, x, y, w, (w, self.px(l.n.picture)), false) + self.px(8.0) };
                for ((name, src), _) in v.iter().zip(&shots).filter(|s| s.1.is_none()) { at += self.absent(name, src, x, y + at, w) + self.px(8.0); }
                at - self.px(8.0)
            }
        }
    }
    /// Code in a thought: all of it alike, and what's more than a few lines scrolls.
    fn small_code(&mut self, text: &str, x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (px, py, most) = (self.px(10.0), self.px(7.0), self.px(240.0));
        let r = Rich::one(self.w.p, plain(text.trim_end()), self.style(l.t4, false, true), t.ink, w - px * 2.0, self.px(l.t4 * 1.6));
        let h = r.high().min(most);
        self.c.puts.push(Put::Fill { at: [x, y, w, h + py * 2.0], round: self.px(l.r10), color: t.code });
        if r.high() <= most { self.text([x + px, y + py], r, String::new(), "\n\n"); } else { let ord = self.ord; self.ord += 1; self.c.puts.push(Put::Pane { at: [x + px, y + py, w - px * 2.0, h], id: hash(&(self.calm, ord)), ord, rich: r }); }
        h + py * 2.0
    }
    /// How something was changed: what's new is green and what's gone is red, with the numbers of the lines if they're known.
    fn patch(&mut self, lang: &str, text: &str, x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (px, st, small) = (self.px(12.0), self.style(l.t4, false, true), self.style(l.t4, false, false));
        let s = plain(text);
        let shown = s.clone();
        let (s, lines) = apart(s.trim_end_matches('\n'));
        let most = lines.iter().filter_map(|l| l.2).max();
        let digits = most.map_or(0.0, |n| self.wide(&"0".repeat(n.to_string().len().max(2)), st) + self.px(8.0));
        let sign = if lines.iter().any(|l| matches!(l.1, '+' | '-')) { self.wide("+", st) } else { 0.0 };
        let gutter = digits + if sign > 0.0 { sign + self.px(12.0) } else { self.px(4.0) };
        let spans = if s.len() > MOST * 4 { vec![Span::new(s.len(), st, t.ink)] } else { lines.iter().enumerate().map(|(i, p)| Span::new(lines.get(i + 1).map_or(s.len(), |n| n.0), st, match p.1 { '@' => t.faint, '+' | '-' => t.ink, _ => mix(t.ink, t.dim, 0.5) })).collect() };
        let high = self.px(l.t4 * 1.62);
        let r = Rich::new(self.w.p, s, spans, w - px * 2.0 - gutter, rich::Set { high, pad: 0.0, round: 0.0 });
        let top = y + self.px(38.0);
        let h = self.px(38.0) + r.high() + self.px(10.0);
        self.c.puts.push(Put::Fill { at: [x, y, w, h], round: self.px(l.r14), color: t.code });
        // One ground for all lines beside each other that are of the same sort.
        let mut run: Option<(char, usize, usize)> = None;
        let mut grounds = vec![];
        let (mut k, mut numbers, mut signs) = (0, vec![], vec![]);
        for n in 0..r.rows() {
            let b = r.begins(n);
            while k + 1 < lines.len() && lines[k + 1].0 <= b { k += 1; }
            if lines[k].0 == b { numbers.extend(lines[k].2.map(|v| (n as u32, v, lines[k].3))); if matches!(lines[k].1, '+' | '-') { signs.push((n as u32, lines[k].1)); } }
            let c = lines[k].1;
            match &mut run { Some(u) if u.0 == c => u.2 = n + 1, _ => { grounds.extend(run.take()); run = Some((c, n, n + 1)); } }
        }
        grounds.extend(run);
        let fills: Vec<Put> = grounds.into_iter().filter_map(|(c, i, z)| Some(Put::Fill { at: [x, (top + i as f32 * high).round(), w, ((z - i) as f32 * high).round()], round: 0.0, color: match c { '+' => a(t.ok, 0.13), '-' => a(t.bad, 0.13), _ => return None } })).collect();
        self.c.puts.extend(fills);
        let rows = r.rows();
        let mut v = lang.split('\u{1f}').skip(1);
        let (name, add, del) = (v.next().unwrap_or_default().to_owned(), v.next().unwrap_or_default().to_owned(), v.next().unwrap_or_default().to_owned());
        let file: Option<Rc<std::path::Path>> = v.next().filter(|p| !p.is_empty()).map(|p| std::path::Path::new(p).into());
        if !numbers.is_empty() { self.c.puts.push(Put::Gutter { at: [x + px + digits - self.px(8.0), top], high, rows, lines: numbers, file: file.clone(), style: st, color: t.faint }); }
        if !signs.is_empty() { self.c.puts.push(Put::Marks { at: [x + px + digits + sign / 2.0, top], high, lines: signs, style: st, new: a(t.ok, 0.75), old: a(t.bad, 0.75) }); }
        self.top("", &shown, x, y, w, None);
        let end = x + w - self.px(76.0);
        // Of the only one there is, it's said above all of this.
        let nums: Vec<(String, Color)> = [('+', t.ok, &add), ('−', t.bad, &del)].into_iter().filter(|n| !name.is_empty() && !matches!(&**n.2, "" | "0")).map(|n| (format!("{}{}", n.0, n.2), n.1)).collect();
        let room: f32 = nums.iter().map(|n| self.wide(&n.0, small) + self.px(8.0)).sum();
        let name = if lang.contains('\u{1f}') { name } else { lang.into() };
        // It's known by its logo, and can be opened from here.
        let i = if lang.contains('\u{1f}') && !name.is_empty() { self.logo(std::path::Path::new(name.rsplit(" → ").next().unwrap_or(&name)), 15.0, x + px, y, self.px(38.0), false); self.px(22.0) } else { 0.0 };
        let name = self.cut(&name, small, (end - x - px - i - room).max(self.px(40.0)), Cut::Path);
        if let Some(p) = file.filter(|_| i > 0.0) { let (b, wide) = (self.px(28.0), self.wide(&name, small)); self.c.hits.push(Hit { at: [x + px - self.px(6.0), y + self.px(5.0), i + wide + self.px(12.0), b], act: Act::File(p.to_path_buf()), hint: tr("打开文件"), sign: None, over: t.over, round: self.px(l.r6), shy: false, body: Body::No }); }
        let x = x + i;
        let mut at = x + px + self.label(&name, small, if lang.contains('\u{1f}') { t.ink } else { t.faint }, x + px, y, self.px(38.0), f32::MAX);
        if !name.is_empty() { at += self.px(8.0); }
        for (s, c) in &nums { at += self.label(s, small, *c, at, y, self.px(38.0), f32::MAX) + self.px(8.0); }
        self.text([x - i + px + gutter, top], r, String::new(), "\n\n");
        h
    }
    /// A picture in the middle of a place for it. Says whether there's one.
    fn frame(&mut self, s: Option<&Rc<Shot>>, at: [f32; 4]) {
        let (t, l) = (self.w.tone, *self.w.look);
        let (round, pad) = (self.px(l.r10), self.px(6.0));
        self.c.puts.push(Put::Fill { at, round, color: t.code });
        let Some(s) = s else { self.sign(Sign::Pic, 18.0, at[0] + (at[2] - self.px(18.0)) / 2.0, at[1], at[3], t.faint); return };
        let d = s.fit(at[2] - pad * 2.0, at[3] - pad * 2.0);
        let q = [(at[0] + (at[2] - d.0) / 2.0).round(), (at[1] + (at[3] - d.1) / 2.0).round(), d.0, d.1];
        self.c.hits.push(Hit { at, act: Act::Show(s.file.clone()), hint: tr("查看大图"), sign: None, over: [0; 4], round, shy: false, body: Body::No });
        self.c.puts.push(Put::Shot { at: q, shot: s.clone(), round: self.px(l.r6) });
    }
    /// Pictures that differ. Those that are only on one side stand beside each other, and one that was there before has a row of its own, with how it was at the left.
    fn pictures(&mut self, v: &[Row], x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (gap, line, small) = (self.px(12.0), self.px(l.t4 * 1.5), self.style(l.t4, false, false));
        // How large the file is matters least.
        let about = |p: &mut Self, word: &str, s: &Seen, room: f32| {
            let mut v: Vec<String> = [word.to_owned(), s.shot.as_ref().filter(|s| !s.any).map_or(String::new(), |s| format!("{} × {}", s.w, s.h)), crate::paths::size(s.size)].into_iter().filter(|s| !s.is_empty()).collect();
            while v.len() > 1 && p.wide(&v.join(SEP), small) > room { v.pop(); }
            v.join(SEP)
        };
        let (two, one): (Vec<&Row>, Vec<&Row>) = v.iter().partition(|r| r.was.is_some() && r.is.is_some());
        let mixed = !two.is_empty() || one.iter().any(|r| r.is.is_none());
        let (new, gone): (Vec<&Row>, Vec<&Row>) = one.into_iter().partition(|r| r.is.is_some());
        let mut h = 0.0;
        let grid = |p: &mut Self, v: &[&Row], h: &mut f32| {
            if v.is_empty() { return; }
            let cols = (((w + gap) / (p.px(140.0) + gap)) as usize).clamp(1, v.len().max(2));
            let wide = ((w - gap * (cols - 1) as f32) / cols as f32).floor().min(p.px(if v.len() == 1 { 420.0 } else { 260.0 }));
            let high = (wide * 0.7).round();
            for (n, r) in v.iter().enumerate() {
                let at = [x + (n % cols) as f32 * (wide + gap), y + *h];
                let s = r.is.as_ref().or(r.was.as_ref()).unwrap();
                p.frame(s.shot.as_ref(), [at[0], at[1], wide, high]);
                let name = p.cut(&r.name, small, wide, Cut::Path);
                p.label(&name, small, t.ink, at[0], at[1] + high + p.px(5.0), line, f32::MAX);
                let s = about(p, if !mixed { "" } else { r.how.map_or("", How::letter) }, s, wide);
                p.label(&s, small, t.faint, at[0], at[1] + high + p.px(5.0) + line, line, wide);
                if n % cols == cols - 1 || n + 1 == v.len() { *h += high + p.px(5.0) + line * 2.0 + gap; }
            }
        };
        grid(self, &new, &mut h);
        for r in two {
            let wide = ((w - gap) / 2.0).floor().min(self.px(420.0));
            let high = (wide * 0.7).round();
            let name = self.cut(&r.name, small, w - self.px(60.0), Cut::Path);
            let e = self.label(&name, small, t.ink, x, y + h, line, f32::MAX);
            self.label(r.how.map_or("", How::letter), small, t.dim, x + e + self.px(8.0), y + h, line, f32::MAX);
            h += line + self.px(5.0);
            for (n, (word, s)) in [(tr("之前"), &r.was), (tr("当前"), &r.is)].into_iter().enumerate() {
                let (at, s) = (x + n as f32 * (wide + gap), s.as_ref().unwrap());
                self.frame(s.shot.as_ref(), [at, y + h, wide, high]);
                let s = about(self, word, s, wide);
                self.label(&s, small, t.faint, at, y + h + high + self.px(5.0), line, wide);
            }
            h += high + self.px(5.0) + line + gap;
        }
        grid(self, &gone, &mut h);
        (h - gap).max(0.0)
    }
    /// Files of which nothing can be compared: a line for each.
    fn others(&mut self, v: &[Row], x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (pad, high, small, st) = (self.px(12.0), self.px(l.t3 * 1.5 + 11.0), self.style(l.t4, false, false), self.base());
        let edge = self.px(4.0);
        self.c.puts.push(Put::Fill { at: [x, y, w, high * v.len() as f32 + edge * 2.0], round: self.px(l.r14), color: t.code });
        for (n, r) in v.iter().enumerate() {
            let y = y + edge + n as f32 * high;
            let gone = r.is.is_none() && r.was.is_some();
            let p = std::path::Path::new(r.name.rsplit(" → ").next().unwrap_or(&r.name));
            self.logo(p, 16.0, x + pad, y, high, gone);
            if let Some(p) = &r.at { self.c.hits.push(Hit { at: [x + edge, y, w - edge * 2.0, high], act: Act::File(p.clone()), hint: tr("打开"), sign: None, over: t.over, round: self.px(l.r10), shy: false, body: Body::No }); }
            let size = match (&r.was, &r.is) { (Some(a), Some(b)) if a.size != b.size => format!("{} → {}", crate::paths::size(a.size), crate::paths::size(b.size)), (_, Some(s)) | (Some(s), _) => crate::paths::size(s.size), _ => String::new() };
            let sw = self.wide(&size, small);
            let c = self.px(LETTER);
            let end = x + w - pad - if r.how.is_some() { c + self.px(8.0) } else { 0.0 };
            self.label(&size, small, t.faint, end - sw, y, high, f32::MAX);
            if let Some(h) = r.how { let st = self.style(l.t4, false, true); let lw = self.wide(h.letter(), st); self.label(h.letter(), st, ink_of(h, &t), x + w - pad - (c + lw) / 2.0, y, high, f32::MAX); }
            let from = x + pad + self.px(26.0);
            let name = self.cut(&r.name, st, (end - sw - self.px(12.0) - from).max(self.px(40.0)), Cut::Path);
            self.label(&name, st, if gone { t.dim } else { t.ink }, from, y, high, f32::MAX);
        }
        high * v.len() as f32 + edge * 2.0
    }
    /// What's above a piece of code: what it's in, and what can be done with it. `turn` is by what it's turned into its picture, or back into the source of that.
    fn top(&mut self, lang: &str, text: &str, x: f32, y: f32, w: f32, turn: Option<(u64, bool)>) {
        let (t, l) = (self.w.tone, *self.w.look);
        let small = self.style(l.t4, false, false);
        self.label(lang, small, t.faint, x + self.px(16.0), y, self.px(38.0), w / 2.0);
        let (bh, i) = (self.px(28.0), self.px(13.0));
        let mut end = x + w - self.px(5.0);
        let mut put = |name: &str, sign: Sign, act: Act| {
            let bw = self.wide(name, small) + i + self.px(23.0);
            let b = [end - bw, y + self.px(5.0), bw, bh];
            self.label(name, small, t.faint, b[0] + i + self.px(14.0), b[1], bh, f32::MAX);
            self.c.hits.push(Hit { at: b, act, hint: "", sign: Some((sign, [b[0] + self.px(9.0), b[1] + (bh - i) / 2.0, i, i], Some(t.faint), t.ink)), over: t.over, round: self.px((l.r14 - 5.0).max(0.0)), shy: false, body: Body::No });
            end -= bw + self.px(2.0);
        };
        put(tr("复制"), Sign::Copy, Act::Copy(text.into()));
        if let Some((id, pic)) = turn { if pic { put(tr("图"), Sign::Pic, Act::Turn(id)); } else { put(tr("源码"), Sign::Code, Act::Turn(id)); } }
    }
    /// Why something isn't drawn.
    fn why(&mut self, e: &str, x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (st, high, e) = (self.style(l.t4, false, false), self.px(l.t4 * 1.6), plain(known(e)));
        // What the program that reads it says is about its insides, and in English.
        let ours = known(e.as_str()) != e || !e.is_ascii();
        let r = Rich::one(self.w.p, if ours { tr!("无法显示：{}", e) } else { tr("无法显示，语法有误").into() }, st, t.warn, w, high);
        let mut h = r.high();
        self.text([x, y], r, String::new(), if ours { "\n\n" } else { "\n" });
        if !ours { let r = Rich::one(self.w.p, e, st, t.faint, w, high); let more = r.high(); self.text([x, y + h], r, String::new(), "\n\n"); h += more; }
        h
    }
    /// Stands for a picture that isn't here: it's on the net, or there's none.
    fn absent(&mut self, name: &str, src: &str, x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let (high, pad, i, st, small) = (self.px(l.h36 + 4.0), self.px(12.0), self.px(15.0), self.base(), self.style(l.t4, false, false));
        let far = is_far(src);
        let (what, color) = match self.w.pics.net(src) { _ if !far => (tr("文件不存在"), t.faint), Net::Comes => (tr("正在下载"), t.dim), Net::Bad => (tr("下载失败，点击重试"), t.bad), _ => (tr("下载并显示"), t.link) };
        // Whose it is comes before what it's called: that's who will know.
        let from = if far { src.split_once("://").map_or(src, |s| s.1).split(['/', '?', '#']).next().unwrap_or_default().rsplit('@').next().unwrap_or_default() } else { src };
        let (end, wide) = (self.wide(what, small), w.min(self.px(560.0)));
        self.c.puts.push(Put::Fill { at: [x, y, wide, high], round: self.px(l.r12), color: t.code });
        self.sign(Sign::Pic, 15.0, x + pad, y, high, t.dim);
        let (mut at, stop) = (x + pad + i + self.px(9.0), x + wide - pad - end - self.px(14.0));
        let name = if name.trim().is_empty() { tr("图片") } else { name.trim() };
        at += self.label(name, st, t.ink, at, y, high, ((stop - at) * 0.6).max(0.0)) + self.px(9.0);
        self.label(from, small, t.faint, at, y, high, (stop - at).max(0.0));
        self.label(what, small, color, x + wide - pad - end, y, high, f32::MAX);
        if far && self.w.pics.net(src) != Net::Comes { self.c.hits.push(Hit { at: [x, y, wide, high], act: Act::Fetch(src.into()), hint: "", sign: None, over: t.over, round: self.px(l.r12), shy: false, body: Body::No }); }
        high
    }
    fn blocks(&mut self, v: &[Block], x: f32, y: f32, w: f32) -> f32 {
        let mut at = 0.0;
        let w = w.max(self.px(40.0));
        for (i, b) in v.iter().enumerate() { if i > 0 { at += self.px(if matches!(b, Block::List(_)) { 4.0 } else { 8.0 } * if self.calm.is_some() { 0.7 } else { 1.0 }); } at += self.block(b, x, y + at, w); }
        at
    }
    fn table(&mut self, head: &[md::Words], rows: &[Vec<md::Words>], end: &[md::Lie], x: f32, y: f32, w: f32) -> f32 {
        let (t, l) = (self.w.tone, *self.w.look);
        let n = rows.iter().map(Vec::len).max().unwrap_or(0).max(head.len()).max(1);
        let (gap, py, line) = (self.px(16.0), self.px(7.0), l.t3 * 1.5);
        // Without room for all columns each row is a list of what's in it.
        if (w - gap * (n - 1) as f32) / (n as f32) < self.px(36.0) && !rows.is_empty() {
            let (mut at, thin) = (0.0, self.w.k.round().max(1.0));
            for r in rows {
                at += py;
                for (j, c) in r.iter().enumerate().filter(|c| !c.1.text.is_empty()) {
                    let v = match head.get(j).filter(|h| !h.text.is_empty()) { Some(h) => h.before(c), None => c.clone() };
                    let o = self.words(&v, l.t3, false, t.ink, line, w);
                    let high = o.high();
                    self.say(x, y + at, o, &v.links, String::new(), "\n");
                    at += high;
                }
                at += py;
                self.c.puts.push(Put::Fill { at: [x, y + at, w, thin], round: 0.0, color: t.line });
                at += thin;
            }
            return at;
        }
        let empty = md::Words::default();
        let all: Vec<&[md::Words]> = std::iter::once(head).chain(rows.iter().map(|r| &r[..])).collect();
        // As wide as they want to be. When that's too much the widest ones give way.
        let mut wide = vec![self.px(12.0); n];
        for (i, r) in all.iter().enumerate() { for (c, o) in r.iter().zip(&mut wide) { let v = self.words(c, l.t3, i == 0, t.ink, line, f32::MAX); *o = o.max(v.wide.ceil() + 1.0); } }
        let room = (w - gap * (n - 1) as f32).max(self.px(30.0) * n as f32);
        if wide.iter().sum::<f32>() > room {
            let mut v = wide.clone();
            v.sort_by(f32::total_cmp);
            let (mut left, mut most) = (room, 0.0);
            for (i, c) in v.iter().enumerate() { most = left / (n - i) as f32; if *c > most { break; } left -= c; }
            for c in &mut wide { *c = c.min(most); }
        } else { let more = room - wide.iter().sum::<f32>(); *wide.last_mut().unwrap() += more; }
        let (mut at, thin) = (0.0, self.w.k.round().max(1.0));
        for (i, r) in all.iter().enumerate() {
            let (mut cx, mut high) = (x, self.px(line));
            for (j, room) in wide.iter().enumerate() {
                let c = r.get(j).unwrap_or(&empty);
                let v = self.words(c, l.t3, i == 0, if i == 0 { t.dim } else { t.ink }, line, *room);
                high = high.max(v.high());
                let shift = (room - v.wide).max(0.0) * match end.get(j) { Some(md::Lie::Right) => 1.0, Some(md::Lie::Middle) => 0.5, _ => 0.0 };
                self.say(cx + shift, y + at + py, v, &c.links, String::new(), if j + 1 == n { "\n" } else { "\t" });
                cx += room + gap;
            }
            at += high + py * 2.0;
            self.c.puts.push(Put::Fill { at: [x, y + at, w, thin], round: 0.0, color: t.line });
            at += thin;
        }
        if let Some(Put::Text { next, .. }) = self.c.puts.iter_mut().rev().find(|p| matches!(p, Put::Text { .. })) { *next = "\n\n"; }
        at
    }
}
/// Where what's said of a step begins, beside the signs.
const LEFT: f32 = 24.0;
fn row(l: &Look) -> f32 { (l.t4 * 1.5 + 12.0).max(28.0) }
/// Who something is from, and what it says: mi writes `会话 a1b2c3d4 发来：…`. Without that all of it is both.
fn split(s: &str) -> (&str, &str) {
    let s = s.trim();
    let of = |c: &str| s.find(c).filter(|i| s[..*i].chars().count() <= 60 && !s[..*i].contains('\n')).map(|i| (s[..i].trim(), s[i + c.len()..].trim()));
    let head = of("：").or_else(|| of(": ")).filter(|v| !v.0.is_empty() && !v.1.is_empty());
    head.unwrap_or_else(|| (s.lines().next().unwrap_or_default(), s))
}
fn snap(s: &str, mut n: usize) -> usize { n = n.min(s.len()); while !s.is_char_boundary(n) { n -= 1; } n }
/// As much of a text as is laid out, and how much is left.
fn clip(s: &str) -> (&str, usize) { if s.len() <= MOST { return (s, 0); } let mut n = MOST; while !s.is_char_boundary(n) { n -= 1; } (&s[..n], s.len() - n) }

impl Chunk {
    /// Where one of a text's links leads to.
    pub fn link(&self, ord: u64, n: u16) -> Option<&str> { self.links.iter().filter(|l| l.0 == ord).nth((n as usize).checked_sub(1)?).map(|l| &*l.1) }
    /// The parts of what's selected that are in here, as they're copied.
    pub fn copy(&self, sel: impl Fn(u64, usize) -> Range<usize>, out: &mut String) {
        for p in &self.puts {
            let (ord, rich, lead, next) = match p { Put::Text { ord, rich, lead, next, .. } => (*ord, rich, lead.as_str(), *next), Put::Pane { ord, rich, .. } => (*ord, rich, "", "\n"), _ => continue };
            // It may have changed since it was selected.
            let r = sel(ord, rich.text.len());
            let r = snap(&rich.text, r.start)..snap(&rich.text, r.end);
            if r.is_empty() { continue; }
            if r.start == 0 && !out.is_empty() { *out += lead; }
            *out += &rich.said(r.clone());
            if r.end == rich.text.len() { *out += next; }
        }
    }
}

/// What a line of a difference is, where it begins in what's shown, the number it has or had, and the one that it's at now.
type Lined = (usize, char, Option<u32>, u32);
/// Takes a difference apart: its lines as they are in the file, and what became of each. As many as a part says it has belong to it, whatever they look like.
fn apart(s: &str) -> (String, Vec<Lined>) {
    let mut out = String::with_capacity(s.len());
    let mut lines: Vec<Lined> = vec![];
    let (mut old, mut new, mut left) = (None::<u32>, None::<u32>, (0u32, 0u32));
    // Not everyone who writes one by hand puts a space before what stays.
    let inset = s.split('\n').all(|p| p.is_empty() || p.starts_with([' ', '+', '-', '@', '\\']) || ["diff ", "index "].iter().any(|h| p.starts_with(h)));
    for p in s.split('\n') {
        let now = new.unwrap_or(1).max(1);
        let up = |n: &mut Option<u32>| { let v = *n; if let Some(n) = n { *n += 1; } v };
        let inside = left != (0, 0);
        let (c, n, text) = if let Some(h) = p.strip_prefix("@@ -").filter(|_| !inside) {
            let one = |s: Option<&str>| -> Option<(u32, u32)> { let mut v = s?.split(' ').next()?.split(','); Some((v.next()?.parse().ok()?, v.next().map_or(Some(1), |n| n.parse().ok())?)) };
            let (a, b) = (one(Some(h)), one(h.split_once(" +").map(|h| h.1)));
            (old, new, left) = (a.map(|a| a.0), b.map(|b| b.0), (a.map_or(0, |a| a.1), b.map_or(0, |b| b.1)));
            ('@', None, p)
        } else if p.starts_with("@@") && !inside { ('@', None, p) } else if !inside && (p.starts_with("+++ ") || p.starts_with("--- ")) { (' ', None, p) } else {
            match p.chars().next() {
                Some('-') => { left.0 = left.0.saturating_sub(1); ('-', up(&mut old), &p[1..]) }
                Some('+') => { left.1 = left.1.saturating_sub(1); ('+', up(&mut new), &p[1..]) }
                Some('\\') => ('\\', None, p),
                _ => { left = (left.0.saturating_sub(1), left.1.saturating_sub(1)); up(&mut old); (' ', up(&mut new), if inside || inset { p.strip_prefix(' ').unwrap_or(p) } else { p }) }
            }
        };
        if !lines.is_empty() { out.push('\n'); }
        lines.push((out.len(), c, n, now));
        out += text;
    }
    (out, lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_line_that_differs_is_shown_as_it_is_in_the_file() {
        let (s, v) = apart("@@ -4,4 +4,3 @@ x\n ## a\n--- `b`\n-- c\n+- d\n \ty\n\\ No newline");
        assert_eq!(s, "@@ -4,4 +4,3 @@ x\n## a\n-- `b`\n- c\n- d\n\ty\n\\ No newline");
        assert_eq!(v.iter().map(|l| (l.1, l.2)).collect::<Vec<_>>(), [('@', None), (' ', Some(4)), ('-', Some(5)), ('-', Some(6)), ('+', Some(5)), (' ', Some(6)), ('\\', None)]);
        assert!(v.iter().all(|l| l.0 == 0 || s.as_bytes()[l.0 - 1] == b'\n'));
        // Written by hand, without saying where it is and without a space before what stays.
        assert_eq!(apart("a\n-b\n+c\n d").0, "a\nb\nc\n d");
        assert_eq!(apart("--- a/x\n+++ b/x\n@@ -1 +1 @@\n-b\n+c").0, "--- a/x\n+++ b/x\n@@ -1 +1 @@\nb\nc");
    }
    #[test]
    fn whole_parts_go_first() {
        assert_eq!(shorter("09:54 · magpie/deepseek/flash · 3.4s · 15.4k(C55%) · 448 tok/s"), ["09:54 · magpie/deepseek/flash · 3.4s · 15.4k(C55%) · 448 tok/s", "09:54 · magpie/deepseek/flash · 3.4s · 15.4k(C55%)", "09:54 · flash · 3.4s · 15.4k(C55%)", "09:54 · flash · 3.4s", "09:54 · flash"]);
        assert_eq!((shorter("已中断"), shorter("a · b · c")), (vec!["已中断".to_owned()], vec!["a · b · c".to_owned(), "a · b".into()]));
        assert_eq!(["ab …", "ab…", "ab ", "…"].map(|s| trim(s.into())), ["ab…", "ab…", "ab ", "…"]);
    }
}
