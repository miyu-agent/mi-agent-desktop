//! Looks for sessions: by what they're called, where they are, and what was said in them. A field with a list below it lies over everything, and the page of all sessions looks in the same way.

use std::ops::Range;

use qingqi::edit::{Did, TextEdit};
use qingqi::el::{self, Cut, col, field, row, text};
use qingqi::keys::{Key, Mods};
use qingqi::scroll::Scroll;
use qingqi::window::{Waker, Window};

use super::{App, Dialog, Do, Page, Shape};
use crate::bend::mark;
use crate::desk::Session;
use crate::keep::short;
use crate::look::a;
use crate::panel::about;
use crate::search::{Hit, Search};
use crate::signs::Sign;
use crate::view::{El, midnight, named, when};
use crate::words::tr;

/// How high one of the list is, and so many are there before something is looked for.
const ROW: f32 = 54.0;
const FEW: usize = 20;

pub struct Hunt { pub find: TextEdit, search: Search, /** What was found last. It stays until there's something newer. */ hits: Vec<Hit>, /** What it was looked for. */ asked: String, /** Which of the list is chosen. */ at: usize, pub scroll: Scroll, /** The chosen one is to be in sight. */ shows: bool }
impl Hunt {
    pub fn new(waker: Option<Waker>) -> Self { Hunt { find: TextEdit::new(""), search: Search::new(waker), hits: vec![], asked: String::new(), at: 0, scroll: Scroll::default(), shows: false } }
    pub fn hit(&self, id: &str) -> Option<&Hit> { self.hits.iter().find(|h| h.session == id) }
    fn step(&mut self, by: isize, n: usize) { if n > 0 { self.at = if by.abs() == 1 { (self.at as isize + by).rem_euclid(n as isize) as usize } else { self.at.saturating_add_signed(by).min(n - 1) }; self.shows = true; } }
}
/// Whether all words are in what a session is called or where it is.
pub fn names(s: &Session, words: &str) -> bool { let t = format!("{}\n{}", s.title, short(&s.dir)).to_lowercase(); words.split_whitespace().all(|w| t.contains(&w.to_lowercase())) }

impl App {
    pub fn is_hunting(&self) -> bool { matches!(self.dialog, Some(Dialog::Hunt)) }
    pub(super) fn hunt_begin(&mut self) {
        (self.dialog, self.menu, self.picker, self.over_side) = (Some(Dialog::Hunt), None, None, false);
        self.hunt.find = TextEdit::new("");
        (self.hunt.at, self.hunt.scroll) = (0, Scroll::default());
        self.desk.list();
        self.hunt_wrote();
    }
    /// What's looked for now, wherever that's written.
    fn hunted(&self) -> &str { if self.is_hunting() { self.hunt.find.text.trim() } else if self.page == Page::All { self.find.text.trim() } else { "" } }
    /// Looks for what's written now.
    pub(super) fn hunt_wrote(&mut self) {
        (self.hunt.at, self.hunt.shows) = (0, true);
        let q = self.hunted().to_owned();
        if q == self.hunt.asked { return; }
        if q.is_empty() { self.hunt.search.stop(); self.hunt.hits.clear(); } else { let v = self.desk.listed().map(|s| s.id.clone()).collect(); self.hunt.search.ask(&q, v); }
        self.hunt.asked = q;
    }
    /// Takes what was found, and lets go of it once nothing is looked for. True if there was something.
    pub(super) fn hunt_take(&mut self) -> bool {
        if self.hunted().is_empty() && !self.hunt.asked.is_empty() { self.hunt.search.stop(); self.hunt.asked.clear(); self.hunt.hits = vec![]; return true; }
        let new = self.hunt.search.take();
        if new && (!self.hunt.search.hits.is_empty() || !self.hunt.search.busy) { self.hunt.hits.clone_from(&self.hunt.search.hits); }
        new
    }
    /// The list: those that are called so come first, and then those in which it was said.
    fn hunt_list(&self) -> Vec<&Session> {
        let q = self.hunted();
        if q.is_empty() { return self.desk.listed().take(FEW).collect(); }
        let (mut v, rest): (Vec<&Session>, Vec<&Session>) = self.desk.listed().partition(|s| names(s, q));
        v.extend(rest.into_iter().filter(|s| self.hunt.hit(&s.id).is_some()));
        v
    }
    /// Goes to one, and to where it was said if it was found there.
    pub(super) fn hunt_go(&mut self, id: String) {
        let turn = self.hunt.hit(&id).filter(|_| !self.hunted().is_empty() && !self.desk.get(&id).is_some_and(|s| names(s, self.hunted()))).and_then(|h| h.turn);
        self.dialog = None;
        self.show(&id);
        self.seeks = turn.map(|t| (id, t));
    }
    pub(super) fn hunt_key(&mut self, k: Key, m: Mods, w: &mut Window) {
        let n = self.hunt_list().len();
        let h = &mut self.hunt;
        match k {
            Key::Escape => self.dialog = None,
            Key::Up | Key::Command('k') => h.step(-1, n), Key::Down | Key::Command('j') => h.step(1, n),
            Key::PageUp => h.step(-6, n), Key::PageDown => h.step(6, n),
            Key::Enter if h.find.preedit.is_empty() => if let Some(id) = self.hunt_list().get(self.hunt.at).map(|s| s.id.clone()) { self.hunt_go(id); },
            k => match h.find.press(&k, m) { Did::Copy(s) => w.copy_text(&s), Did::Cut(s) => { w.copy_text(&s); self.hunt_wrote(); } Did::Typed => self.hunt_wrote(), Did::Paste => self.paste(w), _ => {} }
        }
    }
    /// How wide it is, how far down it begins, and how high the list can be.
    fn hunt_place(&self, s: (f32, f32)) -> (f32, f32, f32) { let y = (s.1 * 0.12).clamp(14.0, 110.0).round(); (620.0f32.min(s.0 - 28.0), y, (s.1 - y - 14.0 - self.hunt_head()).min(ROW * 8.0 + 12.0).max(ROW)) }
    fn hunt_head(&self) -> f32 { self.look.h38 + 13.0 }
    /// Where the list is scrolled to is made to fit before it's drawn.
    pub(super) fn hunt_ready(&mut self) -> bool {
        if !self.is_hunting() { return false; }
        let (n, room) = (self.hunt_list().len(), self.hunt_place(self.size()).2);
        self.hunt.at = self.hunt.at.min(n.saturating_sub(1));
        let all = n as f32 * ROW + 12.0;
        self.hunt.scroll.fit(room.min(all), all);
        if std::mem::take(&mut self.hunt.shows) { let y = self.hunt.at as f32 * ROW + 6.0; self.hunt.scroll.show(y, ROW, 6.0); }
        self.hunt.find.focused = self.focused;
        self.hunt.scroll.glide()
    }
    /// What was said, with what was looked for in it standing out.
    pub fn hunt_line(&self, h: &Hit) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Range { start, end } = h.at.clone();
        let one = |s: &str, c| text(s, l.t4, c).cut(Cut::End);
        // A session is often called what was said first. Then it's of more use where it is.
        if h.mine && let Some(s) = self.desk.get(&h.session) && !s.title.trim().is_empty() && h.text.starts_with(s.title.trim()) { return row().w_full().child(text(short(&s.dir), l.t4, t.dim).cut(Cut::Path)); }
        row().w_full().center_y().children((!h.mine).then(|| one(tr("AI："), t.faint))).child(one(&h.text[..start], t.dim)).child(row().radius(3.0).fill(a(t.ink, 0.13)).child(one(&h.text[start..end], t.ink))).child(one(&h.text[end..], t.dim).grow(1.0))
    }
    pub fn hunt_view(&self, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (w, y, room) = self.hunt_place((s.w, s.h));
        let v = self.hunt_list();
        let (day, year) = (midnight(), crate::desk::unix() - 300 * 86400);
        let q = self.hunted();
        let from = ((self.hunt.scroll.at / ROW) as usize).min(v.len());
        let to = (from + (room / ROW) as usize + 2).min(v.len());
        let rows = v[from..to].iter().enumerate().map(|(i, s)| {
            let title = named(&s.title);
            let hit = self.hunt.hit(&s.id).filter(|_| !q.is_empty());
            let dir = || text(short(&s.dir), l.t4, t.dim).cut(Cut::Path);
            row().key(format!("h-{}", from + i)).label(&*title).w_full().h(ROW).px(12.0).gap(12.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Found(s.id.clone()))
                .child(col().grow(1.0).gap(1.0).child(row().w_full().gap(10.0).center_y().child(self.t(&*title, t.ink)).children(hit.filter(|_| w - 150.0 - about(&title, l.t3) > 80.0).map(|_| row().grow(1.0).child(text(short(&s.dir), l.t4, t.faint).cut(Cut::Path)))))
                    .child(match hit { Some(h) => self.hunt_line(h), None => row().w_full().child(dir()) }))
                .children(hit.filter(|h| h.more > 0).map(|h| self.small(tr!("另有 {} 条", h.more), t.faint))).child(self.small(when(s.at, day, year), t.faint))
        });
        let on = (from..to).contains(&self.hunt.at).then(|| format!("h-{}", self.hunt.at));
        let list = col().key("hunt-list").w_full().h(room.min(v.len() as f32 * ROW + 12.0)).px(6.0).py(6.0).scroll(self.hunt.scroll.at).child(mark("hunt", on.as_deref(), l.r10, t.pick)).child(el::el().h(from as f32 * ROW).w_full()).children(rows).child(el::el().h((v.len() - to) as f32 * ROW).w_full());
        let empty = v.is_empty().then(|| row().w_full().h(72.0).center().child(self.t(if self.hunt.search.busy || !self.desk.listed { tr("正在查找") } else if q.is_empty() { tr("还没有会话") } else { tr("没有找到") }, t.dim)));
        let e = col().key("hunt").w(w).radius(l.r16).fill(t.menu).border(t.edge).shadow(40.0).on_press(Do::Nothing)
            .child(row().w_full().h(self.hunt_head() - 1.0).px(16.0).gap(10.0).center_y().key("hunt-find").on_press(Do::Find).child(self.sign(Sign::Find, 16.0, t.dim)).child(field(&self.hunt.find, tr("搜索会话的标题、目录和说过的话"), l.t3, t.ink, t.faint, t.select).key("hunt-text").grow(1.0)).children((self.hunt.search.busy && !v.is_empty()).then(|| self.spin(14.0))))
            .child(el::el().w_full().h(1.0).fill(t.edge));
        let e = if let Some(m) = empty { e.child(m) } else { e.child(list) };
        col().key("shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).pt(y).center_x().fill(t.shade).on_press(Do::No).child(e)
    }
}
