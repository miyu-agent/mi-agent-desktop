//! What's looked at at the right: a file, how files differ, or something else that's read like one. It's remembered how one got there, so that one can go back. While nothing is open, the files that turns have changed are listed.

use std::collections::BTreeSet;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use qingqi::el::{self, Cut, col, row, text};
use qingqi::keys::{Key, Mods};
use qingqi::window::Window;

use crate::app::{App, Do, Focus};
use crate::bend::mark;
use crate::flow::Flow;
use crate::git::{File, How, Of, Repo};
use crate::keep::short;
use crate::look::Look;
use crate::panel::{Panel, Tab, about};
use crate::paths::{Spot, aims, among, likely};
use crate::say::SEP;
use crate::search::{Told, outline};
use crate::signs::Sign;
use crate::talk::{From, Part, Turn};
use crate::turns::{self, Left, Made};
use crate::view::{El, HEAD, moment};
use crate::words::tr;

/// In which session something was done, in which turn, and when, in milliseconds since 1970.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Whence { pub session: String, pub name: String, pub turn: Option<i64>, pub begun: f64 }
impl Whence {
    /// Which one of the session's turns it is, from 1, and whether it's the last.
    fn nth(&self) -> Option<(usize, bool)> { let (t, v) = (self.turn?, outline(&self.session)?); let n = v.iter().position(|o| o.turn == t)?; Some((n + 1, n + 1 == v.len())) }
    fn said(&self) -> String {
        if self.turn.is_none() && self.begun <= 0.0 { return tr("整个会话").into(); }
        join([self.nth().map(|n| tr!("第 {} 轮", n.0)).unwrap_or_default(), if self.begun > 0.0 { moment(self.begun as i64, false) } else { String::new() }])
    }
}
/// Whether this is the last turn of these, if any is known. One that still goes on comes after it, unless it's that one.
fn is_last(turn: i64, v: impl DoubleEndedIterator<Item = Option<i64>>, goes: bool) -> Option<bool> {
    let mut v = v.rev().flatten();
    let last = v.next()?;
    Some(last == turn || goes && v.next() == Some(turn))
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
impl Go {
    /// The turn that one can go back to from here, or that this is about.
    fn whence_of_turn(&self) -> Option<&Whence> { match self { Go::Session { turn, .. } => turn.as_ref()?.whence(), g => g.whence() } }
    fn whence(&self) -> Option<&Whence> { match self { Go::File { of: Some((.., w)), .. } | Go::Turn { whence: w, .. } | Go::Session { whence: w, .. } => Some(w), _ => None } }
}
/// What a difference is of, for people: a commit with this title, or what isn't in one yet.
fn stands(of: &Of, title: &str) -> String {
    match &of.commit { Some(c) => tr!("提交 {}{}{}", &c[..c.len().min(7)], if title.is_empty() { "" } else { SEP }, title), None => if of.staged { tr("暂存的更改") } else { tr("没提交的改动") }.into() }
}
/// It's there now: what it's called, where it's from, how many lines are new and gone in all of it, where it is if it's a file, and its text, unless it's a picture.
pub struct Got { pub go: Go, pub name: String, pub about: String, /** Which turn of its session it's from, and whether that was the last one then. */ pub nth: Option<(usize, bool)>, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub text: Option<String> }
/// What came of looking for it.
pub enum Came { Here(Box<Got>), /** Another program has it, or its folder if it could have run. */ Outside(Result<bool, String>), /** There's no such file. */ None(PathBuf) }

/// Gets it. That may take a while, so a thread of its own is to do it. `with` opens what can't be seen here.
pub fn get(go: Go, with: &str) -> Came {
    let here = |go: Go, name: String, about: String, file: Option<PathBuf>, text: Option<String>| Came::Here(Box::new(Got { nth: go.whence_of_turn().and_then(Whence::nth), go, name, about, lines: None, file, text }));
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
            let (v, _, lost) = matched_in(&whence.session, *goes);
            let m = turns::sum(&v.iter().map(|p| &p.made).collect::<Vec<_>>(), &turns::stores()).made;
            let s = if m.is_empty() && !v.is_empty() { tr("改过的文件都变回了原来的样子。\n").into() } else { turns::told(&m, None, &turns::stores()) };
            let (n, about) = (tr!("{} 个文件的改动", m.items.len()), join([tr("整个会话").into(), if v.len() > 1 { tr!("{} 轮合在一起", v.len()) } else { tr!("{} 轮", v.len()) }]));
            with_lines(here(go, n, about, None, Some(if lost.is_empty() { s } else { format!("{s}\n\n> {lost}\n") })), m.lines())
        }
        Go::Git { root, file: Some(f), of, from } => {
            let s = crate::git::told(root, std::slice::from_ref(f), of, false);
            let at = Some(root.join(&f.path)).filter(|p| of.commit.is_none() && p.is_file());
            let (n, about) = (name(Path::new(&f.path)), stands(of, from));
            let lines = f.lines;
            with_lines(here(go, n, about, at, Some(if s.is_empty() { tr("没有可以显示的 Diff。\n").into() } else { s })), lines)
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

/// A turn that has changed files: its own number, when it began, and the files.
struct Done { turn: i64, at: f64, made: Made }
/// Files that have changed since something was asked for: what's left of it all by now, folder by folder, and those that came and went.
#[derive(Clone, PartialEq, Debug)]
pub struct Past { pub whence: Whence, pub made: Arc<Made>, gone: Vec<String>, dirs: Vec<Dir>, /** Not all is known of how many lines have changed. */ vague: bool }
/// A folder, as it's called from the one that's worked in, and which of the files are in it.
#[derive(Clone, PartialEq, Debug)]
struct Dir { name: String, files: Range<usize> }
impl Past {
    /// `v` is what's put together, and `before` what the turns before that did.
    fn of(v: &[&Made], before: &[&Made], whence: Whence, dir: &Path) -> Past {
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
fn folders(m: &Made, dir: &Path) -> Vec<Dir> {
    let mut v: Vec<(bool, Dir)> = vec![];
    for (i, f) in m.items.iter().enumerate() {
        let d = f.path.parent().unwrap_or(Path::new("/"));
        let (far, name) = d.strip_prefix(dir).map_or_else(|_| (true, short(&d.to_string_lossy())), |d| (false, d.to_string_lossy().into_owned()));
        match v.last_mut().filter(|l| l.1.name == name) { Some(l) => l.1.files.end = i + 1, None => v.push((far, Dir { name, files: i..i + 1 })) }
    }
    v.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    v.into_iter().map(|d| d.1).collect()
}
/// The files in the order they have in the list, by their numbers.
pub fn order(m: &Made, dir: &Path) -> Vec<usize> {
    let mut v: Vec<usize> = (0..m.items.len()).collect();
    let of = |i: usize| { let f = &m.items[i]; let d = f.path.parent().unwrap_or(Path::new("/")); let (far, name) = d.strip_prefix(dir).map_or((true, d), |d| (false, d)); (far, name, f.size.is_some() && among(&f.path, PICTURES)) };
    v.sort_by(|a, b| of(*a).cmp(&of(*b)).then_with(|| turns::in_order(&m.items[*a].path, &m.items[*b].path)));
    v
}
fn matched_in(session: &str, goes: bool) -> (Vec<Done>, Option<i64>, String) {
    let mut told = outline(session).unwrap_or_default();
    // One that still goes on isn't missed.
    if goes { told.pop(); }
    let last = told.last().map(|t| t.turn);
    let (v, lost) = matched(told, turns::kept(session));
    (v, last, lost)
}
fn mades(v: &[Done]) -> Vec<&Made> { v.iter().map(|d| &d.made).collect() }
/// What the last turn of a session has changed, and what all of them have, and what's to be said of those that nothing is known of. There's nothing in it if none of them changed files.
pub fn past(whence: Whence, goes: bool, dir: &Path) -> (Vec<Past>, String) {
    let (v, last, lost) = matched_in(&whence.session, goes);
    if v.is_empty() { return (vec![], lost); }
    let of = |v: &[Done], before: &[Done], w: Whence| Past::of(&mades(v), &mades(before), w, dir);
    let one = v.split_last().filter(|d| Some(d.0.turn) == last);
    let all = of(&v, &[], whence.clone());
    (vec![one.map_or_else(|| of(&[], &[], whence.clone()), |(d, before)| of(std::slice::from_ref(d), before, Whence { turn: Some(d.turn), begun: d.at, ..whence.clone() })), all], lost)
}
fn matched(told: Vec<Told>, mut kept: std::collections::HashMap<i64, (f64, Made)>) -> (Vec<Done>, String) {
    let (mut out, mut lost) = (vec![], vec![]);
    for (i, t) in told.iter().enumerate() {
        // What was written down of one that was taken back may have the same number.
        let next = told.get(i + 1).map_or(f64::MAX, |n| if n.at > 0.0 { n.at } else { f64::MAX });
        match kept.remove(&t.turn).filter(|k| k.0 + 2000.0 >= t.at && k.0 <= next) {
            Some((at, made)) => if !made.is_empty() { out.push(Done { turn: t.turn, at, made }); },
            None => if t.did { lost.push((i + 1).to_string()); },
        }
    }
    let all = lost.len();
    if all > 6 { lost.truncate(5); }
    let lost = if all == 0 { String::new() } else { { let v = lost.join(tr("、")); tr!("第 {} 轮没有记录，可能改过文件", if all > 6 { tr!("{} 等 {}", v, all) } else { v }) } };
    (out, lost)
}

/// What's open.
pub struct Leaf { pub go: Go, pub name: String, pub about: String, /** As in `Got`. */ pub nth: Option<(usize, bool)>, pub lines: Option<(u32, u32)>, pub file: Option<PathBuf>, pub holds: Holds }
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
    pub fn shut(&mut self) { self.leaf = None; self.was.clear(); self.next.clear(); if let Some(t) = self.from.take() && self.tab == Tab::File && t != Tab::File { self.tab = t; self.scroll.to(0.0); } self.flow = Flow::default(); }
}

/// How much of a file is read, and how many of its lines are shown.
const READS: usize = 512 << 10;
const LINES: usize = 4000;
const PICTURES: &str = " png jpg jpeg webp gif svg bmp avif ico tiff ";
/// Those that say nothing here, or not all there is to them.
const OUTSIDE: &str = " html htm xhtml pdf doc docx xls xlsx ppt pptx odt ods odp epub mp4 webm mkv mov avi mp3 wav ogg flac m4a opus zip gz xz zst tar 7z rar deb rpm iso ttf otf woff woff2 sqlite db desktop ";

/// It may look like text to a program, but isn't any.
pub fn is_closed(p: &Path) -> bool { among(p, " pdf doc docx xls xlsx ppt pptx odt ods odp epub ") }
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

/// How high a row of the list is, how far one in a folder is in, how high pictures are there, how wide they are at least, and what's between them.
const HIGH: f32 = 32.0;
const STEP: f32 = 18.0;
const PIC: f32 = 64.0;
const TILE: f32 = 88.0;
const GAP: f32 = 8.0;
/// Which of the two is listed at first: what the last turn did, or all of them.
pub const TURNS: usize = 0;
const ALL: usize = 1;

/// A row of the list: a folder, a file by its place among all of them, some that are pictures, those that came and went, and one of those.
#[derive(Clone, PartialEq, Debug)]
enum Line<'a> { Dir(&'a Dir, bool), File { i: usize, deep: bool, dir: &'a str }, Pics(Vec<usize>, bool), Temp(bool), Gone(usize) }
const TEMP: &str = "went";
/// So many pictures are beside each other where the list is so wide.
fn across(w: f32) -> usize { (((w - 32.0 - STEP + GAP) / (TILE + GAP)) as usize).max(2) }
fn lines<'a>(p: &'a Past, flip: &BTreeSet<String>, across: usize) -> Vec<Line<'a>> {
    let flat = p.is_flat();
    let mut v = vec![];
    for d in &p.dirs {
        let named = !flat && !d.name.is_empty();
        let open = !named || !flip.contains(&format!("dir-{}", d.name));
        if named { v.push(Line::Dir(d, open)); }
        if !open { continue; }
        let (pics, rest): (Vec<usize>, Vec<usize>) = d.files.clone().partition(|i| p.is_seen(*i));
        v.extend(rest.into_iter().map(|i| Line::File { i, deep: !flat, dir: if flat { &d.name } else { "" } }));
        v.extend(pics.chunks(across).map(|c| Line::Pics(c.to_vec(), !flat)));
    }
    if !p.gone.is_empty() {
        let open = flip.contains(TEMP);
        v.push(Line::Temp(open));
        if open { v.extend((0..p.gone.len()).map(Line::Gone)); }
    }
    v
}
impl Line<'_> {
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
    /// It's in line with what's below it, and as far from that as from what's above.
    fn ways(&self, w: f32, v: [(&str, &str, bool, Do); 2]) -> El { row().w_full().px(crate::flow::side(w)).pt(12.0).child(self.either(v)) }
    /// Beside each other, with what's chosen marked. One that does nothing isn't there to be chosen.
    fn either(&self, v: [(&str, &str, bool, Do); 2]) -> El {
        let (l, t) = (&self.look, &self.tone);
        let round = (l.r10 - 2.0).max(0.0);
        let on = v.iter().find(|w| w.2).map(|w| w.0);
        let way = |(key, s, on, act): (&str, &str, bool, Do)| row().key(key).label(s).h(l.h32 - 4.0).px(10.0).center_y().radius(round).hover(if on || act == Do::Nothing { [0; 4] } else { t.over }).child(self.small(s, if on { t.ink } else if act == Do::Nothing { t.faint } else { t.dim })).on_press(if on { Do::Nothing } else { act });
        row().padding(2.0).radius(l.r10).fill(t.soft).child(mark("ways", on, round, t.pick)).children(v.map(way))
    }
    /// What the turn is called that this came from: the last one that's over, or by its number once there's another.
    fn turn_of(&self, f: &Leaf) -> String {
        let last = f.go.whence_of_turn().and_then(|w| { let s = self.desk.get(&w.session)?; is_last(w.turn?, s.turns.iter().map(|t| t.id), s.busy.is_some()) });
        match f.nth { Some((n, was)) if !last.unwrap_or(was) => tr!("第 {} 轮", n), _ => tr("最近一轮").into() }
    }
    pub fn leaf(&self, e: El, w: f32, h: f32) -> El {
        let (l, t, n) = (&self.look, &self.tone, &self.panel);
        let Some(f) = &n.leaf else { return self.list(e, w, h - HEAD) };
        let b = |s: Sign, key: &str, hint: &str, act: Do| self.button(s, 30.0, l.r6, 15.0, key, hint, act);
        // Whose it is matters only while another one is shown.
        let other = f.go.whence().filter(|w| self.desk.root().is_none_or(|s| s.id != w.session)).map_or(String::new(), |w| w.name.clone());
        let about = join([f.about.clone(), other]);
        let back = !n.was.is_empty() || n.from.is_some();
        let bar = row().w_full().h(46.0).pl(if back || !n.next.is_empty() { 8.0 } else { 18.0 }).pr(8.0).gap(2.0).center_y().children(back.then(|| b(Sign::Left, "leaf-back", tr("返回（Alt+←）"), Do::Back)))
            .children((!n.next.is_empty()).then(|| b(Sign::Right, "leaf-next", tr("前进（Alt+→）"), Do::Forth)))
            .child(col().grow(1.0).pl(if back { 4.0 } else { 0.0 }).pr(8.0).child(row().w_full().gap(7.0).center_y().children(f.file.as_ref().map(|p| self.logo(&p.to_string_lossy(), 15.0))).child(text(f.name.as_str(), l.t3, t.ink).cut(Cut::Middle)).children(self.plus(f.lines)))
                .children((!about.is_empty()).then(|| row().w_full().pl(if f.file.is_some() { 22.0 } else { 0.0 }).child(text(about, l.t4, t.dim).cut(if matches!(f.go, Go::File { .. }) { Cut::Path } else { Cut::End })))))
            .children(f.file.as_ref().map(|p| b(Sign::Out, "leaf-out", tr("用默认程序打开"), Do::Outside(p.clone()))))
            .children(f.file.as_ref().and_then(|p| p.parent()).map(|d| b(Sign::Dir, "leaf-dir", tr("打开所在目录"), Do::Outside(d.into()))))
            // Where the way back is the way out, one of them is enough.
            .children((!back || !n.was.is_empty()).then(|| b(Sign::Close, "leaf-shut", tr("关闭"), Do::Shut)));
        // Both ways to look at it, if there's something to be seen in each, or how far it goes.
        let ways = match &f.go {
            Go::File { of: Some((m, i, _)), .. } if m.items[*i].change.as_ref().is_some_and(crate::sides::One::shows) => Some(self.ways(w, [("way-diff", tr("Diff"), false, Do::Flip), ("way-file", tr("内容"), true, Do::Flip)])),
            Go::Turn { made, one: Some(i), .. } if made.items[*i].size.is_some() && !among(&made.items[*i].path, OUTSIDE) => Some(self.ways(w, [("way-diff", tr("Diff"), true, Do::Flip), ("way-file", tr("内容"), false, Do::Flip)])),
            Go::Turn { one: None, whence, .. } if !whence.session.is_empty() => Some(self.ways(w, [("way-turn", &self.turn_of(f), true, Do::Flip), ("way-all", tr("整个会话"), false, Do::Flip)])),
            Go::Session { turn: Some(_), .. } => Some(self.ways(w, [("way-turn", &self.turn_of(f), false, Do::Flip), ("way-all", tr("整个会话"), true, Do::Flip)])),
            _ => None,
        };
        let low = ways.is_some() as u8 as f32 * (l.h32 + 12.0);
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
    /// Which of the two is listed. If the last turn did nothing, it's all of them.
    fn listed(&self) -> Option<(usize, &Past)> {
        let v = &self.panel.past.as_ref()?.1;
        let n = if self.panel.shown == TURNS && !v.first()?.made.is_empty() { TURNS } else { ALL };
        Some((n, v.get(n)?))
    }
    /// The files that turns have changed.
    fn list(&self, e: El, w: f32, h: f32) -> El {
        let Some((_, v, lost)) = &self.panel.past else { return e };
        let Some((of, p)) = self.listed() else { 
            // Of turns that nothing is known about it can't be said that they changed nothing.
            return e.child(if lost.is_empty() { self.nothing(tr("还没有改动"), None) } else { col().w_full().grow(1.0).center().child(row().key("past-lost").hint(lost.as_str()).px(10.0).py(6.0).child(self.small(tr("没有改动记录"), self.tone.faint))) })
        };
        let head = 46.0;
        let e = e.child(self.about_all(of, p, v[TURNS].made.is_empty(), if of == ALL { lost } else { "" }, w).h(head));
        let v = lines(p, &self.panel.flip, across(w));
        let c = self.cols(p);
        let (at, room) = (self.panel.scroll.at, h - head);
        // Only those in sight are there, and only their pictures are read.
        let (mut above, mut below, mut rows) = (0.0, 0.0, vec![]);
        for x in &v {
            let high = x.high(&self.look);
            if above + below + high < at && rows.is_empty() { above += high; } else if above + rows.len() as f32 * HIGH > at + room { below += high; } else { rows.push(self.shelf_row(of, p, x, c, w - 16.0).h(high)); }
        }
        let mut s = col().w_full().grow(1.0).key("shelf").px(8.0).scroll(at);
        if p.made.is_empty() { s = s.child(self.nothing(tr("改过的文件都变回了原来的样子"), None)); }
        s = s.child(el::el().w_full().h(above)).children(rows).child(el::el().w_full().h(below));
        e.child(s.child(el::el().h(14.0)))
    }
    /// Above the list: which of the two it is, what that comes to, and the way to all of it at once.
    fn about_all(&self, of: usize, p: &Past, none: bool, lost: &str, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (one, all, whole) = (tr("最近一轮"), tr("整个会话"), tr("看全部 Diff"));
        let either = self.either([("past-last", one, of == TURNS, if none { Do::Nothing } else { Do::Span(TURNS) }), ("past-all", all, of == ALL, Do::Span(ALL))]);
        let (n, lines) = (tr!("{} 个文件", p.made.items.len()), p.made.lines().filter(|_| !p.vague));
        // What there's room for: how many lines come before how many files.
        let see = tr("看 Diff");
        let about = |s: &str| s.chars().map(|c| if c.is_ascii() { l.t4 * 0.52 } else { l.t4 }).sum::<f32>();
        let mark = (!lost.is_empty()).then(|| row().key("past-lost").hint(lost).h(28.0).px(2.0).center_y().child(self.sign(Sign::Info, 14.0, t.faint)));
        let mut room = w - 32.0 - if mark.is_some() { 24.0 } else { 0.0 } - (about(one) + about(all) + 44.0) - (about(see) + 16.0) - 10.0;
        let mut fits = |s: f32| { let on = room >= s; if on { room -= s; } on };
        let lines = lines.filter(|n| *n != (0, 0) && fits(wide(*n, l.t4) + 6.0)).map(|n| self.counted(Some(n), 0.0));
        let n = fits(about(&n) + 10.0).then(|| self.small(n, t.dim));
        let act = if of == ALL { Do::Every } else { Do::Past(of, None) };
        let see = row().key("see-all").label(whole).hint(whole).h(28.0).px(8.0).radius(l.r6).center_y().hover(t.over).on_press(act).child(self.small(see, t.dim));
        // The numbers end where those below do.
        row().w_full().pl(16.0).pr(if lines.is_some() { 16.0 } else { 8.0 }).gap(6.0).center_y().child(either).children(mark).child(el::el().grow(1.0)).children(n).children((!p.made.is_empty()).then_some(see)).children(lines)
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
    fn shelf_row(&self, of: usize, p: &Past, x: &Line, c: f32, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let at = |k: &str, e: El| if self.focus == Focus::Shelf && self.panel.at.as_deref() == Some(k) { e.border(t.accent) } else { e };
        if let Line::Pics(v, deep) = x { return self.tiles(of, p, v, *deep, w, &at); }
        let key = x.keys(p).remove(0);
        let mut e = at(&key, row().key(&*key).w_full().px(8.0).radius(l.r6 + 2.0).center_y());
        let turn = |open: bool| row().w(STEP).child(self.sign(if open { Sign::Down } else { Sign::Right }, 12.0, t.dim));
        match x {
            Line::Pics(..) => e,
            Line::Dir(d, open) => {
                let lines = p.made.items[d.files.clone()].iter().filter_map(|i| i.change.as_ref()?.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1));
                e.label(&*d.name).hover(t.over).on_press(Do::Limb(key)).child(turn(*open)).child(row().grow(1.0).gap(8.0).center_y().child(text(d.name.as_str(), l.t3, t.dim).cut(Cut::Path)).children((d.files.len() > 1).then(|| self.small(d.files.len().to_string(), t.faint)))).children((!open).then(|| self.counted(lines, c)))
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
                let mut said = row().pl(8.0).pr(10.0).grow(1.0).gap(8.0).center_y().child(text(&*n, l.t3, ink).cut(Cut::Middle));
                // Where there's no room for it, the pointer has it said.
                if let Some(o) = &was && w <= 300.0 { e = e.hint(format!("← {o}")); }
                if let Some(w) = was.as_ref().filter(|_| w > 300.0) { said = said.child(text(format!("← {w}"), l.t4, t.dim).cut(Cut::Path)); }
                if !dir.is_empty() { said = said.child(text(*dir, l.t4, t.dim).cut(Cut::Path)); }
                let word = change.map(|c| c.how).filter(|h| *h != How::Changed).map(How::word);
                e = e.label(&*n).hover(t.over).on_press(Do::Past(of, Some(*i))).child(self.logo(&f.path.to_string_lossy(), 16.0)).child(said).children(word.filter(|_| w > 240.0).map(|w| self.small(w, t.dim))).child(el::el().w(10.0));
                e.child(match (change.and_then(|c| c.lines), f.size) { (None, Some(n)) => row().w(c).child(el::el().grow(1.0)).child(self.small(crate::paths::size(n), t.dim)), (n, _) => self.counted(n, c) })
            }
        }
    }

    /// Pictures beside each other, each with its name.
    fn tiles(&self, of: usize, p: &Past, v: &[usize], deep: bool, w: f32, at: &dyn Fn(&str, El) -> El) -> El {
        let (l, t) = (&self.look, &self.tone);
        let n = across(w + 16.0) as f32;
        let inside = if deep { STEP } else { 0.0 };
        let one = ((w - 16.0 - inside + GAP) / n - GAP).floor();
        row().w_full().pl(8.0 + inside).gap(GAP).children(v.iter().map(|i| {
            let f = &p.made.items[*i];
            let (n, key) = (name(&f.path), format!("see-{}", f.path.display()));
            let said = join([n.clone(), f.change.as_ref().map(|c| c.how.word().to_owned()).unwrap_or_default(), f.size.map(crate::paths::size).unwrap_or_default()]);
            let seen = match self.pics.of(&f.path) { Some(o) => { let (a, b) = o.fit(one * self.k, PIC * self.k); self.shot(&o, a, b, l.r6) } None => self.sign(Sign::Pic, 18.0, t.faint) };
            col().w(one).gap(2.0).child(at(&key, row().key(&*key).label(&*n).hint(said).w(one).h(PIC).center().radius(l.r6).fill(t.code).hover(t.over).on_press(Do::Past(of, Some(*i))).child(seen))).child(row().w(one).center_x().child(text(n, l.t4, t.dim).cut(Cut::Middle)))
        }))
    }

    /// Has the keys go through the list, if it's there.
    pub fn shelf_in(&mut self) -> bool {
        if self.panel.tab != Tab::File || !self.has_out() || self.panel.leaf.is_some() { return false; }
        let Some((_, p)) = self.listed() else { return false };
        let v = lines(p, &self.panel.flip, across(self.panel_wide()));
        let Some(first) = v.iter().flat_map(|l| l.keys(p)).find(|k| Some(k) == self.panel.at.as_ref()).or_else(|| Some(v.first()?.keys(p).remove(0))) else { return false };
        (self.panel.at, self.focus) = (Some(first), Focus::Shelf);
        true
    }
    /// The keys are for the list, or for what was opened from there.
    pub fn in_shelf(&self) -> bool { self.focus == Focus::Shelf && self.panel.tab == Tab::File && self.dialog.is_none() && self.picker.is_none() && self.has_out() && (self.panel.leaf.is_none() || self.panel.from == Some(Tab::File)) }
    /// Shows what's in a folder, or doesn't any more.
    pub fn shelf_turn(&mut self, key: &str) { let k = key.to_owned(); if !self.panel.flip.remove(&k) { self.panel.flip.insert(k); } (self.panel.at, self.focus) = (Some(key.into()), Focus::Shelf); }
    /// What the keys do in there. False if that's for others.
    pub fn shelf_key(&mut self, k: &Key, m: Mods, w: &mut Window) -> bool {
        if m.ctrl || m.alt { return false; }
        if self.panel.leaf.is_some() { if *k == Key::Escape { self.act(Do::Back, w); return true; } self.focus = Focus::Say; return false; }
        let Some((of, p)) = self.listed() else { return false };
        let v = lines(p, &self.panel.flip, across(self.panel_wide()));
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
                match &v[i] { Line::File { i, .. } => { let i = *i; self.act(Do::Past(of, Some(i)), w); } Line::Pics(v, _) => { let i = v[j]; self.act(Do::Past(of, Some(i)), w); } Line::Gone(_) => {} _ => self.shelf_turn(&keys[0]) }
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
    fn the_last_turn_is_the_last_that_is_over() {
        let of = |t, v: &[Option<i64>], goes| is_last(t, v.iter().copied(), goes);
        assert_eq!(of(2, &[Some(1), Some(2)], false), Some(true));
        assert_eq!(of(1, &[Some(1), Some(2)], false), Some(false));
        // While the third is on its way, whether its number is known or not, the second is still it.
        assert_eq!(of(2, &[Some(1), Some(2), None], true), Some(true));
        assert_eq!(of(2, &[Some(1), Some(2), Some(3)], true), Some(true));
        assert_eq!(of(2, &[Some(1), Some(2), Some(3)], false), Some(false));
        assert_eq!(of(2, &[], false), None);
    }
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
        let made = |n: &str| Made { items: vec![turns::Item { path: n.into(), size: None, change: None }], ..Made::default() };
        let told = || vec![t(1, 1000.0, true), t(6, 50_000.0, true), t(9, 0.0, true), t(12, 90_000.0, false), t(20, 120_000.0, true)];
        // The second has the number of one that was taken back, long before.
        let kept = || [(1, (1500.0, made("a"))), (6, (2000.0, made("b"))), (20, (121_000.0, made("c"))), (30, (1.0, made("d")))].into_iter().collect();
        let (v, lost) = matched(told(), kept());
        assert_eq!(v.iter().map(|p| p.turn).collect::<Vec<_>>(), [1, 20]);
        assert!(lost.starts_with("第 2、3 轮没有记录"), "{lost}");
        assert!(matched((1..20).map(|i| t(i, 0.0, true)).collect(), Default::default()).1.starts_with("第 1、2、3、4、5 等 19 轮没有记录"));
        let (v, lost) = matched(vec![], kept());
        assert!(v.is_empty() && lost.is_empty());
    }
    #[test]
    fn a_folder_is_named_once() {
        let of = |v: &[&str], gone: &[&str]| { let made = Made { items: v.iter().map(|p| turns::Item { path: p.into(), size: Some(1), change: None }).collect(), ..Made::default() }; Past { dirs: folders(&made, Path::new("/w")), made: Arc::new(made), whence: Whence::default(), gone: gone.iter().map(|g| g.to_string()).collect(), vague: false } };
        let said = |p: &Past, flip: &[&str]| lines(p, &flip.iter().map(|f| f.to_string()).collect(), 2).iter().map(|l| match l { Line::Dir(d, o) => format!("{}{}", if *o { "v " } else { "> " }, d.name), Line::File { i, deep, dir } => format!("{}{}{}", if *deep { "  " } else { "" }, name(&p.made.items[*i].path), if dir.is_empty() { String::new() } else { format!(" ({dir})") }), Line::Pics(v, _) => v.iter().map(|i| name(&p.made.items[*i].path)).collect::<Vec<_>>().join(" | "), Line::Temp(o) => format!("{} went", if *o { "v" } else { ">" }), Line::Gone(i) => format!("- {}", p.gone[*i]) }).collect::<Vec<_>>();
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
    #[test]
    fn one_goes_back_the_way_one_came() {
        let mut p = Panel::new(true);
        let l = |s: &str| Leaf { go: Go::Output(s.into()), name: s.into(), about: String::new(), nth: None, lines: None, file: None, holds: Holds::Picture };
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
