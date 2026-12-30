//! What's looked at at the right: a file, how files differ, or something else that's read like one. It's remembered how one got there, so that one can go back. While nothing is open, the turns that changed files are listed.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use qingqi::el::{self, Cut, col, row, text};

use crate::app::{App, Do};
use crate::bend::mark;
use crate::flow::Flow;
use crate::git::{File, How, Of, Repo};
use crate::keep::short;
use crate::panel::{Panel, Tab};
use crate::paths::{Spot, aims, among, likely};
use crate::say::SEP;
use crate::search::{Told, outline};
use crate::signs::Sign;
use crate::talk::{From, Part, Turn};
use crate::turns::{self, Made};
use crate::view::{El, HEAD, moment};
use crate::words::tr;

/// In which session something was done, in which turn, and when, in milliseconds since 1970.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Whence { pub session: String, pub name: String, pub turn: Option<i64>, pub begun: f64 }
impl Whence {
    fn said(&self) -> String {
        let n = self.turn.and_then(|t| outline(&self.session)?.iter().position(|o| o.turn == t));
        join([n.map(|n| tr!("第 {} 轮", n + 1)).unwrap_or_default(), if self.begun > 0.0 { moment(self.begun as i64, false) } else { String::new() }, self.name.clone()])
    }
}
fn join<const N: usize>(v: [String; N]) -> String { v.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP) }

/// Something that can be looked at, and all it takes to get it once more.
#[derive(Clone)]
pub enum Go {
    /** A file, at a place in it. Then the turn that has changed it, and which of its files it is. */ File { path: PathBuf, spot: Option<Spot>, of: Option<(Arc<Made>, usize, Whence)> },
    /** What a link leads to, from a folder on. */ Link { to: String, dir: PathBuf },
    /** How a turn has changed files: one of them, or all. */ Turn { made: Arc<Made>, one: Option<usize>, whence: Whence },
    /** What all turns of a session have changed, and the turn one came from. `goes` when one of them isn't over. */ Session { whence: Whence, goes: bool, turn: Option<Box<Go>> },
    /** How a file differs in the repository, and what the commit is called, if it's in one. Without a file it's all of that. */ Git { root: PathBuf, file: Option<File>, of: Of, from: String },
    /** All that isn't committed. */ Changes(Arc<Repo>),
    /** All that a command wrote. */ Output(String),
}
/// What a difference is of, for people: a commit with this title, or what isn't in one yet.
fn stands(of: &Of, title: &str) -> String {
    match &of.commit { Some(c) => tr!("提交 {}{}{}", &c[..c.len().min(7)], if title.is_empty() { "" } else { SEP }, title), None => if of.staged { tr("暂存的更改") } else { tr("没提交的改动") }.into() }
}
/// It's there now: what it's called, where it's from, how many lines are new and gone in all of it, where it is if it's a file, and its text, unless it's a picture.
pub struct Got { pub go: Go, pub name: String, pub about: String, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub text: Option<String> }
/// What came of looking for it.
pub enum Came { Here(Box<Got>), /** Another program has it, or its folder if it could have run. */ Outside(Result<bool, String>), /** There's no such file. */ None(PathBuf) }

/// Gets it. That may take a while, so a thread of its own is to do it. `with` opens what can't be seen here.
pub fn get(go: Go, with: &str) -> Came {
    let here = |go: Go, name: String, about: String, file: Option<PathBuf>, text: Option<String>| Came::Here(Box::new(Got { go, name, about, lines: None, file, text }));
    let sum = |v: &mut dyn Iterator<Item = &File>| v.filter_map(|f| f.lines).reduce(|a, b| (a.0.saturating_add(b.0), a.1.saturating_add(b.1)));
    let with_lines = |c: Came, lines: Option<(u32, u32)>| match c { Came::Here(g) => Came::Here(Box::new(Got { lines, ..*g })), c => c };
    match &go {
        Go::Link { to, dir } => {
            let v = aims(to, dir);
            match v.iter().find(|a| a.0.exists()) {
                Some((p, spot)) => get(Go::File { path: p.canonicalize().unwrap_or_else(|_| p.clone()), spot: spot.clone(), of: None }, with),
                None => Came::None(likely(&v).map(|a| a.0.clone()).unwrap_or_default()),
            }
        }
        Go::File { path, .. } => {
            let path = path.clone();
            if !path.exists() { return Came::None(path); }
            let text = match read(&path) { Read::Outside => return Came::Outside(crate::paths::show(with, &path)), Read::Text(s) => Some(s), Read::Picture => None };
            here(go, name(&path), path.parent().map(|d| short(&d.to_string_lossy())).unwrap_or_default(), Some(path), text)
        }
        Go::Turn { made, one, whence } => {
            let i = one.and_then(|n| made.items.get(n));
            let (s, about) = (turns::told(made, *one, &turns::stores()), whence.said());
            let n = i.map_or_else(|| tr!("{} 个文件的改动", made.items.len()), |i| name(&i.path));
            let file = i.filter(|i| i.path.is_file()).map(|i| i.path.clone());
            let lines = i.map_or_else(|| made.lines(), |i| i.change.as_ref()?.lines);
            with_lines(here(go, n, about, file, Some(s)), lines)
        }
        Go::Session { whence, goes, .. } => {
            let (v, lost) = past(&whence.session, *goes);
            let all: Vec<&Made> = v.iter().map(|p| &*p.made).collect();
            let (m, s) = turns::sum(&all, &turns::stores());
            let (n, about) = (tr!("{} 个文件的改动", m.items.len()), join([tr("整个会话").into(), if v.len() > 1 { tr!("{} 轮合在一起", v.len()) } else { tr!("{} 轮", v.len()) }, whence.name.clone()]));
            with_lines(here(go, n, about, None, Some(if lost.is_empty() { s } else { format!("> {lost}\n\n{s}") })), m.lines())
        }
        Go::Git { root, file: Some(f), of, from } => {
            let s = crate::git::told(root, std::slice::from_ref(f), of, false);
            let at = Some(root.join(&f.path)).filter(|p| of.commit.is_none() && p.is_file());
            let (n, about) = (name(Path::new(&f.path)), stands(of, from));
            let lines = f.lines;
            with_lines(here(go, n, about, at, Some(if s.is_empty() { tr("没有可以显示的差异。\n").into() } else { s })), lines)
        }
        Go::Git { root, file: None, of, from } => {
            let v = of.commit.as_ref().and_then(|c| crate::git::inside(root, c).ok()).unwrap_or_default();
            let (n, about, s) = (tr!("{} 个文件的改动", v.len()), stands(of, from), crate::git::told(root, &v, of, true));
            with_lines(here(go, n, about, None, Some(if s.is_empty() { tr("没有改动文件。\n").into() } else { s })), sum(&mut v.iter()))
        }
        Go::Changes(r) => { let (n, s) = (r.staged.len() + r.torn.len() + r.files.len(), crate::git::all(r)); let lines = sum(&mut r.staged.iter().chain(&r.torn).chain(&r.files)); with_lines(here(go, tr!("{} 个文件的改动", n), tr("没提交的改动").into(), None, Some(s)), lines) }
        Go::Output(_) => Came::None(PathBuf::new()),
    }
}

/// A turn that has changed files: which one it is, its own number, when it began, how its message begins, and the files.
#[derive(Clone, PartialEq, Debug)]
pub struct Past { pub nth: usize, pub turn: i64, pub at: f64, pub said: String, pub made: Arc<Made> }
/// All of them in a session, the first one first, and what's to be said of those that aren't there. If the last one still `goes` on, it's not missed.
pub fn past(session: &str, goes: bool) -> (Vec<Past>, String) { let mut told = outline(session).unwrap_or_default(); if goes { told.pop(); } matched(told, turns::kept(session)) }
fn matched(told: Vec<Told>, mut kept: std::collections::HashMap<i64, (f64, Made)>) -> (Vec<Past>, String) {
    let (mut out, mut lost) = (vec![], vec![]);
    for (i, t) in told.iter().enumerate() {
        // What was written down of one that was taken back may have the same number.
        let next = told.get(i + 1).map_or(f64::MAX, |n| if n.at > 0.0 { n.at } else { f64::MAX });
        match kept.remove(&t.turn).filter(|k| k.0 + 2000.0 >= t.at && k.0 <= next) {
            Some((at, made)) => if !made.is_empty() { out.push(Past { nth: i + 1, turn: t.turn, at, said: t.said.clone(), made: Arc::new(made) }); },
            None => if t.did { lost.push((i + 1).to_string()); },
        }
    }
    let all = lost.len();
    if all > 6 { lost.truncate(5); }
    let lost = if all == 0 { String::new() } else { { let v = lost.join(tr("、")); tr!("第 {} 轮没有记录，这些轮里的改动不在这里。它们不是在桌面版里运行的，或者开始时来不及记录。", if all > 6 { tr!("{} 等 {}", v, all) } else { v }) } };
    (out, lost)
}

/// What's open.
pub struct Leaf { pub go: Go, pub name: String, pub about: String, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub holds: Holds }
pub enum Holds { Text(Vec<Turn>), Picture }
/// How one comes to look at something: it's new, and there may be another page that one goes back to in the end. Or it's there instead of what was, or one goes back to it or forward.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step { New(Option<Tab>), Same, Back, Forth }
/// So many are remembered to go back to.
const TRAIL: usize = 50;
impl Panel {
    /// Shows it. What was there before is only remembered, not kept.
    pub fn look(&mut self, l: Leaf, step: Step) {
        let spot = if let Go::File { spot, .. } = &l.go { spot.clone() } else { None };
        let mut at = 0.0;
        let was = self.leaf.take().map(|l| (l.go, self.flow.scroll.at));
        match step {
            Step::New(from) => {
                if self.tab == Tab::File && let Some(w) = was { self.was.push(w); if self.was.len() > TRAIL { self.was.remove(0); } } else { self.was.clear(); self.from = from; }
                self.next.clear();
            }
            Step::Same => {}
            Step::Back => { at = self.was.pop().map_or(0.0, |w| w.1); self.next.extend(was); }
            Step::Forth => { at = self.next.pop().map_or(0.0, |w| w.1); self.was.extend(was); }
        }
        // What a command wrote is shown from its end, and everything else from its beginning.
        self.flow = if matches!(l.go, Go::Output(_)) && at == 0.0 { Flow::default() } else { Flow::read(at) };
        if let Some(s) = spot.filter(|_| at == 0.0) { self.flow.aim(s); }
        (self.tab, self.leaf) = (Tab::File, Some(l));
    }
    /// What was read is let go of.
    pub fn shut(&mut self) { self.leaf = None; self.was.clear(); self.next.clear(); if let Some(t) = self.from.take() && self.tab == Tab::File { self.tab = t; self.scroll.to(0.0); } self.flow = Flow::default(); }
}

/// How much of a file is read, and how many of its lines are shown.
const READS: usize = 512 << 10;
const LINES: usize = 4000;
const PICTURES: &str = " png jpg jpeg webp gif svg bmp avif ico tiff ";
/// Those that say nothing here, or not all there is to them.
const OUTSIDE: &str = " html htm xhtml pdf doc docx xls xlsx ppt pptx odt ods odp epub mp4 webm mkv mov avi mp3 wav ogg flac m4a opus zip gz xz zst tar 7z rar deb rpm iso ttf otf woff woff2 sqlite db desktop ";

/// There's nothing of it to be read here.
pub fn is_other(p: &Path) -> bool { among(p, OUTSIDE) || among(p, PICTURES) }
/// What can be done with a file here.
pub enum Read { Text(String), Picture, /** It's for another program. */ Outside }
pub fn read(p: &Path) -> Read {
    use std::io::Read as _;
    if !p.is_file() || among(p, OUTSIDE) { return Read::Outside; }
    if among(p, PICTURES) { return Read::Picture; }
    let mut b = vec![];
    if std::fs::File::open(p).and_then(|f| f.take(READS as u64 + 1).read_to_end(&mut b)).is_err() { return Read::Outside; }
    let long = b.len() > READS;
    b.truncate(READS);
    // Half of a letter may be at the end.
    let s = match std::str::from_utf8(&b) { Ok(s) => s, Err(e) if long && e.error_len().is_none() => std::str::from_utf8(&b[..e.valid_up_to()]).unwrap(), Err(_) => return Read::Outside };
    if s.contains('\0') { return Read::Outside; }
    let end = p.extension().map_or(String::new(), |e| e.to_string_lossy().to_lowercase());
    // Nothing in it is to look as if it came from here.
    if among(p, " md markdown ") && !long { return Read::Text(s.replace('\u{1f}', "")); }
    // Changes have numbers of their own, and a diagram is drawn.
    let drawn = matches!(&*end, "diff" | "patch" | "mmd" | "mermaid");
    Read::Text(fenced(s, &if drawn { end } else { format!("{}{end}", crate::md::LINED) }, long))
}
/// As a block of code, with the beginning of it only if there's too much.
pub fn fenced(s: &str, of: &str, long: bool) -> String {
    let mut most = 2;
    let mut run = 0;
    for c in s.chars() { if c == '`' { run += 1; most = most.max(run); } else { run = 0; } }
    let fence = "`".repeat(most + 1);
    let end = s.match_indices('\n').nth(LINES - 1).map_or(s.len(), |i| i.0);
    let cut = long || end < s.len();
    format!("{}{fence}{of}\n{}\n{fence}\n", if cut { tr!("> 文件太长，只显示前 {} 行。\n\n", s[..end].lines().count()) } else { String::new() }, s[..end].trim_end_matches('\n'))
}
pub fn page(s: String) -> Holds { let mut t = Turn::new(From::Nobody); t.parts.push(Part::Say(s)); Holds::Text(vec![t]) }
/// The name of a file.
pub fn name(p: &Path) -> String { p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()) }

/// So many files of a turn are listed, and so many turns at once.
const FEW: usize = 6;
pub const TURNS: usize = 40;

impl App {
    /// How many lines are new and gone.
    fn plus(&self, l: Option<(u32, u32)>) -> Vec<El> { let t = &self.tone; l.filter(|l| *l != (0, 0)).map_or(vec![], |(p, m)| vec![self.small(format!("+{p}"), if p > 0 { t.ok } else { t.faint }), self.small(format!("−{m}"), if m > 0 { t.bad } else { t.faint })]) }
    /// Beside each other, with what's chosen marked.
    fn ways(&self, v: [(&str, &str, bool, Do); 2]) -> El {
        let (l, t) = (&self.look, &self.tone);
        let round = (l.r10 - 2.0).max(0.0);
        let on = v.iter().find(|w| w.2).map(|w| w.0);
        let way = |(key, s, on, act): (&str, &str, bool, Do)| row().key(key).label(s).h(l.h32 - 4.0).px(12.0).center_y().radius(round).hover(if on { [0; 4] } else { t.over }).on_press(if on { Do::Nothing } else { act }).child(self.small(s, if on { t.ink } else { t.dim }));
        row().w_full().px(16.0).pb(10.0).child(row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("ways", on, round, t.pick)).children(v.map(way)))
    }
    pub fn leaf(&self, e: El, w: f32, h: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        let Some(f) = &n.leaf else { return e.child(self.list()) };
        let b = |s: Sign, key: &str, hint: &str, act: Do| self.button(s, 30.0, l.r6, 15.0, key, hint, act);
        let back = !n.was.is_empty() || n.from.is_some();
        let bar = row().w_full().h(46.0).pl(if back || !n.next.is_empty() { 8.0 } else { 18.0 }).pr(8.0).gap(2.0).center_y().children(back.then(|| b(Sign::Left, "leaf-back", tr("返回（Alt+←）"), Do::Back)))
            .children((!n.next.is_empty()).then(|| b(Sign::Right, "leaf-next", tr("前进（Alt+→）"), Do::Forth)))
            .child(col().grow(1.0).pl(if back { 4.0 } else { 0.0 }).child(row().w_full().gap(7.0).center_y().children(f.file.as_ref().map(|p| self.logo(&p.to_string_lossy(), 15.0))).child(text(f.name.as_str(), l.t3, t.ink).bold().cut(Cut::Middle)).children(self.plus(f.lines)))
                .children((!f.about.is_empty()).then(|| text(f.about.as_str(), l.t4, t.dim).cut(if matches!(f.go, Go::File { .. }) { Cut::Path } else { Cut::End }))))
            .children(f.file.as_ref().map(|p| b(Sign::Out, "leaf-out", tr("用默认程序打开"), Do::Outside(p.clone()))))
            .children(f.file.as_ref().and_then(|p| p.parent()).map(|d| b(Sign::Dir, "leaf-dir", tr("打开所在目录"), Do::Outside(d.into()))))
            .child(b(Sign::Close, "leaf-shut", tr("关闭"), Do::Shut));
        // Both ways to look at it, if there's something to be seen in each, or how far it goes.
        let ways = match &f.go {
            Go::File { of: Some((m, i, _)), .. } if m.items[*i].change.as_ref().is_some_and(crate::sides::One::shows) => Some(self.ways([("way-diff", tr("差异"), false, Do::Flip), ("way-file", tr("内容"), true, Do::Flip)])),
            Go::Turn { made, one: Some(i), .. } if made.items[*i].size.is_some() && !among(&made.items[*i].path, OUTSIDE) => Some(self.ways([("way-diff", tr("差异"), true, Do::Flip), ("way-file", tr("内容"), false, Do::Flip)])),
            Go::Turn { one: None, whence, .. } if !whence.session.is_empty() => Some(self.ways([("way-turn", tr("这一轮"), true, Do::Flip), ("way-all", tr("整个会话"), false, Do::Flip)])),
            Go::Session { turn: Some(_), .. } => Some(self.ways([("way-turn", tr("这一轮"), false, Do::Flip), ("way-all", tr("整个会话"), true, Do::Flip)])),
            _ => None,
        };
        let low = ways.is_some() as u8 as f32 * (l.h32 + 10.0);
        let e = e.child(bar).children(ways);
        match &f.holds {
            Holds::Text(_) => e.child(el::el().key("leaf").w_full().grow(1.0)),
            Holds::Picture => {
                let p = f.file.as_deref().unwrap_or(Path::new(""));
                e.child(col().w_full().grow(1.0).center().child(match self.pics.of(p) {
                    Some(o) => { let (pw, ph) = o.fit((w - 32.0) * self.k, (h - HEAD - 46.0 - 32.0 - low).max(40.0) * self.k); self.shot(&o, pw, ph, l.r10).key("leaf-pic").label(tr("查看大图")).hint(tr("查看大图")).on_press(Do::Show(p.into())) }
                    None => self.t(tr("这个文件已经不在了"), t.dim),
                }))
            }
        }
    }
    /// The turns that changed files, the last one first.
    fn list(&self) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = col().w_full().grow(1.0).key("shelf").px(8.0).pb(14.0).scroll(self.panel.scroll.at);
        let Some((_, v, lost)) = &self.panel.past else { return e.child(self.nothing(tr("正在读取"), None)) };
        let lost = || (!lost.is_empty()).then(|| col().w_full().px(10.0).pt(12.0).child(text(lost.as_str(), l.t4, t.faint).cut(Cut::Wrap(8)).line(l.t4 * 1.5)));
        if v.is_empty() { return e.child(self.nothing(tr("这个会话里还没有改动文件。点对话里的文件或链接，也在这里打开"), None)).children(lost()); }
        let mut e = e.child(row().key("past-all").label(tr("这个会话的全部改动")).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Every).child(self.sign(Sign::Diff, 15.0, t.dim)).child(self.t(tr("这个会话的全部改动"), t.ink).grow(1.0)).child(self.small(tr!("{} 轮", v.len()), t.faint)));
        for (i, p) in v.iter().enumerate().rev().take(self.panel.shown) {
            let m = &p.made;
            e = e.child(el::el().h(8.0)).child(row().key(format!("past-{}", p.turn)).label(tr!("第 {} 轮", p.nth)).w_full().h(l.h34).px(10.0).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Past(i, None))
                .child(self.t(tr!("第 {} 轮", p.nth), t.ink).bold()).child(self.small(moment(p.at as i64, false), t.dim)).child(self.small(p.said.as_str(), t.faint).grow(1.0)).children(if m.items.len() > 1 { self.plus(m.lines()) } else { vec![] }));
            let few = if m.items.len() > FEW + 1 { FEW } else { m.items.len() };
            for (j, f) in m.items.iter().take(few).enumerate() {
                let how = f.change.as_ref().map(|c| c.how);
                let dir = f.path.parent().map(|d| m.trees.as_ref().and_then(|t| d.strip_prefix(&t.0.root).ok()).map_or_else(|| short(&d.to_string_lossy()), |d| d.to_string_lossy().into_owned())).unwrap_or_default();
                e = e.child(row().key(format!("pf-{}-{j}", p.turn)).label(name(&f.path)).w_full().h(30.0).px(10.0).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Past(i, Some(j)))
                    .child(self.logo(&f.path.to_string_lossy(), 15.0)).child(row().grow(1.0).gap(7.0).center_y().child(text(name(&f.path), l.t3, if f.size.is_some() { t.ink } else { t.dim }).cut(Cut::Middle)).children((!dir.is_empty()).then(|| text(dir, l.t4, t.faint).cut(Cut::Path))))
                    .children(how.filter(|h| *h != How::Changed).map(|h| self.small(h.word(), t.dim))).children(self.plus(f.change.as_ref().and_then(|c| c.lines))));
            }
            if few < m.items.len() { e = e.child(row().key(format!("pm-{}", p.turn)).label(tr("其他文件")).w_full().h(30.0).pl(33.0).pr(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Past(i, None)).child(self.small(tr!("另外 {} 个文件", m.items.len() - few), t.dim))); }
        }
        if v.len() > self.panel.shown { e = e.child(el::el().h(8.0)).child(row().key("past-more").label(tr("更早的")).w_full().h(l.h34).px(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Earlier).child(self.small(tr!("显示更早的 {} 轮", v.len() - self.panel.shown), t.dim))); }
        e.children(lost())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn files_are_read_or_left_to_others() {
        let d = std::env::temp_dir().join(format!("lmd-leaf-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let of = |n: &str, b: &[u8]| { std::fs::write(d.join(n), b).unwrap(); match read(&d.join(n)) { Read::Text(s) => s, Read::Picture => "图".into(), Read::Outside => "外".into() } };
        assert_eq!(of("a.md", "# 好\n".as_bytes()), "# 好\n");
        assert_eq!(of("a.rs", b"let a = `x```;\n"), "````file\u{1f}rs\nlet a = `x```;\n````\n");
        assert_eq!([of("a.html", b"<p>"), of("a.png", b"x"), of("a.bin", b"a\0b"), of("b.txt", b"\xff\xfe")], ["外", "图", "外", "外"]);
        assert!(matches!(read(&d), Read::Outside) && matches!(read(&d.join("none")), Read::Outside));
        let long = "好\n".repeat(5000);
        let s = of("long.txt", long.as_bytes());
        assert!(s.starts_with("> 文件太长，只显示前 4000 行。") && s.lines().count() < 4010);
        let s = of("wide.txt", "好".repeat(READS).as_bytes());
        assert!(s.starts_with("> 文件太长") && s.len() < READS + 200);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_turn_is_known_by_its_number_and_its_time() {
        let t = |turn, at, did| Told { turn, at, said: format!("问 {turn}"), did };
        let made = |n: &str| Made { items: vec![turns::Item { path: n.into(), size: None, change: None }], trees: None };
        let told = || vec![t(1, 1000.0, true), t(6, 50_000.0, true), t(9, 0.0, true), t(12, 90_000.0, false), t(20, 120_000.0, true)];
        // The second has the number of one that was taken back, long before.
        let kept = || [(1, (1500.0, made("a"))), (6, (2000.0, made("b"))), (20, (121_000.0, made("c"))), (30, (1.0, made("d")))].into_iter().collect();
        let (v, lost) = matched(told(), kept());
        assert_eq!(v.iter().map(|p| (p.nth, p.turn, &*p.said)).collect::<Vec<_>>(), [(1, 1, "问 1"), (5, 20, "问 20")]);
        assert!(lost.starts_with("第 2、3 轮没有记录"), "{lost}");
        assert!(matched((1..20).map(|i| t(i, 0.0, true)).collect(), Default::default()).1.starts_with("第 1、2、3、4、5 等 19 轮没有记录"));
        assert_eq!(matched(vec![], kept()), (vec![], String::new()));
    }
    #[test]
    fn one_goes_back_the_way_one_came() {
        let mut p = Panel::new(true);
        let l = |s: &str| Leaf { go: Go::Output(s.into()), name: s.into(), about: String::new(), lines: None, file: None, holds: Holds::Picture };
        let at = |p: &Panel| (p.leaf.as_ref().map(|l| l.name.clone()).unwrap_or_default(), p.was.len(), p.next.len());
        p.tab = Tab::File;
        p.look(l("a"), Step::New(Some(Tab::File)));
        p.look(l("b"), Step::New(None));
        p.look(l("c"), Step::New(None));
        assert_eq!(at(&p), ("c".into(), 2, 0));
        p.look(l("b"), Step::Back);
        assert_eq!(at(&p), ("b".into(), 1, 1));
        p.look(l("c"), Step::Forth);
        p.look(l("b"), Step::Back);
        p.look(l("d"), Step::New(None));
        assert_eq!(at(&p), ("d".into(), 2, 0));
        // From the repository a new way begins, and in the end one is there again.
        p.tab = Tab::Git;
        p.look(l("e"), Step::New(Some(Tab::Git)));
        assert_eq!(at(&p), ("e".into(), 0, 0));
        p.shut();
        assert!(p.leaf.is_none() && p.tab == Tab::Git);
    }
}
