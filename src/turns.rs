//! What a turn changed. LiteMiyu only runs commands and doesn't say what became of files, so what's in the folder is written down before a turn and after it, and the two are compared.
//! That's kept by git in a store of its own: the user's repository, its index and its objects are only read.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use crate::git::{Diff, File, How, done, listed, parse, say};
use crate::paths::{is_shown, made};
use crate::sides::One;
use crate::words::{tr, zh};

/// Larger files aren't kept, nor is anything where more has changed or there's more in a folder without a repository.
const LARGE: u64 = 4 << 20;
const MANY: usize = 4000;
const ALL: u64 = 64 << 20;
/// Stores that weren't used for so long are thrown away, and so are those that have become this large.
const OLD: Duration = Duration::from_secs(14 * 86400);
const HEAVY: u64 = 256 << 20;
/// What's in these is made by programs, and there's a lot of it.
const MADE: &[&str] = &["node_modules", "target", ".venv", "venv", "__pycache__", ".cache", ".git", "dist", "build", ".next"];

/// Everything in a folder at some time.
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Shot { /** The top of the repository, or the folder itself. */ pub root: PathBuf, pub tree: String }

/// How the store for a folder is written to.
struct Store { root: PathBuf, at: PathBuf, /** The user's repository, if there's one: where it is, and its index. */ own: Option<(PathBuf, PathBuf)>, /** Its objects. */ objects: Option<PathBuf> }
pub fn stores() -> PathBuf { qingqi::cache_dir().join("litemiyu-desktop/turns") }
impl Store {
    fn of(dir: &Path, all: &Path) -> Option<Store> {
        let ask = |a: &[&str]| crate::git::git(dir, true, a, None).ok().map(|o| say(&o));
        let top = ask(&["rev-parse", "--path-format=absolute", "--show-toplevel", "--absolute-git-dir", "--git-path", "index", "--git-path", "objects"]);
        let name = |root: &Path| { let mut h = DefaultHasher::new(); root.hash(&mut h); all.join(format!("{:016x}", h.finish())) };
        if let Some(t) = top { let v: Vec<&str> = t.lines().collect(); if let [root, dir, index, objects] = v[..] && !root.is_empty() { let root = PathBuf::from(root); return Some(Store { at: name(&root), root, own: Some((dir.into(), index.into())), objects: Some(objects.into()) }); } }
        let root = dir.canonicalize().ok()?;
        // A folder that has everything in it isn't what's worked on.
        if qingqi::home().starts_with(&root) || !is_small(&root) { return None; }
        Some(Store { at: name(&root), root, own: None, objects: None })
    }
    fn git(&self, index: Option<&Path>, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let mut c = Command::new("git");
        for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX", "GIT_NAMESPACE"] { c.env_remove(v); }
        c.current_dir(&self.root).env("GIT_WORK_TREE", &self.root).env("GIT_LITERAL_PATHSPECS", "1").env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1").env("GIT_TERMINAL_PROMPT", "0");
        match (&self.own, &self.objects) {
            (Some((dir, _)), Some(o)) => { c.env("GIT_DIR", dir).env("GIT_OBJECT_DIRECTORY", self.at.join("objects")).env("GIT_ALTERNATE_OBJECT_DIRECTORIES", o); }
            _ => { c.env("GIT_DIR", self.at.join("repo")); }
        }
        if let Some(i) = index { c.env("GIT_INDEX_FILE", i); }
        // Nothing the repository names is run, and large files that are kept elsewhere stay there. Whatever has to do with an index may read the files.
        if index.is_some() { crate::git::still(&mut c, &self.root); }
        c.args(["-c", "core.quotepath=off", "-c", "color.ui=false", "-c", "core.fsmonitor=false", "-c", "core.hooksPath=/dev/null", "-c", "core.untrackedCache=false", "-c", "core.splitIndex=false", "-c", "filter.lfs.process=", "-c", "filter.lfs.clean=cat", "-c", "filter.lfs.required=false", "-c", "core.safecrlf=false"]).args(args);
        done(c, input).map(|o| o.0)
    }
    fn begin(&self) -> std::io::Result<()> {
        use std::os::unix::fs::DirBuilderExt;
        // What's in the user's files is nobody else's business.
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(self.at.join("objects"))?;
        // It's in use.
        std::fs::write(self.at.join("used"), self.root.to_string_lossy().as_bytes())?;
        if self.own.is_none() && !self.at.join("repo/HEAD").exists() {
            self.git(None, &["init", "--quiet"], None).map_err(std::io::Error::other)?;
            std::fs::create_dir_all(self.at.join("repo/info"))?;
            std::fs::write(self.at.join("repo/info/exclude"), MADE.iter().map(|m| format!("{m}/\n")).collect::<String>())?;
        }
        Ok(())
    }
    fn shot(&self) -> Option<String> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        self.begin().ok()?;
        let kept = self.at.join("index");
        let index = self.at.join(format!("index-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        // With what's known of files already, only those that have changed are read.
        let from = self.own.as_ref().map_or(&kept, |o| &o.1);
        // It's as old as the one it's from: git looks again at what was written in the same second, and would trust it otherwise.
        if from.exists() { std::fs::copy(from, &index).ok()?; if let Ok(t) = from.metadata().and_then(|m| m.modified()) { std::fs::File::options().write(true).open(&index).and_then(|f| f.set_modified(t)).ok()?; } }
        let r = (|| {
            let v = self.git(Some(&index), &["ls-files", "-z", "--modified", "--deleted", "--others", "--exclude-standard"], None).ok()?;
            let mut names = vec![];
            for p in v.split(|b| *b == 0).filter(|p| !p.is_empty() && !p.ends_with(b"/")) {
                use std::os::unix::ffi::OsStrExt;
                let at = self.root.join(std::ffi::OsStr::from_bytes(p));
                // Something that isn't a file, like a socket, can't be kept either.
                match std::fs::symlink_metadata(&at) { Ok(m) if m.len() > LARGE || !(m.is_file() || m.is_symlink()) => continue, _ => {} }
                names.push(p);
            }
            if names.len() > MANY { return None; }
            if !names.is_empty() { let mut i = names.join(&0u8); i.push(0); self.git(Some(&index), &["update-index", "--add", "--remove", "-z", "--stdin"], Some(&i)).ok()?; }
            let t = say(&self.git(Some(&index), &["write-tree"], None).ok()?);
            (t.len() >= 40).then_some(t)
        })();
        if self.own.is_none() && r.is_some() { std::fs::rename(&index, &kept).ok(); } else { std::fs::remove_file(&index).ok(); }
        r
    }
}
/// There's so little in it that all of it can be looked at.
fn is_small(root: &Path) -> bool {
    let (mut dirs, mut n, mut sum) = (vec![root.to_path_buf()], 0, 0);
    while let Some(d) = dirs.pop() {
        let Ok(v) = std::fs::read_dir(&d) else { continue };
        for e in v.flatten() {
            n += 1;
            let Ok(m) = e.metadata() else { continue };
            if m.is_dir() { if !MADE.iter().any(|x| *x == e.file_name()) { dirs.push(e.path()); } } else if m.len() <= LARGE { sum += m.len(); }
            if n > MANY || sum > ALL { return false; }
        }
    }
    true
}

/// Writes down what's in a folder now. None if that would be too much.
pub fn shot(dir: &Path, stores: &Path) -> Option<Shot> { let s = Store::of(dir, stores)?; let tree = s.shot()?; Some(Shot { root: s.root, tree }) }
/// What's different by now, and the later state.
pub fn since(was: &Shot, stores: &Path) -> Option<(Shot, Vec<File>)> {
    let s = Store::of(&was.root, stores).filter(|s| s.root == was.root)?;
    let tree = s.shot()?;
    let files = if tree == was.tree { vec![] } else { listed(&s.git(None, &["diff-tree", "-r", "-M", "-z", "--raw", "--numstat", "--no-ext-diff", "--no-textconv", &was.tree, &tree], None).ok()?) };
    Some((Shot { root: was.root.clone(), tree }, files))
}
impl Store {
    /// How one file differs between two states.
    fn diff(&self, a: &str, b: &str, f: &File) -> Diff {
        let mut v = vec!["diff", "--no-ext-diff", "--no-textconv", "-M", "--no-color", a, b, "--"];
        v.extend(f.was.as_deref());
        v.push(&f.path);
        self.git(None, &v, None).map_or_else(|_| Diff { hunks: vec![], note: Some(zh!("差异已经清理")) }, |o| parse(&String::from_utf8_lossy(&o[..o.len().min(2 << 20)])))
    }
}
/// Whether git would leave it alone, or it's too large to be kept: then nothing is known of how it changed.
pub fn unknown(root: &Path, p: &Path) -> bool {
    if std::fs::metadata(p).is_ok_and(|m| m.len() > LARGE) { return true; }
    p.strip_prefix(root).is_err() || p.components().any(|c| MADE.iter().any(|m| c.as_os_str() == *m)) || crate::git::git(root, true, &["ls-files", "--others", "--ignored", "--exclude-standard", "--", &p.to_string_lossy()], None).is_ok_and(|o| !o.is_empty())
}

/// A file that a turn has written, or what became of one.
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Item { pub path: PathBuf, /** None if it isn't there any more. */ pub size: Option<u64>, /** How it changed, if that's known. */ pub change: Option<File> }
/// What came of a turn: the files, those to look at first, and what was there before and after it.
#[derive(Clone, PartialEq, Debug, Default, Hash)]
pub struct Made { pub items: Vec<Item>, pub trees: Option<(Shot, String)> }
impl Made {
    pub fn is_empty(&self) -> bool { self.items.is_empty() }
    /// All the lines that are new and gone.
    pub fn lines(&self) -> Option<(u32, u32)> { self.items.iter().filter_map(|i| i.change.as_ref()?.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1)) }
    pub fn item(&self, p: &Path) -> Option<usize> { self.items.iter().position(|i| i.path == p) }
}
/// What's written down as a turn begins, by a thread of its own, and when that was done.
#[derive(Clone, Default)]
pub struct Start(Arc<(Mutex<Option<Option<(Shot, f64)>>>, Condvar)>);
impl Start {
    pub fn set(&self, s: Option<Shot>) { *self.0.0.lock().unwrap() = Some(s.map(|s| (s, crate::talk::now()))); self.0.1.notify_all(); }
    /// It's of no use if something was done before it was finished.
    fn get(&self, begun: f64) -> Option<Shot> { let mut g = self.0.0.lock().unwrap(); while g.is_none() { g = self.0.1.wait(g).unwrap(); } g.take()?.filter(|s| s.1 <= begun).map(|s| s.0) }
}
/// Finds out what came of a turn: from what was there as it began, or else from the files that it names.
pub fn came(start: Option<&Start>, said: &str, done: &[String], dir: &Path, begun: f64, stores: &Path) -> Made {
    if begun <= 0.0 { return Made::default(); }
    let known = start.and_then(|s| s.get(begun)).and_then(|a| since(&a, stores).map(|(b, v)| (a, b.tree, v)));
    let n = made(said, done, dir, begun);
    let mut m = Made::default();
    let root = known.map(|(a, b, v)| {
        let root = a.root.clone();
        // A folder of others, like one of packages, is no work of its own.
        for f in v { let path = root.join(&f.path); m.items.push(Item { size: std::fs::metadata(&path).ok().map(|m| m.len()), path, change: Some(f) }); }
        m.trees = Some((a, b));
        root
    });
    for (path, size) in n.shown.into_iter().chain(n.rest) {
        // One that's the same as before was only touched.
        if m.item(&path).is_none() && root.as_ref().is_none_or(|r| unknown(r, &path)) { m.items.push(Item { path, size: Some(size), change: None }); }
    }
    m.items.sort_by_key(|i| (i.size.is_none(), !is_shown(&i.path)));
    m
}
/// How files changed in a turn, as a text for the right: all of them, or that one.
pub fn told(m: &Made, one: Option<usize>, stores: &Path) -> String {
    let Some((a, b)) = &m.trees else { return tr("差异没有保存。\n").into() };
    let gone = tr("差异已经清理，只剩下行数。\n");
    let Some(s) = Store::of(&a.root, stores).filter(|s| s.root == a.root && s.at.is_dir()) else { return gone.into() };
    if s.git(None, &["cat-file", "-e", b], None).is_err() || s.git(None, &["cat-file", "-e", &a.tree], None).is_err() { return gone.into(); }
    let items = || m.items.iter().enumerate().filter(|(n, _)| one.is_none_or(|o| o == *n)).map(|i| i.1);
    let v: Vec<One> = items().filter_map(|i| Some(One::of(i.change.as_ref()?, &format!("{}:", a.tree), Some(&format!("{b}:"))))).collect();
    let loose: Vec<(PathBuf, Option<u64>)> = items().filter(|i| i.change.is_none()).map(|i| (i.path.clone(), i.size)).collect();
    let t = crate::sides::told(&v, &loose, &a.root, &|a, i| s.git(None, a, i), &|o| s.diff(&a.tree, b, &o.file), one.is_none());
    if t.is_empty() { tr("没有可以显示的差异。\n").into() } else { t }
}
/// All that several turns have changed, in their order: each file from how it was before the first of them that did, up to how it was after the last. That's what's left of it: a file that came and went isn't there, and neither is a line.
pub fn sum(v: &[&Made], stores: &Path) -> (Made, String) {
    let Some(root) = v.iter().rev().find_map(|m| Some(m.trees.as_ref()?.0.root.clone())) else { return (Made::default(), tr("差异没有保存。\n").into()) };
    // Where each file is now, from which state on it's been changed, up to which, and what it was called then.
    let mut all: Vec<(String, String, String, String)> = vec![];
    let mut loose: Vec<(PathBuf, Option<u64>)> = vec![];
    for m in v {
        let trees = m.trees.as_ref().filter(|t| t.0.root == root);
        for i in &m.items {
            let (Some(f), Some((a, b))) = (&i.change, trees) else { if !loose.iter().any(|l| l.0 == i.path) { loose.push((i.path.clone(), i.size)); } continue };
            let old = f.was.as_ref().filter(|_| f.how == How::Moved).unwrap_or(&f.path);
            match all.iter_mut().find(|x| x.0 == *old) { Some(x) => (x.0, x.2) = (f.path.clone(), b.clone()), None => all.push((f.path.clone(), a.tree.clone(), b.clone(), old.clone())) }
        }
    }
    let Some(s) = Store::of(&root, stores).filter(|s| s.root == root && s.at.is_dir()) else { return (Made::default(), tr("差异已经清理，只剩下行数。\n").into()) };
    // Those between the same two states are compared at once.
    let (mut ones, mut items, mut lost) = (vec![], vec![], false);
    while let Some((_, a, b, _)) = all.first().cloned() {
        let (these, rest): (Vec<_>, Vec<_>) = all.into_iter().partition(|x| x.1 == a && x.2 == b);
        all = rest;
        let mut c = vec!["diff-tree", "-r", "-M", "-z", "--raw", "--numstat", "--no-ext-diff", "--no-textconv", &a, &b, "--"];
        // So many names are too long for a command.
        let few = these.len() <= MANY / 4;
        if few { for x in &these { c.push(&x.0); if x.3 != x.0 { c.push(&x.3); } } }
        let Ok(o) = s.git(None, &c, None) else { lost = true; continue };
        for f in listed(&o).into_iter().filter(|f| few || these.iter().any(|x| x.0 == f.path || x.3 == f.path)) { let path = root.join(&f.path); items.push(Item { size: std::fs::metadata(&path).ok().map(|m| m.len()), path, change: Some(f.clone()) }); ones.push((a.clone(), b.clone(), One::of(&f, &format!("{a}:"), Some(&format!("{b}:"))))); }
    }
    loose.retain(|l| !items.iter().any(|i| i.path == l.0));
    let of: Vec<(String, String, File)> = ones.iter().map(|o| (o.0.clone(), o.1.clone(), o.2.file.clone())).collect();
    let v: Vec<One> = ones.into_iter().map(|o| o.2).collect();
    let mut t = crate::sides::told(&v, &loose, &root, &|a, i| s.git(None, a, i), &|o| of.iter().find(|x| x.2 == o.file).map_or_else(Diff::default, |x| s.diff(&x.0, &x.1, &o.file)), true);
    if lost { t = tr!("> 一部分差异已经清理，不在这里。\n\n{}", t); }
    if t.is_empty() { t = tr("改过的文件都变回了原来的样子。\n").into(); }
    items.extend(loose.into_iter().map(|(path, size)| Item { path, size, change: None }));
    (Made { items, trees: None }, t)
}
/// One of them, as a block of code that says what it is, and where it is if it's still there.
pub fn patch(f: &File, d: &Diff, named: bool, at: Option<&Path>) -> String {
    let mut s = String::new();
    for h in &d.hunks {
        let n = |c: char| h.lines.iter().filter(|l| l.0 == ' ' || l.0 == c).count();
        s += &format!("@@ -{},{} +{},{} @@ {}\n", h.old, n('-'), h.at, n('+'), h.about);
        for (c, _, l) in &h.lines { s.push(*c); s += l; s.push('\n'); }
    }
    let note = d.note.map(|n| format!("> {}\n\n", tr(n))).unwrap_or_default();
    let (add, del) = f.lines.unwrap_or_default();
    let name = if named { f.was.as_ref().map_or(f.path.clone(), |w| format!("{w} → {}", f.path)).replace('`', "'") } else { String::new() };
    if s.is_empty() { return if named { format!("`{name}`\n\n{note}") } else if note.is_empty() { tr("内容没有变化。\n").into() } else { note }; }
    let most = s.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1;
    let fence = "`".repeat(most);
    let at = at.and_then(Path::to_str).filter(|p| !p.contains(['`', '\n', '\u{1f}'])).unwrap_or_default();
    format!("{fence}diff\u{1f}{name}\u{1f}{add}\u{1f}{del}\u{1f}{at}\n{s}{fence}\n\n{note}")
}

/// What was found out is kept for when a session is opened again. A turn is known by its number, and by when the first thing in it was done, as numbers are given again.
fn book(session: &str) -> Option<PathBuf> { (!session.is_empty() && session.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && !session.starts_with('.')).then(|| crate::keep::file().with_file_name("turns").join(format!("{session}.json"))) }
/// So many turns of a session are remembered.
const TURNS: usize = 300;
static WRITES: Mutex<()> = Mutex::new(());
pub fn keep(session: &str, turn: i64, begun: f64, m: &Made) {
    let Some(p) = book(session) else { return };
    let _one = WRITES.lock().unwrap();
    let mut all: Vec<Value> = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.retain(|v| v["turn"] != turn);
    all.push(json!({"turn": turn, "begun": begun, "root": m.trees.as_ref().map(|t| &t.0.root), "a": m.trees.as_ref().map(|t| &t.0.tree), "b": m.trees.as_ref().map(|t| &t.1),
        "files": m.items.iter().take(500).map(|i| json!({"path": i.path, "is": i.change.as_ref().map(|f| f.how.letter()), "name": i.change.as_ref().map(|f| &f.path), "was": i.change.as_ref().and_then(|f| f.was.as_ref()), "lines": i.change.as_ref().and_then(|f| f.lines)})).collect::<Vec<_>>()}));
    let from = all.len().saturating_sub(TURNS);
    let new = p.with_extension(format!("{}.new", std::process::id()));
    if p.parent().is_some_and(|d| std::fs::create_dir_all(d).is_ok()) && std::fs::write(&new, Value::from(all.split_off(from)).to_string()).is_ok() { std::fs::rename(&new, &p).ok(); }
}
pub fn kept(session: &str) -> HashMap<i64, (f64, Made)> {
    let all: Vec<Value> = book(session).and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    all.iter().filter_map(|v| {
        let s = |v: &Value| v.as_str().map(str::to_owned);
        let trees = (|| Some((Shot { root: s(&v["root"])?.into(), tree: s(&v["a"])? }, s(&v["b"])?)))();
        let items = v["files"].as_array()?.iter().filter_map(|f| {
            let path = PathBuf::from(f["path"].as_str()?);
            let how = match f["is"].as_str() { Some("M") => Some(How::Changed), Some("A") => Some(How::New), Some("D") => Some(How::Gone), Some("R") => Some(How::Moved), Some(_) => Some(How::Torn), None => None };
            let change = how.and_then(|how| Some(File { path: s(&f["name"])?, was: s(&f["was"]), how, fresh: false, lines: f["lines"][0].as_u64().zip(f["lines"][1].as_u64()).map(|(a, b)| (a as u32, b as u32)) }));
            Some(Item { size: std::fs::metadata(&path).ok().map(|m| m.len()), path, change })
        }).collect();
        Some((v["turn"].as_i64()?, (v["begun"].as_f64()?, Made { items, trees })))
    }).collect()
}
/// Nothing is remembered of a session that's gone.
pub fn forget(session: &str) { if let Some(p) = book(session) { std::fs::remove_file(p).ok(); } }
fn weight(d: &Path) -> u64 { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.metadata().map_or(0, |m| if m.is_dir() { weight(&e.path()) } else { m.len() })).sum() }
/// Throws away what's old. It can't be shown any more then how something changed, only by how much.
pub fn tidy(stores: &Path) {
    for d in std::fs::read_dir(stores).into_iter().flatten().flatten() {
        let old = std::fs::metadata(d.path().join("used")).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_none_or(|a| a > OLD);
        if old || weight(&d.path()) > HEAVY { std::fs::remove_dir_all(d.path()).ok(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sh(d: &Path, s: &str) { let o = Command::new("sh").args(["-ec", s]).current_dir(d).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_AUTHOR_NAME", "a").env("GIT_AUTHOR_EMAIL", "a@b").env("GIT_COMMITTER_NAME", "a").env("GIT_COMMITTER_EMAIL", "a@b").output().unwrap(); assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); }
    fn said(v: &[File]) -> String { v.iter().map(|f| format!("{}{} {}", f.how.letter(), f.path, f.lines.map_or("?".into(), |l| format!("+{}-{}", l.0, l.1)))).collect::<Vec<_>>().join(", ") }
    fn all(d: &Path) -> String { let o = Command::new("sh").args(["-c", "find . -type f | sort | xargs -d '\\n' sha256sum"]).current_dir(d).output().unwrap(); String::from_utf8_lossy(&o.stdout).into() }
    #[test]
    #[ignore = "how long it takes with many files"]
    fn speed() {
        let d = std::env::temp_dir().join(format!("lmd-turns-speed-{}", std::process::id()));
        std::fs::create_dir_all(d.join("a")).unwrap();
        sh(&d.join("a"), "git init -q; for i in $(seq 500); do mkdir d$i; for j in $(seq 100); do echo $i $j > d$i/$j; done; done; git add .; git commit -qm 1; for i in $(seq 200); do echo x >> d$i/1; done");
        let t = std::time::Instant::now();
        let s = shot(&d.join("a"), &d.join("s")).unwrap();
        let one = t.elapsed();
        sh(&d.join("a"), "echo y >> d1/2");
        let t = std::time::Instant::now();
        let n = since(&s, &d.join("s")).unwrap().1.len();
        eprintln!("50000 files: {one:?} before, {:?} after, {n} changed", t.elapsed());
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn it_is_told_as_code() {
        let f = |how, lines| File { path: "a`b.rs".into(), was: None, how, fresh: false, lines };
        let d = parse("@@ -3,2 +3,2 @@ fn a()\n x\n-```\n+y\n");
        assert_eq!(patch(&f(How::Changed, Some((1, 1))), &d, true, None), "````diff\u{1f}a'b.rs\u{1f}1\u{1f}1\u{1f}\n@@ -3,2 +3,2 @@ fn a()\n x\n-```\n+y\n````\n\n");
        assert_eq!(patch(&f(How::New, None), &Diff { hunks: vec![], note: Some("不是文本文件") }, true, None), "`a'b.rs`\n\n> 不是文本文件\n\n");
        let b = crate::md::read(&patch(&f(How::Changed, Some((1, 1))), &d, true, None));
        assert!(matches!(&b[..], [crate::md::Block::Code { lang, done: true, .. }] if lang.starts_with(crate::md::PATCH)));
    }
    #[test]
    fn a_start_that_came_too_late_is_no_use() {
        let s = Start::default();
        s.set(Some(Shot { root: "/x".into(), tree: "1".into() }));
        assert!(s.get(1.0).is_none());
        let s = Start::default();
        s.set(Some(Shot { root: "/x".into(), tree: "1".into() }));
        assert!(s.get(crate::talk::now() + 5.0).is_some());
        // What was written down before says how it was.
        let i = |n: &str, how| Item { path: n.into(), size: Some(1), change: Some(File { path: n.into(), was: None, how, fresh: false, lines: Some((2, 3)) }) };
        assert_eq!(Made { items: vec![i("a", How::New), i("b", How::Changed)], trees: None }.lines(), Some((4, 6)));
    }
    #[test]
    fn turns_are_put_together() {
        let d = std::env::temp_dir().join(format!("lmd-turns-sum-{}", std::process::id()));
        let (a, stores) = (d.join("a"), d.join("stores"));
        std::fs::create_dir_all(&a).unwrap();
        let a = a.canonicalize().unwrap();
        sh(&a, "git init -q -b main .; printf '1\\n2\\n3\\n' > old; seq 50 > b; echo x > same; git add .; git commit -qm 1");
        let mut s = shot(&a, &stores).unwrap();
        let mut turn = |c: &str| { sh(&a, c); let (n, v) = since(&s, &stores).unwrap(); let m = Made { items: v.into_iter().map(|f| Item { path: a.join(&f.path), size: Some(1), change: Some(f) }).collect(), trees: Some((s.clone(), n.tree.clone())) }; s = n; m };
        let one = turn("echo 1 > new; echo 1 > temp; echo 4 >> old; echo y > same");
        let two = turn("echo 2 >> new; git mv b c; echo 5 >> old");
        let three = turn("rm temp; echo x > same; echo 3 >> new");
        let (m, t) = sum(&[&one, &two, &three], &stores);
        let mut v: Vec<File> = m.items.iter().filter_map(|i| i.change.clone()).collect();
        v.sort_by(|a, b| a.path.cmp(&b.path));
        // What came and went isn't there, and neither is what's as it was.
        assert_eq!(said(&v), "Rc +0-0, Anew +3-0, Mold +2-0");
        assert!(t.contains("+4\n+5\n") && !t.contains("temp") && t.contains("b → c"), "{t}");
        assert_eq!(said(&sum(&[&one], &stores).0.items.iter().filter_map(|i| i.change.clone()).collect::<Vec<_>>()), "Anew +1-0, Mold +1-0, Msame +1-1, Atemp +1-0");
        // Once what was kept is gone, that's said.
        std::fs::remove_dir_all(&stores).unwrap();
        assert!(sum(&[&one], &stores).1.contains("已经清理") && told(&one, None, &stores).contains("已经清理"));
        assert!(sum(&[], &stores).1.contains("没有保存"));
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn what_a_turn_changed() {
        let d = std::env::temp_dir().join(format!("lmd-turns-{}", std::process::id()));
        let stores = d.join("stores");
        // With a repository: what wasn't committed before is no change of the turn.
        let a = d.join("a");
        std::fs::create_dir_all(a.join("sub")).unwrap();
        let a = a.canonicalize().unwrap();
        sh(&a, "git init -q -b main .; printf '一\\n二\\n三\\n' > x.txt; echo keep > k; printf '*.log\\n' > .gitignore; git add .; git commit -qm 1; echo 四 >> x.txt; echo old > new.txt; git add new.txt");
        let git = all(&a.join(".git"));
        let s = shot(&a.join("sub"), &stores).unwrap();
        assert_eq!(s.root, a);
        assert_eq!(since(&s, &stores).unwrap().1, vec![]);
        sh(&a, "sed -i 's/二/2/' x.txt; echo more >> new.txt; printf 'a\\nb\\n' > sub/图.md; rm k; echo l > a.log; printf 'a\\0b' > bin; head -c 5000000 /dev/zero > large");
        let (n, v) = since(&s, &stores).unwrap();
        assert_eq!(said(&v), "Abin ?, Dk +0-1, Mnew.txt +1-0, Asub/图.md +2-0, Mx.txt +1-1");
        let x = Store::of(&a, &stores).unwrap().diff(&s.tree, &n.tree, v.last().unwrap());
        assert_eq!(x.hunks[0].lines.iter().map(|l| format!("{}{}", l.0, l.2)).collect::<Vec<_>>(), [" 一", "-二", "+2", " 三", " 四"]);
        assert!(unknown(&a, &a.join("a.log")) && unknown(&a, &a.join("large")) && !unknown(&a, &a.join("x.txt")));
        // Nothing of the user's is touched.
        assert_eq!(all(&a.join(".git")), git);
        // Something that's committed in the turn has still changed in it, and one that's called otherwise is known.
        sh(&a, "git add -A; git commit -qm 2; git mv sub/图.md 说明.md");
        assert!(said(&since(&n, &stores).unwrap().1).contains("R说明.md +0-0"));
        // Without one.
        let b = d.join("b");
        std::fs::create_dir_all(b.join("node_modules/x")).unwrap();
        std::fs::write(b.join("a.txt"), "1\n").unwrap();
        let s = shot(&b, &stores).unwrap();
        std::fs::write(b.join("a.txt"), "1\n2\n").unwrap();
        std::fs::write(b.join("b.html"), "<p>").unwrap();
        std::fs::write(b.join("node_modules/x/y"), "x").unwrap();
        let (n, v) = since(&s, &stores).unwrap();
        assert_eq!(said(&v), "Ma.txt +1-0, Ab.html +1-0");
        assert!(!b.join(".git").exists());
        std::fs::remove_file(b.join("a.txt")).unwrap();
        assert_eq!(said(&since(&n, &stores).unwrap().1), "Da.txt +0-2");
        // Too much, or everything.
        assert!(shot(&qingqi::home(), &stores).is_none() && shot(Path::new("/"), &stores).is_none());
        for i in 0..MANY + 5 { std::fs::write(b.join(format!("n{i}")), "").unwrap(); }
        assert!(shot(&b, &stores).is_none());
        tidy(&stores);
        assert_eq!(std::fs::read_dir(&stores).unwrap().count(), 2);
        std::fs::remove_dir_all(d).unwrap();
    }
}
