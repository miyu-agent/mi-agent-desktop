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
use crate::view::{El, midnight, when};
use crate::words::tr;

/// How high one of the list is, and so many are there before something is looked for.
const ROW: f32 = 54.0;
const FEW: usize = 20;

pub struct Hunt { pub find: TextEdit, search: Search, /** What was found last. It stays until there's something newer. */ hits: Vec<Hit>, /** What it was looked for. */ of: String, /** What's looked for now. */ asked: String, /** The first is to be gone to once it's known. */ waits: bool, /** Which of the list is chosen. */ at: usize, pub scroll: Scroll, /** The chosen one is to be in sight. */ shows: bool, /** So often something else was looked for: what's chosen doesn't slide from one list to the next. */ turn: u32 }
impl Hunt {
    pub fn new(waker: Option<Waker>) -> Self { Hunt { find: TextEdit::new(""), search: Search::new(waker), hits: vec![], of: String::new(), asked: String::new(), waits: false, at: 0, scroll: Scroll::default(), shows: false, turn: 0 } }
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
        (self.hunt.at, self.hunt.shows, self.hunt.waits) = (0, true, false);
        self.hunt.turn = self.hunt.turn.wrapping_add(1);
        let q = self.hunted().to_owned();
        if q == self.hunt.asked { return; }
        if q.is_empty() { self.hunt.search.stop(); self.hunt.hits.clear(); self.hunt.of.clear(); } else { let v = self.desk.listed().map(|s| s.id.clone()).collect(); self.hunt.search.ask(&q, v); }
        self.hunt.asked = q;
    }
    /// What's to be gone to, with nothing else chosen, was found for what was looked for before: it isn't known yet where to then, and it's gone there as soon as it is.
    pub(super) fn hunt_waits(&mut self, first: Option<String>) -> bool {
        let q = self.hunted();
        self.hunt.waits = !q.is_empty() && self.hunt.of != self.hunt.asked && !first.and_then(|id| self.desk.get(&id)).is_some_and(|s| names(s, q));
        self.hunt.waits
    }
    /// Takes what was found, and lets go of it once nothing is looked for. True if there was something.
    pub(super) fn hunt_take(&mut self) -> bool {
        if self.hunted().is_empty() && !self.hunt.asked.is_empty() { self.hunt.search.stop(); (self.hunt.of, self.hunt.asked, self.hunt.hits, self.hunt.waits) = (String::new(), String::new(), vec![], false); return true; }
        let new = self.hunt.search.take();
        if new && (!self.hunt.search.hits.is_empty() || !self.hunt.search.busy) {
            self.hunt.hits.clone_from(&self.hunt.search.hits);
            self.hunt.of.clone_from(&self.hunt.asked);
            if std::mem::take(&mut self.hunt.waits) && let Some(id) = if self.is_hunting() { self.hunt_list().first().map(|s| s.id.clone()) } else { self.order(true).into_iter().next() } { self.hunt_go(id); }
        }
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
            Key::Enter if h.find.preedit.is_empty() && h.at == 0 && { let first = self.hunt_list().first().map(|s| s.id.clone()); self.hunt_waits(first) } => {}
            Key::Enter if self.hunt.find.preedit.is_empty() => if let Some(id) = self.hunt_list().get(self.hunt.at).map(|s| s.id.clone()) { self.hunt_go(id); },
            k => match self.hunt.find.press(&k, m) { Did::Copy(s) => w.copy_text(&s), Did::Cut(s) => { w.copy_text(&s); self.hunt_wrote(); } Did::Typed => self.hunt_wrote(), Did::Paste => self.paste(w), _ => {} }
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
            let title = self.titled(s);
            let hit = self.hunt.hit(&s.id).filter(|_| !q.is_empty());
            let dir = || text(short(&s.dir), l.t4, t.dim).cut(Cut::Path);
            row().key(format!("h-{}", from + i)).label(&*title).w_full().h(ROW).px(12.0).gap(12.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Found(s.id.clone()))
                .child(col().grow(1.0).gap(1.0).child(row().w_full().gap(10.0).center_y().child(self.t(&*title, t.ink)).children(hit.filter(|_| w - 150.0 - about(&title, l.t3) > 80.0).map(|_| row().grow(1.0).child(text(short(&s.dir), l.t4, t.faint).cut(Cut::Path)))))
                    .child(match hit { Some(h) => self.hunt_line(h), None => row().w_full().child(dir()) }))
                .children(hit.filter(|h| h.more > 0).map(|h| self.small(tr!("另有 {} 处", h.more), t.faint))).child(self.small(when(s.at, day, year), t.faint))
        });
        let on = (from..to).contains(&self.hunt.at).then(|| format!("h-{}", self.hunt.at));
        let list = col().key("hunt-list").w_full().h(room.min(v.len() as f32 * ROW + 12.0)).px(6.0).py(6.0).scroll(self.hunt.scroll.at).child(mark(&format!("hunt{}", self.hunt.turn), on.as_deref(), l.r10, t.pick)).child(el::el().h(from as f32 * ROW).w_full()).children(rows).child(el::el().h((v.len() - to) as f32 * ROW).w_full());
        let empty = v.is_empty().then(|| row().w_full().h(72.0).center().child(self.small(if self.hunt.search.busy || !self.desk.listed { tr("正在查找") } else if q.is_empty() { tr("暂无会话") } else { tr("无匹配项") }, t.faint)));
        let e = col().key("hunt").w(w).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing)
            .child(row().w_full().h(self.hunt_head() - 1.0).px(16.0).gap(10.0).center_y().key("hunt-find").on_press(Do::Find).child(self.sign(Sign::Find, 16.0, t.dim)).child(field(&self.hunt.find, tr("搜索标题、目录和对话内容"), l.t3, t.ink, t.faint, t.select).key("hunt-text").grow(1.0)).children((self.hunt.search.busy && !v.is_empty()).then(|| self.spin(14.0))))
            .child(el::el().w_full().h(1.0).fill(t.edge));
        let e = if let Some(m) = empty { e.child(m) } else { e.child(list) };
        col().key("shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).pt(y).center_x().fill(t.shade).on_press(Do::No).child(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::app;
    use crate::desk::{Session, Stage};
    use crate::git::{Commit, Did, File, Found, Git, How, Repo};
    use crate::talk::Turn;
    use std::time::Instant;
    use super::super::{LATE, SOON};
    fn session(id: &str, title: &str, stage: Stage) -> Session { let mut s = Session::default(); (s.id, s.title, s.dir, s.stage) = (id.into(), title.into(), format!("/x/{id}"), stage); s }
    fn hit(id: &str, turn: i64) -> Hit { Hit { session: id.into(), turn: Some(turn), mine: true, text: "独角兽".into(), at: 0..9, more: 0 } }
    /// It was looked for, and that's what was found.
    fn asked(s: &mut App, q: &str, v: Vec<Hit>) { s.dialog = Some(Dialog::Hunt); s.hunt.find = TextEdit::new(q); (s.hunt.asked, s.hunt.of, s.hunt.hits) = (q.into(), q.into(), v); }
    fn told(s: &mut App, id: &str, turns: &[i64], more: bool) {
        let v = s.desk.get_mut(id).unwrap();
        (v.stage, v.more) = (Stage::Open, more);
        v.turns = turns.iter().map(|n| { let mut t = Turn::user("x", vec![]); t.id = Some(*n); t }).collect();
    }
    #[test]
    fn a_key_closes_what_is_at_the_right_and_no_more() {
        use crate::panel::Tab;
        let mut s = app();
        (s.size, s.keep.panel) = ((1500.0, 900.0), true);
        s.desk.sessions = vec![session("a", "A", Stage::Open)];
        s.desk.now = Some("a".into());
        assert!(s.has_out());
        // The page of the browser was only chosen, and nobody has pressed on it: the keys still go to the field.
        (s.panel.tab, s.web.on, s.focus) = (Tab::Web, 7, crate::app::Focus::Say);
        assert!(s.one_to_shut() == Some(Do::Web(crate::webview::Act::Close(7))));
        s.web.on = 0;
        assert!(s.one_to_shut().is_none());
        for t in [Tab::Tasks, Tab::Git, Tab::Context, Tab::File] { s.panel.tab = t; assert!(s.one_to_shut().is_none()); }
        s.panel.look(crate::leaf::Leaf { go: crate::leaf::Go::Output("x".into()), name: String::new(), many: 0, about: String::new(), lines: None, file: None, holds: crate::leaf::Holds::Picture }, crate::leaf::Step::New(Some(Tab::File)));
        assert!(s.one_to_shut() == s.panel.on.map(Do::Shed) && s.panel.on.is_some());
        s.keep.panel = false;
        assert!(s.one_to_shut().is_none());
    }
    #[test]
    fn goes_to_where_it_was_said_once_that_is_there() {
        for home in [false, true] { for late in [false, true] {
            let mut s = app();
            s.desk.sessions = vec![session("a", "A", Stage::Open), session("b", "B", Stage::Shut), session("c", "C", Stage::Shut)];
            if !home { s.desk.now = Some("a".into()); }
            asked(&mut s, "独角兽", vec![hit("b", 5)]);
            s.hunt_go("b".into());
            // What's there stays for a moment, and what's to be gone to isn't forgotten.
            assert_eq!((s.desk.next.as_deref(), s.desk.now.is_none()), (Some("b"), home));
            s.reach();
            if late { s.since = Instant::now().checked_sub(LATE * 2).unwrap(); s.arrive(); assert_eq!(s.desk.now.as_deref(), Some("b")); s.reach(); }
            assert_eq!(s.seeks, Some(("b".into(), 5)));
            // Only the end of it is told of at first.
            told(&mut s, "b", &[8, 9], true);
            s.arrive();
            s.reach();
            assert_eq!((s.desk.now.as_deref(), &s.seeks), (Some("b"), &Some(("b".into(), 5))));
            told(&mut s, "b", &[4, 5, 8, 9], false);
            s.reach();
            assert_eq!(s.seeks, None);
        } }
        // Someone who goes elsewhere meanwhile isn't brought there later.
        let mut s = app();
        s.desk.sessions = vec![session("a", "A", Stage::Open), session("b", "B", Stage::Shut), session("c", "C", Stage::Shut)];
        s.desk.now = Some("a".into());
        asked(&mut s, "独角兽", vec![hit("b", 5)]);
        s.hunt_go("b".into());
        s.show("c");
        s.reach();
        assert_eq!(s.seeks, None);
        // One that can't be opened, or where it isn't any more.
        for bad in [false, true] {
            asked(&mut s, "独角兽", vec![hit("b", 5)]);
            s.desk.get_mut("b").unwrap().stage = Stage::Shut;
            s.hunt_go("b".into());
            if !bad { told(&mut s, "b", &[8, 9], false); }
            s.since = Instant::now().checked_sub(LATE * 2).unwrap();
            s.arrive();
            if bad { s.desk.get_mut("b").unwrap().stage = Stage::Bad("x".into()); }
            s.reach();
            assert_eq!((s.desk.now.as_deref(), &s.seeks), (Some("b"), &None));
            s.desk.now = Some("a".into());
        }
    }
    #[test]
    fn the_first_is_only_gone_to_once_it_is_known() {
        let mut s = app();
        s.desk.sessions = vec![session("a", "A", Stage::Open), session("b", "B", Stage::Open), session("c", "旧的", Stage::Open)];
        s.desk.now = Some("a".into());
        asked(&mut s, "旧", vec![hit("b", 5)]);
        let first = |s: &App| s.hunt_list().first().map(|s| s.id.clone());
        // Everything there is for what's written now.
        let f = first(&s);
        assert!(f.as_deref() == Some("c") && !s.hunt_waits(f));
        // Something else is looked for, and what's in the list is still from before.
        s.hunt.find = TextEdit::new("新");
        s.hunt.asked = "新".into();
        let f = first(&s);
        assert!(f.as_deref() == Some("b") && s.hunt_waits(f) && s.dialog.is_some());
        // One that's called so is one all the same.
        s.hunt.find = TextEdit::new("旧");
        s.hunt.asked = "旧".into();
        s.hunt.of = "x".into();
        let f = first(&s);
        assert!(!s.hunt_waits(f));
        // Typing on takes it back.
        s.hunt.waits = true;
        s.hunt_wrote();
        assert!(!s.hunt.waits);
    }

    fn repo(root: &str, head: &str) -> Option<Found> { Some(Found::Repo(std::sync::Arc::new(Repo { root: root.into(), branch: "main".into(), head: head.into(), files: vec![File { path: "f".into(), was: None, how: How::Changed, fresh: false, lines: None, mark: 0 }], log: vec![Commit { id: head.into(), title: format!("commit {head}"), here: true, ..Commit::default() }], ..Repo::default() }))) }
    #[test]
    fn a_message_stays_with_its_repository() {
        let mut s = app();
        s.words_for("/one");
        s.words.set("for one");
        // The AI writes on while another folder is looked at.
        s.words_for("/two");
        assert_eq!(s.words.edit.text, "");
        s.words.set("for two");
        s.git_did("/one", Did::Words("by the AI".into()));
        assert_eq!(s.words.edit.text, "for two");
        s.git_did("/one", Did::Back("taken back".into()));
        s.git_did("/one", Did::Committed("for two".into()));
        s.git_did("/one", Did::Says("1".into(), "old".into()));
        assert_eq!((&*s.words.edit.text, &s.panel.bench.amend), ("for two", &None));
        s.words_for("/one");
        assert_eq!(s.words.edit.text, "by the AI\n\nfor one");
        s.git_did("/two", Did::Committed("for two".into()));
        s.words_for("/two");
        assert_eq!(s.words.edit.text, "");
        // What comes back from a commit is only for a field with nothing in it.
        s.git_did("/two", Did::Back("back".into()));
        s.git_did("/two", Did::Back("again".into()));
        assert_eq!(s.words.edit.text, "back");
        // An undo that failed keeps nothing else out.
        s.git_did("/two", Did::Bad("no".into()));
        s.git_did("/two", Did::Words("new".into()));
        assert_eq!(s.words.edit.text, "new");
        s.git_did("/two", Did::Committed("something else".into()));
        assert_eq!(s.words.edit.text, "new");
    }
    #[test]
    fn a_commit_is_only_written_anew_while_it_is_the_last() {
        let mut s = app();
        s.words_for("/one");
        s.git.found = repo("/one", "a");
        s.git_did("/one", Did::Says("a".into(), "commit a\nand more".into()));
        assert!(s.panel.bench.amend.is_some() && s.words.edit.text == "commit a\nand more");
        s.amend_ends();
        assert!(s.panel.bench.amend.is_some());
        // Each folder has its own.
        s.words_for("/two");
        s.git.found = repo("/two", "b");
        s.amend_ends();
        assert!(s.panel.bench.amend.is_none() && s.words.edit.text.is_empty() && s.toast.is_none());
        s.words_for("/one");
        assert!(s.panel.bench.amend.is_some() && s.words.edit.text == "commit a\nand more");
        // Something else was committed while it wasn't looked at.
        s.git.found = repo("/one", "c");
        s.amend_ends();
        assert!(s.panel.bench.amend.is_none() && s.words.edit.text.is_empty() && s.toast.take().unwrap().0 == "上次提交已改变，已取消修补");
        // What the user has written stays.
        s.git_did("/one", Did::Says("c".into(), "commit c".into()));
        s.words.set("commit c, better");
        s.git.found = repo("/one", "d");
        s.git.busy = Some("正在提交");
        s.amend_ends();
        assert!(s.panel.bench.amend.is_some());
        s.git.busy = None;
        s.amend_ends();
        assert!(s.panel.bench.amend.is_none() && s.words.edit.text == "commit c, better" && s.toast.is_some());
    }
    #[test]
    fn says_what_git_is_still_at() {
        let mut s = app();
        s.git.found = repo("/one", "a");
        s.git.busy = Some("正在推送");
        for f in [|s: &mut App| s.git_do(crate::git::Op::Fetch), |s: &mut App| s.commit_now()] {
            f(&mut s);
            assert_eq!(s.toast.take().unwrap().0, "Git 正在推送，请等待完成后重试");
        }
    }
    #[test]
    fn looks_again_once_after_many_steps() {
        let mut s = app();
        s.desk.sessions = vec![session("a", "A", Stage::Open), session("b", "B", Stage::Open)];
        s.desk.now = Some("a".into());
        s.stirred("a");
        // The page isn't there, so there's nothing to be known.
        assert!(s.stale.is_none());
        (s.size, s.keep.panel, s.panel.tab) = ((1500.0, 900.0), true, crate::panel::Tab::Git);
        assert!(s.has_git());
        s.git.found = repo("/x/a", "a");
        s.stirred("b");
        assert!(s.stale.is_none());
        s.stirred("a");
        let t = s.stale.unwrap();
        assert!(t > Instant::now() && t <= Instant::now() + SOON);
        s.stirred("a");
        assert_eq!(s.stale, Some(t));
    }
    #[test]
    fn a_question_ends_with_the_folder_it_is_about() {
        let d = std::env::temp_dir().join(format!("lmd-asked-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(&d).unwrap();
        let o = std::process::Command::new("sh").arg("-ec").arg("for r in a b; do git init -q -b main $r; cd $r; git config user.name T; git config user.email t; echo 1 > f; git add f; git commit -qm 1; git branch other; echo \"work of $r\" > notes.md; cd ..; done").current_dir(&d).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        let mut s = app();
        s.desk.sessions = vec![session("a", "A", Stage::Open), session("b", "B", Stage::Shut)];
        for n in ["a", "b"] { s.desk.get_mut(n).unwrap().dir = d.join(n).to_string_lossy().into_owned(); }
        s.desk.now = Some("a".into());
        s.git = Git::new(Some(qingqi::window::Waker::idle()));
        let look = |s: &mut App| { let p = s.place(); s.git.look(&p); let t = Instant::now(); while s.git.repo().is_none() { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(std::time::Duration::from_millis(5)); s.git.take(); } };
        let there = |n: &str| d.join(n).join("notes.md").exists();
        look(&mut s);
        // Another session is pressed, and before it's there something here is to be thrown away, or another branch begun.
        let at = s.site().unwrap();
        let asks = [Dialog::Git { title: String::new(), about: String::new(), yes: "", bad: true, always: false, then: crate::git::Op::Drop(s.git.repo().unwrap().files.clone()), at: at.clone() }, Dialog::Switch(crate::git::Op::Switch("other".into()), 1, at.clone()), Dialog::BranchAt("x".into(), at)];
        s.dialog = Some(asks[0].clone());
        s.show("b");
        s.stay();
        assert!(s.desk.now.as_deref() == Some("a") && s.dialog.is_some());
        s.since = Instant::now().checked_sub(LATE * 2).unwrap();
        s.arrive();
        assert_eq!(s.desk.now.as_deref(), Some("b"));
        let said = "目录已切换，未执行刚才的操作";
        // Whether the other one is known yet or not, and even if it was said yes to before anything was drawn.
        for known in [false, true] {
            if known { look(&mut s); }
            for q in &asks {
                (s.dialog, s.toast) = (Some(q.clone()), None);
                s.stay();
                assert!(s.dialog.is_none() && s.toast.take().unwrap().0 == said);
                let (Dialog::Git { then: op, at, .. } | Dialog::Switch(op, _, at)) = q.clone() else { continue };
                s.git_at(at, op);
                assert!(s.git.busy.is_none() && s.toast.take().unwrap().0 == said);
            }
        }
        assert!(there("a") && there("b"));
        // One that's asked about this folder stays and is done here.
        let at = s.site().unwrap();
        s.dialog = Some(Dialog::BranchAt("x".into(), at.clone()));
        s.stay();
        assert!(s.dialog.take().is_some());
        s.git_at(at, crate::git::Op::Drop(s.git.repo().unwrap().files.clone()));
        // Nobody is to leave now without being asked, as it's in the middle of that.
        assert_eq!(s.holds_up(), Some(Dialog::Quit(0)));
        let t = Instant::now();
        while s.git.busy.is_some() { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(std::time::Duration::from_millis(5)); s.git.take(); }
        assert!(there("a") && !there("b") && s.holds_up().is_none());
        // Someone has begun to work here since nobody was: what they write could be lost, so that's asked first.
        std::fs::write(d.join("b/f"), "2").unwrap();
        let at = s.site().unwrap();
        assert_eq!(s.loses(&at), None);
        s.desk.get_mut("b").unwrap().jobs = 1;
        s.put_aside(1, false, at.clone());
        assert!(s.git.busy.is_none() && matches!(&s.dialog, Some(Dialog::Stash(1, Some(w), _)) if w.contains("1 个会话正在此仓库中工作")));
        s.dialog = None;
        s.put_aside(1, true, at);
        assert!(s.git.busy.is_some() && s.dialog.is_none());
        while s.git.busy.is_some() { std::thread::sleep(std::time::Duration::from_millis(5)); s.git.take(); }
        std::fs::remove_dir_all(&d).ok();
    }
}
