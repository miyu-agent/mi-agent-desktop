//! The conversation in its place: which turns are laid out, how far it's scrolled and what it follows, what's selected, and what's under the pointer.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use qingqi::area::word;
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::window::Cursor;

use crate::look::{Look, Set, Tone, a};
use crate::page::{self, Act, Chunk, Put, Way};
use crate::rich::Rich;
use crate::signs::{Signs, TURN, TURNS};
use crate::talk::{From, Part, Turn};

/// A turn that's laid out, or how high it was. `of` is what that depends on.
#[derive(Default)]
struct Sheet { of: Option<(u32, bool, bool, u32)>, chunks: Vec<Rc<Chunk>>, /** In pixels, with what's below it. */ h: f32 }
/// A place in the text: which turn, which text in it, and which byte.
type Spot = (u32, u64, usize);
/// A part that's in sight, where, and what's to be seen of it. In pixels.
struct Seen { turn: u32, chunk: Rc<Chunk>, x: f32, y: f32, clip: [f32; 4], shown: f32 }
/// What the pointer has hold of.
enum Held { Bar(f32), Pane(u64, f32), /** Text, from here on, and what a press alone does. */ Text(Option<(u32, Act)>), Press(u32, Act) }

/// What the conversation looks like now. Whenever that changes all is laid out again.
#[derive(Clone, PartialEq)]
struct Of { w: f32, k: f32, look: Look, tone: Tone, set: Set }

pub struct View<'a> { pub p: &'a mut Painter, pub k: f32, /** In points. */ pub rect: [f32; 4], pub look: &'a Look, pub tone: &'a Tone, pub set: &'a Set, pub signs: &'a Signs, /** The last turn is still going on. */ pub busy: bool, /** It waits before it tries again. */ pub waits: bool, pub pointer: Option<(f32, f32)> }

pub struct Flow {
    sheets: HashMap<u32, Sheet>, of: Option<Of>, epoch: u32, pub scroll: Scroll,
    /** It stays with the newest. */ stick: bool, /** But not past the beginning of the answer. */ hold: bool, /** There's something new below. */ pub fresh: bool,
    /** The turn at the top, how far it's scrolled out, in pixels, and where everything was then, in points. */ anchor: Option<(u32, f32, f32)>, /** Where to go next. */ goal: Option<u32>, up: bool, last: Option<Instant>,
    folds: HashMap<(u32, u32), qingqi::way::Way>, panes: HashMap<u64, Scroll>, seen: Vec<Seen>, rect: [f32; 4], k: f32,
    sel: Option<(Spot, Spot)>, held: Option<Held>, at: (f32, f32), born: Instant, moving: bool, /** What's lit: which part, and which of what can be pressed in it. */ lit: Option<(usize, Option<usize>)>,
}
impl Default for Flow { fn default() -> Self { Flow { sheets: HashMap::new(), of: None, epoch: 0, scroll: Scroll::default(), stick: true, hold: false, fresh: false, anchor: None, goal: None, up: false, last: None, folds: HashMap::new(), panes: HashMap::new(), seen: vec![], rect: [0.0; 4], k: 1.0, sel: None, held: None, at: (0.0, 0.0), born: Instant::now(), moving: false, lit: None } } }

/// How long something has been going on, in whole seconds.
pub fn clock(s: u64) -> String { if s < 60 { format!("{s}s") } else if s < 3600 { format!("{}m {}s", s / 60, s % 60) } else { format!("{}h {}m", s / 3600, s / 60 % 60) } }
/// Which of its pictures a sign that turns shows, and how long until the next one.
pub fn turning(since: Instant) -> (u32, Duration) { let (ms, one) = (since.elapsed().as_millis() as u32, TURN / TURNS); (ms / one % TURNS, Duration::from_millis((one - ms % one) as u64)) }
fn sooner(a: &mut Option<Duration>, d: Duration) { *a = Some(a.map_or(d, |a| a.min(d))); }

/// Room between what's written and the sides, in points.
fn side(w: f32) -> f32 { if w < 600.0 { 18.0 } else { 30.0 } }
const TOP: f32 = 16.0;
const END: f32 = 26.0;
const BELOW: f32 = 30.0;
/// Laying out what isn't in sight yet may take this long in a frame.
const SPARE: Duration = Duration::from_millis(6);

impl Flow {
    // ---------- Where it is ----------

    /// Follows the newest from now on: up to where the answer begins, or all the way.
    pub fn follow(&mut self, all: bool) { (self.stick, self.hold, self.fresh, self.up) = (true, !all, false, false); }
    pub fn follows(&self) -> bool { self.stick }
    /// Goes to a turn.
    pub fn go(&mut self, key: u32) { (self.goal, self.stick, self.hold) = (Some(key), false, false); }
    /// What was pressed stays where it is.
    pub fn stay(&mut self) { (self.stick, self.hold) = (false, false); }
    /// It's on its way somewhere, and not only a part of it looks different.
    pub fn moves(&self) -> bool { self.moving }
    /// How far it is to the end, in points.
    pub fn away(&self) -> f32 { self.scroll.most() - self.scroll.at }
    /// What's before it may be wanted soon.
    pub fn is_near_top(&self) -> bool { self.scroll.at < 200.0 && !self.stick }
    pub fn has(&self, x: f32, y: f32) -> bool { let r = self.rect; x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] }
    fn moved(&mut self, by: f32) { if by < 0.0 { (self.stick, self.hold) = (false, false); } else if by > 0.0 && !self.stick { self.up = true; } }
    pub fn wheel(&mut self, dy: f32, wheel: bool, end: bool) {
        // A place that scrolls by itself comes first, as long as there's more in it.
        let (x, y) = (self.at.0 * self.k, self.at.1 * self.k);
        let pane = self.seen.iter().find_map(|s| s.chunk.puts.iter().find_map(|p| if let Put::Pane { at, id, .. } = p { inside(s.on(*at), s.clip, x, y).then_some(*id) } else { None }));
        if let Some(p) = pane.and_then(|i| self.panes.get_mut(&i)) && (end || dy < 0.0 && p.at > 0.0 || dy > 0.0 && p.at < p.most()) { p.wheel(dy, wheel, end); return; }
        self.scroll.wheel(dy, wheel, end);
        self.moved(dy);
    }
    /// By so many points, or by pages.
    pub fn page(&mut self, by: f32) { let to = self.scroll.at + by * (self.scroll.view - 60.0); self.scroll.to(to); self.moved(by); }
    pub fn top(&mut self) { self.scroll.to(0.0); self.moved(-1.0); }

    // ---------- Laying it out ----------

    fn lay(&mut self, v: &mut View, t: &Turn, last: bool) -> bool {
        let of = Some((t.age, v.busy && last, v.waits && last, self.epoch));
        let s = self.sheets.entry(t.key).or_default();
        if s.of == of { return false; }
        let live = v.busy && last;
        for (i, p) in t.parts.iter().enumerate() {
            if !matches!(p, Part::Steps { .. }) { continue; }
            let open = page::is_open(t, i, live, v.set) as u8 as f32;
            self.folds.entry((t.key, i as u32)).or_insert_with(|| qingqi::way::Way::new(open, v.look.n.fold * v.look.n.motion / 1000.0)).go(open);
        }
        let old = if s.of.is_some_and(|o| o.3 == self.epoch) { std::mem::take(&mut s.chunks) } else { vec![] };
        let folds = &self.folds;
        let shown = |i: usize| folds.get(&(t.key, i as u32)).is_some_and(|f| f.end() > 0.0 || f.moving());
        s.chunks = page::turn(&mut Way { p: v.p, k: v.k, w: self.of.as_ref().unwrap().w, look: v.look, tone: v.tone, set: v.set }, t, live, v.waits && last, shown, &old);
        s.of = of;
        true
    }
    /// How high it is by now, with its steps as far open as they are.
    fn high(&self, key: u32, k: f32) -> f32 {
        let s = &self.sheets[&key];
        s.chunks.iter().map(|c| c.h * self.open(key, c)).sum::<f32>() + BELOW * k
    }
    fn open(&self, key: u32, c: &Chunk) -> f32 { if c.folds { self.folds.get(&(key, c.part - 1)).map_or(1.0, |f| f.now()) } else { 1.0 } }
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
        let wide = r[2].min(v.look.n.column);
        let of = Of { w: ((wide - side(wide) * 2.0).max(60.0) * k).round(), k, look: *v.look, tone: *v.tone, set: v.set.clone() };
        if self.of.as_ref() != Some(&of) { self.epoch += 1; self.of = Some(of); }
        let w = self.of.as_ref().unwrap().w;
        (self.rect, self.k) = (r, k);
        let left = ((r[0] + (r[2] - w / k) / 2.0) * k).round();
        let n = turns.len();

        // What was at the top stays there, whatever happens above it. Then it goes where it's told to.
        self.moving = self.scroll.glide();
        if self.moving { sooner(&mut next, Duration::ZERO); }
        let by = self.anchor.map_or(0.0, |a| self.scroll.at - a.2);
        let mut hs: Vec<f32> = turns.iter().map(|t| self.sheets.get(&t.key).filter(|s| s.h > 0.0).map_or_else(|| Flow::guess(t, w, k), |s| s.h)).collect();
        let (top, end, view) = (TOP * k, END * k, r[3] * k);
        let place = |hs: &[f32], i: usize| top + hs[..i].iter().sum::<f32>();
        let mut at = self.scroll.at * k;
        for _ in 0..6 {
            at = if self.stick || self.anchor.is_none() { f32::MAX } else if let Some(i) = self.goal.and_then(|g| turns.iter().position(|t| t.key == g)) { place(&hs, i) - top }
                else { let a = self.anchor.unwrap(); turns.iter().position(|t| t.key == a.0).map_or(self.scroll.at * k, |i| place(&hs, i) + a.1 + by * k) };
            let most = (place(&hs, n) + end - view).max(0.0);
            let from = at.clamp(0.0, most);
            // Where it's going to be, and where it still is while it gets there.
            let from = if self.stick { from.min(self.scroll.at * k) } else { from };
            let (mut y, mut same) = (top, true);
            for (i, t) in turns.iter().enumerate() {
                if y + hs[i] >= from - view * 0.3 && y <= from.max(most * self.stick as u8 as f32) + view * 1.3 || i + 1 == n {
                    self.lay(v, t, i + 1 == n);
                    let h = self.high(t.key, k);
                    self.sheets.get_mut(&t.key).unwrap().h = h;
                    if (h - hs[i]).abs() > 0.01 { hs[i] = h; same = false; }
                }
                y += hs[i];
            }
            if same { break; }
        }
        self.goal = None;
        // Others get their turn as long as there's time.
        for (i, t) in turns.iter().enumerate().rev() {
            if self.sheets.get(&t.key).is_some_and(|s| s.of.is_some_and(|o| o.3 == self.epoch)) { continue; }
            if now.elapsed() > SPARE { sooner(&mut next, Duration::ZERO); break; }
            self.lay(v, t, i + 1 == n);
            let h = self.high(t.key, k);
            let s = self.sheets.get_mut(&t.key).unwrap();
            (s.h, s.chunks) = (h, vec![]);
            // It's known how high it is, and it's laid out again once it's in sight.
            if let Some(o) = &mut s.of { o.0 = u32::MAX; }
            if !self.stick && self.anchor.is_some_and(|a| turns.iter().position(|t| t.key == a.0).is_some_and(|j| i < j)) { at += h - hs[i]; }
            hs[i] = h;
        }
        let total = (place(&hs, n) + end) / k;
        let was = self.scroll.at;
        self.scroll.view = r[3];
        self.scroll.total = total;
        let most = self.scroll.most();
        if self.stick {
            let mut to = most;
            if self.hold && v.set.stop && let Some(t) = turns.last() {
                // The last answer in the last turn.
                let mut y = place(&hs, n - 1);
                let mut start = None;
                for c in &self.sheets[&t.key].chunks { if c.answer { start = Some(y); } y += c.h * self.open(t.key, c); }
                if let Some(s) = start { to = to.min((s / k - 36.0).max(0.0)); }
            }
            let d = to - was;
            if self.anchor.is_none() || !qingqi::design::motion() || d.abs() < 0.7 || d.abs() > r[3] * 2.0 { self.scroll.at = to.clamp(0.0, most); }
            else { self.scroll.at = (was + d.signum() * (d.abs() * (1.0 - (-dt * 13.0).exp())).max(0.5).min(d.abs())).clamp(0.0, most); sooner(&mut next, Duration::ZERO); }
        } else {
            let to = (at / k).clamp(0.0, most);
            // What was given up by that is only momentum.
            if (to - was).abs() > 0.5 { self.scroll.to(to); }
        }
        if self.up { self.up = false; if self.away() < 24.0 { self.stick = true; } else if next.is_some() { self.up = true; } }
        if self.away() < 40.0 { self.fresh = false; }
        if self.folds.values().any(|f| f.moving()) { sooner(&mut next, Duration::ZERO); }

        // What's in sight.
        let at = (self.scroll.at * k).round();
        let y0 = (r[1] * k).round();
        let clip = [(r[0] * k).round(), y0, ((r[0] + r[2]) * k).round(), ((r[1] + r[3]) * k).round()];
        self.seen.clear();
        self.anchor = None;
        let mut y = y0 + top - at;
        for (i, t) in turns.iter().enumerate() {
            if self.anchor.is_none() && y + hs[i] > y0 { self.anchor = Some((t.key, y0 - y, self.scroll.at)); }
            if y + hs[i] >= clip[1] && y <= clip[3] {
                let mut cy = y;
                let chunks = &self.sheets[&t.key].chunks;
                let mut j = 0;
                while j < chunks.len() {
                    let c = &chunks[j];
                    let f = self.open(t.key, c);
                    // Steps that go together are uncovered together.
                    let len = if c.folds { chunks[j..].iter().take_while(|d| d.folds && d.part == c.part).count() } else { 1 };
                    let all: f32 = chunks[j..j + len].iter().map(|c| c.h).sum();
                    let part = [clip[0], clip[1].max(if f < 1.0 { cy } else { f32::MIN }), clip[2], clip[3].min(if f < 1.0 { cy + all * f } else { f32::MAX })];
                    let mut dy = cy;
                    for c in &chunks[j..j + len] {
                        if f > 0.0 && dy + c.h + BELOW * k >= part[1] && dy <= part[3] { self.seen.push(Seen { turn: t.key, chunk: c.clone(), x: left, y: dy.round(), clip: part, shown: f }); }
                        dy += c.h;
                    }
                    cy += all * f;
                    j += len;
                }
            }
            y += hs[i];
        }
        if self.anchor.is_none() { self.anchor = turns.last().map(|t| (t.key, 0.0, self.scroll.at)); }
        self.paint(v, turns, w, &mut next);
        next
    }

    fn paint(&mut self, v: &mut View, turns: &[Turn], w: f32, next: &mut Option<Duration>) {
        let (k, r) = (v.k, v.rect);
        let old = v.p.clip;
        let hot = v.pointer.filter(|_| !matches!(self.held, Some(Held::Bar(_) | Held::Pane(..)))).map(|(x, y)| (x * k, y * k)).filter(|(x, y)| *x >= r[0] * k && *y >= r[1] * k && *x < (r[0] + r[2]) * k && *y < (r[1] + r[3]) * k);
        // Which of what's selected is where: by the order of the turns.
        let order = |s: Spot| turns.iter().position(|t| t.key == s.0).map(|i| (i, s.1, s.2));
        let sel = self.sel.and_then(|(a, b)| Some((order(a)?, order(b)?))).map(|(a, b)| (a.min(b), a.max(b))).filter(|(a, b)| a != b);
        for s in &self.seen {
            v.p.clip = [old[0].max(s.clip[0]), old[1].max(s.clip[1]), old[2].min(s.clip[2]), old[3].min(s.clip[3])];
            let quads = v.p.quads.len();
            let i = if sel.is_some() { turns.iter().position(|t| t.key == s.turn).unwrap_or(0) } else { 0 };
            let of = |ord: u64, len: usize| within(sel, i, ord, len);
            let on = |q: [f32; 4]| s.on(q);
            // The pointer has to be on it, down to what's below it by itself.
            let over = hot.filter(|(x, y)| *y >= s.clip[1] && *y < s.clip[3] && *x >= s.x - 4.0 * k && *x < s.x + w + 4.0 * k && *y >= s.y && *y < s.y + s.chunk.h);
            let lit = over.and_then(|(x, y)| s.chunk.hits.iter().rposition(|h| inside(s.on(h.at), s.clip, x, y)));
            for (j, h) in s.chunk.hits.iter().enumerate() { if lit == Some(j) && h.over[3] > 0 && h.sign.is_some() { v.p.rect(on(h.at), h.round, h.over); } }
            for q in &s.chunk.puts { match q {
                Put::Text { at, ord, rich, .. } => rich.paint(v.p, s.x + at[0], s.y + at[1], of(*ord, rich.text.len()), v.tone.select),
                Put::Label { at, line, style, color } => v.p.text(line, *style, s.x + at[0], s.y + at[1], *color),
                Put::Fill { at, round, color } => { let q = on(*at); v.p.rect([q[0].round(), q[1].round(), q[2].round().max(1.0), q[3].round().max(1.0)], *round, *color); }
                Put::Sign { at, sign, color } => { let i = v.signs.get(*sign, at[2].round() as u32); v.p.picture(&i, on(*at), *color); }
                Put::Spin { at, color } => { let (n, d) = turning(self.born); let i = v.signs.spin(n, at[2].round() as u32); v.p.picture(&i, on(*at), *color); if qingqi::design::motion() { sooner(next, d); } }
                Put::Clock { at, since, style, color } => { let l = v.p.line(&clock(since.elapsed().as_secs()), *style); v.p.text(&l, *style, s.x + at[0], s.y + at[1], *color); sooner(next, Duration::from_millis(1000 - since.elapsed().as_millis() as u64 % 1000)); }
                Put::Pane { at, id, ord, rich } => {
                    let q = on(*at);
                    let o = self.panes.entry(*id).or_default();
                    o.fit(at[3] / k, rich.high() / k);
                    if o.glide() { sooner(next, Duration::ZERO); }
                    let c = v.p.clip;
                    v.p.clip = [c[0].max(q[0]), c[1].max(q[1]), c[2].min(q[0] + q[2] + 8.0 * k), c[3].min(q[1] + q[3])];
                    rich.paint(v.p, q[0], (q[1] - o.at * k).round(), of(*ord, rich.text.len()), v.tone.select);
                    let held = matches!(self.held, Some(Held::Pane(i, _)) if i == *id);
                    if let Some((top, h)) = o.handle() && (held || over.is_some()) { v.p.rect([(q[0] + q[2] + 3.0 * k).round(), (q[1] + top * k).round(), (5.0 * k).round(), (h * k).round()], 2.5 * k, if held { v.tone.dim } else { a(v.tone.ink, 0.28) }); }
                    v.p.clip = c;
                }
            } }
            for (j, h) in s.chunk.hits.iter().enumerate() {
                let lit = lit == Some(j);
                if lit && h.over[3] > 0 && h.sign.is_none() { v.p.rect(on(h.at), h.round, h.over); }
                if h.shy && over.is_none() { continue; }
                if let Some((sign, at, usual, over)) = &h.sign && let Some(c) = if lit { Some(*over) } else { *usual } { let i = v.signs.get(*sign, at[2].round() as u32); v.p.picture(&i, on(*at), c); }
            }
            if s.shown < 1.0 { for q in &mut v.p.quads[quads..] { q.color[3] = (q.color[3] as f32 * s.shown.powf(0.8)) as u8; } }
        }
        v.p.clip = old;
        // It goes on below, unless that's the end.
        if self.away() > 1.0 {
            let (h, n) = (22.0 * k, 11);
            let y = (r[1] + r[3]) * k - h;
            for i in 0..n { let (a0, a1) = ((y + h * i as f32 / n as f32).round(), (y + h * (i + 1) as f32 / n as f32).round()); v.p.rect([r[0] * k, a0, r[2] * k, a1 - a0], 0.0, a(v.tone.view, (i as f32 + 0.5) / n as f32)); }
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
    /// What there is to say about what's there: a name for it, the words, and where it is in points.
    pub fn hint(&self, x: f32, y: f32) -> Option<(String, &'static str, [f32; 4])> { let (s, h) = self.hit(x * self.k, y * self.k).filter(|h| !h.1.hint.is_empty())?; let r = s.on(h.at); Some((format!("flow-{}-{}-{:?}", s.turn, s.chunk.part, h.act), h.hint, r.map(|v| v / self.k))) }
    /// Which part a point in points is on, and what of it can be pressed there.
    fn over(&self, x: f32, y: f32) -> Option<(usize, Option<usize>)> {
        let (x, y) = (x * self.k, y * self.k);
        let w = self.of.as_ref()?.w;
        let i = self.seen.iter().position(|s| x >= s.x - 4.0 * self.k && x < s.x + w + 4.0 * self.k && y >= s.y.max(s.clip[1]) && y < (s.y + s.chunk.h).min(s.clip[3]))?;
        let s = &self.seen[i];
        Some((i, s.chunk.hits.iter().rposition(|h| inside(s.on(h.at), s.clip, x, y))))
    }
    /// Whether something else is lit when the pointer is there.
    pub fn lights(&mut self, x: f32, y: f32) -> bool {
        let new = self.over(x, y);
        let any = |s: &Flow, l: Option<(usize, Option<usize>)>| l.is_some_and(|(i, _)| s.seen.get(i).is_some_and(|s| !s.chunk.hits.is_empty() || s.chunk.puts.iter().any(|p| matches!(p, Put::Pane { .. }))));
        let changed = new != self.lit && (any(self, new) || any(self, self.lit)) || self.on_bar(x, y) != self.scroll.bar.held();
        self.at = (x, y);
        self.lit = new;
        changed
    }
    pub fn cursor(&self, x: f32, y: f32) -> Cursor {
        if self.on_bar(x, y) || matches!(self.held, Some(Held::Bar(_) | Held::Pane(..))) { return Cursor::Default; }
        let (px, py) = (x * self.k, y * self.k);
        // Right on what can be pressed, and not only on a step or its text.
        let Some((s, h)) = self.over(x, y).map(|(i, h)| (&self.seen[i], h)) else { return Cursor::Default };
        if h.is_some_and(|h| !matches!(s.chunk.hits[h].act, Act::Step(..))) { return Cursor::Pointer; }
        for q in &s.chunk.puts {
            let (rich, at) = match q { Put::Text { rich, at, .. } => (rich, [s.x + at[0], s.y + at[1]]), Put::Pane { rich, at, id, .. } if inside(s.on(*at), s.clip, px, py) => (rich, [s.x + at[0], s.y + at[1] - self.panes.get(id).map_or(0.0, |o| o.at * self.k)]), _ => continue };
            if let Some(l) = rich.on(px - at[0], py - at[1]) { return if l > 0 { Cursor::Pointer } else { Cursor::Text }; }
        }
        if h.is_some() { Cursor::Pointer } else { Cursor::Default }
    }
    pub fn down(&mut self, p: &mut Painter, (x, y): (f32, f32), clicks: u32, extend: bool) {
        self.at = (x, y);
        let (px, py) = (x * self.k, y * self.k);
        if self.on_bar(x, y) { let g = self.scroll.grab(y - self.rect[1]); self.held = Some(Held::Bar(g)); self.drag_bar(y, g); return; }
        let pane = self.seen.iter().find_map(|s| s.chunk.puts.iter().find_map(|q| if let Put::Pane { at, id, .. } = q { let q = s.on(*at); (px >= q[0] + q[2] && px < q[0] + q[2] + 11.0 * self.k && py >= q[1] && py < q[1] + q[3]).then_some((*id, q)) } else { None }));
        if let Some((id, q)) = pane && let Some(o) = self.panes.get_mut(&id) && o.handle().is_some() { let y = (py - q[1]) / self.k; let g = o.grab(y); o.drag(y, g); self.held = Some(Held::Pane(id, g + q[1] / self.k)); return; }
        let act = self.hit(px, py).map(|(s, h)| (s.turn, h.act.clone()));
        let Some((spot, on, link)) = self.text_at(p, px, py) else { self.held = act.map(|a| Held::Press(a.0, a.1)); return };
        let act = link.map(|l| (spot.0, Act::Link(l))).or(act);
        if !on && let Some(a) = act { self.held = Some(Held::Press(a.0, a.1)); return; }
        let old = self.sel;
        self.sel = Some(match (clicks, extend, old) {
            (1, true, Some((a, _))) => (a, spot),
            (1, ..) => (spot, spot),
            (n, ..) => { let r = self.whole(spot, n > 2); ((spot.0, spot.1, r.start), (spot.0, spot.1, r.end)) }
        });
        self.held = Some(Held::Text(act.filter(|_| clicks == 1 && !extend)));
    }
    /// The word there, or all of it.
    fn whole(&self, s: Spot, all: bool) -> Range<usize> {
        self.seen.iter().filter(|c| c.turn == s.0).flat_map(|c| &c.chunk.puts).find_map(|p| match p { Put::Text { ord, rich, .. } | Put::Pane { ord, rich, .. } if *ord == s.1 => Some(if all { rich.text[..s.2].rfind('\n').map_or(0, |i| i + 1)..rich.text[s.2..].find('\n').map_or(rich.text.len(), |i| s.2 + i) } else { word(&rich.text, s.2) }), _ => None }).unwrap_or(s.2..s.2)
    }
    fn drag_bar(&mut self, y: f32, grab: f32) { let was = self.scroll.at; self.scroll.drag(y - self.rect[1], grab); let d = self.scroll.at - was; self.moved(d); }
    /// The pointer is somewhere else. True if that has to be drawn, or looked at again soon.
    pub fn motion(&mut self, p: &mut Painter, x: f32, y: f32) -> bool {
        self.at = (x, y);
        match self.held {
            Some(Held::Bar(g)) => { self.drag_bar(y, g); true }
            Some(Held::Pane(id, g)) => { if let Some(o) = self.panes.get_mut(&id) { o.drag(y, g); } true }
            Some(Held::Text(_)) => {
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
    pub fn is_pulling(&self) -> bool { matches!(self.held, Some(Held::Text(_))) && (self.at.1 < self.rect[1] + 8.0 || self.at.1 > self.rect[1] + self.rect[3] - 8.0) && self.sel.is_some_and(|s| s.0 != s.1) }
    /// The button is up again. What that does, and in which turn.
    pub fn up(&mut self, x: f32, y: f32) -> Option<(u32, Act)> {
        match self.held.take()? {
            Held::Text(act) => if self.sel.is_some_and(|s| s.0 == s.1) { self.sel = None; act } else { None },
            Held::Press(t, a) => self.hit(x * self.k, y * self.k).is_some_and(|(s, h)| s.turn == t && h.act == a).then_some((t, a)),
            _ => None,
        }
    }
    pub fn is_held(&self) -> bool { self.held.is_some() }
    /// Nothing is held or selected any more. True if something was.
    pub fn clear(&mut self) -> bool { self.held = None; self.sel.take().is_some_and(|s| s.0 != s.1) }
    pub fn has_selection(&self) -> bool { self.sel.is_some_and(|s| s.0 != s.1) }

    // ---------- What's selected ----------

    pub fn all(&mut self, turns: &[Turn]) { if let (Some(a), Some(b)) = (turns.first(), turns.last()) { self.sel = Some(((a.key, 0, 0), (b.key, u64::MAX, usize::MAX))); } }
    pub fn copy(&mut self, v: &mut View, turns: &[Turn]) -> String {
        let order = |s: Spot| turns.iter().position(|t| t.key == s.0).map(|i| (i, s.1, s.2));
        let Some((a, b)) = self.sel.and_then(|(a, b)| Some((order(a)?, order(b)?))).map(|(a, b)| (a.min(b), a.max(b))) else { return String::new() };
        let mut out = String::new();
        for (i, t) in turns.iter().enumerate().take(b.0 + 1).skip(a.0) {
            self.lay(v, t, i + 1 == turns.len());
            let mut c: Vec<&Rc<Chunk>> = self.sheets[&t.key].chunks.iter().filter(|c| !c.folds || self.open(t.key, c) > 0.0).collect();
            c.sort_by_key(|c| c.part);
            for c in c { c.copy(|ord, len| within(Some((a, b)), i, ord, len), &mut out); }
        }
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
    pub fn forget(&mut self, turns: &[Turn]) { self.sheets.retain(|k, _| turns.iter().any(|t| t.key == *k)); self.folds.retain(|k, _| turns.iter().any(|t| t.key == k.0)); self.sel = None; }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::{Shade, look, tone};
    use crate::talk::{End, File, Kind, State, Step};

    struct Place { p: Painter, look: Look, tone: Tone, set: Set, signs: Signs, flow: Flow, w: f32, h: f32, busy: bool }
    impl Place {
        fn new() -> Self { qingqi::design::set_motion(false); let set = Set::default(); Place { p: Painter::new("sans-serif"), look: look(set.nums), tone: tone(&qingqi::theme::load(), Shade::Dark), set, signs: Signs::default(), flow: Flow::default(), w: 700.0, h: 400.0, busy: false } }
        fn view(&mut self) -> (View<'_>, &mut Flow) { (View { p: &mut self.p, k: 1.0, rect: [0.0, 0.0, self.w, self.h], look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, busy: self.busy, waits: false, pointer: None }, &mut self.flow) }
        fn draw(&mut self, t: &[Turn]) -> Option<Duration> { self.p.begin(self.w, self.h); let (mut v, f) = self.view(); f.draw(&mut v, t) }
        fn calm(&mut self, t: &[Turn]) { for _ in 0..200 { if self.draw(t).is_none_or(|d| d > Duration::ZERO) { return; } } panic!("never calm") }
        fn copy(&mut self, t: &[Turn]) -> String { let (mut v, f) = self.view(); f.copy(&mut v, t) }
    }
    fn step(kind: Kind, title: &str, state: State) -> Step { Step { id: title.into(), kind, title: title.into(), about: "a.rs".into(), command: "ls -l\nls".into(), text: "one\ntwo".into(), state, since: None, took: Some(1.2), open: false } }
    fn turn(n: usize, said: &str) -> Turn { let mut t = Turn::user(&format!("问题 {n}"), vec![]); t.id = Some(n as i64); t.parts = vec![Part::Steps { v: vec![step(Kind::Command, "看看", State::Done), step(Kind::View, "读", State::Failed)], open: None }, Part::Say(said.into())]; t.end = Some(End { cut: false, line: "12:00".into() }); t }
    const SAID: &str = "# 一\n\n第一段，**很** `重` 要。\n\n- 甲\n- 乙\n\n```rust\nfn a() {}\n```\n\n| a | b |\n|---|---|\n| 1 | 2 |\n";

    #[test]
    fn stays_at_the_end_until_it_is_left() {
        let mut p = Place::new();
        let mut t: Vec<Turn> = (0..5).map(|i| turn(i, SAID)).collect();
        p.calm(&t);
        assert!(p.flow.away() < 1.0 && p.flow.scroll.at > 300.0 && p.flow.follows());
        t.push(turn(5, SAID));
        p.calm(&t);
        assert!(p.flow.away() < 1.0);
        p.flow.page(-0.5);
        p.calm(&t);
        let (at, seen) = (p.flow.scroll.at, p.flow.anchor.unwrap());
        assert!(!p.flow.follows());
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
        assert!(p.flow.follows());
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
        assert!(p.flow.away() > 500.0 && (first - 36.0).abs() < 1.5, "{first}");
        // It stays when it's over, and goes on when that's wanted.
        p.busy = false;
        t[1].touch();
        p.calm(&t);
        assert!(p.flow.away() > 500.0);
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
        assert_eq!(p.copy(&t), "问题 0\n\n# 一\n\n第一段，很 重 要。\n\n- 甲\n- 乙\n\nfn a() {}\n\na\tb\n1\t2\n\n问题 1\n\n完");
        // A part of it, in either direction.
        p.flow.sel = Some(((t[1].key, 2u64 << 40, 3), (t[0].key, 2 << 40 | 1 << 20, 9)));
        assert_eq!(p.copy(&t), "，很 重 要。\n\n- 甲\n- 乙\n\nfn a() {}\n\na\tb\n1\t2\n\n问题 1\n\n完");
    }
    #[test]
    fn steps_open_and_text_is_taken() {
        let mut p = Place::new();
        let mut t = vec![turn(0, "只有一段话")];
        p.calm(&t);
        let click = |p: &mut Place, x: f32, y: f32| { let mut q = std::mem::replace(&mut p.p, Painter::new("sans-serif")); p.flow.down(&mut q, (x, y), 1, false); p.p = q; p.flow.up(x, y) };
        let y = p.flow.seen.iter().find(|s| s.chunk.part == 1).unwrap().y;
        assert_eq!(click(&mut p, 60.0, y + 10.0), Some((t[0].key, Act::Group(0))));
        let before = p.flow.scroll.total;
        if let Part::Steps { v, open } = &mut t[0].parts[0] { *open = Some(true); v[0].open = true; }
        t[0].touch();
        p.calm(&t);
        assert!(p.flow.scroll.total > before + 80.0);
        // The command is text, and a press on it alone is one on its step.
        let s = p.flow.seen.iter().find(|s| s.chunk.folds).unwrap();
        let y = s.y + 40.0;
        assert_eq!(click(&mut p, 60.0, y), None);
        let y = s_y(&p, 1) + 40.0;
        assert_eq!(click(&mut p, 62.0, y), Some((t[0].key, Act::Step(0, 1))));
        let (x, y) = { let s = p.flow.seen.iter().find(|s| s.chunk.answer).unwrap(); (s.x + 2.0, s.y + 8.0) };
        let mut q = Painter::new("sans-serif");
        p.flow.down(&mut q, (x, y), 3, false);
        p.flow.up(x, y);
        assert_eq!(p.copy(&t), "只有一段话");
        assert!(p.flow.clear() && !p.flow.has_selection());
    }
    fn s_y(p: &Place, n: usize) -> f32 { p.flow.seen.iter().filter(|s| s.chunk.folds).nth(n).unwrap().y }
    #[test]
    fn everything_there_can_be() {
        let mut p = Place::new();
        let mut a = Turn::user("", vec![File { name: "a.png".into(), picture: true }, File { name: "很长的名字".repeat(20), picture: false }]);
        a.parts = vec![Part::Note { how: crate::talk::Tell::Busy, text: "正在压缩".into(), id: "1".into() }, Part::User("再问".into()), Part::Steps { v: vec![Step { since: Some(Instant::now()), took: None, text: "想\n".repeat(50), ..step(Kind::Think, "", State::Runs) }, Step { open: true, text: "很长\n".repeat(500), ..step(Kind::Agent, "派出", State::Done) }, step(Kind::Wait, "等", State::Cut), step(Kind::Other, "搜", State::Prepares)], open: Some(true) }];
        a.fail = Some(crate::talk::Fail { class: "auth".into(), title: "密钥无效".into(), about: "401\n...".into() });
        let b = Turn::new(From::Woke(vec!["构建完成".into(), "测试完成".into()]));
        for w in [60.0, 200.0, 700.0, 2000.0] { for h in [1.0, 100.0, 900.0] { (p.w, p.h, p.busy) = (w, h, h > 100.0); for _ in 0..3 { p.draw(&[a.clone(), b.clone()]); } p.draw(&[]); } }
        // Something turns, so it's drawn again before long.
        (p.w, p.h, p.busy) = (700.0, 900.0, false);
        p.flow.follow(true);
        assert!(p.draw(&[a]).is_some_and(|d| d <= Duration::from_millis(1000)));
    }
}
