//! What git says about a folder, and what the user has it do. It's all done by the program `git`, somewhere else than where the window is drawn.

use std::collections::HashMap;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;

use qingqi::window::Waker;

/// More of a file than this isn't read, and more lines than this aren't shown.
const MOST: usize = 2 << 20;
const LINES: usize = 6000;
/// So many commits are in the list.
const COMMITS: usize = 200;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum How { Changed, New, Gone, Moved, /** Both sides have changed it. */ Torn }
impl How { /** In a word, on a mark beside the name. */ pub fn word(self) -> &'static str { match self { How::Changed => "修改", How::New => "新建", How::Gone => "删除", How::Moved => "改名", How::Torn => "冲突" } }
    pub fn letter(self) -> &'static str { match self { How::Changed => "M", How::New => "A", How::Gone => "D", How::Moved => "R", How::Torn => "U" } } }
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct File { pub path: String, /** What it was called. */ pub was: Option<String>, pub how: How, /** Git doesn't know it yet. */ pub fresh: bool, /** Lines that are new and gone, if it has lines. */ pub lines: Option<(u32, u32)> }
#[derive(Clone, PartialEq, Debug)]
pub struct Commit { pub id: String, pub title: String, pub who: String, pub at: i64, /** Nobody else has it yet. */ pub here: bool }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Repo { pub root: PathBuf, /** Empty when none is checked out. */ pub branch: String, /** Nothing was committed yet. */ pub unborn: bool, pub upstream: Option<String>, pub ahead: u32, pub behind: u32, pub files: Vec<File>, pub log: Vec<Commit>, pub remotes: Vec<String>, /** Local ones first, those used last before the others, and then the ones that only a remote has. */ pub branches: Vec<String>, pub far: Vec<String>, /** It's in the middle of putting two together. */ pub merges: bool }
impl Repo {
    /// So many commits would be pushed, and where to. The last says that the branch is new there.
    pub fn pushes(&self) -> Option<(u32, String, bool)> {
        if self.branch.is_empty() || self.unborn { return None; }
        match &self.upstream {
            Some(u) => (self.ahead > 0).then(|| (self.ahead, u.clone(), false)),
            None => { let r = self.remotes.iter().find(|r| *r == "origin").or(self.remotes.first())?; Some((self.log.iter().filter(|c| c.here).count() as u32, format!("{r}/{}", self.branch), true)) }
        }
    }
}
#[derive(Clone, PartialEq, Debug)]
pub enum Found { /** There's no repository. */ None, Repo(Box<Repo>), Bad(String) }

/// Something whose changes can be shown: a file as it is now, or in a commit.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct Of { pub commit: Option<String>, pub path: String }
#[derive(Clone, PartialEq, Debug)]
pub struct Hunk { /** The line it begins at, and which one that was before. */ pub at: u32, pub old: u32, /** What it's in, like the name of a function. */ pub about: String, /** `+`, `-` or a space, the number of the line, and the line. */ pub lines: Vec<(char, u32, String)> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Diff { pub hunks: Vec<Hunk>, /** Why there's nothing to show, or not all of it. */ pub note: Option<&'static str> }

/// What the user wants done.
#[derive(Clone, PartialEq, Debug)]
pub enum Op { Commit { files: Vec<File>, text: String, /** All there are. */ all: bool }, Push, Switch(String), Branch(String), Drop(File), Init, /** Has a message written for these: the program that asks the AI, and which model. */ Words { files: Vec<File>, agent: String, model: String } }
impl Op { pub fn said(&self) -> &'static str { match self { Op::Commit { .. } => "正在提交", Op::Push => "正在推送", Op::Switch(_) | Op::Branch(_) => "正在切换分支", Op::Drop(_) => "正在放弃改动", Op::Init => "正在建立仓库", Op::Words { .. } => "正在写提交说明" } } }

enum Came { Found(PathBuf, Found), Diff(Of, Diff), Inside(String, Result<Vec<File>, String>), Did(Op, Result<String, String>) }

/// The folder that's looked at, and what's known of it.
pub struct Git {
    dir: Option<PathBuf>, pub found: Option<Found>, /** Files that aren't to be committed. */ pub off: Vec<String>, /** Those that were there when it was last looked at. */ known: Vec<String>,
    pub open: Vec<Of>, pub diffs: HashMap<Of, Rc<Diff>>, /** Commits that are open, and the files in them. */ pub inside: HashMap<String, Option<Rc<Vec<File>>>>,
    pub busy: Option<&'static str>, looks: bool, again: bool, to: mpsc::Sender<Came>, from: mpsc::Receiver<Came>, waker: Option<Waker>,
}
/// What came of something.
pub enum Did { Said(String), /** This is the message. */ Words(String), Committed, /** Files here are others now. */ Moved }

impl Git {
    pub fn new(waker: Option<Waker>) -> Git { let (to, from) = mpsc::channel(); Git { dir: None, found: None, off: vec![], known: vec![], open: vec![], diffs: HashMap::new(), inside: HashMap::new(), busy: None, looks: false, again: false, to, from, waker } }
    fn aside(&self, f: impl FnOnce() -> Came + Send + 'static) {
        let Some(w) = self.waker.clone() else { return };
        let t = self.to.clone();
        std::thread::spawn(move || { t.send(f()).ok(); w.wake(); });
    }
    pub fn repo(&self) -> Option<&Repo> { match &self.found { Some(Found::Repo(r)) => Some(r), _ => None } }
    /// Looks at this folder, and once more if it's looked at already, as something may have changed since it began.
    pub fn look(&mut self, dir: &str) {
        let dir = PathBuf::from(dir);
        if self.dir.as_ref() != Some(&dir) { (self.found, self.dir) = (None, Some(dir.clone())); self.forget(); }
        if self.looks { self.again = true; return; }
        self.looks = true;
        self.aside(move || { let f = find(&dir); Came::Found(dir, f) });
    }
    fn forget(&mut self) { self.off.clear(); self.known.clear(); self.open.clear(); self.diffs.clear(); self.inside.clear(); }
    /// Nothing of it is wanted any more.
    pub fn rest(&mut self) { (self.dir, self.found) = (None, None); self.forget(); }
    /// Shows what has changed in it, or hides that.
    pub fn turn(&mut self, of: Of) {
        if let Some(i) = self.open.iter().position(|o| *o == of) { self.open.remove(i); self.diffs.remove(&of); return; }
        self.open.push(of.clone());
        self.read(of);
    }
    /// The file that this is about.
    pub fn file(&self, of: &Of) -> Option<&File> { match &of.commit { None => self.repo()?.files.iter().find(|f| f.path == of.path), Some(c) => self.inside.get(c)?.as_ref()?.iter().find(|f| f.path == of.path) } }
    fn read(&self, of: Of) {
        let (Some(r), Some(f)) = (self.repo(), self.file(&of)) else { return };
        let (root, f, unborn) = (r.root.clone(), f.clone(), r.unborn);
        self.aside(move || { let d = diff(&root, &f, of.commit.as_deref(), unborn); Came::Diff(of, d) });
    }
    /// Shows what's in a commit, or hides that.
    pub fn unfold(&mut self, id: &str) {
        if self.inside.remove(id).is_some() { self.open.retain(|o| o.commit.as_deref() != Some(id)); self.diffs.retain(|o, _| o.commit.as_deref() != Some(id)); return; }
        let Some(root) = self.repo().map(|r| r.root.clone()) else { return };
        self.inside.insert(id.into(), None);
        let id = id.to_owned();
        self.aside(move || { let r = inside(&root, &id); Came::Inside(id, r) });
    }
    pub fn picked(&self) -> Vec<File> { self.repo().map(|r| r.files.iter().filter(|f| !self.off.contains(&f.path)).cloned().collect()).unwrap_or_default() }
    pub fn act(&mut self, op: Op) {
        if self.busy.is_some() { return; }
        let root = match (&self.found, &self.dir) { (Some(Found::Repo(r)), _) => r.root.clone(), (_, Some(d)) => d.clone(), _ => return };
        self.busy = Some(op.said());
        let r = self.repo().cloned().unwrap_or_default();
        self.aside(move || { let d = run(&root, &r, &op); Came::Did(op, d) });
    }
    /// Takes in what has come. True if there's something new to see.
    pub fn take(&mut self) -> (bool, Vec<Did>) {
        let (mut any, mut did) = (false, vec![]);
        while let Ok(c) = self.from.try_recv() {
            match c {
                Came::Found(d, f) => {
                    self.looks = false;
                    let now = self.dir.clone();
                    if std::mem::take(&mut self.again) || now.as_ref() != Some(&d) { if let Some(n) = &now { self.look(&n.to_string_lossy().into_owned()); } }
                    if now.as_ref() != Some(&d) { continue; }
                    if self.found.as_ref() == Some(&f) { self.open.iter().filter(|o| o.commit.is_none()).cloned().collect::<Vec<_>>().into_iter().for_each(|o| self.read(o)); continue; }
                    if let Found::Repo(r) = &f {
                        // What looks like it holds a secret has to be chosen by the user.
                        for f in r.files.iter().filter(|f| f.fresh && !self.known.contains(&f.path) && secret(&f.path)) { self.off.push(f.path.clone()); }
                        self.known = r.files.iter().map(|f| f.path.clone()).collect();
                        self.off.retain(|p| self.known.contains(p));
                        self.open.retain(|o| o.commit.is_some() || self.known.contains(&o.path));
                    }
                    self.found = Some(f);
                    let open = &self.open;
                    self.diffs.retain(|o, _| open.contains(o));
                    for o in self.open.iter().filter(|o| o.commit.is_none()) { self.read(o.clone()); }
                    any = true;
                }
                Came::Diff(o, d) => if self.open.contains(&o) && self.diffs.get(&o).is_none_or(|n| **n != d) { self.diffs.insert(o, Rc::new(d)); any = true; },
                Came::Inside(id, Ok(v)) => if let Some(i) = self.inside.get_mut(&id) { *i = Some(Rc::new(v)); any = true; },
                Came::Inside(id, Err(e)) => { self.inside.remove(&id); did.push(Did::Said(e)); }
                Came::Did(op, r) => {
                    self.busy = None;
                    any = true;
                    match (op, r) {
                        (Op::Words { .. }, Ok(t)) => { did.push(Did::Words(t)); continue; }
                        (Op::Commit { .. }, Ok(t)) => { did.push(Did::Committed); did.push(Did::Said(t)); }
                        (Op::Switch(_) | Op::Branch(_) | Op::Drop(_), Ok(t)) => { did.push(Did::Moved); did.push(Did::Said(t)); }
                        (_, Ok(t) | Err(t)) => did.push(Did::Said(t)),
                    }
                    if let Some(d) = self.dir.clone() { self.look(&d.to_string_lossy()); }
                }
            }
        }
        (any, did)
    }
}
/// It may hold a key or a password, going by its name.
fn secret(path: &str) -> bool {
    let n = path.rsplit('/').next().unwrap_or_default().to_lowercase();
    n == ".env" || n.starts_with(".env.") && !["example", "sample", "template"].iter().any(|e| n.ends_with(e)) || [".pem", ".key", ".p12", ".pfx", ".kdbx", ".keystore"].iter().any(|e| n.ends_with(e)) || n.starts_with("id_rsa") || n.starts_with("id_ed25519") || n.contains("secret") || n.contains("credential")
}

/// All that isn't committed, as a text for the right.
pub fn told(r: &Repo) -> String {
    let mut out = String::new();
    for f in r.files.iter().take(200) { out += &crate::turns::patch(f, &diff(&r.root, f, None, r.unborn), true); if out.len() > MOST * 2 { out += "\n> 改动太多，只显示前面的。\n"; break; } }
    out
}
/// What git writes, or what it says is wrong. `looks` is for what changes nothing: it takes no locks then, so that nobody else has to wait, and starts nothing that the repository names.
pub fn git(root: &Path, looks: bool, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> { done(ask(root, looks, args), input).map(|o| o.0) }
fn ask(root: &Path, looks: bool, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_PREFIX"] { c.env_remove(v); }
    c.arg("-C").arg(root).args(["-c", "core.quotepath=off", "-c", "color.ui=false"]);
    if looks { c.args(["-c", "core.fsmonitor=false"]).env("GIT_OPTIONAL_LOCKS", "0"); }
    c.args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_LITERAL_PATHSPECS", "1").env("GIT_PAGER", "cat").env("GIT_EDITOR", "true");
    c
}
/// Goes to another branch as git does it by itself: what isn't committed is taken along, and if it can't be, nothing happens. Nothing is forced, put aside or thrown away.
fn switch(root: &Path, to: &str, args: &[&str]) -> Result<(), String> {
    let mut c = ask(root, false, args);
    // What it says is understood in one language only.
    c.env("LC_ALL", "C.UTF-8").env("LANGUAGE", "C");
    done(c, None).map(|_| ()).map_err(|e| refused(to, &e))
}
/// Why git didn't, for people.
fn refused(to: &str, e: &str) -> String {
    let files: Vec<&str> = e.lines().filter_map(|l| l.strip_prefix('\t')).map(str::trim).filter(|l| !l.is_empty()).collect();
    if e.contains("would be overwritten") && !files.is_empty() {
        let more = if files.len() > 3 { format!(" 等 {} 个文件", files.len()) } else { String::new() };
        return format!("没有切换：{}{more} 的改动还没提交，和 {to} 里的有冲突", files.iter().take(3).copied().collect::<Vec<_>>().join("、"));
    }
    if let Some((_, at)) = e.split_once("already used by worktree at ").or_else(|| e.split_once("already checked out at ")) { return format!("没有切换：{to} 已经在另一个目录里打开了，在 {}", crate::keep::short(at.trim().trim_matches('\''))); }
    if e.contains("resolve your current index") { return "没有切换：先解决冲突".into(); }
    if let Some((_, what)) = e.split_once("cannot switch branch ") { return format!("没有切换：正在 {}，先完成或者放弃它", what.lines().next().unwrap_or_default().trim_start_matches("while ").trim_start_matches("in the middle of ").trim_start_matches("a ").trim_start_matches("an ").trim_end_matches(" session")); }
    if e.contains("already exists") { return format!("没有新建：已经有 {to} 这个分支了"); }
    format!("没有切换：{e}")
}
/// Runs it without a terminal, so that nothing it starts can wait for an answer there. What it wrote comes also if it failed with 1 and had nothing to say about that.
pub fn done(mut c: Command, input: Option<&[u8]>) -> Result<(Vec<u8>, i32), String> {
    unsafe { c.pre_exec(|| { libc::setsid(); Ok(()) }); }
    let name = c.get_program().to_string_lossy().into_owned();
    let mut p = c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { format!("没有安装 {name}") } else { format!("{name}：{e}") })?;
    // Written from elsewhere, as it may write before it has read everything.
    let feed = input.map(|i| { let (mut to, i) = (p.stdin.take().unwrap(), i.to_vec()); std::thread::spawn(move || { to.write_all(&i).ok(); }) });
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(f) = feed { f.join().ok(); }
    let said = String::from_utf8_lossy(&o.stderr).trim().to_owned();
    if o.status.success() || o.status.code() == Some(1) && said.is_empty() && !o.stdout.is_empty() { return Ok((o.stdout, o.status.code().unwrap_or(0))); }
    // The hints are for a terminal.
    let v: Vec<&str> = said.lines().filter(|l| !l.starts_with("hint:") && !l.trim().is_empty()).collect();
    let v = &v[v.len().saturating_sub(6)..];
    Err(if v.is_empty() { let t = String::from_utf8_lossy(&o.stdout).trim().lines().last().unwrap_or_default().to_owned(); if t.is_empty() { format!("{name} 没有完成") } else { t } } else { v.iter().map(|l| l.trim_start_matches("fatal: ").trim_start_matches("error: ")).collect::<Vec<_>>().join("\n") })
}
pub fn say(v: &[u8]) -> String { String::from_utf8_lossy(v).trim_end_matches('\n').to_owned() }
fn words(v: &[u8]) -> Vec<String> { String::from_utf8_lossy(v).split('\0').map(str::to_owned).collect() }

fn find(dir: &Path) -> Found {
    let root = match git(dir, true, &["rev-parse", "--show-toplevel"], None) {
        Ok(r) if !say(&r).is_empty() => PathBuf::from(say(&r)),
        Ok(_) => return Found::None,
        // It says this in the user's language, and is asked again in one that's known.
        Err(e) => return if dir.ancestors().any(|d| d.join(".git").exists()) { Found::Bad(e) } else { Found::None },
    };
    match repo(&root) { Ok(r) => Found::Repo(Box::new(r)), Err(e) => Found::Bad(e) }
}
fn repo(root: &Path) -> Result<Repo, String> {
    let look = |a: &[&str]| git(root, true, a, None);
    let mut r = Repo { root: root.into(), ..Repo::default() };
    status(&String::from_utf8_lossy(&look(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"])?), &mut r);
    let counts = numbers(&look(&["diff", "--no-ext-diff", "--no-textconv", "-M", "--numstat", "-z", if r.unborn { "4b825dc642cb6eb9a060e54bf8d69288fbee4904" } else { "HEAD" }]).unwrap_or_default());
    for f in &mut r.files { f.lines = if f.fresh { count(&root.join(&f.path)) } else { counts.iter().find(|c| c.0 == f.path).and_then(|c| c.1) }; }
    r.remotes = say(&look(&["remote"]).unwrap_or_default()).lines().map(Into::into).collect();
    // A branch that follows another one here has nobody to push to.
    if r.upstream.as_ref().is_some_and(|u| !r.remotes.iter().any(|m| u.starts_with(&format!("{m}/")))) { r.upstream = None; r.ahead = 0; r.behind = 0; }
    r.merges = look(&["rev-parse", "--git-path", "MERGE_HEAD"]).is_ok_and(|p| root.join(say(&p)).exists());
    let refs = |of: &str| words(&look(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)%00", of]).unwrap_or_default()).iter().map(|s| s.trim().trim_start_matches(of).trim_start_matches('/').to_owned()).filter(|s| !s.is_empty()).collect::<Vec<_>>();
    r.branches = refs("refs/heads");
    r.far = refs("refs/remotes").into_iter().filter(|b| !b.ends_with("/HEAD") && b.split_once('/').is_some_and(|(_, n)| !r.branches.iter().any(|l| l == n))).collect();
    if !r.unborn {
        let n = format!("-n{COMMITS}");
        let here: Vec<String> = if r.upstream.is_some() { look(&["rev-list", &n, "HEAD", "--not", "@{upstream}"]) } else { look(&["rev-list", &n, "HEAD", "--not", "--remotes"]) }.map(|o| say(&o).lines().map(Into::into).collect()).unwrap_or_default();
        let v = words(&look(&["log", &n, "--no-show-signature", "--format=%H%x00%s%x00%an%x00%ct%x00"])?);
        r.log = v.chunks_exact(4).map(|c| { let id = c[0].trim().to_owned(); Commit { here: here.contains(&id), id, title: c[1].clone(), who: c[2].clone(), at: c[3].parse().unwrap_or(0) } }).collect();
    }
    Ok(r)
}
fn status(s: &str, r: &mut Repo) {
    let mut v = s.split('\0');
    while let Some(l) = v.next() {
        let Some((what, rest)) = l.split_once(' ') else { continue };
        let nth = |n: usize| rest.splitn(n, ' ').nth(n - 1).unwrap_or_default().to_owned();
        let how = |xy: &str| if xy.contains('D') { How::Gone } else if xy.contains('R') || xy.contains('C') { How::Moved } else if xy.contains('A') { How::New } else { How::Changed };
        match what {
            "#" => match rest.split_once(' ') {
                Some(("branch.oid", o)) => r.unborn = o == "(initial)",
                Some(("branch.head", b)) => r.branch = if b == "(detached)" { String::new() } else { b.into() },
                Some(("branch.upstream", u)) => r.upstream = Some(u.into()),
                Some(("branch.ab", n)) => if let Some((a, b)) = n.split_once(' ') { (r.ahead, r.behind) = (a.trim_start_matches('+').parse().unwrap_or(0), b.trim_start_matches('-').parse().unwrap_or(0)); },
                _ => {}
            },
            "1" => r.files.push(File { path: nth(8), was: None, how: how(&rest[..2.min(rest.len())]), fresh: false, lines: None }),
            "2" => { let was = v.next().map(Into::into); r.files.push(File { path: nth(9), was, how: how(&rest[..2.min(rest.len())]), fresh: false, lines: None }); }
            "u" => r.files.push(File { path: nth(10), was: None, how: How::Torn, fresh: false, lines: None }),
            "?" => r.files.push(File { path: rest.into(), was: None, how: How::New, fresh: true, lines: None }),
            _ => {}
        }
    }
    r.files.sort_by(|a, b| a.path.cmp(&b.path));
}
/// Files with the lines that are new and gone in them, and what they were called.
fn numbers(o: &[u8]) -> Vec<(String, Option<(u32, u32)>, Option<String>)> {
    let v = words(o);
    let (mut out, mut i) = (vec![], 0);
    while i < v.len() {
        let mut c = v[i].splitn(3, '\t');
        let (Some(a), Some(b), Some(p)) = (c.next(), c.next(), c.next()) else { i += 1; continue };
        let n = a.parse().ok().zip(b.parse().ok());
        if p.is_empty() && i + 2 < v.len() { out.push((v[i + 2].clone(), n, Some(v[i + 1].clone()))); i += 3; } else { out.push((p.to_owned(), n, None)); i += 1; }
    }
    out
}
/// The lines of a file that git doesn't know, or none if it isn't text.
fn count(p: &Path) -> Option<(u32, u32)> {
    let m = std::fs::symlink_metadata(p).ok()?;
    if m.is_symlink() { return Some((1, 0)); }
    if !m.is_file() || m.len() > MOST as u64 { return None; }
    let d = std::fs::read(p).ok()?;
    if d[..d.len().min(8000)].contains(&0) { return None; }
    Some(((d.iter().filter(|b| **b == b'\n').count() + (d.last().is_some_and(|b| *b != b'\n')) as usize) as u32, 0))
}
fn inside(root: &Path, id: &str) -> Result<Vec<File>, String> {
    let o = git(root, true, &["show", "--no-show-signature", "--no-ext-diff", "--no-textconv", "--first-parent", "-m", "--format=", "--raw", "--numstat", "-M", "-z", id], None)?;
    Ok(listed(&o))
}
/// The raw lines say what became of each file, and the numbers come after all of them.
pub fn listed(o: &[u8]) -> Vec<File> {
    let v = words(o);
    let (mut hows, mut i) = (HashMap::new(), 0);
    while i < v.len() && v[i].starts_with(':') {
        let how = match v[i].rsplit(' ').next().and_then(|s| s.chars().next()) { Some('A') => How::New, Some('D') => How::Gone, Some('R' | 'C') => How::Moved, _ => How::Changed };
        let n = if how == How::Moved { 2 } else { 1 };
        if let Some(p) = v.get(i + n) { hows.insert(p.clone(), how); }
        i += n + 1;
    }
    numbers(v[i..].join("\0").as_bytes()).into_iter().map(|(path, lines, was)| File { how: hows.get(&path).copied().unwrap_or(How::Changed), path, was, fresh: false, lines }).collect()
}
fn diff(root: &Path, f: &File, commit: Option<&str>, unborn: bool) -> Diff {
    const HOW: [&str; 4] = ["--no-ext-diff", "--no-textconv", "-M", "--no-color"];
    let mut a: Vec<&str> = vec![];
    match commit {
        Some(c) => { a.extend(["show", "--no-show-signature", "--first-parent", "-m", "--format="]); a.extend(HOW); a.extend([c, "--"]); }
        None if f.fresh => { a.push("diff"); a.extend(HOW); a.extend(["--no-index", "--", "/dev/null"]); }
        None => { a.push("diff"); a.extend(HOW); a.extend([if unborn { "4b825dc642cb6eb9a060e54bf8d69288fbee4904" } else { "HEAD" }, "--"]); }
    }
    if let Some(w) = &f.was { a.push(w); }
    a.push(&f.path);
    // A path that begins with a line is no option there, but one of another kind.
    let own = format!("./{}", f.path);
    if commit.is_none() && f.fresh { a.pop(); a.push(&own); }
    if f.fresh && std::fs::symlink_metadata(root.join(&f.path)).is_ok_and(|m| m.len() > MOST as u64) { return Diff { hunks: vec![], note: Some("文件太大，没有显示") }; }
    match git(root, true, &a, None) { Ok(o) => parse(&String::from_utf8_lossy(&o[..o.len().min(MOST)])), Err(_) => Diff { hunks: vec![], note: Some("读不出改动") } }
}
pub fn parse(s: &str) -> Diff {
    let mut d = Diff::default();
    let (mut a, mut b, mut n) = (0, 0, 0);
    let (mut left, mut right) = (0u32, 0u32);
    for l in s.split('\n') {
        // How much of it is still to come tells what a line that looks like a header is.
        if left == 0 && right == 0 {
            if let Some(h) = l.strip_prefix("@@ -") {
                let mut c = h.splitn(2, " @@");
                let (Some(r), about) = (c.next(), c.next().unwrap_or_default()) else { continue };
                let one = |s: &str| { let mut p = s.split(','); (p.next().and_then(|v| v.parse().ok()).unwrap_or(0u32), p.next().map_or(1, |v| v.parse().unwrap_or(0u32))) };
                let Some((x, y)) = r.split_once(" +") else { continue };
                ((a, left), (b, right)) = (one(x), one(y));
                d.hunks.push(Hunk { at: b.max(1), old: a.max(1), about: about.trim().into(), lines: vec![] });
            } else if l.starts_with("Binary files ") || l.starts_with("GIT binary patch") { d.note = Some("不是文本文件"); }
            else if l.starts_with("@@@ ") { d.note = Some("两边都改过，先解决冲突"); return d; }
            continue;
        }
        let Some(h) = d.hunks.last_mut() else { continue };
        n += 1;
        if n > LINES { d.note = Some("后面还有，没有全部显示"); break; }
        let (sign, text) = match l.chars().next() { Some(c @ ('+' | '-' | ' ')) => (c, &l[1..]), Some('\\') => { n -= 1; continue } _ => (' ', l) };
        let at = if sign == '-' { a } else { b };
        if sign != '+' { a += 1; left = left.saturating_sub(1); }
        if sign != '-' { b += 1; right = right.saturating_sub(1); }
        h.lines.push((sign, at, text.strip_suffix('\r').unwrap_or(text).chars().take(2000).collect::<String>().replace('\t', "    ").chars().filter(|c| !c.is_control()).collect()));
    }
    d
}

fn paths(v: &[File]) -> Vec<u8> { v.iter().flat_map(|f| f.was.iter().chain([&f.path])).flat_map(|p| p.bytes().chain([0])).collect() }
fn run(root: &Path, r: &Repo, op: &Op) -> Result<String, String> {
    let act = |a: &[&str], i: Option<&[u8]>| git(root, false, a, i);
    const LIST: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];
    match op {
        Op::Commit { files, text, all } => {
            // Only these, whatever else is prepared: that stays as it is. Git has to know the new ones before.
            let new: Vec<File> = files.iter().filter(|f| f.fresh).cloned().collect();
            let msg = tmp(text.trim())?;
            let file = format!("--file={}", msg.0.display());
            if r.merges || r.unborn {
                if r.merges && !all { return Err("正在合并，要一起提交所有文件".into()); }
                act(&["add", "--all", LIST[0], LIST[1]], Some(&paths(files)))?;
                if r.unborn && !all { let rest: Vec<String> = say(&git(root, true, &["diff", "--cached", "--name-only", "-z"], None)?).split('\0').filter(|p| !p.is_empty() && !files.iter().any(|f| f.path == *p)).map(Into::into).collect(); if !rest.is_empty() { return Err("还有其他文件已经暂存，第一次提交请全部勾选".into()); } }
                act(&["commit", &file, "--cleanup=whitespace"], None)?;
            } else {
                if !new.is_empty() { act(&["add", "--intent-to-add", LIST[0], LIST[1]], Some(&paths(&new)))?; }
                let done = act(&["commit", "--only", &file, "--cleanup=whitespace", LIST[0], LIST[1]], Some(&paths(files)));
                // They're unknown again if nothing came of it.
                if done.is_err() && !new.is_empty() { act(&["reset", "--quiet", LIST[0], LIST[1]], Some(&paths(&new))).ok(); }
                done?;
            }
            Ok(format!("已提交 {} 个文件", files.len()))
        }
        Op::Push => {
            let Some((_, to, new)) = r.pushes() else { return Err("没有可以推送的提交".into()) };
            // Exactly where it says, whatever is set, and never with force.
            if new { act(&["push", "--set-upstream", to.split_once('/').map_or("origin", |t| t.0), &format!("refs/heads/{0}:refs/heads/{0}", r.branch)], None)?; } else { act(&["-c", "push.default=upstream", "push"], None)?; }
            Ok(format!("已推送到 {to}"))
        }
        Op::Switch(b) => {
            switch(root, b, &["switch", if r.branches.contains(b) { "--no-guess" } else { "--track" }, b])?;
            Ok(format!("已切换到 {}", if r.branches.contains(b) { b.as_str() } else { b.split_once('/').map_or(b.as_str(), |b| b.1) }))
        }
        Op::Branch(b) => { act(&["check-ref-format", "--branch", b], None).map_err(|_| "分支不能叫这个名字".to_owned())?; switch(root, b, &["switch", "--create", b])?; Ok(format!("已新建分支 {b}")) }
        Op::Drop(f) => {
            // What git never had can still be got back from the bin.
            let bin = |p: &str| { if cfg!(test) { return std::fs::remove_file(root.join(p)).map_err(|e| e.to_string()); } let mut c = Command::new("gio"); c.arg("trash").arg("--").arg(root.join(p)); done(c, None).map(|_| ()) };
            if f.fresh { bin(&f.path)?; return Ok("已移到回收站".into()); }
            if f.how == How::New || r.unborn { if root.join(&f.path).exists() { bin(&f.path)?; } act(&["rm", "--cached", "--quiet", "--ignore-unmatch", "--", &f.path], None)?; return Ok("已移到回收站".into()); }
            if let Some(w) = &f.was { act(&["restore", "--source=HEAD", "--staged", "--worktree", "--", w], None)?; act(&["rm", "--cached", "--quiet", "--ignore-unmatch", "--", &f.path], None)?; if root.join(&f.path).exists() { bin(&f.path)?; } }
            else { act(&["restore", "--source=HEAD", "--staged", "--worktree", "--", &f.path], None)?; }
            Ok("已放弃改动".into())
        }
        Op::Init => { act(&["init", "--quiet"], None)?; Ok("已建立 git 仓库".into()) }
        Op::Words { files, agent, model } => {
            let mut d = String::new();
            let last: Vec<&str> = r.log.iter().take(8).map(|c| c.title.as_str()).collect();
            for f in files {
                d += &format!("\n### {} {}\n", f.how.letter(), f.path);
                for h in diff(root, f, None, r.unborn).hunks { d += &format!("@@ {} {}\n", h.at, h.about); for (c, _, l) in h.lines { d.push(c); d += &l; d.push('\n'); } if d.len() > ENOUGH { break; } }
                if d.len() > ENOUGH { let mut n = ENOUGH; while !d.is_char_boundary(n) { n -= 1; } d.truncate(n); d += "\n（后面省略）\n"; break; }
            }
            let ask = format!("为下面的改动写一条 git 提交说明。只输出说明本身，不要引号、代码块和解释。第一行不超过 60 个字；改动多时空一行再列出要点。语言和格式照最近的提交。\n\n最近的提交：\n{}\n\n改动：\n{d}", if last.is_empty() { "（还没有，用中文）".into() } else { last.join("\n") });
            let mut c = Command::new(agent);
            c.current_dir(root).args(["ask", "--bare", "--ephemeral", "--timeout", "90s", "--system-prompt", ""]);
            if !model.is_empty() { c.args(["--model", model]); }
            let o = done(c, Some(ask.as_bytes()))?.0;
            let t = say(&o);
            let t = t.trim().trim_matches('`').trim();
            if t.is_empty() { Err("没有写出提交说明".into()) } else { Ok(t.into()) }
        }
    }
}
/// More of the changes than this isn't given to the AI.
const ENOUGH: usize = 60_000;
/// Something that git reads from a file, as what it's given to read is a list of files. It's gone with this.
struct Tmp(PathBuf);
impl Drop for Tmp { fn drop(&mut self) { std::fs::remove_file(&self.0).ok(); } }
fn tmp(s: &str) -> Result<Tmp, String> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p = d.join(format!("litemiyu-desktop-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let mut f = std::os::unix::fs::OpenOptionsExt::mode(std::fs::OpenOptions::new().write(true).create_new(true), 0o600).open(&p).map_err(|e| e.to_string())?;
    f.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
    Ok(Tmp(p))
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Place(PathBuf);
    impl Drop for Place { fn drop(&mut self) { std::fs::remove_dir_all(&self.0).ok(); } }
    /// A folder of its own, where git knows nothing of the user.
    fn place(name: &str) -> Place {
        let d = std::env::temp_dir().join(format!("lmd-git-{name}-{}", std::process::id()));
        std::fs::remove_dir_all(&d).ok();
        std::fs::create_dir_all(d.join("a")).unwrap();
        Place(d)
    }
    fn sh(d: &Path, c: &str) -> String {
        let o = Command::new("sh").arg("-ec").arg(c).current_dir(d).env("GIT_CONFIG_GLOBAL", "/dev/null").output().unwrap();
        assert!(o.status.success(), "{c}: {}", String::from_utf8_lossy(&o.stderr));
        say(&o.stdout)
    }
    fn begin(d: &Path) { sh(d, "git init -q -b main; git config user.name T; git config user.email t@t; git config commit.gpgsign false; printf '1\\n2\\n3\\n' > a/x; printf 'one\\n' > '一 个.txt'; printf 'k\\n' > keep; git add .; git commit -qm '开始'"); }
    fn at(d: &Path) -> Repo { match find(&d.join("a")) { Found::Repo(r) => *r, f => panic!("{f:?}") } }

    #[test]
    fn finds_what_has_changed() {
        let p = place("find");
        let d = &p.0;
        assert_eq!(find(d), Found::None);
        begin(d);
        assert_eq!((at(d).files.len(), at(d).branch, at(d).log.len(), at(d).pushes()), (0, "main".into(), 1, None));
        sh(d, "printf '1\\n二\\n3\\n4' > a/x; printf 'a\\nb' > '新 文件'; git mv '一 个.txt' '两 个.txt'; rm keep; printf 'x\\0y' > bin; printf 'k' > .env");
        let r = at(d);
        let v: Vec<_> = r.files.iter().map(|f| (f.path.as_str(), f.how, f.fresh, f.lines)).collect();
        assert_eq!(v, [(".env", How::New, true, Some((1, 0))), ("a/x", How::Changed, false, Some((2, 1))), ("bin", How::New, true, None), ("keep", How::Gone, false, Some((0, 1))), ("两 个.txt", How::Moved, false, Some((0, 0))), ("新 文件", How::New, true, Some((2, 0)))]);
        let x = diff(d, &r.files[1], None, false);
        assert_eq!(x.hunks[0].lines, [(' ', 1, "1".into()), ('-', 2, "2".into()), ('+', 2, "二".into()), (' ', 3, "3".into()), ('+', 4, "4".into())]);
        assert_eq!(diff(d, &r.files[2], None, false).note, Some("不是文本文件"));
        assert_eq!(diff(d, &r.files[5], None, false).hunks[0].lines.len(), 2);
        assert!(secret("a/.env") && !secret("a/.env.example") && !secret("b/x.rs"));
    }
    #[test]
    fn commits_only_what_is_chosen() {
        let p = place("commit");
        let d = &p.0;
        begin(d);
        // One is prepared already, and isn't chosen.
        sh(d, "printf '9\\n' > a/x; git add a/x; printf 'n\\n' > new; printf 'o\\n' > '-other'; rm keep");
        let r = at(d);
        let of = |n: &str| r.files.iter().find(|f| f.path == n).unwrap().clone();
        run(d, &r, &Op::Commit { files: vec![of("new"), of("keep"), of("-other")], text: "# 说明\n\n- 一".into(), all: false }).unwrap();
        assert_eq!(sh(d, "git show --format=%B --name-only HEAD"), "# 说明\n\n- 一\n\n\n-other\nkeep\nnew");
        assert_eq!(sh(d, "git status --porcelain"), "M  a/x");
        // Nothing stays behind of what can't be committed.
        sh(d, "printf '#!/bin/sh\\necho 不行 >&2; exit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit; echo z > z");
        let r = at(d);
        let e = run(d, &r, &Op::Commit { files: vec![r.files.iter().find(|f| f.path == "z").unwrap().clone()], text: "x".into(), all: false });
        assert_eq!((e, sh(d, "git status --porcelain")), (Err("不行".into()), "M  a/x\n?? z".into()));
    }
    #[test]
    fn begins_drops_switches_and_pushes() {
        let p = place("rest");
        let d = &p.0;
        run(d, &Repo::default(), &Op::Init).unwrap();
        sh(d, "git symbolic-ref HEAD refs/heads/main; git config user.name T; git config user.email t@t; echo a > f; echo b > g");
        let r = at(d);
        assert!(r.unborn && r.files.len() == 2);
        run(d, &r, &Op::Commit { files: r.files.clone(), text: "一".into(), all: true }).unwrap();
        sh(d, "echo c >> f; git mv g h");
        let r = at(d);
        for f in &r.files { if f.how != How::New { run(d, &r, &Op::Drop(f.clone())).unwrap(); } }
        assert_eq!((sh(d, "cat f g"), at(d).files.len()), ("a\nb".into(), 0));
        assert_eq!(at(d).pushes(), None);
        sh(d, "git init -q --bare -b main far.git; echo far.git > .git/info/exclude; git remote add origin ./far.git");
        assert_eq!(at(d).pushes(), Some((1, "origin/main".into(), true)));
        run(d, &at(d), &Op::Push).unwrap();
        assert_eq!((at(d).pushes(), at(d).upstream), (None, Some("origin/main".into())));
        run(d, &at(d), &Op::Branch("功能/一".into())).unwrap();
        assert!(run(d, &at(d), &Op::Branch("a..b".into())).is_err() && run(d, &at(d), &Op::Branch("--orphan".into())).is_err());
        sh(d, "echo 2 >> f; git commit -qam 二");
        assert_eq!((at(d).branch, at(d).log[0].here, at(d).log[1].here, at(d).pushes()), ("功能/一".into(), true, false, Some((1, "origin/功能/一".into(), true))));
        run(d, &at(d), &Op::Switch("main".into())).unwrap();
        assert_eq!((at(d).branch, at(d).branches.len()), ("main".into(), 2));
        let v = inside(d, &sh(d, "git rev-parse 功能/一")).unwrap();
        assert_eq!((v.len(), v[0].path.as_str(), v[0].how, v[0].lines), (1, "f", How::Changed, Some((1, 0))));
        // What isn't committed comes along, unless the other branch has changed that too: then nothing happens at all.
        sh(d, "echo new > n; echo 3 >> h2; git add h2");
        assert_eq!(run(d, &at(d), &Op::Switch("功能/一".into())).unwrap(), "已切换到 功能/一");
        assert_eq!((sh(d, "cat n h2"), at(d).files.len()), ("new\n3".into(), 2));
        sh(d, "echo mine >> f");
        assert_eq!(run(d, &at(d), &Op::Switch("main".into())).unwrap_err(), "没有切换：f 的改动还没提交，和 main 里的有冲突");
        assert_eq!((at(d).branch, sh(d, "tail -n 1 f; git stash list")), ("功能/一".into(), "mine".into()));
        sh(d, "git restore f; git rm -qf h2; rm n");
        run(d, &at(d), &Op::Switch("main".into())).unwrap();
        sh(d, "git worktree add -q ../$(basename $PWD)-w 功能/一");
        assert!(run(d, &at(d), &Op::Switch("功能/一".into())).unwrap_err().starts_with("没有切换：功能/一 已经在另一个目录里打开了，在 /"));
        assert!(run(d, &at(d), &Op::Branch("功能/一".into())).unwrap_err().starts_with("没有新建"));
        sh(d, "git worktree remove --force ../$(basename $PWD)-w");
        // Someone else was faster: nothing is overwritten.
        sh(d, "git clone -q far.git other; cd other; git config user.name O; git config user.email o@o; echo o > o; git add o; git commit -qm o; git push -q; cd ..; echo other >> .git/info/exclude; echo m >> f; git commit -qam m");
        assert!(run(d, &at(d), &Op::Push).is_err());
    }
    #[test]
    fn lines_that_look_like_headers_are_lines() {
        let d = parse("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@ fn a()\n--- b\n+++ c\n x\n@@ -9 +9,0 @@\n-y\n\\ No newline at end of file\n");
        assert_eq!((d.hunks.len(), d.hunks[0].about.as_str(), &d.hunks[0].lines[..]), (2, "fn a()", &[('-', 1, "-- b".into()), ('+', 1, "++ c".into()), (' ', 2, "x".into())][..]));
        assert_eq!((d.hunks[1].at, &d.hunks[1].lines[..]), (9, &[('-', 9, "y".to_owned())][..]));
    }
}
