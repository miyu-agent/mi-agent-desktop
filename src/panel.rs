//! What's at the right: what goes on in the background, the repository, what's in the context, and what's looked at. Where there's no room beside the conversation, it lies over it.

use std::collections::BTreeSet;
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use qingqi::el::{self, Cut, col, row, text};
use qingqi::scroll::Scroll;

use crate::app::{App, Do, LEAST};
use crate::bend::{Bend, mark};
use crate::changes::Bench;
use crate::desk::{Job, Session};
use crate::flow::Flow;
use crate::leaf::{Go, Leaf, Past, Rows};
use crate::signs::Sign;
use crate::tabs::{Open, Pic};
use crate::talk::clean;
use crate::view::{BESIDE, El, HEAD};
use crate::words::{tr, zh};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab { Tasks, /** The repository: what isn't committed, and what was. */ Git, File, /** What's in the context. */ Context, /** The browser. */ Web }
/// All there are, in their order, with a key, a sign, what they're called and what's said about them.
const TABS: [(Tab, &str, Sign, &str); 5] = [
    (Tab::Tasks, "tab-tasks", Sign::Shell, zh!("后台")),
    (Tab::Git, "tab-git", Sign::Git, zh!("Git")),
    (Tab::File, "tab-file", Sign::Eye, zh!("查看")),
    (Tab::Context, "tab-ctx", Sign::Stack, zh!("上下文")),
    (Tab::Web, "tab-web", Sign::Web, zh!("浏览器")),
];

pub struct Panel {
    pub tab: Tab, /** The command whose output is shown. */ pub open: Option<String>, /** The rows of the tree that are folded or open, other than they'd be by themselves, and the one the keys go from. */ pub flip: BTreeSet<String>, pub at: Option<String>,
    pub scroll: Scroll, /** It lies over the rest. */ pub over: bool, /** How far it's out, beside the conversation and over it. */ pub slide: Bend, pub drawer: Bend, /** How far it's from the width of all the others to that of the browser page. */ pub kind: Bend, /** For which of the two the edge was pulled, and how wide the window was. */ pub pulled: Option<(bool, f32)>,
    /** What's open, and the one that's looked at. */ pub tabs: Vec<Open>, pub on: Option<u32>, /** What's in it, which may be that of the one before as long as it's `late`. */ pub leaf: Option<Leaf>, pub late: bool, pub flow: Flow, /** What was looked at before it and after it, with how far that was scrolled. */ pub was: Vec<(Go, Option<f32>)>, pub next: Vec<(Go, Option<f32>)>,
    /** How far the tabs are scrolled, what the fingers have moved so far, and then whether that's across, that the one that's on is to come into sight, and how often there was something new among them. */ pub strip: Scroll, pub stroke: (f32, f32, Option<bool>), pub shows: bool, pub count: u32, /** For which sizes the tabs were measured, as long as they're the same, and how wide what's said of the one that's on is. */ pub sized: Option<[f32; 3]>, pub told: f32, /** What was closed since something was asked for. */ pub closed: Vec<Go>, /** The list as it was worked out last. */ pub rows: RefCell<Option<Rc<Rows>>>, /** The pictures in the list, as it was built last. */ pub pics: RefCell<Vec<Pic>>, /** The list is out of its button, and what was chosen there just now. */ pub drop: bool, pub chose: Option<(Instant, Go)>,
    /** What a session has changed, what that was read for, and what's to be said of turns that nothing is known of. */ pub past: Option<((String, usize), Option<Past>, String)>,
    /** What the page about the repository has of its own. */ pub bench: Bench,
    /** The session all but that is about, and what the others were left with, the one that was looked at last at the end. */ whose: Option<String>, kept: Vec<(String, Kept)>,
}
/// What a session has at the right for itself. A page that's looked at is only kept for a few, and got again for the others.
struct Kept { tab: Tab, open: Option<String>, flip: BTreeSet<String>, at: Option<String>, scroll: Scroll, tabs: Vec<Open>, on: Option<u32>, leaf: Option<Leaf>, late: bool, was: Vec<(Go, Option<f32>)>, next: Vec<(Go, Option<f32>)>, strip: Scroll, flow: Flow, past: Option<((String, usize), Option<Past>, String)> }
impl Default for Kept { fn default() -> Self { Kept { tab: Tab::File, open: None, flip: BTreeSet::new(), at: None, scroll: Scroll::default(), tabs: vec![], on: None, leaf: None, late: false, was: vec![], next: vec![], strip: Scroll::default(), flow: Flow::default(), past: None } } }
impl Kept {
    /// Only what it was is kept, and where in it one was.
    fn fade(&mut self) { self.leaf = None; self.late = self.on.is_some(); self.past = None; }
}
/// Of so many sessions what was looked at stays as it was.
const PAGES: usize = 6;
impl Panel {
    pub fn new(out: bool) -> Self { Panel { tab: Tab::Tasks, open: None, flip: BTreeSet::new(), at: None, scroll: Scroll::default(), over: false, slide: Bend::new(out as u8 as f32, 0.24), drawer: Bend::new(0.0, 0.26), kind: Bend::new(0.0, 0.24), pulled: None, tabs: vec![], on: None, leaf: None, late: false, flow: Flow::default(), was: vec![], next: vec![], strip: Scroll::default(), stroke: (0.0, 0.0, None), shows: false, count: 0, sized: None, told: 0.0, closed: vec![], rows: RefCell::default(), pics: RefCell::default(), drop: false, chose: None, past: None, bench: Bench::default(), whose: None, kept: vec![] } }
    /// Puts away what's there for another session, and brings what that was left with. The page it was at has to be got again if that comes back.
    fn turn(&mut self, id: Option<String>) {
        self.mark();
        // What's drawn is made anew when it comes back, from where it was.
        self.anew();
        (self.drop, self.chose, self.sized) = (false, None, None);
        let mut k = id.as_ref().and_then(|id| self.kept.iter().position(|k| k.0 == *id)).map(|i| self.kept.remove(i).1).unwrap_or_default();
        self.exchange(&mut k);
        if let Some(was) = std::mem::replace(&mut self.whose, id) { self.kept.push((was, k)); }
        if let Some(i) = self.kept.len().checked_sub(PAGES) { for (_, k) in &mut self.kept[..i] { k.fade(); } }
    }
    /// All that was put away is made anew when it comes back, as in another language.
    pub fn fade(&mut self) { for (_, k) in &mut self.kept { k.fade(); k.tabs.iter_mut().for_each(Open::renamed); } self.sized = None; self.tabs.iter_mut().for_each(Open::renamed); }
    fn exchange(&mut self, k: &mut Kept) {
        use std::mem::swap;
        swap(&mut self.tab, &mut k.tab); swap(&mut self.open, &mut k.open); swap(&mut self.flip, &mut k.flip); swap(&mut self.at, &mut k.at); swap(&mut self.scroll, &mut k.scroll); swap(&mut self.leaf, &mut k.leaf);
        swap(&mut self.was, &mut k.was); swap(&mut self.next, &mut k.next); swap(&mut self.tabs, &mut k.tabs); swap(&mut self.on, &mut k.on); swap(&mut self.strip, &mut k.strip); swap(&mut self.flow, &mut k.flow); swap(&mut self.past, &mut k.past); swap(&mut self.late, &mut k.late);
    }
    /// The session is gone for good.
    pub fn forget(&mut self, id: &str) { self.kept.retain(|k| k.0 != id); }
}

/// How much of the room the pages other than the browser get unless the user says so, and up to how many points.
const USUAL: (f32, f32) = (0.235, 560.0);
/// How wide a short text is, about: letters that fill a square, and others.
pub fn about(s: &str, size: f32) -> f32 { s.chars().map(|c| if c.is_ascii() { size * 0.58 } else { size }).sum() }

impl App {
    /// What's at the right belongs to the session that's looked at, or whose subagent is.
    pub fn panel_follows(&mut self) {
        let id = self.desk.root().map(|s| s.id.clone());
        if self.panel.whose == id { return; }
        // Whatever is still being got was for the other one.
        self.asks += 1;
        self.panel.turn(id);
        self.panel.kept.retain(|k| self.desk.get(&k.0).is_some());
        self.panel.kind.put((self.panel.tab == Tab::Web) as u8 as f32);
        if self.panel.late { self.again(); }
    }
    /// How wide the window is without what's at the left, or will be once that has gone where it goes.
    pub fn beside_side(&self, end: bool) -> f32 { self.size().0 - self.side_wide(end) }
    /// How wide what's at the right is by now. From one kind of page to the other it takes a moment.
    pub fn panel_wide(&self) -> f32 { let (room, to) = (self.beside_side(false), self.panel.kind.now()); (self.panel_of(false, room) * (1.0 - to) + self.panel_of(true, room) * to).round() }
    /// How wide it will be.
    pub fn panel_end(&self) -> f32 { self.panel_of(self.panel.tab == Tab::Web, self.beside_side(true)).round() }
    /// So wide in so much room, for the browser page or for the others.
    fn panel_of(&self, web: bool, room: f32) -> f32 {
        let (w, n, usual) = (self.size().0, self.look.n.panel, crate::look::Nums::default().panel);
        let want = match if web { self.keep.share.1 } else { self.keep.share.0 } { Some(s) => s as f32 / 1e4 * room, None if web => room / 2.0, None if n != usual => n, None => (room * USUAL.0).clamp(n, USUAL.1) };
        // On its way out it's still beside the conversation.
        if !self.fits() && self.panel.slide.now() == 0.0 { return want.max(LEAST.1).min((w - 48.0).max(200.0)); }
        want.min(room - if self.panel.pulled == Some((web, w)) { BESIDE.1 } else { BESIDE.0 }).max(LEAST.1)
    }
    /// The edge is pulled to where it's so wide.
    pub fn pull(&mut self, wide: f32) {
        let (w, room, web) = (self.size().0, self.beside_side(true), self.panel.tab == Tab::Web);
        let most = if self.fits() { room - BESIDE.1 } else { w - 48.0 };
        self.keep_share(web, (wide.min(most).max(LEAST.1) / room * 1e4).round() as u16);
        self.panel.pulled = Some((web, w));
    }
    fn keep_share(&mut self, web: bool, s: u16) { *if web { &mut self.keep.share.1 } else { &mut self.keep.share.0 } = Some(s); }
    /// It's as wide again as it is if nobody pulls.
    pub fn let_go(&mut self) { if self.panel.tab == Tab::Web { self.keep.share.1 = None; } else { self.keep.share.0 = None; } self.panel.pulled = None; }
    /// Of a width that was written in points it keeps the share that was to be seen, now that the window has a size.
    pub fn panel_shares(&mut self) {
        let Some(w) = self.keep.wide.1.take() else { return };
        let room = self.beside_side(true);
        if self.keep.share.0.is_none() { self.keep_share(false, (f32::from(w).min(room - BESIDE.1).max(LEAST.1) / room.max(LEAST.1) * 1e4).round() as u16); }
        self.save();
    }
    /// `over` is how far it is from the edges of the window: what's in it is as far down as it would be without that.
    pub fn panel(&self, w: f32, h: f32, over: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        // How many there are is said where that's of use.
        let count = |of: Tab| (of == Tab::Tasks).then(|| self.desk.root().map_or(0, |s| s.at_work() as usize)).filter(|n| *n > 0).map(|n| if n > 999 { "999+".into() } else { n.to_string() });
        let one = |word: &str, n: &Option<String>| 14.0 + 16.0 + if word.is_empty() { 0.0 } else { 6.0 + about(word, l.t3) } + n.as_ref().map_or(0.0, |n| 5.0 + about(n, l.t4));
        // Where there isn't room for all of the words, only the one that's shown keeps its own.
        let tabs = || TABS.iter().filter(|t| t.0 != Tab::Web || self.web.is_there());
        let all = tabs().map(|t| one(tr(t.3), &count(t.0))).sum::<f32>() <= w - 12.0 - 8.0 - l.h38;
        let round = (l.r10 - 2.0).max(0.0);
        let tabs = row().child(mark("tabs", tabs().find(|t| t.0 == n.tab).map(|t| t.1), round, t.pick)).children(tabs().map(|(of, key, sign, word)| {
            let word = tr(word);
            let (on, n) = (n.tab == *of, count(*of));
            let ink = if on { t.ink } else { t.dim };
            row().key(*key).label(word).hint(word).h(l.h32).px(7.0).center_y().radius(round).hover(t.over).on_press(Do::Tab(*of)).child(self.sign(*sign, 16.0, ink)).children((all || on).then(|| row().pl(6.0).child(self.t(word, ink)))).children(n.map(|n| row().pl(5.0).child(self.small(n, if on { t.dim } else { t.faint }))))
        }));
        let head = row().w_full().h(HEAD - 2.0 * over).pl(12.0).pr(8.0).center_y().child(tabs).child(el::el().grow(1.0)).child(self.button(Sign::Aside, l.h38, l.r12, 17.0, "panel-shut", tr("收起右栏（Ctrl+Shift+B）"), Do::Panel));
        let e = col().w(w).h(h).key("panel").on_press(Do::Nothing).child(head).child(el::el().h(over));
        let h = h + over;
        match n.tab { Tab::Git => e.child(self.changes(w, h - HEAD)), Tab::Tasks => e.child(self.tasks(w)), Tab::Context => e.child(self.context(w)), Tab::File => self.leaf(e, w, h), Tab::Web => e.child(self.web_page(w)) }
    }
    /// All of a command, and the end of what it wrote.
    pub fn output(&self, s: &Session, j: &Job, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let out = s.outs.get(&j.id);
        let all = out.map(|o| told(&o.text)).unwrap_or_default();
        let lines: Vec<&str> = all.trim_end().lines().collect();
        let most = self.look.n.tail as usize;
        let line = |s: &str, c| text(if s.is_empty() { " " } else { s }, l.t4, c).mono().cut(Cut::End).line(l.t4 * 1.5);
        let command: Vec<&str> = j.command.trim().lines().collect();
        // The buttons stand in line with what's written, and their ground reaches out to the left.
        let mut top = col().w_full().px(6.0);
        for c in command.iter().take(6) { top = top.child(line(c, t.ink)); }
        if command.len() > 6 { top = top.child(self.small(tr!("省略 {} 行", command.len() - 6), t.faint)); }
        top = top.child(el::el().h(6.0));
        let more = lines.len() > most || out.is_some_and(|o| o.cut);
        match out {
            Some(o) if lines.is_empty() && !o.note.is_empty() => top = top.child(self.small(o.note.as_str(), t.dim)),
            _ => for s in &lines[lines.len().saturating_sub(most)..] { top = top.child(line(s, t.dim)); }
        }
        let mut e = col().w(w.max(60.0)).px(4.0).py(8.0).radius(l.r10).fill(t.code).child(top);
        if !lines.is_empty() {
            let b = |s: &str, sign: Sign, key: &str, act: Do| row().key(format!("{key}-{}", j.id)).label(s).h(24.0).px(6.0).gap(5.0).radius(l.r6).center_y().hover(t.over).on_press(act).child(self.sign(sign, 13.0, t.dim)).child(self.small(s, t.dim));
            e = e.child(row().w_full().pt(4.0).gap(2.0).children(more.then(|| b(tr("全部输出"), Sign::File, "whole", Do::Whole(j.id.clone())))).child(b(tr("复制输出"), Sign::Copy, "take", Do::Take(j.id.clone()))));
        }
        e
    }
}
/// What a terminal would show of it: without colours, and only what a line that was written over held at last.
pub fn told(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    while let Some(x) = c.next() {
        if x != '\u{1b}' { out.push(x); continue; }
        match c.next() {
            Some('[') => { while c.next().is_some_and(|x| !('@'..='~').contains(&x)) {} }
            Some(']') => { while let Some(x) = c.next() { if x == '\u{7}' { break; } if x == '\u{1b}' { c.next(); break; } } }
            Some('(' | ')') => { c.next(); }
            _ => {}
        }
    }
    clean(&out.split('\n').map(|l| l.trim_end_matches('\r').rsplit('\r').next().unwrap_or_default()).collect::<Vec<_>>().join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::app;
    use crate::desk::Stage;
    #[test]
    fn output_is_read_like_in_a_terminal() { assert_eq!(told("\u{1b}[1;31m错\u{1b}[0m\r\n 1%\r 50%\r100%\n\u{1b}]0;x\u{7}好\u{1b}(B"), "错\n100%\n好"); }
    /// A window this wide with a conversation, at rest.
    fn at(w: f32) -> App {
        let mut s = app();
        let mut one = Session::default();
        (one.id, one.stage) = ("a".into(), Stage::Open);
        (s.desk.sessions, s.desk.now, s.keep.panel) = (vec![one], Some("a".into()), true);
        s.sized(w);
        s
    }
    /// How wide it is with the Git page, and with the browser page.
    fn both(s: &mut App) -> (f32, f32) { let mut v = [Tab::Git, Tab::Web].map(|t| { s.panel.tab = t; s.rests(); assert_eq!(s.panel_wide(), s.panel_end()); s.panel_wide() }).into_iter(); (v.next().unwrap(), v.next().unwrap()) }
    #[test]
    fn it_goes_with_the_window() {
        // The left takes 252 of these, and the conversation keeps 640.
        for (w, git, web) in [(2560.0, 542.0, 1154.0), (3840.0, 560.0, 1794.0), (1783.0, 360.0, 766.0), (1280.0, 360.0, 388.0), (1200.0, 308.0, 308.0)] {
            let mut s = at(w);
            assert!(s.fits(), "{w}"); assert_eq!(both(&mut s), (git, web), "{w}");
            s.keep.share = (Some(3000), Some(6000));
            let v = both(&mut s);
            assert!(w - 252.0 - v.0.max(v.1) >= 640.0 && v.0 <= v.1, "{w}: {v:?}");
        }
        // There's no room beside the conversation, and it lies over it.
        let mut s = at(1190.0);
        assert!(!s.fits()); assert_eq!(both(&mut s), (360.0, 469.0));
        s.keep.side = false; s.rests();
        assert!(s.fits()); assert_eq!(both(&mut s), (360.0, 550.0));
        // What the settings say is just that.
        let mut s = at(2560.0); s.look.n.panel = 700.0; assert_eq!(both(&mut s).0, 700.0);
    }
    #[test]
    fn pulled_it_keeps_its_share() {
        let mut s = at(2252.0);
        s.panel.tab = Tab::Git; s.rests();
        s.pull(800.0);
        assert_eq!((s.keep.share, both(&mut s)), ((Some(4000), None), (800.0, 1000.0)));
        s.sized(1752.0); assert_eq!(both(&mut s).0, 600.0);
        // The conversation comes first, but what was chosen isn't forgotten.
        s.sized(1352.0); assert_eq!((both(&mut s).0, s.keep.share.0), (440.0, Some(4000)));
        s.sized(1282.0); assert_eq!((both(&mut s).0, s.keep.share.0), (390.0, Some(4000)));
        // Pulled, it may take more, up to a point and until the window is another.
        s.panel.tab = Tab::Git; s.rests(); s.pull(900.0);
        assert_eq!(both(&mut s), (550.0, 390.0));
        s.sized(1283.0); assert_eq!(both(&mut s).0, 391.0);
        s.sized(2252.0); assert_eq!(both(&mut s).0, 1068.0);
        s.panel.tab = Tab::Web; s.rests(); s.pull(100.0);
        assert_eq!(both(&mut s), (1068.0, 300.0));
        s.let_go(); assert_eq!((both(&mut s).1, s.keep.share.0), (1000.0, Some(5340)));
        // Lying over the conversation, it goes as far as the pointer.
        s.sized(1000.0); s.panel.tab = Tab::Git; s.rests(); s.pull(5000.0);
        assert_eq!(both(&mut s).0, 952.0);
    }
    #[test]
    fn from_one_kind_to_the_other_it_goes_step_by_step() {
        let mut s = at(2252.0);
        s.panel.tab = Tab::Git; s.rests();
        let (from, side) = (s.panel_wide(), s.side_wide(false));
        s.panel.tab = Tab::Web;
        s.slides();
        assert_eq!((s.panel_wide(), s.panel_end()), (from, 1000.0));
        let mut was = from;
        while s.panel.kind.moving() { s.panel.kind.step(0.016); let now = s.panel_wide(); assert!(now >= was && now - was < 150.0 && now <= 1000.0); was = now; }
        assert_eq!(was, 1000.0);
        // The right shrinks along with what the left takes, and there's never a gap between them.
        s.keep.side = false; s.slides();
        assert_eq!((s.panel_wide(), s.side_wide(false), s.panel_end()), (1000.0, side, 1126.0));
        // Shut, it's the other at once.
        s.keep.panel = false; s.rests(); s.panel.tab = Tab::Git; s.slides();
        assert!(!s.panel.kind.moving());
    }
    #[test]
    fn points_become_a_share() {
        let mut s = at(2252.0);
        s.keep.wide.1 = Some(500); s.panel_shares();
        assert_eq!((s.keep.wide.1, s.keep.share), (None, (Some(2500), None)));
        // One that has a share already keeps that.
        s.keep.wide.1 = Some(900); s.panel_shares();
        assert_eq!(s.keep.share, (Some(2500), None));
        // It was never seen wider than there was room.
        let mut s = at(1252.0); s.keep.wide.1 = Some(1200); s.panel_shares();
        assert_eq!(s.keep.share.0, Some(5200));
    }
}
