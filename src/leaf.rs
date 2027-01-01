//! What's looked at at the right: a file, how files differ, or something else that's read like one. The files that turns have changed are listed beside it, or instead while nothing is looked at. What's open has tabs, see `tabs.rs`.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use qingqi::el::{self, Color, Cut, col, row, text};
use qingqi::keys::{Key, Mods};
use qingqi::window::Window;

use crate::app::{App, Do, Focus};
use crate::bend::mark;
use crate::changes::{LETTER, ink_of};
use crate::git::{File, How, Of, Repo};
use crate::keep::short;
use crate::look::Look;
use crate::panel::{Tab, about};
use crate::paths::{Spot, aims, among, likely};
use crate::say::SEP;
use crate::search::{Told, outline};
use crate::signs::Sign;
use crate::tabs::{Pic, SIDE};
use crate::talk::{From, Part, Turn};
use crate::turns::{self, Left, Made};
use crate::view::{El, moment};
use crate::words::tr;

/// In which session something was done, in which turn, and when, in milliseconds since 1970.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Whence { pub session: String, pub name: String, pub turn: Option<i64>, pub begun: f64 }
impl Whence {
    /// Which one of the session's turns it is, from 1.
    fn nth(&self) -> Option<usize> { let t = self.turn?; Some(outline(&self.session)?.iter().position(|o| o.turn == t)? + 1) }
    fn said(&self) -> String {
        if self.turn.is_none() && self.begun <= 0.0 { return tr("整个会话").into(); }
        join([self.nth().map(|n| tr!("第 {} 轮", n)).unwrap_or_default(), if self.begun > 0.0 { moment(self.begun as i64, false) } else { String::new() }])
    }
}
pub fn join<const N: usize>(v: [String; N]) -> String { v.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP) }

/// Something that can be looked at, and all it takes to get it once more.
#[derive(Clone)]
pub enum Go {
    /** A file, at a place in it. Then the turn that has changed it, and which of its files it is. */ File { path: PathBuf, spot: Option<Spot>, of: Option<(Arc<Made>, usize, Whence)> },
    /** What a link leads to, from a folder on. */ Link { to: String, dir: PathBuf },
    /** How a turn has changed files: one of them, or all. */ Turn { made: Arc<Made>, one: Option<usize>, whence: Whence },
    /** What all turns of a session have changed. `goes` when one of them isn't over. */ Session { whence: Whence, goes: bool },
    /** How a file differs in the repository, and what the commit is called, if it's in one. Without a file it's all of that. */ Git { root: PathBuf, file: Option<File>, of: Of, from: String },
    /** All that isn't committed. */ Changes(Arc<Repo>),
    /** All that a command wrote. */ Output(String),
}
impl Go {
    fn whence(&self) -> Option<&Whence> { match self { Go::File { of: Some((.., w)), .. } | Go::Turn { whence: w, .. } | Go::Session { whence: w, .. } => Some(w), _ => None } }
}
/// What a difference is of, for people: a commit with this title, or what isn't in one yet.
fn stands(of: &Of, title: &str) -> String {
    match &of.commit { Some(_) if of.staged => tr!("贮藏{}{}", SEP, title), Some(c) => tr!("提交 {}{}{}", &c[..c.len().min(7)], if title.is_empty() { "" } else { SEP }, title), None => if of.staged { tr("暂存的更改") } else { tr("未提交的改动") }.into() }
}
/// It's there now: what it's called, where it's from, how many lines are new and gone in all of it, where it is if it's a file, and its text, unless it's a picture. `many` files are in it if it isn't about only one.
pub struct Got { pub go: Go, pub name: String, pub many: usize, pub about: String, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub text: Option<String> }
/// What came of looking for it.
pub enum Came { Here(Box<Got>), /** Another program has it, or its folder if it could have run. */ Outside(Result<bool, String>), /** There's no such file. */ None(PathBuf), /** It can't be shown here. */ Unfit }

/// Gets it. That may take a while, so a thread of its own is to do it. `with` opens what can't be seen here, if anything is to.
pub fn get(go: Go, with: Option<&str>) -> Came {
    let here = |go: Go, name: String, about: String, file: Option<PathBuf>, text: Option<String>| Came::Here(Box::new(Got { go, name, many: 0, about, lines: None, file, text }));
    let sum = |v: &mut dyn Iterator<Item = &File>| v.filter_map(|f| f.lines).reduce(|a, b| (a.0.saturating_add(b.0), a.1.saturating_add(b.1)));
    let with_lines = |c: Came, lines: Option<(u32, u32)>| match c { Came::Here(g) => Came::Here(Box::new(Got { lines, ..*g })), c => c };
    let of_many = |c: Came, many: usize| match c { Came::Here(g) => Came::Here(Box::new(Got { name: tr!("{} 个文件的改动", many), many, ..*g })), c => c };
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
            let text = match read(&path) { Read::Outside => return with.map_or(Came::Unfit, |w| Came::Outside(crate::paths::show(w, &path))), Read::Text(s) => Some(s), Read::Picture => None };
            here(go, name(&path), path.parent().map(|d| short(&d.to_string_lossy())).unwrap_or_default(), Some(path), text)
        }
        Go::Turn { made, one, whence } => {
            let i = one.and_then(|n| made.items.get(n));
            let (s, about) = (turns::told(made, *one, &turns::stores()), whence.said());
            let n = i.map_or_else(String::new, |i| name(&i.path));
            let file = i.filter(|i| i.path.is_file()).map(|i| i.path.clone());
            let lines = i.map_or_else(|| made.lines(), |i| i.change.as_ref()?.lines);
            let (many, c) = (made.items.len(), i.is_none());
            let g = with_lines(here(go.clone(), n, about, file, Some(s)), lines);
            if c { of_many(g, many) } else { g }
        }
        Go::Session { whence, goes } => {
            let (v, lost) = matched_in(&whence.session, *goes);
            let m = turns::sum(&v.iter().map(|p| &p.1).collect::<Vec<_>>(), &turns::stores()).made;
            let s = if m.is_empty() && !v.is_empty() { tr("文件已全部恢复原状。\n").into() } else { turns::told(&m, None, &turns::stores()) };
            let about = join([tr("整个会话").into(), if v.len() > 1 { tr!("{} 轮合并", v.len()) } else { tr!("{} 轮", v.len()) }]);
            of_many(with_lines(here(go, String::new(), about, None, Some(if lost.is_empty() { s } else { format!("{s}\n\n> {lost}\n") })), m.lines()), m.items.len())
        }
        Go::Git { root, file: Some(f), of, from } => {
            let s = crate::git::told(root, std::slice::from_ref(f), of, false);
            let at = Some(root.join(&f.path)).filter(|p| of.commit.is_none() && p.is_file());
            let (n, about) = (name(Path::new(&f.path)), stands(of, from));
            let lines = f.lines;
            with_lines(here(go, n, about, at, Some(if s.is_empty() { tr("无可显示的 Diff。\n").into() } else { s })), lines)
        }
        Go::Git { root, file: None, of, from } => {
            let within = |of: &Of| { let v = of.commit.as_ref().and_then(|c| crate::git::inside(root, c).ok()).unwrap_or_default(); let s = crate::git::told(root, &v, of, true); (v, s) };
            let (mut v, mut s) = within(of);
            // Files that git didn't know when they were put aside are in a commit of their own.
            if of.staged && let Some(c) = crate::git::fresh(root, of.commit.as_deref().unwrap_or_default()) { let (w, t) = within(&Of { commit: Some(c), ..Of::default() }); v.extend(w); s += &t; }
            let about = stands(of, from);
            of_many(with_lines(here(go, String::new(), about, None, Some(if s.is_empty() { tr("无改动文件。\n").into() } else { s })), sum(&mut v.iter())), v.len())
        }
        Go::Changes(r) => { let (n, s) = (r.staged.len() + r.files.len(), crate::git::all(r)); let lines = sum(&mut r.staged.iter().chain(&r.files)); of_many(with_lines(here(go, String::new(), tr("未提交的改动").into(), None, Some(s)), lines), n) }
        Go::Output(_) => Came::None(PathBuf::new()),
    }
}

/// Files that have changed since something was asked for: what's left of it all by now, folder by folder, and those that came and went.
#[derive(Clone, PartialEq, Debug)]
pub struct Past { pub whence: Whence, pub made: Arc<Made>, gone: Vec<String>, dirs: Vec<Arc<Dir>>, /** Not all is known of how many lines have changed. */ vague: bool }
/// A folder, as it's called from the one that's worked in, and which of the files are in it.
#[derive(Clone, PartialEq, Debug)]
struct Dir { name: String, files: Range<usize> }
impl Past {
    /// `v` is what's put together, and `before` what the turns before that did.
    pub fn of(v: &[&Made], before: &[&Made], whence: Whence, dir: &Path) -> Past {
        let Left { mut made, mut gone, vague } = turns::sum(v, &turns::stores());
        // What an earlier turn had made and this one has cleared away came and went as well.
        let temp = turns::passing(before.iter().copied(), &made);
        for i in temp.into_iter().rev() { gone.push(made.items.remove(i).path); if i < made.each.len() { made.each.remove(i); } }
        gone.sort_by(|a, b| turns::in_order(a, b));
        let gone = gone.iter().map(|g| g.strip_prefix(dir).map_or_else(|_| short(&g.to_string_lossy()), |g| g.to_string_lossy().into_owned())).collect();
        Past { dirs: folders(&made, dir), made: Arc::new(made), whence, gone, vague }
    }
    /// A file that can be seen itself in the list.
    fn is_seen(&self, i: usize) -> bool { let f = &self.made.items[i]; f.size.is_some() && among(&f.path, PICTURES) }
    /// Which folder a file is in is said once: above those in it, or beside it where it's the only one everywhere.
    fn is_flat(&self) -> bool { self.dirs.iter().all(|d| d.name.is_empty() || d.files.len() == 1 && !self.is_seen(d.files.start)) }
}
/// The folder that's worked in comes first, then those in it, and then all others.
fn folders(m: &Made, dir: &Path) -> Vec<Arc<Dir>> {
    let mut v: Vec<(bool, Dir)> = vec![];
    for (i, f) in m.items.iter().enumerate() {
        let d = f.path.parent().unwrap_or(Path::new("/"));
        let (far, name) = d.strip_prefix(dir).map_or_else(|_| (true, short(&d.to_string_lossy())), |d| (false, d.to_string_lossy().into_owned()));
        match v.last_mut().filter(|l| l.1.name == name) { Some(l) => l.1.files.end = i + 1, None => v.push((far, Dir { name, files: i..i + 1 })) }
    }
    v.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    v.into_iter().map(|d| Arc::new(d.1)).collect()
}
/// The files in the order they have in the list, by their numbers.
pub fn order(m: &Made, dir: &Path) -> Vec<usize> {
    let mut v: Vec<usize> = (0..m.items.len()).collect();
    let of = |i: usize| { let f = &m.items[i]; let d = f.path.parent().unwrap_or(Path::new("/")); let (far, name) = d.strip_prefix(dir).map_or((true, d), |d| (false, d)); (far, name, f.size.is_some() && among(&f.path, PICTURES)) };
    v.sort_by(|a, b| of(*a).cmp(&of(*b)).then_with(|| turns::in_order(&m.items[*a].path, &m.items[*b].path)));
    v
}
fn matched_in(session: &str, goes: bool) -> (Vec<(i64, Made)>, String) {
    let mut told = outline(session).unwrap_or_default();
    // One that still goes on isn't missed.
    if goes { told.pop(); }
    matched(told, turns::kept(session))
}
/// What all turns of a session have changed, and what's to be said of those that nothing is known of. There's nothing if none of them changed files.
pub fn past(whence: Whence, goes: bool, dir: &Path) -> (Option<Past>, String) {
    let (v, lost) = matched_in(&whence.session, goes);
    ((!v.is_empty()).then(|| Past::of(&v.iter().map(|d| &d.1).collect::<Vec<_>>(), &[], whence, dir)), lost)
}
fn matched(told: Vec<Told>, mut kept: std::collections::HashMap<i64, (f64, Made)>) -> (Vec<(i64, Made)>, String) {
    let (mut out, mut lost) = (vec![], vec![]);
    for (i, t) in told.iter().enumerate() {
        // What was written down of one that was taken back may have the same number.
        let next = told.get(i + 1).map_or(f64::MAX, |n| if n.at > 0.0 { n.at } else { f64::MAX });
        match kept.remove(&t.turn).filter(|k| k.0 + 2000.0 >= t.at && k.0 <= next) {
            Some((_, made)) => if !made.is_empty() { out.push((t.turn, made)); },
            None => if t.did { lost.push((i + 1).to_string()); },
        }
    }
    let all = lost.len();
    if all > 6 { lost.truncate(5); }
    let lost = if all == 0 { String::new() } else { { let v = lost.join(tr("、")); tr!("第 {} 轮无记录，可能修改过文件", if all > 6 { tr!("{} 等 {}", v, all) } else { v }) } };
    (out, lost)
}

/// What's open.
pub struct Leaf { pub go: Go, pub name: String, pub many: usize, pub about: String, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub holds: Holds }
pub enum Holds { Text(Vec<Turn>), Picture, /** Nothing, and why. */ None(&'static str) }
/// How one comes to look at something: it's new, and there may be another page that one goes back to in the end. It may only be there until something else is. Or it's there instead of what was, or one goes back to it or forward.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step { New(Option<Tab>), Peek(Option<Tab>), Same, Back, Forth, /** It's in the tab that's on, as it was left there. */ Again }
/// How much of a file is read, and how many of its lines are shown.
const READS: usize = 512 << 10;
const LINES: usize = 4000;
const PICTURES: &str = " png jpg jpeg webp gif svg bmp avif ico tiff ";
/// Those that say nothing here, or not all there is to them.
const OUTSIDE: &str = " html htm xhtml pdf doc docx xls xlsx ppt pptx odt ods odp epub mp4 webm mkv mov avi mp3 wav ogg flac m4a opus zip gz xz zst tar 7z rar deb rpm iso ttf otf woff woff2 sqlite db desktop ";

/// It may look like text to a program, but isn't any.
pub fn is_closed(p: &Path) -> bool { among(p, " pdf doc docx xls xlsx ppt pptx odt ods odp epub ") }
/// It's shown how it has changed, if that's known. A new picture is shown as it is.
pub fn differs(i: &turns::Item) -> bool { i.size.is_none() || i.change.as_ref().is_some_and(|c| c.how != How::New || !among(&i.path, PICTURES)) }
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
    format!("{}{fence}{of}\n{}\n{fence}\n", if cut { tr!("> 文件过长，仅显示前 {} 行。\n\n", s[..end].lines().count()) } else { String::new() }, s[..end].trim_end_matches('\n'))
}
pub fn page(s: String) -> Holds { let mut t = Turn::new(From::Nobody); t.parts.push(Part::Say(s)); Holds::Text(vec![t]) }
/// The name of a file.
pub fn name(p: &Path) -> String { p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned()) }

/// How high what's above the list is, and what's above what's open.
const HEADING: f32 = 46.0;
const ABOVE: f32 = 40.0;
/// How high a row of the list is, how far one in a folder is in, how high pictures are there, how wide they are at least, and what's between them.
const HIGH: f32 = 32.0;
const STEP: f32 = 18.0;
const PIC: f32 = 64.0;
const TILE: f32 = 88.0;
const GAP: f32 = 8.0;
/// A row of the list: a folder, a file by its place among all of them, some that are pictures, those that came and went, and one of those.
#[derive(Clone, PartialEq, Debug)]
enum Line { Dir(Arc<Dir>, bool), File { i: usize, deep: bool, /** It's said beside it. */ dir: Option<Arc<Dir>> }, Pics(Vec<usize>, bool), Temp(bool), Gone(usize) }
const TEMP: &str = "went";
/// So many pictures are beside each other where the list is so wide.
fn across(w: f32) -> usize { (((w - 32.0 - STEP + GAP) / (TILE + GAP)) as usize).max(2) }
fn lines(p: &Past, flip: &BTreeSet<String>, across: usize) -> Vec<Line> {
    let flat = p.is_flat();
    let mut v = vec![];
    for d in &p.dirs {
        let named = !flat && !d.name.is_empty();
        let open = !named || !flip.contains(&format!("dir-{}", d.name));
        if named { v.push(Line::Dir(d.clone(), open)); }
        if !open { continue; }
        let (pics, rest): (Vec<usize>, Vec<usize>) = d.files.clone().partition(|i| p.is_seen(*i));
        v.extend(rest.into_iter().map(|i| Line::File { i, deep: !flat, dir: Some(d).filter(|d| flat && !d.name.is_empty()).cloned() }));
        v.extend(pics.chunks(across).map(|c| Line::Pics(c.to_vec(), !flat)));
    }
    if !p.gone.is_empty() {
        let open = flip.contains(TEMP);
        v.push(Line::Temp(open));
        if open { v.extend((0..p.gone.len()).map(Line::Gone)); }
    }
    v
}
/// The list as it's drawn, which stays so until other files have changed, a folder is opened or closed, or there's another width for it: its rows, how wide the numbers are, what they come to, and how high all rows are.
pub struct Rows { of: (Arc<Made>, BTreeSet<String>, usize, f32), v: Vec<Line>, cols: f32, sum: Option<(u32, u32)>, high: f32 }
/// A name that's cut: one written from right to left may come out wider than it was cut for, and ends where its room does.
pub fn ends(s: impl Into<String>, size: f32, c: Color, cut: Cut) -> El {
    let s = s.into();
    let back = s.chars().any(|c| matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{feff}' | '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}'));
    let e = text(s, size, c).cut(cut);
    // What is put around that is still beside it.
    if back { row().child(col().scroll(0.0).child(e)) } else { e }
}
impl Line {
    /// What there is in it to go to.
    fn keys(&self, p: &Past) -> Vec<String> {
        let file = |i: &usize| format!("see-{}", p.made.items[*i].path.display());
        match self { Line::Dir(d, _) => vec![format!("dir-{}", d.name)], Line::File { i, .. } => vec![file(i)], Line::Pics(v, _) => v.iter().map(file).collect(), Line::Temp(_) => vec![TEMP.into()], Line::Gone(i) => vec![format!("went-{i}")] }
    }
    fn high(&self, l: &Look) -> f32 { if matches!(self, Line::Pics(..)) { (PIC + l.t4 * 1.5 + 2.0 + GAP).round() } else { HIGH } }
}
/// How wide a number with a sign before it is at most, and how wide two of them are beside each other.
fn digits(n: u32, size: f32) -> f32 { ((n.checked_ilog10().unwrap_or(0) + 2) as f32 * size * 0.66).ceil() + 2.0 }
fn wide((a, b): (u32, u32), size: f32) -> f32 { [a, b].iter().filter(|n| **n > 0).map(|n| digits(*n, size) + 6.0).sum::<f32>() - 6.0 }

impl App {
    /// How many lines are new and gone.
    fn plus(&self, l: Option<(u32, u32)>) -> Vec<El> { let t = &self.tone; let (p, m) = l.unwrap_or_default(); [(p, format!("+{p}"), t.ok), (m, format!("−{m}"), t.bad)].into_iter().filter(|n| n.0 > 0).map(|(_, s, c)| self.small(s, c)).collect() }
    /// Beside each other, with what's chosen marked. One that does nothing isn't there to be chosen.
    fn either(&self, v: [(&str, &str, bool, Do); 2]) -> El {
        let (l, t) = (&self.look, &self.tone);
        let round = (l.r10 - 2.0).max(0.0);
        let on = v.iter().find(|w| w.2).map(|w| w.0);
        let way = |(key, s, on, act): (&str, &str, bool, Do)| row().key(key).label(s).h(l.h32 - 4.0).px(10.0).center_y().radius(round).hover(if on || act == Do::Nothing { [0; 4] } else { t.over }).child(self.small(s, if on { t.ink } else if act == Do::Nothing { t.faint } else { t.dim })).on_press(if on { Do::Nothing } else { act });
        row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("ways", on, round, t.pick)).children(v.map(way))
    }
    pub fn leaf(&self, mut e: El, w: f32, h: f32) -> El {
        let n = &self.panel;
        let h = self.below_tabs(h);
        if !n.tabs.is_empty() { e = e.child(self.tabs(w)); }
        if n.on.is_none() { return self.list(e, w, h); }
        if !self.has_side() { return e.child(self.leaf_page(w, h)); }
        e.child(row().w_full().grow(1.0).child(el::el().key("leaf-side").w(SIDE).h_full()).child(el::el().w(1.0).h_full().fill(self.tone.line)).child(self.leaf_page((w - SIDE - 1.0).max(0.0), h)))
    }
    /// Where a file is: from the folder that's worked in, or from the repository, if it's about how it has changed there.
    fn place_of(&self, f: &Leaf) -> String {
        let Some(p) = f.go.place() else { return String::new() };
        let dir = match &f.go { Go::File { .. } => None, Go::Git { root, .. } => Some(root.as_path()), _ => self.desk.root().map(|s| Path::new(&s.dir)) };
        dir.and_then(|d| p.strip_prefix(d).ok()).map_or_else(|| short(&p.to_string_lossy()), |p| p.to_string_lossy().into_owned())
    }
    /// What's said of it beside that: where it's from, and whose it is while another one is shown.
    pub fn told_of(&self, f: &Leaf) -> String {
        let other = f.go.whence().filter(|w| self.desk.root().is_none_or(|s| s.id != w.session)).map_or(String::new(), |w| w.name.clone());
        let (file, about) = (matches!(f.go, Go::File { .. }), f.about.clone());
        let s = join([if file { String::new() } else { about }, other]);
        if s.is_empty() || f.go.place().is_none() { s } else { format!("{SEP}{s}") }
    }
    /// What's open, with where it's from above it.
    fn leaf_page(&self, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = col().w(w).grow(if self.has_side() { 0.0 } else { 1.0 }).h_full();
        let Some(f) = &self.panel.leaf else { return e };
        let (place, told) = (self.place_of(f), self.told_of(f));
        // What's said of it has its room first, and the folders of its path are left out before its name is.
        let room = self.panel.told.min(if place.is_empty() { f32::MAX } else { (w * 0.4).max(0.0) });
        let said = if place.is_empty() { text(told, l.t4, t.dim).cut(Cut::End) } else { row().child(ends(place, l.t4, t.dim, Cut::Path).pr(room)).children((room > 0.0).then(|| text(told, l.t4, t.dim).cut(Cut::End).w(room).pin(None, Some(0.0), Some(0.0), None))) };
        // Both ways to look at it, if there's something to be seen in each.
        let ways = match &f.go {
            Go::File { of: Some((m, i, _)), .. } if m.items[*i].change.as_ref().is_some_and(crate::sides::One::shows) => Some(self.either([("way-diff", tr("Diff"), false, Do::Flip), ("way-file", tr("内容"), true, Do::Flip)])),
            Go::Turn { made, one: Some(i), .. } if made.items[*i].size.is_some() && !among(&made.items[*i].path, OUTSIDE) => Some(self.either([("way-diff", tr("Diff"), true, Do::Flip), ("way-file", tr("内容"), false, Do::Flip)])),
            _ => None,
        };
        let e = e.child(row().w_full().h(ABOVE).px(crate::flow::side(w)).gap(8.0).center_y().child(row().grow(1.0).key("leaf-from").hint(self.panel.now().map_or("", |o| &*o.said)).child(said)).children(self.plus(f.lines)).children(ways));
        let none = |s: &str| col().w_full().grow(1.0).center().child(self.t(s, t.dim));
        match &f.holds {
            Holds::Text(_) => e.child(el::el().key("leaf").w_full().grow(1.0)),
            Holds::None(why) => e.child(none(tr(why))),
            Holds::Picture => {
                let p = f.file.as_deref().unwrap_or(Path::new(""));
                let Some(o) = self.pics.of(p) else { return e.child(none(tr("文件不存在"))) };
                let (pw, ph) = o.fit((w - 32.0).max(1.0) * self.k, (h - ABOVE - 32.0).max(40.0) * self.k);
                e.child(col().w_full().grow(1.0).center().child(self.shot(&o, pw, ph, l.r10).key("leaf-pic").label(tr("查看大图")).hint(tr("查看大图")).on_press(Do::Show(p.into()))))
            }
        }
    }
    pub fn listed(&self) -> Option<&Past> { self.panel.past.as_ref()?.1.as_ref() }
    /// The files that turns have changed.
    pub fn list(&self, e: El, w: f32, h: f32) -> El {
        let Some((_, _, lost)) = &self.panel.past else { return e };
        let Some(p) = self.listed() else { 
            // Of turns that nothing is known about it can't be said that they changed nothing.
            return e.child(if lost.is_empty() { self.nothing(tr("暂无改动"), None) } else { col().w_full().grow(1.0).center().child(row().key("past-lost").on_press(Do::Nothing).hint(lost.as_str()).px(10.0).py(6.0).child(self.small(tr("无改动记录"), self.tone.faint))) })
        };
        self.panel.pics.borrow_mut().clear();
        let head = HEADING;
        let n = self.rows(p, w);
        let e = e.child(self.about_all(p, n.sum, lost, w).h(head));
        let (v, c) = (&n.v, n.cols);
        let (at, room) = (self.panel.scroll.at, h - head);
        // Only those in sight are there, and only their pictures are read.
        let (mut above, mut below, mut rows) = (0.0, 0.0, vec![]);
        for x in v {
            let high = x.high(&self.look);
            if above + below + high < at && rows.is_empty() { above += high; } else if above + rows.len() as f32 * HIGH > at + room { below += high; } else { rows.push(self.shelf_row(p, x, c, w - 16.0).h(high)); }
        }
        let mut s = col().w_full().grow(1.0).key("shelf").px(8.0).scroll(at);
        if p.made.is_empty() { s = s.child(self.nothing(tr("文件已全部恢复原状"), None)); }
        s = s.child(el::el().w_full().h(above)).children(rows).child(el::el().w_full().h(below));
        e.child(s.child(el::el().h(14.0)))
    }
    /// How high all of it is.
    pub fn rows_high(&self, p: &Past, w: f32) -> f32 { HEADING + self.rows(p, w).high + 14.0 }
    /// What's in the list where it's so wide.
    pub fn rows(&self, p: &Past, w: f32) -> Rc<Rows> {
        let (n, size) = (across(w), self.look.t4);
        let mut kept = self.panel.rows.borrow_mut();
        if let Some(r) = &*kept && Arc::ptr_eq(&r.of.0, &p.made) && r.of.1 == self.panel.flip && (r.of.2, r.of.3) == (n, size) { return r.clone(); }
        let v = lines(p, &self.panel.flip, n);
        let r = Rc::new(Rows { high: v.iter().map(|x| x.high(&self.look)).sum(), v, cols: self.cols(p), sum: p.made.lines(), of: (p.made.clone(), self.panel.flip.clone(), n, size) });
        *kept = Some(r.clone());
        r
    }
    /// Above the list: what the session's turns come to, and the way to all of it at once.
    fn about_all(&self, p: &Past, sum: Option<(u32, u32)>, lost: &str, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let whole = tr("查看全部改动");
        let see = row().key("see-all").label(whole).hint(whole).h(28.0).px(8.0).radius(l.r6).center_y().hover(t.over).on_press(Do::Every).child(self.small("Diff", t.dim));
        let mark = (!lost.is_empty()).then(|| row().key("past-lost").on_press(Do::Nothing).hint(lost).h(28.0).px(2.0).center_y().child(self.sign(Sign::Info, 14.0, t.faint)));
        // The numbers end where those below do.
        let lines = sum.filter(|n| *n != (0, 0) && !p.vague && w > 240.0).map(|n| self.counted(Some(n), 0.0));
        row().w_full().pl(16.0).pr(if lines.is_some() { 16.0 + LETTER + 8.0 } else { 8.0 }).gap(6.0).center_y().child(text(tr!("改动了 {} 个文件", p.made.items.len()), l.t3, t.ink).cut(Cut::End)).children(mark).child(el::el().grow(1.0)).children((!p.made.is_empty()).then_some(see)).children(lines)
    }
    /// How much room numbers need in all rows.
    fn cols(&self, p: &Past) -> f32 {
        let size = self.look.t4;
        let mut c = 0f32;
        for i in p.made.items.iter().enumerate().filter(|i| !p.is_seen(i.0)).map(|i| i.1) {
            match i.change.as_ref().and_then(|c| c.lines) {
                Some(n) => c = c.max(wide(n, size)),
                None => if let Some(n) = i.size { c = c.max(about(&crate::paths::size(n), size) * 1.1 + 2.0); },
            }
        }
        c
    }
    /// New and gone lines, which end where those of the row before do.
    fn counted(&self, n: Option<(u32, u32)>, room: f32) -> El { let e = row().gap(6.0).children(self.plus(n)); if room > 0.0 { row().w(room).child(el::el().grow(1.0)).child(e) } else { e } }
    fn shelf_row(&self, p: &Past, x: &Line, c: f32, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let open = self.row_on();
        let at = |k: &str, e: El| if open == Some(k) { e.fill(t.pick) } else { e };
        let at = |k: &str, e: El| if self.focus == Focus::Shelf && self.panel.at.as_deref() == Some(k) { at(k, e).border(t.accent) } else { at(k, e) };
        if let Line::Pics(v, deep) = x { return self.tiles(p, v, *deep, w, &at); }
        let key = x.keys(p).remove(0);
        let mut e = at(&key, row().key(&*key).w_full().px(8.0).radius(l.r6 + 2.0).center_y());
        let turn = |open: bool| row().w(STEP).child(self.sign(if open { Sign::Down } else { Sign::Right }, 12.0, t.dim));
        match x {
            Line::Pics(..) => e,
            Line::Dir(d, open) => {
                let lines = p.made.items[d.files.clone()].iter().filter_map(|i| i.change.as_ref()?.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1));
                e.label(&*d.name).hover(t.over).on_press(Do::Limb(key)).child(turn(*open)).child(row().grow(1.0).gap(8.0).center_y().child(ends(d.name.as_str(), l.t3, t.dim, Cut::Path)).children((d.files.len() > 1).then(|| self.small(d.files.len().to_string(), t.faint)))).children((!open).then(|| self.counted(lines, c))).child(el::el().w(8.0 + LETTER))
            }
            Line::Temp(open) => e.label(tr("展开")).hover(t.over).on_press(Do::Limb(key)).child(turn(*open)).child(self.small(tr!("已清理的临时文件 {} 个", p.gone.len()), t.dim).grow(1.0)),
            Line::Gone(i) => e.child(el::el().w(STEP)).child(text(p.gone[*i].as_str(), l.t4, t.faint).cut(Cut::Path).grow(1.0)),
            Line::File { i, deep, dir } => {
                let f = &p.made.items[*i];
                let n = name(&f.path);
                let change = f.change.as_ref();
                let ink = if f.size.is_some() { t.ink } else { t.dim };
                if *deep { e = e.child(el::el().w(STEP)); }
                // What it was called is only said as far as it was another name, or in another folder.
                let was = change.filter(|c| c.how == How::Moved).and_then(|c| c.was.as_deref()).map(|w| { let (a, b) = (Path::new(w), Path::new(&change.unwrap().path)); if a.parent() == b.parent() { name(a) } else { w.to_owned() } });
                let mut said = row().pl(8.0).pr(10.0).grow(1.0).gap(8.0).center_y().child(ends(&*n, l.t3, ink, Cut::Middle));
                // Where there's no room for it, the pointer has it said.
                if let Some(o) = &was && w <= 300.0 { e = e.hint(format!("← {o}")); }
                if let Some(w) = was.as_ref().filter(|_| w > 300.0) { said = said.child(ends(format!("← {w}"), l.t4, t.dim, Cut::Path)); }
                if let Some(d) = dir { said = said.child(ends(d.name.as_str(), l.t4, t.dim, Cut::Path)); }
                e = e.label(&*n).hover(t.over).on_press(Do::Past(*i)).child(self.logo(&f.path.to_string_lossy(), 16.0)).child(said).child(el::el().w(if w < SIDE { 0.0 } else { 10.0 }));
                let how = row().pl(8.0).child(match change { Some(c) => row().size(LETTER, HIGH).center().key(format!("how-{}", f.path.display())).hint(c.how.word()).on_press(Do::Past(*i)).child(text(c.how.letter(), l.t4, ink_of(c.how, t)).mono()), None => row().w(LETTER) });
                e.child(match (change.and_then(|c| c.lines), f.size) { (None, Some(n)) => row().w(c).child(el::el().grow(1.0)).child(self.small(crate::paths::size(n), t.dim)), (n, _) => self.counted(n, c) }).child(how)
            }
        }
    }

    /// Pictures beside each other, each with its name.
    fn tiles(&self, p: &Past, v: &[usize], deep: bool, w: f32, at: &dyn Fn(&str, El) -> El) -> El {
        let (l, t) = (&self.look, &self.tone);
        let n = across(w + 16.0) as f32;
        let inside = if deep { STEP } else { 0.0 };
        let one = ((w - 16.0 - inside + GAP) / n - GAP).floor();
        row().w_full().pl(8.0 + inside).gap(GAP).children(v.iter().map(|i| {
            let f = &p.made.items[*i];
            let (n, key) = (name(&f.path), format!("see-{}", f.path.display()));
            let said = join([n.clone(), f.change.as_ref().map(|c| c.how.word().to_owned()).unwrap_or_default(), f.size.map(crate::paths::size).unwrap_or_default()]);
            let shot = self.pics.of(&f.path).map(|o| { let (a, b) = o.fit(one * self.k, PIC * self.k); (o, a, b) });
            // Before it's drawn, so that it isn't taken for clearer than it was.
            let face = shot.as_ref().map(|s| self.face(s));
            let seen = match &shot { Some((o, a, b)) => self.shot(o, *a, *b, l.r6), None => self.sign(Sign::Pic, 18.0, t.faint) };
            self.panel.pics.borrow_mut().push(Pic { file: f.path.clone(), shot, face });
            col().w(one).gap(2.0).child(at(&key, row().key(&*key).label(&*n).hint(said).w(one).h(PIC).center().radius(l.r6).fill(t.code).hover(t.over).on_press(Do::Past(*i)).child(seen))).child({ let on = self.row_on() == Some(&*key); row().w(one).center_x().radius(4.0).fill(if on { t.pick } else { [0; 4] }).child(ends(n, l.t4, if on { t.ink } else { t.dim }, Cut::Middle)) })
        }))
    }

    /// Has the keys go through the list, if it's there.
    pub fn shelf_in(&mut self) -> bool {
        if self.panel.tab != Tab::File || !self.has_out() || self.panel.on.is_some() { return false; }
        let Some(p) = self.listed() else { return false };
        let n = self.rows(p, self.rows_wide());
        let Some(first) = n.v.iter().flat_map(|l| l.keys(p)).find(|k| Some(k) == self.panel.at.as_ref()).or_else(|| Some(n.v.first()?.keys(p).remove(0))) else { return false };
        (self.panel.at, self.focus) = (Some(first), Focus::Shelf);
        true
    }
    /// The keys are for the list, or for what was opened from there.
    pub fn in_shelf(&self) -> bool { self.focus == Focus::Shelf && self.panel.tab == Tab::File && self.dialog.is_none() && self.picker.is_none() && self.has_out() && (self.has_rows() || self.panel.from() == Some(Tab::File)) }
    /// Shows what's in a folder, or doesn't any more.
    pub fn shelf_turn(&mut self, key: &str) { let k = key.to_owned(); if !self.panel.flip.remove(&k) { self.panel.flip.insert(k); } (self.panel.at, self.focus) = (Some(key.into()), Focus::Shelf); }
    /// What the keys do in there. False if that's for others.
    pub fn shelf_key(&mut self, k: &Key, m: Mods, w: &mut Window) -> bool {
        if m.ctrl || m.alt { return false; }
        if self.panel.on.is_some() { if *k == Key::Escape { self.act(Do::Shut, w); return true; } if !self.has_rows() { self.focus = Focus::Say; return false; } }
        let Some(p) = self.listed() else { return false };
        let n = self.rows(p, self.rows_wide());
        let v = &n.v;
        if v.is_empty() { return false; }
        // Which row it is, and which one in that if there are several.
        let (i, j) = v.iter().enumerate().find_map(|(i, l)| Some((i, l.keys(p).iter().position(|k| Some(k) == self.panel.at.as_ref())?))).unwrap_or((0, 0));
        let page = ((self.panel.scroll.view / HIGH) as usize).saturating_sub(1).max(1);
        let (keys, open) = (v[i].keys(p), match v[i] { Line::Dir(_, o) | Line::Temp(o) => Some(o), _ => None });
        let up = v[..i].iter().rposition(|l| matches!(l, Line::Dir(..) | Line::Temp(_)));
        let (to, one) = match k {
            Key::Up => (i.saturating_sub(1), j), Key::Down => (i + 1, if i + 1 < v.len() { j } else { 0 }), Key::Home => (0, 0), Key::End => (v.len(), usize::MAX), Key::PageUp => (i.saturating_sub(page), j), Key::PageDown => (i + page, j),
            Key::Left if j > 0 => (i, j - 1),
            Key::Right if j + 1 < keys.len() => (i, j + 1),
            Key::Left if open.is_none() => (up.unwrap_or(i), 0),
            Key::Right if open == Some(true) || matches!((&v[i], v.get(i + 1)), (Line::Pics(..), Some(Line::Pics(..)))) => (i + 1, 0),
            Key::Left if open == Some(false) => (i, 0),
            Key::Right if open.is_none() => (i, j),
            Key::Left | Key::Right => { self.shelf_turn(&keys[0]); return true; }
            Key::Enter => {
                match &v[i] { Line::File { i, .. } => { let i = *i; self.act(Do::Past(i), w); } Line::Pics(v, _) => { let i = v[j]; self.act(Do::Past(i), w); } Line::Gone(_) => {} _ => self.shelf_turn(&keys[0]) }
                self.focus = Focus::Shelf;
                return true;
            }
            _ => { self.focus = Focus::Say; return *k == Key::Escape; }
        };
        let to = to.min(v.len() - 1);
        let keys = v[to].keys(p);
        let (y, high) = (v[..to].iter().map(|l| l.high(&self.look)).sum(), v[to].high(&self.look));
        self.panel.at = Some(keys[one.min(keys.len() - 1)].clone());
        self.panel.scroll.show(y, high, HIGH);
        true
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
        assert!(s.starts_with("> 文件过长，仅显示前 4000 行。") && s.lines().count() < 4010);
        let s = of("wide.txt", "好".repeat(READS).as_bytes());
        assert!(s.starts_with("> 文件过长") && s.len() < READS + 200);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn a_turn_is_known_by_its_number_and_its_time() {
        let t = |turn, at, did| Told { turn, at, said: format!("问 {turn}"), did };
        let made = |n: &str| Made { items: vec![turns::Item { path: n.into(), size: None, change: None }], ..Made::default() };
        let told = || vec![t(1, 1000.0, true), t(6, 50_000.0, true), t(9, 0.0, true), t(12, 90_000.0, false), t(20, 120_000.0, true)];
        // The second has the number of one that was taken back, long before.
        let kept = || [(1, (1500.0, made("a"))), (6, (2000.0, made("b"))), (20, (121_000.0, made("c"))), (30, (1.0, made("d")))].into_iter().collect();
        let (v, lost) = matched(told(), kept());
        assert_eq!(v.iter().map(|p| p.0).collect::<Vec<_>>(), [1, 20]);
        assert!(lost.starts_with("第 2、3 轮无记录"), "{lost}");
        assert!(matched((1..20).map(|i| t(i, 0.0, true)).collect(), Default::default()).1.starts_with("第 1、2、3、4、5 等 19 轮无记录"));
        let (v, lost) = matched(vec![], kept());
        assert!(v.is_empty() && lost.is_empty());
    }
    #[test]
    fn a_folder_is_named_once() {
        let of = |v: &[&str], gone: &[&str]| { let made = Made { items: v.iter().map(|p| turns::Item { path: p.into(), size: Some(1), change: None }).collect(), ..Made::default() }; Past { dirs: folders(&made, Path::new("/w")), made: Arc::new(made), whence: Whence::default(), gone: gone.iter().map(|g| g.to_string()).collect(), vague: false } };
        let said = |p: &Past, flip: &[&str]| lines(p, &flip.iter().map(|f| f.to_string()).collect(), 2).iter().map(|l| match l { Line::Dir(d, o) => format!("{}{}", if *o { "v " } else { "> " }, d.name), Line::File { i, deep, dir } => format!("{}{}{}", if *deep { "  " } else { "" }, name(&p.made.items[*i].path), dir.as_ref().map_or(String::new(), |d| format!(" ({})", d.name))), Line::Pics(v, _) => v.iter().map(|i| name(&p.made.items[*i].path)).collect::<Vec<_>>().join(" | "), Line::Temp(o) => format!("{} went", if *o { "v" } else { ">" }), Line::Gone(i) => format!("- {}", p.gone[*i]) }).collect::<Vec<_>>();
        // Where no folder has more than one, there's no level for them.
        assert_eq!(said(&of(&["/w/a", "/w/b", "/w/src/x"], &[]), &[]), ["a", "b", "x (src)"]);
        // Pictures come after the others, beside each other.
        assert_eq!(said(&of(&["/w/1.png", "/w/2.png", "/w/3.png", "/w/z", "/w/src/x.png"], &[]), &[]), ["  z", "1.png | 2.png", "3.png", "v src", "x.png"]);
        let p = of(&["/etc/a", "/etc/b", "/w/z", "/w/src/x", "/w/src/y", "/w/src/app/m"], &["t"]);
        assert_eq!(said(&p, &[]), ["  z", "v src", "  x", "  y", "v src/app", "  m", "v /etc", "  a", "  b", "> went"]);
        assert_eq!(said(&p, &["dir-src", "dir-/etc", TEMP]), ["  z", "> src", "v src/app", "  m", "> /etc", "v went", "- t"]);
    }
    #[test]
    fn a_card_has_the_order_of_the_list() {
        let v = ["/etc/a", "/w/src/app/m", "/w/src/9.png", "/w/src/x10", "/w/src/x2", "/w/z"];
        let made = Made { items: v.iter().map(|p| turns::Item { path: p.into(), size: Some(1), change: None }).collect(), ..Made::default() };
        assert_eq!(order(&made, Path::new("/w")), [5, 4, 3, 2, 1, 0]);
    }
}
