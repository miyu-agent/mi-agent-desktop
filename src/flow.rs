//! The conversation in its place: which turns are laid out, how far it's scrolled and what it follows, what's selected, and what's under the pointer.

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use qingqi::area::word;
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::window::Cursor;

use crate::bend::{Bend, STEP, ease};
use crate::clock::now;
use crate::look::{Look, Set, Tone, a};
use crate::md::{BACK, NOTE};
use crate::page::{self, Act, Body, Chunk, Fold, Put, Way};
use crate::figs::Figs;
use crate::paths::{self, Paths};
use crate::pics::{Pics, Seen as Shows, Shot};
use crate::cards::Cards;
use crate::rich::{Chip, Rich, What};
use crate::signs::{Sign, Signs, TURN, TURNS};
use crate::say;
use crate::talk::{From, Part, Turn};
use crate::words::tr;

/// A turn that's laid out, or how high it was. `of` is what that depends on.
#[derive(Default)]
struct Sheet { of: Option<(u32, bool, bool, u32, bool)>, chunks: Vec<Rc<Chunk>>, /** In pixels, with what's below it. */ h: f32 }
/// A place in the text: which turn, which text in it, and which byte.
type Spot = (u32, u64, usize);
/// A part that's in sight, where, and what's to be seen of it. In pixels.
struct Seen { turn: u32, chunk: Rc<Chunk>, x: f32, y: f32, clip: [f32; 4], shown: f32, /** How much of what's behind it. */ back: f32, /** How far open it is, which is how light the ground of it is. */ lit: f32, /** What's written in it still has so far to go up. */ off: f32 }
/// What the pointer has hold of.
enum Held { Bar(f32), Pane(u64, f32), /** Text, from here on, what a press alone does, and whether that waits: another press takes a word. */ Text(Option<(u32, Act)>, bool), Press(u32, Act) }

/// What keeps its place while nobody scrolls, by what a press on it does or by which part of a turn it is.
#[derive(Clone, PartialEq, Debug)]
enum On { Line(Act), Part(u32, u32) }
/// The turn that's in, and how far below the top of what's seen it is, in pixels.
type Mark = (u32, On, f32);
/// Whoever presses twice out of habit does it within this. What the first one opened stays open.
const SECOND: Duration = Duration::from_millis(300);

/// Steps that open together, or one other thing: which ones, how high they are, how high as far as they're open, and how far that is.
struct Run { from: usize, len: usize, all: f32, high: f32, open: f32 }
/// How much of something is there while it opens. Of what's higher than the window only as much as can be in sight takes part, so that it's as quick in either direction, however long it is.
fn part(all: f32, open: f32, most: f32) -> f32 { if open >= 1.0 { all } else { all.min(most) * open } }
/// So much of the time is over in the first frame, in seconds. It's to be seen at once that something opens.
const FIRST_STEP: f32 = 0.008;
/// It's on its way to a turn. How far it had to go, in points, and how much of that is done.
struct Trip { key: u32, /** How far into it, in pixels. */ into: f32, off: f32, t: f32 }
/// Goes to the first one there is.
const FIRST: u32 = u32::MAX;
/// No more than so many windows of what's in between are gone through.
const FAR: f32 = 1.5;
/// How long that takes, in seconds.
const TRIP: f32 = 0.42;
/// A message on its way from where it was written, in points, to its place.
struct Flight { key: u32, from: [f32; 2], t: f32 }
const FLIGHT: f32 = 0.34;
/// How long that's to be seen that was gone to.
const FOUND: f32 = 1.4;

/// What the conversation looks like now. Whenever that changes all is laid out again.
#[derive(Clone, PartialEq)]
struct Of { w: f32, k: f32, look: Look, tone: Tone, set: Set }

pub struct View<'a> { pub plain: bool, pub p: &'a mut Painter, pub k: f32, /** In points. */ pub rect: [f32; 4], pub look: &'a Look, pub tone: &'a Tone, pub set: &'a Set, pub signs: &'a Signs, pub pics: &'a Pics, pub figs: &'a Figs, /** Where the session is. */ pub dir: &'a std::path::Path, /** The last turn is still going on. */ pub busy: bool, /** It waits before it tries again. */ pub waits: bool, pub pointer: Option<(f32, f32)>, /** Something covers it from here on down, in points. */ pub floor: f32 }

/// The message that what's read belongs to, named above it: whose turn, how far into that it is, what it says, and where it stands, in pixels.
struct Pin { turn: u32, into: f32, said: String, at: [f32; 4] }
/// How much room that takes, and how far below the top something is put that's gone to, in points.
const PIN: f32 = 34.0;
const ROOM: f32 = PIN + 10.0;
/// What's below the pointer is meant once it has been there for so long.
const PASSES: Duration = Duration::from_millis(120);
/// Presses that are counted together come faster than this. It's a little longer than that takes, as they may have to wait for a frame.
const AGAIN: Duration = Duration::from_millis(700);

pub struct Flow {
    pin: Option<Pin>, /** It's under the pointer. */ pin_lit: bool, /** Where the link under the pointer is. */ on_link: Option<[f32; 4]>, /** It stays where the answer begins. */ halts: bool, cards: Option<Cards>,
    /** It followed the newest until something was opened: whether that was only to the beginning of the answer, and what's open since then. */ back: Option<(bool, Vec<(u32, Act)>)>, /** What was opened or closed last, while nobody has scrolled since. */ line: Option<(u32, Act)>, /** That was the case before anything was named above the text, and it's no reason to. */ quiet: bool, /** What keeps its place: the first one that's still there. */ marks: Vec<Mark>, /** The turns in sight, and how far below the top they begin. */ tops: Vec<(u32, f32)>, /** Links in sight that what's known of them has come too late for: a card there would move what's read. */ still: Vec<(u32, Box<str>)>, /** What's drawn is so far from where it's scrolled to, as it begins on a whole pixel. */ shift: f32, /** What's closed soon, unless another press follows. */ soon: Option<(Instant, u32, Act)>, /** What the last press did, and for how long another one means only that. */ did: Option<(u32, Act, Duration)>, /** How many of them belong together so far. */ count: u32, /** A second press on what's open takes a word if it comes this soon after the first. */ twice: Duration, /** When the button went down. */ since_down: Instant, /** When and where it did last, whatever was there. */ pressed: Option<(Instant, (f32, f32))>, /** When it was last scrolled. */ went: Option<Instant>,
    /** Files that are named in what's seen, where they're looked for, and the one under the pointer. */ paths: Option<Rc<Paths>>, dir: PathBuf, named: Option<(u32, u64, usize)>,
    sheets: HashMap<u32, Sheet>, of: Option<Of>, epoch: u32, pub scroll: Scroll,
    /** It stays with the newest. */ stick: bool, /** It begins so far from its beginning, in points, and not with its end. */ first: Option<f32>, /** It's to go to this place once that's laid out, and there was no such one. */ aim: Option<paths::Spot>, pub lost: bool, /** But not past the beginning of the answer. */ hold: bool, /** There's something new below. */ pub fresh: bool,
    /** The turn at the top, how far it's scrolled out, in pixels, and where everything was then, in points. */ anchor: Option<(u32, f32, f32)>, /** Where to go next. */ goal: Option<(u32, f32)>, /** What was just gone to within a turn: that, its part and which of it, from where to where in there, and since when. */ found: Option<(u32, (u32, u32), [f32; 2], Instant)>, trip: Option<Trip>, flight: Option<Flight>, /** The last turn when this was first looked at. What's older than that has been there all along. */ newest: Option<u32>, /** What's higher than this isn't all seen to open, in pixels. */ most: f32, /** Steps that would have been folded up while they were read: the turn and the part of it. */ pub kept: Vec<(u32, usize)>, up: bool, last: Option<Instant>, /** How fast it follows. */ speed: f32,
    /** What's open how far: the turn, the part of it, and which of that one's. Then whether its end stays where it is, and not its beginning. */ folds: HashMap<(u32, u32, u32), (Bend, bool)>, /** What has only just come, by turn, part and what of that. */ born: HashMap<(u32, u32, u32), Instant>, /** How long it takes to. */ comes: f32, rolls: HashMap<u64, Roll>, panes: HashMap<u64, Scroll>, seen: Vec<Seen>, rect: [f32; 4], k: f32,
    sel: Option<(Spot, Spot)>, held: Option<Held>, /** Where the button went down, until the pointer has left that. */ from: Option<(f32, f32)>, /** The newest turn, and how it was when it was last looked at. */ news: Option<(u32, u32)>, at: (f32, f32), since: Instant, moving: bool, /** What's lit: which part, and which of what can be pressed in it. */ lit: Option<(usize, Option<usize>)>,
}
/// The word there, or the line.
fn bounds(said: &str, i: usize, all: bool) -> Range<usize> { if all { said[..i].rfind('\n').map_or(0, |i| i + 1)..said[i..].find('\n').map_or(said.len(), |n| i + n) } else { word(said, i) } }
impl Default for Flow { fn default() -> Self { Flow { news: None, from: None, pin: None, pin_lit: false, on_link: None, halts: false, cards: None, back: None, line: None, quiet: false, marks: vec![], tops: vec![], still: vec![], shift: 0.0, soon: None, did: None, count: 0, twice: Duration::from_millis(160), since_down: Instant::now(), pressed: None, went: None, paths: None, dir: PathBuf::new(), named: None, sheets: HashMap::new(), of: None, epoch: 0, scroll: Scroll::default(), stick: true, first: None, aim: None, lost: false, hold: false, fresh: false, anchor: None, goal: None, trip: None, flight: None, newest: None, found: None, most: f32::MAX, kept: vec![], up: false, last: None, speed: 0.0, folds: HashMap::new(), born: HashMap::new(), comes: COMES, rolls: HashMap::new(), panes: HashMap::new(), seen: vec![], rect: [0.0; 4], k: 1.0, sel: None, held: None, at: (0.0, 0.0), since: Instant::now(), moving: false, lit: None } } }

/// The newest lines of something: how many there were, how far they still have to move up, and how fast they do.
struct Roll { past: f32, off: f32, speed: f32, last: Instant }
/// Moves `off`, how far something still has to go, towards 0: from standing still and to standing still, whatever is added on the way.
fn spring(off: &mut f32, speed: &mut f32, dt: f32) {
    // As fast as it can be without going too far. In small steps, as some screens show few frames.
    const PULL: f32 = 13.0;
    let n = (dt / 0.004).ceil().max(1.0);
    for _ in 0..n as u32 { let h = dt / n; *speed += (PULL * PULL * *off - 2.0 * PULL * *speed) * h; *off -= *speed * h; }
}
/// Slow at both ends, for what's looked at all the way.
fn glide(t: f32) -> f32 { let t = t.clamp(0.0, 1.0); if t < 0.4 { t * t * 2.5 } else { 1.0 - (1.0 - t).powi(2) / 0.6 } }
/// Goes on by so many windows of it, less what stays in sight.
pub fn roll(s: &mut Scroll, by: f32) { let d = by * (s.view - 60.0); if qingqi::design::motion() { s.wheel(d / 6.0, true, false); } else { let to = s.at + d; s.to(to); } }
/// So long something new takes to show, and how far below its place it begins, in points.
const COMES: f32 = 0.38;
const BELOW_IT: f32 = 4.0;

/// Which of its pictures a sign that turns shows, and how long until the next one.
pub fn turning(since: Instant) -> (u32, Duration) { let (ms, one) = (since.elapsed().as_millis() as u32, TURN / TURNS); (ms / one % TURNS, Duration::from_millis((one - ms % one) as u64)) }
fn sooner(a: &mut Option<Duration>, d: Duration) { *a = Some(a.map_or(d, |a| a.min(d))); }

/// What's behind a picture that something shines through: what's drawn in it can always be told from it.
pub fn behind(clear: Option<f32>, t: &Tone) -> qingqi::el::Color {
    let dark = t.view[0] < 128;
    match clear { Some(l) if dark && l < 0.3 => [0xe6, 0xe8, 0xeb, 255], Some(l) if !dark && l > 0.78 => [0x3a, 0x40, 0x47, 255], _ => t.code }
}
/// Room between what's written and the sides, in points.
pub fn side(w: f32) -> f32 { if w < 600.0 { 18.0 } else { 30.0 } }
const TOP: f32 = 16.0;
const END: f32 = 26.0;
const BELOW: f32 = 30.0;
/// Laying out what isn't in sight yet may take this long in a frame.
const SPARE: Duration = Duration::from_millis(6);
/// What only shimmers is drawn this often.
pub const FRAME: Duration = Duration::from_millis(33);

/// Has a light run along text that was just drawn from `x` on: what it's near to goes from one colour towards another. `long` is how many milliseconds it takes, and `band` how wide it is, or 0 for a third of the text.
#[allow(clippy::too_many_arguments)]
pub fn glow(v: &mut [qingqi::paint::Quad], x: f32, wide: f32, since: Instant, long: f32, from: qingqi::el::Color, to: qingqi::el::Color, band: f32) {
    let band = if band > 0.0 { band } else { (wide * 0.35).max(1.0) };
    let at = x - band + (since.elapsed().as_secs_f32() * 1000.0 % long) / long * (wide + band * 2.0);
    for q in v { let near = 1.0 - ((q.rect[0] + q.rect[2] / 2.0 - at).abs() / band).min(1.0); let c = crate::look::mix(from, to, near); q.color = [c[0], c[1], c[2], (from[3] as f32 + (to[3] as f32 - from[3] as f32) * near) as u8]; }
}

impl Flow {
    // ---------- Where it is ----------

    /// How far down it is, or will be once it has been drawn.
    pub fn down_to(&self) -> f32 { self.first.unwrap_or(self.scroll.at) }
    /// One that's read from its beginning, or from so far down.
    pub fn read(at: f32) -> Flow { Flow { stick: false, first: Some(at), ..Flow::default() } }
    /// Whether it stays with the newest.
    pub fn sticks(&self) -> bool { self.stick }
    /// Whether it's still to go to a place in it.
    pub fn aims(&self) -> bool { self.aim.is_some() }
    /// Goes to a place in it.
    pub fn aim(&mut self, s: paths::Spot) { self.aim = Some(s); self.stay(); }
    /// How far down a place is, in pixels from where the first turn begins.
    fn find(&self, turns: &[Turn], s: &paths::Spot) -> Option<f32> {
        let (mut y, mut same) = (0.0, 0);
        for t in turns {
            for c in self.sheets.get(&t.key).into_iter().flat_map(|s| &s.chunks) {
                match s {
                    // The second one of the same name has a number after it.
                    paths::Spot::Title(w) => if let Some(t) = &c.title { if **t == **w { return Some(y); } if w.strip_prefix(&**t).and_then(|r| r.strip_prefix('-')).and_then(|r| r.parse().ok()).is_some_and(|n: u32| { same += 1; same == n + 1 }) { return Some(y); } },
                    paths::Spot::Line(n) => for p in &c.puts { if let Put::Gutter { at, high, lines, .. } = p && let Some(l) = lines.iter().find(|l| l.2 >= *n) { return Some(y + at[1] + (l.0 as f32 - 2.0).max(0.0) * high); } },
                }
                y += self.own(t.key, c);
            }
            y += BELOW * self.k;
        }
        None
    }

    /// All of it is laid out again, as something it depends on has changed.
    pub fn renew(&mut self) { self.epoch += 1; }
    /// Looks at everything again, though what's the same stays as it is.
    pub fn again(&mut self) { for o in self.sheets.values_mut().filter_map(|s| s.of.as_mut()) { o.0 = u32::MAX; } }
    /// The same, but only for what can be seen. The rest is laid out anew anyway once it's there.
    pub fn again_seen(&mut self) { for s in &self.seen { if let Some(o) = self.sheets.get_mut(&s.turn).and_then(|s| s.of.as_mut()) { o.0 = u32::MAX; } } }
    /// Follows the newest from now on: up to where the answer begins, or all the way.
    pub fn follow(&mut self, all: bool) { self.away_from(); (self.stick, self.hold, self.fresh, self.up, self.trip) = (true, !all, false, false, None); }
    /// Goes to a turn.
    pub fn go(&mut self, key: u32) { self.away_from(); (self.goal, self.stick, self.hold) = (Some((key, 0.0)), false, false); }
    /// Goes from the sign for a note to what it says, or back to the first one for it.
    pub fn jump(&mut self, turn: u32, part: u32, to: &str) {
        let Some(s) = self.sheets.get(&turn) else { return };
        let (n, back) = to.strip_prefix(NOTE).map(|n| (n, false)).or_else(|| Some((to.strip_prefix(BACK)?, true))).unwrap_or_default();
        let (lead, sign) = (format!("[^{n}]: "), format!("{NOTE}{n}"));
        let mut y = 0.0;
        for c in &s.chunks {
            for q in c.puts.iter().filter(|_| c.part == part) {
                let Put::Text { at, ord, rich, lead: l, .. } = q else { continue };
                let (from, high) = if !back { if *l != lead { continue; } (0.0, rich.high()) } else { let Some(i) = c.links.iter().filter(|l| l.0 == *ord).position(|l| *l.1 == *sign) else { continue }; rich.link_row(i as u16 + 1) };
                (self.goal, self.found) = (Some((turn, y + at[1] + from - self.rect[3] * self.k / 2.0)), Some((turn, (c.part, c.sub), [at[1] + from, high], Instant::now())));
                return self.stay();
            }
            y += self.own(turn, c);
        }
    }
    /// It follows no more, and what's in sight stays where it is.
    pub fn stay(&mut self) { self.away_from(); (self.stick, self.hold) = (false, false); }
    /// Someone goes elsewhere, and what was opened or closed before doesn't matter for that.
    fn away_from(&mut self) { (self.back, self.line, self.quiet) = (None, None, false); }
    /// Goes to the message that's named above the text.
    pub fn to_asked(&mut self) { if let Some(p) = &self.pin { (self.goal, self.trip) = (Some((p.turn, p.into)), None); self.stay(); } }
    /// How far into its turn that begins, and how high it is.
    fn place_of(&self, turn: u32, on: &On) -> Option<(f32, f32)> {
        let mut y = 0.0;
        for r in self.sheets.contains_key(&turn).then(|| self.runs(turn))? {
            let mut at = 0.0f32;
            for c in &self.sheets[&turn].chunks[r.from..r.from + r.len] {
                let own = self.own(turn, c);
                if match on { On::Line(a) => c.hits.iter().any(|h| h.act == *a), On::Part(part, sub) => (c.part, c.sub) == (*part, *sub) } { return Some((y + at.min(r.high), own)); }
                at += own;
            }
            y += r.high;
        }
        None
    }
    /// Which turn has what keeps its place, and how far into that the top is then.
    fn kept_at(&self, turns: &[Turn]) -> Option<(usize, f32)> {
        self.marks.iter().find_map(|(turn, on, y)| {
            let i = turns.iter().position(|t| t.key == *turn)?;
            let (at, high) = self.place_of(*turn, on)?;
            // Of something that's lower now no more than all of it is above the top.
            Some((i, at - if let On::Part(..) = on { y.max(-high) } else { *y }))
        })
    }
    /// Something was just opened or closed there. What was pressed stays where it is, also at the end and while more comes, and only what's below it moves.
    pub fn opened(&mut self, turn: u32, act: Act, open: bool) {
        let mut back = if self.stick { Some((self.hold, vec![])) } else { self.back.take() };
        if let Some((_, v)) = &mut back {
            // What's in it is closed with it.
            v.retain(|(t, a)| *t != turn || *a != act && !(!open && matches!((a, &act), (Act::Step(p, _), Act::Group(q)) if p == q)));
            if open { v.push((turn, act.clone())); }
        }
        // It goes back to the end at once, and not up first.
        let ends = back.as_ref().is_some_and(|b| b.1.is_empty());
        let quiet = self.quiet || self.pin.is_none();
        self.stay();
        (self.back, self.quiet, self.up) = (back, quiet, false);
        let on = On::Line(act.clone());
        let y = self.tops.iter().find(|t| t.0 == turn).and_then(|t| Some(t.1 + self.place_of(turn, &on)?.0));
        self.line = Some((turn, act));
        if let Some(y) = y {
            self.marks.insert(0, (turn, on, y));
            // Else what it's called stays in sight when it's closed from further down.
            if !open && !ends && y < ROOM * self.k && let Some(t) = self.tops.iter().find(|t| t.0 == turn) { (self.goal, self.trip) = (Some((turn, y - t.1 + (TOP - ROOM) * self.k)), None); }
        }
    }
    /// What a press closes, once no other one can follow it.
    pub fn late(&mut self) -> Option<(u32, Act)> { let l = self.soon.take_if(|s| s.0 <= now()).map(|s| (s.1, s.2)); if l.is_some() { self.count = 0; } l }
    /// The pointer goes away from what was pressed, so nothing follows. True if that does something.
    pub fn leaves(&mut self, x: f32, y: f32) -> bool {
        let now = now();
        let far = self.from.is_none_or(|f| (f.0 - x).abs().max((f.1 - y).abs()) >= 5.0);
        self.held.is_none() && far && self.soon.as_mut().is_some_and(|s| std::mem::replace(&mut s.0, now) > now)
    }
    /// What's at the right has only one turn.
    pub fn jump_leaf(&mut self, part: u32, to: &str) { if let Some(t) = self.seen.first().map(|s| s.turn) { self.jump(t, part, to); } }
    pub fn opened_leaf(&mut self, act: Act, open: bool) { if let Some(t) = self.seen.first().map(|s| s.turn) { self.opened(t, act, open); } else { self.stay(); } }
    /// A message comes from there, in points, where its text began.
    pub fn fly(&mut self, key: u32, from: [f32; 2]) { if qingqi::design::motion() { self.flight = Some(Flight { key, from, t: 0.0 }); } }
    /// How far that one has come.
    pub fn flown(&self) -> f32 { self.flight.as_ref().map_or(1.0, |f| glide(f.t)) }
    /// Much of it looks different from one frame to the next.
    pub fn moves(&self) -> bool { self.moving || self.flight.is_some() || self.folds.values().any(|f| f.0.moving()) }
    /// It's on its way to the newest.
    pub fn follows(&self) -> bool { self.stick && self.moving }
    /// How far it is to the end, in points.
    pub fn away(&self) -> f32 { self.scroll.most() - self.scroll.at }
    /// What's before it may be wanted soon.
    /// Not because something was opened: what comes above it could move that.
    pub fn is_near_top(&self) -> bool { self.scroll.at < 200.0 && !self.stick && self.line.is_none() }
    pub fn has(&self, x: f32, y: f32) -> bool { let r = self.rect; x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }
    fn moved(&mut self, by: f32) { self.went = Some(Instant::now()); self.trip = None; self.away_from(); if by < 0.0 || by > 0.0 && self.hold { (self.stick, self.hold) = (false, false); } if by > 0.0 && !self.stick { self.up = true; } }
    pub fn wheel(&mut self, dy: f32, wheel: bool, end: bool) {
        // A place that scrolls by itself comes first, as long as there's more in it.
        let (x, y) = (self.at.0 * self.k, self.at.1 * self.k);
        let pane = self.seen.iter().find_map(|s| s.chunk.puts.iter().find_map(|p| if let Put::Pane { at, id, .. } = p { inside(s.on(*at), s.clip, x, y).then_some(*id) } else { None }));
        if let Some(p) = pane.and_then(|i| self.panes.get_mut(&i)) && (end || dy < 0.0 && p.at > 0.0 || dy > 0.0 && p.at < p.most()) { p.wheel(dy, wheel, end); return; }
        self.scroll.wheel(dy, wheel, end);
        self.moved(dy);
    }
    /// By so many points, or by pages.
    pub fn page(&mut self, by: f32) { roll(&mut self.scroll, by); self.moved(by); }
    pub fn top(&mut self) { self.go(FIRST); }

    // ---------- Laying it out ----------

    /// Links in sight that stay as they are. One that an answer ends with may become a card all the same, as there's nothing below that it could move: if the end is followed, that's as if more was written.
    fn stays(&self, turns: &[Turn]) -> Vec<(u32, Box<str>)> {
        let ends = |s: &Seen| turns.last().is_some_and(|t| t.key == s.turn && t.parts.len() == s.chunk.part as usize) && self.sheets.get(&s.turn).is_some_and(|o| !o.chunks.iter().any(|c| c.part == s.chunk.part && c.sub > s.chunk.sub));
        self.seen.iter().filter(|s| !s.chunk.full && !ends(s)).filter_map(|s| Some((s.turn, s.chunk.card.clone()?))).collect()
    }
    /// The turn that's still answered.
    fn live(&self, v: &View, turns: &[Turn]) -> Option<u32> { turns.last().filter(|_| v.busy).map(|t| t.key) }
    /// The turns with links that may become cards now. `new` leaves out those that are laid out again anyway, which some are only once they're near.
    fn late_cards(&self, v: &View, turns: &[Turn], new: bool) -> Vec<u32> {
        let live = self.live(v, turns);
        let may = |t: u32, c: &Chunk| !c.full && c.card.as_ref().is_some_and(|u| !self.still.iter().any(|s| s.0 == t && s.1 == *u) && page::told_of(&v.pics.cards, u).is_some());
        self.sheets.iter().filter(|(t, s)| Some(**t) != live && !(new && s.of.is_some_and(|o| o.0 == u32::MAX)) && s.chunks.iter().any(|c| may(**t, c))).map(|(t, _)| *t).collect()
    }
    fn lay(&mut self, v: &mut View, turns: &[Turn], i: usize) -> bool {
        let (t, last) = (&turns[i], i + 1 == turns.len());
        let of = Some((t.age, v.busy && last, v.waits && last, self.epoch, last));
        let s = self.sheets.entry(t.key).or_default();
        if s.of == of { return false; }
        let live = v.busy && last;
        let long = v.look.n.fold * v.look.n.motion / 1000.0;
        // What's to be open how far, once all of it is laid out: that may take a while.
        let mut want: Vec<((u32, u32, u32), f32, f32, bool)> = vec![];
        for (i, p) in t.parts.iter().enumerate() {
            let Part::Steps { v: steps, .. } = p else { continue };
            let mut open = page::is_open(t, i, live, v.set);
            let part = i as u32 + 1;
            // They aren't folded up under someone who reads them.
            if !open && matches!(p, Part::Steps { open: None, .. }) && !self.stick && self.folds.get(&(t.key, i as u32, 0)).is_some_and(|f| f.0.end() > 0.0) && self.seen.iter().any(|s| s.turn == t.key && s.chunk.part == part && s.chunk.fold.is_steps()) { open = true; self.kept.push((t.key, i)); }
            let mut to = |f: Fold, open: bool, long: f32, new: bool| want.push(((t.key, i as u32, f.key()), open as u8 as f32, long, new));
            to(Fold::Steps, open, long, true);
            // While all of them are folded up, what's in them stays as it is.
            for (j, s) in steps.iter().enumerate() { if open { to(Fold::Shut(j as u32), page::has_shut(s, v.set, &v.look.n), long * 0.85, true); } to(Fold::Body(j as u32), page::is_wide(s, v.set), long * 0.85, s.kind == crate::talk::Kind::Think && v.set.own.whole); }
        }
        // What came in from elsewhere is a line until all of it is wanted.
        let woke = if let From::Woke(w) = &t.from { w.len() as u32 } else { 0 };
        for (part, sub) in (0..woke).map(|i| (0, i)).chain(t.parts.iter().enumerate().filter(|(_, p)| matches!(p, Part::Note { how: crate::talk::Tell::Woke, .. })).map(|(i, _)| (i as u32 + 1, 0))) {
            let key = (t.key, part.wrapping_sub(1), Fold::Note(sub).key());
            let open = t.is_wide(part, sub);
            if open || self.folds.contains_key(&key) { want.push((key, open as u8 as f32, long * 0.85, false)); }
        }
        let temp = t.made.as_ref().map_or(vec![], |m| crate::turns::passing(turns[..i].iter().filter_map(|t| t.made.as_ref()), m));
        // What it was before, also when it has to be laid out anew.
        let was: Vec<(u32, u32)> = s.chunks.iter().map(|c| (c.part, c.sub)).collect();
        let known = s.of.is_some();
        let old = if s.of.is_some_and(|o| o.3 == self.epoch) { std::mem::take(&mut s.chunks) } else { vec![] };
        let folds = &self.folds;
        let shown = |i: usize, f: Fold| {
            let key = (t.key, i as u32, f.key());
            let (new, old) = (want.iter().find(|w| w.0 == key).map(|w| w.1), folds.get(&key).map(|f| &f.0));
            new.or(old.map(|f| f.end())).is_some_and(|f| f > 0.0) || qingqi::design::motion() && old.is_some_and(|f| f.now() > 0.0)
        };
        let calm = page::calm(v.look, v.tone);
        let still: Vec<Box<str>> = self.still.iter().filter(|s| s.0 == t.key).map(|s| s.1.clone()).collect();
        s.chunks = page::turn(&mut Way { plain: v.plain, p: v.p, k: v.k, w: self.of.as_ref().unwrap().w, look: v.look, tone: v.tone, set: v.set, pics: v.pics, figs: v.figs, dir: v.dir, temp: &temp, calm: &calm, still: &still }, t, last, live, v.waits && last, shown, &old);
        s.of = of;
        for (key, to, long, new) in want { let f = self.folds.entry(key).or_insert_with(|| (Bend::new(if new { to } else { 0.0 }, long), false)); if f.0.end() != to { f.0.lasts(long); f.0.go(to); f.0.step(FIRST_STEP); f.1 = self.stick; } }
        // What comes while someone looks on comes gently.
        if qingqi::design::motion() && last && (live || known) && self.last.is_some() && (known && !was.is_empty() || !known && self.newest.is_some_and(|n| t.key > n)) {
            let now = Instant::now();
            for c in self.sheets[&t.key].chunks.iter().filter(|c| c.fold != Fold::Steps || live) { if !matches!(c.fold, Fold::Body(_) | Fold::Shut(_) | Fold::Note(_)) && !was.contains(&(c.part, c.sub)) { self.born.insert((t.key, c.part, c.sub), now); } }
        }
        true
    }
    /// How far something new has come, which is the same all through a frame. What belongs to a step comes with it.
    fn age(&self, key: u32, c: &Chunk) -> f32 { let sub = match c.fold { Fold::Body(j) | Fold::Shut(j) => j * 3 + 1, _ => c.sub }; self.born.get(&(key, c.part, sub)).map_or(1.0, |b| ease(self.last.unwrap_or_else(Instant::now).saturating_duration_since(*b).as_secs_f32() / self.comes)) }
    /// How high it is by now, with its steps as far open as they are.
    fn high(&self, key: u32, k: f32) -> f32 { self.runs(key).iter().map(|r| r.high).sum::<f32>() + BELOW * k }
    fn runs(&self, key: u32) -> Vec<Run> {
        let v = &self.sheets[&key].chunks;
        let (mut out, mut i) = (vec![], 0);
        while let Some(c) = v.get(i) {
            let len = if c.fold.is_steps() { v[i..].iter().take_while(|d| d.fold.is_steps() && d.part == c.part).count() } else { 1 };
            let (open, all) = (self.open(key, c), v[i..i + len].iter().map(|c| self.own(key, c)).sum());
            out.push(Run { from: i, len, all, high: part(all, open, self.most), open });
            i += len;
        }
        out
    }
    fn fold(&self, key: (u32, u32, u32)) -> f32 { self.folds.get(&key).map_or(1.0, |f| f.0.now()) }
    /// How far open the steps of its part are.
    fn open(&self, key: u32, c: &Chunk) -> f32 { if c.fold.is_steps() { self.fold((key, c.part - 1, 0)) } else { 1.0 } }
    /// How far open it is within that.
    fn within(&self, key: u32, c: &Chunk) -> f32 { match c.fold {
        // What there is to it takes its place at once: they're never both there.
        Fold::Shut(j) if self.folds.get(&(key, c.part.wrapping_sub(1), Fold::Body(j).key())).is_some_and(|f| f.0.now() > 0.0) => 0.0,
        Fold::Body(_) | Fold::Shut(_) | Fold::Note(_) => self.fold((key, c.part.wrapping_sub(1), c.fold.key())), Fold::Grows => self.age(key, c), _ => 1.0 } }
    /// How high it is then.
    fn own(&self, key: u32, c: &Chunk) -> f32 {
        let g = self.within(key, c);
        match self.stood(key, c) { Some(s) if g > 0.0 && g < 1.0 => s.h + (c.h.min(self.most.max(s.h)) - s.h) * g, _ => part(c.h, g, self.most) }
    }
    /// What's there instead while it isn't open.
    fn stood(&self, key: u32, c: &Chunk) -> Option<&Rc<Chunk>> { let Fold::Body(j) = c.fold else { return None }; self.sheets[&key].chunks.iter().find(|o| o.part == c.part && o.fold == Fold::Shut(j)) }
    /// Whether it's the end of it that stays where it is while it opens or closes.
    fn ends(&self, key: u32, part: u32, fold: u32) -> bool { self.folds.get(&(key, part, fold)).is_some_and(|f| f.1) }
    /// About how high it will be.
    fn guess(t: &Turn, w: f32, k: f32) -> f32 {
        let n: usize = t.parts.iter().map(|p| match p { Part::Say(s) => s.len() / 2 + s.matches('\n').count() * 30, _ => 60 }).sum::<usize>() + if let From::User { text, .. } = &t.from { text.len() / 2 } else { 0 };
        (n as f32 * 14.0 * k / w).ceil() * 24.0 * k + 150.0 * k
    }

    /// Draws it, and says when it looks different by itself.
    pub fn draw(&mut self, v: &mut View, turns: &[Turn]) -> Option<Duration> {
        let (k, r) = (v.k, v.rect);
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0.016, |l| (now - l).as_secs_f32()).clamp(0.003, 0.04);
        let mut next = None;
        self.newest.get_or_insert(turns.last().map_or(0, |t| t.key));
        let wide = r[2].min(v.look.n.column);
        let of = Of { w: ((wide - side(wide) * 2.0).max(60.0) * k).round(), k, look: *v.look, tone: *v.tone, set: v.set.clone() };
        let anew = self.of.as_ref() != Some(&of);
        if anew { self.epoch += 1; self.of = Some(of); }
        let w = self.of.as_ref().unwrap().w;
        (self.rect, self.k) = (r, k);
        self.paths = Some(v.pics.paths.clone());
        self.cards.get_or_insert_with(|| v.pics.cards.clone());
        if let Some(d) = self.went.and_then(|t| PASSES.checked_sub(t.elapsed())) { sooner(&mut next, d); }
        if let Some(s) = &self.soon { sooner(&mut next, s.0.saturating_duration_since(now)); }
        if self.dir != v.dir { self.dir = v.dir.to_path_buf(); }
        let left = ((r[0] + (r[2] - w / k) / 2.0) * k).round();
        let n = turns.len();

        self.comes = (COMES * v.look.n.motion).max(0.001);
        self.twice = Duration::from_millis(v.look.n.twice as u64);
        self.most = r[3] * k * 1.1;
        let step = dt.min(STEP);
        for f in self.folds.values_mut() { f.0.step(step); }
        // What has been folded up is laid out no more.
        let folds = &self.folds;
        for (key, s) in &mut self.sheets { if s.chunks.iter().any(|c| c.fold.is_steps() && [0, c.fold.key()].iter().any(|f| folds.get(&(*key, c.part - 1, *f)).is_some_and(|f| f.0.end() == 0.0 && !f.0.moving()))) && let Some(o) = &mut s.of { o.0 = u32::MAX; } }

        let gone: Vec<(u32, u32)> = self.folds.iter().filter(|(k, f)| k.2 == 0 && f.0.end() == 0.0 && !f.0.moving()).map(|(k, _)| (k.0, k.1)).collect();
        self.folds.retain(|k, _| k.2 == 0 || k.2 % 2 == 1 || !gone.contains(&(k.0, k.1)));

        // What was at the top stays there, whatever happens above it. Then it goes where it's told to.
        self.moving = self.scroll.glide();
        let glides = self.moving;
        if self.moving { sooner(&mut next, Duration::ZERO); }
        let by = self.anchor.map_or(0.0, |a| self.scroll.at - a.2);
        let mut hs: Vec<f32> = turns.iter().map(|t| self.sheets.get(&t.key).filter(|s| s.h > 0.0).map_or_else(|| Flow::guess(t, w, k), |s| s.h)).collect();
        let (top, end, view) = (TOP * k, END * k, r[3] * k);
        let place = |hs: &[f32], i: usize| top + hs[..i].iter().sum::<f32>();
        let mut at = self.scroll.at * k;
        // Whatever is far away isn't gone all the way through.
        let into = self.goal.map_or(0.0, |g| g.1);
        let find = |g: u32| if g == FIRST { (n > 0).then_some(0) } else { turns.iter().position(|t| t.key == g) };
        if let Some(i) = self.goal.and_then(|g| find(g.0)) && qingqi::design::motion() && self.anchor.is_some() {
            let to = (place(&hs, i) - top + into).clamp(0.0, (place(&hs, n) + end - view).max(0.0)) / k;
            (self.trip, self.goal) = (Some(Trip { key: turns[i].key, into, off: (self.scroll.at - to).clamp(-r[3] * FAR, r[3] * FAR), t: 0.0 }), None);
        }
        if let Some(t) = &mut self.trip { t.t += step / (TRIP * v.look.n.motion).max(0.001); if t.t >= 1.0 { self.goal = Some((t.key, t.into)); self.trip = None; } self.moving = true; sooner(&mut next, Duration::ZERO); }
        // What's known of a page takes its place above what's read, or where nobody looks.
        self.still = self.stays(turns);
        // A page that was asked for while its link was in sight gets its picture as well, though that's further up by now.
        // Once an answer is over, those that waited for that are asked for, wherever they are.
        let live = self.live(v, turns);
        for (_, c) in self.sheets.iter().filter(|(t, _)| Some(**t) != live).flat_map(|(t, s)| s.chunks.iter().map(move |c| (t, c))).filter(|(_, c)| !c.full) {
            let Some(u) = &c.card else { continue };
            if c.waits { v.pics.cards.recall(u); }
            if c.waits || v.pics.cards.get(u).is_some() { v.pics.cards.show(u); }
        }
        let cards = self.late_cards(v, turns, false);
        for t in &cards { if let Some(o) = self.sheets.get_mut(t).and_then(|s| s.of.as_mut()) { o.0 = u32::MAX; } }
        // That isn't followed, as what's read is further down then, and not what's new.
        let keeps = |f: &Flow, hs: &[f32]| (f.stick && !cards.is_empty()).then(|| f.kept_at(turns).map(|(i, g)| place(hs, i) + g)).flatten();
        let stood = keeps(self, &hs);
        // Nor is anything named above the text because of that.
        if !cards.is_empty() && !self.stick && self.pin.is_none() && self.anchor.is_some() { self.quiet = true; }
        let first = self.first.take();
        for _ in 0..6 {
            let most = (place(&hs, n) + end - view).max(0.0);
            at = if let Some(f) = first { f * k } else if self.stick || self.anchor.is_none() { f32::MAX } else if let Some((i, g)) = self.goal.and_then(|g| Some((find(g.0)?, g.1))) { place(&hs, i) - top + g }
                else if let Some((i, t)) = self.trip.as_ref().and_then(|t| Some((find(t.key)?, t))) { (place(&hs, i) - top + t.into).clamp(0.0, most) + t.off * k * (1.0 - glide(t.t)) }
                else if let Some((i, g)) = self.kept_at(turns) { place(&hs, i) + g + by * k }
                else { let a = self.anchor.unwrap(); turns.iter().position(|t| t.key == a.0).map_or(self.scroll.at * k, |i| place(&hs, i) + a.1 + by * k) };
            let from = at.clamp(0.0, most);
            // Where it's going to be, and where it still is while it gets there.
            let from = if self.stick { from.min(self.scroll.at * k) } else { from };
            let (mut y, mut same) = (top, true);
            for (i, t) in turns.iter().enumerate() {
                if y + hs[i] >= from - view * 0.3 && y <= from.max(most * self.stick as u8 as f32) + view * 1.3 || i + 1 == n {
                    // It may be as high as before, and what keeps its place elsewhere in it.
                    if self.lay(v, turns, i) { same = false; }
                    let h = self.high(t.key, k);
                    self.sheets.get_mut(&t.key).unwrap().h = h;
                    if (h - hs[i]).abs() > 0.01 { hs[i] = h; same = false; }
                }
                y += hs[i];
            }
            if same { break; }
        }
        let gone = self.goal.take().is_some() || self.trip.is_some();
        let kept = self.kept_at(turns).map(|m| m.0).or_else(|| self.anchor.and_then(|a| turns.iter().position(|t| t.key == a.0)));
        // Others get their turn as long as there's time.
        for (i, t) in turns.iter().enumerate().rev() {
            if self.sheets.get(&t.key).is_some_and(|s| s.of.is_some_and(|o| o.3 == self.epoch)) { continue; }
            if now.elapsed() > SPARE { sooner(&mut next, Duration::ZERO); break; }
            self.lay(v, turns, i);
            let h = self.high(t.key, k);
            let s = self.sheets.get_mut(&t.key).unwrap();
            (s.h, s.chunks) = (h, vec![]);
            // It's known how high it is, and it's laid out again once it's in sight.
            if let Some(o) = &mut s.of { o.0 = u32::MAX; }
            if !self.stick && kept.is_some_and(|j| i < j) { at += h - hs[i]; }
            hs[i] = h;
        }
        let total = (place(&hs, n) + end) / k;
        let was = self.scroll.at + stood.and_then(|a| Some((keeps(self, &hs)? - a) / k)).unwrap_or(0.0);
        self.scroll.view = r[3];
        self.scroll.total = total;
        let most = self.scroll.most();
        if let Some(s) = self.aim.take() { match self.find(turns, &s) { Some(y) => at = y + top - 10.0 * k, None => self.lost = true } }
        self.halts = false;
        // Where it's to be, in pixels: what's too little to go there now isn't forgotten.
        let mut aimed = None;
        if self.stick {
            let mut to = most;
            if self.hold && v.set.stops() && let Some(t) = turns.last() {
                // The last answer in the last turn.
                let mut y = place(&hs, n - 1);
                let mut start = None;
                for q in self.runs(t.key) { if self.sheets[&t.key].chunks[q.from].answer { start = Some(y); } y += q.high; }
                if let Some(s) = start { to = to.min((s / k - ROOM - 2.0).max(0.0)); self.halts = to < most - 1.0; }
            }
            // What it was past the end of isn't there any more, and only the last of a long way is gone through.
            let was = was.min(most).clamp(to - r[3] * FAR, to + r[3] * FAR);
            let d = to - was;
            if self.anchor.is_none() || anew || !qingqi::design::motion() || d.abs() < 0.3 && self.speed.abs() < 8.0 { self.scroll.at = to.clamp(0.0, most); self.speed = 0.0; }
            else { let mut off = d; spring(&mut off, &mut self.speed, dt); self.scroll.at = (to - off).clamp(0.0, most); self.moving = true; sooner(&mut next, Duration::ZERO); }
        } else {
            self.speed = 0.0;
            let to = (at / k).clamp(0.0, most);
            // What was given up by that is only momentum.
            if self.trip.is_some() || (to - was).abs() > if glides { 0.5 } else { 0.05 } { self.scroll.to(to); } else { aimed = Some(to * k); }
        }
        if self.up { self.up = false; if self.away() < 24.0 { self.stick = true; } else if next.is_some() { self.up = true; } }
        // All that was opened is closed again, and nobody has gone elsewhere: it goes on as before, from wherever it is.
        if self.trip.is_none() && !self.folds.values().any(|f| f.0.moving()) && let Some((hold, open)) = &mut self.back {
            open.retain(|o| turns.iter().any(|t| t.key == o.0));
            if open.is_empty() { let all = !*hold; self.follow(all); sooner(&mut next, Duration::ZERO); }
        }
        // There's more now, further down than what's looked at.
        let news = turns.last().map(|t| (t.key, t.age));
        if self.news != news { if self.news.is_some() && (!self.stick || self.halts) { self.fresh = true; } self.news = news; }
        if self.away() < 40.0 { self.fresh = false; }
        self.born.retain(|_, b| b.elapsed().as_secs_f32() < self.comes);
        if let Some(f) = &mut self.flight { f.t += step / (FLIGHT * v.look.n.motion).max(0.001); if f.t >= 1.0 || !turns.iter().any(|t| t.key == f.key) { self.flight = None; } sooner(&mut next, Duration::ZERO); }
        if !self.born.is_empty() || self.folds.values().any(|f| f.0.moving()) { sooner(&mut next, Duration::ZERO); }

        // What's in sight.
        // While only what's above changes, what's in sight stays on the very same pixels.
        let px = aimed.unwrap_or(self.scroll.at * k);
        let at = if self.stick || gone || anew || by != 0.0 || self.anchor.is_none() { px.round() } else { px + self.shift };
        self.shift = at - px;
        let off = self.shift;
        let y0 = (r[1] * k).round();
        let clip = [(r[0] * k).round(), y0, ((r[0] + r[2]) * k).round(), ((r[1] + r[3]).min(v.floor) * k).round()];
        // The message that it's about is named above it, once nothing of that is in sight.
        self.pin = self.pinned(turns, &hs, y0 + top - at, y0, k).map(|(turn, into, said, shown)| Pin { turn, into, said, at: [left - 10.0 * k, y0 - (PIN - shown) * k, w + 20.0 * k, PIN * k] });
        let clip = [clip[0], self.pin.as_ref().map_or(clip[1], |p| p.at[1] + p.at[3]), clip[2], clip[3]];
        self.seen.clear();
        self.anchor = None;
        self.marks.clear();
        self.tops.clear();
        let mut y = y0 + top - at;
        for (i, t) in turns.iter().enumerate() {
            if self.anchor.is_none() && y + hs[i] > y0 { self.anchor = Some((t.key, y0 - y - off, self.scroll.at)); }
            let flies = self.flight.as_ref().filter(|f| f.key == t.key).map(|f| (f.from.map(|v| v * k), glide(f.t)));
            if y + hs[i] >= clip[1] && y <= clip[3] || flies.is_some() {
                self.tops.push((t.key, y - y0 + off));
                let mut cy = y;
                for run in self.runs(t.key) {
                    let f = run.open;
                    let chunks = &self.sheets[&t.key].chunks[run.from..run.from + run.len];
                    // Steps that go together are uncovered together.
                    let part = [clip[0], clip[1].max(if f < 1.0 { cy } else { f32::MIN }), clip[2], clip[3].min(if f < 1.0 { cy + run.high } else { f32::MAX })];
                    let mut dy = if f < 1.0 && self.ends(t.key, chunks[0].part.wrapping_sub(1), 0) { cy + run.high - run.all } else { cy };
                    for c in chunks {
                        let (g, age, high) = (self.within(t.key, c), self.age(t.key, c), self.own(t.key, c));
                        if self.marks.is_empty() && f * high > 0.0 && dy < cy + run.high && dy + high > clip[1] { self.marks.push((t.key, On::Part(c.part, c.sub), dy - y0 + off)); }
                        if let Some((from, e)) = flies.filter(|_| c.part == 0 && c.sub == 0) {
                            // Its text goes from where it was written to where it's read, over all there is.
                            let own = c.puts.iter().find_map(|p| if let Put::Text { at, .. } = p { Some(*at) } else { None }).unwrap_or_default();
                            let (x, y) = (from[0] + (left + own[0] - from[0]) * e, from[1] + (dy + own[1] - from[1]) * e);
                            self.seen.push(Seen { turn: t.key, chunk: c.clone(), x: x - own[0], y: y - own[1], clip: [f32::MIN, f32::MIN, f32::MAX, f32::MAX], shown: 1.0, back: e, lit: 1.0, off: 0.0 });
                        } else if f * g > 0.0 && dy + high + BELOW * k >= part[1] && dy <= part[3] {
                            let own = if g < 1.0 || c.tail.is_some() { [part[0], part[1].max(dy - if c.tail.is_some() { 3.0 * k } else { 0.0 }), part[2], part[3].min(dy + high)] } else { part };
                            let stood = if g < 1.0 { self.stood(t.key, c) } else { None };
                            // The end of a thought was there before, and stays where it is above what's below it, as long as all of it can be in sight.
                            let same = stood.is_some_and(|s| s.tail.is_some()) && c.h <= self.most;
                            let off = if age < 1.0 && c.fold != Fold::Grows { BELOW_IT * k * (1.0 - age) } else if g < 1.0 && c.fold != Fold::Grows && (same || self.ends(t.key, c.part.wrapping_sub(1), c.fold.key())) { high - c.h } else { 0.0 };
                            let rest = matches!(c.fold, Fold::Note(_)) && self.folds.get(&(t.key, c.part.wrapping_sub(1), c.fold.key())).is_some_and(|f| f.0.end() == 0.0);
                            let clear = if stood.is_some() { 1.0 } else if c.fold == Fold::Grows { g } else if rest { 0.0 } else { g * g };
                            let climbs = c.tail.as_ref().map_or(0.0, |t| {
                                let o = self.rolls.entry(t.id).or_insert(Roll { past: t.past, off: 0.0, speed: 0.0, last: now });
                                // Lines that there's no room for push the others up.
                                o.off += (t.past - o.past).max(0.0);
                                o.past = t.past;
                                let dt = now.duration_since(std::mem::replace(&mut o.last, now)).as_secs_f32().clamp(0.003, 0.04);
                                if qingqi::design::motion() && (o.off > 0.3 || o.speed.abs() > 8.0) && o.off < c.h * 2.0 { spring(&mut o.off, &mut o.speed, dt); sooner(&mut next, Duration::ZERO); } else { (o.off, o.speed) = (0.0, 0.0); }
                                o.off.max(0.0)
                            });
                            if let Some(k) = &self.cards { for u in &c.pages { k.ask(u); } if let Some(u) = &c.card && !c.waits { k.show(u); } }
                            self.seen.push(Seen { turn: t.key, chunk: c.clone(), x: left, y: if age < 1.0 || self.moving { dy + off } else { (dy + off + 0.01).round() }, clip: own, shown: f * clear * age, back: 1.0, lit: f * g * age, off: climbs });
                        }
                        dy += high;
                    }
                    cy += run.high;
                }
            }
            y += hs[i];
        }
        if let Some((turn, act)) = &self.line && let Some(t) = self.tops.iter().find(|t| t.0 == *turn) {
            let on = On::Line(act.clone());
            if let Some((y, _)) = self.place_of(*turn, &on) { self.marks.insert(0, (*turn, on, t.1 + y)); }
        }
        if self.anchor.is_none() { self.anchor = turns.last().map(|t| (t.key, 0.0, self.scroll.at)); }
        // One that has just gone out of sight is done with the next frame.
        self.still = self.stays(turns);
        if !self.late_cards(v, turns, true).is_empty() { sooner(&mut next, Duration::ZERO); }
        self.paint(v, turns, w, &mut next);
        next
    }

    /// Which message that is, how far into its turn, what it says, and how many points of the place for it are in sight: the next one pushes it out. `y` is where the first turn is, and `y0` the top.
    fn pinned(&self, turns: &[Turn], hs: &[f32], mut y: f32, y0: f32, k: f32) -> Option<(u32, f32, String, f32)> {
        if self.quiet || self.rect[3] < 110.0 || self.stick && !self.halts || self.away() <= 1.0 { return None; }
        let (mut last, mut next, mut above) = (None, None, 0);
        'all: for (i, t) in turns.iter().enumerate() {
            if y > y0 + (PIN + TOP) * k { break; }
            above = i;
            if y + hs[i] > y0 {
                let mut at = y;
                for r in self.runs(t.key) {
                    let c = &self.sheets[&t.key].chunks[r.from];
                    if let Some(q) = c.asks { if at + q[1] <= y0 { last = Some((i, c.part, at + q[0] - y)); } else { next = Some((at + q[0] - y0) / k); break 'all; } }
                    at += r.high;
                }
            } else { last = None; }
            y += hs[i];
        }
        // By the time it's where one goes to it, nothing is left of the one before.
        let shown = next.map_or(PIN, |d| d - TOP).min(PIN);
        if shown < 1.0 { return None; }
        let (i, part, into) = last.or_else(|| turns[..=above].iter().enumerate().rev().filter(|(i, t)| *i < above || y0 >= y && !self.sheets.get(&t.key).is_some_and(|s| s.chunks.iter().any(|c| c.asks.is_some()))).find_map(|(i, t)| {
            let part = t.parts.iter().rposition(|p| matches!(p, Part::User(..))).map(|i| i as u32 + 1).or(matches!(t.from, From::User { .. }).then_some(0))?;
            Some((i, part, 0.0))
        }))?;
        let (text, files) = match (&turns[i].from, part) { (From::User { text, files }, 0) => (text, files), (_, n) => match turns[i].parts.get((n as usize).checked_sub(1)?)? { Part::User(s, f) => (s, f), _ => return None } };
        let said = text.lines().map(str::trim).find(|l| !l.is_empty()).map(Into::into).or_else(|| files.first().map(|f| f.said().to_owned()))?;
        Some((turns[i].key, into, said, shown))
    }
    fn on_pin(&self, x: f32, y: f32) -> bool { let (x, y, r) = (x * self.k, y * self.k, self.rect); self.pin.as_ref().is_some_and(|p| y >= r[1] * self.k && x >= p.at[0] && x < p.at[0] + p.at[2] && y >= p.at[1] && y < p.at[1] + p.at[3]) }

    fn paint(&mut self, v: &mut View, turns: &[Turn], w: f32, next: &mut Option<Duration>) {
        let (k, r) = (v.k, v.rect);
        let old = v.p.clip;
        let hot = v.pointer.filter(|_| !matches!(self.held, Some(Held::Bar(_) | Held::Pane(..)))).map(|(x, y)| (x * k, y * k)).filter(|(x, y)| *x >= r[0] * k && *y >= r[1] * k && *x < (r[0] + r[2]) * k && *y < (r[1] + r[3]) * k);
        // Which of what's selected is where: by the order of the turns.
        let order = |s: Spot| turns.iter().position(|t| t.key == s.0).map(|i| (i, s.1, s.2));
        let sel = self.sel.and_then(|(a, b)| Some((order(a)?, order(b)?))).map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| a != b);
        // What's open is on one ground, from what it's called to its end.
        for s in &self.seen {
            let Fold::Body(j) = s.chunk.fold else { continue };
            let title = self.seen.iter().find(|o| o.turn == s.turn && o.chunk.part == s.chunk.part && o.chunk.sub == j * 3 + 1);
            let (y0, y1) = (title.map_or(s.y - 20.0 * k, |o| o.y), if s.lit < 0.999 { (s.y + s.chunk.h).min(s.clip[3]) } else { s.y + s.chunk.h });
            v.p.clip = [old[0].max(s.clip[0]), old[1].max(title.map_or(s.clip[1], |o| o.clip[1].min(s.clip[1]))), old[2].min(s.clip[2]), old[3].min(s.clip[3])];
            let q = [(s.x - 7.0 * k).round(), y0.round(), (w + 14.0 * k).round(), (y1 - y0 - 2.0 * k).round()];
            if q[3] > 0.0 { v.p.rect(q, v.look.r10 * k, a(v.tone.ink, 0.045 * s.lit)); }
        }
        // What a press on it would open, or close. While it goes by below the pointer it isn't meant.
        let opens = hot.filter(|_| !self.passes()).and_then(|(x, y)| self.hit(x, y)).filter(|(_, h)| matches!(h.act, Act::Step(..) | Act::Note(..) | Act::Turn(_))).map(|(s, h)| (s.turn, h.act.clone()));
        for s in &self.seen {
            v.p.clip = [old[0].max(s.clip[0]), old[1].max(s.clip[1]), old[2].min(s.clip[2]), old[3].min(s.clip[3])];
            let quads = v.p.quads.len();
            // For a moment it shows where one has come to.
            if let Some((t, c, q, since)) = &self.found && (*t, *c) == (s.turn, (s.chunk.part, s.chunk.sub)) {
                let gone = since.elapsed().as_secs_f32() / FOUND;
                if gone < 1.0 { v.p.rect([(s.x - 5.0 * k).round(), (s.y + q[0] - 2.0 * k).round(), (w + 10.0 * k).round(), (q[1] + 4.0 * k).round()], v.look.r6 * k, a(v.tone.accent, 0.2 * (1.0 - gone).min(0.5) * 2.0)); sooner(next, FRAME); }
            }
            let i = if sel.is_some() { turns.iter().position(|t| t.key == s.turn).unwrap_or(0) } else { 0 };
            let of = |ord: u64, len: usize| within(sel, i, ord, len);
            let on = |q: [f32; 4]| s.on(q);
            // The pointer has to be on it, down to what's below it by itself.
            let over = hot.filter(|(x, y)| *y >= s.clip[1] && *y < s.clip[3] && *x >= s.x - 4.0 * k && *x < s.x + w + 4.0 * k && *y >= s.y && *y < s.y + s.chunk.h);
            let lit = over.and_then(|(x, y)| s.chunk.hits.iter().rposition(|h| inside(s.on(h.at), s.clip, x, y)));
            let up = !self.passes() && lit.is_some_and(|i| { let h = &s.chunk.hits[i]; match h.act { Act::Step(..) => true, Act::Group(_) => h.sign.is_some(), Act::Turn(_) => h.body != Body::No, _ => false } });
            // What something is called, and what's seen of it below that while it isn't open, are one thing. What's open is read, and stays as it is.
            let up = !matches!(s.chunk.fold, Fold::Body(_)) && (up || opens.as_ref().is_some_and(|(t, a)| s.turn == *t && s.chunk.hits.iter().any(|h| h.act == *a)));
            let shut = up && opens.is_some() && s.chunk.hits.iter().any(|h| h.body == Body::Shut && matches!(h.act, Act::Step(..)));
            let bright = |c: crate::look::Tone, soft: bool, own: qingqi::el::Color| if soft && up { a(c.ink, 0.9) } else { own };
            for (j, h) in s.chunk.hits.iter().enumerate() { if lit == Some(j) && h.over[3] > 0 && h.sign.is_some() { v.p.rect(on(h.at), h.round, h.over); } }
            let moved;
            let s = if s.off > 0.0 { moved = Seen { chunk: s.chunk.clone(), y: s.y + s.off, ..*s }; &moved } else { s };
            let on = |q: [f32; 4]| s.on(q);
            let begun = v.p.quads.len();
            for q in &s.chunk.puts { match q {
                Put::Text { at, ord, rich, soft, .. } => {
                    let from = v.p.quads.len();
                    rich.paint(v.p, s.x + at[0], s.y + at[1], of(*ord, rich.text.len()), v.tone.select);
                    names(v, &self.named, s.turn, *ord, rich, [s.x + at[0], s.y + at[1]]);
                    for (i, q) in rich.put.borrow().iter() { match &rich.things()[*i].what { What::Fig(f) => figure(v, &f.shot, *q, next), What::Chip(c) => chip(v, c, *q, over.is_some_and(|(x, y)| inside(*q, s.clip, x, y)), next), What::Card(c) => card(v, c, *q, over.is_some_and(|(x, y)| inside(*q, s.clip, x, y)), next) } }
                    if *soft && up { let c = a(v.tone.ink, 0.9); for g in v.p.quads[from..].iter_mut().filter(|g| g.color[..3] == c[..3]) { g.color[3] = g.color[3].max(c[3]); } }
                }
                Put::Label { at, line, style, color, soft } => v.p.text(line, *style, s.x + at[0], s.y + at[1], bright(*v.tone, *soft, *color)),
                Put::Glow { at, line, style } => {
                    let from = v.p.quads.len();
                    v.p.text(line, *style, s.x + at[0], s.y + at[1], if qingqi::design::motion() { v.tone.faint } else { v.tone.ink });
                    if qingqi::design::motion() { glow(&mut v.p.quads[from..], s.x + at[0], line.width, self.since, 1600.0, v.tone.faint, v.tone.ink, 0.0); sooner(next, FRAME); }
                }
                Put::Breath { at, line, style, color } => {
                    let t = if qingqi::design::motion() { sooner(next, FRAME); (self.since.elapsed().as_secs_f32() / 1.6 * std::f32::consts::TAU).cos() * 0.5 + 0.5 } else { 1.0 };
                    v.p.text(line, *style, s.x + at[0], s.y + at[1], a(*color, color[3] as f32 / 255.0 * (0.35 + 0.65 * t)));
                }
                Put::Fill { at, round, color } => { let q = on(*at); v.p.rect([q[0].round(), q[1].round(), q[2].round().max(1.0), q[3].round().max(1.0)], *round, a(*color, color[3] as f32 / 255.0 * s.back)); }
                Put::Sign { at, sign, color } => { let i = v.signs.get(*sign, at[2].round() as u32); v.p.picture(&i, on(*at), *color); }
                Put::Logo { at, d, color } => { let i = v.signs.filled(d, at[2].round() as u32); v.p.picture(&i, on(*at), *color); }
                // A diagram has no edge of its own.
                Put::Shot { at, shot, round } if *round == 0.0 => figure(v, shot, on(*at), next),
                Put::Shot { at, shot, round } => {
                    let q = on(*at);
                    // It's only made once it can be seen.
                    if q[1] >= v.p.clip[3] || q[1] + q[3] <= v.p.clip[1] { continue; }
                    match v.pics.see(shot, q[2], q[3], *round) {
                        Shows::Here(i, f, clear) => {
                            if f < 1.0 { sooner(next, Duration::ZERO); }
                            if f < 1.0 || clear.is_some() { v.p.rect(q, *round, behind(clear, v.tone)); }
                            v.p.picture(&i, q, [255, 255, 255, (f * 255.0) as u8]);
                            // Where it has the page's own colour, it still ends somewhere.
                            v.p.outline(q, *round, k.round().max(1.0), { let c = v.tone.ink; [c[0], c[1], c[2], 26] });
                        }
                        Shows::Waits(i) => { v.p.rect(q, *round, v.tone.code); if let Some(i) = i { v.p.picture(&i, q, [255; 4]); } }
                        Shows::Bad => { v.p.rect(q, *round, v.tone.code); let s = (18.0 * k).min(q[2]).min(q[3]); let i = v.signs.get(Sign::Pic, s.round() as u32); v.p.picture(&i, [q[0] + (q[2] - s) / 2.0, q[1] + (q[3] - s) / 2.0, s, s], v.tone.faint); }
                    }
                }
                Put::Spin { at, color } => { let (n, d) = turning(self.since); let i = v.signs.spin(n, at[2].round() as u32); v.p.picture(&i, on(*at), *color); if qingqi::design::motion() { sooner(next, d); } }
                Put::Clock { at, since, tail, style, color } => { let l = v.p.line(&(say::clock(since.elapsed().as_secs()) + tail), *style); v.p.text(&l, *style, s.x + at[0], s.y + at[1], *color); sooner(next, Duration::from_millis(1000 - since.elapsed().as_millis() as u64 % 1000)); }
                Put::Gutter { at, high, lines, style, color, .. } => {
                    let (x, y, c) = (s.x + at[0], s.y + at[1], v.p.clip);
                    let (up, tall) = v.p.fonts.line(*style);
                    // Only those in sight are made.
                    let from = lines.partition_point(|l| y + (l.0 + 1) as f32 * high <= c[1]);
                    for l in lines[from..].iter().take_while(|l| y + l.0 as f32 * high < c[3]) { let n = v.p.line(&l.1.to_string(), *style); v.p.text(&n, *style, x - n.width, y + l.0 as f32 * high + (high - tall) / 2.0 + up, *color); }
                }
                Put::Marks { at, high, lines, style, new, old } => {
                    let (x, y, c) = (s.x + at[0], s.y + at[1], v.p.clip);
                    let (up, tall) = v.p.fonts.line(*style);
                    let from = lines.partition_point(|l| y + (l.0 + 1) as f32 * high <= c[1]);
                    for l in lines[from..].iter().take_while(|l| y + l.0 as f32 * high < c[3]) { let n = v.p.line(if l.1 == '+' { "+" } else { "−" }, *style); v.p.text(&n, *style, (x - n.width / 2.0).round(), y + l.0 as f32 * high + (high - tall) / 2.0 + up, if l.1 == '+' { *new } else { *old }); }
                }
                Put::Pane { at, id, ord, rich } => {
                    let q = on(*at);
                    let o = self.panes.entry(*id).or_default();
                    o.fit(at[3] / k, rich.high() / k);
                    if o.glide() { sooner(next, Duration::ZERO); }
                    let c = v.p.clip;
                    v.p.clip = [c[0].max(q[0]), c[1].max(q[1]), c[2].min(q[0] + q[2] + 8.0 * k), c[3].min(q[1] + q[3])];
                    rich.paint(v.p, q[0], (q[1] - o.at * k).round(), of(*ord, rich.text.len()), v.tone.select);
                    names(v, &self.named, s.turn, *ord, rich, [q[0], (q[1] - o.at * k).round()]);
                    let held = matches!(self.held, Some(Held::Pane(i, _)) if i == *id);
                    if let Some((top, h)) = o.handle() && (held || over.is_some()) { v.p.rect([(q[0] + q[2] + 3.0 * k).round(), (q[1] + top * k).round(), (5.0 * k).round(), (h * k).round()], 2.5 * k, if held { v.tone.dim } else { a(v.tone.ink, 0.28) }); }
                    v.p.clip = c;
                }
            } }
            if shut { let t = &v.tone; for g in &mut v.p.quads[begun..] { if let Some(c) = [(t.dim, crate::look::mix(t.dim, t.ink, 0.5)), (t.faint, t.dim)].iter().find(|c| c.0 == g.color).map(|c| c.1) { g.color = c; } } }
            for (j, h) in s.chunk.hits.iter().enumerate() {
                let lit = lit == Some(j);
                if lit && h.over[3] > 0 && h.sign.is_none() { v.p.rect(on(h.at), h.round, h.over); }
                // In a list, only the row under the pointer has its button.
                let near = |y: f32| !matches!(h.act, Act::Place(_)) || { let r = on(h.at); y >= r[1] - 4.0 * k && y < r[1] + r[3] + 4.0 * k };
                if h.shy && !over.is_some_and(|o| near(o.1)) { continue; }
                if let Some((sign, at, usual, over)) = &h.sign && let Some(c) = if lit { Some(*over) } else { *usual } { let i = v.signs.get(*sign, at[2].round() as u32); v.p.picture(&i, on(*at), c); }
            }
            // Above the first whole line there's nothing, once those that go up are gone.
            if let Some(t) = &s.chunk.tail {
                let clear = (s.off / t.line).min(1.0);
                for q in v.p.quads[quads..].iter_mut().filter(|q| q.rect[3] < 3.0 * t.line && q.rect[1] + q.rect[3] / 2.0 - s.y < t.from) { q.color[3] = (q.color[3] as f32 * clear) as u8; }
            }
            if s.shown < 1.0 { for q in &mut v.p.quads[quads..] { q.color[3] = (q.color[3] as f32 * s.shown.powf(0.8)) as u8; } }
        }
        v.p.clip = old;
        // It goes on below, unless that's the end.
        if self.away() > 1.0 && self.flight.is_none() {
            let h = (22.0 * k).round();
            // A step for each pixel: on a picture, fewer can be told apart.
            let n = h as usize;
            let y = (r[1] + r[3]) * k - h;
            for i in 0..n { let (a0, a1) = ((y + h * i as f32 / n as f32).round(), (y + h * (i + 1) as f32 / n as f32).round()); v.p.rect([r[0] * k, a0, r[2] * k, a1 - a0], 0.0, a(v.tone.view, (i as f32 + 0.5) / n as f32)); }
        }
        if let Some(p) = &self.pin {
            let y = (r[1] * k).round();
            v.p.clip = [old[0].max(r[0] * k), old[1].max(y), old[2].min((r[0] + r[2]) * k), old[3]];
            let n = (12.0 * k).round() as usize;
            for i in 0..n { v.p.rect([r[0] * k, (p.at[1] + p.at[3]).round() + i as f32, r[2] * k, 1.0], 0.0, a(v.tone.view, 1.0 - (i as f32 + 0.5) / n as f32)); }
            let q = [p.at[0].round(), (p.at[1] + 4.0 * k).round(), p.at[2].round(), (PIN - 8.0) * k];
            v.p.rect(q, v.look.r6 * k, if self.pin_lit { v.tone.used } else { v.tone.soft });
            v.p.rect([q[0] + (8.0 * k).round(), (q[1] + 6.0 * k).round(), (2.0 * k).round(), (q[3] - 12.0 * k).round()], k, v.tone.faint);
            let st = qingqi::font::Style { size: (crate::look::whole(v.look.t4, k) * k * 64.0) as i32, bold: false, mono: false };
            let said = qingqi::el::fit(v.p, &crate::rich::plain(&p.said), st, q[2] - 30.0 * k, qingqi::el::Cut::End).pop().unwrap_or_default();
            let line = v.p.line(&said, st);
            let (up, tall) = v.p.fonts.line(st);
            v.p.text(&line, st, q[0] + 18.0 * k, q[1] + (q[3] - tall) / 2.0 + up, if self.pin_lit { v.tone.ink } else { v.tone.dim });
            v.p.clip = old;
        }
        let held = matches!(self.held, Some(Held::Bar(_))) || v.pointer.is_some_and(|(x, y)| self.on_bar(x, y));
        self.scroll.bar.update(self.scroll.at, held);
        if self.scroll.bar.moving() { sooner(next, Duration::ZERO); } else if let Some(t) = self.scroll.bar.next() { sooner(next, t.saturating_duration_since(Instant::now())); }
        if let Some((top, h)) = self.scroll.handle() && self.scroll.bar.shown() > 0.0 {
            let wide = if held { 8.0 } else { 6.0 };
            let c = if held { v.tone.dim } else { a(v.tone.ink, 0.3) };
            v.p.rect([((r[0] + r[2] - 3.0 - wide) * k).round(), ((r[1] + top) * k + 2.0 * k).round(), (wide * k).round(), ((h - 4.0) * k).round()], wide * k / 2.0, a(c, c[3] as f32 / 255.0 * self.scroll.bar.shown()));
        }
    }
    fn on_bar(&self, x: f32, y: f32) -> bool { let r = self.rect; self.scroll.handle().is_some() && x >= r[0] + r[2] - 13.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] }

    // ---------- The pointer ----------

    /// The text nearest to a point in pixels, the byte there, whether that's right on it, and a link that is.
    fn text_at(&self, p: &mut Painter, x: f32, y: f32) -> Option<(Spot, bool, Option<Box<str>>)> {
        let mut best: Option<(f32, f32, &Seen, u64, &Rich, [f32; 2])> = None;
        for s in &self.seen { for q in &s.chunk.puts {
            let (ord, rich, at, high) = match q { Put::Text { at, ord, rich, .. } => (*ord, rich, [s.x + at[0], s.y + at[1]], rich.high()), Put::Pane { at, id, ord, rich } => { let o = self.panes.get(id).map_or(0.0, |o| o.at * self.k); (*ord, rich, [s.x + at[0], s.y + at[1] - o], rich.high().min(at[3] + o)) } _ => continue };
            let (dy, dx) = ((at[1] - y).max(y - at[1] - high).max(0.0), (at[0] - x).max(x - at[0] - rich.wide).max(0.0));
            if best.as_ref().is_none_or(|b| (dy, dx) < (b.0, b.1)) { best = Some((dy, dx, s, ord, rich, at)); }
        } }
        let (dy, dx, s, ord, rich, at) = best?;
        let (b, link) = rich.at(p, x - at[0], y - at[1]);
        let on = dy == 0.0 && dx <= 2.0 && y >= s.clip[1] && y < s.clip[3];
        Some(((s.turn, ord, b), on, s.chunk.link(ord, link).filter(|_| on).map(Into::into)))
    }
    fn hit(&self, x: f32, y: f32) -> Option<(&Seen, &page::Hit)> { self.seen.iter().find_map(|s| s.chunk.hits.iter().rev().find(|h| inside(s.on(h.at), s.clip, x, y)).map(|h| (s, h))) }
    /// A file that's there and named at a point in points: which text that's in, which of its files, where, and the line that's named with it.
    pub fn file(&self, x: f32, y: f32) -> Option<(PathBuf, (u32, u64, usize), [f32; 4], Option<u32>)> {
        let (x, y) = (x * self.k, y * self.k);
        let known = self.paths.as_ref()?;
        self.texts().filter(|t| inside(t.3, t.0.clip, x, y)).find_map(|(s, ord, rich, _, at)| rich.files_at(x - at[0], y - at[1]).into_iter().find_map(|i| { let p = paths::full(rich.file(i), &self.dir); if !known.is(&p) { return None; } let q = rich.below(i).into_iter().find(|q| x >= at[0] + q[0] - 1.0 && x <= at[0] + q[0] + q[2] + 1.0 && y <= at[1] + q[1] + 6.0 * self.k)?; let h = 18.0 * self.k; Some((p, (s.turn, ord, i), [at[0] + q[0], at[1] + q[1] - h, q[2], h], rich.line_of(i))) }))
    }
    /// Which line of a file is there, and of which one if it isn't the one that's read.
    pub fn line(&self, x: f32, y: f32) -> Option<(u32, Option<PathBuf>)> {
        let (x, y, w) = (x * self.k, y * self.k, self.of.as_ref()?.w);
        self.seen.iter().filter(|s| x >= s.x && x < s.x + w && y >= s.clip[1] && y < s.clip[3]).find_map(|s| s.chunk.puts.iter().find_map(|p| {
            let Put::Gutter { at, high, rows, lines, file, .. } = p else { return None };
            let row = (y - s.y - at[1]) / high;
            if row < 0.0 || row >= *rows as f32 { return None; }
            lines[..lines.partition_point(|l| l.0 as f32 <= row)].last().map(|l| (l.2, file.as_ref().map(|f| f.to_path_buf())))
        }))
    }
    /// The link there: where it leads, and where it is in pixels.
    pub fn link(&self, x: f32, y: f32) -> Option<(&str, [f32; 4])> {
        let (x, y) = (x * self.k, y * self.k);
        self.texts().filter(|t| inside(t.3, t.0.clip, x, y)).find_map(|(s, ord, rich, _, at)| { let (n, q) = rich.link_at(x - at[0], y - at[1])?; Some((s.chunk.link(ord, n)?, [q[0] + at[0], q[1] + at[1], q[2], q[3]])) })
    }
    /// All texts in sight: what they're in, their number, where they can be seen, and their corner.
    fn texts(&self) -> impl Iterator<Item = (&Seen, u64, &Rich, [f32; 4], [f32; 2])> {
        let (panes, k) = (&self.panes, self.k);
        self.seen.iter().flat_map(move |s| s.chunk.puts.iter().filter_map(move |q| match q {
            Put::Text { at, ord, rich, .. } => { let c = [s.x + at[0], s.y + at[1]]; Some((s, *ord, rich, [c[0], c[1], rich.wide + 1.0, rich.high()], c)) }
            Put::Pane { at, id, ord, rich } => { let q = s.on(*at); Some((s, *ord, rich, q, [q[0], (q[1] - panes.get(id).map_or(0.0, |o| o.at * k)).round()])) }
            _ => None,
        }))
    }
    /// The picture there, also one that's drawn.
    pub fn shot(&self, x: f32, y: f32) -> Option<std::path::PathBuf> {
        let (x, y) = (x * self.k, y * self.k);
        if let Some((_, h)) = self.hit(x, y) && let Act::Show(p) = &h.act { return Some(p.clone()); }
        self.seen.iter().find_map(|s| s.chunk.puts.iter().find_map(|p| match p { Put::Shot { at, shot, .. } if inside(s.on(*at), s.clip, x, y) => Some(shot.file.clone()), _ => None }))
    }
    /// What there is to say about what's there: a name for it, the words, and where it is in points.
    pub fn hint(&self, x: f32, y: f32) -> Option<(String, String, [f32; 4])> {
        if let Some(p) = self.pin.as_ref().filter(|_| self.on_pin(x, y)) { return Some((format!("flow-pin-{}", p.turn), brief(&p.said, 300), p.at.map(|v| v / self.k))); }
        if let Some((u, q)) = self.link(x, y) { return Some((format!("flow-link-{u}"), if is_net(u) { self.cards.as_ref().and_then(|c| c.get(u)).map_or_else(|| shown(u), |c| about(&c, u)) } else { near(u, &self.dir) }, q.map(|v| v / self.k))); }
        if let Some((p, id, q, _)) = self.file(x, y) { return Some((format!("flow-file-{id:?}"), crate::keep::short(&p.to_string_lossy()), q.map(|v| v / self.k))); }
        if let Some((s, h)) = self.hit(x * self.k, y * self.k).filter(|h| !h.1.hint.is_empty()) { let r = s.on(h.at); return Some((format!("flow-{}-{}-{:?}", s.turn, s.chunk.part, h.act), h.hint.into(), r.map(|v| v / self.k))); }
        None
    }
    /// Which part a point in points is on, and what of it can be pressed there.
    fn over(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        let (x, y) = (x * self.k, y * self.k);
        let w = self.of.as_ref()?.w;
        let i = self.seen.iter().position(|s| x >= s.x - 4.0 * self.k && x < s.x + w + 4.0 * self.k && y >= s.y.max(s.clip[1]) && y < (s.y + s.chunk.h).min(s.clip[3]))?;
        let s = &self.seen[i];
        Some((i, s.chunk.hits.iter().rposition(|h| inside(s.on(h.at), s.clip, x, y))))
    }
    /// It goes by, or did just now, or text is being taken.
    fn passes(&self) -> bool { self.moving || self.went.is_some_and(|t| t.elapsed() < PASSES) || self.held.is_some() && self.has_selection() }
    /// Whether something else is lit when the pointer is there.
    pub fn lights(&mut self, x: f32, y: f32) -> bool {
        let new = self.over(x, y);
        let any = |s: &Flow, l: Option<(usize, Option<usize>)>| l.is_some_and(|(i, _)| s.seen.get(i).is_some_and(|s| !s.chunk.hits.is_empty() || s.chunk.puts.iter().any(|p| matches!(p, Put::Pane { .. }))));
        let changed = new != self.lit && (any(self, new) || any(self, self.lit)) || self.on_bar(x, y) != self.scroll.bar.held();
        self.at = (x, y);
        self.lit = new;
        let named = self.file(x, y).map(|f| f.1);
        let other = named != self.named;
        self.named = named;
        let (pin, link) = (self.on_pin(x, y), self.link(x, y).map(|l| l.1));
        let other = other | (pin != std::mem::replace(&mut self.pin_lit, pin)) | (link != std::mem::replace(&mut self.on_link, link));
        changed || other
    }
    pub fn cursor(&self, x: f32, y: f32) -> Cursor {
        if self.on_bar(x, y) || matches!(self.held, Some(Held::Bar(_) | Held::Pane(..))) { return Cursor::Default; }
        let (px, py) = (x * self.k, y * self.k);
        if self.on_pin(x, y) { return Cursor::Pointer; }
        // Right on what can be pressed, and not only on a step or its text.
        let Some((s, h)) = self.over(x, y).map(|(i, h)| (&self.seen[i], h)) else { return Cursor::Default };
        if h.is_some_and(|h| s.chunk.hits[h].body == Body::No && !matches!(s.chunk.hits[h].act, Act::Step(..))) || self.file(x, y).is_some() { return Cursor::Pointer; }
        for q in &s.chunk.puts {
            if let Put::Text { soft: true, .. } = q { continue; }
            let (rich, at) = match q { Put::Text { rich, at, .. } => (rich, [s.x + at[0], s.y + at[1]]), Put::Pane { rich, at, id, .. } if inside(s.on(*at), s.clip, px, py) => (rich, [s.x + at[0], s.y + at[1] - self.panes.get(id).map_or(0.0, |o| o.at * self.k)]), _ => continue };
            if let Some(l) = rich.on(px - at[0], py - at[1]) { return if l > 0 { Cursor::Pointer } else { Cursor::Text }; }
        }
        if h.is_some() { Cursor::Pointer } else { Cursor::Default }
    }
    pub fn down(&mut self, p: &mut Painter, (x, y): (f32, f32), clicks: u32, extend: bool) {
        (self.at, self.from) = ((x, y), Some((x, y)));
        let (px, py) = (x * self.k, y * self.k);
        if self.on_bar(x, y) { let g = self.scroll.grab(y - self.rect[1]); self.held = Some(Held::Bar(g)); self.drag_bar(y, g); return; }
        let pane = self.seen.iter().find_map(|s| s.chunk.puts.iter().find_map(|q| if let Put::Pane { at, id, .. } = q { let q = s.on(*at); (px >= q[0] + q[2] && px < q[0] + q[2] + 11.0 * self.k && py >= q[1] && py < q[1] + q[3]).then_some((*id, q)) } else { None }));
        if let Some((id, q)) = pane && let Some(o) = self.panes.get_mut(&id) && o.handle().is_some() { let y = (py - q[1]) / self.k; let g = o.grab(y); o.drag(y, g); self.held = Some(Held::Pane(id, g + q[1] / self.k)); return; }
        self.since_down = now();
        // Several belong together if they're here, one soon after the other. The first one may have been on something else that was here, which it closed.
        let since = self.pressed.filter(|(_, p)| clicks > 1 && (p.0 - x).abs().max((p.1 - y).abs()) < 8.0).map(|(t, _)| self.since_down.saturating_duration_since(t)).filter(|t| *t < AGAIN);
        let quick = since.is_some_and(|t| t < self.twice);
        // Whoever presses twice out of habit means what the first press did, and not what's there now.
        if !extend && let Some(d) = &self.did && since.is_some_and(|t| t < d.2) && self.hit(px, py).is_none_or(|(s, h)| (s.turn, &h.act) != (d.0, &d.1) || h.body != Body::No) { return; }
        self.pressed = Some((self.since_down, (x, y)));
        self.did = None;
        let before = std::mem::take(&mut self.count);
        if let Some(p) = self.pin.as_ref().filter(|_| self.on_pin(x, y)) { self.held = Some(Held::Press(p.turn, Act::Asked)); return; }
        let (act, body) = self.hit(px, py).map(|(s, h)| ((s.turn, h.act.clone()), h.body)).unzip();
        let mut body = body.unwrap_or(Body::No);
        // What it's going to be counts, not how much of it is still there.
        if body != Body::No && let Some(wide) = act.as_ref().and_then(|a| self.goes_open(a.0, &a.1)) { body = if wide { Body::Open } else { Body::Shut }; }
        let clicks = match since {
            _ if extend => 1,
            None if clicks > 1 && body != Body::No => return,
            None => clicks,
            // One on something open does what it does once there's no second one, so that one has to come soon.
            Some(_) if body != Body::Shut && (quick || body == Body::No || before > 1) => before + 1,
            Some(_) => 1,
        };
        self.count = clicks;
        if clicks > 1 { self.soon = None; }
        let Some((spot, on, link)) = self.text_at(p, px, py) else { self.held = act.map(|a| Held::Press(a.0, a.1)); return };
        let named = link.map(|l| (spot.0, if l.starts_with(NOTE) || l.starts_with(BACK) { Act::Jump((spot.1 >> 40) as u32, l) } else { Act::Link(l) })).or_else(|| self.file(x, y).map(|f| (spot.0, f.3.map_or_else(|| Act::File(f.0.clone()), |n| Act::Line(f.0.clone(), n)))));
        if named.is_some() { body = Body::No; }
        let act = named.or(act);
        // Text can be selected from beside it as well, where a press does the same everywhere.
        if !on && body == Body::No && let Some(a) = act { self.held = Some(Held::Press(a.0, a.1)); return; }
        let (old, had) = (self.sel, self.has_selection());
        self.sel = Some(match (clicks, extend, old) {
            (1, true, Some((a, _))) => (a, spot),
            (1, ..) => (spot, spot),
            (n, ..) => { let r = self.whole(spot, n > 2); ((spot.0, spot.1, r.start), (spot.0, spot.1, r.end)) }
        });
        // The first press on what's open only lets go of what was selected.
        self.held = Some(Held::Text(act.filter(|_| clicks == 1 && !extend && !(had && body == Body::Open)), body == Body::Open && on));
    }
    /// Whether this will be open once nothing moves any more. None if it opens at once.
    fn goes_open(&self, turn: u32, act: &Act) -> Option<bool> {
        let key = match *act { Act::Step(part, n) => (turn, part, Fold::Body(n).key()), Act::Note(part, sub) => (turn, part.wrapping_sub(1), Fold::Note(sub).key()), _ => return None };
        self.folds.get(&key).map(|f| f.0.end() > 0.0)
    }
    /// The text something is in.
    fn said(&self, s: Spot) -> Option<&str> { self.seen.iter().filter(|c| c.turn == s.0).flat_map(|c| &c.chunk.puts).find_map(|p| match p { Put::Text { ord, rich, .. } | Put::Pane { ord, rich, .. } if *ord == s.1 => Some(&*rich.text), _ => None }) }
    /// The word there, or all of it.
    fn whole(&self, s: Spot, all: bool) -> Range<usize> {
        self.said(s).map_or(s.2..s.2, |t| bounds(t, s.2, all))
    }
    fn drag_bar(&mut self, y: f32, grab: f32) { let was = self.scroll.at; self.scroll.drag(y - self.rect[1], grab); let d = self.scroll.at - was; self.moved(d); }
    /// The pointer is somewhere else. True if that has to be drawn, or looked at again soon.
    pub fn motion(&mut self, p: &mut Painter, x: f32, y: f32) -> bool {
        self.at = (x, y);
        match self.held {
            Some(Held::Bar(g)) => { self.drag_bar(y, g); true }
            Some(Held::Pane(id, g)) => { if let Some(o) = self.panes.get_mut(&id) { o.drag(y, g); } true }
            // A hand isn't quite still, and the text may move below it.
            Some(Held::Text(..)) if self.from.is_some_and(|f| (f.0 - x).abs().max((f.1 - y).abs()) < 4.0) => false,
            Some(Held::Text(..)) => {
                self.from = None;
                // Past the edges it goes on.
                let r = self.rect;
                let over = (y - r[1] - r[3] + 8.0).max(0.0) + (y - r[1] - 8.0).min(0.0);
                if over != 0.0 && self.sel.is_some_and(|s| s.0 != s.1) { let to = self.scroll.at + over.clamp(-60.0, 60.0) * 0.4; self.scroll.at = to.clamp(0.0, self.scroll.most()); self.moved(over); }
                if let Some((s, ..)) = self.text_at(p, x * self.k, y * self.k) && let Some(o) = &mut self.sel { o.1 = s; }
                true
            }
            _ => false,
        }
    }
    /// It keeps going while text is held past the edges.
    pub fn is_pulling(&self) -> bool { matches!(self.held, Some(Held::Text(..))) && (self.at.1 < self.rect[1] + 8.0 || self.at.1 > self.rect[1] + self.rect[3] - 8.0) && self.sel.is_some_and(|s| s.0 != s.1) }
    /// The button is up again. What that does, and in which turn.
    pub fn up(&mut self, x: f32, y: f32) -> Option<(u32, Act)> {
        match self.held.take()? {
            Held::Text(act, waits) => {
                let (a, b) = self.sel?;
                if a != b { return None; }
                self.sel = None;
                let (turn, act) = act?;
                let late = self.since_down + self.twice;
                if waits && late > now() { self.soon = Some((late, turn, act)); return None; }
                self.did = Some(self.does(turn, &act));
                Some((turn, act))
            }
            Held::Press(t, Act::Asked) => self.on_pin(x, y).then_some((t, Act::Asked)),
            Held::Press(t, a) => { let on = self.hit(x * self.k, y * self.k).is_some_and(|(s, h)| s.turn == t && h.act == a); self.did = on.then(|| self.does(t, &a)); on.then_some((t, a)) }
            _ => None,
        }
    }
    /// What another press may be meant for, and how long.
    fn does(&self, turn: u32, act: &Act) -> (u32, Act, Duration) { (turn, act.clone(), if self.goes_open(turn, act) == Some(false) { SECOND } else { self.twice }) }
    /// Nothing is held or selected any more. True if something was.
    pub fn clear(&mut self) -> bool { self.held = None; self.sel.take().is_some_and(|s| s.0 != s.1) }
    pub fn has_selection(&self) -> bool { self.sel.is_some_and(|s| s.0 != s.1) }

    // ---------- What's selected ----------

    pub fn all(&mut self, turns: &[Turn]) { if let (Some(a), Some(b)) = (turns.first(), turns.last()) { self.sel = Some(((a.key, 0, 0), (b.key, u64::MAX, usize::MAX))); } }
    pub fn copy(&mut self, v: &mut View, turns: &[Turn]) -> String {
        let order = |s: Spot| turns.iter().position(|t| t.key == s.0).map(|i| (i, s.1, s.2));
        let Some((a, b)) = self.sel.and_then(|(a, b)| Some((order(a)?, order(b)?))).map(|(a, b)| (a.min(b), a.max(b))) else { return String::new() };
        let mut out = String::new();
        // Cards by themselves are copied as where they lead, and with other text as they're called there.
        let (mut urls, mut other) = (vec![], false);
        for (i, t) in turns.iter().enumerate().take(b.0 + 1).skip(a.0) {
            self.lay(v, turns, i);
            let mut c: Vec<&Rc<Chunk>> = self.sheets[&t.key].chunks.iter().filter(|c| self.open(t.key, c) * self.within(t.key, c) > 0.0).collect();
            c.sort_by_key(|c| c.part);
            for c in c { let n = out.len(); c.copy(|ord, len| within(Some((a, b)), i, ord, len), &mut out); if out.len() > n { match &c.card { Some(u) if c.full => urls.push(u.to_string()), _ => other = true } } }
        }
        if !other && !urls.is_empty() { return urls.join("\n"); }
        out.trim_end().into()
    }

    /// The turn whose message is the last one above what's read now.
    pub fn now(&self, turns: &[Turn]) -> Option<u32> {
        let y = self.rect[1] * self.k + 90.0 * self.k;
        let i = self.seen.iter().filter(|s| s.y <= y).last().or(self.seen.first()).and_then(|s| turns.iter().position(|t| t.key == s.turn))?;
        turns[..=i].iter().rev().find(|t| matches!(t.from, From::User { .. })).map(|t| t.key)
    }

    /// Lets go of what isn't in sight.
    pub fn rest(&mut self) {
        let seen: Vec<u32> = self.seen.iter().map(|s| s.turn).collect();
        for (k, s) in &mut self.sheets { if !seen.contains(k) && !s.chunks.is_empty() { s.chunks = vec![]; if let Some(o) = &mut s.of { o.0 = u32::MAX; } } }
    }
    /// These are gone.
    pub fn forget(&mut self, turns: &[Turn]) { self.sheets.retain(|k, _| turns.iter().any(|t| t.key == *k)); self.folds.retain(|k, _| turns.iter().any(|t| t.key == k.0)); self.rolls.clear(); }
}
impl Seen { fn on(&self, r: [f32; 4]) -> [f32; 4] { [self.x + r[0], self.y + r[1], r[2], r[3]] } }
fn inside(r: [f32; 4], clip: [f32; 4], x: f32, y: f32) -> bool { x >= r[0].max(clip[0]) && y >= r[1].max(clip[1]) && x < (r[0] + r[2]).min(clip[2]) && y < (r[1] + r[3]).min(clip[3]) }
type Ends = Option<((usize, u64, usize), (usize, u64, usize))>;
/// What's selected of a text that's this long.
fn within(sel: Ends, turn: usize, ord: u64, len: usize) -> Range<usize> {
    let Some((a, b)) = sel else { return 0..0 };
    let (at, from, to) = ((turn, ord), (a.0, a.1), (b.0, b.1));
    if at < from || at > to { return 0..0; }
    let r = if at == from { a.2.min(len) } else { 0 }..if at == to { b.2.min(len) } else { len };
    if r.start > r.end { 0..0 } else { r }
}

/// Something that's drawn in the colours of the text, right on what's behind it. Until it's there nothing is.
fn figure(v: &mut View, s: &Shot, q: [f32; 4], next: &mut Option<Duration>) {
    if q[1] >= v.p.clip[3] || q[1] + q[3] <= v.p.clip[1] { return; }
    match v.pics.see(s, q[2], q[3], 0.0) {
        Shows::Here(i, f, _) => { if f < 1.0 { sooner(next, Duration::ZERO); } v.p.picture(&i, q, [255, 255, 255, (f * 255.0) as u8]); }
        Shows::Waits(Some(i)) => v.p.picture(&i, q, [255; 4]),
        Shows::Waits(None) => {}
        Shows::Bad => { let n = (18.0 * v.k).min(q[2]).min(q[3]); let i = v.signs.get(Sign::Pic, n.round() as u32); v.p.picture(&i, [q[0], q[1], n, n], v.tone.faint); }
    }
}

/// Has the files looked for that are named in a text that was just painted, and shows which one the pointer is on.
fn names(v: &mut View, on: &Option<(u32, u64, usize)>, turn: u32, ord: u64, rich: &Rich, at: [f32; 2]) {
    for i in rich.seen() {
        v.pics.paths.is(&paths::full(rich.file(i), v.dir));
        if *on == Some((turn, ord, i)) { for q in rich.below(i) { v.p.rect([(at[0] + q[0]).round(), (at[1] + q[1]).round(), q[2].round(), q[3]], 0.0, v.tone.link); } }
    }
}
/// The sign for a link: the icon of its site on something light, as many are dark, and its name.
fn chip(v: &mut View, c: &Chip, q: [f32; 4], lit: bool, next: &mut Option<Duration>) {
    if q[1] >= v.p.clip[3] || q[1] + q[3] <= v.p.clip[1] { return; }
    let q = [q[0].round(), q[1].round(), q[2], q[3].round()];
    v.p.rect(q, c.round, if lit { c.over } else { c.back });
    emblem(v, c.icon.as_deref(), [q[0] + c.pad, q[1] + c.pad], c.side, c.sign, next);
    v.p.text(&c.name, c.style, q[0] + c.at[0], q[1] + c.at[1], c.color);
}
/// Whose something is.
fn emblem(v: &mut View, icon: Option<&Shot>, at: [f32; 2], side: f32, sign: qingqi::el::Color, next: &mut Option<Duration>) {
    // There's as much on either side of it.
    let inner = |part: f32| { let n = (side * part).round(); if (side - n) % 2.0 == 0.0 { n } else { n - 1.0 } };
    let mid = |n: f32| [at[0] + (side - n) / 2.0, at[1] + (side - n) / 2.0, n, n];
    let n = inner(0.72);
    let i = icon.and_then(|s| match v.pics.icon(s, n) { Shows::Here(i, f, _) => { if f < 1.0 { sooner(next, Duration::ZERO); } Some((i, f)) } Shows::Waits(Some(i)) => Some((i, 1.0)), _ => None });
    if let Some((i, f)) = i {
        v.p.rect([at[0], at[1], side, side], side / 2.0, [255, 255, 255, (f * 235.0) as u8]);
        v.p.picture(&i, mid(n), [255, 255, 255, (f * 255.0) as u8]);
    } else { let n = inner(0.9); let i = v.signs.get(Sign::Web, n as u32); v.p.picture(&i, mid(n), sign); }
}
/// All that's known of a page.
fn card(v: &mut View, c: &crate::rich::Card, q: [f32; 4], lit: bool, next: &mut Option<Duration>) {
    if q[1] >= v.p.clip[3] || q[1] + q[3] <= v.p.clip[1] { return; }
    let q = [q[0].round(), q[1].round(), q[2], q[3].round()];
    v.p.rect(q, c.round, if lit { c.over } else { c.back });
    if let Some((s, at)) = &c.shot {
        let r = [q[0] + at[0], q[1] + at[1], at[2], at[3]];
        let i = match v.pics.cover(s, r[2], r[3], if at[1] > 0.0 { 6.0 * v.k } else { c.round }, at[1] <= 0.0) { Shows::Here(i, f, _) => { if f < 1.0 { sooner(next, Duration::ZERO); } Some((i, f)) } Shows::Waits(Some(i)) => Some((i, 1.0)), _ => None };
        if let Some((i, f)) = i { v.p.picture(&i, r, [255, 255, 255, (f * 255.0) as u8]); }
        if let Some((side, long)) = &c.play {
            let p = [(r[0] + (r[2] - side) / 2.0).round(), (r[1] + (r[3] - side) / 2.0).round(), *side, *side];
            v.p.rect(p, side / 2.0, [0, 0, 0, if lit { 190 } else { 150 }]);
            let n = (side * 0.5).round();
            let i = v.signs.filled("M8 5l11.500 7L8 19z", n as u32);
            v.p.picture(&i, [(p[0] + (side - n) / 2.0).round(), (p[1] + (side - n) / 2.0).round(), n, n], [255; 4]);
            if let Some((line, st, b, at)) = long {
                v.p.rect([q[0] + b[0], q[1] + b[1], b[2], b[3]], 4.0 * v.k, [0, 0, 0, 170]);
                v.p.text(line, *st, q[0] + at[0], q[1] + at[1], [255; 4]);
            }
        }
    }
    emblem(v, c.icon.as_deref(), [q[0] + c.at[0], q[1] + c.at[1]], c.at[2], c.sign, next);
    for (line, st, at, color) in &c.lines { v.p.text(line, *st, q[0] + at[0], q[1] + at[1], *color); }
}
fn brief(s: &str, n: usize) -> String { match s.char_indices().nth(n) { Some((i, _)) => format!("{}…", s[..i].trim_end()), None => s.into() } }
/// What's known of a page, and where it is.
fn about(c: &crate::cards::Card, u: &str) -> String {
    // Where it's pressed for always stands there, also when it leads on to somewhere else.
    let place = if c.is_elsewhere(u) { format!("{} → {}", shown(u), c.host) } else if c.site == c.host || c.site.is_empty() { shown(u) } else { format!("{} · {}", c.site, shown(u)) };
    [brief(&c.title, 120), brief(&c.about, 160), place].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n")
}
/// Only a browser or a mail program is for that.
pub fn is_net(u: &str) -> bool { ["https://", "http://", "mailto:"].iter().any(|p| u.starts_with(p)) }
/// Which file a link opens, seen from a folder, and where in it.
fn near(u: &str, dir: &std::path::Path) -> String {
    if u.starts_with('#') { return tr("跳转到标题").into(); }
    if u.starts_with(NOTE) { return tr("查看脚注").into(); }
    if u.starts_with(BACK) { return tr("返回正文").into(); }
    let v = paths::aims(u, dir);
    let Some((p, s)) = paths::likely(&v) else { return shown(u) };
    format!("{}{}", crate::keep::short(&paths::plainly(p).to_string_lossy()), match s { Some(paths::Spot::Line(n)) => tr!("，第 {} 行", n), Some(paths::Spot::Title(_)) => tr("，跳转到标题").into(), None => String::new() })
}
/// Where a link leads, so that it can be seen before it's pressed. A name before the host only makes it look like another one.
fn shown(u: &str) -> String {
    let (how, rest) = u.split_once("://").unwrap_or(("", u));
    let n = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..n].rsplit_once('@').map_or_else(|| rest[..n].to_owned(), |h| format!("…@{}", h.1));
    let s = if how.is_empty() { u.to_owned() } else { format!("{how}://{host}{}", &rest[n..]) };
    if s.chars().count() > 120 { s.chars().take(119).chain(['…']).collect() } else { s }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clock::held::Clock;
    use crate::look::{Shade, look, tone};
    use crate::talk::{End, File, Kind, State, Step};

    struct Place { p: Painter, look: Look, tone: Tone, set: Set, signs: Signs, pics: Pics, figs: Figs, dir: std::path::PathBuf, flow: Flow, w: f32, h: f32, busy: bool }
    impl Place {
        fn new() -> Self { qingqi::design::set_motion(false); let mut set = Set::default(); set.nums.lines = 3.0; Place { p: Painter::new("sans-serif"), look: look(set.nums, 1.0), tone: tone(&qingqi::theme::load(), Shade::Dark), set, signs: Signs::default(), pics: Pics::new(None), figs: Figs::new(None), dir: "/".into(), flow: Flow::default(), w: 700.0, h: 400.0, busy: false } }
        fn view(&mut self) -> (View<'_>, &mut Flow) { (View { plain: false, p: &mut self.p, k: 1.0, rect: [0.0, 0.0, self.w, self.h], look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir: &self.dir, busy: self.busy, waits: false, pointer: None, floor: f32::MAX }, &mut self.flow) }
        fn draw(&mut self, t: &[Turn]) -> Option<Duration> { self.p.begin(self.w, self.h); let (mut v, f) = self.view(); f.draw(&mut v, t) }
        fn calm(&mut self, t: &[Turn]) { for _ in 0..200 { if self.draw(t).is_none_or(|d| d > Duration::ZERO) { return; } } panic!("never calm") }
        fn copy(&mut self, t: &[Turn]) -> String { let (mut v, f) = self.view(); f.copy(&mut v, t) }
    }
    fn step(kind: Kind, title: &str, state: State) -> Step { Step { id: title.into(), kind, title: title.into(), told: true, about: "a.rs".into(), command: "ls -l\nls".into(), text: "one\ntwo".into(), pics: vec![], state, since: None, took: Some(1.2), open: false, job: String::new(), back: false } }
    fn turn(n: usize, said: &str) -> Turn { let mut t = Turn::user(&format!("问题 {n}"), vec![]); t.id = Some(n as i64); t.parts = vec![Part::Steps { v: vec![step(Kind::Command, "看看", State::Done), step(Kind::View, "读", State::Failed)], open: None, span: (0.0, 0.0) }, Part::Say(said.into())]; t.end = Some(End { cut: false, line: "12:00".into(), took: None }); t }
    const SAID: &str = "# 一\n\n第一段，**很** `重` 要。\n\n- 甲\n- 乙\n\n```rust\nfn a() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";

    #[test]
    fn stays_at_the_end_until_it_is_left() {
        let mut p = Place::new();
        let mut t: Vec<Turn> = (0..5).map(|i| turn(i, SAID)).collect();
        p.calm(&t);
        assert!(p.flow.away() < 1.0 && p.flow.scroll.at > 300.0 && p.flow.stick);
        t.push(turn(5, SAID));
        p.calm(&t);
        assert!(p.flow.away() < 1.0);
        p.flow.page(-0.5);
        p.calm(&t);
        let (at, seen) = (p.flow.scroll.at, p.flow.anchor.unwrap());
        assert!(!p.flow.stick);
        // More below changes nothing here, and more above doesn't move what's seen.
        t.push(turn(6, SAID));
        p.calm(&t);
        assert_eq!(p.flow.scroll.at, at);
        for i in 0..3 { t.insert(i, turn(100 + i, SAID)); }
        p.calm(&t);
        let new = p.flow.anchor.unwrap();
        assert!(p.flow.scroll.at > at + 500.0 && new.0 == seen.0 && (new.1 - seen.1).abs() < 1.5, "{seen:?} {new:?}");
        // Another width as well, as far as that can be.
        p.w = 420.0;
        p.calm(&t);
        assert_eq!(p.flow.anchor.unwrap().0, seen.0);
        p.flow.page(100.0);
        p.calm(&t);
        assert!(p.flow.stick);
    }
    #[test]
    fn names_the_message_above() {
        let mut p = Place::new();
        let long = |n: usize| "很长\n\n".repeat(n);
        let mut t = vec![turn(0, &long(30)), turn(1, &long(30)), turn(2, &long(30))];
        t[1].from = From::Woke(vec!["回报".into()]);
        t[1].parts.push(Part::User("中间说的\n第二行".into(), vec![]));
        t[1].parts.push(Part::Say(long(30)));
        p.calm(&t);
        let said = |p: &Place| p.flow.pin.as_ref().map(|q| (q.said.clone(), (q.at[1] + PIN - p.flow.rect[1]).round() as i32));
        // Not while it's at the end.
        assert_eq!(said(&p), None);
        let own = |t: &Turn| if let From::User { text, .. } = &t.from { text.clone() } else { String::new() };
        p.flow.go(t[0].key);
        p.calm(&t);
        assert_eq!(said(&p), None);
        // Through all of it: each is named from when it's gone, and pushed out by the next.
        let (mut seen, most) = (vec![], p.flow.scroll.most() as i32);
        for y in (0..most).step_by(3) { p.flow.stay(); p.flow.scroll.to(y as f32); p.draw(&t); let s = said(&p); if let Some((_, h)) = &s { assert!(*h > 0 && *h <= PIN as i32); } if seen.last() != Some(&s) { seen.push(s); } }
        let names: Vec<String> = seen.iter().flatten().map(|s| s.0.clone()).fold(vec![], |mut v, s| { if v.last() != Some(&s) { v.push(s); } v });
        assert_eq!(names, [own(&t[0]), "中间说的".into(), own(&t[2])]);
        assert!(seen.iter().flatten().any(|s| s.1 < PIN as i32 / 2));
        // A press on it goes there.
        p.flow.scroll.to(most as f32 - 200.0);
        p.draw(&t);
        let mut q = Painter::new("sans-serif");
        let at = p.flow.pin.as_ref().unwrap().at;
        let (x, y) = (at[0] + 40.0, at[1] + PIN / 2.0);
        p.flow.down(&mut q, (x, y), 1, false);
        assert_eq!(p.flow.up(x, y), Some((t[2].key, Act::Asked)));
        p.flow.to_asked();
        p.calm(&t);
        let y = p.flow.seen.iter().find(|s| s.turn == t[2].key && s.chunk.part == 0).unwrap().y;
        assert!((y - TOP).abs() < 1.5 && said(&p).is_none(), "{y}");
    }
    /// Where a part of what can be seen is.
    fn y_of(p: &Place, turn: u32, act: &Act) -> Option<f32> { p.flow.seen.iter().find_map(|s| s.chunk.hits.iter().rfind(|h| s.turn == turn && h.act == *act && h.body == Body::No).map(|h| if let Act::Turn(_) = act { s.y } else { s.y + h.at[1] })) }
    #[test]
    fn what_is_opened_moves_nothing_but_what_is_below() {
        let long = "一行字。\n\n".repeat(40);
        // Everything that opens, at the end of it, where more comes, and in the middle.
        for (busy, end) in [(false, true), (true, true), (false, false)] { for what in ["group", "think", "command", "note", "files"] {
            let mut p = Place::new();
            (p.busy, p.h, p.look.n.think) = (busy, 500.0, 6.0);
            let mut t: Vec<Turn> = (0..5).map(|i| turn(i, SAID)).collect();
            if !end { t.push(turn(5, &long)); }
            let i = 4;
            let turn = t[i].key;
            t[i].end = None;
            if end && what != "group" { t[i].parts.pop(); }
            if what == "group" { t[i].parts[1] = Part::Say("答".into()); }
            if let Part::Steps { v, open, .. } = &mut t[i].parts[0] { *open = Some(what != "group"); (v[1].kind, v[1].text, v[1].command) = if what == "think" { (Kind::Think, long.clone(), String::new()) } else { (Kind::Command, long.clone(), "ls\n".repeat(20)) }; }
            let act = match what { "group" => Act::Group(0), "note" => Act::Note(0, 0), "files" => Act::Turn(crate::page::rest_of(turn)), _ => Act::Step(0, 1) };
            if what == "note" { t[i].from = From::Woke(vec![format!("第一行\n{long}")]); t[i].parts.clear(); }
            if what == "files" { t[i].made = Some(crate::turns::Made { items: (0..30).map(|i| crate::turns::Item { path: format!("/f{i}").into(), size: Some(1), change: None }).collect(), ..Default::default() }); }
            let set = |t: &mut Vec<Turn>, p: &mut Place, o: bool| {
                match (&act, &mut t[i].parts.first_mut()) { (Act::Group(_), Some(Part::Steps { open, .. })) => *open = Some(o), (Act::Step(..), Some(Part::Steps { v, .. })) => v[1].open = o, (Act::Turn(id), _) => { p.figs.turn(*id); p.flow.again(); } _ => t[i].widen(0, 0) }
                p.flow.opened(turn, act.clone(), o);
                t[i].touch();
            };
            p.flow.follow(true);
            p.calm(&t);
            if !end { for at in (0..6000).step_by(20) { p.flow.stay(); p.flow.scroll.to(at as f32); p.draw(&t); if y_of(&p, turn, &act).is_some_and(|y| y < 200.0) { break; } } p.calm(&t); }
            qingqi::design::set_motion(true);
            let y = y_of(&p, turn, &act).unwrap_or_else(|| panic!("{what} {busy} {end} {:?}", p.flow.seen.iter().map(|s| (s.turn, s.y, s.chunk.hits.iter().map(|h| (h.act.clone(), h.body)).collect::<Vec<_>>())).collect::<Vec<_>>()));
            let (total, at) = (p.flow.scroll.total, p.flow.scroll.at);
            assert!(!end || p.flow.stick);
            set(&mut t, &mut p, true);
            let mut n = 0;
            loop {
                p.draw(&t);
                let now = y_of(&p, turn, &act).unwrap();
                assert!((now - y).abs() < 0.6 && p.flow.scroll.at == at, "{what} {busy} {end} {n}: {y} {now}");
                // It's to be seen at once, and from its beginning on.
                assert!(p.flow.scroll.total > total + 3.0, "{what} {n}");
                assert!(!p.flow.folds.values().any(|f| f.1 && f.0.moving()));
                if !p.flow.folds.values().any(|f| f.0.moving()) { break; }
                n += 1;
                std::thread::sleep(Duration::from_millis(4));
            }
            assert!(p.flow.scroll.total > total + 60.0 && !p.flow.stick, "{what}");
            // Closed again it's at the end as before, and follows if it did.
            set(&mut t, &mut p, false);
            for _ in 0..400 { p.draw(&t); let now = y_of(&p, turn, &act).unwrap(); assert!((now - y).abs() < 0.6, "{what} closes: {y} {now}"); if !p.flow.moves() { break; } std::thread::sleep(Duration::from_millis(4)); }
            assert_eq!((p.flow.stick, (p.flow.scroll.at - at).abs() < 1.0), (end, true), "{what} {busy} {end}");
        } }
    }
    /// A turn that's still answered, at the end of some others: it has so many commands, and all of them can be seen.
    fn works(n: usize, h: f32) -> (Place, Vec<Turn>, u32) {
        let mut p = Place::new();
        (p.h, p.busy, p.look.n.fold) = (h, true, 60.0);
        let mut t: Vec<Turn> = (0..4).map(|i| turn(i, SAID)).collect();
        t[3].parts.pop();
        t[3].end = None;
        if let Part::Steps { v, open, .. } = &mut t[3].parts[0] { *open = Some(true); *v = (0..n).map(|i| { let mut s = step(Kind::Command, &format!("s{i}"), State::Done); s.text = "一行\n".repeat(30); s }).collect(); }
        p.flow.follow(true);
        p.calm(&t);
        let k = t[3].key;
        (p, t, k)
    }
    /// One of its commands is opened or closed, as `App::pressed` does it.
    fn press(p: &mut Place, t: &mut [Turn], j: u32, o: bool) { if let Part::Steps { v, .. } = &mut t[3].parts[0] { v[j as usize].open = o; } t[3].touch(); p.flow.opened(t[3].key, Act::Step(0, j), o); }
    fn settle(p: &mut Place, t: &[Turn], mut each: impl FnMut(&Place)) { let mut still = 0; for _ in 0..900 { p.draw(t); each(p); still = if p.flow.moves() || !p.flow.born.is_empty() { 0 } else { still + 1 }; if still > 2 { return; } std::thread::sleep(Duration::from_millis(3)); } panic!("never still"); }
    #[test]
    fn what_was_pressed_stays_whatever_comes_above_it() {
        for motion in [false, true] { for what in ["answer", "output", "many", "earlier"] {
            let (mut p, mut t, k) = works(14, 500.0);
            qingqi::design::set_motion(motion);
            p.look.n.outs = 3.0;
            if let Part::Steps { v, .. } = &mut t[3].parts[0] { v[1].text = String::new(); v[1].state = State::Runs; }
            t[3].touch();
            settle(&mut p, &t, |_| {});
            press(&mut p, &mut t, 12, true);
            let act = Act::Step(0, 12);
            let y = y_of(&p, k, &act).unwrap();
            settle(&mut p, &t, |p| assert!((y_of(p, k, &act).unwrap() - y).abs() < 0.6));
            let total = p.flow.scroll.total;
            match what {
                // The line that sums them up comes above them.
                "answer" => t[3].parts.push(Part::Say("答".into())),
                "output" => if let Part::Steps { v, .. } = &mut t[3].parts[0] { v[1].text = "a\nb\nc\nd".into(); v[1].state = State::Done; },
                "many" => if let Part::Steps { v, .. } = &mut t[3].parts[0] { for s in &mut v[..6] { s.open = true; } },
                _ => { let mut u: Vec<Turn> = (9..12).map(|i| turn(i, SAID)).collect(); u.append(&mut t); t = u; }
            }
            t.last_mut().unwrap().touch();
            settle(&mut p, &t, |p| { let now = y_of(p, k, &act); assert!(now.is_some_and(|n| (n - y).abs() < 0.6), "{what} {motion}: {y} {now:?}"); });
            assert!(p.flow.scroll.total > total + 10.0, "{what}");
        } }
    }
    #[test]
    fn what_is_read_stays_whatever_comes_above_it() {
        // Nothing was pressed: it was only scrolled up, to the middle of a long turn.
        for motion in [false, true] { for what in ["answer", "many", "gone"] {
            let (mut p, mut t, k) = works(30, 300.0);
            qingqi::design::set_motion(motion);
            p.flow.page(-1.0);
            settle(&mut p, &t, |_| {});
            assert!(!p.flow.stick);
            let j = (0..30).find(|j| y_of(&p, k, &Act::Step(0, *j)).is_some_and(|y| y > PIN)).unwrap();
            assert!(j > 3);
            let act = Act::Step(0, if what == "gone" { j + 2 } else { j });
            let y = y_of(&p, k, &act).unwrap();
            match what {
                "answer" => t[3].parts.push(Part::Say("答".into())),
                "many" => if let Part::Steps { v, .. } = &mut t[3].parts[0] { for s in &mut v[..3] { s.open = true; } },
                // Without what was at the top it's as far into its turn as before.
                _ => { p.flow.marks[0].1 = On::Part(99, 99); let at = p.flow.scroll.at; settle(&mut p, &t, |p| assert_eq!(p.flow.scroll.at, at)); continue; }
            }
            t[3].touch();
            settle(&mut p, &t, |p| { let now = y_of(p, k, &act); assert!(now.is_some_and(|n| (n - y).abs() < 0.6), "{what} {motion}: {y} {now:?}"); });
        } }
    }
    #[test]
    fn the_message_above_is_only_named_once_someone_scrolls() {
        let (mut p, mut t, k) = works(14, 500.0);
        assert!(p.flow.stick && p.flow.pin.is_none());
        let j = (0..14).find(|j| y_of(&p, k, &Act::Step(0, *j)).is_some_and(|y| y > 2.0)).unwrap();
        for o in [true, false, true] { press(&mut p, &mut t, j, o); settle(&mut p, &t, |p| assert!(p.flow.pin.is_none(), "{o}")); }
        // A second press there is one on it, and doesn't go to the message.
        let y = y_of(&p, k, &Act::Step(0, j)).unwrap();
        assert!(!p.flow.on_pin(100.0, y + 6.0));
        p.flow.wheel(20.0, false, false);
        settle(&mut p, &t, |_| {});
        assert!(p.flow.pin.is_some());
        // There already, it stays while something else is opened and closed.
        let j = (0..14).find(|j| y_of(&p, k, &Act::Step(0, *j)).is_some_and(|y| y > 100.0)).unwrap();
        for o in [true, false] { press(&mut p, &mut t, j, o); settle(&mut p, &t, |p| assert!(p.flow.pin.is_some(), "{o}")); }
    }
    #[test]
    fn it_follows_again_once_all_is_closed_however_far_the_end_is() {
        // The field below got higher, or lower, the window narrower, or there's more of the answer.
        for (w, h, more) in [(0.0, 0.0, 0), (0.0, -60.0, 0), (0.0, 60.0, 0), (-150.0, 0.0, 0), (0.0, 0.0, 12)] {
            let (mut p, mut t, k) = works(8, 500.0);
            qingqi::design::set_motion(true);
            press(&mut p, &mut t, 6, true);
            settle(&mut p, &t, |_| {});
            press(&mut p, &mut t, 5, true);
            settle(&mut p, &t, |_| {});
            (p.w, p.h) = (p.w + w, p.h + h);
            if more > 0 { t[3].parts.push(Part::Say("一段\n\n".repeat(more))); t[3].touch(); }
            settle(&mut p, &t, |_| {});
            press(&mut p, &mut t, 6, false);
            settle(&mut p, &t, |_| {});
            // One of them is still read.
            assert!(!p.flow.stick, "{w} {h} {more}");
            press(&mut p, &mut t, 5, false);
            let (mut last, mut far) = (p.flow.scroll.at, 0.0f32);
            settle(&mut p, &t, |p| { assert!((p.flow.scroll.at - last).abs() < 100.0, "{w} {h} {more}: {last} {}", p.flow.scroll.at); far = far.max(p.flow.away()); last = p.flow.scroll.at; });
            assert!(p.flow.stick && p.flow.away() < 1.0 && (more == 0 || far > 200.0), "{w} {h} {more} {far} {}", p.flow.away());
            assert!(y_of(&p, k, &Act::Step(0, 6)).is_some() || more > 0);
        }
        // Closed along with what it's in, it isn't open any more either.
        let (mut p, mut t, k) = works(8, 500.0);
        press(&mut p, &mut t, 6, true);
        settle(&mut p, &t, |_| {});
        if let Part::Steps { open, .. } = &mut t[3].parts[0] { *open = Some(false); }
        t[3].touch();
        p.flow.opened(k, Act::Group(0), false);
        settle(&mut p, &t, |_| {});
        assert!(p.flow.stick);
    }
    #[test]
    fn it_goes_to_the_end_without_going_up_first() {
        let (mut p, mut t, k) = works(14, 500.0);
        qingqi::design::set_motion(true);
        // Its name is just out of sight, and what's below that isn't.
        let act = Act::Step(0, 12);
        press(&mut p, &mut t, 12, true);
        settle(&mut p, &t, |_| {});
        p.h = 300.0;
        settle(&mut p, &t, |_| {});
        let y = y_of(&p, k, &act).unwrap();
        p.flow.tops.iter_mut().for_each(|t| t.1 -= y + 5.0);
        press(&mut p, &mut t, 12, false);
        assert!(p.flow.goal.is_none());
        let mut last = p.flow.scroll.at;
        settle(&mut p, &t, |p| { assert!(p.flow.scroll.at > last - 1.0 || p.flow.away() < 1.0, "{last} {}", p.flow.scroll.at); last = p.flow.scroll.at; });
        assert!(p.flow.stick && p.flow.away() < 1.0);
    }
    #[test]
    fn nothing_earlier_is_wanted_because_something_was_opened() {
        let mut p = Place::new();
        p.h = 700.0;
        let mut t = vec![turn(9, "短")];
        if let Part::Steps { open, .. } = &mut t[0].parts[0] { *open = Some(true); }
        p.flow.follow(true);
        p.calm(&t);
        if let Part::Steps { v, .. } = &mut t[0].parts[0] { v[0].open = true; }
        t[0].touch();
        p.flow.opened(t[0].key, Act::Step(0, 0), true);
        p.calm(&t);
        assert!(p.flow.scroll.most() == 0.0 && !p.flow.is_near_top());
        // Whoever scrolls up wants it.
        p.flow.wheel(-10.0, true, false);
        assert!(p.flow.is_near_top());
    }
    #[test]
    fn who_goes_elsewhere_meanwhile_is_not_taken_back() {
        let (mut p, mut t, _) = thinks();
        wide(&mut p, &mut t, false);
        for _ in 0..200 { p.draw(&t); if !p.flow.moves() { break; } std::thread::sleep(Duration::from_millis(5)); }
        p.flow.follow(true);
        for _ in 0..400 { p.draw(&t); if !p.flow.moves() { break; } std::thread::sleep(Duration::from_millis(5)); }
        assert!(p.flow.stick);
        p.flow.opened(t[0].key, Act::Step(0, 0), true);
        assert_eq!((p.flow.stick, p.flow.back.as_ref().map(|b| b.0)), (false, Some(false)));
        p.flow.wheel(-30.0, true, false);
        assert_eq!(p.flow.back, None);
    }
    /// One with a thought that's open, and where to press on it.
    fn thinks() -> (Place, Vec<Turn>, (f32, f32)) {
        let words = (0..260).map(|i| format!("word{i}{}", if i % 40 == 39 { ".\n\n" } else { " " })).collect::<String>();
        let mut p = Place::new();
        (p.look.n.think, p.look.n.fold, p.h) = (8.0, 260.0, 700.0);
        let mut t = vec![turn(0, "说"), turn(1, SAID), turn(2, SAID)];
        if let Part::Steps { v, open, .. } = &mut t[0].parts[0] { *open = Some(true); v.truncate(1); (v[0].kind, v[0].text, v[0].command, v[0].open) = (crate::talk::Kind::Think, words, String::new(), true); }
        p.flow.follow(false);
        p.calm(&t);
        p.flow.top();
        p.calm(&t);
        qingqi::design::set_motion(true);
        let s = p.flow.seen.iter().find(|s| matches!(s.chunk.fold, Fold::Body(_))).unwrap();
        let at = (s.x + 90.0, s.y + 30.0);
        (p, t, at)
    }
    fn wide(p: &mut Place, t: &mut [Turn], o: bool) { if let Part::Steps { v, .. } = &mut t[0].parts[0] { v[0].open = o; } t[0].touch(); p.flow.opened(t[0].key, Act::Step(0, 0), o); p.draw(t); }
    #[test]
    fn a_preview_is_opened_by_one_press_or_by_two() {
        let clock = Clock::hold();
        let mut q = Painter::new("sans-serif");
        let press = |p: &mut Place, q: &mut Painter, (x, y): (f32, f32), n: u32| { p.flow.down(q, (x, y), n, false); p.flow.up(x, y) };
        let rest = |p: &mut Place, t: &[Turn]| for _ in 0..300 { p.draw(t); if !p.flow.moves() { break; } std::thread::sleep(Duration::from_millis(5)); };
        let is_word = |s: &str| s.starts_with("word") && !s.contains(' ');
        let act = |t: &[Turn]| Some((t[0].key, Act::Step(0, 0)));
        let shut = || { let (mut p, mut t, at) = thinks(); p.look.n.twice = 2000.0; wide(&mut p, &mut t, false); rest(&mut p, &t); (p, t, at) };
        // The second one is meant for what the first did: before it was drawn, and after.
        for drawn in [false, true] {
            let (mut p, mut t, at) = shut();
            assert_eq!(press(&mut p, &mut q, at, 1), act(&t));
            if drawn { wide(&mut p, &mut t, true); }
            assert_eq!((press(&mut p, &mut q, at, 2), p.flow.has_selection(), p.flow.soon.is_none()), (None, false, true));
            assert_eq!((press(&mut p, &mut q, at, 3), p.flow.has_selection()), (None, false));
        }
        // Someone may be slower than what a single press waits for on what's open.
        let (mut p, mut t, at) = shut();
        p.look.n.twice = 40.0;
        p.draw(&t);
        assert_eq!(press(&mut p, &mut q, at, 1), act(&t));
        wide(&mut p, &mut t, true);
        clock.pass(Duration::from_millis(200));
        assert_eq!((press(&mut p, &mut q, at, 2), p.flow.soon.is_none()), (None, true));
        // Later it's one like any other: that closes it, once it's sure to be alone. It's still counted together with the first.
        let (mut p, mut t, at) = shut();
        assert_eq!(press(&mut p, &mut q, at, 1), act(&t));
        p.look.n.twice = 40.0;
        wide(&mut p, &mut t, true);
        clock.pass(SECOND);
        assert_eq!((press(&mut p, &mut q, at, 2), p.flow.late()), (None, None));
        clock.pass(Duration::from_millis(39));
        assert_eq!(p.flow.late(), None);
        clock.pass(Duration::from_millis(1));
        assert_eq!(p.flow.late(), act(&t));
        // And the next one opens it again.
        wide(&mut p, &mut t, false);
        assert_eq!(press(&mut p, &mut q, at, 3), act(&t));
        // What was selected elsewhere doesn't keep a preview from opening.
        let (mut p, t, at) = shut();
        p.flow.sel = Some(((t[1].key, 0, 0), (t[1].key, 0, 3)));
        assert_eq!((press(&mut p, &mut q, at, 1), p.flow.has_selection()), (act(&t), false));
        // One that closed something else first does nothing here, however many are counted.
        for wait in [false, true] {
            let (mut p, mut t, at) = thinks();
            if wait { wide(&mut p, &mut t, false); rest(&mut p, &t); }
            assert_eq!((press(&mut p, &mut q, at, 2), p.flow.soon.is_none(), p.flow.has_selection()), (None, true, false));
        }
        // On what's open the second takes the word, and the third, which has more time, the paragraph.
        let (mut p, t, at) = thinks();
        p.look.n.twice = 300.0;
        p.draw(&t);
        assert_eq!(press(&mut p, &mut q, at, 1), None);
        assert_eq!(press(&mut p, &mut q, at, 2), None);
        let s = p.copy(&t);
        assert!(is_word(&s) && p.flow.soon.is_none(), "{s:?}");
        clock.pass(Duration::from_millis(310));
        assert_eq!((press(&mut p, &mut q, at, 3), p.flow.late()), (None, None));
        assert!(p.copy(&t).split(' ').count() >= 20);
        // Held for longer than that it's closed as soon as it's let go.
        let (mut p, t, at) = thinks();
        p.flow.down(&mut q, at, 1, false);
        clock.pass(p.flow.twice);
        assert_eq!(p.flow.up(at.0, at.1), act(&t));
    }
    #[test]
    fn what_closes_is_opened_by_the_next_press() {
        let _clock = Clock::hold();
        let mut q = Painter::new("sans-serif");
        let press = |p: &mut Place, q: &mut Painter, (x, y): (f32, f32), n: u32| { p.flow.down(q, (x, y), n, false); p.flow.up(x, y) };
        // It's still there for the most part, and that isn't what counts.
        let (mut p, mut t, at) = thinks();
        wide(&mut p, &mut t, false);
        assert!(p.flow.folds.values().any(|f| f.0.moving() && f.0.end() == 0.0) && p.flow.seen.iter().any(|s| matches!(s.chunk.fold, Fold::Body(_))));
        assert_eq!(press(&mut p, &mut q, at, 1), Some((t[0].key, Act::Step(0, 0))));
        // The other way round: it's hardly there yet, and is going to be. So that waits for a word.
        let (mut p, mut t, at) = thinks();
        wide(&mut p, &mut t, false);
        for _ in 0..200 { p.draw(&t); if !p.flow.moves() { break; } std::thread::sleep(Duration::from_millis(5)); }
        wide(&mut p, &mut t, true);
        assert_eq!((press(&mut p, &mut q, at, 1), p.flow.late(), p.flow.soon.is_some()), (None, None, true));
    }
    #[test]
    fn what_can_be_opened_is_lit_and_its_line_is_not() {
        let (mut p, mut t, _) = thinks();
        qingqi::design::set_motion(false);
        // How often each colour is there with the pointer at this place.
        let seen = |p: &mut Place, t: &[Turn], at: Option<(f32, f32)>| {
            p.p.begin(p.w, p.h);
            let (mut v, f) = p.view();
            v.pointer = at;
            f.went = None;
            f.draw(&mut v, t);
            let mut m = std::collections::BTreeMap::new();
            for q in &p.p.quads { *m.entry(q.color).or_insert(0) += 1; }
            m
        };
        let find = |p: &Place, body: bool| { let s = p.flow.seen.iter().find(|s| if body { matches!(s.chunk.fold, Fold::Body(_) | Fold::Shut(_)) } else { s.chunk.sub == 1 }).unwrap(); (s.x + 60.0, s.y + if body { 30.0 } else { 8.0 }) };
        // Open: what's read stays as it is, and only what it's called is brighter.
        let read = |p: &Place| { let y = p.flow.seen.iter().find(|s| matches!(s.chunk.fold, Fold::Body(_))).unwrap().y; p.p.quads.iter().filter(|q| q.rect[1] > y).map(|q| q.color).collect::<Vec<_>>() };
        let (none, below) = (seen(&mut p, &t, None), read(&p));
        let on = { let at = find(&p, true); seen(&mut p, &t, Some(at)) };
        assert!(none != on && below.len() > 200 && read(&p) == below);
        wide(&mut p, &mut t, false);
        p.calm(&t);
        let none = seen(&mut p, &t, None);
        // A preview is faint, and as light as a title is otherwise while it's lit.
        let (faint, dim) = (p.tone.faint, p.tone.dim);
        let of = |m: &std::collections::BTreeMap<[u8; 4], i32>, c: [u8; 4]| m.get(&c).copied().unwrap_or(0);
        assert!(of(&none, faint) > 200);
        // Closed: both are, from wherever.
        for body in [true, false] {
            let at = find(&p, body);
            let on = seen(&mut p, &t, Some(at));
            assert!(of(&on, faint) < 50 && of(&on, dim) > of(&none, dim) + 200, "{body} {none:?} {on:?}");
            assert!(none.contains_key(&p.tone.rail) && on.get(&p.tone.rail) == none.get(&p.tone.rail));
            // While it goes by nothing is.
            p.p.begin(p.w, p.h);
            let (mut v, f) = p.view();
            (v.pointer, f.went) = (Some(at), Some(Instant::now()));
            f.draw(&mut v, &t);
            assert_eq!(p.p.quads.iter().filter(|q| q.color == faint).count() as i32, of(&none, faint));
        }
    }
    #[test]
    fn a_thought_is_never_there_twice() {
        let end = "这一段很长，要占好几行。".repeat(9);
        for (text, still) in [("一句。\n\n- 甲\n- **乙**\n\n两句。".to_owned(), true), (format!("{}{end}", "- 列表里的一项\n".repeat(14)), false), (format!("{}{end}", "前面的一段。\n\n".repeat(200)), false)] {
            let mut p = Place::new();
            p.look.n.think = 10.0;
            qingqi::design::set_motion(true);
            let mut t = vec![turn(0, "说")];
            if let Part::Steps { v, open, .. } = &mut t[0].parts[0] { *open = Some(true); v.truncate(1); (v[0].kind, v[0].text, v[0].command) = (crate::talk::Kind::Think, text, String::new()); }
            let is = |s: &Seen| matches!(s.chunk.fold, Fold::Body(_) | Fold::Shut(_));
            // Where the last line of it is, as it's drawn.
            let last = |s: &Seen| s.y + s.chunk.puts.iter().filter_map(|p| if let Put::Text { at, rich, .. } = p { Some(at[1] + rich.top(rich.rows() - 1)) } else { None }).fold(f32::MIN, f32::max);
            // Until nothing moves.
            let rest = |p: &mut Place, t: &[Turn]| for _ in 0..400 { p.draw(t); if p.flow.born.is_empty() && !p.flow.folds.values().any(|f| f.0.moving()) { break; } std::thread::sleep(Duration::from_millis(4)); };
            p.flow.follow(false);
            rest(&mut p, &t);
            for wide in [true, false] {
                let s = p.flow.seen.iter().find(|s| is(s)).unwrap();
                let (from, below, all) = (last(s), s.clip[3].min(s.y + s.chunk.h) - last(s), s.chunk.h < p.flow.most);
                if let Part::Steps { v, .. } = &mut t[0].parts[0] { v[0].open = wide; }
                t[0].touch();
                let mut n = 0;
                while n < 400 {
                    p.draw(&t);
                    assert_eq!(p.flow.seen.iter().filter(|s| is(s)).count(), 1, "{wide}");
                    let s = p.flow.seen.iter().find(|s| is(s)).unwrap();
                    assert_eq!(s.shown, 1.0);
                    if still { assert!((last(s) - from).abs() < 1.5, "{} {from}", last(s)); }
                    // Whatever is below it stays as far below its end, as long as all of it can be in sight.
                    if all && s.chunk.h < p.flow.most && !still && s.clip[3] < p.h - 120.0 { let now = s.clip[3].min(s.y + s.chunk.h) - last(s); assert!((now - below).abs() < 1.5, "{now} {below} {n} {wide} {:?} {} {} {}", s.clip, s.y, s.chunk.h, s.chunk.tail.is_some()); }
                    n += 1;
                    if !p.flow.folds.values().any(|f| f.0.moving()) { break; }
                    std::thread::sleep(Duration::from_millis(4));
                }
                assert!(n > 2 && n < 400, "{n}");
                rest(&mut p, &t);
            }
        }
    }
    #[test]
    fn what_is_closed_stays_in_sight() {
        let mut p = Place::new();
        let mut t = vec![turn(0, "说"), turn(1, "说")];
        if let Part::Steps { v, open, .. } = &mut t[0].parts[0] { *open = Some(true); v[0].open = true; v[0].text = "一行\n\n".repeat(200); }
        p.calm(&t);
        let key = t[0].key;
        let step = |p: &Place, n: u32| p.flow.seen.iter().find(|s| s.turn == key && s.chunk.part == 1 && s.chunk.sub == n * 3 + 1).map(|s| s.y);
        p.flow.stay();
        p.flow.scroll.to(1500.0);
        p.draw(&t);
        assert_eq!(step(&p, 0), None);
        let mut o = t.clone();
        if let Part::Steps { v, .. } = &mut o[0].parts[0] { v[0].open = false; }
        o[0].touch();
        p.flow.opened(t[0].key, Act::Step(0, 0), false);
        p.calm(&o);
        let y = step(&p, 0).unwrap();
        assert!((y - ROOM).abs() < 2.0 || p.flow.away() < 1.0 || p.flow.scroll.at < 1.0, "{y}");
        // Opened near the lower edge it stays there.
        p.flow.scroll.to((p.flow.scroll.at + y - 250.0).max(0.0));
        p.draw(&o);
        let y = step(&p, 0).unwrap();
        t[0].touch();
        t[0].touch();
        p.flow.opened(t[0].key, Act::Step(0, 0), true);
        p.calm(&t);
        assert_eq!(step(&p, 0), Some(y));
    }
    #[test]
    fn stops_where_the_answer_begins() {
        let mut p = Place::new();
        let mut t = vec![turn(0, SAID), turn(1, "短")];
        p.flow.follow(false);
        p.busy = true;
        p.calm(&t);
        assert!(p.flow.away() < 1.0);
        t[1].parts[1] = Part::Say("很长\n\n".repeat(60));
        t[1].touch();
        p.calm(&t);
        let first = p.flow.seen.iter().find(|s| s.chunk.answer).unwrap().y;
        assert!(p.flow.away() > 500.0 && (first - ROOM - 2.0).abs() < 1.5, "{first}");
        // It stays when it's over, and goes on when that's wanted: as far as it's scrolled, or to the end.
        p.busy = false;
        t[1].touch();
        p.calm(&t);
        assert!(p.flow.away() > 500.0);
        let at = p.flow.scroll.at;
        p.flow.page(0.5);
        p.calm(&t);
        assert!(p.flow.scroll.at > at + 100.0 && p.flow.away() > 24.0 && !p.flow.stick, "{at} {}", p.flow.scroll.at);
        p.flow.follow(true);
        p.calm(&t);
        assert!(p.flow.away() < 1.0);
    }
    #[test]
    fn all_of_it_can_be_copied() {
        let mut p = Place::new();
        let t = vec![turn(0, SAID), turn(1, "完")];
        p.calm(&t);
        p.flow.all(&t);
        assert_eq!(p.copy(&t), "问题 0\n\n看看 · 1 个工具 · 1 个错误 · 2s\n\n# 一\n\n第一段，很 重 要。\n\n- 甲\n- 乙\n\nfn a() {}\n\na\tb\n1\t2\n\n12:00\n\n问题 1\n\n看看 · 1 个工具 · 1 个错误 · 2s\n\n完\n\n12:00");
        // A part of it, in either direction.
        p.flow.sel = Some(((t[1].key, 2u64 << 40, 3), (t[0].key, 2 << 40 | 1 << 20, 9)));
        assert_eq!(p.copy(&t), "，很 重 要。\n\n- 甲\n- 乙\n\nfn a() {}\n\na\tb\n1\t2\n\n12:00\n\n问题 1\n\n看看 · 1 个工具 · 1 个错误 · 2s\n\n完");
    }
    #[test]
    fn a_link_alone_becomes_a_card() {
        let dir = std::env::temp_dir().join(format!("flow-cards-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        let url = |n: usize| format!("https://a{n}.net/x");
        let keep = |n: usize| crate::cards::keep(&dir, &url(n), &format!("Title {n}"), "What it's about, at some length, so that there's more than one line of it in a window that isn't very wide. ");
        for n in 0..6 { keep(n); }
        let text = |n: usize| (0..n).map(|i| format!("第 {i} 段文字。\n\n")).collect::<String>();
        let t = |s: String| vec![{ let mut t = turn(0, &s); t.parts.remove(0); t }];
        let cards = |p: &Place| p.flow.seen.iter().filter(|s| s.chunk.puts.iter().any(|q| matches!(q, Put::Text { rich, .. } if rich.things().iter().any(|t| matches!(t.what, crate::rich::What::Card(_)))))).count();
        let place = || { let mut p = Place::new(); p.pics.cards = Cards::new(dir.clone(), None); p };
        let mut p = place();
        p.h = 2000.0;
        // Three, each address once, and neither in a list nor in a quote nor within a sentence. What was written down before is there at once.
        let all = t(format!("{}\n\n[甲]({})\n\n{}\n\n{}\n\n{}\n\n- {}\n\n> {}\n\n看 {} 就行\n\n完", url(0), url(1), url(0), url(2), url(3), url(4), url(4), url(5)));
        p.draw(&all);
        assert_eq!(cards(&p), 3);
        // What's taken of it is the link as it was written, and a press goes where that does.
        p.flow.all(&all);
        let said = p.copy(&all);
        assert!(said.starts_with(&format!("问题 0\n\n{}\n\n甲\n\n{}\n\n", url(0), url(0))), "{said}");
        let y = p.flow.seen.iter().find(|s| s.chunk.full).unwrap().y;
        assert_eq!(p.flow.link(100.0, y + 60.0).map(|l| l.0.to_owned()), Some(url(0)));
        // One by itself is copied as where it leads, whatever it's called.
        for s in [url(1), format!("[甲]({})", url(1))] {
            let (mut p, t) = (place(), t(format!("前面\n\n{s}\n\n后面")));
            p.draw(&t);
            let c = p.flow.seen.iter().find(|s| s.chunk.full).unwrap().chunk.clone();
            let Put::Text { ord, .. } = c.puts[0] else { panic!() };
            p.flow.sel = Some(((t[0].key, ord, 0), (t[0].key, ord, usize::MAX)));
            assert_eq!(p.copy(&t), url(1));
            p.flow.sel = Some(((t[0].key, 0, 0), (t[0].key, ord, usize::MAX)));
            assert!(p.copy(&t).ends_with(if s.starts_with('[') { "前面\n\n甲" } else { &s }));
        }
        // It's the same page wherever in it a link points.
        let mut p = place();
        p.draw(&t(format!("{}#a\n\n甲\n\n{}#b\n\n乙\n\n{}", url(0), url(0), url(0))));
        assert_eq!(cards(&p), 1);
        // While the answer is written there's none, whatever comes after the link, and nobody is asked about it.
        for (n, end) in [(1, true), (30, true), (30, false)] {
            let mut p = place();
            p.busy = true;
            let (long, out) = (t(format!("{}{}\n\n{}", text(n), url(0), text(if end { 40 } else { 5 }))), t(format!("{}{}\n\n{}", text(n), url(7), text(3))));
            p.calm(&out);
            assert_eq!((cards(&p), p.pics.cards.was_asked(&url(7))), (0, false));
            p.calm(&long);
            assert_eq!((cards(&p), p.pics.cards.was_asked(&url(0))), (0, false));
            if !end { p.flow.stay(); }
            let rows = |p: &Place| p.flow.seen.iter().map(|s| ((s.chunk.part, s.chunk.sub), s.y)).collect::<HashMap<_, _>>();
            let was = rows(&p);
            p.busy = false;
            // Then it's there where nobody looks, and what's read stays where it is.
            for _ in 0..5 { p.draw(&long); for (n, y) in &was { let now = rows(&p).get(n).copied(); assert!(now.is_some_and(|b| (b - y).abs() < 0.01), "{n:?} {y} {now:?}"); } }
            assert!(p.pics.cards.was_asked(&url(0)));
            assert_eq!(p.flow.sheets.values().any(|s| s.chunks.iter().any(|c| c.full)), end, "{n}");
        }
        // What comes later than the text moves nothing that's seen, wherever the link is and whether the end is followed or not.
        let turns = t(format!("{}{}\n\n{}", text(30), url(9), text(30)));
        for (name, end, far) in [("in sight", false, false), ("in sight at the end", true, false), ("above", false, true), ("above the end", true, true)] {
            std::fs::remove_dir_all(&dir).ok();
            let turns = if end { t(format!("{}{}\n\n{}", text(30), url(9), text(5))) } else { turns.clone() };
            let mut p = place();
            p.calm(&turns);
            let sign = |p: &Place| p.flow.seen.iter().find(|s| s.chunk.card.is_some()).map(|s| s.y);
            if end { assert!(p.flow.stick && sign(&p).is_some()); } else { for y in (0..4000).step_by(8) { p.flow.stay(); p.flow.scroll.to(y as f32); p.draw(&turns); if sign(&p).is_some_and(|y| y < 100.0) { break; } } assert!(sign(&p).is_some()); }
            let rows = |p: &Place| p.flow.seen.iter().map(|s| ((s.chunk.part, s.chunk.sub), s.y)).collect::<HashMap<_, _>>();
            let turns = if far {
                // It goes out of sight at the top before anything is known of it.
                if end { let t = t(format!("{}{}\n\n{}", text(30), url(9), text(40))); p.calm(&t); t } else { p.flow.stay(); let at = p.flow.scroll.at; p.flow.scroll.to(at + 200.0); p.calm(&turns); turns }
            } else { turns };
            assert_eq!((sign(&p).is_some(), p.flow.stick), (!far, end), "{name}");
            let (was, total) = (rows(&p), p.flow.scroll.total);
            keep(9);
            p.pics.cards = Cards::new(dir.clone(), None);
            p.pics.cards.recall(&url(9));
            p.flow.again_seen();
            for _ in 0..5 { p.draw(&turns); for (n, y) in &was { let now = rows(&p).get(n).copied(); assert!(now.is_some_and(|b| (b - y).abs() < 0.01), "{name} {n:?} {y} {now:?}"); } }
            assert_eq!((cards(&p), p.flow.scroll.total > total + 50.0), (0, far), "{name}");
            // It's there as soon as one comes back to it, and that's all that's needed for it.
            if !far { p.flow.stay(); let at = p.flow.scroll.at; p.flow.scroll.to(if end { 0.0 } else { at + 1000.0 }); p.calm(&turns); assert!(p.flow.scroll.total > total + 50.0); p.flow.scroll.to(at); p.calm(&turns); }
            else { p.flow.stay(); let at = p.flow.scroll.at; p.flow.scroll.to(at - if end { 1000.0 } else { 200.0 }); p.calm(&turns); }
            assert!(p.flow.sheets.values().any(|s| s.chunks.iter().any(|c| c.full)), "{name}");
        }
        // With nothing below it there's nothing that it could move. Whoever follows the end still does.
        for (end, n) in [(true, 1), (true, 30), (false, 30)] {
            std::fs::remove_dir_all(&dir).ok();
            let mut p = place();
            let turns = t(format!("{}{}", text(n), url(9)));
            p.calm(&turns);
            if !end { p.flow.stay(); }
            let rows = |p: &Place| p.flow.seen.iter().take_while(|s| s.chunk.card.is_none()).map(|s| (s.chunk.sub, s.y)).collect::<Vec<_>>();
            let was = rows(&p);
            assert_eq!(cards(&p), 0);
            keep(9);
            p.pics.cards = Cards::new(dir.clone(), None);
            p.pics.cards.recall(&url(9));
            p.flow.again_seen();
            p.calm(&turns);
            assert_eq!((cards(&p), p.flow.stick, p.flow.away() < 1.0), (1, end, end || n == 1));
            if !end { assert_eq!(rows(&p), was); }
        }
        std::fs::remove_dir_all(dir).ok();
    }
    #[test]
    fn steps_open_and_text_is_taken() {
        let clock = Clock::hold();
        let mut p = Place::new();
        let mut t = vec![turn(0, "只有一段话")];
        p.calm(&t);
        let click = |p: &mut Place, x: f32, y: f32| { let mut q = std::mem::replace(&mut p.p, Painter::new("sans-serif")); p.flow.down(&mut q, (x, y), 1, false); p.p = q; p.flow.up(x, y) };
        let y = p.flow.seen.iter().find(|s| s.chunk.part == 1).unwrap().y;
        assert_eq!(click(&mut p, 60.0, y + 10.0), Some((t[0].key, Act::Group(0))));
        let before = p.flow.scroll.total;
        if let Part::Steps { v, open, .. } = &mut t[0].parts[0] { *open = Some(true); v[0].open = true; }
        t[0].touch();
        p.calm(&t);
        assert!(p.flow.scroll.total > before + 80.0);
        // What there is to it is only text. The command is text too, but a press on it alone is one on its step.
        let y = p.flow.seen.iter().find(|s| s.chunk.fold == Fold::Body(0)).unwrap().y + 16.0;
        let step = |n| Some((t[0].key, Act::Step(0, n)));
        // It's closed as soon as no other press can follow.
        let wait = || clock.pass(Duration::from_millis(165));
        assert_eq!((click(&mut p, 80.0, y), p.flow.late()), (None, None));
        wait();
        assert_eq!((p.flow.late(), p.flow.late()), (step(0), None));
        // Or once the pointer goes elsewhere, but a hand isn't quite still.
        assert_eq!((click(&mut p, 80.0, y), p.flow.leaves(82.0, y), p.flow.late()), (None, false, None));
        assert_eq!((p.flow.leaves(90.0, y), p.flow.late(), p.flow.leaves(99.0, y)), (true, step(0), false));
        // Beside the text it's closed at once.
        let x = p.flow.seen.iter().find(|s| s.chunk.fold == Fold::Body(0)).unwrap().x + 4.0;
        assert_eq!((click(&mut p, x, y), p.flow.late()), (step(0), None));
        // A second press takes the word, and then nothing is closed.
        let mut q = Painter::new("sans-serif");
        click(&mut p, 80.0, y);
        p.flow.down(&mut q, (80.0, y), 2, false);
        assert_eq!((p.flow.up(80.0, y), p.flow.has_selection()), (None, true));
        wait();
        assert_eq!(p.flow.late(), None);
        // The next one only lets go of it.
        assert_eq!((click(&mut p, 80.0, y), p.flow.has_selection()), (None, false));
        // Text that's pulled over is only taken.
        p.flow.down(&mut q, (80.0, y), 1, false);
        p.flow.motion(&mut q, 200.0, y);
        assert_eq!((p.flow.up(200.0, y), p.flow.late()), (None, None));
        assert!(p.flow.clear());
        let y = s_y(&p, 1) + 40.0;
        assert_eq!(click(&mut p, 62.0, y), step(1));
        let (x, y) = { let s = p.flow.seen.iter().find(|s| s.chunk.answer).unwrap(); (s.x + 2.0, s.y + 8.0) };
        assert_eq!(click(&mut p, x, y), None);
        p.flow.down(&mut q, (x, y), 3, false);
        p.flow.up(x, y);
        assert_eq!(p.copy(&t), "只有一段话");
        assert!(p.flow.clear() && !p.flow.has_selection());
    }
    fn s_y(p: &Place, n: usize) -> f32 { p.flow.seen.iter().filter(|s| s.chunk.fold == Fold::Steps).nth(n).unwrap().y }
    #[test]
    fn what_is_closed_is_not_copied() {
        let mut p = Place::new();
        let mut t = vec![turn(0, "完")];
        for on in [true, false] {
            if let Part::Steps { v, open, .. } = &mut t[0].parts[0] { *open = Some(true); v[0].open = on; v[0].command = "1\n2\n3\n4\n5".into(); }
            t[0].touch();
            p.calm(&t);
            p.flow.all(&t);
            let c = p.copy(&t);
            assert_eq!((c.contains("1\n2\n3\n4\n5\n"), c.contains("4\n"), c.contains("two"), c.contains("1\n2\n3\n")), (on, on, on, true), "{c}");
        }
    }
    /// It needs things to move, which goes for all of the program: `cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn nothing_jumps() {
        let mut p = Place::new();
        qingqi::design::set_motion(true);
        (p.busy, p.h) = (true, 900.0);
        let think = |s: State| Step { text: "想了很多。\n".repeat(20), command: String::new(), ..step(Kind::Think, "", s) };
        let mut t = vec![turn(0, SAID), Turn::user("问", vec![])];
        t[1].parts = vec![Part::Steps { v: vec![think(State::Done), step(Kind::Command, "看", State::Done), think(State::Done)], open: None, span: (0.0, 0.0) }];
        let most = |p: &mut Place, t: &[Turn], what: &str| {
            let h = |p: &Place| p.flow.sheets[&t[1].key].h;
            let (from, mut was, mut jump) = (h(p), h(p), 0f32);
            for _ in 0..150 { p.draw(t); jump = jump.max((h(p) - was).abs()); was = h(p); std::thread::sleep(Duration::from_millis(5)); }
            println!("{what}: {from} -> {was}, at most {jump} in a frame");
            assert!(jump < (from - was).abs().max(60.0) * 0.5, "{what}: {jump}");
            assert!(!p.flow.folds.values().any(|f| f.0.moving()) && p.flow.born.is_empty());
        };
        for _ in 0..200 { p.draw(&t); std::thread::sleep(Duration::from_millis(3)); }
        for on in [true, false] {
            if let Part::Steps { v, .. } = &mut t[1].parts[0] { v[0].open = on; }
            t[1].touch();
            most(&mut p, &t, if on { "a thought opens" } else { "it closes" });
        }
        t[1].parts.push(Part::Say("好".into()));
        t[1].touch();
        most(&mut p, &t, "the answer begins");
        p.busy = false;
        t[1].touch();
        most(&mut p, &t, "it's over");
        assert!(p.draw(&t).is_none_or(|d| d > Duration::ZERO));
    }
    #[test]
    fn everything_there_can_be() {
        let mut p = Place::new();
        let mut a = Turn::user("", vec![File { name: "a.png".into(), picture: true, src: None }, File { name: "很长的名字".repeat(20), picture: false, src: None }]);
        a.parts = vec![Part::Note { how: crate::talk::Tell::Busy, text: "正在压缩".into(), id: "1".into() }, Part::User("再问".into(), vec![]), Part::Steps { v: vec![Step { since: Some(Instant::now()), took: None, text: "想\n".repeat(50), ..step(Kind::Think, "", State::Runs) }, Step { open: true, text: "很长\n".repeat(500), ..step(Kind::Agent, "派出", State::Done) }, step(Kind::Wait, "等", State::Cut), step(Kind::Other, "搜", State::Prepares)], open: Some(true), span: (0.0, 0.0) }];
        a.fail = Some(crate::talk::Fail { class: "auth".into(), title: "密钥无效".into(), about: "401\n...".into() });
        let b = Turn::new(From::Woke(vec!["构建完成".into(), "测试完成".into()]));
        for w in [60.0, 200.0, 700.0, 2000.0] { for h in [1.0, 100.0, 900.0] { (p.w, p.h, p.busy) = (w, h, h > 100.0); for _ in 0..3 { p.draw(&[a.clone(), b.clone()]); } p.draw(&[]); } }
        // Something turns, so it's drawn again before long.
        (p.w, p.h, p.busy) = (700.0, 900.0, false);
        p.flow.follow(true);
        assert!(p.draw(&[a]).is_some_and(|d| d <= Duration::from_millis(1000)));
    }
    #[test]
    fn a_step_shows_its_picture_and_more_of_it_once_it_is_open() {
        let mut p = Place::new();
        p.dir = std::env::temp_dir().join(format!("lmd-flow-{}", std::process::id()));
        std::fs::create_dir_all(&p.dir).unwrap();
        std::fs::write(p.dir.join("a.svg"), "<svg width='800' height='400'/>").unwrap();
        let mut t = turn(1, "好");
        let mut s = step(Kind::View, "查看", State::Done);
        (s.command, s.text, s.pics) = (String::new(), "<svg/>".into(), vec!["a.svg".into(), "no.png".into()]);
        t.parts[0] = Part::Steps { v: vec![s], open: Some(true), span: (0.0, 0.0) };
        t.parts[1] = Part::Say("![图](a.svg)\n\n![远](https://a.b/c.png)\n\n![没有](no.png)".into());
        let v = |p: &Place| p.flow.seen.iter().flat_map(|s| &s.chunk.puts).filter_map(|q| if let Put::Shot { at, .. } = q { Some((at[2], at[3])) } else { None }).collect::<Vec<_>>();
        p.h = 4000.0;
        p.calm(std::slice::from_ref(&t));
        // It's small in the steps, and as large as there's room for in the answer.
        assert_eq!(v(&p), [(240.0, 120.0), (640.0, 320.0)]);
        if let Part::Steps { v, .. } = &mut t.parts[0] { v[0].open = true; }
        t.touch();
        p.calm(std::slice::from_ref(&t));
        assert_eq!(v(&p), [(616.0, 308.0), (640.0, 320.0)]);
        let acts: Vec<_> = p.flow.seen.iter().flat_map(|s| &s.chunk.hits).map(|h| h.act.clone()).collect();
        assert!(acts.contains(&Act::Fetch("https://a.b/c.png".into())) && acts.contains(&Act::Show(p.dir.join("a.svg"))) && !acts.contains(&Act::Fetch("no.png".into())));
        std::fs::remove_dir_all(&p.dir).ok();
    }
}
