//! What a turn changed. mi only runs commands and doesn't say what became of files, so what's in the folder is written down before a turn and after it, and the two are compared.
//! That's kept by git in a store of its own: the user's repository, its index and its objects are only read.

use std::collections::{HashMap, HashSet};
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
use crate::talk::{Kind, Part, Turn};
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
struct Store { root: PathBuf, at: PathBuf, /** The user's repository, if there's one: where it is, and its index. */ own: Option<(PathBuf, PathBuf)>, /** Its objects. */ objects: Option<PathBuf>, /** What this program keeps there itself, from its top. */ skips: Vec<PathBuf> }
pub fn stores() -> PathBuf { crate::own::cache().join("turns") }
/// Where this program writes by itself. That's nobody's work, wherever it is.
fn owns(stores: &Path) -> Vec<PathBuf> {
    use crate::own;
    [stores.into()].into_iter().chain([own::cache(), own::data(), own::state()].iter().flat_map(|d| own::by_both(d))).collect()
}
impl Store {
    fn of(dir: &Path, all: &Path) -> Option<Store> {
        let ask = |a: &[&str]| crate::git::git(dir, true, a, None).ok().map(|o| say(&o));
        let top = ask(&["rev-parse", "--path-format=absolute", "--show-toplevel", "--absolute-git-dir", "--git-path", "index", "--git-path", "objects"]);
        // The top of a repository is told without any links in it.
        let skips = |root: &Path| owns(all).into_iter().filter_map(|d| d.strip_prefix(root).ok().map(Into::into).or_else(|| Some(d.canonicalize().ok()?.strip_prefix(root).ok()?.into()))).filter(|d: &PathBuf| d.as_os_str() != "").collect::<Vec<PathBuf>>();
        let name = |root: &Path| { let mut h = DefaultHasher::new(); root.hash(&mut h); all.join(format!("{:016x}", h.finish())) };
        if let Some(t) = top { let v: Vec<&str> = t.lines().collect(); if let [root, dir, index, objects] = v[..] && !root.is_empty() { let root = PathBuf::from(root); return Some(Store { skips: skips(&root), at: name(&root), root, own: Some((dir.into(), index.into())), objects: Some(objects.into()) }); } }
        let root = dir.canonicalize().ok()?;
        // A folder that has everything in it isn't what's worked on.
        if qingqi::home().starts_with(&root) || !is_small(&root) { return None; }
        Some(Store { skips: skips(&root), at: name(&root), root, own: None, objects: None })
    }
    fn git(&self, index: Option<&Path>, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        let mut c = Command::new("git");
        for v in ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_PREFIX", "GIT_NAMESPACE"] { c.env_remove(v); }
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
                let p = std::ffi::OsStr::from_bytes(p);
                if self.skips.iter().any(|d| Path::new(p).starts_with(d)) { continue; }
                let at = self.root.join(p);
                // Something that isn't a file, like a socket, can't be kept either.
                match std::fs::symlink_metadata(&at) { Ok(m) if m.len() > LARGE || !(m.is_file() || m.is_symlink()) => continue, _ => {} }
                names.push(p.as_bytes());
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
        self.git(None, &v, None).map_or_else(|_| Diff { hunks: vec![], note: Some(zh!("Diff 已清理")) }, |o| parse(&String::from_utf8_lossy(&o[..o.len().min(2 << 20)])))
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
/// Between which two states of a folder a file is compared.
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct Span { pub root: PathBuf, pub a: String, pub b: String }
/// What came of a turn: the files, those to look at first, and what was there before and after it. Where several turns are put together each file has states of its own, as far as they're still known.
#[derive(Clone, PartialEq, Debug, Default, Hash)]
pub struct Made { pub items: Vec<Item>, pub trees: Option<(Shot, String)>, pub each: Vec<Option<Span>> }
impl Made {
    pub fn is_empty(&self) -> bool { self.items.is_empty() }
    /// All the lines that are new and gone.
    pub fn lines(&self) -> Option<(u32, u32)> { self.items.iter().filter_map(|i| i.change.as_ref()?.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1)) }
    fn span(&self, i: usize) -> Option<Span> { match &self.trees { Some((a, b)) => Some(Span { root: a.root.clone(), a: a.tree.clone(), b: b.clone() }), None => self.each.get(i)?.clone() } }
    pub fn item(&self, p: &Path) -> Option<usize> { self.items.iter().position(|i| i.path == p) }
}
/// What's written down as a turn begins, by a thread of its own, and when that was done.
#[derive(Clone, Default)]
pub struct Start(Arc<(Mutex<Option<Option<(Shot, f64)>>>, Condvar)>);
impl Start {
    pub fn set(&self, s: Option<Shot>) { *self.0.0.lock().unwrap() = Some(s.map(|s| (s, crate::talk::now()))); self.0.1.notify_all(); }
    /// It's of no use if something was done before it was finished.
    fn get(&self, acts: f64) -> Option<Shot> { let mut g = self.0.0.lock().unwrap(); while g.is_none() { g = self.0.1.wait(g).unwrap(); } g.take()?.filter(|s| s.1 <= acts).map(|s| s.0) }
}
/// When something was first done in a turn that could have changed files. What was only thought before that hasn't.
pub fn acts(t: &Turn) -> f64 {
    t.parts.iter().find_map(|p| if let Part::Steps { v, span, .. } = p { let n = v.iter().position(|s| s.kind != Kind::Think)?; Some(span.0 + v[..n].iter().filter_map(|s| s.took).sum::<f32>() as f64 * 1000.0) } else { None }).unwrap_or(f64::MAX)
}
/// Finds out what came of a turn: from what was there as it began, or else from the files that it names.
pub fn came(start: Option<(&Start, f64)>, said: &str, done: &[String], dir: &Path, begun: f64, stores: &Path) -> Made {
    if begun <= 0.0 { return Made::default(); }
    let known = start.and_then(|(s, acts)| s.get(acts)).and_then(|a| since(&a, stores).map(|(b, v)| (a, b.tree, v)));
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
/// How files changed, as a text for the right: all of them, or that one.
pub fn told(m: &Made, one: Option<usize>, stores: &Path) -> String {
    if m.trees.is_none() && m.each.is_empty() { return tr("Diff 未保存。\n").into(); }
    let items: Vec<(usize, &Item)> = m.items.iter().enumerate().filter(|(n, _)| one.is_none_or(|o| o == *n)).collect();
    let mut roots: Vec<PathBuf> = vec![];
    let (mut known, mut lost) = (vec![], false);
    for (n, i) in &items {
        let Some(f) = &i.change else { continue };
        let Some(s) = m.span(*n) else { lost = true; continue };
        if !roots.contains(&s.root) { roots.push(s.root.clone()); }
        known.push((f, s));
    }
    let mut loose: Vec<(PathBuf, Option<u64>)> = items.iter().filter(|i| i.1.change.is_none()).map(|i| (i.1.path.clone(), i.1.size)).collect();
    let mut t = String::new();
    for root in &roots {
        let Some(s) = Store::of(root, stores).filter(|s| s.root == *root && s.at.is_dir()) else { lost = true; continue };
        let mut there: HashMap<&str, bool> = HashMap::new();
        let mut is = |tree| *there.entry(tree).or_insert_with(|| s.git(None, &["cat-file", "-e", tree], None).is_ok());
        let these: Vec<&(&File, Span)> = known.iter().filter(|k| k.1.root == *root).filter(|k| { let on = is(&k.1.a) && is(&k.1.b); lost |= !on; on }).collect();
        let v: Vec<One> = these.iter().map(|(f, s)| One::of(f, &format!("{}:", s.a), Some(&format!("{}:", s.b)))).collect();
        t += &crate::sides::told(&v, &std::mem::take(&mut loose), root, &|a, i| s.git(None, a, i), &|o| these.iter().find(|k| *k.0 == o.file).map_or_else(Diff::default, |k| s.diff(&k.1.a, &k.1.b, &o.file)), one.is_none());
    }
    if !loose.is_empty() { t += &crate::sides::told(&[], &loose, Path::new("/"), &|_, _| Err(String::new()), &|_| Diff::default(), one.is_none()); }
    match (t.is_empty(), lost) { (true, true) => tr("Diff 已清理，仅保留行数。\n").into(), (true, false) => tr("无可显示的 Diff。\n").into(), (false, true) => tr!("> 部分 Diff 已清理，未显示。\n\n{}", t), (false, false) => t }
}

/// A file that turns have changed: what it's called by now, what it was called before the first of them that did, what was there then, and whether it wasn't.
struct Track { now: String, old: String, a: String, fresh: bool, times: u32, lines: Option<(u32, u32)> }
/// Every file once, whatever became of it in between.
fn tracks(v: &[&Made], root: &Path) -> Vec<Track> {
    let mut all: Vec<Track> = vec![];
    // Which of them has this name now.
    let mut at: HashMap<String, usize> = HashMap::new();
    for m in v {
        let Some((a, _)) = m.trees.as_ref().filter(|t| t.0.root == root) else { continue };
        for f in m.items.iter().filter_map(|i| i.change.as_ref()) {
            let old = f.was.as_ref().filter(|_| f.how == How::Moved).unwrap_or(&f.path);
            let i = *at.entry(old.clone()).or_insert_with(|| {
                // If one that was called so is now called otherwise, this one takes its place.
                let was = all.iter().find(|t| t.old == *old && !t.fresh).map(|t| t.a.clone());
                all.push(Track { now: old.clone(), old: old.clone(), fresh: was.is_none() && f.how == How::New, a: was.unwrap_or_else(|| a.tree.clone()), times: 0, lines: None });
                all.len() - 1
            });
            let t = &mut all[i];
            t.times += 1;
            t.lines = f.lines.filter(|_| t.times == 1);
            // Where there was another one before, that has changed, and this one is gone.
            if f.path != *old && !at.contains_key(&f.path) { at.remove(old); at.insert(f.path.clone(), i); all[i].now.clone_from(&f.path); }
        }
    }
    all
}
impl Store {
    /// How these files differ between two states.
    fn between(&self, a: &str, b: &str, names: &[&str]) -> Option<Vec<File>> {
        let mut c = vec!["diff-tree", "-r", "-M", "-z", "--raw", "--numstat", "--no-ext-diff", "--no-textconv", a, b, "--"];
        // So many names are too long for a command.
        if names.len() <= MANY / 2 { c.extend(names); }
        Some(listed(&self.git(None, &c, None).ok()?))
    }
    /// What's left of all of them by now, with the states between which that can be seen, and those that came and went.
    fn left(&self, all: &[Track], last: &str) -> Option<(Vec<(File, Span)>, Vec<String>)> {
        // Nothing at all is a state too, for those that somebody has taken away since.
        let none = say(&self.git(None, &["hash-object", "-t", "tree", "--stdin"], Some(b"")).ok()?);
        let nows: HashSet<&str> = all.iter().map(|t| &*t.now).collect();
        let mut by: Vec<((&str, &str), Vec<&Track>)> = vec![];
        for t in all {
            let k = (&*t.a, if std::fs::symlink_metadata(self.root.join(&t.now)).is_ok() { last } else { &*none });
            match by.iter_mut().find(|b| b.0 == k) { Some(b) => b.1.push(t), None => by.push((k, vec![t])) }
        }
        let mut out: Vec<(File, Span)> = vec![];
        let mut seen: HashSet<String> = HashSet::new();
        for ((a, b), these) in &by {
            let own: HashSet<&str> = these.iter().map(|t| &*t.now).collect();
            let old: HashSet<&str> = these.iter().map(|t| &*t.old).filter(|o| !nows.contains(o)).collect();
            let names: Vec<&str> = own.iter().chain(&old).copied().collect();
            for f in self.between(a, b, &names)? { if (own.contains(&*f.path) || old.contains(&*f.path)) && seen.insert(f.path.clone()) { out.push((f, Span { root: self.root.clone(), a: (*a).into(), b: (*b).into() })); } }
        }
        // One that went in a turn may have come back in a later one, by another name.
        let starts: Vec<String> = out.iter().filter(|o| o.0.how == How::Gone).fold(vec![], |mut v, o| { if !v.contains(&o.1.a) { v.push(o.1.a.clone()); } v });
        for a in starts {
            let gone: Vec<String> = out.iter().filter(|o| o.0.how == How::Gone && o.1.a == a).map(|o| o.0.path.clone()).collect();
            let new: Vec<String> = out.iter().filter(|o| o.0.how == How::New && o.1.a != a).map(|o| o.0.path.clone()).collect();
            if new.is_empty() { break; }
            let names: Vec<&str> = gone.iter().chain(&new).map(|s| &**s).collect();
            for f in self.between(&a, last, &names)?.into_iter().filter(|f| f.how == How::Moved && new.contains(&f.path)) {
                let Some(was) = f.was.clone().filter(|w| gone.contains(w)) else { continue };
                out.retain(|o| o.0.path != was && o.0.path != f.path);
                out.push((f, Span { root: self.root.clone(), a: a.clone(), b: last.into() }));
            }
        }
        // What's as it was before is no change. One that got the name another has again was there only in between, too.
        Some((out, all.iter().filter(|t| (t.fresh || t.now != t.old && nows.contains(&*t.old)) && !seen.contains(&t.now)).map(|t| t.now.clone()).collect()))
    }
}
/// What's left of all that several turns have changed.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Left { pub made: Made, /** Files that came and went. */ pub gone: Vec<PathBuf>, /** What was there is no longer known, and so not how many lines have changed in all. */ pub vague: bool }
/// Puts turns together, in their order: each file is there once, from how it was before the first of them that changed it, up to how it is after the last. One that came and went isn't, and neither is one that's as it was.
pub fn sum(v: &[&Made], stores: &Path) -> Left {
    let mut out = Left::default();
    let mut roots: Vec<&Path> = vec![];
    for (a, _) in v.iter().filter_map(|m| m.trees.as_ref()) { if !roots.contains(&&*a.root) { roots.push(&a.root); } }
    let mut all: Vec<(Item, Option<Span>)> = vec![];
    let size = |p: &Path| std::fs::symlink_metadata(p).ok().map(|m| m.len());
    for root in roots {
        let last = v.iter().rev().filter_map(|m| m.trees.as_ref()).find(|t| t.0.root == root).map_or("", |t| &t.1);
        let these = tracks(v, root);
        if let Some((files, gone)) = Store::of(root, stores).filter(|s| s.root == root && s.at.is_dir()).and_then(|s| s.left(&these, last)) {
            all.extend(files.into_iter().map(|(f, s)| { let path = root.join(&f.path); (Item { size: size(&path), path, change: Some(f) }, Some(s)) }));
            out.gone.extend(gone.iter().map(|g| root.join(g)));
            continue;
        }
        // Then it's only known what was said of each turn.
        out.vague = true;
        for t in these {
            let path = root.join(&t.now);
            let there = size(&path);
            let how = match (t.fresh, there.is_some()) { (true, false) => { out.gone.push(path); continue } (true, true) => How::New, (false, false) => How::Gone, (false, true) => if t.now == t.old { How::Changed } else { How::Moved } };
            all.push((Item { path, size: there, change: Some(File { was: (how == How::Moved).then(|| t.old.clone()), path: t.now, how, fresh: false, lines: t.lines, mark: 0 }) }, None));
        }
    }
    let mut seen: HashSet<PathBuf> = all.iter().map(|i| i.0.path.clone()).chain(out.gone.iter().cloned()).collect();
    // Of others it's only known that they were written.
    for i in v.iter().flat_map(|m| m.items.iter().filter(|i| i.change.is_none() || m.trees.is_none())) {
        if !seen.insert(i.path.clone()) { continue; }
        match size(&i.path) { Some(n) => all.push((Item { path: i.path.clone(), size: Some(n), change: None }, None)), None => out.gone.push(i.path.clone()) }
    }
    all.sort_by(|a, b| in_order(&a.0.path, &b.0.path));
    out.gone.sort_by(|a, b| in_order(a, b));
    (out.made.items, out.made.each) = all.into_iter().unzip();
    out
}
/// Which files of a turn are only gone because turns before it had made them: work that was cleared away, by their numbers. One that was there before all of them isn't such a file.
pub fn passing<'a>(before: impl Iterator<Item = &'a Made>, m: &Made) -> Vec<usize> {
    let gone = |i: &Item| i.size.is_none() && i.change.as_ref().is_some_and(|c| c.how == How::Gone);
    if !m.items.iter().any(gone) { return vec![]; }
    // Whether each of them began here, by its name.
    let mut own: HashMap<PathBuf, bool> = HashMap::new();
    for i in before.flat_map(|b| &b.items) {
        let Some(c) = &i.change else { own.entry(i.path.clone()).or_insert(false); continue };
        let was = c.was.as_ref().filter(|_| c.how == How::Moved).and_then(|w| Some(i.path.ancestors().nth(Path::new(&c.path).components().count())?.join(w)));
        let new = match was { Some(w) => *own.entry(w).or_insert(false), None => c.how == How::New };
        own.entry(i.path.clone()).or_insert(new);
    }
    m.items.iter().enumerate().filter(|(_, i)| gone(i) && own.get(&i.path) == Some(&true)).map(|i| i.0).collect()
}
/// Folder by folder, and in each as people would sort: 2 comes before 10.
pub fn in_order(a: &Path, b: &Path) -> std::cmp::Ordering {
    let key = |p: &Path| {
        let name = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut v: Vec<(String, Option<u64>)> = vec![(String::new(), None)];
        for c in name.chars() {
            let last = v.last_mut().unwrap();
            if let Some(d) = c.to_digit(10) { last.1 = Some(last.1.unwrap_or(0).saturating_mul(10).saturating_add(d as u64)); } else if last.1.is_some() { v.push((c.into(), None)); } else { last.0.push(c); }
        }
        v
    };
    a.parent().cmp(&b.parent()).then_with(|| key(a).cmp(&key(b))).then_with(|| a.cmp(b))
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
    if s.is_empty() { return if named { format!("`{name}`\n\n{note}") } else if note.is_empty() { tr("内容无变化。\n").into() } else { note }; }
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
        "files": m.items.iter().take(MANY).map(|i| json!({"path": i.path, "is": i.change.as_ref().map(|f| f.how.letter()), "name": i.change.as_ref().map(|f| &f.path), "was": i.change.as_ref().and_then(|f| f.was.as_ref()), "lines": i.change.as_ref().and_then(|f| f.lines)})).collect::<Vec<_>>()}));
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
            let change = how.and_then(|how| Some(File { path: s(&f["name"])?, was: s(&f["was"]), how, fresh: false, lines: f["lines"][0].as_u64().zip(f["lines"][1].as_u64()).map(|(a, b)| (a as u32, b as u32)), mark: 0 }));
            Some(Item { size: std::fs::metadata(&path).ok().map(|m| m.len()), path, change })
        }).collect();
        Some((v["turn"].as_i64()?, (v["begun"].as_f64()?, Made { items, trees, each: vec![] })))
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
        let f = |how, lines| File { path: "a`b.rs".into(), was: None, how, fresh: false, lines, mark: 0 };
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
        let i = |n: &str, how| Item { path: n.into(), size: Some(1), change: Some(File { path: n.into(), was: None, how, fresh: false, lines: Some((2, 3)), mark: 0 }) };
        assert_eq!(Made { items: vec![i("a", How::New), i("b", How::Changed)], ..Made::default() }.lines(), Some((4, 6)));
    }
    /// A folder that turns work in, and the state it's in.
    struct Bench { all: PathBuf, dir: PathBuf, stores: PathBuf, now: Shot }
    impl Bench {
        fn new(name: &str, first: &str) -> Bench {
            let all = std::env::temp_dir().join(format!("lmd-turns-{name}-{}", std::process::id()));
            std::fs::create_dir_all(all.join("a")).unwrap();
            let (dir, stores) = (all.join("a").canonicalize().unwrap(), all.join("stores"));
            sh(&dir, &format!("git init -q -b main .; {first}; git add .; git commit -qm 1"));
            Bench { now: shot(&dir, &stores).unwrap(), all, dir, stores }
        }
        fn turn(&mut self, c: &str) -> Made {
            sh(&self.dir, c);
            let (n, v) = since(&self.now, &self.stores).unwrap();
            let items = v.into_iter().map(|f| Item { path: self.dir.join(&f.path), size: Some(1), change: Some(f) }).collect();
            let was = std::mem::replace(&mut self.now, n);
            Made { items, trees: Some((was, self.now.tree.clone())), ..Made::default() }
        }
        /// What's left of these turns, what came and went, and how that's told.
        fn left(&self, v: &[&Made]) -> (String, String, String) {
            let l = sum(v, &self.stores);
            (said(&l.made.items.iter().filter_map(|i| i.change.clone()).collect::<Vec<_>>()), l.gone.iter().map(|g| g.strip_prefix(&self.dir).unwrap().to_string_lossy().into_owned()).collect::<Vec<_>>().join(", "), told(&l.made, None, &self.stores))
        }
    }
    impl Drop for Bench { fn drop(&mut self) { std::fs::remove_dir_all(&self.all).ok(); } }
    #[test]
    fn what_is_our_own_is_no_change() {
        let b = Bench::new("own", "echo 1 > x");
        // The folder that's worked in has the stores in it, as the user's own may.
        let stores = b.dir.join(".cache/mi-agent-desktop/turns");
        let was = shot(&b.dir, &stores).unwrap();
        sh(&b.dir, "echo 2 > x; mkdir -p .cache/other .cache/mi-agent-desktop-x; echo a > .cache/other/y; echo b > .cache/mi-agent-desktop-x/z; echo c > .cache/mi-agent-desktop/turns/w");
        assert_eq!(said(&since(&was, &stores).unwrap().1), "A.cache/mi-agent-desktop-x/z +1-0, A.cache/other/y +1-0, Mx +1-1");
        let own = owns(&stores);
        assert!([qingqi::cache_dir(), crate::keep::file().parent().unwrap().parent().unwrap().into()].iter().all(|d| ["mi-agent-desktop", "litemiyu-desktop"].iter().all(|n| own.contains(&d.join(n)))));
    }
    #[test]
    fn turns_are_put_together() {
        let mut b = Bench::new("sum", "printf '1\\n2\\n3\\n' > old; seq 50 > b; echo x > same");
        let one = b.turn("echo 1 > new; echo 1 > temp; echo 4 >> old; echo y > same");
        assert_eq!(b.left(&[&one]).0, "Anew +1-0, Mold +1-0, Msame +1-1, Atemp +1-0");
        let two = b.turn("echo 2 >> new; git mv b c; echo 5 >> old");
        let three = b.turn("rm temp; echo x > same; echo 3 >> new");
        let (left, gone, t) = b.left(&[&one, &two, &three]);
        // What came and went isn't there, and neither is what's as it was.
        assert_eq!((&*left, &*gone), ("Rc +0-0, Anew +3-0, Mold +2-0", "temp"));
        assert!(t.contains("+4\n+5\n") && !t.contains("temp") && t.contains("b → c"), "{t}");
        // The last one alone: there it's the first that's gone, and the other is back.
        assert_eq!(b.left(&[&three]).0, "Mnew +1-0, Msame +1-1, Dtemp +0-1");
        // One of them is told alone, from the same two states.
        let l = sum(&[&one, &two, &three], &b.stores);
        let t = told(&l.made, l.made.item(&b.dir.join("old")), &b.stores);
        assert!(t.contains("+4\n+5\n") && !t.contains("new"), "{t}");
        // Once what was kept is gone, that's said, and only what's certain still counts.
        std::fs::remove_dir_all(&b.stores).unwrap();
        let l = sum(&[&one, &two, &three], &b.stores);
        assert!(l.vague);
        assert_eq!(said(&l.made.items.iter().filter_map(|i| i.change.clone()).collect::<Vec<_>>()), "Rc +0-0, Anew ?, Mold ?, Msame ?");
        assert_eq!(l.gone, [b.dir.join("temp")]);
        assert!(told(&l.made, None, &b.stores).contains("已清理") && told(&one, None, &b.stores).contains("已清理"));
        assert!(told(&sum(&[], &b.stores).made, None, &b.stores).contains("未保存"));
    }
    #[test]
    fn what_goes_and_comes_back() {
        let mut b = Bench::new("back", "seq 30 > a; seq 100 140 > b; seq 200 260 > c; seq 300 330 > d; seq 400 440 > e; mkdir sub; seq 9 > sub/x");
        // Gone and there again: changed, or as it was. Gone and there by another name, in one turn or in two.
        let one = b.turn("rm a b c; mv d sub/d; echo 1 > t1; mv e e1");
        let two = b.turn("(seq 30; echo z) > a; seq 100 140 > b; seq 200 260 > c2; mv t1 t2; mv e1 e; rm -r sub/x");
        assert_eq!(b.left(&[&one, &two]).0, "Ma +1-0, Rc2 +0-0, At2 +1-0, Rsub/d +0-0, Dsub/x +0-9");
        assert_eq!(b.left(&[&one, &two]).1, "");
        // A new one with a name that another had before has changed, as far as the name goes.
        let three = b.turn("rm t2; seq 500 510 > d; mv sub/d d2; mv a a2; mv a2 a");
        assert_eq!((b.left(&[&one, &two, &three]).0, b.left(&[&one, &two, &three]).1), ("Ma +1-0, Rc2 +0-0, Md +11-31, Ad2 +31-0, Dsub/x +0-9".into(), "t2".into()));
        // One written over another: that has changed, and this one is gone.
        let four = b.turn("mv b a");
        assert_eq!(b.left(&[&one, &two, &three, &four]).0, "Ma +41-30, Db +0-41, Rc2 +0-0, Md +11-31, Ad2 +31-0, Dsub/x +0-9");
        // What the user did between two turns to files that none of them touched is no concern of theirs.
        b.turn("echo mine > mine; echo x >> e; rm c2");
        let six = b.turn("echo 6 > six");
        let (left, gone, t) = b.left(&[&one, &two, &three, &four, &six]);
        assert!(!left.contains("mine") && left.contains("Asix +1-0") && left.contains("Dc +0-61"), "{left}");
        assert!(gone.contains("t2") && t.contains("six"));
        // One that somebody has taken away since isn't there either.
        sh(&b.dir, "rm six d2");
        let (left, gone, _) = b.left(&[&one, &two, &three, &four, &six]);
        assert!(!left.contains("six") && !left.contains("d2") && gone.contains("six") && gone.contains("d2"), "{left} | {gone}");
    }
    #[test]
    fn what_was_only_there_for_a_while_is_told_from_the_rest() {
        let made = |v: &[(&str, How, &str)]| Made { items: v.iter().map(|(p, how, was)| Item { path: Path::new("/w").join(p), size: (*how != How::Gone).then_some(1), change: Some(File { mark: 0, path: (*p).into(), was: Some(was.to_string()).filter(|w| !w.is_empty()), how: *how, fresh: false, lines: None }) }).collect(), ..Made::default() };
        let one = made(&[("a/new", How::New, ""), ("old", How::Changed, ""), ("b/x", How::New, "")]);
        let two = made(&[("b/y", How::Moved, "b/x"), ("mine", How::Gone, ""), ("moved", How::Moved, "was")]);
        let back = made(&[("mine", How::New, "")]);
        let last = made(&[("a/new", How::Gone, ""), ("b/y", How::Gone, ""), ("keeps", How::New, ""), ("mine", How::Gone, ""), ("moved", How::Gone, ""), ("old", How::Gone, ""), ("other", How::Gone, "")]);
        assert_eq!(passing([&one, &two, &back].into_iter(), &last), [0, 1]);
        assert!(passing([].into_iter(), &last).is_empty() && passing([&one].into_iter(), &back).is_empty());
    }
    #[test]
    fn files_are_in_order() {
        let mut v: Vec<PathBuf> = ["b/1", "图 10.png", "图 2.png", "a10b2", "a10b1", "a9", "B", "a/z", "图 1.png", "a/002", "a/000", "a/01"].map(Into::into).to_vec();
        v.sort_by(|a, b| in_order(a, b));
        assert_eq!(v, ["a9", "a10b1", "a10b2", "B", "图 1.png", "图 2.png", "图 10.png", "a/000", "a/01", "a/002", "a/z", "b/1"].map(PathBuf::from));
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
