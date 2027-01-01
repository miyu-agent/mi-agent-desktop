//! The tabs of what's looked at: what was opened, and how to get it once more. The list of files that have changed is beside it, or comes out of a button where there's no room for that.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use qingqi::el::{self, Cut, col, row};
use qingqi::font::Style;
use qingqi::paint::{Painter, Pixels, Quad};

use crate::app::{App, Do, Focus};
use crate::keep::short;
use crate::flow::Flow;
use crate::leaf::{Go, Holds, Leaf, Rows, Step, Whence, ends, join};
use crate::look::{Look, Tone};
use crate::pics::{Seen, Shot};
use crate::panel::{Panel, Tab};
use crate::signs::Sign;
use crate::view::{El, HEAD};
use crate::words::tr;

/// How high the row of tabs is, how much room each has at most, and what's between two.
pub const BAR: f32 = 46.0;
const WIDE: f32 = 190.0;
const GAP: f32 = 2.0;
/// Around the name: what's before it, between it and what closes the tab, that itself, and what's after it.
const AROUND: f32 = 10.0 + 4.0 + 20.0 + 4.0;
/// How wide the list is beside what's open, and from how much room on it's there.
pub const SIDE: f32 = 236.0;
const BESIDE: f32 = 720.0;
/// How wide and how high it is at most when it comes out of its button.
const DROP: (f32, f32) = (340.0, 440.0);
/// No more are open at once in a session. The one that wasn't looked at for the longest time goes first.
const MOST: usize = 50;
/// A second press counts for what was pressed first for so long, wherever that is by then.
const TWICE: Duration = Duration::from_millis(500);

/// One that's open. What's in it isn't kept, only how to get it, and how far it was scrolled.
#[derive(Clone)]
pub struct Open { pub id: u32, pub go: Go, pub name: String, /** So many files are in it, if it has no name of its own. */ pub many: usize, /** Where it's from. */ about: String, /** As it's called in the list, if it's a file there. */ row: Option<String>, /** How far it was scrolled, once it has been seen. */ pub at: Option<f32>, /** It stays. Otherwise the next one from the list takes its place. */ pub kept: bool, /** The page it was opened from. */ pub from: Option<Tab>, used: u32, /** All of its path, or where it's from, the folder that tells it from others of the same name, and how wide its name and all of it are. */ pub said: String, dir: String, named: f32, wide: f32 }
impl Open {
    /// All of its path, or where it's from if it's no file.
    fn hint(&self) -> String { self.go.place().map_or_else(|| join([self.name.clone(), self.about.clone()]), |p| short(&p.to_string_lossy())) }
    /// It's called so in another language. Where it's from is said once it has been got again.
    pub fn renamed(&mut self) { if self.many > 0 { (self.name, self.about) = (tr!("{} 个文件的改动", self.many), String::new()); } }
}
/// What makes it the same thing, however it's looked at: a file that's there has one tab, whether that shows what's in it or how it has changed.
#[derive(PartialEq, Debug)]
enum What<'a> { File(PathBuf), Turn(&'a Whence), In(&'a Path, &'a str, &'a str), Output(&'a str), Link(&'a str) }
impl Go {
    fn what(&self) -> What<'_> {
        match self {
            Go::File { path, .. } => What::File(path.clone()),
            Go::Turn { made, one: Some(i), whence } => made.items.get(*i).map_or(What::Turn(whence), |i| What::File(i.path.clone())),
            Go::Turn { whence, .. } | Go::Session { whence, .. } => What::Turn(whence),
            Go::Git { root, file: Some(f), of, .. } => match &of.commit { None => What::File(root.join(&f.path)), Some(c) => What::In(root, c, &f.path) },
            Go::Git { root, of, .. } => What::In(root, of.commit.as_deref().unwrap_or_default(), ""),
            Go::Changes(r) => What::In(&r.root, "", ""),
            Go::Output(j) => What::Output(j),
            Go::Link { to, .. } => What::Link(to),
        }
    }
    pub fn is(&self, o: &Go) -> bool { match (self.what(), o.what()) { (What::Turn(a), What::Turn(b)) => a.is(b), (a, b) => a == b } }
    /// It's looked at in the same way as well, so that one is where one was in it.
    fn is_like(&self, o: &Go) -> bool {
        self.is(o) && match (self, o) { (Go::Turn { whence: a, .. }, Go::Turn { whence: b, .. }) => a.is(b), (Go::Git { of: a, .. }, Go::Git { of: b, .. }) => a == b, (Go::File { .. } | Go::Turn { .. } | Go::Git { .. }, _) => std::mem::discriminant(self) == std::mem::discriminant(o), _ => true }
    }
    /// Where the file is, if it's one that's there or was.
    pub fn place(&self) -> Option<PathBuf> { match self.what() { What::File(p) => Some(p), What::In(d, _, f) if !f.is_empty() => Some(d.join(f)), _ => None } }
    /// A file as it is, in the folder that's worked in.
    fn file(&self) -> Option<PathBuf> { match self.what() { What::File(p) => Some(p), _ => None } }
}
impl Whence { fn is(&self, o: &Whence) -> bool { (&self.session, self.turn, self.begun) == (&o.session, o.turn, o.begun) } }

/// What the list beside what's open goes by: its rows, how far it's scrolled, the row of what's open, the one the keys are at, where it is, and how it's to look.
type Of = (Rc<Rows>, f32, Option<String>, Option<String>, [f32; 4], f32, Look, Tone);
/// A picture in it: the file, what was in that and how large it's shown, and what it looked like.
pub struct Pic { pub file: PathBuf, pub shot: Option<(Rc<Shot>, f32, f32)>, pub face: Option<Face> }
/// What's shown of a picture, how clear it is, and whether it can't be shown at all.
type Face = (Option<Rc<Pixels>>, f32, bool);
/// That list as it was laid out, and as it was painted: with this under the pointer, which may be pressed, and out of atlases that were still the same then.
pub struct Side { of: Of, e: El, lit: (String, bool), epoch: u32, quads: Vec<Quad>, pics: Vec<Pic> }
impl Panel {
    pub fn now(&self) -> Option<&Open> { let id = self.on?; self.tabs.iter().find(|o| o.id == id) }
    fn now_at(&self) -> Option<usize> { let id = self.on?; self.tabs.iter().position(|o| o.id == id) }
    /// Where going back leads to in the end.
    pub fn from(&self) -> Option<Tab> { self.now()?.from }
    /// How far the one that's shown is scrolled is remembered with its tab.
    pub fn mark(&mut self) { if let Some(at) = self.seen_to() && let Some(i) = self.now_at() { self.tabs[i].at = Some(at); } }
    /// How far down what's shown is. Not if that's still to go somewhere, or goes along with what a command writes.
    fn seen_to(&self) -> Option<f32> { let l = self.leaf.as_ref().filter(|l| !self.late && !matches!(l.holds, Holds::None(_)))?; (!self.flow.aims() && !(self.flow.sticks() && matches!(l.go, Go::Output(_)))).then(|| self.flow.down_to()) }
    /// What's drawn of it is let go of. It's made once more from where it was.
    pub fn anew(&mut self) { if let Some(at) = self.seen_to() { self.flow = Flow::read(at); } }
    /// It's only said why nothing is to be seen.
    pub fn lacks(&self) -> bool { self.on.is_some() && !self.late && self.leaf.as_ref().is_some_and(|l| matches!(l.holds, Holds::None(_))) }
    /// What's left to go back to, and how far down that was.
    fn here(&mut self) -> Option<(Go, Option<f32>)> { self.mark(); self.now().map(|o| (o.go.clone(), o.at)) }
    fn went(&mut self) { if let Some(h) = self.here() { self.was.push(h); if self.was.len() > TRAIL { self.was.remove(0); } } self.next.clear(); }
    /// Shows it. What was there before is only remembered, not kept.
    pub fn look(&mut self, l: Leaf, step: Step) {
        let spot = if let Go::File { spot, .. } = &l.go { spot.clone() } else { None };
        self.sized = None;
        let here = self.here();
        let like = self.tabs.iter().find(|o| o.go.is(&l.go)).filter(|o| spot.is_none() && o.go.is_like(&l.go)).map(|o| (o.id, o.at));
        let mut at = None;
        match step {
            Step::New(from) | Step::Peek(from) => {
                at = like.and_then(|l| l.1);
                if self.tab != Tab::File { self.was.clear(); self.next.clear(); }
                // One goes through the files of the repository one by one, and back to that at once.
                else if step != Step::Peek(Some(Tab::Git)) && (like.is_none() || like.map(|l| l.0) != self.on) { self.went(); }
                self.take_tab(&l, from, matches!(step, Step::New(_)));
            }
            Step::Same => {}
            Step::Back => { at = self.was.pop().and_then(|w| w.1); self.next.extend(here); self.take_tab(&l, None, false); }
            Step::Forth => { at = self.next.pop().and_then(|w| w.1); self.was.extend(here); self.take_tab(&l, None, false); }
            Step::Again => at = self.now().and_then(|o| o.at),
        }
        // It was closed meanwhile.
        let Some(i) = self.now_at() else { return };
        self.count += 1;
        let o = &mut self.tabs[i];
        (o.go, o.at, o.used) = (l.go.clone(), at, self.count);
        (o.name, o.many, o.about, o.row) = (l.name.clone(), l.many, l.about.clone(), row_of(&l.go));
        // What a command wrote is shown from its end, and everything else from its beginning or from the place that was asked for, unless one was there already.
        self.flow = match at { Some(at) => Flow::read(at), None if matches!(l.go, Go::Output(_)) => Flow::default(), None => Flow::read(0.0) };
        if let Some(s) = spot.filter(|_| at.is_none()) { self.flow.aim(s); }
        if step != Step::Again { self.tab = Tab::File; }
        (self.leaf, self.late) = (Some(l), false);
    }
    /// The tab for it: its own if it has one, or that of the one that doesn't stay, or a new one.
    fn take_tab(&mut self, l: &Leaf, from: Option<Tab>, keeps: bool) {
        (self.shows, self.sized) = (true, None);
        let from = from.or(self.from());
        if let Some(o) = self.tabs.iter_mut().find(|o| o.go.is(&l.go)) { (o.kept, o.from, self.on) = (o.kept || keeps, from.or(o.from), Some(o.id)); return; }
        self.count += 1;
        let o = Open { id: self.count, go: l.go.clone(), name: l.name.clone(), many: l.many, about: l.about.clone(), row: None, at: None, kept: keeps, from, used: self.count, said: String::new(), dir: String::new(), named: 0.0, wide: 0.0 };
        self.on = Some(o.id);
        if !keeps && let Some(p) = self.tabs.iter_mut().find(|o| !o.kept) { *p = o; return; }
        self.tabs.push(o);
        if self.tabs.len() > MOST && let Some(i) = (0..self.tabs.len()).min_by_key(|i| self.tabs[*i].used) { self.tabs.remove(i); }
    }
    /// Goes to this tab. What's in it has to be got then, unless it's the one that's shown: that stays from now on, and is only got if it wasn't there.
    fn turn_tab(&mut self, id: u32) -> bool {
        let Some(o) = self.tabs.iter_mut().find(|o| o.id == id) else { return false };
        if self.on == Some(id) { (o.kept, self.sized) = (true, None); self.late |= self.lacks(); return self.late; }
        self.went();
        (self.on, self.late, self.shows) = (Some(id), true, true);
        true
    }
    /// Closes it. True if the one beside it is shown instead, and has to be got.
    fn close_tab(&mut self, id: u32) -> bool {
        let Some(i) = self.tabs.iter().position(|o| o.id == id) else { return false };
        let o = self.tabs.remove(i);
        self.sized = None;
        for v in [&mut self.was, &mut self.next] { v.retain(|w| !w.0.is(&o.go)); }
        // It may be on its way, to be looked at once more.
        if self.on != Some(id) { self.closed.push(o.go); return false; }
        self.on = self.tabs.get(i.saturating_sub(1)).map(|o| o.id);
        let Some(go) = self.now().map(|o| o.go.clone()) else { (self.leaf, self.late, self.flow) = (None, false, Default::default()); self.was.clear(); self.next.clear(); return false };
        while self.was.last().is_some_and(|w| w.0.is(&go)) { self.was.pop(); }
        (self.late, self.shows) = (true, true);
        true
    }
    /// The tabs go along with the fingers.
    pub fn tabs_wheel(&mut self, dx: f32, dy: f32, wheel: bool, end: bool) {
        let more = |x: f32, y: f32| x.abs() > y.abs();
        if wheel || end { self.stroke = (0.0, 0.0, None); return self.strip.wheel(if more(dx, dy) { dx } else { dy }, wheel, end); }
        // Which way they go is clear after a bit, and stays so until they're lifted.
        let (x, y, way) = self.stroke;
        let (x, y) = if way.is_some() { (dx, dy) } else { (x + dx, y + dy) };
        if way.is_none() && x.abs().max(y.abs()) < CLEAR { self.stroke = (x, y, None); return; }
        let way = way.unwrap_or(more(x, y));
        self.stroke = (0.0, 0.0, Some(way));
        self.strip.wheel(if way { x } else { y }, false, false);
    }
    /// What one can go forth to once this is left for the list, and nothing if it's left for another page.
    pub fn left(&mut self) -> Vec<(Go, Option<f32>)> {
        let mut v = std::mem::take(&mut self.next);
        if self.from().is_some_and(|f| f != Tab::File) { return vec![]; }
        v.extend(self.here());
        v
    }
    /// Goes back to where it was opened from. The tabs stay.
    pub fn shut(&mut self) {
        self.mark();
        let from = self.from();
        (self.on, self.leaf, self.late, self.drop) = (None, None, false, false);
        self.was.clear(); self.next.clear();
        if let Some(t) = from && self.tab == Tab::File && t != Tab::File { self.tab = t; self.scroll.to(0.0); }
        self.flow = Default::default();
    }
}
/// So many are remembered to go back to.
const TRAIL: usize = 50;
/// Fingers that have moved so far know which way they go.
const CLEAR: f32 = 4.0;
/// What a file is called in the list.
fn row_of(go: &Go) -> Option<String> { Some(format!("see-{}", go.file()?.display())) }

/// What tells each of them from the others of the same name: as much of its folder as that takes, its commit, or where it's from.
fn apart(v: &[Open]) -> Vec<String> {
    let end = |p: &Path, n: usize| { let c: Vec<_> = p.parent().into_iter().flat_map(|p| p.components()).map(|c| c.as_os_str().to_string_lossy().into_owned()).collect(); (c[c.len().saturating_sub(n)..].join("/").replacen("//", "/", 1), n >= c.len()) };
    v.iter().map(|o| {
        let same: Vec<&Open> = v.iter().filter(|p| p.id != o.id && p.name == o.name).collect();
        if same.is_empty() { return String::new(); }
        let p = match o.go.what() { What::File(p) => p, What::In(_, c, f) if !f.is_empty() => return c[..c.len().min(7)].into(), _ => return o.about.clone() };
        let same: Vec<PathBuf> = same.iter().filter_map(|o| o.go.file()).collect();
        if same.is_empty() { return String::new(); }
        (1..).map(|n| end(&p, n)).find(|(d, all)| *all || same.iter().all(|o| end(o, d.split('/').count()).0 != *d)).map_or(String::new(), |d| d.0)
    }).collect()
}

impl App {
    /// There's a list of files that have changed. As long as it isn't known yet, the turns tell.
    fn has_list(&self) -> bool { match &self.panel.past { Some((_, p, _)) => p.as_ref().is_some_and(|p| !p.made.is_empty()), None => self.desk.root().is_some_and(|s| s.turns.iter().any(|t| t.made.as_ref().is_some_and(|m| !m.is_empty()))) } }
    /// It's beside what's open. That goes by how wide the right will be, so that it doesn't come and go on the way there.
    pub fn has_side(&self) -> bool { self.panel.on.is_some() && self.panel_end() >= BESIDE && self.has_list() }
    /// The list as it was drawn last, if it's still there.
    pub fn side_list(&self) -> Option<&El> { self.side.as_ref().filter(|_| self.panel.tab == Tab::File && self.has_out() && self.has_side()).map(|s| &s.e) }
    pub fn face(&self, (o, w, h): &(Rc<Shot>, f32, f32)) -> Face {
        match self.pics.see(o, *w, *h, self.look.r6 * self.k) { Seen::Here(p, f, _) => (Some(p), f, false), Seen::Waits(p) => (p, 0.0, false), Seen::Bad => (None, 0.0, true) }
    }
    /// It looks as it did: nothing has come, got clearer or changed since. Asking for it also keeps it.
    fn is_same(&self, p: &Pic) -> bool {
        match (self.pics.of(&p.file), &p.shot) {
            (None, None) => true,
            (Some(o), Some(s)) if o.id == s.0.id => p.face.as_ref().is_some_and(|a| { let b = self.face(s); a.0.as_ref().map(|p| p.id) == b.0.as_ref().map(|p| p.id) && (a.1, a.2) == (b.1, b.2) }),
            _ => false,
        }
    }
    /// It's only laid out and painted once more when something about it has changed, as that's most of the work of a frame.
    pub fn side_drawn(&mut self, p: &mut Painter) {
        let rows = self.listed().filter(|_| self.has_side()).map(|p| self.rows(p, SIDE));
        let (Some(r), Some(rows)) = (self.rect("leaf-side"), rows) else { self.side = None; return };
        let at = self.panel.at.clone().filter(|_| self.focus == Focus::Shelf);
        let lit = (if self.menu.is_some() { String::new() } else { self.hot.clone() }, self.held.is_some());
        let of: Of = (rows, self.panel.scroll.at, self.row_on().map(Into::into), at, r, self.k, self.look, self.tone);
        let same = |a: &Of| Rc::ptr_eq(&a.0, &of.0) && (a.1, &a.2, &a.3, a.4, a.5, &a.6, &a.7) == (of.1, &of.2, &of.3, of.4, of.5, &of.6, &of.7);
        let old = self.side.take().filter(|s| same(&s.of) && s.pics.iter().all(|p| self.is_same(p)));
        if let Some(s) = old.as_ref().filter(|s| s.lit == lit && s.epoch == p.epoch) {
            // The painter has to be told of pictures that have a texture of their own.
            let n = p.quads.len();
            for i in s.pics.iter().filter_map(|i| i.face.as_ref()?.0.as_ref()) { p.picture(i, [0.0, 0.0, i.w as f32, i.h as f32], [255; 4]); }
            p.quads.truncate(n);
            p.quads.extend_from_slice(&s.quads);
            self.side = old;
            return;
        }
        let (e, pics) = old.map_or_else(|| { let mut e = self.list(col().w(SIDE).h_full(), SIDE, r[3]); e.layout(p, self.k, r); (e, self.panel.pics.take()) }, |s| (s.e, s.pics));
        let from = p.quads.len();
        e.paint(p, self.k, &lit.0, lit.1);
        if let Some((r, all)) = e.find(&|e| e.key == "shelf").map(|e| (e.rect, e.content)) {
            let s = &mut self.panel.scroll;
            s.fit(r[3], all);
            crate::menu::fade(&mut p.quads[from..], r.map(|v| v * self.k), (s.at > 0.5, s.at < s.most() - 0.5), self.k);
        }
        // What there was no room for in the atlas is missing in this one.
        let epoch = if p.ran_out() { p.epoch.wrapping_sub(1) } else { p.epoch };
        self.side = Some(Side { of, e, lit, epoch, quads: p.quads[from..].to_vec(), pics });
    }
    /// It comes out of a button.
    fn has_drop(&self) -> bool { self.panel.on.is_some() && self.panel_end() < BESIDE && self.has_list() && self.panel.tab == Tab::File && self.has_out() }
    /// The list is to be seen, in one way or another.
    pub fn has_rows(&self) -> bool { self.panel.on.is_none() || self.panel.drop || self.has_side() }
    /// How wide it is where it's to be seen.
    pub fn rows_wide(&self) -> f32 { if self.panel.on.is_none() { self.panel_wide() } else if self.panel.drop { self.drop_wide() } else { SIDE } }
    fn drop_wide(&self) -> f32 { DROP.0.min(self.panel_wide() - 28.0) }
    /// The file that's looked at, as it's called in the list.
    pub fn row_on(&self) -> Option<&str> { self.panel.now()?.row.as_deref() }
    /// What can be done with what's open, at the end of the row.
    fn tab_tools(&self) -> Vec<El> {
        let Some(f) = self.panel.leaf.as_ref().filter(|_| self.panel.on.is_some()) else { return vec![] };
        let b = |s: Sign, key: &str, hint: &str, act: Do| self.button(s, 30.0, self.look.r6, 15.0, key, hint, act);
        let Some(p) = &f.file else { return vec![] };
        let page = crate::webview::is_page(p) && matches!(f.go, Go::Turn { one: Some(_), .. });
        page.then(|| b(Sign::Web, "leaf-web", tr("打开网页"), Do::Flip)).into_iter().chain([b(Sign::Out, "leaf-out", tr("用默认程序打开"), Do::Outside(p.clone()))]).chain(p.parent().map(|d| b(Sign::Dir, "leaf-dir", tr("打开所在目录"), Do::Outside(d.into())))).collect()
    }
    fn tabs_room(&self, w: f32, tools: usize) -> f32 { (w - 16.0 - (tools + self.has_drop() as usize) as f32 * (30.0 + GAP)).max(0.0) }
    pub fn tabs(&self, w: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        let tools = self.tab_tools();
        let one = |o: &Open| {
            let (key, shut, on) = (format!("leaf-t-{}", o.id), format!("leaf-x-{}", o.id), n.on == Some(o.id));
            let ink = if on { t.ink } else { t.dim };
            let name = if o.kept { ends(&*o.name, l.t3, ink, Cut::Middle) } else { el::el().key("leaf-slant").h(l.h32) };
            // The rest of it is for the folder.
            let said = row().grow(1.0).gap(6.0).center_y().child(name.w(o.named)).children((!o.dir.is_empty()).then(|| ends(&*o.dir, l.t4, t.dim, if o.go.file().is_some() { Cut::Path } else { Cut::End })));
            row().size(o.wide, l.h32).pl(10.0).pr(4.0).gap(4.0).radius((l.r10 - 2.0).max(0.0)).center_y().key(&*key).label(&*o.name).hint(&*o.said).fill(if on { t.pick } else { [0; 4] }).hover(if on { [0; 4] } else { t.over }).on_press(Do::Sheet(o.id)).child(said)
                .child(row().size(20.0, 20.0).radius(6.0).center().key(shut).label(tr("关闭标签页")).hover(t.over).on_press(Do::Shed(o.id)).child(self.sign(Sign::Close, 12.0, t.dim)))
        };
        let (room, mut x) = (self.tabs_room(w, tools.len()), -n.strip.at);
        // Of those out of sight there's only the room for them.
        let v = row().key("leaf-tabs").w(room).h(l.h32).gap(GAP).center_y().scroll(n.strip.at).children(n.tabs.iter().map(|o| { let at = x; x += o.wide + GAP; if at + o.wide < 0.0 || at > room { el::el().w(o.wide) } else { one(o) } }));
        row().w_full().h(BAR).px(8.0).gap(GAP).center_y().children(self.has_drop().then(|| self.button(Sign::Lines, 30.0, l.r6, 15.0, "leaf-drop", tr("改动的文件"), Do::Drop))).child(v).children(tools)
    }
    /// How wide each of them is is known once its name is measured.
    pub fn tabs_ready(&mut self, p: &mut Painter) {
        if !self.has_drop() { self.panel.drop = false; }
        if self.panel.tab != Tab::File || !self.has_out() || self.panel.tabs.is_empty() { return; }
        let (k, l, tools) = (self.k, self.look.t3, self.tab_tools().len());
        let (small, room) = (self.look.t4, self.tabs_room(self.panel_wide(), tools));
        let told = self.panel.leaf.as_ref().map_or(String::new(), |f| self.told_of(f));
        let n = &mut self.panel;
        let mut wide = |s: &str, size: f32| (p.line(s, Style { size: (size * k * 64.0) as i32, bold: false, mono: false }).width / k).ceil() + 1.0;
        n.told = if told.is_empty() { 0.0 } else { wide(&told, small) };
        let dirs = if n.sized.replace([k, l, small]) == Some([k, l, small]) { vec![] } else { apart(&n.tabs) };
        for (o, d) in n.tabs.iter_mut().zip(dirs) {
            o.said = o.hint();
            let (name, dir) = (wide(&o.name, l), if d.is_empty() { 0.0 } else { wide(&d, small) + 6.0 });
            // Both get some of it if there isn't room for all.
            let most = WIDE - AROUND;
            o.named = name.min(most - dir.min(most * 0.4));
            (o.wide, o.dir) = ((o.named + dir).min(most) + AROUND, d);
        }
        let (mut x, mut on) = (0.0, None);
        for o in &n.tabs {
            if n.on == Some(o.id) { on = Some((x, o.wide)); }
            x += o.wide + GAP;
        }
        // With less room or more, the one that's on stays in sight.
        n.shows |= room != n.strip.view;
        n.strip.fit(room, x - GAP);
        if std::mem::take(&mut n.shows) && let Some((x, w)) = on { n.strip.show(x, w, 24.0); }
    }
    /// The name of the one that doesn't stay is at a slant, which the fonts here aren't.
    pub fn tabs_drawn(&self, p: &mut Painter) {
        let (Some(r), Some(c), Some(o)) = (self.rect("leaf-slant"), self.rect("leaf-tabs"), self.panel.tabs.iter().find(|o| !o.kept)) else { return };
        let k = self.k;
        let st = Style { size: (self.look.t3 * k * 64.0) as i32, bold: false, mono: false };
        let Some(s) = el::fit(p, &o.name, st, r[2] * k, Cut::Middle).pop() else { return };
        let (i, own) = self.signs.slant(p, &s, st);
        // It leans out of its room a little, and no further.
        let edge = crate::signs::EDGE as f32;
        let clip = std::mem::replace(&mut p.clip, [(c[0] * k).max(r[0] * k - edge), c[1] * k, ((c[0] + c[2]) * k).min((r[0] + r[2]) * k + edge), (c[1] + c[3]) * k].map(f32::round));
        let (x, y, ink) = ((r[0] * k).round(), ((r[1] + r[3] / 2.0) * k - p.fonts.line(st).1 / 2.0).round(), if self.panel.on == Some(o.id) { self.tone.ink } else { self.tone.dim });
        p.picture(&i, [x - edge, y, i.w as f32, i.h as f32], ink);
        for mut q in own { (q.rect[0], q.rect[1], q.color[3]) = (q.rect[0] + x, q.rect[1] + y, ink[3]); p.push(q); }
        p.clip = clip;
    }
    /// The list, where it comes out of its button.
    pub fn tabs_over(&self) -> Option<El> {
        let (l, t, r) = (&self.look, &self.tone, self.rect("leaf-drop").filter(|_| self.panel.drop)?);
        let p = self.panel.past.as_ref()?.1.as_ref()?;
        let (w, left) = (self.drop_wide(), self.size().0 - self.panel_wide() - if self.fits() { 0.0 } else { 8.0 });
        let h = self.rows_high(p, w).min(DROP.1).min(self.size().1 - r[1] - r[3] - 20.0).max(0.0);
        let e = col().key("leaf-rows").pin(Some(r[0].min(left + self.panel_wide() - w - 14.0)), Some(r[1] + r[3] + 6.0), None, None).size(w, h).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(28.0)).on_press(Do::Nothing);
        Some(self.list(e, w, h))
    }
    /// A press beside the list closes it, and the second of two in it is for the same file as the first. True if that's all there is to it.
    pub fn tabs_down(&mut self, x: f32, y: f32, clicks: u32) -> bool {
        let again = self.panel.chose.take().filter(|c| clicks > 1 && c.0.elapsed() < TWICE);
        if let Some((_, go)) = again { self.visit(go, Step::New(Some(Tab::File))); return true; }
        let on = |k: &str| self.rect(k).is_some_and(|r| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]);
        if self.panel.drop && !on("leaf-rows") && !on("leaf-drop") { self.panel.drop = false; }
        false
    }
    /// Something of the list is looked at, until something else is.
    pub fn peek_at(&mut self, go: Go) {
        // One that's open stays as it's looked at, but what there is to compare may be newer.
        let go = match (self.panel.tabs.iter().find(|o| o.go.is(&go)).map(|o| &o.go), &go) {
            (Some(Go::File { path, .. }), Go::Turn { made, one: Some(i), whence }) => Go::File { path: path.clone(), spot: None, of: Some((made.clone(), *i, whence.clone())) },
            _ => go,
        };
        (self.panel.drop, self.panel.chose) = (false, Some((Instant::now(), go.clone())));
        self.visit(go, Step::Peek(Some(Tab::File)));
    }
    /// Gets what the tab that's on has in it.
    pub fn again(&mut self) { if let Some(go) = self.panel.now().map(|o| o.go.clone()) { self.visit(go, Step::Again); } }
    pub fn to_tab(&mut self, id: u32) { if self.panel.turn_tab(id) { self.again(); } }
    pub fn shut_tab(&mut self, id: u32) {
        // Whatever is still on its way isn't wanted any more if it was for this one.
        if self.panel.on == Some(id) { self.asks += 1; }
        if self.panel.close_tab(id) { self.again(); }
    }
    /// How high the page is below the tabs.
    pub fn below_tabs(&self, h: f32) -> f32 { h - HEAD - if self.panel.tabs.is_empty() { 0.0 } else { BAR } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::leaf::Past;
    use crate::app::app;
    use crate::desk::{Session, Stage};
    use crate::paths::Spot;
    use crate::turns::{Item, Made};
    use std::sync::Arc;
    fn leaf(go: Go) -> Leaf { let name = go.place().map_or("x".into(), |p| crate::leaf::name(&p)); Leaf { go, name, many: 0, about: String::new(), lines: None, file: None, holds: Holds::Picture } }
    fn file(p: &str) -> Go { Go::File { path: p.into(), spot: None, of: None } }
    fn made(v: &[&str]) -> Arc<Made> { Arc::new(Made { items: v.iter().map(|p| Item { path: p.into(), size: Some(1), change: None }).collect(), ..Made::default() }) }
    fn diff(p: &str, turn: Option<i64>) -> Go { Go::Turn { made: made(&[p]), one: Some(0), whence: Whence { session: "a".into(), turn, ..Whence::default() } } }
    /// What the tabs are called, the one that's on in brackets and the one that doesn't stay with a star.
    fn said(p: &Panel) -> String { p.tabs.iter().map(|o| { let s = format!("{}{}", o.name, if o.kept { "" } else { "*" }); if p.on == Some(o.id) { format!("[{s}]") } else { s } }).collect::<Vec<_>>().join(" ") }
    fn panel() -> Panel { let mut p = Panel::new(true); p.tab = Tab::File; p }
    const LIST: Option<Tab> = Some(Tab::File);
    fn id(p: &Panel, n: &str) -> u32 { p.tabs.iter().find(|o| o.name == n).unwrap().id }

    #[test]
    fn one_from_the_list_makes_room_for_the_next() {
        let mut p = panel();
        for n in ["/w/a", "/w/b"] { p.look(leaf(file(n)), Step::Peek(LIST)); }
        assert_eq!(said(&p), "[b*]");
        // Opened elsewhere it stays, and so does one that's pressed again.
        p.look(leaf(file("/w/c")), Step::New(None));
        p.look(leaf(file("/w/d")), Step::Peek(LIST));
        assert_eq!(said(&p), "[d*] c");
        let d = id(&p, "d"); assert!(!p.turn_tab(d));
        p.look(leaf(file("/w/e")), Step::Peek(LIST));
        assert_eq!(said(&p), "d c [e*]");
        // None is there twice, and one that's asked for like that stays.
        p.look(leaf(file("/w/c")), Step::Peek(LIST));
        p.look(leaf(file("/w/e")), Step::New(LIST));
        assert_eq!(said(&p), "d c [e]");
    }
    #[test]
    fn a_file_has_one_tab_however_it_is_looked_at() {
        let mut p = panel();
        p.look(leaf(file("/w/a")), Step::New(LIST));
        p.flow = Flow::read(40.0);
        p.look(leaf(diff("/w/a", None)), Step::Same);
        assert_eq!((said(&p), p.flow.down_to()), ("[a]".into(), 0.0));
        p.flow = Flow::read(70.0);
        p.look(leaf(file("/w/b")), Step::New(LIST));
        // As it was left, where it was left.
        p.look(leaf(diff("/w/a", None)), Step::New(LIST));
        assert_eq!((said(&p), p.flow.down_to(), p.was.len()), ("[a] b".into(), 70.0, 2));
        // What another turn did to it is something else to see, and so is a place in it.
        p.look(leaf(diff("/w/a", Some(3))), Step::New(LIST));
        assert_eq!((said(&p), p.flow.down_to(), p.was.len()), ("[a] b".into(), 0.0, 3));
        p.flow = Flow::read(50.0);
        p.look(leaf(Go::File { path: "/w/a".into(), spot: Some(Spot::Line(3)), of: None }), Step::New(None));
        assert_eq!((said(&p), p.flow.down_to()), ("[a] b".into(), 0.0));
        // In a commit it's another one.
        let of = |c: Option<&str>| Go::Git { root: "/w".into(), file: Some(crate::git::File { path: "a".into(), was: None, how: crate::git::How::Changed, fresh: false, lines: None, mark: 0 }), of: crate::git::Of { commit: c.map(Into::into), path: "a".into(), ..Default::default() }, from: String::new() };
        p.look(leaf(of(None)), Step::New(LIST));
        p.look(leaf(of(Some("0123456789"))), Step::New(LIST));
        assert_eq!((said(&p), apart(&p.tabs)), ("a b [a]".into(), ["", "", "0123456"].map(String::from).to_vec()));
    }
    #[test]
    fn a_tab_is_where_it_was_left() {
        let mut p = panel();
        for n in ["/w/a", "/w/b", "/w/c"] { p.look(leaf(file(n)), Step::New(LIST)); p.flow = Flow::read(n.len() as f32 * 10.0); }
        let (a, b) = (id(&p, "a"), id(&p, "b"));
        assert!(p.turn_tab(a) && p.late);
        // On to another before that has come: what's shown is still of the one before, and nobody takes its place for this one's.
        p.flow = Flow::read(99.0);
        assert!(p.turn_tab(b));
        p.look(leaf(file("/w/b")), Step::Again);
        assert_eq!((said(&p), p.flow.down_to(), p.late), ("a [b] c".into(), 40.0, false));
        assert_eq!(p.tabs.iter().map(|o| o.at).collect::<Vec<_>>(), [Some(40.0); 3]);
        assert_eq!(p.was.len(), 4);
    }
    #[test]
    fn closed_it_does_not_come_back() {
        let mut s = at(1000.0);
        let d = std::env::temp_dir().join(format!("lmd-tabs-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let d = d.canonicalize().unwrap();
        for n in ["a", "b"] { std::fs::write(d.join(n), "x").unwrap(); s.panel.look(leaf(Go::File { path: d.join(n), spot: None, of: None }), Step::New(LIST)); }
        let come = |s: &mut App| { let n = s.asks; for _ in 0..200 { std::thread::sleep(Duration::from_millis(5)); s.take(); } assert_eq!(s.asks, n); };
        for step in [Step::New(None), Step::Peek(LIST)] {
            // It's read once more, or its link is, and closed before that's done.
            s.panel.look(leaf(Go::File { path: d.join("a"), spot: None, of: None }), Step::New(LIST));
            s.panel.look(leaf(Go::File { path: d.join("b"), spot: None, of: None }), Step::New(LIST));
            s.visit(Go::Link { to: "a".into(), dir: d.clone() }, step);
            let a = id(&s.panel, "a"); s.shut_tab(a); come(&mut s);
            assert_eq!(said(&s.panel), "[b]");
        }
        // Asked for later it's there again.
        s.visit(Go::Link { to: "a".into(), dir: d.clone() }, Step::New(None)); come(&mut s);
        assert_eq!(said(&s.panel), "b [a]");
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn closed_it_leaves_its_neighbour() {
        let mut p = panel();
        for n in ["/w/a", "/w/b", "/w/c"] { p.look(leaf(file(n)), Step::New(LIST)); }
        let [a, b, c] = ["a", "b", "c"].map(|n| id(&p, n));
        // Another one is closed without anything else.
        assert!(!p.close_tab(a) && !p.late && !p.close_tab(a));
        assert_eq!((said(&p), p.was.len()), ("b [c]".into(), 1));
        assert!(p.close_tab(c) && p.late);
        // Going back doesn't lead to where one is, nor to what was closed.
        assert_eq!((said(&p), p.was.len()), ("[b]".into(), 0));
        // At once the next, before that has come.
        assert!(!p.close_tab(b));
        assert_eq!((said(&p), p.on, p.leaf.is_none(), p.late, p.tab), (String::new(), None, true, false, Tab::File));
        // It was on its way all the same, and nobody wants it.
        p.look(leaf(file("/w/b")), Step::Again);
        assert!(p.leaf.is_none() && p.tabs.is_empty());
    }
    #[test]
    fn one_goes_back_the_way_one_came() {
        let mut p = panel();
        let at = |p: &Panel| (said(p), p.was.len(), p.next.len());
        for n in ["/w/a", "/w/b", "/w/c"] { p.look(leaf(file(n)), Step::New(LIST)); }
        assert_eq!(at(&p), ("a b [c]".into(), 2, 0));
        p.look(leaf(file("/w/b")), Step::Back);
        assert_eq!(at(&p), ("a [b] c".into(), 1, 1));
        p.look(leaf(file("/w/c")), Step::Forth);
        p.look(leaf(file("/w/b")), Step::Back);
        p.look(leaf(file("/w/d")), Step::New(None));
        assert_eq!(at(&p), ("a b c [d]".into(), 2, 0));
        // Through the files of the repository one goes one by one, and back to that at once.
        p.tab = Tab::Git;
        p.look(leaf(file("/w/e")), Step::New(Some(Tab::Git)));
        for n in ["/w/f", "/w/g"] { p.look(leaf(file(n)), Step::Peek(Some(Tab::Git))); }
        assert_eq!(at(&p), ("a b c d e [g*]".into(), 0, 0));
        p.shut();
        assert_eq!((at(&p), p.leaf.is_none(), p.tab), (("a b c d e g*".into(), 0, 0), true, Tab::Git));
        // Another tab has its own way out.
        p.tab = Tab::File;
        let a = id(&p, "a"); p.turn_tab(a); p.shut();
        assert_eq!(p.tab, Tab::File);
    }
    #[test]
    fn there_are_not_too_many() {
        let mut p = panel();
        for i in 0..MOST { p.look(leaf(file(&format!("/w/{i}"))), Step::New(LIST)); }
        // The first is looked at once more, so it's the second that goes.
        p.look(leaf(file("/w/0")), Step::New(LIST));
        p.look(leaf(file("/w/new")), Step::New(LIST));
        assert_eq!((p.tabs.len(), p.tabs[0].name.clone(), p.tabs[1].name.clone()), (MOST, "0".into(), "2".into()));
    }
    #[test]
    fn those_of_one_name_are_told_apart() {
        let mut p = panel();
        for n in ["/w/a/x/mod.rs", "/w/b/x/mod.rs", "/w/b/y/mod.rs", "/mod.rs", "/w/lib.rs"] { p.look(leaf(file(n)), Step::New(LIST)); }
        assert_eq!(apart(&p.tabs), ["a/x", "b/x", "y", "/", ""]);
        let mut d = [diff("/w/x", Some(1)), diff("/w/x", Some(2))].map(|g| { let Go::Turn { made, whence, .. } = g else { panic!() }; Leaf { name: "2 个".into(), many: 2, about: format!("第 {} 轮", whence.turn.unwrap()), ..leaf(Go::Turn { made, one: None, whence }) } }).into_iter();
        let mut p = panel();
        for l in d.by_ref() { p.look(l, Step::New(LIST)); }
        assert_eq!(apart(&p.tabs), ["第 1 轮", "第 2 轮"]);
    }
    #[test]
    fn the_very_top_is_a_place_too() {
        let to = |p: &str| Go::File { path: p.into(), spot: Some(Spot::Line(300)), of: None };
        let mut p = panel();
        p.look(leaf(to("/w/a")), Step::New(None));
        assert!(p.flow.aims());
        // Scrolled to the top, which is where one is once one comes back, whichever way.
        p.flow = Flow::read(0.0);
        p.look(leaf(file("/w/b")), Step::New(None));
        p.look(leaf(to("/w/a")), Step::Back);
        assert!(!p.flow.aims());
        p.look(leaf(file("/w/b")), Step::Forth);
        let a = id(&p, "a"); p.turn_tab(a);
        p.look(leaf(to("/w/a")), Step::Again);
        assert!(!p.flow.aims());
        // Asked for once more it goes there.
        p.look(leaf(to("/w/a")), Step::New(None));
        assert!(p.flow.aims() && p.tabs.len() == 2);
        // One that was never seen there still has to.
        p.look(leaf(file("/w/b")), Step::New(None));
        p.look(leaf(to("/w/a")), Step::Back);
        assert!(p.flow.aims());
        // What a command writes is followed until somebody scrolls.
        let out = || leaf(Go::Output("j".into()));
        p.look(out(), Step::New(None));
        assert!(p.flow.sticks());
        p.look(leaf(file("/w/b")), Step::New(None));
        p.look(out(), Step::New(None));
        assert!(p.flow.sticks());
        p.flow = Flow::read(0.0);
        p.look(leaf(file("/w/b")), Step::New(None));
        p.look(out(), Step::New(None));
        assert!(!p.flow.sticks());
    }
    #[test]
    fn what_was_not_there_is_looked_for_again() {
        let mut p = panel();
        p.look(leaf(file("/w/a")), Step::New(None));
        let a = id(&p, "a");
        assert!(!p.turn_tab(a));
        p.look(Leaf { holds: Holds::None("文件不存在"), ..leaf(file("/w/a")) }, Step::Again);
        assert!(p.turn_tab(a) && p.late);
        p.look(leaf(file("/w/a")), Step::Again);
        assert!(!p.turn_tab(a) && p.was.is_empty());
    }
    #[test]
    fn a_stroke_goes_one_way() {
        let mut p = panel();
        p.strip.fit(100.0, 5000.0);
        let mut go = |from: f32, v: &[(f32, f32)]| { p.strip.to(from); for (x, y) in v { p.tabs_wheel(*x, *y, false, false); } p.tabs_wheel(0.0, 0.0, false, true); p.strip.at - from };
        assert_eq!(go(1000.0, &[(1.0, -20.0); 10]), -200.0);
        assert_eq!(go(1000.0, &[(20.0, -1.0); 10]), 200.0);
        // It begins with hardly anything, or turns on the way.
        assert_eq!(go(1000.0, &[(1.0, 0.0), (0.0, -2.0), (1.0, -20.0), (30.0, -10.0)]), -32.0);
        assert_eq!(go(1000.0, &[(-20.0, 1.0), (-5.0, 30.0), (0.0, 9.0)]), -25.0);
        // The wheel has steps of its own.
        p.strip.to(1000.0);
        p.tabs_wheel(0.0, 10.0, true, false);
        while p.strip.glide() { std::thread::sleep(Duration::from_millis(3)); }
        assert_eq!(p.strip.at, 1060.0);
    }
    #[test]
    fn a_face_in_a_slanted_name_keeps_its_colours() {
        let (mut s, mut p) = (at(1000.0), Painter::new("sans"));
        let seen = |s: &mut App, p: &mut Painter, n: &str| {
            s.panel.look(leaf(file(n)), Step::Peek(LIST)); s.tabs_ready(p);
            p.begin(2252.0, 900.0);
            s.put(col().w(1000.0).child(s.tabs(1000.0)), p, [0.0, 0.0, 1000.0, 900.0]);
            let from = p.quads.len(); s.tabs_drawn(p);
            p.quads[from..].iter().map(|q| (q.kind, q.rect, q.clip)).collect::<Vec<_>>()
        };
        use qingqi::paint::Kind;
        assert_eq!(seen(&mut s, &mut p, "/w/a.md").len(), 1);
        let v = seen(&mut s, &mut p, "/w/i-🎉节日🚀.md");
        let (r, c) = (s.rect("leaf-slant").unwrap(), s.rect("leaf-tabs").unwrap());
        let faces: Vec<_> = v.iter().filter(|q| q.0 == Kind::Picture).collect();
        assert_eq!((v.len(), faces.len()), (3, 2));
        assert!(faces.iter().all(|q| q.1[0] >= r[0] && q.1[0] + q.1[2] <= r[0] + r[2] + 2.0 && q.1[1] >= r[1] && q.1[1] + q.1[3] <= r[1] + r[3] && q.2[0] >= c[0]), "{faces:?} {r:?}");
    }
    #[test]
    fn the_list_is_only_drawn_again_when_something_in_it_changes() {
        let d = std::env::temp_dir().join(format!("lmd-side-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (a, b) = (d.join("a.png"), d.join("b.rs"));
        // As much of one as says how large it is.
        let png = |w: u32| { let mut v = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec(); v.extend(w.to_be_bytes()); v.extend(60u32.to_be_bytes()); v.extend([8, 2, 0, 0, 0]); v };
        std::fs::write(&a, png(80)).unwrap();
        let (mut s, mut p) = (at(1000.0), Painter::new("sans"));
        s.pics = crate::pics::Pics::new(None);
        s.panel.past = Some((("a".into(), 0), Some(Past::of(&[&made(&[a.to_str().unwrap(), b.to_str().unwrap()])], &[], Whence::default(), &d)), String::new()));
        s.panel.look(leaf(file(b.to_str().unwrap())), Step::New(LIST));
        // Whether it was laid out again, and what was painted.
        let mut draw = |s: &mut App| {
            p.begin(2252.0, 900.0);
            s.put(row().size(1000.0, 800.0).child(el::el().key("leaf-side").w(SIDE).h_full()), &mut p, [0.0, 0.0, 1000.0, 800.0]);
            s.panel.pics.borrow_mut().push(Pic { file: PathBuf::new(), shot: None, face: None });
            let n = p.quads.len(); s.side_drawn(&mut p); s.pics.drawn();
            let new = s.panel.pics.borrow().is_empty(); s.panel.pics.borrow_mut().clear();
            (new, p.quads[n..].to_vec())
        };
        let is = |v: &[Quad]| v.iter().filter(|q| q.kind == qingqi::paint::Kind::Apart).map(|q| q.apart).collect::<Vec<_>>();
        qingqi::design::set_motion(false);
        assert!(draw(&mut s).0);
        // It hasn't come yet, and then it has.
        let (new, v) = draw(&mut s);
        assert_eq!((new, is(&v)), (false, vec![]));
        s.pics.come();
        let (new, v) = draw(&mut s);
        assert_eq!((new, is(&v).len()), (true, 1));
        for _ in 0..20 { let (new, w) = draw(&mut s); assert!(!new && w == v); }
        // What's in sight isn't let go of. What was is asked for again.
        s.pics.rest();
        assert!(!draw(&mut s).0);
        s.pics = crate::pics::Pics::new(None);
        let (new, w) = draw(&mut s);
        assert_eq!((new, is(&w)), (true, vec![]));
        s.pics.come();
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        // There's another one in the file, and then none.
        std::fs::write(&a, png(90)).unwrap();
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        std::fs::remove_file(&a).unwrap();
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        // As it gets clear every frame is another one.
        std::fs::write(&a, png(70)).unwrap();
        draw(&mut s);
        qingqi::design::set_motion(true);
        s.pics.come();
        assert!(draw(&mut s).0 && draw(&mut s).0);
        std::thread::sleep(Duration::from_millis(200));
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        // So is it in other colours, or at another size.
        s.tone.ink = [1, 2, 3, 255];
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        s.look.t3 += 1.0;
        assert!(draw(&mut s).0 && !draw(&mut s).0);
        std::fs::remove_dir_all(d).ok();
    }
    /// The right is so wide, in a session that has changed files.
    fn at(wide: f32) -> App {
        let mut s = app();
        let mut one = Session::default();
        (one.id, one.stage) = ("a".into(), Stage::Open);
        let mut t = crate::talk::Turn::new(crate::talk::From::Nobody);
        t.made = Some(Made::clone(&made(&["/w/a"])));
        one.turns.push(t);
        (s.desk.sessions, s.desk.now, s.keep.panel) = (vec![one], Some("a".into()), true);
        s.sized(2252.0); s.panel_follows(); s.panel.tab = Tab::File; s.rests();
        s.pull(wide); s.rests();
        assert_eq!(s.panel_wide(), wide);
        s
    }
    #[test]
    fn the_list_is_beside_it_where_there_is_room() {
        for (wide, side) in [(1000.0, true), (720.0, true), (719.0, false), (420.0, false)] {
            let mut s = at(wide);
            assert!(!s.has_side() && !s.has_drop() && s.has_rows(), "{wide}");
            s.panel.look(leaf(file("/w/a")), Step::New(LIST));
            assert_eq!((s.has_side(), s.has_drop(), s.has_rows()), (side, !side, side), "{wide}");
            let mut p = Painter::new("sans");
            s.panel.drop = true; s.tabs_ready(&mut p);
            assert_eq!(s.panel.drop, !side, "{wide}");
            // Without files that have changed there's neither.
            s.desk.get_mut("a").unwrap().turns.clear();
            s.tabs_ready(&mut p);
            assert!(!s.has_side() && !s.has_drop() && !s.panel.drop, "{wide}");
        }
    }
    #[test]
    fn what_is_new_comes_into_sight() {
        let (mut s, mut p) = (at(420.0), Painter::new("sans"));
        for i in 0..20 { s.panel.look(leaf(file(&format!("/w/a-file-{i}.rs"))), Step::New(LIST)); s.tabs_ready(&mut p); }
        let n = &s.panel;
        assert!(n.strip.most() > 800.0 && n.strip.at == n.strip.most(), "{} {}", n.strip.at, n.strip.most());
        // Each has as much as its name needs, and not more than there's for one.
        assert!(n.tabs.iter().all(|o| o.wide <= WIDE && o.wide > AROUND + 40.0));
        let first = n.tabs[0].id;
        s.panel.turn_tab(first); s.tabs_ready(&mut p);
        assert_eq!(s.panel.strip.at, 0.0);
        // All of it fits in its row.
        let mut e: El = col().w(420.0).child(s.tabs(420.0)); e.layout(&mut p, 1.0, [0.0, 0.0, 420.0, 900.0]);
        let r = e.find(&|e| e.key == "leaf-tabs").unwrap().rect;
        assert!(r[0] >= 8.0 && r[0] + r[2] <= 412.0 && r[2] > 200.0, "{r:?}");
        let long = "/w/".to_owned() + &"很长".repeat(60);
        s.panel.look(leaf(file(&long)), Step::New(LIST)); s.tabs_ready(&mut p);
        assert_eq!(s.panel.now().unwrap().wide, WIDE);
    }
}
