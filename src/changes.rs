//! The page about the repository at the right: what isn't committed, in groups, with a message for it, and below that what was committed, with the lines between.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use qingqi::area::Set as Letters;
use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::font::Style;
use qingqi::keys::{Key, Mods};
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::window::Window;

use crate::app::{App, Dialog, Do, Focus};
use crate::git::{Stash, self, Commit, Did, File, Found, Git, How, Of, Op, Ref, RefKind, Repo, Site, Then, shown};
use crate::graph;
use crate::lanes::{self, Dot, LANE};
use crate::look::{a, mix};
use crate::menu::{Cmd, Row, entry, with};
use crate::panel::Tab;
use crate::signs::Sign;
use crate::view::El;
use crate::words::{tr, tr_as};

/// How high a file is in a list, a commit, and a file in a commit.
const FILE: f32 = 28.0;
const COMMIT: f32 = 44.0;
const LEAF: f32 = 26.0;
/// How high the line with the branch is, the one above the history, and all that's left of the changes when they're folded.
const TOP: f32 = 36.0;
const PAST: f32 = 36.0;
const SHUT: f32 = 32.0;
/// The least that each of the two parts gets when both are open.
const LEAST: (f32, f32) = (200.0, 150.0);
/// So many lines of the message are in sight at most.
const LINES: f32 = 6.0;
/// What's around the message: at the left, above, and below when the buttons are there.
const BOX: (f32, f32, f32) = (11.0, 9.0, 38.0);
/// How high what's to be done with it is.
const DOES: f32 = 28.0;
/// Something that takes longer than this is said.
const LONG: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group { Staged, Files }
impl Group { fn name(self) -> &'static str { match self { Group::Staged => tr("暂存的更改"), Group::Files => tr("更改") } } }
/// What can be done with files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Deed { Stage, Unstage, Drop }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Way { Commit, Amend, Push, Sync }
/// What a press on this page does.
#[derive(Clone, PartialEq, Debug)]
pub enum Go {
    Fold(Group), All(Group, Deed), /** This one, or all that are chosen if it's one of them. */ One(Of, Deed), Open(Of),
    /** The large button, whatever it does now, and the menu beside it. */ Next, Ways, Way(Way), /** The last commit isn't changed after all. */ Unamend, /** From now on without asking. */ Always,
    More, Push, /** To the branch that it follows, though that's called something else. */ PushAside, /** As git is set up, or with the commits here done again after those that come, or merged. */ Pull(Option<bool>), Sync, Fetch, Undo, /** Asks for the branch that this one is to come after. */ Onto, Rebase(String),
    /** Puts all changes aside, once a word is said on it. */ Stash, /** What was put aside, and one of these. */ Stashes, Stashed(String), /** All that's in it. */ Aside(String), Unstash(String, bool), Forget(String), /** What takes long is to stop. */ Cancel,
    /** Every branch, or only the one that's checked out. */ Every(bool), /** Folds the history, or has it take all of the page. */ Low, Tall, Split,
    Unfold(String), /** Goes to a commit. */ To(String), Copy(String), /** A new branch from there. */ From(String), /** All that it changed. */ Whole(String),
}
/// What the large button does now.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Next { /** So many files are prepared. */ Commit(usize), Amend, /** Something else has to be over first. */ Held, Push(u32), Publish, Sync(u32, u32), Pull(u32), Nothing }
fn next(r: &Repo, amend: bool) -> Next {
    if r.held().is_some() { return Next::Held; }
    if amend { return Next::Amend; }
    if !r.staged.is_empty() || !r.files.is_empty() { return Next::Commit(r.staged.len()); }
    match (r.pushes(), r.behind) { (Some((_, g)), _) if g.is_new() => Next::Publish, (Some((n, _)), 0) => Next::Push(n), (Some((n, _)), b) => Next::Sync(b, n), (None, b) if b > 0 => Next::Pull(b), _ => Next::Nothing }
}

/// What this page has of its own.
#[derive(Default)]
pub struct Bench {
    pub files: Scroll, pub log: Scroll, /** Groups that are folded. */ shut: Vec<Group>,
    /** Files that are chosen, where a range begins, the one the keys are at, and which one of its group that is. */ pub picked: Vec<Of>, from: Option<Of>, at: Option<Of>, near: (Option<Group>, usize),
    /** The last commit is to be replaced, which is this one. */ pub amend: Option<Amend>,
    /** What all of this is of, see `Git::age`, and which log. */ age: u32, of: u64, rows: Vec<graph::Row>, lanes: usize, /** Commits that are open, by where they are. */ opens: Vec<(usize, String)>,
    /** How high what's said about them is, and whether that has the title in it. It depends on how wide it is. */ tall: HashMap<String, (f32, bool)>, tall_of: (u32, u32),
    /** How high the message is. */ words: f32, sheet: Sheet, /** What it was before the history was folded or took everything. */ was: Option<u16>, /** Since when git is at work. */ since: Option<Instant>,
}
/// How the box with the message is laid out: how wide the text and the buttons are, and whether those are below it.
#[derive(Default)]
struct Sheet { room: f32, does: f32, low: bool }
/// A commit that's to be replaced, and what it says.
#[derive(Clone, PartialEq, Debug)]
pub struct Amend { id: String, said: String }
/// What was begun for a folder that isn't looked at now.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Begun { text: String, amend: Option<Amend> }
impl Bench { /** What can be known again goes. */ pub fn rest(&mut self) { (self.rows, self.opens, self.tall, self.of) = (vec![], vec![], HashMap::new(), 0); self.age = u32::MAX; }
    /** Something of another folder is shown now. */ pub fn anew(&mut self) { *self = Bench { shut: std::mem::take(&mut self.shut), was: self.was, ..Bench::default() }; } }

/// How much of `room` the changes and the history get. `share` is by the thousand, and at its ends one of the two is folded.
fn split(room: f32, share: Option<u16>) -> (f32, f32) {
    let s = share.unwrap_or(480).min(1000);
    if s >= 1000 { return (SHUT, room - SHUT); }
    if s == 0 || room < LEAST.0 + LEAST.1 && s <= 600 { return (room - PAST, PAST); }
    if room < LEAST.0 + LEAST.1 { return (SHUT, room - SHUT); }
    let low = (room * s as f32 / 1000.0).clamp(LEAST.1, room - LEAST.0).round();
    (room - low, low)
}
/// What share that is when the edge between them is dragged so far from the bottom. Near an end it folds.
fn shared(room: f32, low: f32) -> u16 { if low < LEAST.1 * 0.6 { 0 } else if room - low < LEAST.0 * 0.55 { 1000 } else { ((low / room.max(1.0) * 1000.0) as u16).clamp(1, 999) } }

#[derive(Clone, Copy)]
enum Line<'a> { Head(Group, usize), File(Group, &'a File) }
impl Line<'_> { fn of(&self) -> Option<Of> { match self { Line::Head(..) => None, Line::File(g, f) => Some(Of { commit: None, staged: *g == Group::Staged, path: f.path.clone() }) } } }
fn group(r: &Repo, g: Group) -> &[File] { match g { Group::Staged => &r.staged, Group::Files => &r.files } }
/// The groups that have something in them, one below the other.
fn lines<'a>(r: &'a Repo, shut: &[Group]) -> Vec<Line<'a>> {
    let mut v = vec![];
    for g in [Group::Staged, Group::Files] {
        let f = group(r, g);
        if f.is_empty() { continue; }
        v.push(Line::Head(g, f.len()));
        if !shut.contains(&g) { v.extend(f.iter().map(|f| Line::File(g, f))); }
    }
    v
}

/// Which group a file is in, and how far down.
fn place_of(r: &Repo, of: &Of) -> (Option<Group>, usize) { [Group::Staged, Group::Files].into_iter().filter(|g| (*g == Group::Staged) == of.staged).find_map(|g| Some((Some(g), group(r, g).iter().position(|f| f.path == of.path)?))).unwrap_or_default() }
/// How long ago something was, for people.
fn ago(at: i64) -> String {
    match crate::desk::unix() - at { s if s < 60 => tr("刚刚").into(), s if s < 3600 => tr!("{} 分钟前", s / 60), s if s < 86400 => tr!("{} 小时前", s / 3600), s if s < 86400 * 30 => tr!("{} 天前", s / 86400), _ => { let (d, now) = (crate::view::day(at), crate::view::day(crate::desk::unix())); if d[..4] == now[..4] { d[5..].into() } else { d[..7].into() } } }
}
/// The name of a file and the folder it's in.
fn apart(p: &str) -> (&str, &str) { p.trim_end_matches('/').rsplit_once('/').map_or((p, ""), |(d, n)| (n, d)) }
/// Not more letters than this, with the end of it still there.
fn cropped(s: &str, most: usize) -> String {
    let n = s.chars().count();
    if n <= most { return s.into(); }
    let end = most / 3;
    format!("{}…{}", s.chars().take(most - end - 1).collect::<String>(), s.chars().skip(n - end).collect::<String>())
}
/// The first few of them, for people.
fn some(v: &[String]) -> String { crate::git::some(&v.iter().map(|p| apart(p).0).collect::<Vec<_>>()) }
/// All of what a commit says.
fn said(c: &Commit) -> String { if c.body.is_empty() { c.title.clone() } else { format!("{}\n\n{}", c.title, c.body) } }
/// What's in sight of it when there isn't room for all.
fn brief(c: &Commit) -> String { let s = said(c); let v: Vec<&str> = s.lines().take(14).collect(); let mut t = v.join("\n"); if v.len() < s.lines().count() || t.chars().count() > 500 { t = t.chars().take(500).collect::<String>() + "\n…"; } t }
/// A branch that's in the same place here and at a remote is said once, and that it's there too.
fn marks(v: &[Ref]) -> Vec<(&Ref, bool)> {
    let own: Vec<&str> = v.iter().filter(|r| matches!(r.kind, RefKind::Now | RefKind::Branch)).map(|r| &*r.name).collect();
    let far = |n: &str| v.iter().any(|r| r.kind == RefKind::Far && r.name.split_once('/').is_some_and(|f| f.1 == n));
    v.iter().filter(|r| r.kind != RefKind::Far || r.name.split_once('/').is_none_or(|f| !own.contains(&f.1))).map(|r| (r, r.kind != RefKind::Far && r.kind != RefKind::Tag && far(&r.name))).collect()
}
/// One letter for what has become of a file, as editors have it.
/// How wide the letters are that say what became of a file, and their colours: the same wherever files are listed.
pub const LETTER: f32 = 14.0;
pub fn ink_of(h: How, t: &crate::look::Tone) -> Color { match h { How::New => mix(t.ok, t.dim, 0.35), How::Gone => mix(t.bad, t.dim, 0.35), How::Torn => t.bad, _ => t.dim } }
fn letter(f: &File) -> &'static str { if f.fresh { "U" } else if f.how == How::Torn { "C" } else { f.how.letter() } }

impl App {
    /// Something near the top of a page, with a button if there's something to be done about it.
    pub fn nothing(&self, s: &str, b: Option<El>) -> El { col().w_full().grow(1.0).px(18.0).py(28.0).gap(12.0).center().child(text(s, self.look.t4, self.tone.faint).cut(Cut::Wrap(6)).text_center().line(self.look.t4 * 1.5)).children(b) }
    /// The repository, or what's there instead of it.
    fn repo_or(&self) -> Result<&Repo, El> {
        match &self.git.found {
            Some(Found::Repo(r)) => Ok(r),
            Some(Found::None) => Err(self.nothing(tr("不是 Git 仓库"), Some(self.plain(tr("建立 Git 仓库"), None, "git-init", Do::Init)))),
            Some(Found::Bad(e)) => Err(self.nothing(e, None)),
            None => Err(self.nothing(tr("正在读取"), None)),
        }
    }
    /// How much was changed, in colours that don't call for anyone.
    fn count_of(&self, l: Option<(u32, u32)>) -> Vec<El> {
        let t = &self.tone;
        let c = |c: Color| mix(c, t.dim, 0.35);
        l.map_or(vec![], |(p, m)| [(p, format!("+{p}"), t.ok), (m, format!("−{m}"), t.bad)].into_iter().filter(|v| v.0 > 0).map(|(_, s, i)| self.small(s, c(i))).collect())
    }
    /// The folder, if there's room for some of it after the name.
    fn folder<'a>(&self, name: &str, dir: &'a str, room: f32) -> &'a str { if crate::panel::about(name, self.look.t3) + 30.0 < room { dir } else { "" } }
    fn letter(&self, f: &File) -> El {
        row().size(LETTER, 20.0).center().child(text(letter(f), self.look.t4, ink_of(if f.fresh { How::New } else { f.how }, &self.tone)).mono())
    }
    /// A small button with a sign and a word.
    pub fn act_on(&self, s: Option<Sign>, word: impl Into<String>, key: &str, act: Do) -> El {
        let (l, t) = (&self.look, &self.tone);
        let word = word.into();
        row().key(key).label(&*word).h(28.0).px(9.0).gap(6.0).radius(l.r6 + 2.0).center_y().hover(t.over).press(t.press).on_press(act).children(s.map(|s| self.sign(s, 13.0, t.dim))).child(self.small(word, t.dim))
    }
    fn go(&self, s: Sign, key: &str, hint: &str, g: Go) -> El { self.button(s, 24.0, self.look.r6, 14.0, key, hint, Do::Git(g)) }
    fn whole(&self, v: f32) -> f32 { (v * self.k).round() / self.k }
    fn is_open(&self, key: &str) -> bool { self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button(key.into())) }

    // ---------- How it looks ----------

    pub fn changes(&self, w: f32, h: f32) -> El {
        let r = match self.repo_or() { Ok(r) => r, Err(e) => return e };
        let (up, low) = split(h - TOP, self.keep.log);
        let work = if up > SHUT { self.work(r, w, up) } else {
            let n = r.staged.len() + r.files.len();
            row().w_full().h(SHUT).px(8.0).child(row().key("git-work").label(tr("更改")).hint(tr("展开更改")).w_full().h(FILE).pl(6.0).pr(8.0).gap(4.0).radius(self.look.r6 + 2.0).center_y().hover(self.tone.over).on_press(Do::Git(Go::Tall)).child(self.sign(Sign::Right, 12.0, self.tone.faint)).child(self.t(tr("更改"), self.tone.ink).grow(1.0)).child(self.small(n.to_string(), self.tone.faint)))
        };
        col().w_full().h(h).child(self.crown(r)).child(col().key("git-rest").w_full().h(h - TOP).child(work).child(self.past(r, w, low)))
    }
    /// Where it is, and what there is to get and to send.
    fn crown(&self, r: &Repo) -> El {
        let (l, t) = (&self.look, &self.tone);
        let name = if r.branch.is_empty() { tr!("不在分支上 {}", &r.head[..r.head.len().min(7)]) } else { r.branch.clone() };
        let b = |s: Sign, word: String, key: &str, hint: String, g: Go| row().key(key).label(&*hint).hint(hint).h(28.0).px(if word.is_empty() { 7.0 } else { 8.0 }).gap(5.0).radius(l.r6 + 2.0).center_y().fill(if self.is_open(key) { t.over } else { [0; 4] }).hover(t.over).press(t.press).on_press(Do::Git(g)).child(self.sign(s, 14.0, t.dim)).children((!word.is_empty()).then(|| self.small(word, t.dim)));
        let mut e = row().w_full().h(TOP).pl(8.0).pr(8.0).gap(1.0).center_y()
            .child(row().grow(1.0).child(row().key("git-branch").label(tr("分支")).hint(tr!("{}，点击切换分支", name)).h(28.0).px(7.0).gap(6.0).radius(l.r6 + 2.0).center_y().hover(t.over).on_press(Do::Branch).child(self.sign(Sign::Branch, 14.0, t.dim)).child(text(name, l.t3, t.ink).cut(Cut::Middle)).child(self.sign(Sign::Down, 12.0, t.faint))));
        if !r.remotes.is_empty() { e = e.child(b(Sign::Again, String::new(), "git-fetch", tr("获取远程的提交，不改动这里的文件").into(), Go::Fetch)); }
        if r.held().is_none() { match (r.pushes().map(|(n, g)| (n, g.said(), g.is_new())), r.behind) {
            (Some((n, to, false)), b0) if b0 > 0 => e = e.child(b(Sign::Sync, format!("{b0}↓ {n}↑"), "git-sync", tr!("同步：拉取 {} 个提交，再把 {} 个推送到 {}", b0, n, to), Go::Sync)),
            (Some((n, to, new)), _) => e = e.child(b(Sign::Send, if n > 0 { n.to_string() } else { String::new() }, "git-push", if new { tr!("发布分支到 {}", to) } else { tr!("推送 {} 个提交到 {}", n, to) }, Go::Push)),
            (None, n) if n > 0 => e = e.child(b(Sign::End, n.to_string(), "git-pull", tr!("拉取 {} 个提交", n), Go::Pull(None))),
            _ => {}
        } }
        e.child(b(Sign::More, String::new(), "git-more", tr("更多").into(), Go::More))
    }
    /// The message, the button, and the files.
    fn work(&self, r: &Repo, w: f32, h: f32) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.panel.bench);
        let used = self.focus == Focus::Words && self.dialog.is_none();
        let on = &b.sheet;
        // As high as one line while that's enough. More of it has all of the width, and what's to be done with it is below.
        let box_h = self.whole(b.words + BOX.1 + if on.low { BOX.2 } else { BOX.1 });
        let mut say = row().w_full().h(box_h).pl(BOX.0).pt(BOX.1).radius(l.r10).fill(if used { t.used } else { t.soft }).key("words").label(tr("提交说明")).on_press(Do::Words).child(el::el().key("words-text").w(on.room).h(b.words)).child(self.does(r).pin(None, None, Some(5.0), Some(5.0)));
        if on.low {
            let s = self.bench_busy().map_or_else(|| if r.branch.is_empty() { String::new() } else { tr!("提交到 {}", r.branch) }, str::to_owned);
            say = say.child(row().w((w - 24.0 - BOX.0 - on.does - 13.0).max(0.0)).h(DOES).center_y().child(text(s, l.t4, t.faint).cut(Cut::Middle)).pin(Some(BOX.0), None, None, Some(5.0)));
        }
        let mut e = col().w_full().h(h).child(col().w_full().px(12.0).pt(2.0).pb(8.0).child(say));
        let mut used = 2.0 + box_h + 8.0;
        let held = r.held();
        if let Some(s) = held {
            e = e.child(row().w_full().h(24.0).px(14.0).gap(7.0).child(row().h(20.0).center_y().child(self.sign(Sign::Info, 14.0, t.warn))).child(self.small(s, t.dim)));
            used += 24.0;
        }
        let v = lines(r, &b.shut);
        if v.is_empty() { return e.child(col().w_full().grow(1.0).px(16.0).pt(4.0).child(self.small(tr("没有更改"), t.faint))); }
        // Only those in sight are there.
        let at = b.files.at;
        let from = ((at / FILE).max(0.0) as usize).min(v.len());
        let to = (from + ((h - used).max(0.0) / FILE) as usize + 2).min(v.len());
        e.child(col().w_full().grow(1.0).key("files").px(8.0).scroll(at).child(el::el().h(from as f32 * FILE)).children(v[from..to].iter().map(|n| match n { Line::Head(g, n) => self.head_of(*g, *n), Line::File(g, f) => self.changed(*g, f, w) })).child(el::el().h((v.len() - to) as f32 * FILE + 6.0)))
    }
    /// Whether something can be done with the files now.
    fn can(&self) -> bool { self.git.busy.is_none() && self.git.repo().is_some_and(|r| r.held().is_none()) }
    /// What git is at, once that takes a while.
    pub fn bench_busy(&self) -> Option<&'static str> { self.git.busy.filter(|_| self.panel.bench.since.is_some_and(|s| s.elapsed() >= LONG)) }
    /// What can be done with the message: have it written, what comes next, and what else that could be.
    fn does(&self, r: &Repo) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.panel.bench);
        let busy = self.bench_busy();
        let writes = busy == Some(tr("正在写提交说明"));
        let n = next(r, b.amend.is_some());
        let written = !self.words.edit.text.trim().is_empty() ; let (word, many, sign, on) = match n {
            Next::Commit(0) => (tr("提交").to_owned(), 0, Sign::Tick, written), Next::Commit(n) => (tr!("提交 {} 个文件", n), n, Sign::Tick, written), Next::Amend => (tr("修补上次提交").into(), 0, Sign::Tick, true),
            Next::Held => (r.held().unwrap_or_default(), 0, Sign::Tick, false), Next::Push(n) => (tr!("推送 {} 个提交", n), n as usize, Sign::Send, true), Next::Publish => (tr("发布分支").into(), 0, Sign::Send, true),
            Next::Sync(..) => (tr("同步更改").into(), 0, Sign::Sync, true), Next::Pull(n) => (tr!("拉取 {} 个提交", n), n as usize, Sign::End, true), Next::Nothing => (tr("提交").into(), 0, Sign::Tick, false),
        };
        // The button has room for its sign and a number only, so all of it is said in the hint.
        let hint = match (busy, n) {
            (Some(b), _) => b.to_owned(),
            (None, Next::Commit(_)) if !r.branch.is_empty() => tr!("{}到 {}（Ctrl+Enter）", word, r.branch),
            (None, Next::Commit(_) | Next::Amend) => tr!("{}（Ctrl+Enter）", word),
            _ => word.clone(),
        };
        let on = on && busy.is_none();
        let off = matches!(n, Next::Held | Next::Nothing) || busy.is_some();
        let (ink, over) = if on { (t.on, a(t.on, 0.12)) } else { (if off { t.faint } else { t.ink }, t.over) };
        let go = row().key("git-commit").label(&*word).hint(hint).h(DOES).px(8.0).gap(5.0).radius(l.r6).center().on_press(if off { Do::Nothing } else { Do::Git(Go::Next) }).hover(if off { [0; 4] } else { over });
        let go = if busy.is_some() && !writes { go.child(self.spin(14.0)) } else { go.child(self.sign(sign, 15.0, ink)).children((many > 0).then(|| self.small(many.to_string(), ink))) };
        let beside = |key: &str, hint: &str, s: Sign, g: Go| row().key(key).label(hint).hint(hint).size(22.0, DOES).center().radius(l.r6).fill(if self.is_open(key) { over } else { [0; 4] }).hover(over).on_press(Do::Git(g)).child(self.sign(s, 12.0, if on { ink } else { t.dim }));
        let more = if busy.is_some() && self.git.waits { beside("git-cancel", tr("取消"), Sign::Close, Go::Cancel) } else if b.amend.is_some() { beside("git-unamend", tr("不修补了，写新的提交"), Sign::Close, Go::Unamend) } else { beside("git-ways", tr("其他提交方式"), Sign::Down, Go::Ways) };
        let spark = if writes { row().size(DOES, DOES).center().child(self.spin(14.0)) } else { self.button(Sign::Spark, DOES, l.r6, 15.0, "git-words", tr("让 AI 写提交说明。用这个会话的模型，会用模型额度"), Do::WriteWords) };
        row().h(DOES).gap(4.0).center_y().child(spark).child(row().h(DOES).radius(l.r6).center_y().fill(if on { t.accent } else { t.soft }).child(go).child(el::el().size(1.0, 14.0).fill(a(ink, 0.25))).child(more))
    }
    fn head_of(&self, g: Group, n: usize) -> El {
        let (l, t) = (&self.look, &self.tone);
        let k = g as u8;
        let (key, add, take, drop) = (format!("g-{k}"), format!("ga-{k}"), format!("gt-{k}"), format!("gd-{k}"));
        let hot = self.can() && [&key, &add, &take, &drop].iter().any(|k| **k == self.hot);
        let mut e = row().key(&*key).label(g.name()).w_full().h(FILE).pl(6.0).pr(8.0).gap(4.0).radius(l.r6 + 2.0).center_y().fill(if hot && self.hot != key { t.over } else { [0; 4] }).hover(t.over).on_press(Do::Git(Go::Fold(g)))
            .child(self.sign(if self.panel.bench.shut.contains(&g) { Sign::Right } else { Sign::Below }, 12.0, t.faint)).child(self.small(g.name(), t.dim).grow(1.0));
        if hot {
            if g == Group::Files { e = e.child(self.go(Sign::Undo, &drop, tr("放弃全部更改…"), Go::All(g, Deed::Drop))); }
            e = e.child(if g == Group::Staged { self.go(Sign::Minus, &take, tr("全部取消暂存"), Go::All(g, Deed::Unstage)) } else { self.go(Sign::Plus, &add, tr("全部暂存"), Go::All(g, Deed::Stage)) });
        }
        e.child(self.small(n.to_string(), t.faint))
    }
    fn changed(&self, g: Group, f: &File, w: f32) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.panel.bench);
        let k = g as u8;
        let (key, open, drop, put) = (format!("f{k}-{}", f.path), format!("fo{k}-{}", f.path), format!("fd{k}-{}", f.path), format!("fp{k}-{}", f.path));
        let of = Of { commit: None, staged: g == Group::Staged, path: f.path.clone() };
        let hot = [&key, &open, &drop, &put].iter().any(|k| **k == self.hot);
        let path = shown(&f.path);
        let (n, d) = apart(&path);
        let lit = b.picked.contains(&of);
        let (full, d) = (d, self.folder(n, d, w - 140.0));
        let at = b.at.as_ref() == Some(&of) && self.focus == Focus::Git;
        let mut e = row().key(&*key).label(n).w_full().h(FILE).pl(20.0).pr(8.0).gap(7.0).radius(l.r6 + 2.0).center_y().fill(if lit { a(t.ink, 0.13) } else if hot && self.hot != key { t.over } else { [0; 4] }).hover(if lit { [0; 4] } else { t.over }).on_press(Do::See(of.clone()))
            .child(self.logo(&f.path, 16.0)).child(row().grow(1.0).gap(7.0).center_y().child(text(n, l.t3, if f.how == How::Gone { t.dim } else { t.ink }).cut(Cut::Middle)).children((!d.is_empty()).then(|| text(d, l.t4, t.faint).cut(Cut::Path))));
        // Where it is can still be found out then.
        if d.len() < full.len() { e = e.hint(path.clone().into_owned()); }
        if at && !lit { e = e.border(t.accent); }
        if hot && self.git.busy.is_none() {
            let mut v = vec![];
            let can = self.can();
            if f.how != How::Gone && !f.path.ends_with('/') { v.push(self.go(Sign::Out, &open, tr("打开文件"), Go::Open(of.clone()))); }
            if can && g == Group::Files { v.push(self.go(Sign::Undo, &drop, tr("放弃更改…"), Go::One(of.clone(), Deed::Drop))); }
            if can { v.push(if g == Group::Staged { self.go(Sign::Minus, &put, tr("取消暂存"), Go::One(of, Deed::Unstage)) } else { self.go(Sign::Plus, &put, tr("暂存"), Go::One(of, Deed::Stage)) }); }
            e = e.child(row().center_y().children(v));
        } else { e = e.children(self.count_of(f.lines)); }
        e.child(self.letter(f))
    }

    // ---------- The history ----------

    /// How many lanes there's room for, and whether there are others.
    fn lanes(&self, w: f32) -> (usize, bool) { let (n, most) = (self.panel.bench.lanes, if w < 340.0 { 4 } else if w < 460.0 { 5 } else { 7 }); (n.min(most), n > most) }
    /// How far from the edge what's written begins.
    fn inset(&self, w: f32) -> f32 { 4.0 + self.lanes(w).0 as f32 * LANE + 6.0 }
    /// How much of an open commit is below it.
    fn below(&self, id: &str) -> f32 {
        let n = match self.git.inside.get(id) { Some(Some(v)) => v.len().max(1), _ => 1 };
        self.whole(self.panel.bench.tall.get(id).map_or(0.0, |t| t.0) + n as f32 * LEAF + 24.0)
    }
    /// How high up in the list a commit is.
    fn top_of(&self, i: usize) -> f32 { i as f32 * self.whole(COMMIT) + self.panel.bench.opens.iter().filter(|o| o.0 < i).map(|o| self.below(&o.1)).sum::<f32>() }
    /// The commit that's this far down.
    fn commit_at(&self, y: f32) -> usize {
        let one = self.whole(COMMIT);
        let mut off = 0.0;
        for (i, id) in &self.panel.bench.opens {
            let more = self.below(id);
            if y < (*i + 1) as f32 * one + off + more { return (((y - off) / one).max(0.0) as usize).min(*i); }
            off += more;
        }
        ((y - off) / one).max(0.0) as usize
    }
    fn past(&self, r: &Repo, w: f32, h: f32) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.panel.bench);
        let (low, tall) = (h <= PAST, self.keep.log == Some(1000));
        let mut head = row().w_full().h(PAST - 1.0).pl(8.0).pr(8.0).gap(4.0).center_y()
            .child(row().grow(1.0).child(row().key("log-fold").label(tr("历史")).hint(if low { tr("展开历史") } else { tr("收起历史") }).h(26.0).pl(6.0).pr(8.0).gap(4.0).radius(l.r6 + 2.0).center_y().hover(t.over).on_press(Do::Git(Go::Low)).child(self.sign(if low { Sign::Right } else { Sign::Below }, 12.0, t.faint)).child(self.t(tr("历史"), t.ink)).children((!r.log.is_empty()).then(|| self.small(format!(" {}{}", r.log.len(), if r.more { "+" } else { "" }), t.faint)))));
        if !low { head = head.child(self.button(if tall { Sign::Below } else { Sign::Up }, 26.0, l.r6, 13.0, "log-tall", if tall { tr("还原") } else { tr("历史占满整页") }, Do::Git(Go::Tall))); }
        let on = self.hot == "git-split" || self.splits();
        let grip = row().key("git-split").pin(Some(0.0), Some(-5.0), Some(0.0), None).h(10.0).center_y().on_press(Do::Git(Go::Split)).child(el::el().w_full().h(if on { 2.0 } else { 0.0 }).fill(a(t.ink, 0.28)));
        let e = col().w_full().h(h).child(el::el().w_full().h(1.0).fill(t.line)).child(head);
        if low { return e.child(grip); }
        let h = h - PAST;
        if r.log.is_empty() { return e.child(self.nothing(tr("还没有提交"), None)).child(grip); }
        let (one, n) = (self.whole(COMMIT), r.log.len());
        let (at, all) = (b.log.at, self.top_of(n));
        let from = self.commit_at(at).min(n - 1);
        let mut y = self.top_of(from);
        let mut v = vec![el::el().h(y)];
        let mut i = from;
        while i < n && y < at + h {
            let c = &r.log[i];
            v.push(self.commit(c, w, one));
            y += one;
            if b.opens.iter().any(|o| o.0 == i) { v.push(self.opened(c, w, (at - y).max(0.0), h)); y += self.below(&c.id); }
            i += 1;
        }
        v.push(el::el().h((all - y).max(0.0)));
        if r.more { v.push(row().w_full().h(FILE).pl(self.inset(w)).center_y().child(self.small(tr("正在读取更早的提交"), t.faint))); }
        e.child(col().w_full().h(h).key("log").px(8.0).pb(6.0).scroll(at).children(v)).child(grip)
    }
    /// What points to a commit: two at most, or one where there's little room, and how many more there are.
    fn chips(&self, c: &Commit, w: f32) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let (all, most, long) = (marks(&c.refs), if w < 420.0 { 1 } else { 2 }, if w < 420.0 { 12 } else { 20 });
        let chip = |fill: Color| row().h(18.0).px(6.0).gap(4.0).radius(l.r6 * 0.8).center_y().fill(fill);
        let mut v: Vec<El> = all.iter().take(most).map(|(r, far)| {
            let (ink, fill) = if r.kind == RefKind::Now { (t.link, a(t.accent, 0.2)) } else { (t.dim, t.soft) };
            let s = match r.kind { RefKind::Tag => Sign::Tag, RefKind::Far => Sign::Web, _ => Sign::Branch };
            chip(fill).child(self.sign(s, 11.0, ink)).child(self.small(cropped(&r.name, long), ink)).children(far.then(|| self.sign(Sign::Web, 11.0, a(ink, ink[3] as f32 / 255.0 * 0.8))))
        }).collect();
        if all.len() > most { v.push(chip(t.soft).child(self.small(format!("+{}", all.len() - most), t.dim))); }
        v
    }
    fn commit(&self, c: &Commit, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let sum = self.git.sums.get(&c.id);
        let mut about = row().w_full().h(18.0).gap(5.0).center_y().child(self.small(cropped(&c.who, if w < 420.0 { 8 } else { 18 }), t.faint)).child(self.small(format!("· {}", ago(c.at)), t.faint));
        if let Some((n, p, m)) = sum { about = about.child(self.small(tr!("· {} 个文件", n), t.faint)).children(self.count_of(Some((*p, *m)))); }
        row().key(format!("c-{}", c.id)).label(&*c.title).hint(if c.body.is_empty() && crate::panel::about(&c.title, l.t3) * 0.9 < w - self.inset(w) - 24.0 - if c.refs.is_empty() { 0.0 } else { 110.0 } { String::new() } else { brief(c) }).w_full().h(h).pl(self.inset(w)).pr(8.0).radius(l.r6 + 2.0).center_y().hover(t.over).on_press(Do::Git(Go::Unfold(c.id.clone())))
            .child(col().grow(1.0).child(row().w_full().h(21.0).gap(5.0).center_y().child(text(if c.title.is_empty() { tr("（没有说明）") } else { &c.title }, l.t3, if c.parents.len() > 1 { t.dim } else { t.ink }).cut(Cut::End).grow(1.0)).children(self.chips(c, w))).child(about))
    }
    /// All there is to know about a commit but for its files. `title` is whether that has to be said again, as it had no room.
    fn about(&self, c: &Commit, w: f32, title: bool) -> El {
        let (l, t) = (&self.look, &self.tone);
        let id = &c.id[..c.id.len().min(12)];
        let line = |name: &str, e: Vec<El>| row().w_full().h(22.0).gap(8.0).center_y().child(row().w(l.t4 * 3.2).child(self.small(name, t.faint))).children(e);
        let mut e = col().w_full();
        let words = |s: &str, size: f32, c: Color| text(s, size, c).cut(Cut::Wrap(400)).line(size * 1.5).w_full();
        if title { e = e.child(words(&c.title, l.t3, t.ink).pb(if c.body.is_empty() { 6.0 } else { 0.0 })); }
        if !c.body.is_empty() { e = e.child(words(&c.body, l.t4, t.dim).pt(if title { 6.0 } else { 0.0 }).pb(8.0)); }
        e = e.child(line(tr_as("提交", "line"), vec![text(id, l.t4, t.dim).mono(), self.go(Sign::Copy, &format!("ch-{}", c.id), tr("复制提交号"), Go::Copy(c.id.clone()))]))
            .child(line(tr("作者"), vec![self.small(if c.mail.is_empty() { c.who.clone() } else { format!("{} <{}>", c.who, c.mail) }, t.dim)]))
            .child(line(tr("时间"), vec![self.small(crate::view::exact(c.at), t.dim)]));
        if !c.parents.is_empty() { e = e.child(line(tr("上一个"), c.parents.iter().take(3).map(|p| row().key(format!("cp-{}-{p}", c.id)).label(tr("上一个提交")).hint(tr("转到这个提交")).h(20.0).radius(4.0).center_y().hover(t.over).on_press(Do::Git(Go::To(p.clone()))).child(text(&p[..p.len().min(7)], l.t4, t.dim).mono())).collect())); }
        let all = marks(&c.refs);
        if all.len() > if w < 420.0 { 1 } else { 2 } || all.iter().any(|r| r.0.name.chars().count() > 12) { e = e.child(row().w_full().py(2.0).gap(8.0).child(row().w(l.t4 * 3.2).child(self.small(tr("指向它"), t.faint))).child(text(c.refs.iter().map(|r| &*r.name).collect::<Vec<_>>().join("\n"), l.t4, t.dim).cut(Cut::Wrap(12)).line(l.t4 * 1.5).grow(1.0))); }
        let n = match self.git.inside.get(&c.id) { Some(Some(v)) => Some(v.len()), _ => None };
        e.child(row().w_full().h(30.0).pt(4.0).center_y().child(self.small(n.map_or(tr("正在读取文件").into(), |n| tr!("{} 个文件", n)), t.faint).grow(1.0)).children(n.filter(|n| *n > 0).map(|_| self.act_on(None, tr("全部 Diff"), &format!("cw-{}", c.id), Do::Git(Go::Whole(c.id.clone()))).h(24.0).pr(6.0).pl(6.0))))
    }
    /// What's below an open commit, where `past` of it is above what's in sight.
    fn opened(&self, c: &Commit, w: f32, past: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (high, title) = self.panel.bench.tall.get(&c.id).copied().unwrap_or((0.0, true));
        let mut e = col().w_full().px(10.0).py(8.0).radius(l.r10).fill(a(t.ink, 0.045)).child(col().w_full().h(high).child(self.about(c, w, title)));
        if let Some(Some(v)) = self.git.inside.get(&c.id) {
            if v.is_empty() { e = e.child(row().h(LEAF).center_y().child(self.small(tr("没有改动文件"), t.faint))); }
            let from = (((past - high - 12.0) / LEAF).max(0.0) as usize).min(v.len());
            let to = (from + (h / LEAF) as usize + 2).min(v.len());
            e = e.child(el::el().h(from as f32 * LEAF)).children(v[from..to].iter().map(|f| {
                let path = shown(&f.path);
                let (n, d) = apart(&path);
                let d = self.folder(n, d, w - self.inset(w) - 145.0);
                row().key(format!("cf-{}-{}", c.id, f.path)).label(n).w_full().h(LEAF).px(4.0).gap(7.0).radius(l.r6).center_y().hover(t.over).on_press(Do::See(Of { commit: Some(c.id.clone()), staged: false, path: f.path.clone() }))
                    .child(self.logo(&f.path, 15.0)).child(row().grow(1.0).gap(7.0).center_y().child(text(n, l.t3, t.ink).cut(Cut::Middle)).children((!d.is_empty()).then(|| text(d, l.t4, t.faint).cut(Cut::Path)))).children(self.count_of(f.lines)).child(self.letter(f))
            })).child(el::el().h((v.len() - to) as f32 * LEAF));
        }
        let all = self.below(&c.id);
        col().w_full().h(all).pl(self.inset(w)).pb(8.0).child(e.h(all - 8.0))
    }

    // ---------- Before and after it's drawn ----------

    /// Has everything that depends on what was found, on text or on how wide it is known before the page is made.
    pub fn bench_ready(&mut self, p: &mut Painter, letters: Letters) {
        if !self.has_git() { return; }
        if self.panel.bench.age != self.git.age { self.renewed(); }
        let (w, k) = (self.panel_wide(), self.k);
        self.amend_ends();
        let does = self.git.repo().map_or(0.0, |r| self.does(r).wide(p, k, 1e4));
        let st = Style { size: (letters.size * k * 64.0) as i32, bold: false, mono: false };
        let (all, said) = (w - 24.0 - BOX.0 - 11.0, self.words.edit.shown().0);
        let short = all - does - 2.0;
        let low = said.contains('\n') || said.len() > 400 || p.line(&said, st).width / k > short - 2.0;
        let sheet = Sheet { room: if low { all } else { short }.max(20.0), does, low };
        let b = &mut self.panel.bench;
        if self.git.busy.is_none() { b.since = None; } else if b.since.is_none() { b.since = Some(Instant::now()); }
        b.words = self.words.fit(p, k, sheet.room, letters).clamp(letters.line, letters.line * LINES);
        b.sheet = sheet;
        let of = (w.to_bits(), k.to_bits());
        if b.tall_of != of { (b.tall_of, b.tall) = (of, HashMap::new()); }
        let missing: Vec<usize> = b.opens.iter().filter(|o| !b.tall.contains_key(&o.1)).map(|o| o.0).collect();
        for i in missing {
            let Some(c) = self.git.repo().and_then(|r| r.log.get(i)) else { continue };
            let chips: f32 = self.chips(c, w).iter().map(|e| e.wide(p, k, 1e4) + 5.0).sum();
            let st = Style { size: (self.look.t3 * k * 64.0) as i32, bold: false, mono: false };
            let title = p.line(&c.title, st).width / k > w - 24.0 - self.inset(w) - chips;
            let high = self.about(c, w, title).high(p, k, w - 16.0 - self.inset(w) - 20.0).ceil();
            let id = c.id.clone();
            self.panel.bench.tall.insert(id, (high, title));
        }
        // It may have become less, and what's made is what's in sight.
        let (files, log) = self.git.repo().map_or((0.0, 0.0), |r| (lines(r, &self.panel.bench.shut).len() as f32 * FILE + 6.0, self.top_of(r.log.len()) + if r.more { FILE } else { 0.0 } + 6.0));
        let b = &mut self.panel.bench;
        for (s, all) in [(&mut b.files, files), (&mut b.log, log)] { s.fit(s.view, all); }
    }
    /// Something else was found: what was known of the old one goes, and the rest finds its place in it.
    fn renewed(&mut self) {
        let b = &mut self.panel.bench;
        b.age = self.git.age;
        let Some(r) = self.git.repo() else { (b.rows, b.opens, b.lanes, b.of) = (vec![], vec![], 0, 0); b.picked.clear(); return };
        let mut h = DefaultHasher::new();
        for c in &r.log { (&c.id, c.refs.first().is_some_and(|f| f.kind == RefKind::Now)).hash(&mut h); }
        if b.of != h.finish() || b.rows.len() != r.log.len() { b.of = h.finish(); b.rows = graph::rows(&r.log); b.lanes = lanes::wide(&b.rows); }
        b.tall.clear();
        let there: HashSet<Of> = lines(r, &[]).iter().filter_map(Line::of).collect();
        b.picked.retain(|o| there.contains(o));
        if b.at.as_ref().is_some_and(|o| !there.contains(o)) {
            // Once it's gone from where it was, the keys go on with the next one there.
            b.at = b.near.0.filter(|g| !b.shut.contains(g)).and_then(|g| { let v = group(r, g); let f = v.get(b.near.1).or(v.last())?; Line::File(g, f).of() }).or_else(|| lines(r, &b.shut).iter().find_map(Line::of));
            if b.picked.is_empty() { b.picked.extend(b.at.clone()); b.from.clone_from(&b.at); }
        }
        self.open_ones();
    }
    /// The commit that's to be replaced has to be the last one still, and nobody else may have it.
    pub fn amend_ends(&mut self) {
        let (Some(a), Some(r), None) = (&self.panel.bench.amend, self.git.repo(), self.git.busy) else { return };
        let same = r.head == a.id;
        if same && r.log.iter().find(|c| c.id == r.head).is_none_or(|c| c.here) { return; }
        // Nobody wants to commit something new with what the old one says.
        let own = self.words.edit.text.trim() == a.said.trim();
        self.panel.bench.amend = None;
        if own { self.words.set(""); }
        self.tell(if same { tr("上一个提交已经推送，不再修补") } else { tr("上一个提交变了，不再修补") });
    }
    /// The words and what's to be done with them belong to the folder that's looked at. Those that were begun for this one come back.
    pub fn words_for(&mut self, d: &str) {
        if self.words_of == d { return; }
        let was = std::mem::replace(&mut self.words_of, d.into());
        let b = Begun { text: std::mem::take(&mut self.words.edit.text), amend: self.panel.bench.amend.take() };
        if !b.text.trim().is_empty() { self.begun_words.insert(was, b); }
        let b = self.begun_words.remove(d).unwrap_or_default();
        self.words.set(&b.text);
        self.panel.bench.anew();
        self.panel.bench.amend = b.amend;
    }
    /// Where the commits are that are open.
    fn open_ones(&mut self) {
        let v = &self.git.inside;
        let mut o: Vec<(usize, String)> = if v.is_empty() { vec![] } else { self.git.repo().map_or(vec![], |r| r.log.iter().enumerate().filter(|(_, c)| v.contains_key(&c.id)).map(|(i, c)| (i, c.id.clone())).collect()) };
        o.sort();
        self.panel.bench.opens = o;
    }
    /// The files of a commit have come.
    pub fn files_came(&mut self) { self.panel.bench.tall.clear(); }
    /// Draws the lines over the rows, and has what's missing in sight found out. Says when something has to be looked at again.
    pub fn bench_drawn(&mut self, p: &mut Painter) -> Option<Duration> {
        if !self.has_git() { return None; }
        let mut again = None;
        for log in [false, true] {
            let Some((h, all)) = self.seen(if log { "log" } else { "files" }).map(|e| (e.rect[3], e.content)) else { continue };
            let s = if log { &mut self.panel.bench.log } else { &mut self.panel.bench.files };
            let was = s.at;
            s.fit(h, all);
            if s.at != was { again = Some(Duration::ZERO); }
        }
        if let Some(s) = self.panel.bench.since { let e = s.elapsed(); if e < LONG { again = Some(again.unwrap_or(LONG).min(LONG - e)); } }
        let (r, at) = self.seen("log").map(|e| (e.rect, e.scroll.unwrap_or(0.0)))?;
        let Some(repo) = self.git.repo() else { return again };
        let (k, w, b) = (self.k, self.panel_wide(), &self.panel.bench);
        let (n, first) = (self.lanes(w), self.commit_at(at));
        let one = (COMMIT * k).round() as i32;
        let (x, mut y) = (((r[0] + 8.0 + 4.0) * k).round() as i32, ((r[1] - at + self.top_of(first)) * k).round() as i32);
        let clip = p.clip;
        p.clip = [r[0] * k, r[1] * k, (r[0] + r[2]) * k, (r[1] + r[3]) * k].map(f32::round);
        let (quads, colors) = (p.quads.len(), lanes::colors(&self.tone));
        let (mut i, mut ids) = (first, vec![]);
        while let (Some(c), Some(l)) = (repo.log.get(i), b.rows.get(i)) {
            if y as f32 >= p.clip[3] { break; }
            let more = if b.opens.iter().any(|o| o.0 == i) { (self.below(&c.id) * k).round() as i32 } else { 0 };
            lanes::draw(p, &self.signs, k, l, [x, y, one, more], n, &colors, Dot { now: c.id == repo.head, here: c.here && !repo.remotes.is_empty() });
            ids.push(c.id.clone());
            y += one + more;
            i += 1;
        }
        // A long line fades bit by bit, as what's written beside it does.
        let v = p.quads.split_off(quads);
        for q in v {
            let near = |y: f32| y < p.clip[1] + 34.0 * k || y > p.clip[3] - 34.0 * k;
            let [x, mut y, w, h] = q.rect;
            let end = (y + h).min(p.clip[3] + 1.0);
            if h < 8.0 || q.radius > 0.0 || !(near(y) || near(end)) || q.uv != [0.0; 4] { p.quads.push(q); continue; }
            y = y.max(p.clip[1] - 1.0);
            while y < end { let part = (if near(y) { 3.0 } else { (p.clip[3] - 34.0 * k - y).ceil().max(3.0) }).min(end - y); p.quads.push(qingqi::paint::Quad { rect: [x, y, w, part], ..q }); y += part; }
        }
        crate::menu::fade(&mut p.quads[quads..], r.map(|v| v * k), (b.log.at > 0.5, b.log.at < b.log.most() - 0.5), k);
        p.clip = clip;
        let near = i + 40 >= repo.log.len();
        self.git.sum(&ids.iter().map(|s| &**s).collect::<Vec<_>>());
        if near { self.git.more(); }
        again
    }
    /// Moves the edge between the changes and the history to here.
    pub fn split_to(&mut self, y: f32) { if let Some(r) = self.rect("git-rest") { self.keep.log = Some(shared(r[3], r[1] + r[3] - y)); } }
    pub fn split_at(&self) -> f32 { self.rect("git-rest").map_or(0.0, |r| r[1] + split(r[3], self.keep.log).0) }

    // ---------- What's done ----------

    /// The keys are for the list of files, or for how one of them has changed.
    pub fn in_git(&self) -> bool { self.focus == Focus::Git && self.dialog.is_none() && self.picker.is_none() && self.has_out() && (self.panel.tab == Tab::Git || self.panel.tab == Tab::File && self.panel.leaf.is_some() && self.panel.from == Some(Tab::Git)) }
    /// Has this file chosen too, or no more, or all from the one before to this.
    pub fn pick_file(&mut self, of: Of, range: bool) {
        self.focus = Focus::Git;
        let Some(r) = self.git.repo() else { return };
        let b = &mut self.panel.bench;
        b.near = place_of(r, &of);
        let v: Vec<Option<Of>> = lines(r, &b.shut).iter().map(Line::of).collect();
        let place = |o: &Of| v.iter().position(|l| l.as_ref() == Some(o));
        let Some(i) = place(&of) else { return };
        if range && let Some(j) = b.from.as_ref().and_then(place) { b.picked = v[i.min(j)..=i.max(j)].iter().flatten().cloned().collect(); }
        else if let Some(j) = b.picked.iter().position(|o| *o == of) { b.picked.remove(j); b.from = Some(of.clone()); }
        else { b.picked.push(of.clone()); b.from = Some(of.clone()); }
        b.at = Some(of);
    }
    /// Only this one is chosen.
    pub fn only_file(&mut self, of: &Of) { self.panel.bench.picked.clear(); self.panel.bench.from = None; self.pick_file(of.clone(), false); }
    /// The files that something done with this one is done with.
    fn those(&self, of: &Of) -> Vec<File> {
        let Some(r) = self.git.repo() else { return vec![] };
        let b = &self.panel.bench;
        let many: HashSet<&str> = if b.picked.contains(of) { b.picked.iter().filter(|o| o.staged == of.staged).map(|o| &*o.path).collect() } else { [&*of.path].into() };
        let v: &[&[File]] = if of.staged { &[&r.staged] } else { &[&r.files] };
        v.iter().flat_map(|v| v.iter()).filter(|f| many.contains(&*f.path)).cloned().collect()
    }
    fn ask(&mut self, title: impl Into<String>, about: impl Into<String>, yes: &'static str, bad: bool, always: bool, then: Op) { if let Some(at) = self.site() { self.dialog = Some(Dialog::Git { title: title.into(), about: about.into(), yes, bad, always, then, at }); } }
    /// Says what git is still at, if it is.
    fn is_busy(&mut self) -> bool {
        let Some(b) = self.git.busy else { return false };
        self.tell(if b == tr("正在写提交说明") { tr!("{}，等它完成再试", b) } else { tr!("Git {}，等它完成再试", b) });
        true
    }
    /// Says what's under way, if something is, or else what git is still at.
    fn is_held(&mut self) -> bool { if self.is_busy() { return true; } let Some(h) = self.git.repo().and_then(|r| r.held()) else { return false }; self.tell(tr!("{}，先完成或者放弃它", h)); true }
    /// Has git do something, as the user has said so.
    pub fn git_do(&mut self, op: Op) { if !self.is_busy() && let Some(at) = self.site() { self.git_at(at, op); } }
    /// The repository that's to be seen now, for something that's done there.
    pub fn site(&mut self) -> Option<Site> {
        let at = self.git.site().filter(|s| s.dir == std::path::Path::new(&self.place()));
        if at.is_none() { self.tell(tr("还在读取这里的 Git 仓库，稍等再试")); }
        at
    }
    /// Has it done where the user has said so, and nowhere else.
    pub fn git_at(&mut self, at: Site, op: Op) {
        if self.is_busy() { return; }
        if at.dir != std::path::Path::new(&self.place()) { return self.tell(tr("已经换到别的目录，刚才问的没有做")); }
        self.git.act(at, op).ok();
    }
    fn deed(&mut self, v: Vec<File>, d: Deed) {
        if v.is_empty() || self.is_held() { return; }
        match d {
            Deed::Stage => self.git_do(Op::Stage(v)),
            Deed::Unstage => self.git_do(Op::Unstage(v)),
            Deed::Drop => {
                let subs = self.git.repo().map_or(vec![], |r| r.subs.clone());
                let (left, v): (Vec<File>, Vec<File>) = v.into_iter().partition(|f| f.is_nested() || subs.contains(&f.path));
                let left: Vec<String> = left.into_iter().map(|f| f.path).collect();
                if v.is_empty() { return self.tell(tr!("{} 是另一个 Git 仓库，要在它自己的目录里处理", some(&left))); }
                let new = v.iter().filter(|f| f.how == How::New).count();
                let (title, about) = match &v[..] {
                    [f] => (tr("放弃这个文件的更改？").into(), if new > 0 { tr!("{} 会移到回收站。", shown(&f.path)) } else if f.how == How::Gone { tr!("{} 会恢复。", shown(&f.path)) } else { tr!("{} 会恢复成暂存的或者上一次提交的内容，不能撤销。", shown(&f.path)) }),
                    v if new == v.len() => (tr!("放弃 {} 个新文件？", v.len()), tr("它们会移到回收站。").into()),
                    v => (tr!("放弃 {} 个文件的更改？", v.len()), tr!("它们会恢复成暂存的或者上一次提交的内容，不能撤销。{}", if new > 0 { tr!("其中 {} 个新文件会移到回收站。", new) } else { String::new() })),
                };
                let about: String = if left.is_empty() { about } else { tr!("{}\n{} 是另一个 Git 仓库，不会动它。", about, some(&left)) };
                self.ask(title, about, tr("放弃更改"), true, false, Op::Drop(v));
            }
        }
    }
    /// Everything in a group, but for what looks like it holds a secret: that has to be prepared by itself.
    fn all_of(&mut self, g: Group, d: Deed) {
        let Some(r) = self.git.repo() else { return };
        let mut v = group(r, g).to_vec();
        if d == Deed::Stage {
            if r.held().is_some() { return self.deed(v, d); }
            if self.is_busy() { return; }
            let (shut, nested) = kept_out(&mut v);
            let touchy = Git::touchy(&v);
            let s: Vec<String> = [(!shut.is_empty()).then(|| tr!("没有暂存 {}：名字像密钥，要暂存就单独暂存它", some(&shut))), (!nested.is_empty()).then(|| tr!("没有暂存 {}：是另一个 Git 仓库", some(&nested))), (!touchy.is_empty()).then(|| tr!("也暂存了 {}，名字像密钥，提交前看一下", some(&touchy)))].into_iter().flatten().collect();
            if !s.is_empty() { self.tell(s.join("\n")); }
        }
        self.deed(v, d);
    }
    fn commit_by(&mut self, way: Way) {
        if self.is_held() { return; }
        let Some(r) = self.git.repo() else { return };
        let text = self.words.edit.text.trim().to_owned();
        let last = r.log.iter().find(|c| c.id == r.head);
        // While one is written anew, it's that one, and else the one that's seen to be the last.
        let id = self.panel.bench.amend.as_ref().map(|a| a.id.clone()).or_else(|| (way == Way::Amend).then(|| r.head.clone()));
        let amend = id.is_some();
        if amend {
            let Some(c) = last else { return self.tell(tr("还没有提交")) };
            if !c.here { return self.tell(tr("上一个提交已经推送，不能修改")); }
            // What was read of it may not be all, and its title stands in one line there.
            if text.is_empty() { let id = c.id.clone(); return self.git_do(Op::Message(id)); }
        }
        if text.is_empty() { self.focus = Focus::Words; return self.tell(tr("先写提交说明")); }
        let (mut all, mut shut, mut nested) = (None, vec![], vec![]);
        if r.staged.is_empty() && !amend {
            if r.files.is_empty() { return self.tell(tr("没有要提交的更改")); }
            let mut v = r.files.clone();
            (shut, nested) = kept_out(&mut v);
            if v.is_empty() { return self.tell(if shut.is_empty() { tr!("{} 是另一个 Git 仓库，要提交就先单独暂存它", some(&nested)) } else { tr!("{} 的名字像密钥，要提交就先单独暂存它", some(&shut)) }); }
            all = Some(v);
        }
        // It stays in the history for good.
        let mut touchy = Git::touchy(all.as_ref().unwrap_or(&r.staged));
        if all.is_none() { touchy.extend(Git::risky(&r.staged)); }
        let then = match (way, &r.goal) { (Way::Push | Way::Sync, None) => return self.tell(r.stuck()), (Way::Push, Some(g)) => Then::Push(g.clone()), (Way::Sync, Some(g)) => Then::Sync(g.clone()), _ => Then::Nothing };
        let asks = all.is_some() && !self.keep.takes;
        let mut about = vec![];
        if asks { about.push(tr("没有暂存的更改。要暂存全部更改并直接提交吗？").to_owned()); }
        if asks && !shut.is_empty() { about.push(tr!("{} 的名字像密钥，不会放进去。", some(&shut))); }
        if asks && !nested.is_empty() { about.push(tr!("{} 是另一个 Git 仓库，不会放进去。", some(&nested))); }
        if !touchy.is_empty() { about.push(tr!("{} 的名字像密钥，提交以后会一直留在历史里。", some(&touchy))); }
        match &then {
            Then::Nothing => {}
            Then::Push(g) if g.is_new() => about.push(tr!("提交以后发布成远程的新分支 {}，其他人可以看到。", g.said())),
            Then::Push(g) => about.push(tr!("提交以后推送到 {}，其他人可以看到。", g.said())),
            Then::Sync(g) => about.push(tr!("提交以后先拉取远程的提交，再推送到 {}，其他人可以看到。", g.said())),
        }
        let (title, yes) = match &then { Then::Nothing if asks => (tr("暂存全部更改？"), tr("暂存并提交")), Then::Nothing => (tr("提交像密钥的文件？"), tr("提交")), Then::Push(_) => (tr("提交并推送？"), tr("提交并推送")), Then::Sync(_) => (tr("提交并同步？"), tr("提交并同步")) };
        let op = Op::Commit { text, all, seen: r.staged.clone(), amend: id, on: r.branch.clone(), then };
        if about.is_empty() { self.git_do(op); } else { self.ask(title, about.join("\n"), yes, false, asks, op); }
    }
    pub fn commit_now(&mut self) { self.commit_by(Way::Commit); }
    /// Takes what came of something that was done in the folder `of`. Another one may be looked at by now, and then it's for what was begun there.
    pub fn git_did(&mut self, of: &str, d: Did) {
        let here = self.words_of == of;
        let away = self.place() != of;
        let from = |s: String| if !away { s } else { format!("{}{}{s}", of.trim_end_matches('/').rsplit('/').next().unwrap_or(of), tr("：")) };
        match d {
            Did::Said(s) => self.tell(from(s)),
            // A line is gone too soon for what takes long to read.
            Did::Bad(s) => { let s = from(s); if s.contains('\n') || s.chars().count() > 60 { self.menu = None; self.dialog = Some(Dialog::Said(s.lines().take(12).collect::<Vec<_>>().join("\n"))); } else { self.tell(s); } }
            Did::Moved => self.heads(true),
            // It's in a commit now, unless something else was written since.
            Did::Committed(s) => {
                if here { if self.words.edit.text.trim() == s { self.words.set(""); } self.panel.bench.amend = None; }
                else if let Some(b) = self.begun_words.get_mut(of) { b.amend = None; if b.text.trim() == s { self.begun_words.remove(of); } }
                self.heads(true);
            }
            // What was there can be had back.
            Did::Words(s) if here => { self.words.edit.set_selection(0, usize::MAX); self.words.insert(&s); }
            Did::Words(s) => { let b = self.begun_words.entry(of.into()).or_default(); b.text = if b.text.trim().is_empty() { s } else { format!("{s}\n\n{}", b.text) }; }
            Did::Back(s) if here => if self.words.edit.text.trim().is_empty() { self.words.set(&s); },
            Did::Back(s) => { let b = self.begun_words.entry(of.into()).or_default(); if b.text.trim().is_empty() { b.text = s; } }
            // Something was written meanwhile, or elsewhere is where the user went.
            Did::Says(id, s) => if here && self.words.edit.text.trim().is_empty() { self.words.set(&s); self.panel.bench.amend = Some(Amend { id, said: s }); if self.has_git() && self.dialog.is_none() { self.focus = Focus::Words; } },
        }
    }

    pub fn git_go(&mut self, g: Go, w: &mut Window) {
        match g {
            Go::Fold(g) => { let v = &mut self.panel.bench.shut; if let Some(i) = v.iter().position(|o| *o == g) { v.remove(i); } else { v.push(g); } }
            Go::All(g, d) => self.all_of(g, d),
            Go::One(of, d) => { let v = self.those(&of); self.near_to(&of); self.deed(v, d); }
            Go::Open(of) => if let Some(r) = self.git.repo() { let path = r.root.join(git::os(&of.path)); self.visit(crate::leaf::Go::File { path, spot: None, of: None }, crate::leaf::Step::New(Some(Tab::Git))); },
            Go::Next => match self.git.repo().map(|r| next(r, self.panel.bench.amend.is_some())) {
                Some(Next::Commit(_)) => self.commit_by(Way::Commit), Some(Next::Amend) => self.commit_by(Way::Amend),
                Some(Next::Push(_) | Next::Publish) => self.git_go(Go::Push, w), Some(Next::Sync(..)) => self.git_go(Go::Sync, w), Some(Next::Pull(_)) => self.git_go(Go::Pull(None), w),
                Some(Next::Held | Next::Nothing) | None => {}
            },
            Go::Way(y) => self.commit_by(y),
            Go::Unamend => { self.panel.bench.amend = None; self.words.set(""); }
            Go::Always => { self.keep.takes = true; self.save(); if let Some(Dialog::Git { then, at, .. }) = self.dialog.take() { self.git_at(at, then); } }
            Go::Ways => if let Some(r) = self.git.repo() { let v = ways(r); self.drop("git-ways", qingqi::window::Side::Below, v); },
            Go::More => if let Some(r) = self.git.repo() { let v = more(r, self.git.wide); self.drop("git-more", qingqi::window::Side::Below, v); },
            Go::Cancel => if self.git.busy.is_some() && let Some(s) = self.git.cancel() { self.tell(s); },
            Go::Fetch if self.is_busy() => {}
            Go::Push | Go::PushAside | Go::Pull(_) | Go::Sync | Go::Undo | Go::Onto | Go::Rebase(_) | Go::Stash | Go::Unstash(..) if self.is_held() => {}
            Go::Push => match self.git.repo().map(|r| (r.pushes().map(|(n, g)| (n, g.clone())), r.upstream.clone(), r.stuck())) {
                Some((Some((n, g)), up, _)) => {
                    let to = g.said();
                    let mut about = if n == 0 { tr("会在远程仓库里新建这个分支，其他人可以看到。").into() } else if g.is_new() { tr!("会把 {} 个提交上传到远程仓库的新分支，其他人可以看到。", n) } else { tr!("会把 {} 个提交上传到远程仓库，其他人可以看到。", n) };
                    if let Some(up) = up.filter(|u| g.is_new() && *u != to) { about += &tr!("\n这个分支现在跟踪 {}，发布以后改成跟踪 {}。", up, to); }
                    self.ask(if g.is_new() { tr!("发布分支到 {}？", to) } else { tr!("推送到 {}？", to) }, about, if g.is_new() { tr("发布") } else { tr("推送") }, false, false, Op::Push(g));
                }
                Some((None, _, why)) => self.tell(why),
                None => {}
            },
            Go::PushAside => if let Some((n, g)) = self.git.repo().and_then(|r| Some((r.ahead, r.other.clone()?))) { let to = g.said(); self.ask(tr!("直接推送到 {}？", to), tr!("本地分支叫 {}，名字和远程的不一样。会把它的 {} 个提交直接放进 {}，其他人可以看到。", g.branch, n, to), tr("推送"), true, false, Op::Push(g)); },
            Go::Pull(how) => if let Some((n, up, set, only)) = self.git.repo().map(|r| (r.ahead, r.upstream.clone(), r.rebases, r.only)) {
                let (op, rebase) = (Op::Pull(how), how.unwrap_or(set));
                // One that only takes what comes makes nothing that has to be asked about.
                match up { Some(u) if n > 0 && !(only && how.is_none()) => self.ask(tr!("从 {} 拉取？", u), if rebase { tr!("这里还有 {} 个没推送的提交。远程也有新提交时，它们会接在远程的提交后面。", n) } else { tr!("这里还有 {} 个没推送的提交。远程也有新提交时，两边会合并成一个新的提交。", n) }, tr("拉取"), false, false, op), _ => self.git_do(op) }
            },
            Go::Onto => { self.pop_more("git-onto"); if let Some(m) = &mut self.menu { (m.find, m.least, m.most) = (Some(qingqi::edit::TextEdit::default()), 280.0, self.look.h32 * 9.5); } }
            Go::Rebase(b) => if let Some(r) = self.git.repo() {
                let (on, sent) = (r.branch.clone(), r.upstream.as_ref().is_some_and(|u| *u != b));
                let about = [Some(tr!("{} 自己的提交会重做一遍，接在 {} 的后面。有冲突时会恢复原样。", on, b)), sent.then(|| tr("已经推送过的提交重做以后，要强制推送才能更新远程，这里不做强制推送。").to_owned()), self.at_work()].into_iter().flatten().collect::<Vec<_>>().join("\n");
                self.ask(tr!("把 {} 变基到 {}？", on, b), about, tr("变基"), false, false, Op::Rebase(b));
            },
            Go::Stash => { self.name = qingqi::edit::TextEdit::default(); let n = self.git.repo().map_or(0, |r| r.staged.iter().chain(&r.files).filter(|f| !f.is_nested()).map(|f| &f.path).collect::<HashSet<_>>().len()); if let Some(at) = self.site() { self.dialog = Some(Dialog::Stash(n, self.loses(&at), at)); } }
            Go::Stashes => self.pop_more("git-stashes"),
            Go::Stashed(id) => self.pop_more(&format!("git-stash {id}")),
            Go::Aside(id) => self.act(Do::See(Of { commit: Some(id), staged: true, ..Of::default() }), w),
            Go::Unstash(id, drop) => self.git_do(Op::Unstash(id, drop)),
            Go::Forget(id) => if let Some(s) = self.git.repo().and_then(|r| r.stashes.iter().find(|s| s.id == id)) { let t = tr!("“{}”里的更改会丢掉，不能恢复。", cropped(&called(s), 60)); self.ask(tr("删除这个贮藏？"), t, tr("删除"), true, false, Op::Forget(id)); },
            Go::Sync => if let Some(r) = self.git.repo() {
                match r.pushes().map(|(n, g)| (n, g.clone())) { Some((n, g)) => { let about = if let Some(up) = &r.upstream { if r.only { tr!("先从 {} 拉取，再把 {} 个提交推送到 {}，其他人可以看到。Git 设置了 pull.ff=only，两边都有新提交时会停下，什么都不做。", up, n, g.said()) } else if r.rebases { tr!("先从 {} 拉取，这里的提交接在后面，再把 {} 个提交推送到 {}，其他人可以看到。", up, n, g.said()) } else { tr!("先从 {} 拉取，两边都有新提交时会合并，再把这里的 {} 个提交推送到 {}，其他人可以看到。", up, n, g.said()) } } else { tr!("会把这里的 {} 个提交推送到 {}，其他人可以看到。", n, g.said()) }; self.ask(tr("同步更改？"), about, tr("同步"), false, false, Op::Sync(Some(g))) } None if r.goal.is_none() => { let why = r.stuck(); self.tell(why) } None => self.git_do(Op::Sync(None)) }
            },
            Go::Fetch => self.git_do(Op::Fetch),
            Go::Undo => if let Some(c) = self.git.repo().and_then(|r| r.log.iter().find(|c| c.id == r.head)) { let about = tr!("“{}”里的改动会回到暂存里，文件不变。{}", cropped(&c.title, 60), if self.words.edit.text.trim().is_empty() { tr("说明会放回输入框。") } else { "" }); let id = c.id.clone(); self.ask(tr("撤销上次提交？"), about, tr("撤销提交"), false, false, Op::Undo(id)); },
            Go::Every(on) => if self.git.wide != on { self.keep.every = on; self.git.widen(on); self.panel.bench.log.to(0.0); self.save(); },
            Go::Low => { let low = self.split_at() + PAST + 1.0 >= self.rect("git-rest").map_or(0.0, |r| r[1] + r[3]); self.fold_log(low, 0); }
            Go::Tall => self.fold_log(self.keep.log == Some(1000), 1000),
            Go::Split => {}
            Go::Unfold(id) => { self.git.unfold(&id); self.panel.bench.tall.remove(&id); self.open_ones(); }
            Go::To(id) => match self.git.repo().and_then(|r| r.log.iter().position(|c| c.id.starts_with(&id))) {
                Some(i) => { if !self.git.inside.contains_key(&id) { self.git.unfold(&id); self.open_ones(); } let y = self.top_of(i); self.panel.bench.log.to((y - 24.0).max(0.0)); }
                None => self.tell(tr("那个提交还没有载入，往下滚动会继续载入")),
            },
            Go::Copy(s) => { w.copy_text(&s); self.tell(tr("已复制")); }
            Go::From(id) => { self.name = qingqi::edit::TextEdit::default(); if let Some(at) = self.site() { self.dialog = Some(Dialog::BranchAt(id, at)); } }
            Go::Whole(id) => self.act(Do::See(Of { commit: Some(id), ..Of::default() }), w),
        }
    }
    /// A menu in the place of the one with everything else.
    fn pop_more(&mut self, key: &str) {
        let rows = self.more_of(key, "").unwrap_or_default();
        if let Some(r) = self.rect("git-more") { self.pop(crate::menu::From::Button(key.into()), [r[0], r[1] - 6.0, r[2], r[3] + 12.0], qingqi::window::Side::Below, rows); }
    }
    /// What's in it, which may be others by now.
    pub fn more_of(&self, key: &str, find: &str) -> Option<Vec<Row>> {
        if key == "git-onto" { return Some(crate::menu::onto(&self.git, find)); }
        let v = self.git.repo().map_or(&[][..], |r| &r.stashes);
        if key == "git-stashes" { return Some(stashes(v)); }
        let id = key.strip_prefix("git-stash ")?;
        Some(v.iter().find(|s| s.id == id).map_or(vec![], stashed))
    }
    /// Says that sessions are at work here, if any are, before their files are others.
    fn at_work(&self) -> Option<String> { let n = self.git.repo().map_or(0, |r| self.busy_in(&r.root)); (n > 0).then(|| tr!("有 {} 个会话正在这个仓库里工作，它们用到的文件会跟着变。", n)) }
    /// Says that what sessions write while this is put aside may be lost, if any are at work there.
    pub fn loses(&self, at: &Site) -> Option<String> { let n = at.seen.as_ref().map_or(0, |r| self.busy_in(&r.root)); (n > 0).then(|| tr!("有 {} 个会话正在这个仓库里工作。它们在贮藏的那一刻写进文件的内容会丢掉，不能恢复，最好先等它们停下。", n)) }
    /// Brings both parts back, or folds one of them.
    fn fold_log(&mut self, back: bool, to: u16) {
        if back { self.keep.log = self.panel.bench.was.take().filter(|w| (1..1000).contains(w)); } else { if self.keep.log.is_none_or(|l| (1..1000).contains(&l)) { self.panel.bench.was = self.keep.log; } self.keep.log = Some(to); }
        self.save();
    }
    /// The keys go on from here once it's gone.
    fn near_to(&mut self, of: &Of) { if let Some(r) = self.git.repo() { let b = &mut self.panel.bench; if b.at.is_some() { (b.at, b.near) = (Some(of.clone()), place_of(r, of)); } } }
    /// Goes on by so many files, and brings that one into sight.
    fn step_file(&mut self, by: isize, range: bool) -> Option<Of> {
        let r = self.git.repo()?;
        let v: Vec<Option<Of>> = lines(r, &self.panel.bench.shut).iter().map(Line::of).collect();
        let files: Vec<usize> = v.iter().enumerate().filter(|l| l.1.is_some()).map(|l| l.0).collect();
        let now = self.panel.bench.at.as_ref().and_then(|a| files.iter().position(|i| v[*i].as_ref() == Some(a)));
        let to = now.map_or(if by == isize::MAX { files.len().checked_sub(1)? } else { 0 }, |n| (n as isize).saturating_add(by).clamp(0, files.len() as isize - 1) as usize);
        let i = *files.get(to)?;
        let of = v[i].clone()?;
        if range { if self.panel.bench.from.is_none() { self.panel.bench.from = self.panel.bench.at.clone(); } self.pick_file(of.clone(), true); } else { self.only_file(&of); }
        // The name of its group is above the first one.
        self.panel.bench.files.show(i as f32 * FILE, FILE, FILE);
        Some(of)
    }
    /// What the keys do in the list of files. False if that's for others.
    pub fn git_key(&mut self, k: &Key, m: Mods, w: &mut Window) -> bool {
        let list = self.panel.tab == Tab::Git;
        let at = self.panel.bench.at.clone();
        let screen = ((self.panel.bench.files.view / FILE) as isize - 1).max(1);
        match k {
            Key::Up | Key::Down if !m.alt && !m.ctrl => { let to = self.step_file(if *k == Key::Up { -1 } else { 1 }, m.shift && list); if !list && let Some(of) = to { self.act(Do::See(of), w); } }
            Key::PageUp | Key::PageDown if list => { self.step_file(if *k == Key::PageUp { -screen } else { screen }, m.shift); }
            Key::Home if list => { self.step_file(isize::MIN, m.shift); }
            Key::End if list => { self.step_file(isize::MAX, m.shift); }
            Key::Enter if list && m.ctrl => self.commit_now(),
            Key::Enter if list => if let Some(of) = at { self.act(Do::See(of), w); },
            Key::Text(s) if s == " " && list => if let Some(of) = at { let d = if of.staged { Deed::Unstage } else { Deed::Stage }; self.git_go(Go::One(of, d), w); },
            Key::Delete if list => if let Some(of) = at.filter(|o| !o.staged) { self.git_go(Go::One(of, Deed::Drop), w); },
            Key::Command('a') if list => if let Some(r) = self.git.repo() { let v = lines(r, &self.panel.bench.shut).iter().filter_map(Line::of).filter(|o| at.as_ref().is_none_or(|a| a.staged == o.staged)).collect(); self.panel.bench.picked = v; },
            Key::Escape if !list => self.act(Do::Shut, w),
            Key::Escape if !self.panel.bench.picked.is_empty() => self.panel.bench.picked.clear(),
            Key::Escape if !self.panel.over => self.focus = Focus::Say,
            _ => return false,
        }
        true
    }
    /// What can be done with the file that was pressed, and all those chosen with it.
    pub fn file_menu(&mut self, of: &Of) -> Vec<Row> {
        if of.commit.is_none() && !self.panel.bench.picked.contains(of) { self.only_file(of); }
        let Some(root) = self.git.repo().map(|r| r.root.clone()) else { return vec![] };
        let v = if of.commit.is_some() { self.git.file(of).cloned().into_iter().collect() } else { self.those(of) };
        let Some(f) = v.iter().find(|f| f.path == of.path) else { return vec![] };
        let (p, many) = (f.at(&root), v.len());
        let go = |s: String, sign: Sign, g: Go| entry(s, sign, Cmd::Do(Do::Git(g)));
        let mut o = vec![entry(tr("打开更改"), Sign::Diff, Cmd::Do(Do::See(of.clone())))];
        o.push(with(go(tr("打开文件").into(), Sign::Out, Go::Open(of.clone())), |e| e.off = !p.is_file()));
        if let Some(d) = p.ancestors().skip(1).find(|d| d.is_dir()) { o.push(entry(tr("打开所在目录"), Sign::Dir, Cmd::Show(d.to_string_lossy().into_owned()))); }
        if of.commit.is_none() && self.git.repo().is_some_and(|r| r.held().is_none()) {
            o.push(Row::Line);
            o.push(if of.staged { go(if many > 1 { tr!("取消暂存 {} 个文件", many) } else { tr("取消暂存").into() }, Sign::Minus, Go::One(of.clone(), Deed::Unstage)) } else { go(if many > 1 { tr!("暂存 {} 个文件", many) } else { tr("暂存").into() }, Sign::Plus, Go::One(of.clone(), Deed::Stage)) });
            if !of.staged { o.push(with(go(if many > 1 { tr!("放弃 {} 个文件的更改…", many) } else { tr("放弃更改…").into() }, Sign::Undo, Go::One(of.clone(), Deed::Drop)), |e| e.bad = true)); }
        }
        let copy = |f: &dyn Fn(&File) -> String| Cmd::CopyDir(v.iter().map(f).collect::<Vec<_>>().join("\n"));
        o.extend([Row::Line, entry(tr("复制路径"), Sign::Copy, copy(&|f| f.at(&root).to_string_lossy().into_owned())), entry(tr("复制相对路径"), Sign::Copy, copy(&|f| shown(&f.path).into_owned()))]);
        o
    }
    pub fn commit_menu(&self, id: &str) -> Vec<Row> {
        let Some(c) = self.git.repo().and_then(|r| r.log.iter().find(|c| c.id == id)) else { return vec![] };
        let go = |s: &str, sign: Sign, g: Go| entry(s, sign, Cmd::Do(Do::Git(g)));
        vec![go(tr("查看全部改动"), Sign::Diff, Go::Whole(c.id.clone())), Row::Line, go(tr("从这里新建分支…"), Sign::Branch, Go::From(c.id.clone())), Row::Line, go(tr("复制提交号"), Sign::Copy, Go::Copy(c.id.clone())), go(tr("复制说明"), Sign::Copy, Go::Copy(said(c)))]
    }
}
/// Takes out what isn't committed along with everything: what looks like it holds a secret, and repositories of their own. That has to be prepared by itself.
fn kept_out(v: &mut Vec<File>) -> (Vec<String>, Vec<String>) {
    let of = |f: &File| (!Git::risky(std::slice::from_ref(f)).is_empty(), f.is_nested());
    let all = v.iter().map(|f| (of(f), f.path.clone())).collect::<Vec<_>>();
    v.retain(|f| of(f) == (false, false));
    (all.iter().filter(|f| f.0.0 && !f.0.1).map(|f| f.1.clone()).collect(), all.into_iter().filter(|f| f.0.1).map(|f| f.1).collect())
}
/// The other ways to commit.
fn ways(r: &Repo) -> Vec<Row> {
    if let Some(h) = r.held() { return vec![Row::Head(h)]; }
    let last = r.log.iter().find(|c| c.id == r.head);
    let go = |s: &str, sign: Sign, y: Way, off: bool, why: &str| with(entry(s, sign, Cmd::Do(Do::Git(Go::Way(y)))), |e| { e.off = off; e.key = if off { why.into() } else { String::new() }; });
    let far = r.goal.is_none();
    let why = if r.remotes.is_empty() { tr("没有远程仓库") } else { tr("不在分支上") };
    vec![with(go(tr("提交"), Sign::Tick, Way::Commit, false, ""), |e| e.key = "Ctrl+Enter".into()), go(tr("修补上次提交"), Sign::Pen, Way::Amend, last.is_none_or(|c| !c.here), if last.is_none() { tr("还没有提交") } else { tr("已经推送") }), Row::Line, go(tr("提交并推送…"), Sign::Send, Way::Push, far, why), go(tr("提交并同步…"), Sign::Sync, Way::Sync, far, why), Row::Line, with(entry(tr("贮藏全部更改…"), Sign::Stash, Cmd::Do(Do::Git(Go::Stash))), |e| e.off = !stashable(r))]
}
/// There's something that could be put aside.
fn stashable(r: &Repo) -> bool { r.held().is_none() && !r.unborn && r.staged.iter().chain(&r.files).any(|f| !f.is_nested()) }
/// What the user has said of it, or where it's from.
pub fn called(s: &Stash) -> String { if !s.said.is_empty() { s.said.clone() } else if s.on.is_empty() { tr("没有说明").into() } else { tr!("{} 上的更改", s.on) } }
fn stashes(v: &[Stash]) -> Vec<Row> { if v.is_empty() { return vec![Row::Head(tr("没有贮藏").into())]; } v.iter().map(|s| with(entry(&called(s), Sign::Stash, Cmd::Do(Do::Git(Go::Stashed(s.id.clone())))), |e| e.key = crate::view::moment(s.at * 1000, false))).collect() }
fn stashed(s: &Stash) -> Vec<Row> {
    let go = |t: &str, sign: Sign, g: Go| entry(t, sign, Cmd::Do(Do::Git(g)));
    vec![Row::Head(called(s)), go(tr("查看更改"), Sign::Diff, Go::Aside(s.id.clone())), Row::Line, go(tr("应用"), Sign::Undo, Go::Unstash(s.id.clone(), false)), go(tr("应用并删除"), Sign::Undo, Go::Unstash(s.id.clone(), true)), with(go(tr("删除…"), Sign::Bin, Go::Forget(s.id.clone())), |e| e.bad = true)]
}
fn more(r: &Repo, wide: bool) -> Vec<Row> {
    let go = |s: &str, sign: Sign, g: Go, off: bool, key: String| with(entry(s, sign, Cmd::Do(Do::Git(g))), |e| { e.off = off; e.key = key; });
    let n = |n: u32| if n > 0 { n.to_string() } else { String::new() };
    let (send, last, held) = (r.pushes(), r.log.iter().find(|c| c.id == r.head), r.held().is_some());
    let mut v = vec![
        go(tr("拉取"), Sign::End, Go::Pull(None), held || r.upstream.is_none(), n(r.behind)), go(tr("拉取（合并）"), Sign::End, Go::Pull(Some(false)), held || r.upstream.is_none(), String::new()), go(tr("拉取（变基）"), Sign::End, Go::Pull(Some(true)), held || r.upstream.is_none(), String::new()),
        go(if send.is_some_and(|p| p.1.is_new()) { tr("发布分支…") } else { tr("推送…") }, Sign::Send, Go::Push, held || send.is_none(), n(r.sends)), go(tr("同步"), Sign::Sync, Go::Sync, held || r.goal.is_none(), String::new()), go(tr("获取"), Sign::Again, Go::Fetch, r.remotes.is_empty(), String::new()), Row::Line,
        go(tr("变基到…"), Sign::Branch, Go::Onto, held || r.unborn || r.branch.is_empty() || r.branches.len() + r.far.len() < 2, String::new()),
        go(tr("撤销上次提交…"), Sign::Undo, Go::Undo, held || last.is_none_or(|c| !c.here || c.parents.len() != 1), if last.is_some_and(|c| !c.here) { tr("已经推送").into() } else { String::new() }), Row::Line,
        go(tr("贮藏全部更改…"), Sign::Stash, Go::Stash, !stashable(r), String::new()),
    ];
    // The way it's done anyway isn't there twice.
    if !r.only { v.remove(if r.rebases { 2 } else { 1 }); }
    // The last one is what's wanted most, and the others are behind it.
    if let Some(s) = r.stashes.first() { v.push(go(tr("应用最近的贮藏并删除"), Sign::Undo, Go::Unstash(s.id.clone(), true), held, String::new())); v.push(go(tr("贮藏列表…"), Sign::Lines, Go::Stashes, false, r.stashes.len().to_string())); }
    v.extend([
        Row::Line, with(entry(tr("查看全部更改"), Sign::Diff, Cmd::Do(Do::AllChanges)), |e| e.off = r.staged.is_empty() && r.files.is_empty()),
        entry(if wide { tr("历史只显示当前分支") } else { tr("历史显示全部分支") }, Sign::Branch, Cmd::Do(Do::Git(Go::Every(!wide)))),
    ]);
    if let Some(g) = &r.other { v.insert(if r.only { 4 } else { 3 }, go(&tr!("直接推送到 {}…", g.said()), Sign::Send, Go::PushAside, held || r.ahead == 0, n(r.ahead))); }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    fn file(path: &str, how: How) -> File { File { path: path.into(), was: None, how, fresh: false, lines: None, mark: 0 } }
    #[test]
    fn the_page_is_shared() {
        assert_eq!(split(800.0, None), (416.0, 384.0));
        assert_eq!((split(800.0, Some(0)), split(800.0, Some(1000))), ((764.0, 36.0), (32.0, 768.0)));
        // Neither gets less than it needs, and where there isn't room for both one of them is folded.
        assert_eq!((split(800.0, Some(1)).1, split(800.0, Some(999)).0), (150.0, 200.0));
        assert_eq!((split(300.0, None), split(300.0, Some(700))), ((264.0, 36.0), (32.0, 268.0)));
        for room in 100..1500 { for s in 0..=1000 { let (a, b) = split(room as f32, Some(s)); assert!(a + b == room as f32 && a > 0.0 && b > 0.0); } }
        // The edge stays under the pointer, and near an end it folds.
        for low in 150..=600 { assert!((split(800.0, Some(shared(800.0, low as f32))).1 - low as f32).abs() <= 1.0, "{low}"); }
        assert_eq!((shared(800.0, 40.0), shared(800.0, 760.0), shared(800.0, -9.0), shared(0.0, 0.0)), (0, 1000, 0, 0));
    }
    #[test]
    fn the_large_button_does_what_is_next() {
        let r = |f: &dyn Fn(&mut Repo)| { let mut r = Repo { branch: "x".into(), remotes: vec!["origin".into()], goal: Some(git::goal("x", "origin", "x", false)), ..Repo::default() }; f(&mut r); next(&r, false) };
        assert_eq!(r(&|_| {}), Next::Nothing);
        assert_eq!(r(&|r| r.sends = 2), Next::Push(2));
        assert_eq!(r(&|r| r.behind = 3), Next::Pull(3));
        assert_eq!(r(&|r| (r.sends, r.behind) = (2, 3)), Next::Sync(3, 2));
        assert_eq!(r(&|r| r.goal = Some(git::goal("x", "origin", "x", true))), Next::Publish);
        assert_eq!(r(&|r| (r.goal, r.remotes) = (None, vec![])), Next::Nothing);
        // What isn't committed comes first, and what has been begun before that.
        assert_eq!(r(&|r| (r.sends, r.files) = (2, vec![file("a", How::New)])), Next::Commit(0));
        assert_eq!(r(&|r| (r.staged, r.files) = (vec![file("b", How::Gone)], vec![file("a", How::New)])), Next::Commit(1));
        assert_eq!(r(&|r| (r.staged, r.files, r.torn) = (vec![file("b", How::Gone)], vec![file("a", How::Torn)], 1)), Next::Held);
        assert_eq!(r(&|r| r.midst = Some("合并")), Next::Held);
        assert_eq!(next(&Repo::default(), true), Next::Amend);
    }
    #[test]
    fn groups_fold_and_files_are_found_in_them() {
        let r = Repo { staged: vec![file("a", How::New), file("d/b", How::Changed)], files: vec![file("d/b", How::Changed), file("c", How::Gone)], ..Repo::default() };
        let of = |staged, path: &str| Of { commit: None, staged, path: path.into() };
        let v = lines(&r, &[]);
        assert_eq!(v.iter().map(Line::of).collect::<Vec<_>>(), [None, Some(of(true, "a")), Some(of(true, "d/b")), None, Some(of(false, "d/b")), Some(of(false, "c"))]);
        assert_eq!(lines(&r, &[Group::Staged]).len(), 4);
        assert_eq!((place_of(&r, &of(true, "d/b")), place_of(&r, &of(false, "c")), place_of(&r, &of(true, "c"))), ((Some(Group::Staged), 1), (Some(Group::Files), 1), (None, 0)));
        assert!(lines(&Repo::default(), &[]).is_empty());
        assert_eq!((apart("a/b/c.x"), apart("c"), apart("a/b/")), (("c.x", "a/b"), ("c", ""), ("b", "a")));
    }
    #[test]
    fn every_way_to_pull_is_there_once() {
        let ways = |rebases, only| more(&Repo { upstream: Some("origin/x".into()), rebases, only, other: Some(crate::git::goal("main", "origin", "x", false)), ..Repo::default() }, true).iter().filter_map(|r| match r { Row::Do(e) => Some(e.label.clone()), _ => None }).take(5).collect::<Vec<_>>().join(" ");
        assert_eq!(ways(false, false), "拉取 拉取（变基） 推送… 直接推送到 origin/x… 同步");
        assert_eq!(ways(true, false), "拉取 拉取（合并） 推送… 直接推送到 origin/x… 同步");
        // Set to stop where it would have to do either, both can still be asked for.
        assert_eq!(ways(false, true), "拉取 拉取（合并） 拉取（变基） 推送… 直接推送到 origin/x…");
    }
    #[test]
    fn names_say_what_they_can() {
        let r = |kind, name: &str| Ref { kind, name: name.into() };
        let v = [r(RefKind::Now, "main"), r(RefKind::Branch, "a/b"), r(RefKind::Far, "origin/main"), r(RefKind::Far, "origin/c"), r(RefKind::Tag, "v1")];
        assert_eq!(marks(&v).iter().map(|m| (&*m.0.name, m.1)).collect::<Vec<_>>(), [("main", true), ("a/b", false), ("origin/c", false), ("v1", false)]);
        assert_eq!((cropped("abc", 3), cropped("feature/long-name", 10)), ("abc".into(), "featur…ame".into()));
        assert_eq!(cropped("一二三四五六七八九十", 6), "一二三…九十");
        assert_eq!(some(&["x/a".into(), "b".into(), "c".into(), "d".into()]), "a、b、c 等 4 个文件");
        let c = Commit { title: "t".into(), body: "b\n".repeat(40), ..Commit::default() };
        assert!(said(&c).starts_with("t\n\nb") && brief(&c).lines().count() == 15 && brief(&Commit { title: "t".into(), ..Commit::default() }) == "t");
        assert_eq!((letter(&File { fresh: true, ..file("a", How::New) }), letter(&file("a", How::Torn)), letter(&file("a", How::Moved))), ("U", "C", "R"));
    }
}
