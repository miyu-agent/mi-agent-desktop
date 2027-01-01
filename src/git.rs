//! What git says about a folder, and what the user has it do. It's all done by the program `git`, somewhere else than where the window is drawn.

use std::borrow::Cow;
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::ffi::OsString;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStringExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::rc::Rc;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use qingqi::window::Waker;

use crate::sides::One;
use crate::talk::clean;
use crate::words::{tr, tr_as, zh};

/// More of a file than this isn't read, and more lines than this aren't shown.
const MOST: usize = 2 << 20;
const LINES: usize = 6000;
/// So many commits are in the list to begin with, and so many more come at a time.
const COMMITS: usize = 200;
const STEP: usize = 300;
/// Lines are counted in so much of what git doesn't know, all files together.
const ROOM: u64 = 64 << 20;
/// More of a message than this isn't kept, nor of its title, and more commits than that aren't counted.
const BODY: usize = 8 << 10;
const TITLE: usize = 1 << 10;
const COUNT: &str = "-n1000";
/// It's found out for so many commits at a time how much they changed.
const SUMS: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum How { Changed, New, Gone, Moved, /** Both sides have changed it. */ Torn }
impl How { /** In a word, on a mark beside the name. */ pub fn word(self) -> &'static str { tr_as(match self { How::Changed => zh!("修改"), How::New => zh!("新建"), How::Gone => zh!("删除"), How::Moved => zh!("改名"), How::Torn => zh!("冲突") }, "file") }
    pub fn letter(self) -> &'static str { match self { How::Changed => "M", How::New => "A", How::Gone => "D", How::Moved => "R", How::Torn => "U" } }
    pub fn of(l: &str) -> Option<How> { [How::Changed, How::New, How::Gone, How::Moved, How::Torn].into_iter().find(|h| h.letter() == l) } }
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct File { pub path: String, /** What it was called. */ pub was: Option<String>, pub how: How, /** Git doesn't know it yet. */ pub fresh: bool, /** Lines that are new and gone, if it has lines. */ pub lines: Option<(u32, u32)>, /** Stands for exactly what was seen of what isn't committed: it's another one once anything of that has changed. */ pub mark: u64 }
impl File {
    pub fn at(&self, root: &Path) -> PathBuf { root.join(os(&self.path)) }
    /// It's a repository of its own, which this one doesn't know.
    pub fn is_nested(&self) -> bool { self.fresh && self.path.ends_with('/') }
}
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum RefKind { /** The branch that's checked out, or `HEAD` if none is. */ Now, Branch, /** What a remote had when it was last asked. */ Far, Tag }
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Ref { pub kind: RefKind, pub name: String }
/// Changes that were put aside.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Stash { pub id: String, /** What the user has said of it. */ pub said: String, /** The branch it was on. */ pub on: String, pub at: i64 }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Commit { pub id: String, pub title: String, /** The message after the title, or the beginning of it. */ pub body: String, pub who: String, pub mail: String, pub at: i64, /** No remote has it yet, as far as is known. */ pub here: bool, pub parents: Vec<String>, /** What points to it, in the order of the kinds. */ pub refs: Vec<Ref> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Repo { pub root: PathBuf, /** What git says of where this is, and where it keeps what it knows. It's what tells it from others. */ pub place: Vec<u8>, /** Empty when none is checked out. */ pub branch: String, /** The commit that's checked out, or empty. */ pub head: String, /** Nothing was committed yet. */ pub unborn: bool, /** The branch at a remote that this one follows, if it's there. */ pub upstream: Option<String>, /** So many commits aren't in that one, or at no remote if none is followed: 1000 stands for more then. */ pub ahead: u32, pub behind: u32,
    /** What a commit would take: how what's prepared differs from the last commit. */ pub staged: Vec<File>, /** How the files themselves differ from what's prepared, and those git doesn't know. */ pub files: Vec<File>, /** So many of those were changed by both sides, and it isn't settled yet. */ pub torn: usize, /** What was put aside, the last one first. */ pub stashes: Vec<Stash>, /** A pull does the commits here again after those that come, rather than merge. */ pub rebases: bool, /** A pull only takes what comes if there's nothing new here. */ pub only: bool,
    /** A child is always before its parents. */ pub log: Vec<Commit>, /** There are more commits than those. */ pub more: bool, pub remotes: Vec<String>, /** Local ones, those used last before the others, and then those at a remote. */ pub branches: Vec<String>, pub far: Vec<String>, /** What git is in the middle of, in a word for people. */ pub midst: Option<&'static str>,
    /** Where the branch is pushed to, and so many commits would be. */ pub goal: Option<Goal>, pub sends: u32, /** The branch it follows, if that's called something else: it's only pushed there if someone says so. */ pub other: Option<Goal>, /** Files that are repositories of their own, as this one has them. */ pub subs: Vec<String> }
/// Where a branch is pushed to. What the user says yes to is exactly this.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Goal { pub branch: String, /** The commit it was at. */ pub head: String, pub remote: String, /** What it's called there. */ pub name: String, /** Where the remote is. */ url: String, /** What's known of it here. None if it's new there. */ at: Option<String>, /** The branch follows it from then on. */ follow: bool, /** It isn't where the branch belongs. */ pub astray: bool }
impl Goal { pub fn said(&self) -> String { format!("{}/{}", self.remote, self.name) } pub fn is_new(&self) -> bool { self.at.is_none() }
    /// It's the same place, whatever was committed since.
    fn is(&self, o: &Goal) -> bool { (&self.branch, &self.remote, &self.name, &self.url) == (&o.branch, &o.remote, &o.name, &o.url) } }
#[cfg(test)]
pub fn goal(branch: &str, remote: &str, name: &str, new: bool) -> Goal { Goal { branch: branch.into(), remote: remote.into(), name: name.into(), at: (!new).then(|| "@{upstream}".into()), ..Goal::default() } }
impl Repo {
    /// So many commits would be pushed, and where to.
    pub fn pushes(&self) -> Option<(u32, &Goal)> { let g = self.goal.as_ref()?; (g.is_new() || self.sends > 0).then_some((self.sends, g)) }
    /// Why nothing can be pushed.
    pub fn stuck(&self) -> &'static str { if self.branch.is_empty() { tr("推送失败：当前不在分支上") } else if self.unborn { tr("推送失败：尚无提交") } else if self.goal.is_none() && !self.remotes.is_empty() { tr("推送失败：Git 设置的推送目标不是分支，请在终端中推送") } else if self.goal.is_none() { tr("推送失败：未添加远程仓库") } else { tr("无可推送的提交") } }
}
#[derive(Clone, PartialEq, Debug)]
pub enum Found { /** There's no repository. */ None, Repo(Arc<Repo>), Bad(String) }
/// Where something is to be done, with what was known of it when the user said so, or was asked.
#[derive(Clone, PartialEq, Debug)]
pub struct Site { /** The folder that was looked at. */ pub dir: PathBuf, /** None if there was no repository. */ pub seen: Option<Arc<Repo>> }

/// Something whose changes can be shown: a file in a commit, as it's prepared for one, or as it is.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Of { pub commit: Option<String>, /** What's prepared, if it's in no commit, and what was put aside, if it's in one. */ pub staged: bool, pub path: String }
#[derive(Clone, PartialEq, Debug)]
pub struct Hunk { /** The line it begins at, and which one that was before. */ pub at: u32, pub old: u32, /** What it's in, like the name of a function. */ pub about: String, /** `+`, `-` or a space, the number of the line, and the line. */ pub lines: Vec<(char, u32, String)> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Diff { pub hunks: Vec<Hunk>, /** Why there's nothing to show, or not all of it. */ pub note: Option<&'static str> }

/// What comes after a commit.
#[derive(Clone, PartialEq, Debug)]
pub enum Then { Nothing, Push(Goal), Sync(Goal) }
/// What the user wants done. Nothing is ever forced, put aside or thrown away for it. Someone else may have been at the repository since they saw it, so it says what they meant.
#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /** Prepares files as they are now. */ Stage(Vec<File>), /** Takes back what was prepared. The files stay as they are. */ Unstage(Vec<File>),
    /** Commits what's prepared. */ Commit { /** Empty to keep the one of the last commit. */ text: String, /** Nothing was prepared: these are before, and it's undone if no commit comes of it. */ all: Option<Vec<File>>, /** What was seen to be prepared. */ seen: Vec<File>, /** This one, which is the last, is replaced. */ amend: Option<String>, /** The branch it's for. */ on: String, then: Then },
    /** From `Repo::files`: new ones go to the bin, others become what's prepared. */ Drop(Vec<File>),
    Push(Goal), /** With the commits here done again after those that come, or merged, or as git is set up. */ Pull(Option<bool>), Fetch, /** Pulls, and pushes there if that went well. */ Sync(Option<Goal>), /** Takes back the last commit, which is this one. What was in it is prepared again. */ Undo(String), /** All that this commit says. */ Message(String),
    Switch(String), Branch(String), /** A new branch that begins at a commit. */ BranchAt(String, String), /** Does this branch's commits again after those of that one. */ Rebase(String), /** Puts everything aside that isn't committed, with a word on it. */ Stash(String), /** Has it back, and takes it off the list then. */ Unstash(String, bool), /** Only takes it off the list. */ Forget(String), Init, /** Has a message written for what's prepared, or for everything if nothing is: the program that asks the AI, and which model. */ Words { agent: String, model: String },
}
impl Op { pub fn said(&self) -> &'static str { match self { Op::Stage(_) => tr("正在暂存"), Op::Unstage(_) => tr("正在取消暂存"), Op::Commit { .. } => tr("正在提交"), Op::Push(_) => tr("正在推送"), Op::Pull(_) => tr("正在拉取"), Op::Fetch => tr("正在获取"), Op::Sync(_) => tr("正在同步"), Op::Undo(_) => tr("正在撤销提交"), Op::Message(_) => tr("正在读取说明"), Op::Switch(_) | Op::Branch(_) | Op::BranchAt(..) => tr("正在切换分支"), Op::Rebase(_) => tr("正在变基"), Op::Stash(_) => tr("正在贮藏"), Op::Unstash(..) => tr("正在应用贮藏"), Op::Forget(_) => tr("正在删除贮藏"), Op::Drop(_) => tr("正在放弃更改"), Op::Init => tr("正在初始化仓库"), Op::Words { .. } => tr("正在生成提交说明") } }
    /// It may have to wait for somebody else, and can be told to stop.
    fn waits(&self) -> bool { matches!(self, Op::Push(_) | Op::Pull(_) | Op::Fetch | Op::Sync(_) | Op::Words { .. } | Op::Commit { then: Then::Push(_) | Then::Sync(_), .. }) }
    /// What's left out when it's told to stop while there's nothing to be waited for.
    fn rest(&self) -> Option<&'static str> { match self { Op::Commit { then: Then::Push(_) | Then::Sync(_), .. } => Some(tr("提交后不再推送")), Op::Sync(Some(_)) => Some(tr("拉取后不再推送")), _ => None } }
    /// It would be bad to leave it half done.
    fn mends(&self) -> bool { !matches!(self, Op::Words { .. } | Op::Message(_) | Op::Fetch) } }

/// Files, and lines that are new and gone.
type Sum = (u32, u32, u32);
enum Came { Found(PathBuf, Found), Inside(String, Result<Vec<File>, String>), Sums(HashMap<String, Sum>), /** In this folder, and whether files or commits are others now. */ Did(PathBuf, bool, Result<Vec<Did>, String>) }

/// The folder that's looked at, and what's known of it.
pub struct Git {
    dir: Option<PathBuf>, pub found: Option<Found>, /** Another one each time that's something else. */ pub age: u32, /** The log is of everything, and not only of the branch that's checked out and the one it follows. */ pub wide: bool, /** So many commits are in it at most. */ pub most: usize,
    /** Commits that are open, and the files in them. */ pub inside: HashMap<String, Option<Rc<Vec<File>>>>,
    /** How much commits changed, as far as it was asked for and is known. */ pub sums: HashMap<String, Sum>, /** It's asked now for these, and then for those. */ asks: Vec<String>, wants: Vec<String>, /** Nothing can be found out about them. */ dark: HashSet<String>,
    pub busy: Option<&'static str>, /** That can be told to stop. */ pub waits: bool, /** That shouldn't be left half done. */ pub mends: bool, rest: Option<&'static str>, stop: Stop, /** Since when it's looked at, and how long that took last. */ looks: Option<Instant>, pub took: Duration, again: bool, /** Lines in files that git doesn't know. */ known: Known, to: mpsc::Sender<Came>, from: mpsc::Receiver<Came>, waker: Option<Waker>,
}
/// What came of something.
#[derive(Clone, PartialEq, Debug)]
pub enum Did { Said(String), /** It went wrong. */ Bad(String), /** This is the message, as the AI has it. */ Words(String), /** This was the message of a commit that isn't there any more. */ Back(String), /** This commit says that. */ Says(String, String), /** With this message, which is empty if it was kept. */ Committed(String), /** Files here are others now. */ Moved }

impl Git {
    pub fn new(waker: Option<Waker>) -> Git { let (to, from) = mpsc::channel(); Git { dir: None, found: None, age: 0, wide: false, most: COMMITS, inside: HashMap::new(), sums: HashMap::new(), asks: vec![], wants: vec![], dark: HashSet::new(), busy: None, waits: false, mends: false, rest: None, stop: Stop::default(), looks: None, took: Duration::ZERO, again: false, known: Known::default(), to, from, waker } }
    fn aside(&self, f: impl FnOnce() -> Came + Send + 'static) {
        let Some(w) = self.waker.clone() else { return };
        let t = self.to.clone();
        std::thread::spawn(move || { t.send(f()).ok(); w.wake(); });
    }
    /// The first line of what a commit says.
    pub fn title(r: &Repo, id: &str) -> String { r.log.iter().find(|c| c.id == id).map_or(String::new(), |c| c.title.clone()) }
    pub fn repo(&self) -> Option<&Repo> { match &self.found { Some(Found::Repo(r)) => Some(r), _ => None } }
    /// Looks at this folder, and once more if it's looked at already, as something may have changed since it began.
    pub fn look(&mut self, dir: &str) {
        let dir = PathBuf::from(dir);
        if self.dir.as_ref() != Some(&dir) { (self.found, self.dir) = (None, Some(dir.clone())); self.age += 1; self.forget(); }
        if self.looks.is_some() { self.again = true; return; }
        self.looks = Some(Instant::now());
        let (wide, most, known) = (self.wide, self.most, self.known.clone());
        self.aside(move || { let f = find(&dir, wide, most, &known); Came::Found(dir, f) });
    }
    /// Looks at the same folder again.
    pub fn anew(&mut self) { if let Some(d) = self.dir.clone() { self.look(&d.to_string_lossy()); } }
    /// The log is of everything from now on, or only of what's checked out.
    pub fn widen(&mut self, wide: bool) { if self.wide != wide { (self.wide, self.most) = (wide, COMMITS); self.anew(); } }
    /// Has more commits read, if there are more.
    pub fn more(&mut self) { if self.repo().is_some_and(|r| r.more && r.log.len() >= self.most) { self.most += STEP; self.anew(); } }
    fn forget(&mut self) { self.most = COMMITS; self.inside.clear(); self.sums.clear(); self.wants.clear(); self.dark.clear(); }
    /// Nothing of it is wanted any more.
    pub fn rest(&mut self) { (self.dir, self.found, self.known) = (None, None, Known::default()); self.age += 1; self.forget(); }
    /// The file that this is about.
    pub fn file(&self, of: &Of) -> Option<&File> {
        let one = |v: &'_ [File]| v.iter().position(|f| f.path == of.path);
        if let Some(c) = &of.commit { let v = self.inside.get(c)?.as_ref()?; return one(v).map(|i| &v[i]); }
        let r = self.repo()?;
        if of.staged { return one(&r.staged).map(|i| &r.staged[i]); }
        one(&r.files).map(|i| &r.files[i])
    }
    /// Shows what's in a commit, or hides that.
    pub fn unfold(&mut self, id: &str) {
        if self.inside.remove(id).is_some() { return; }
        let Some(root) = self.repo().map(|r| r.root.clone()) else { return };
        self.inside.insert(id.into(), None);
        let id = id.to_owned();
        self.aside(move || { let r = inside(&root, &id); Came::Inside(id, r) });
    }
    /// Has it found out how much these commits changed, if it isn't known: they come into `sums`. Only those it was asked for last are waited for, so it can be called with what's in sight.
    pub fn sum(&mut self, ids: &[&str]) {
        self.wants = ids.iter().filter(|i| !self.sums.contains_key(**i) && !self.dark.contains(**i) && !self.asks.iter().any(|a| a == *i)).map(|i| (*i).to_owned()).collect();
        self.count();
    }
    fn count(&mut self) {
        if !self.asks.is_empty() || self.wants.is_empty() { return; }
        let Some(root) = self.repo().map(|r| r.root.clone()) else { return };
        self.asks = self.wants.drain(..self.wants.len().min(SUMS)).collect();
        let v = self.asks.clone();
        self.aside(move || Came::Sums(sums(&root, &v)));
    }
    /// Those of the new files whose name looks like they hold a secret.
    pub fn risky(files: &[File]) -> Vec<String> { files.iter().filter(|f| matches!(f.how, How::New | How::Moved) && hushed(f)).map(|f| shown(&f.path).into_owned()).collect() }
    /// The same of those that git knows already and that have changed. Code is only about secrets.
    pub fn touchy(files: &[File]) -> Vec<String> { files.iter().filter(|f| f.how == How::Changed && secret(&f.path) && !is_code(&f.path)).map(|f| shown(&f.path).into_owned()).collect() }
    /// What's known now of where this is, for something that's to be done there. None while that isn't known.
    pub fn site(&self) -> Option<Site> { Some(Site { dir: self.dir.clone()?, seen: match self.found.as_ref()? { Found::None => None, Found::Repo(r) => Some(r.clone()), Found::Bad(_) => return None } }) }
    /// Has something done there, wherever this looks by now. If something else still is, it isn't, and this is what that is.
    pub fn act(&mut self, at: Site, op: Op) -> Result<(), &'static str> {
        if let Some(b) = self.busy { return Err(b); }
        (self.busy, self.waits, self.mends, self.rest, self.stop) = (Some(op.said()), op.waits(), op.mends(), op.rest(), Stop::default());
        let stop = self.stop.clone();
        self.aside(move || {
            let r = at.seen.unwrap_or_default();
            let d = run(if r.root.as_os_str().is_empty() { &at.dir } else { &r.root }, &r, &op, &stop);
            Came::Did(at.dir, !matches!(op, Op::Words { .. } | Op::Message(_)), d)
        });
        Ok(())
    }
    /// Has what's done now stop, if it only waits for somebody else. If it can't just now, this is what to say about that.
    pub fn cancel(&self) -> Option<&'static str> { let now = tr("当前步骤无法取消，即将完成"); if !self.waits { Some(now) } else if self.stop.ask() { None } else { Some(self.rest.unwrap_or(now)) } }
    /// Takes in what has come. True if there's something new to see. What came of something is with the folder it was done in, as another one may be looked at by now.
    pub fn take(&mut self) -> (bool, Vec<(PathBuf, Did)>) {
        let (mut any, mut did) = (false, vec![]);
        while let Ok(c) = self.from.try_recv() {
            match c {
                Came::Found(d, f) => {
                    if let Some(t) = self.looks.take() { self.took = t.elapsed(); }
                    if std::mem::take(&mut self.again) || self.dir.as_ref() != Some(&d) { self.anew(); }
                    if self.dir.as_ref() != Some(&d) || self.found.as_ref() == Some(&f) { continue; }
                    self.found = Some(f);
                    self.age += 1;
                    any = true;
                }
                Came::Inside(id, Ok(v)) => if let Some(i) = self.inside.get_mut(&id) { *i = Some(Rc::new(v)); any = true; },
                Came::Inside(id, Err(e)) => { self.inside.remove(&id); did.push((self.dir.clone().unwrap_or_default(), Did::Bad(e))); }
                Came::Sums(v) => {
                    // They may be of the folder before this one, where they hurt nobody.
                    for id in std::mem::take(&mut self.asks) { if !v.contains_key(&id) { self.dark.insert(id); } }
                    any |= !v.is_empty();
                    self.sums.extend(v);
                    self.count();
                }
                Came::Did(d, looks, r) => {
                    (self.busy, self.waits, self.mends) = (None, false, false);
                    any = true;
                    did.extend(r.unwrap_or_else(|e| vec![Did::Bad(e)]).into_iter().map(|r| (d.clone(), r)));
                    if looks { self.anew(); }
                }
            }
        }
        (any, did)
    }
}
/// It may hold a key or a password, going by its name.
fn secret(path: &str) -> bool {
    let p = path.to_lowercase();
    let n = p.rsplit('/').next().unwrap_or_default();
    const NAMES: [&str; 14] = [".env", ".envrc", ".npmrc", ".netrc", "_netrc", ".pypirc", ".pgpass", ".my.cnf", ".htpasswd", ".dockercfg", "token", "token.txt", "passwords.txt", "password.txt"];
    const ENDS: [&str; 13] = [".pem", ".key", ".p8", ".p12", ".pfx", ".pkcs12", ".jks", ".keystore", ".ppk", ".kdbx", ".kdb", ".env", ".agekey"];
    // The other half of a key is for everyone.
    if n.ends_with(".pub") { return false; }
    NAMES.contains(&n) || ENDS.iter().any(|e| n.ends_with(e)) || ["id_rsa", "id_ed25519", "id_ecdsa", "id_dsa"].iter().any(|e| n.starts_with(e)) || p.ends_with(".docker/config.json") || p.ends_with(".kube/config")
        || n.starts_with(".env.") && !["example", "sample", "template"].iter().any(|e| n.ends_with(e)) || n.contains("secret") || n.contains("credential")
}
/// Also one that was called so before: what's in it is the same.
fn hushed(f: &File) -> bool { secret(&f.path) || f.was.as_deref().is_some_and(secret) }
fn is_code(path: &str) -> bool { path.rsplit_once('.').is_some_and(|(_, e)| ["rs", "c", "h", "cc", "cpp", "hpp", "go", "py", "js", "jsx", "mjs", "ts", "tsx", "vue", "svelte", "java", "kt", "swift", "rb", "php", "cs", "lua", "zig", "sh", "html", "css", "md", "svg", "png"].contains(&e)) }

/// Bytes that aren't text stand as these in the name of a file, so that it still leads there. Those that are in one by themselves are taken apart as well.
const ODD: std::ops::RangeInclusive<char> = '\u{10ff80}'..='\u{10ffff}';
fn named(v: &[u8]) -> String {
    let odd = |b: &u8| char::from_u32(0x10ff00 + *b as u32).unwrap_or('\u{fffd}');
    if let Ok(s) = std::str::from_utf8(v) && !s.contains(|c| ODD.contains(&c)) { return s.to_owned(); }
    let mut out = String::with_capacity(v.len() + 16);
    for c in v.utf8_chunks() {
        for c in c.valid().chars() { if ODD.contains(&c) { out.extend(c.encode_utf8(&mut [0; 4]).as_bytes().iter().map(odd)); } else { out.push(c); } }
        out.extend(c.invalid().iter().map(odd));
    }
    out
}
/// The name as git and the disk have it.
pub fn real(s: &str) -> Cow<'_, [u8]> {
    if !s.contains(|c| ODD.contains(&c)) { return Cow::Borrowed(s.as_bytes()); }
    let mut out = vec![];
    for c in s.chars() { if ODD.contains(&c) { out.push((c as u32 & 0xff) as u8); } else { out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes()); } }
    Cow::Owned(out)
}
pub fn os(s: &str) -> OsString { OsString::from_vec(real(s).into_owned()) }
/// The name for people.
pub fn shown(s: &str) -> Cow<'_, str> { if s.contains(|c| ODD.contains(&c)) { Cow::Owned(s.chars().map(|c| if ODD.contains(&c) { '\u{fffd}' } else { c }).collect()) } else { Cow::Borrowed(s) } }
/// Not more bytes of it than this.
fn cut(mut s: String, most: usize) -> String { if s.len() > most { let mut n = most; while !s.is_char_boundary(n) { n -= 1; } s.truncate(n); } s }

/// How some files differ on the side that's meant, as a text for the right. If that's in a commit, it's against the one before.
pub fn told(root: &Path, v: &[File], of: &Of, named: bool) -> String {
    let (was, is) = match &of.commit { Some(c) => (format!("{c}^:"), Some(format!("{c}:"))), None if of.staged => ("HEAD:".into(), Some(":".into())), None => (":".to_owned(), None) };
    let v: Vec<One> = v.iter().map(|f| One::of(f, if f.how == How::Torn { "HEAD:" } else { &was }, is.as_deref())).collect();
    crate::sides::told(&v, &[], root, &|a, i| git(root, true, a, i), &|o| diff(root, &o.file, &Of { path: o.file.path.clone(), ..of.clone() }), named)
}
/// All that isn't committed.
pub fn all(r: &Repo) -> String {
    let parts = [(tr("已暂存"), true, &r.staged), (tr("未暂存"), false, &r.files)];
    let many = parts.iter().filter(|p| !p.2.is_empty()).count() > 1;
    parts.iter().filter(|p| !p.2.is_empty()).map(|(name, staged, v)| format!("{}{}", if many { format!("## {name}\n\n") } else { String::new() }, told(&r.root, v, &Of { staged: *staged, ..Of::default() }, true))).collect()
}
/// What git writes, or what it says is wrong. `looks` is for what changes nothing: it takes no locks then, so that nobody else has to wait, and none of the programs are run that the repository names for its files.
/// Nor does it get what's missing where a repository was only cloned in part: that would take the programs it names for its remotes, and nobody knows how long.
pub fn git(root: &Path, looks: bool, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> { done(ask(root, looks, args), input).map(|o| o.0) }
/// Git would take these from whoever has started this program, and go elsewhere or read paths in another way.
const OWN: [&str; 14] = ["GIT_DIR", "GIT_COMMON_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_ALTERNATE_OBJECT_DIRECTORIES", "GIT_SHALLOW_FILE", "GIT_NAMESPACE", "GIT_PREFIX", "GIT_LITERAL_PATHSPECS", "GIT_GLOB_PATHSPECS", "GIT_NOGLOB_PATHSPECS", "GIT_ICASE_PATHSPECS", "GIT_NO_LAZY_FETCH"];
pub fn alone(c: &mut Command) { for v in OWN { c.env_remove(v); } }
fn begun(root: &Path) -> Command {
    let mut c = Command::new("git");
    alone(&mut c);
    // A test knows nothing of the user.
    if cfg!(test) { c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null"); }
    c.arg("-C").arg(root);
    c
}
fn ask(root: &Path, looks: bool, args: &[&str]) -> Command {
    let mut c = begun(root);
    c.args(["-c", "core.quotepath=off", "-c", "color.ui=false"]);
    // Paths are only paths. What isn't only a look may run the user's hooks, which get all of this too and may well mean a pattern: `exact` is for that.
    if looks { c.args(["-c", "core.fsmonitor=false", "-c", "status.renames=true", "-c", "log.showRoot=true", "-c", "diff.submodule=short"]).env("GIT_OPTIONAL_LOCKS", "0").env("GIT_NO_LAZY_FETCH", "1").env("GIT_LITERAL_PATHSPECS", "1"); }
    let (first, rest) = args.split_at(args.len().min(1));
    c.args(first);
    // Only these read the files themselves. What isn't committed in a repository inside of this one is that one's own, and git would run its filters to find it.
    if looks && matches!(first, ["status" | "diff"]) {
        if !rest.contains(&"--cached") { still(&mut c, root); }
        if !rest.contains(&"--no-index") { c.arg("--ignore-submodules=dirty"); }
    }
    c.args(rest.iter().map(|a| os(a))).env("GIT_TERMINAL_PROMPT", "0").env("GIT_PAGER", "cat").env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true");
    c
}
/// What the user has set, as text.
fn config(root: &Path, k: &str) -> Option<String> { git(root, true, &["config", "--get", k], None).ok().map(|o| say(&o)).filter(|v| !v.is_empty()) }
fn is_on(v: &str) -> bool { !["false", "no", "off", "0"].contains(&&*v.to_lowercase()) }
/// It was cloned without everything that's in it, so that some of that may only be at the remote.
fn is_part(root: &Path) -> bool { git(root, true, &["config", "--get-regexp", r"^remote\..*\.(promisor|partialclonefilter)$"], None).is_ok() }
/// Has this git run none of the filters that are named in the repository's own settings. Those the user has for all repositories are theirs, and still are run.
/// A file with such a filter is taken for changed if git can't tell by its time and size that it isn't.
pub fn still(c: &mut Command, root: &Path) {
    let mut q = begun(root);
    q.args(["config", "--show-scope", "-z", "--name-only", "--get-regexp", "^filter\\."]);
    let Ok((o, _)) = whole(q, None) else { return };
    let v: Vec<&[u8]> = o.split(|b| *b == 0).collect();
    let names: HashSet<&[u8]> = v.chunks_exact(2).filter(|p| matches!(p[0], b"local" | b"worktree")).filter_map(|p| { let n = p[1].strip_prefix(b"filter.")?; Some(&n[..n.iter().rposition(|b| *b == b'.')?]) }).collect();
    if names.is_empty() { return; }
    let mut n: usize = std::env::var("GIT_CONFIG_COUNT").ok().and_then(|n| n.parse().ok()).unwrap_or(0);
    for f in names { for (k, v) in [("clean", ""), ("smudge", ""), ("process", ""), ("required", "false")] {
        c.env(format!("GIT_CONFIG_KEY_{n}"), OsString::from_vec([b"filter.", f, b".", k.as_bytes()].concat())).env(format!("GIT_CONFIG_VALUE_{n}"), v);
        n += 1;
    } }
    c.env("GIT_CONFIG_COUNT", n.to_string());
}
/// In the one language that what it says is understood in.
fn plain(root: &Path, args: &[&str]) -> Command { let mut c = ask(root, false, args); c.env("LC_ALL", "C.UTF-8").env("LANGUAGE", "C"); c }
/// If it fails, everything it said comes.
fn plainly(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> { whole(plain(root, args), None).map(|o| o.0) }
/// The same for what asks a remote, and can be told to stop.
fn afar(root: &Path, args: &[&str], stop: &Stop) -> Result<Vec<u8>, String> { watched(plain(root, args), None, Some(stop)).map(|o| o.0) }
/// What's done now is told to stop with this.
#[derive(Clone, Default)]
pub struct Stop(Arc<Mutex<Halt>>);
#[derive(Default)]
struct Halt { /** The program that was started, which leads a group of its own. */ now: Option<i32>, asked: u32 }
impl Stop {
    fn asked(&self) -> bool { self.0.lock().unwrap().asked > 0 }
    /// Ends it, and the second time without giving it the time to tidy up. False if there's nothing now that may end.
    fn ask(&self) -> bool {
        let mut h = self.0.lock().unwrap();
        h.asked += 1;
        let how = if h.asked > 1 { libc::SIGKILL } else { libc::SIGTERM };
        // It's still ours, as it's only let go of with the lock.
        h.now.is_some_and(|p| unsafe { libc::kill(-p, how) == 0 })
    }
}
/// Goes to another branch as git does it by itself: what isn't committed is taken along, and if it can't be, nothing happens. `on` is what it's called here then, and `at` what's there, if it's something else than here. Tells what's to be said besides.
fn switch(root: &Path, to: &str, on: &str, at: Option<&str>, args: &[&str]) -> Result<String, String> {
    let was = basis(root)?;
    let come = match at { Some(at) => differ(root, &base(root, &was)?, at).unwrap_or_default().0, None => vec![] };
    let v = crossing(root, &was, &come, false);
    if !v.is_empty() { return Err(tr!("切换失败：{} 的更改尚未提交，与 {} 中的内容冲突", some(&v), to)); }
    let Err(e) = plainly(root, args) else { return Ok(but(root, &was, &come)) };
    // A hook runs after that, and git fails with it though it's there by then.
    if basis(root).is_ok_and(|r| r.branch != was.branch && r.branch == on) { return Ok(but(root, &was, &come) + &hooked(&e)); }
    Err(halfway(root, &was, &come, refused(to, &e)))
}
/// What's said besides when all of it was done, and only the hook that's run after that has failed.
fn hooked(e: &str) -> String {
    let v: Vec<&str> = e.lines().filter(|l| !l.starts_with("Switched to ")).collect();
    if v.is_empty() || e == tr!("{} 未完成", "git") { tr("，但钩子 post-checkout 未通过").into() } else { tr!("，但钩子 post-checkout 未通过：{}", brief(&v.join("\n"))) }
}
/// The files that git won't write over, for people. They stand in a list in what it says.
fn held(e: &str) -> Option<String> {
    let files: Vec<&str> = e.lines().skip_while(|l| !l.contains("would be overwritten")).filter(|l| l.starts_with(['\t', ' '])).map(str::trim).filter(|l| !l.is_empty()).collect();
    (!files.is_empty()).then(|| some(&files))
}
/// The first few names.
pub fn some<S: AsRef<str>>(v: &[S]) -> String { let s = v.iter().take(3).map(|s| shown(s.as_ref())).collect::<Vec<_>>().join(tr("、")); if v.len() > 3 { tr!("{} 等 {} 个文件", s, v.len()) } else { s } }
/// Why git didn't, for people.
fn refused(to: &str, e: &str) -> String {
    if let Some(v) = held(e).filter(|_| e.contains("untracked working tree files")) { return tr!("切换失败：{} 未被 Git 跟踪，{} 中有同名文件，切换会覆盖本地文件。请先移走", v, to); }
    if let Some(v) = held(e) { return tr!("切换失败：{} 的更改尚未提交，与 {} 中的内容冲突", v, to); }
    if let Some((_, at)) = e.split_once("already used by worktree at ").or_else(|| e.split_once("already checked out at ")) { return tr!("切换失败：{} 已在另一个目录中检出：{}", to, crate::keep::short(at.trim().trim_matches('\''))); }
    if e.contains("resolve your current index") { return tr("切换失败：请先解决冲突").into(); }
    if let Some((_, what)) = e.split_once("cannot switch branch ") { return tr!("切换失败：正在 {}，请先完成或放弃", what.lines().next().unwrap_or_default().trim_start_matches("while ").trim_start_matches("in the middle of ").trim_start_matches("a ").trim_start_matches("an ").trim_end_matches(" session")); }
    if e.contains("already exists") { return tr!("新建失败：分支 {} 已存在", to); }
    tr!("切换失败：{}", brief(e))
}
/// Why it didn't work out with a remote, for people.
fn astray(e: &str) -> String {
    if let Some((_, v)) = e.split_once("not be found on any remote:") { let v: Vec<&str> = v.lines().skip(1).take_while(|l| l.starts_with(' ')).map(str::trim).collect(); return tr!("{} 是另一个 Git 仓库，其中有未推送的提交，请先在该目录中推送", some(&v)); }
    let has = |v: &[&str]| v.iter().any(|s| e.contains(s));
    if let Some(l) = e.lines().find(|l| l.contains("[remote rejected]")) {
        // It may have said more about that itself.
        let v: Vec<&str> = e.lines().filter_map(|l| l.strip_prefix("remote:")).map(str::trim).filter(|l| !l.is_empty()).take(4).collect();
        return tr!("远程仓库拒绝：{}", if v.is_empty() { l.rsplit_once('(').map_or(l, |l| l.1.trim_end_matches(')')).to_owned() } else { v.join("\n") });
    }
    if has(&["[rejected]"]) { return tr("远程仓库中有本地没有的提交，请先拉取").into(); }
    if has(&["Could not resolve host", "Connection refused", "Connection timed out", "Connection reset", "Network is unreachable", "No route to host", "Failed to connect", "Couldn't connect"]) { return tr("无法连接远程仓库，请检查网络").into(); }
    if has(&["Host key verification failed"]) { return tr("未信任此服务器，请先在终端中连接一次").into(); }
    if has(&["Authentication failed", "could not read Username", "could not read Password", "terminal prompts disabled", "Permission denied (", "Invalid username or token"]) { return tr("远程仓库拒绝登录，请检查密钥或登录信息").into(); }
    if has(&["ouldn't find remote ref", "no such ref was fetched"]) { return tr("远程仓库中已无此分支").into(); }
    if has(&["does not appear to be a git repository", "Repository not found", "repository not found", "does not exist"]) { return tr("未找到远程仓库，请检查地址").into(); }
    brief(e)
}
/// Runs it without a terminal, so that nothing it starts can wait for an answer there. A comparison of two files that differ ends with 1, and so does a try to merge what can't be. Both are as good as any other.
pub fn done(c: Command, input: Option<&[u8]>) -> Result<(Vec<u8>, i32), String> { whole(c, input).map_err(|e| brief(&e)) }
/// Nothing can be written there, in the words of the system, which are the user's in some of what git says.
fn barred(e: &str) -> Option<String> {
    let has = |v: &[&str]| e.lines().any(|l| !l.starts_with("remote:") && v.iter().any(|s| l.contains(s)));
    if has(&["No space left on device", "Disk quota exceeded", "设备上没有空间", "超出磁盘限额"]) { return Some(tr("磁盘空间或配额不足，请清理后重试").into()); }
    if !e.contains("index.lock") { return None; }
    if has(&["Permission denied", "权限不够"]) { return Some(tr("无权写入 .git 目录，请检查权限").into()); }
    if has(&["Read-only file system", "只读文件系统"]) { return Some(tr("文件系统为只读，无法写入 .git 目录").into()); }
    has(&["File exists", "Another git process", "文件已存在"]).then(|| tr("另一个 Git 正在使用此仓库，请等待完成后重试。如果没有其他 Git 在运行，请删除 .git/index.lock").into())
}
/// The end of what went wrong.
fn brief(e: &str) -> String {
    if let Some(w) = barred(e) { return w; }
    let v: Vec<&str> = e.lines().collect();
    v[v.len().saturating_sub(6)..].iter().map(|l| l.trim_start_matches("fatal: ").trim_start_matches("error: ")).collect::<Vec<_>>().join("\n")
}
fn whole(c: Command, input: Option<&[u8]>) -> Result<(Vec<u8>, i32), String> { watched(c, input, None) }
fn watched(c: Command, input: Option<&[u8]>, stop: Option<&Stop>) -> Result<(Vec<u8>, i32), String> {
    let name = c.get_program().to_string_lossy().into_owned();
    let compares = c.get_args().any(|a| a == "--no-index" || a == "--write-tree");
    let (code, stdout, stderr) = both(c, input, stop)?;
    if code == Some(0) || compares && code == Some(1) && stderr.trim_ascii().is_empty() && !stdout.is_empty() { return Ok((stdout, code.unwrap_or(0))); }
    Err(fault(&name, &stdout, &stderr))
}
/// Why it has failed, going by what it said.
fn fault(name: &str, stdout: &[u8], stderr: &[u8]) -> String {
    // The hints are for a terminal, and so is how far it was, which the rest of a line is written over.
    let said = String::from_utf8_lossy(stderr).trim().lines().map(|l| l.rsplit('\r').next().unwrap_or(l)).filter(|l| !l.starts_with("hint:") && !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
    if !said.is_empty() { return said; }
    let t = String::from_utf8_lossy(stdout).trim().lines().last().unwrap_or_default().to_owned();
    if t.is_empty() { tr!("{} 未完成", name) } else { t }
}
/// How it has ended, and all that it said.
fn both(mut c: Command, input: Option<&[u8]>, stop: Option<&Stop>) -> Result<(Option<i32>, Vec<u8>, Vec<u8>), String> {
    unsafe { c.pre_exec(|| { libc::setsid(); Ok(()) }); }
    let name = c.get_program().to_string_lossy().into_owned();
    // Whoever wants it to stop meanwhile waits until it's known which one it is.
    let mut halt = stop.map(|s| s.0.lock().unwrap());
    if halt.as_ref().is_some_and(|h| h.asked > 0) { return Err(tr("已取消").into()); }
    let mut p = c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { tr!("未安装 {}", name) } else { tr!("{}：{}", name, e) })?;
    // Written from elsewhere, as it may write before it has read everything.
    if let Some(i) = input { let (mut to, i) = (p.stdin.take().unwrap(), i.to_vec()); std::thread::spawn(move || { to.write_all(&i).ok(); }); }
    if let Some(h) = &mut halt { h.now = Some(p.id() as i32); }
    drop(halt);
    let (stdout, stderr) = heard(&mut p);
    // Nobody may end it once it has been waited for: its number may be another's then.
    if let Some(s) = stop { s.0.lock().unwrap().now = None; }
    Ok((p.wait().map_err(|e| e.to_string())?.code(), stdout, stderr))
}
/// All that a program says until it ends. What it has started and left running, like a server from a hook, may keep these pipes for as long as it likes, and nobody waits for that.
fn heard(p: &mut Child) -> (Vec<u8>, Vec<u8>) {
    let mut from: [Option<Box<dyn Pipe>>; 2] = [p.stdout.take().map(|p| Box::new(p) as _), p.stderr.take().map(|p| Box::new(p) as _)];
    let mut said = [vec![], vec![]];
    // It can be read from when the program has ended. A kernel without that has us wait for the pipes.
    let end = unsafe { libc::syscall(libc::SYS_pidfd_open, p.id() as libc::pid_t, 0) } as i32;
    let end = (end >= 0).then(|| unsafe { OwnedFd::from_raw_fd(end) });
    let mut part = vec![0; 64 << 10];
    while end.is_some() || from.iter().any(Option::is_some) {
        let of = |fd: Option<i32>| libc::pollfd { fd: fd.unwrap_or(-1), events: libc::POLLIN, revents: 0 };
        let mut v = [of(from[0].as_ref().map(|p| p.as_raw_fd())), of(from[1].as_ref().map(|p| p.as_raw_fd())), of(end.as_ref().map(|e| e.as_raw_fd()))];
        if unsafe { libc::poll(v.as_mut_ptr(), 3, -1) } < 0 { if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { continue; } break; }
        let over = v[2].revents != 0;
        for i in 0..2 {
            let Some(p) = from[i].as_mut().filter(|_| v[i].revents != 0 || over) else { continue };
            // Whatever it has said is in there once it's over, and what comes after that is from others.
            let mut left = 0;
            if over { unsafe { libc::ioctl(p.as_raw_fd(), libc::FIONREAD, &mut left); } }
            loop {
                if over && left <= 0 { break; }
                let most = if over { part.len().min(left as usize) } else { part.len() };
                match p.read(&mut part[..most]) { Ok(0) => { from[i] = None; break; } Ok(n) => { said[i].extend_from_slice(&part[..n]); left -= n as i32; if !over { break; } } Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {} Err(_) => { from[i] = None; break; } }
            }
        }
        if over { break; }
    }
    // Those that are left can go on writing: it would end them if nobody read that any more.
    let open = |p: &Box<dyn Pipe>| { let mut v = libc::pollfd { fd: p.as_raw_fd(), events: libc::POLLIN, revents: 0 }; unsafe { libc::poll(&mut v, 1, 0); } v.revents & libc::POLLHUP == 0 };
    for mut p in from.into_iter().flatten().filter(open) { std::thread::spawn(move || { std::io::copy(&mut p, &mut std::io::sink()).ok(); }); }
    let [a, b] = said;
    (a, b)
}
trait Pipe: Read + AsRawFd + Send {}
impl<T: Read + AsRawFd + Send> Pipe for T {}
pub fn say(v: &[u8]) -> String { String::from_utf8_lossy(v).trim_end_matches('\n').to_owned() }
fn words(v: &[u8]) -> Vec<String> { String::from_utf8_lossy(v).split('\0').map(str::to_owned).collect() }
/// The same where they're what files are called.
fn names(v: &[u8]) -> Vec<String> { v.split(|b| *b == 0).map(named).collect() }

fn find(dir: &Path, wide: bool, most: usize, known: &Known) -> Found {
    let place = where_is(dir);
    let root = match &place {
        Ok(p) if p.first().is_some_and(|b| *b != b'\n') => PathBuf::from(OsString::from_vec(top(dir, p))),
        Ok(_) => return Found::None,
        // It says this in the user's language, and is asked again in one that's known.
        Err(e) => return if dir.ancestors().any(|d| d.join(".git").exists()) { Found::Bad(e.clone()) } else { Found::None },
    };
    match repo(&root, wide, most, known) { Ok(r) => Found::Repo(Arc::new(Repo { place: place.unwrap_or_default(), ..r })), Err(e) => Found::Bad(e) }
}
/// The top of the repository that this folder is in, and where git keeps what it knows of it, each with the end of a line. It's the same for the top itself.
fn where_is(dir: &Path) -> Result<Vec<u8>, String> { git(dir, true, &["rev-parse", "--show-toplevel", "--absolute-git-dir"], None) }
/// The first of the two.
fn top(dir: &Path, place: &[u8]) -> Vec<u8> {
    // The end of a line may be in the name as well.
    let v = if place.iter().filter(|b| **b == b'\n').count() == 2 { place[..place.iter().position(|b| *b == b'\n').unwrap()].to_vec() } else { git(dir, true, &["rev-parse", "--show-toplevel"], None).unwrap_or_default() };
    v.strip_suffix(b"\n").map(<[u8]>::to_vec).unwrap_or(v)
}
/// Something is only done to the repository that the user has seen, and not to another one that's there by now.
fn same(root: &Path, r: &Repo, op: &Op) -> Result<(), String> {
    let now = where_is(root);
    if *op == Op::Init { return if now.is_ok() { Err(tr("此目录中刚刚新建了 Git 仓库，请重新确认").into()) } else { Ok(()) }; }
    if !r.place.is_empty() && now.is_ok_and(|n| n == r.place) { Ok(()) } else { Err(tr("此目录的 Git 仓库已更换，未执行任何操作，请重新确认").into()) }
}
/// Where it is and what isn't committed, without any lines counted.
fn basis(root: &Path) -> Result<Repo, String> {
    let look = |a: &[&str]| git(root, true, a, None);
    let mut r = Repo { root: root.into(), ..Repo::default() };
    const HOW: [&str; 5] = ["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"];
    // To see that a file has another name takes what's in it, and that may not be here.
    let said = look(&HOW).or_else(|e| if is_part(root) { look(&[&HOW[..], &["--no-renames"]].concat()) } else { Err(e) })?;
    status(&named(&said), &mut r);
    // What was read of a file after this can only be newer.
    for f in &mut r.files { f.mark = if r.subs.contains(&f.path) { hashed((f.mark, head(&f.at(root)))) } else if f.is_nested() { f.mark } else { hashed((f.mark, trace(&f.at(root)))) }; }
    r.remotes = say(&look(&["remote"]).unwrap_or_default()).lines().map(Into::into).collect();
    let v = if r.branch.is_empty() || r.unborn { vec![] } else { words(&look(&["for-each-ref", "--format=%(upstream:remotename)%00%(upstream:remoteref)%00%(push:remotename)%00%(push:remoteref)%00", &format!("refs/heads/{}", r.branch)]).unwrap_or_default()) };
    let said = |i: usize| v.get(i).map(|s| s.trim()).filter(|s| !s.is_empty());
    // A branch that follows another one here has nobody to push to.
    let follows = said(0).zip(said(1)).filter(|(m, _)| r.upstream.is_some() && r.remotes.iter().any(|r| r == m)).and_then(|(m, n)| Some((m.to_owned(), n.strip_prefix("refs/heads/")?.to_owned())));
    if follows.is_none() && !r.unborn { (r.upstream, r.ahead, r.behind) = (None, 0, 0); }
    if !r.branch.is_empty() && !r.unborn {
        let goal = |remote: &str, name: &str, at, follow, astray| Goal { branch: r.branch.clone(), head: r.head.clone(), remote: remote.into(), name: name.into(), url: say(&look(&["remote", "get-url", "--push", "--all", remote]).unwrap_or_default()), at, follow, astray };
        let own = |m: &str, n: &str| { let at = format!("refs/remotes/{m}/{n}"); look(&["rev-parse", "--verify", "--quiet", &at]).is_ok().then_some(at) };
        let up = || Some("@{upstream}".to_owned());
        // Someone who pushes elsewhere than where they pull from has set that up, and so has someone whose branches are called something else there.
        let remote = said(2).filter(|m| r.remotes.iter().any(|r| r == m)).or_else(|| r.remotes.iter().find(|r| *r == "origin").or(r.remotes.first()).map(|m| &**m));
        let name = said(3).map(|n| n.strip_prefix("refs/heads/"));
        (r.goal, r.other) = match (&follows, remote, name) {
            // It isn't for a branch at all.
            (_, _, Some(None)) | (None, None, _) => (None, None),
            (Some((m, n)), Some(to), Some(Some(n_))) if m == to && n == n_ => (Some(goal(m, n, up(), false, false)), None),
            (Some((m, _)), Some(to), name) if m != to || name.is_some() => { let n = name.flatten().unwrap_or(&r.branch); (Some(goal(to, n, own(to, n), false, false)), None) }
            // One that was begun from another branch may still follow that. It has a place of its own all the same, unless the user has set it up like that.
            (Some((m, n)), ..) if *n != r.branch && !config(root, "push.default").is_some_and(|v| matches!(&*v, "upstream" | "tracking")) => { let at = own(m, &r.branch); let new = at.is_none(); (Some(goal(m, &r.branch, at, new, false)), Some(goal(m, n, up(), false, true))) }
            (Some((m, n)), ..) => (Some(goal(m, n, up(), false, false)), None),
            (None, Some(m), name) => { let n = name.flatten().unwrap_or(&r.branch); (Some(goal(m, n, own(m, n), true, false)), None) }
        };
    }
    // Between two of several commits only the list of what's left tells it.
    const MIDST: [(&str, &str); 7] = [("rebase-merge", zh!("变基")), ("rebase-apply/applying", zh!("应用补丁")), ("rebase-apply", zh!("变基")), ("MERGE_HEAD", zh!("合并")), ("CHERRY_PICK_HEAD", zh!("拣选")), ("REVERT_HEAD", zh!("还原")), ("sequencer/todo", zh!("拣选"))];
    let mut a = vec!["rev-parse"];
    for m in MIDST { a.extend(["--git-path", m.0]); }
    r.midst = say(&look(&a).unwrap_or_default()).lines().zip(MIDST).find(|(p, _)| root.join(p).exists()).map(|(p, m)| if m.0 == "sequencer/todo" && std::fs::read(root.join(p)).is_ok_and(|t| t.starts_with(b"revert")) { zh!("还原") } else { m.1 });
    Ok(r)
}
fn repo(root: &Path, wide: bool, most: usize, known: &Known) -> Result<Repo, String> {
    let look = |a: &[&str]| git(root, true, a, None);
    let mut r = basis(root)?;
    let lines = |v: &mut Vec<File>, side: &[&str]| {
        if v.iter().all(|f| f.fresh) { return; }
        let n = counts(root, side);
        for f in v { f.lines = n.get(&f.path).copied().flatten(); }
    };
    lines(&mut r.staged, &["--cached"]);
    lines(&mut r.files, &[]);
    // What's torn is told from what was here.
    if r.torn > 0 { let n = counts(root, &["HEAD"]); for f in r.files.iter_mut().filter(|f| f.how == How::Torn) { f.lines = n.get(&f.path).copied().flatten(); } }
    r.stashes = stashes(root);
    r.only = ff(root, &r.branch).as_deref() == Some("only");
    r.rebases = !r.only && rebases(root, &r.branch).is_some();
    counted(root, &mut r.files, known);
    let refs: Vec<String> = words(&look(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)%00", "refs/heads", "refs/remotes"]).unwrap_or_default()).iter().map(|s| s.trim().to_owned()).collect();
    r.branches = refs.iter().filter_map(|s| s.strip_prefix("refs/heads/")).map(Into::into).collect();
    let far: Vec<&str> = refs.iter().filter_map(|s| s.strip_prefix("refs/remotes/")).collect();
    r.far = far.iter().filter(|b| !b.ends_with("/HEAD")).map(|b| (*b).to_owned()).collect();
    if r.upstream.is_none() && !r.unborn && !r.remotes.is_empty() { r.ahead = many(root, &["HEAD", "--not", "--remotes"]); }
    r.sends = match r.goal.as_ref().map(|g| &g.at) { None => 0, Some(Some(at)) if at.starts_with('@') => r.ahead, Some(Some(at)) => many(root, &[&format!("{at}..HEAD")]), Some(None) => many(root, &["HEAD", "--not", "--remotes"]) };
    // What the log begins at. A branch where nothing was committed yet has no commit to begin at.
    let own: Vec<&str> = (!r.unborn).then_some("HEAD").into_iter().chain(if wide { &["--branches", "--tags"][..] } else { &[] }.iter().copied()).collect();
    let mut from = own.clone();
    if wide { from.push("--remotes"); } else if r.upstream.is_some() && !r.unborn { from.push("@{upstream}"); }
    if from.is_empty() { return Ok(r); }
    // With nothing known of any remote, nobody has any of them.
    let here = (!far.is_empty()).then(|| { let mut a = vec!["rev-list"]; a.extend(&own); a.extend(["--not", "--remotes"]); say(&look(&a).unwrap_or_default()).lines().map(Into::into).collect::<HashSet<String>>() });
    let n = format!("-n{}", most + 1);
    let mut a = vec!["log", &n, "--no-show-signature", "--encoding=UTF-8", "--decorate=full", "--decorate-refs=HEAD", "--decorate-refs=refs/heads", "--decorate-refs=refs/remotes", "--decorate-refs=refs/tags", "--format=%H%x00%P%x00%an%x00%ae%x00%ct%x00%D%x00%s%x00%b%x00"];
    a.extend(from);
    let v = words(&look(&a)?);
    r.log = v.chunks_exact(8).map(|c| {
        let id = c[0].trim().to_owned();
        Commit { here: here.as_ref().is_none_or(|h| h.contains(&id)), id, title: cut(clean(&c[6]), TITLE), body: cut(clean(c[7].trim()), BODY), who: cut(clean(&c[2]), TITLE), mail: cut(clean(&c[3]), TITLE), at: c[4].parse().unwrap_or(0), parents: c[1].split(' ').filter(|p| !p.is_empty()).map(Into::into).collect(), refs: marks(&c[5]) }
    }).collect();
    r.more = r.log.len() > most;
    r.log.truncate(most);
    r.log = order(r.log);
    Ok(r)
}
/// The lines that are new and gone in every file on this side.
fn counts(root: &Path, side: &[&str]) -> HashMap<String, Option<(u32, u32)>> {
    let mut a = vec!["diff", "--no-ext-diff", "--no-textconv", "-M", "--numstat", "-z"];
    a.extend(side);
    numbers(&names(&git(root, true, &a, None).unwrap_or_default())).into_iter().map(|c| (c.0, c.1)).collect()
}
/// So many commits there are, up to 1000.
fn many(root: &Path, of: &[&str]) -> u32 { let mut a = vec!["rev-list", "--count", COUNT]; a.extend(of); git(root, true, &a, None).ok().and_then(|o| say(&o).parse().ok()).unwrap_or(0) }
/// What points to a commit, as the log has it.
fn marks(s: &str) -> Vec<Ref> {
    let mut v: Vec<Ref> = s.split(", ").filter_map(|p| {
        let (now, p) = p.strip_prefix("HEAD -> ").map_or((p == "HEAD", p), |p| (true, p));
        let (kind, name) = if let Some(n) = p.strip_prefix("refs/heads/") { (if now { RefKind::Now } else { RefKind::Branch }, n) } else if now { (RefKind::Now, "HEAD") }
            else if let Some(n) = p.strip_prefix("refs/remotes/").filter(|n| !n.ends_with("/HEAD")) { (RefKind::Far, n) } else { (RefKind::Tag, p.strip_prefix("tag: refs/tags/")?) };
        Some(Ref { kind, name: name.into() })
    }).collect();
    v.sort();
    v
}
/// Puts every commit before its parents, and leaves them as they are otherwise. Git goes by the time, and a clock may have been wrong. Having git do it would take it through all there are.
pub fn order(v: Vec<Commit>) -> Vec<Commit> {
    let up: Vec<Vec<usize>> = { let at: HashMap<&str, usize> = v.iter().enumerate().map(|(i, c)| (&*c.id, i)).collect(); v.iter().map(|c| c.parents.iter().filter_map(|p| at.get(&**p).copied()).collect()).collect() };
    let mut kids = vec![0u32; v.len()];
    for p in up.iter().flatten() { kids[*p] += 1; }
    let mut next: BinaryHeap<_> = (0..v.len()).filter(|i| kids[*i] == 0).map(Reverse).collect();
    let (mut v, mut out): (Vec<_>, Vec<_>) = (v.into_iter().map(Some).collect(), vec![]);
    while let Some(Reverse(i)) = next.pop() {
        out.extend(v[i].take());
        for p in &up[i] { kids[*p] -= 1; if kids[*p] == 0 { next.push(Reverse(*p)); } }
    }
    out
}
fn status(s: &str, r: &mut Repo) {
    let mut v = s.split('\0');
    let mut found = false;
    while let Some(l) = v.next() {
        let Some((what, rest)) = l.split_once(' ') else { continue };
        let nth = |n: usize| rest.splitn(n, ' ').nth(n - 1).unwrap_or_default().to_owned();
        match what {
            "#" => match rest.split_once(' ') {
                Some(("branch.oid", "(initial)")) => r.unborn = true,
                Some(("branch.oid", o)) => r.head = o.into(),
                Some(("branch.head", b)) => r.branch = if b == "(detached)" { String::new() } else { b.into() },
                Some(("branch.upstream", u)) => r.upstream = Some(u.into()),
                Some(("branch.ab", n)) => if let Some((a, b)) = n.split_once(' ') { found = true; (r.ahead, r.behind) = (a.trim_start_matches('+').parse().unwrap_or(0), b.trim_start_matches('-').parse().unwrap_or(0)); },
                _ => {}
            },
            // Two letters: what's prepared, and then the file itself. Only one of them can be a new name.
            "1" | "2" => {
                // A letter says that it's a repository of its own.
                let sub = nth(2).starts_with('S');
                let (path, was) = if what == "1" { (nth(8), None) } else { (nth(9), v.next().map(str::to_owned)) };
                if sub { r.subs.push(path.clone()); }
                // What's in the last commit and what's prepared, by what git calls it. The file itself comes later.
                let id = |n: &[usize]| hashed(n.iter().map(|n| rest.split(' ').nth(*n)).collect::<Vec<_>>());
                for ((c, to), mark) in rest.chars().zip([&mut r.staged, &mut r.files]).zip([id(&[2, 3, 5, 6]), id(&[1, 3, 6])]) {
                    let how = match c { '.' => continue, 'D' => How::Gone, 'R' | 'C' => How::Moved, 'A' => How::New, _ => How::Changed };
                    to.push(File { path: path.clone(), was: was.clone().filter(|_| how == How::Moved), how, fresh: false, lines: None, mark });
                }
            }
            "u" => { r.torn += 1; r.files.push(File { path: nth(10), was: None, how: How::Torn, fresh: false, lines: None, mark: 0 }); }
            "?" => r.files.push(File { path: rest.into(), was: None, how: How::New, fresh: true, lines: None, mark: 0 }),
            _ => {}
        }
    }
    // It follows one that was never there, or that's gone.
    if !found && !r.unborn { r.upstream = None; }
    for v in [&mut r.staged, &mut r.files] { v.sort_by(|a, b| a.path.cmp(&b.path)); }
}
fn hashed(v: impl Hash) -> u64 { let mut h = DefaultHasher::new(); v.hash(&mut h); h.finish() }
/// Stands for what's in a file, without reading it: it's another one once that was written to, however little of it. Also where there's none.
fn trace(p: &Path) -> u64 { use std::os::unix::fs::MetadataExt; hashed(std::fs::symlink_metadata(p).ok().map(|m| (m.len(), m.mode(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec()))) }
fn traces<'a>(root: &Path, v: impl IntoIterator<Item = &'a File>) -> Vec<u64> { v.into_iter().map(|f| if f.is_nested() { 0 } else { trace(&f.at(root)) }).collect() }
/// Those that aren't any more what was seen of them, as they are in `now`.
fn others<'a>(v: &'a [File], now: &[File]) -> Vec<&'a File> {
    let now: HashMap<&str, &File> = now.iter().map(|f| (&*f.path, f)).collect();
    v.iter().filter(|f| now.get(&*f.path).is_none_or(|n| (n.how, n.fresh, &n.was, n.mark) != (f.how, f.fresh, &f.was, f.mark))).collect()
}
/// Files with the lines that are new and gone in them, and what they were called.
fn numbers(v: &[String]) -> Vec<(String, Option<(u32, u32)>, Option<String>)> {
    let (mut out, mut i) = (vec![], 0);
    while i < v.len() {
        let mut c = v[i].splitn(3, '\t');
        let (Some(a), Some(b), Some(p)) = (c.next(), c.next(), c.next()) else { i += 1; continue };
        // Some have lines, but nobody reads those.
        let n = a.parse().ok().zip(b.parse().ok()).filter(|_| !crate::leaf::is_closed(Path::new(if p.is_empty() { v.get(i + 2).map_or("", |p| p) } else { p })));
        if p.is_empty() && i + 2 < v.len() { out.push((v[i + 2].clone(), n, Some(v[i + 1].clone()))); i += 3; } else { out.push((p.to_owned(), n, None)); i += 1; }
    }
    out
}
/// How many lines are in files that git doesn't know, by what they're called and when they were written, so that they aren't read again each time.
type Known = Arc<Mutex<HashMap<u64, Option<u32>>>>;
/// Counts the lines in those of the files that git doesn't know. There are none if it isn't text, or if there's too much to read.
fn counted(root: &Path, files: &mut [File], known: &Known) {
    use std::os::unix::fs::MetadataExt;
    let was = std::mem::take(&mut *known.lock().unwrap());
    let (mut now, mut room) = (HashMap::new(), ROOM);
    for f in files.iter_mut().filter(|f| f.fresh) {
        let p = f.at(root);
        let Ok(m) = std::fs::symlink_metadata(&p) else { continue };
        if m.is_symlink() { f.lines = Some((1, 0)); continue; }
        if !m.is_file() || m.len() > room.min(MOST as u64) { continue; }
        room -= m.len();
        let mut h = DefaultHasher::new();
        (&p, m.len(), m.ino(), m.mtime(), m.mtime_nsec(), m.ctime(), m.ctime_nsec()).hash(&mut h);
        let n = was.get(&h.finish()).copied().unwrap_or_else(|| {
            let d = std::fs::read(&p).ok().filter(|d| !d[..d.len().min(8000)].contains(&0))?;
            Some((d.iter().filter(|b| **b == b'\n').count() + d.last().is_some_and(|b| *b != b'\n') as usize) as u32)
        });
        now.insert(h.finish(), n);
        f.lines = n.map(|n| (n, 0));
    }
    *known.lock().unwrap() = now;
}
pub fn inside(root: &Path, id: &str) -> Result<Vec<File>, String> {
    let o = git(root, true, &["show", "--no-show-signature", "--no-ext-diff", "--no-textconv", "--diff-merges=first-parent", "--format=", "--raw", "--numstat", "-M", "-z", id], None).map_err(|e| if is_part(root) { tr(FAR).into() } else { e })?;
    Ok(listed(&o))
}
const FAR: &str = zh!("内容尚未下载，请在终端中运行 git diff 以获取");
/// How much each of these changed, against its first parent. Those that aren't there are left out.
fn sums(root: &Path, ids: &[String]) -> HashMap<String, Sum> {
    let mut c = ask(root, true, &["log", "--no-walk=unsorted", "--ignore-missing", "--no-show-signature", "--no-ext-diff", "--no-textconv", "--diff-merges=first-parent", "-M", "--numstat", "-z", "--format=%x01%H"]);
    c.args(ids);
    let v = words(&done(c, None).map(|o| o.0).unwrap_or_default());
    let (mut out, mut i, mut now) = (HashMap::<String, Sum>::new(), 0, None);
    while i < v.len() {
        let l = v[i].trim_start_matches('\n');
        i += 1;
        if let Some(id) = l.strip_prefix('\u{1}') { out.insert(id.into(), (0, 0, 0)); now = Some(id.to_owned()); continue; }
        let mut c = l.splitn(3, '\t');
        let (Some(a), Some(b), Some(p), Some(s)) = (c.next(), c.next(), c.next(), now.as_ref().and_then(|n| out.get_mut(n))) else { continue };
        *s = (s.0 + 1, s.1.saturating_add(a.parse().unwrap_or(0)), s.2.saturating_add(b.parse().unwrap_or(0)));
        // The two names of a file that was moved stand by themselves.
        if p.is_empty() { i += 2; }
    }
    out
}
/// The raw lines say what became of each file, and the numbers come after all of them.
pub fn listed(o: &[u8]) -> Vec<File> {
    let v = names(o);
    let (mut hows, mut i) = (HashMap::new(), 0);
    while i < v.len() && v[i].starts_with(':') {
        let how = match v[i].rsplit(' ').next().and_then(|s| s.chars().next()) { Some('A') => How::New, Some('D') => How::Gone, Some('R' | 'C') => How::Moved, _ => How::Changed };
        let n = if how == How::Moved { 2 } else { 1 };
        if let Some(p) = v.get(i + n) { hows.insert(p.clone(), how); }
        i += n + 1;
    }
    numbers(&v[i..]).into_iter().map(|(path, lines, was)| File { how: hows.get(&path).copied().unwrap_or(How::Changed), path, was, fresh: false, lines, mark: 0 }).collect()
}
/// How this file differs, on the side that's meant.
pub fn diff(root: &Path, f: &File, of: &Of) -> Diff {
    const HOW: [&str; 4] = ["--no-ext-diff", "--no-textconv", "-M", "--no-color"];
    let fresh = f.fresh && of.commit.is_none() && !of.staged;
    if fresh && std::fs::symlink_metadata(f.at(root)).is_ok_and(|m| m.len() > MOST as u64) { return Diff { hunks: vec![], note: Some(zh!("文件过大，无法显示")) }; }
    if f.is_nested() && fresh { return Diff { hunks: vec![], note: Some(zh!("这是另一个 Git 仓库")) }; }
    // A path that begins with a line is no option there, but one of another kind.
    let own = format!("./{}", f.path);
    let mut a: Vec<&str> = vec![];
    match &of.commit {
        Some(c) => { a.extend(["show", "--no-show-signature", "--diff-merges=first-parent", "--format="]); a.extend(HOW); a.extend([c, "--"]); }
        None => {
            a.push("diff");
            a.extend(HOW);
            // What's torn has both sides in it, and is shown against what was here.
            if fresh { a.extend(["--no-index", "--", "/dev/null", &own]); } else { a.extend(if of.staged { &["--cached", "--"][..] } else if f.how == How::Torn { &["HEAD", "--"][..] } else { &["--"][..] }); }
        }
    }
    if !fresh { a.extend(f.was.as_deref()); a.push(&f.path); }
    match git(root, true, &a, None) { Ok(o) => parse(&String::from_utf8_lossy(&o[..o.len().min(MOST)])), Err(_) => Diff { hunks: vec![], note: Some(if is_part(root) { FAR } else { zh!("无法读取更改") }) } }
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
            } else if l.starts_with("Binary files ") || l.starts_with("GIT binary patch") { d.note = Some(zh!("不是文本文件")); }
            else if l.starts_with("@@@ ") { d.note = Some(zh!("双方都有更改，请先解决冲突")); return d; }
            continue;
        }
        let Some(h) = d.hunks.last_mut() else { continue };
        n += 1;
        if n > LINES { d.note = Some(zh!("内容未全部显示")); break; }
        let (sign, text) = match l.chars().next() { Some(c @ ('+' | '-' | ' ')) => (c, &l[1..]), Some('\\') => { n -= 1; continue } _ => (' ', l) };
        let at = if sign == '-' { a } else { b };
        if sign != '+' { a += 1; left = left.saturating_sub(1); }
        if sign != '-' { b += 1; right = right.saturating_sub(1); }
        h.lines.push((sign, at, line(text)));
    }
    d
}
/// A line as it's shown.
fn line(s: &str) -> String { s.strip_suffix('\r').unwrap_or(s).chars().take(2000).collect::<String>().replace('\t', "    ").chars().filter(|c| !c.is_control()).collect() }

fn paths(v: &[File]) -> Vec<u8> { listing(v.iter().flat_map(|f| f.was.iter().chain([&f.path]))) }
/// Names one after the other, as git reads them. Another repository in here ends with a line that isn't in its name.
fn listing<S: AsRef<str>>(v: impl IntoIterator<Item = S>) -> Vec<u8> { v.into_iter().flat_map(|p| [&*real(p.as_ref().trim_end_matches('/')), &[0]].concat()).collect() }
/// The same where git would take them for patterns.
fn exact(v: &[&str]) -> Vec<u8> { v.iter().flat_map(|p| [b":(top,literal)", &*real(p), &[0]].concat()).collect() }
const LIST: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];
/// Exactly these are prepared: by its path, a folder that has taken the place of a file would come with everything in it.
fn stage(root: &Path, v: &[File]) -> Result<(), String> {
    if v.is_empty() { return Ok(()); }
    if let Some(f) = v.iter().find(|f| f.is_nested() && head(&f.at(root)).is_empty()) { return Err(tr!("暂存失败：{} 是另一个 Git 仓库，且尚无提交", shown(&f.path))); }
    git(root, false, &["update-index", "--add", "--remove", "--replace", "-z", "--stdin"], Some(&paths(v))).map(|_| ())
}
/// What's prepared of these, as git can be given it again.
fn kept(root: &Path, v: &[File]) -> Result<Vec<u8>, String> {
    if v.is_empty() { return Ok(vec![]); }
    let of: HashSet<Cow<[u8]>> = v.iter().flat_map(|f| f.was.iter().chain([&f.path])).map(|p| real(p.trim_end_matches('/'))).collect();
    let all = git(root, true, &["ls-files", "--stage", "-z"], None)?;
    Ok(all.split_inclusive(|b| *b == 0).filter(|l| l.iter().position(|b| *b == b'\t').is_some_and(|i| of.contains(&l[i + 1..l.len() - 1]))).flatten().copied().collect())
}
/// Puts it back as it was.
fn unstage(root: &Path, v: &[File], was: &[u8]) -> Result<(), String> {
    let act = |a: &[&str], i: &[u8]| git(root, false, a, Some(i));
    act(&["update-index", "--force-remove", "-z", "--stdin"], &paths(v))?;
    act(&["update-index", "--replace", "-z", "--index-info"], was)?;
    // Git was told of them, but not yet what's in them.
    let told: Vec<&str> = v.iter().filter(|f| !f.fresh && matches!(f.how, How::New | How::Moved)).map(|f| &*f.path).collect();
    if !told.is_empty() { act(&["update-index", "--force-remove", "-z", "--stdin"], &listing(&told))?; act(&["add", "--intent-to-add", "--force", LIST[0], LIST[1]], &exact(&told))?; }
    Ok(())
}
/// What's prepared of these becomes what's in the last commit. Exactly these, as with a path would come everything in a folder that has taken the place of a file.
fn take_back(root: &Path, v: &[File]) -> Result<(), String> {
    if v.is_empty() { return Ok(()); }
    if head(root).is_empty() { return git(root, false, &["update-index", "--force-remove", "-z", "--stdin"], Some(&paths(v))).map(|_| ()); }
    let o = git(root, true, &["diff-index", "--cached", "--raw", "--no-abbrev", "--no-renames", "--no-ext-diff", "-z", "HEAD"], None)?;
    let o: Vec<&[u8]> = o.split(|b| *b == 0).collect();
    let want: HashSet<Cow<[u8]>> = v.iter().flat_map(|f| f.was.iter().chain([&f.path])).map(|p| real(p.trim_end_matches('/'))).collect();
    // Those of the others that are there, and every folder that these are in.
    let (mut there, mut dirs) = (HashSet::<&[u8]>::new(), HashSet::<&[u8]>::new());
    let above = |p: &[u8]| p.iter().enumerate().filter(|b| *b.1 == b'/').map(|b| b.0).collect::<Vec<_>>();
    let (mut gone, mut back) = (vec![], vec![]);
    let mut files: Vec<&[u8]> = vec![];
    for c in o.chunks_exact(2) {
        let (what, p) = (String::from_utf8_lossy(c[0]).trim_start_matches(':').to_owned(), c[1]);
        let [was, now, id, ..] = what.split(' ').collect::<Vec<_>>()[..] else { continue };
        if !want.contains(p) { if now != "000000" { there.insert(p); dirs.extend(above(p).into_iter().map(|i| &p[..i])); } continue; }
        let to = if was == "000000" { &mut gone } else { files.push(p); &mut back };
        to.extend_from_slice(format!("{} {id}\t", was.trim_start_matches("00000")).as_bytes());
        to.extend_from_slice(p);
        to.push(0);
    }
    if let Some(p) = files.iter().find(|p| dirs.contains(**p) || above(p).into_iter().any(|i| there.contains(&p[..i]))) {
        return Err(if dirs.contains(p) { tr!("取消暂存失败：{} 现在是目录，其中有已暂存的文件，请一起取消暂存", shown(&named(p))) } else { tr!("取消暂存失败：{} 所在的目录现在是已暂存的文件，请一起取消暂存", shown(&named(p))) });
    }
    gone.extend(back);
    if gone.is_empty() { return Ok(()); }
    git(root, false, &["update-index", "-z", "--index-info"], Some(&gone))?;
    // Git doesn't know when they were written, and would read them each time.
    git(root, false, &["update-index", "-q", "--refresh"], None).ok();
    Ok(())
}
/// The commit that's checked out, or empty.
fn head(root: &Path) -> String { git(root, true, &["rev-parse", "--verify", "--quiet", "HEAD"], None).map(|o| say(&o)).unwrap_or_default() }
/// The last commit may be changed: it's still the one that was meant, and nobody else has it. `r` is what's there now.
fn mine(root: &Path, r: &Repo, id: &str, undo: bool) -> Result<(), String> {
    if r.unborn { return Err(tr("尚无提交").into()); }
    if r.head != id { return Err(other(root, undo)); }
    if many(root, &["HEAD", "--not", "--remotes"]) == 0 { return Err(if undo { tr("上次提交已推送，无法撤销") } else { tr("上次提交已推送，无法修补") }.into()); }
    Ok(())
}
/// The last commit is another one by now.
fn other(root: &Path, undo: bool) -> String {
    let t: String = clean(&say(&git(root, true, &["log", "-1", "--no-show-signature", "--encoding=UTF-8", "--format=%s"], None).unwrap_or_default())).chars().take(60).collect();
    if undo { tr!("撤销失败：上次提交已变为“{}”，请重新确认", t) } else { tr!("修补失败：上次提交已变为“{}”，请重新确认", t) }
}
/// Something is in this folder, other than these files and folders without anything in them.
fn holds(dir: &Path, but: &HashSet<PathBuf>) -> bool {
    let mut v = vec![dir.to_path_buf()];
    while let Some(d) = v.pop() {
        let Ok(l) = std::fs::read_dir(&d) else { return true };
        for e in l { let Ok(e) = e else { return true }; if e.file_type().is_ok_and(|t| t.is_dir()) { v.push(e.path()); } else if !but.contains(&e.path()) { return true; } }
    }
    false
}
/// Takes away a folder that has only folders in it.
fn clear(dir: &Path) { for e in std::fs::read_dir(dir).into_iter().flatten().flatten() { if e.file_type().is_ok_and(|t| t.is_dir()) { clear(&e.path()); } } std::fs::remove_dir(dir).ok(); }
/// Takes back what was changed in the files themselves. What git never had goes to the bin, and the others become what's prepared.
/// Nothing is done unless all of it can be, and every file is still what the user has seen.
fn toss(root: &Path, v: &[File]) -> Result<String, String> {
        // If these are the same later on, nothing has changed since before it was compared with what was seen.
    let was = traces(root, v);
    let now = free(root).map_err(|e| tr!("放弃失败：{}", e))?;
    if let Some(f) = v.iter().find(|f| f.is_nested() || now.subs.contains(&f.path)) { return Err(tr!("放弃失败：{} 是另一个 Git 仓库", shown(&f.path))); }
    let is = |p: &Path, dir: bool| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() == dir);
    let there = |p: &Path| std::fs::symlink_metadata(p).is_ok();
    let changed = |f: &File| tr!("放弃失败：{} 已发生变化，请重新确认", shown(&f.path));
    if let Some(f) = others(v, &now.files).first() {
        // What's there now was written since, and git has it nowhere.
        return Err(if f.how == How::Gone && there(&f.at(root)) { if is(&f.at(root), true) { tr!("恢复失败：{} 现在是目录", shown(&f.path)) } else { tr!("恢复失败：{} 已重新出现，未作更改", shown(&f.path)) } } else { changed(f) });
    }
    let new = || v.iter().filter(|f| matches!(f.how, How::New | How::Moved));
    let told: Vec<&str> = new().filter(|f| !f.fresh).map(|f| &*f.path).collect();
    let bins: Vec<PathBuf> = new().map(|f| f.at(root)).filter(|p| there(p)).collect();
    let goes: HashSet<PathBuf> = bins.iter().cloned().collect();
    // Those that aren't there, and those that are and get written over.
    let gone: Vec<&str> = v.iter().filter_map(|f| match f.how { How::Gone => Some(&*f.path), How::Moved => f.was.as_deref(), _ => None }).collect();
    let over = || v.iter().filter(|f| f.how == How::Changed);
    let back: Vec<&str> = over().map(|f| &*f.path).collect();
    for p in gone.iter().chain(&back) {
        // Git would clear the way for a file, with everything that's there now.
        let at = root.join(os(p));
        if let Some(a) = at.ancestors().skip(1).take_while(|a| *a != root).find(|a| is(a, false) && !goes.contains(*a)) { return Err(tr!("未恢复 {}：{} 现在不是目录", shown(p), a.strip_prefix(root).unwrap_or(a).display())); }
        if is(&at, true) && holds(&at, &goes) { return Err(tr!("恢复失败：{} 现在是目录", shown(p))); }
    }
    for p in &gone { let at = root.join(os(p)); if is(&at, false) && !goes.contains(&at) { return Err(tr!("恢复失败：{} 已重新出现，未作更改", shown(p))); } }
    keep(root, over());
    let since = |v: &[File]| v.iter().zip(traces(root, v)).zip(&was).find(|((_, now), was)| now != *was).map(|((f, _), _)| f.clone());
    if let Some(f) = since(v) { return Err(changed(&f)); }
    trash(&bins).map_err(|e| {
        let left: Vec<String> = new().filter(|f| there(&f.at(root))).map(|f| f.path.clone()).collect();
        match bins.len() - left.len().min(bins.len()) { 0 => tr!("放弃失败：无法移到回收站。{}", e), n => tr!("仅部分完成：{} 个新文件已移到回收站，{} 未移走，其他更改未放弃。{}", n, some(&left), e) }
    })?;
    // That may have taken a while. What's written over now was the same all the time.
    if let Some(((f, _), _)) = v.iter().zip(traces(root, v)).zip(&was).find(|((f, now), was)| f.how == How::Changed && now != *was) { return Err(if bins.is_empty() { changed(f) } else { tr!("仅部分完成：新文件已移到回收站，{} 已发生变化，未放弃。请重新确认", shown(&f.path)) }); }
    // Git takes a file away before it writes it anew.
    let part = |e: String| {
        if bins.is_empty() && traces(root, v) == was { return tr!("放弃失败：{}", e); }
        let v: Vec<&str> = back.iter().copied().filter(|p| !there(&root.join(os(p)))).collect(); if v.is_empty() { tr!("仅部分恢复：{}", e) } else { tr!("仅部分恢复，{} 当前缺失，解决问题后再次放弃更改即可恢复：{}", some(&v), e) }
    };
    // Git may fail with a hook that it runs after all of it is back.
    let whole = |v: &[&str]| v.iter().all(|p| there(&root.join(os(p)))) && basis(root).is_ok_and(|r| { let open: Vec<&str> = r.files.iter().map(|f| &*f.path).filter(|p| v.contains(p)).collect(); open.is_empty() || { let all = dirty(root); !open.iter().any(|p| all.contains(*p)) } });
    let mut note = String::new();
    if !told.is_empty() { git(root, false, &["update-index", "--force-remove", "-z", "--stdin"], Some(&listing(&told))).map_err(part)?; }
    for p in &gone { let at = root.join(os(p)); if is(&at, true) { clear(&at); } }
    // Without being told to, this writes over nothing that has come there in the meantime.
    if !gone.is_empty() { git(root, false, &["checkout-index", "-u", "-z", "--stdin"], Some(&listing(&gone))).map(|_| ()).or_else(|e| if whole(&gone) { Ok(()) } else { Err(part(e)) })?; }
    if !back.is_empty() && let Err(e) = git(root, false, &["restore", "--worktree", "--no-recurse-submodules", LIST[0], LIST[1]], Some(&exact(&back))) { if !whole(&back) { return Err(part(e)); } note = hooked(&e); }
    Ok(if gone.is_empty() && back.is_empty() { tr("已移到回收站") } else if bins.is_empty() { tr("已放弃更改") } else { tr("已放弃更改，新文件已移到回收站") }.to_owned() + &note)
}
/// Has git keep what's in these, though nothing leads there: `git fsck --lost-found` finds it until git tidies up. It's no reason to stop if it can't.
fn keep<'a>(root: &Path, v: impl Iterator<Item = &'a File>) {
    const LARGE: u64 = 16 << 20;
    let (mut names, mut room) = (vec![], ROOM);
    for f in v {
        let Some(n) = std::fs::symlink_metadata(f.at(root)).ok().filter(|m| m.is_file() && m.len() <= LARGE.min(room)).map(|m| m.len()) else { continue };
        room -= n;
        // One to a line, and what's hard to write is written as in C.
        names.push(b'"');
        for b in &*real(&f.path) { match b { b'"' | b'\\' => names.extend([b'\\', *b]), b'\n' => names.extend(b"\\n"), b => names.push(*b) } }
        names.extend(b"\"\n");
    }
    if !names.is_empty() { git(root, false, &["hash-object", "-w", "--no-filters", "--stdin-paths"], Some(&names)).ok(); }
}
/// Moves these to the bin. If it fails, some of them may be there all the same.
fn trash(v: &[PathBuf]) -> Result<(), String> {
    if cfg!(test) { return v.iter().map(|p| std::fs::remove_file(p).map_err(|e| e.to_string())).fold(Ok(()), |a, b| a.and(b)); }
    for v in v.chunks(200) { let mut c = Command::new("gio"); c.args(["trash", "--"]).args(v); done(c, None)?; }
    Ok(())
}
/// Tells what was done, and which commit that is, or why it isn't what the user has seen.
fn commit(root: &Path, text: &str, all: Option<&[File]>, seen: &[File], amend: Option<&str>, on: &str) -> Result<(String, Result<String, String>), String> {
    let before = traces(root, all.unwrap_or_default());
    let r = &free(root).map_err(|e| tr!("提交失败：{}", e))?;
    if text.is_empty() && amend.is_none() { return Err(tr("请先填写提交说明").into()); }
    if r.branch != on { return Err(moved(r, on).map_or_else(|| tr("提交失败：当前分支已改变，请重新确认").into(), |m| tr!("提交失败：{}", m))); }
    if let Some(id) = amend { mine(root, r, id, false)?; }
    let since = |v: &[&str]| tr!("提交失败：{} 已被其他程序暂存，请重新确认要提交的内容", some(v));
    // Whoever saw nothing prepared has said yes only to what they saw.
    if all.is_some() && !r.staged.is_empty() { return Err(since(&r.staged.iter().map(|f| &*f.path).collect::<Vec<_>>())); }
    let these = |v: &[File]| v.iter().map(|f| (f.path.clone(), f.how, f.mark)).collect::<HashSet<_>>();
    if all.is_none() && these(&r.staged) != these(seen) { return Err(tr("提交失败：暂存的文件已发生变化，请重新确认要提交的内容").into()); }
    let all = all.unwrap_or_default();
    let changed = |v: &[&str]| tr!("提交失败：{} 已发生变化，请重新确认要提交的内容", some(v));
    let v: Vec<&str> = others(all, &r.files).iter().map(|f| &*f.path).collect();
    if !v.is_empty() { return Err(changed(&v)); }
    let was = kept(root, all)?;
    stage(root, all)?;
    let made = (|| {
        let kept = |how: &str| git(root, true, &["diff", "--cached", "--name-only", "--no-ext-diff", how, "-z"], None).map(|o| names(&o).into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>());
        if !all.is_empty() {
            // They were the same before and after, so that's what was prepared.
            let v: Vec<&str> = all.iter().zip(traces(root, all)).zip(&before).filter(|((_, now), was)| now != *was).map(|((f, _), _)| &*f.path).collect();
            if !v.is_empty() { return Err(changed(&v)); }
            let ours: HashSet<&str> = all.iter().flat_map(|f| f.was.iter().chain([&f.path])).map(|p| p.trim_end_matches('/')).collect();
            let now = kept("--no-renames")?;
            let v: Vec<&str> = now.iter().map(|p| &**p).filter(|p| !ours.contains(p)).collect();
            if !v.is_empty() { return Err(since(&v)); }
        }
        let n = kept("-M").or_else(|_| kept("--no-renames"))?.len();
        if amend.is_some_and(|id| head(root) != id) { return Err(other(root, false)); }
        // What it comes after, and what's in it by then. A hook takes its time, and others may prepare or commit something meanwhile.
        let above = |id: &str| git(root, true, &["rev-parse", "--verify", "--quiet", &format!("{id}^")], None).map(|o| say(&o)).unwrap_or_default();
        let on = if amend.is_some() { above("HEAD") } else { r.head.clone() };
        let from = if on.is_empty() { base(root, &Repo { unborn: true, ..Repo::default() })? } else { on.clone() };
        let all = |a: &[&str]| git(root, true, &[&["diff", "--name-only", "--no-renames", "--no-ext-diff", "-z"], a].concat(), None).map(|o| names(&o).into_iter().filter(|p| !p.is_empty()).collect::<HashSet<_>>());
        let was = all(&["--cached", &from])?;
        let amend = amend.is_some();
        if n == 0 && !amend { return Err(tr("无暂存的更改").into()); }
        if n == 0 && amend && text.is_empty() { return Err(tr("无可修补的内容").into()); }
        let msg = tmp(text)?;
        let file = format!("--file={}", msg.0.display());
        let mut a = vec!["commit", "--quiet"];
        if amend { a.push("--amend"); }
        if text.is_empty() { a.push("--no-edit"); } else { a.extend([&*file, "--cleanup=whitespace"]); }
        git(root, false, &a, None).map_err(|e| {
            if amend && git(root, true, &["diff", "--cached", "--name-only", "HEAD~1"], None).is_ok_and(|o| o.is_empty()) { return tr("修补失败：修补后上次提交将不含任何更改，可改为撤销提交").into(); }
            tr!("提交失败：{}", unmade(root, &e).unwrap_or_else(|| if e == tr!("{} 未完成", "git") { tr("提交钩子未通过，且未说明原因。请在终端中运行 git commit 查看").into() } else { e }))
        })?;
        let (did, unsure) = (if amend { tr("已修补上次提交").into() } else if n == 0 { tr("已提交").into() } else { tr!("已提交 {} 个文件", n) }, || tr("无法确认提交的内容，请查看后再推送").to_owned());
        // It's there, whatever can't be read from here on.
        let id = match git(root, true, &["rev-parse", "--verify", "--quiet", "HEAD"], None) { Ok(o) => say(&o), Err(e) => return Ok((tr!("{}，但无法读取新提交：{}", did, e), Err(unsure()))) };
        if above(&id) != on { return Ok((did, Err(tr("出现了新的提交，请重新确认要推送的内容").into()))); }
        let now = match all(&[&from, &id]) { Ok(v) => v, Err(e) => return Ok((tr!("{}，但无法检查提交的内容：{}", did, e), Err(unsure()))) };
        let mut v: Vec<String> = now.into_iter().filter(|p| !was.contains(p)).collect();
        if v.is_empty() { return Ok((did, Ok(id))); }
        v.sort();
        Ok((tr!("{}，另有 {} 在提交过程中加入", did, some(&v)), Err(tr("提交中有未确认过的文件，请查看后再推送").into())))
    })();
    // It's as it was if nothing came of it. Where there's another commit by now, that would take back what's in it.
    if made.is_err() && !all.is_empty() && head(root) == r.head { unstage(root, all, &was).map_err(|e| tr!("提交失败，且暂存的内容未能恢复：{}", e))?; }
    made
}
impl Repo {
    /// Something was begun with git that isn't over. The user or the AI ends that elsewhere, and until then nothing is done here that could get in its way.
    pub fn held(&self) -> Option<String> {
        match (self.midst, self.torn) {
            (Some(m), 0) => Some(tr!("正在{}，尚未完成", tr_as(m, "git"))),
            (Some(m), n) => Some(tr!("正在{}，有 {} 个冲突文件", tr_as(m, "git"), n)),
            (None, 0) => None,
            (None, n) => Some(tr!("有 {} 个冲突文件", n)),
        }
    }
    /// Stands for all that isn't committed, and what that comes after.
    fn whole(&self) -> u64 { hashed((&self.head, &self.branch, &self.staged, &self.files)) }
}
/// What's there now, if nothing is under way.
fn free(root: &Path) -> Result<Repo, String> { let r = basis(root)?; match r.held() { Some(h) => Err(h), None => Ok(r) } }
/// Which branch is checked out now, if another one was meant.
fn moved(r: &Repo, on: &str) -> Option<String> { (r.branch != on && !r.branch.is_empty()).then(|| if on.is_empty() { tr!("当前分支是 {}", r.branch) } else { tr!("当前分支是 {}，不是 {}", r.branch, on) }) }
/// Whether the branch is still pushed to where the user has said yes to, and still at the commit they have seen.
fn still_so(root: &Path, g: &Goal, id: &str) -> Result<Repo, String> {
    let r = free(root)?;
    if let Some(m) = moved(&r, &g.branch) { return Err(m); }
    if r.branch.is_empty() { return Err(tr("当前不在分支上").into()); }
    if ![&r.goal, &r.other].into_iter().flatten().any(|n| n.is(g)) { return Err(tr!("{} 的推送目标已不是 {}，请重新确认", r.branch, g.said())); }
    if r.head != id { return Err(tr("出现了新的提交，请重新确认要推送的内容").into()); }
    Ok(r)
}
/// Pushes this commit, whatever comes after it, exactly where it says, whatever is set, and never with force. Tells where to, or nothing if there was nothing to push.
fn push(root: &Path, g: &Goal, id: &str, stop: &Stop) -> Result<Option<String>, String> {
    still_so(root, g, id).map_err(|e| tr!("推送失败：{}", e))?;
    if let Some(at) = &g.at && many(root, &[&format!("{at}..{id}")]) == 0 { return Ok(None); }
    let (name, subs) = (format!("refs/heads/{}", g.name), config(root, "push.recurseSubmodules").or_else(|| config(root, "submodule.recurse")).is_some_and(|v| is_on(&v)));
    // Only this branch, whatever else is set to go along. What's to be pushed for repositories inside of this one is looked at, but it's for the user to do.
    let a = ["push", "--no-follow-tags", if subs { "--recurse-submodules=check" } else { "--recurse-submodules=no" }, &g.remote, &format!("{id}:{name}")];
    if stop.asked() { return Err(tr("已取消，未推送").into()); }
    afar(root, &a, stop).map_err(|e| if e == tr("已取消") { tr("已取消，未推送").into() } else if stop.asked() { tr("已取消推送。远程仓库可能已收到提交，请获取后确认").into() } else { tr!("推送失败：{}", astray(&e)) })?;
    // Git only does this for a branch that's pushed by its name.
    if g.follow { for (k, v) in [("remote", &g.remote), ("merge", &name)] { git(root, false, &["config", &format!("branch.{}.{k}", g.branch), v], None).ok(); } }
    Ok(Some(g.said()))
}
/// Whether a pull makes a merge where none is needed (`false`), or none at all (`only`), by the first of these that's set.
fn ff(root: &Path, branch: &str) -> Option<String> {
    let own = config(root, &format!("branch.{branch}.mergeOptions")).unwrap_or_default();
    let own = own.split_whitespace().rev().find_map(|w| match w { "--ff" => Some("true"), "--no-ff" => Some("false"), "--ff-only" => Some("only"), _ => None }).map(Into::into);
    config(root, "pull.ff").or(own).or_else(|| config(root, "merge.ff"))
}
/// What's in a file that git keeps with the repository.
fn within(root: &Path, p: &str) -> Option<String> { let at = say(&git(root, true, &["rev-parse", "--git-path", p], None).ok()?); std::fs::read(root.join(at)).ok().map(|v| say(&v)) }
/// The way that's set to do the commits here again after those that come, if it is.
fn rebases(root: &Path, branch: &str) -> Option<String> { config(root, &format!("branch.{branch}.rebase")).or_else(|| config(root, "pull.rebase")).filter(|v| is_on(v)) }
/// Gets what the remote has and puts it together with what's here, as the user has git set up, or as they've said. If it can't be put together, nothing here changes.
/// Tells what came, and the commit that's checked out then, or nothing if there was nothing new.
fn pull(root: &Path, r: &Repo, how: Option<bool>, stop: &Stop) -> Result<Option<(String, String)>, String> {
    if r.upstream.is_none() { return Err(if r.branch.is_empty() { tr("拉取失败：当前不在分支上") } else { tr("拉取失败：远程仓库中无此分支") }.into()); }
    let (gone, no) = (|| tr("已取消拉取").to_owned(), |e: String| tr!("拉取失败：{}", e));
    afar(root, &["fetch"], stop).map_err(|e| if stop.asked() { gone() } else { no(astray(&e)) })?;
    // What that wrote down may be from someone else who asked for another branch by now. So it's only taken for a reason to look whether the branch is still there.
    let new = say(&git(root, true, &["rev-parse", "--verify", "--quiet", &format!("{}@{{upstream}}", r.branch)], None).map_err(|_| no(tr("远程仓库中已无此分支").into()))?);
    let of = |k: &str| config(root, &format!("branch.{}.{k}", r.branch)).unwrap_or_default();
    if !within(root, "FETCH_HEAD").is_some_and(|v| v.lines().any(|l| l.starts_with(&format!("{new}\t\t")))) && afar(root, &["ls-remote", &of("remote"), &of("merge")], stop).is_ok_and(|o| o.is_empty()) { return Err(no(tr("远程仓库中已无此分支").into())); }
    if stop.asked() { return Err(gone()); }
    // It may have taken long, and somebody else may have been at it.
    let was = free(root).map_err(no)?;
    if was.branch != r.branch { return Err(no(moved(&was, &r.branch).unwrap_or_else(|| tr("当前不在分支上").into()))); }
    if was.head != r.head { return Err(no(tr("出现了新的提交，请重试").into())); }
    let n = if was.unborn { many(root, &[&new]) } else { many(root, &[&format!("{}..{new}", was.head)]) };
    if n == 0 { return Ok(None); }
    let (ff, set) = (ff(root, &r.branch), rebases(root, &r.branch));
    let only = how.is_none() && ff.as_deref() == Some("only");
    let rebase = !only && how.unwrap_or(set.is_some());
    let both = !was.unborn && many(root, &[&format!("{new}..{}", was.head)]) > 0;
    if both && only { return Err(no(tr("本地和远程都有新提交，Git 设置为仅快进（ff=only），无法合并。可在右上角 ⋮ 菜单中选择合并或变基").into())); }
    let (id, v) = if both && rebase { again(root, &was, &new, matches!(set.as_deref(), Some("merges" | "m"))).map_err(no)? }
        else if both || !was.unborn && !rebase && ff.is_some_and(|v| !is_on(&v)) { merged(root, &was, &new).map_err(no)? } else { (new.clone(), vec![]) };
    if !v.is_empty() { return Err(torn(tr("拉取"), tr("远程"), &v)); }
    let note = advance(root, &was, &id, tr("拉取"), tr("远程")).map_err(no)?;
    // Git does this too for someone who has the repositories inside of this one go along. Not to one where someone is at work: what's checked out there would be let go of.
    if config(root, "submodule.recurse").is_some_and(|v| is_on(&v)) && root.join(".gitmodules").exists() {
        let all = names(&git(root, true, &["ls-files", "--stage", "-z"], None).unwrap_or_default());
        let calm = all.iter().filter_map(|l| l.strip_prefix("160000 ")?.split_once('\t')).map(|l| l.1).filter(|p| !was.subs.iter().any(|s| s == p) && git(&root.join(os(p)), true, &["status", "--porcelain"], None).is_ok_and(|o| o.is_empty()));
        let a: Vec<&str> = ["submodule", "update", "--recursive", if rebase { "--rebase" } else { "--checkout" }, "--"].into_iter().chain(calm).collect();
        if a.len() > 5 { afar(root, &a, stop).ok(); }
    }
    Ok(Some((tr!("已拉取 {} 个提交{}", n, if id == new { "" } else if rebase { tr("，本地提交已接在其后") } else { tr("，已与本地提交合并") }) + &note, id)))
}
/// What's said when two sides can't be put together. That's known before anything is begun.
fn torn(what: &str, with: &str, v: &[String]) -> String { tr!("{}失败：与{}有冲突，本地内容未改变。冲突文件：{}", what, with, some(v)) }
/// The paths that differ between two trees, and those of them that are in the second one.
fn differ(root: &Path, a: &str, b: &str) -> Result<(Vec<String>, Vec<String>), String> {
    let v = names(&git(root, true, &["diff-tree", "-r", "--no-renames", "--name-status", "-z", a, b], None)?);
    Ok((v.chunks_exact(2).map(|c| c[1].clone()).collect(), v.chunks_exact(2).filter(|c| c[0] != "D").map(|c| c[1].clone()).collect()))
}
/// A tree with nothing in it, for where nothing was committed yet.
fn base(root: &Path, r: &Repo) -> Result<String, String> { if r.unborn { git(root, true, &["hash-object", "-t", "tree", "--stdin"], Some(b"")).map(|o| say(&o)) } else { Ok(r.head.clone()) } }
/// Files that differ from what's prepared, going by the filters of the repository too. A look doesn't run those, and may take one for changed that isn't.
fn dirty(root: &Path) -> HashSet<String> { git(root, false, &["diff", "--no-ext-diff", "--no-renames", "--ignore-submodules=all", "--name-only", "-z"], None).map(|o| names(&o).into_iter().collect()).unwrap_or_default() }
/// What isn't committed and is below a folder where a file comes, or the other way round. Git clears that away without a word if it's prepared. With `all`, also what's one of those that come.
fn crossing<'a>(root: &Path, was: &'a Repo, come: &[String], all: bool) -> Vec<&'a str> {
    let above = |p: &str| p.match_indices('/').map(|(i, _)| i).collect::<Vec<_>>();
    let dirs: HashSet<&str> = come.iter().flat_map(|p| above(p).into_iter().map(|i| &p[..i])).collect();
    let come: HashSet<&str> = come.iter().map(|p| &**p).collect();
    let mut v: Vec<&str> = was.staged.iter().chain(was.files.iter().filter(|f| !f.fresh && !was.subs.contains(&f.path))).filter(|f| all && come.contains(&*f.path) || f.how != How::Gone && (dirs.contains(&*f.path) || above(&f.path).into_iter().any(|i| come.contains(&f.path[..i])))).map(|f| &*f.path).collect();
    if !v.is_empty() { let all = dirty(root); v.retain(|p| all.contains(*p) || was.staged.iter().any(|f| f.path == *p)); }
    v.sort();
    v.dedup();
    v
}
/// Of these files, those that aren't what they should be after they were written, and weren't changed before.
fn strays(root: &Path, was: &Repo, come: &[String]) -> Vec<String> {
    let Ok(now) = basis(root) else { return vec![] };
    let come: HashSet<&str> = come.iter().map(|p| &**p).collect();
    let v: Vec<&File> = others(&now.files, &was.files).into_iter().filter(|f| come.contains(&*f.path)).collect();
    if v.is_empty() { return vec![]; }
    let all = dirty(root);
    v.into_iter().filter(|f| f.fresh || all.contains(&f.path)).map(|f| f.path.clone()).collect()
}
/// What's said when it failed: git may have been writing files by then, and leaves those as they are.
fn halfway(root: &Path, was: &Repo, come: &[String], e: String) -> String { match strays(root, was, come) { v if v.is_empty() => e, v => tr!("{}。操作中途停止，{} 的内容已改变，请查看更改", e, some(&v)) } }
/// The same when it went well. Git says so too when it couldn't write to a folder.
fn but(root: &Path, was: &Repo, come: &[String]) -> String { match strays(root, was, come) { v if v.is_empty() => String::new(), v => tr!("，但 {} 未写入新内容，或已再次更改，请查看更改", some(&v)) } }
/// The index of git, or something beside it.
fn index(root: &Path) -> Result<PathBuf, String> { Ok(root.join(os(&say(&git(root, true, &["rev-parse", "--git-path", "index"], None)?)))) }
/// Another one just like it. It's as old too: git reads those files again that were written at the same time as it, as they may have changed since.
fn twin(at: &Path, to: &Path) -> Result<(), String> {
    let old = std::fs::metadata(at).and_then(|m| m.modified());
    if let Ok(t) = old { std::fs::copy(at, to).and_then(|_| std::fs::File::options().write(true).open(to)?.set_modified(t)).map_err(|e| brief(&e.to_string()))?; }
    Ok(())
}
/// Keeps every other git from the index, as git itself does it, until this is dropped.
fn locked(at: &Path) -> Result<Tmp, String> {
    let p = at.with_file_name("index.lock");
    for _ in 0..20 {
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&p) { Ok(_) => return Ok(Tmp(p)), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => std::thread::sleep(Duration::from_millis(50)), Err(e) => return Err(brief(&format!("index.lock: {e}"))) }
    }
    Err(brief("index.lock: File exists"))
}
/// Has git do something with another index than its own. What's checked out in repositories inside of this one stays as it is.
fn apart(root: &Path, index: &Path, a: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let mut c = plain(root, &[&["-c", "submodule.recurse=false"], a].concat());
    c.env("GIT_INDEX_FILE", index);
    whole(c, input).map(|o| o.0)
}
/// What's said when a file isn't what git takes it for. It looks at each once more before it touches any, also at those it was told to take for unchanged.
fn raced(e: &str) -> Option<String> { ["not uptodate", "would be overwritten"].iter().any(|s| e.contains(s)).then(|| tr!("有文件已再次更改，或设置了 assume-unchanged 但有更改，未执行任何操作。{}", brief(e))) }
/// A commit for what isn't to be one, so it doesn't matter whose it is.
fn aside(root: &Path, tree: &str, parents: &[&str], text: &str) -> Result<String, String> {
    let a = ["-c", "user.name=-", "-c", "user.email=-", "commit-tree", tree, "-m", text].into_iter().chain(parents.iter().flat_map(|p| ["-p", p]));
    git(root, false, &a.collect::<Vec<_>>(), None).map(|o| say(&o))
}
/// Takes the branch from where it `was` to a commit that's there already, with the files that differ. What isn't committed elsewhere stays, prepared or not.
/// Everything up to here is found out and made without touching a thing, so there's never anything half done to be taken back, and what others do meanwhile is either in `was` or stops this. Tells what's to be said besides.
fn advance(root: &Path, was: &Repo, to: &str, what: &str, with: &str) -> Result<String, String> {
    let at = index(root)?;
    // From here on others wait until both the files and the branch are there, and what's looked at is what's written over.
    let lock = locked(&at)?;
    let now = free(root)?;
    let late = || tr("出现了新的提交，请重试").to_owned();
    if (&now.head, &now.branch) != (&was.head, &was.branch) { return Err(moved(&now, &was.branch).unwrap_or_else(late)); }
    let (was, from) = (&now, base(root, &now)?);
    let (come, new) = differ(root, &from, to)?;
    let v = crossing(root, was, &come, true);
    if !v.is_empty() { return Err(tr!("{} 的更改尚未提交，与{}的内容冲突", some(&v), with)); }
    let ours = names(&git(root, true, &["ls-files", "-z"], None)?).into_iter().collect();
    let v = in_the_way(root, &new, &ours);
    if !v.is_empty() { return Err(tr!("{} 未被 Git 跟踪，{}有同名文件，{}会覆盖本地文件。请先移走", some(&v), with.trim_start(), what)); }
    let own = Tmp(at.with_file_name("index.next"));
    twin(&at, &own.0)?;
    let act = |a: &[&str]| apart(root, &own.0, a, None);
    act(&["update-index", "-q", "--refresh"]).ok();
    if let Err(e) = act(&["read-tree", "-m", "-u", &from, to]) { return Err(raced(&e).unwrap_or_else(|| halfway(root, was, &come, brief(&e)))); }
    if let Err(e) = git(root, false, &["update-ref", "-m", &format!("{}: {}", if what == tr("变基") { "rebase" } else { "pull" }, with.trim()), &format!("refs/heads/{}", was.branch), to, &if was.unborn { "0".repeat(to.len()) } else { was.head.clone() }], None) {
        act(&["read-tree", "-m", "-u", to, &from]).ok();
        return Err(halfway(root, was, &come, if head(root) != was.head { late() } else { e }));
    }
    std::fs::rename(&own.0, &at).map_err(|e| e.to_string())?;
    drop(lock);
    if !was.unborn { git(root, false, &["update-ref", "ORIG_HEAD", &was.head], None).ok(); }
    // Many have what they need brought up to date by one of these.
    git(root, false, &if what == tr("变基") { vec!["hook", "run", "--ignore-missing", "post-checkout", "--", &was.head, to, "1"] } else { vec!["hook", "run", "--ignore-missing", "post-merge", "--", "0"] }, None).ok();
    Ok(but(root, was, &come))
}
/// Makes a commit that nothing leads to yet. `by` is who has written it, and when, if it's someone else than now.
fn made(root: &Path, tree: &str, parents: &[&str], text: &str, by: &[String]) -> Result<String, String> {
    let mut a = vec!["-c", "i18n.commitEncoding=UTF-8", "commit-tree", tree];
    for p in parents { a.extend(["-p", p]); }
    if config(root, "commit.gpgSign").is_some_and(|v| is_on(&v)) { a.push("-S"); }
    let mut c = plain(root, &a);
    for (k, v) in ["GIT_AUTHOR_NAME", "GIT_AUTHOR_EMAIL", "GIT_AUTHOR_DATE"].into_iter().zip(by) { c.env(k, os(v)); }
    whole(c, Some(&real(text))).map(|o| say(&o.0)).map_err(|e| unmade(root, &e).unwrap_or_else(|| brief(&e)))
}
/// Why git makes no commit at all, if it's one of these.
fn unmade(root: &Path, e: &str) -> Option<String> {
    if ["GIT_COMMITTER_IDENT", "GIT_AUTHOR_IDENT"].iter().any(|v| git(root, true, &["var", v], None).is_err()) { return Some(tr("未设置 Git 用户信息，请先设置 user.name 和 user.email").into()); }
    if let Some(w) = barred(e) { return Some(w); }
    // A commit speaks the user's language, as its hooks do.
    ["failed to sign", "failed to write commit object", "user.signingkey", "无法为数据签名", "无法写提交对象"].iter().any(|s| e.contains(s)).then(|| tr!("签名失败，请检查签名密钥，或关闭 commit.gpgSign。{}", brief(e)))
}
/// Has a hook say whether it may go on, if there's one.
fn hook(root: &Path, name: &str, a: &str) -> Result<(), String> { git(root, false, &["hook", "run", "--ignore-missing", name, "--", a], None).map(|_| ()).map_err(|e| tr!("钩子 {} 未通过：{}", name, e)) }
/// Both sides put together in a commit that nothing leads to yet, or the files that both have changed.
fn merged(root: &Path, was: &Repo, new: &str) -> Result<(String, Vec<String>), String> {
    let own = [config(root, &format!("branch.{}.mergeOptions", was.branch)), config(root, "pull.twohead")].into_iter().flatten().flat_map(|v| v.split_whitespace().map(str::to_owned).collect::<Vec<_>>()).find(|w| !["--ff", "--no-ff", "--ff-only", "--no-edit", "--stat", "--no-stat", "-n", "ort"].contains(&&**w));
    if let Some(w) = own { return Err(tr!("不支持 Git 设置的合并选项 {}，请在终端中拉取", w)); }
    // It would look at files that aren't there yet.
    if git(root, true, &["rev-parse", "--git-path", "hooks/pre-merge-commit"], None).is_ok_and(|p| std::fs::metadata(root.join(os(&say(&p)))).is_ok_and(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o111 != 0)) { return Err(tr("不支持合并前的钩子 pre-merge-commit，请在终端中拉取").into()); }
    if git(root, true, &["merge-base", &was.head, new], None).is_err() { return Err(tr("双方的提交没有共同的历史").into()); }
    let (tree, v) = clash(root, None, &was.head, new)?;
    if !v.is_empty() { return Ok((String::new(), v)); }
    let text = tmp(&say(&git(root, true, &["fmt-merge-msg"], Some(format!("{new}\t\tremote-tracking branch '{}'\n", was.upstream.as_deref().unwrap_or_default()).as_bytes()))?))?;
    hook(root, "commit-msg", &text.0.to_string_lossy())?;
    Ok((made(root, &tree, &[&was.head, new], &std::fs::read_to_string(&text.0).map_err(|e| e.to_string())?, &[])?, v))
}
/// The commits here done again after `new`, one by one, without anything touched for it: the last of them, or the files that can't be put together. A merge among them isn't done again, and `keeps` is for someone who wants that.
fn again(root: &Path, was: &Repo, new: &str, keeps: bool) -> Result<(String, Vec<String>), String> {
    let list = |a: &[&str], how: &str| git(root, true, &[&["log", "--no-show-signature", "--encoding=UTF-8", "--date=raw", "-z", how], a].concat(), None).map(|o| names(&o));
    // It's no loss if git comes to the same by itself.
    let v = list(&["--merges", &format!("{new}..{}", was.head)], "--format=%P%x00%T%x00%s")?;
    for c in v.chunks_exact(3) {
        let same = match c[0].trim().split_once(' ') { Some((a, b)) if !b.contains(' ') => { let (tree, v) = clash(root, None, a, b)?; v.is_empty() && tree == c[1] } _ => false };
        if !same { return Err(tr!("合并提交“{}”中有合并时写入的内容，变基会丢失这些内容", cut(clean(&c[2]), 120))); }
        if keeps { return Err(tr("本地有合并提交，且 Git 设置为变基时保留合并，请在终端中拉取").into()); }
    }
    hook(root, "pre-rebase", new)?;
    let tree = |c: &str| git(root, true, &["rev-parse", "--verify", &format!("{c}^{{tree}}")], None).map(|o| say(&o));
    let (mut last, mut on) = (new.to_owned(), tree(new)?);
    // Those that are there already aren't done again.
    for c in list(&["--reverse", "--topo-order", "--no-merges", "--cherry-pick", "--right-only", &format!("{new}...{}", was.head)], "--format=%H%x00%P%x00%T%x00%an%x00%ae%x00@%ad%x00%B")?.chunks_exact(7) {
        if c[1].is_empty() { return Err(tr("双方的提交没有共同的历史").into()); }
        let (now, v) = clash(root, Some(&c[1]), &last, &c[0])?;
        if !v.is_empty() { return Ok((String::new(), v)); }
        // Nor is one with nothing left in it, unless it was made like that.
        if now == on && tree(&c[1])? != c[2] { continue; }
        (last, on) = (made(root, &now, &[&last], &c[6], &c[3..6])?, now);
    }
    Ok((last, vec![]))
}
/// What comes of a merge, and the files that both sides have changed, without anything touched for it.
fn clash(root: &Path, base: Option<&str>, ours: &str, theirs: &str) -> Result<(String, Vec<String>), String> {
    let base = base.map(|b| format!("--merge-base={b}"));
    let mut a = vec!["merge-tree", "--write-tree", "--name-only", "--no-messages", "-z"];
    a.extend(base.as_deref());
    a.extend([ours, theirs]);
    // One that doesn't know this yet says how it's to be used.
    let said = plainly(root, &a).map_err(|e| if e.contains("usage: git merge-tree") { tr("需要 Git 2.40 或更高版本").into() } else { brief(&e) })?;
    let mut v = names(&said).into_iter().filter(|p| !p.is_empty());
    let tree = v.next().filter(|t| t.len() >= 40 && t.bytes().all(|b| b.is_ascii_hexdigit())).ok_or_else(|| tr!("{} 未完成", "git"))?;
    // Where a file is in the place of a folder it has given that another name.
    let mut v: Vec<String> = v.map(|p| match p.rsplit_once('~') { Some((p, of)) if of == ours || of == theirs => p.to_owned(), _ => p }).collect();
    v.dedup();
    Ok((tree, v))
}
/// Does the commits here again after those of another branch. All of them, or none.
fn rebase(root: &Path, r: &Repo, to: &str) -> Result<String, String> {
    let no = |e: String| tr!("变基失败：{}", e);
    let was = free(root).map_err(no)?;
    if was.branch.is_empty() || was.branch != r.branch { return Err(no(moved(&was, &r.branch).unwrap_or_else(|| tr("当前不在分支上").into()))); }
    if was.unborn { return Err(no(tr("尚无提交").into())); }
    let at = format!("{}{to}^{{commit}}", if r.branches.iter().any(|b| b == to) { "refs/heads/" } else { "refs/remotes/" });
    let new = say(&git(root, true, &["rev-parse", "--verify", "--quiet", &at], None).map_err(|_| no(tr!("分支 {} 不存在", to)))?);
    if many(root, &[&format!("HEAD..{new}")]) == 0 { return Ok(tr!("{} 中无新提交，无需变基", to)); }
    let (id, v) = again(root, &was, &new, false).map_err(no)?;
    if !v.is_empty() { return Err(torn(tr("变基"), &tr!(" {} ", to), &v)); }
    let note = advance(root, &was, &id, tr("变基"), &tr!(" {} ", to)).map_err(no)?;
    // Those that are in there already aren't done again.
    let n = many(root, &[&format!("{new}..{id}")]);
    Ok(if n == 0 { tr!("已更新到 {}", to) } else { tr!("已变基到 {}，本地的 {} 个提交已接在其后", to, n) } + &note)
}
/// What was put aside, the last one first.
fn stashes(root: &Path) -> Vec<Stash> {
    let v = words(&git(root, true, &["stash", "list", "--no-show-signature", "-z", "--format=%H%x00%ct%x00%gs"], None).unwrap_or_default());
    v.chunks_exact(3).map(|c| {
        // `On main: what was said`, or `WIP on main: 1234567 the last commit` if nothing was.
        let (on, said) = c[2].split_once(": ").unwrap_or((&c[2], ""));
        let (on, said) = match on.strip_prefix("WIP on ") { Some(b) => (b, ""), None => match on.strip_prefix("On ") { Some(b) => (b, said), None => ("", &*c[2]) } };
        Stash { id: c[0].clone(), said: cut(clean(said), TITLE), on: on.into(), at: c[1].parse().unwrap_or(0) }
    }).collect()
}
/// Puts everything aside that isn't committed, also files that git doesn't know, but for those it's told to ignore.
fn stash(root: &Path, r: &Repo, text: &str) -> Result<String, String> {
    let no = |e: String| tr!("贮藏失败：{}", e);
    let at = index(root).map_err(no)?;
    let _lock = locked(&at).map_err(no)?;
    let was = free(root).map_err(no)?;
    if let Some(m) = moved(&was, &r.branch) { return Err(no(m)); }
    if was.unborn { return Err(no(tr("尚无提交").into())); }
    // Those are others' to put aside.
    let ours = |f: &&File| !f.is_nested() && !was.subs.contains(&f.path);
    let v: Vec<&File> = was.staged.iter().chain(&was.files).filter(ours).collect();
    if v.is_empty() { return Err(no(tr("无可贮藏的更改").into())); }
    // Git clears the way for what comes back, with everything in it that it was told not to look at.
    let gone: Vec<String> = v.iter().filter(|f| matches!(f.how, How::Gone | How::Moved | How::Changed)).map(|f| f.was.as_ref().unwrap_or(&f.path).clone()).collect();
    let taken: HashSet<String> = v.iter().filter(|f| f.how != How::Gone).map(|f| f.path.clone()).collect();
    let lost = in_the_way(root, &gone, &taken);
    if !lost.is_empty() { return Err(no(tr!("{} 被 Git 忽略，或其中有被忽略的文件，贮藏会丢失这些文件。请先移走", some(&lost)))); }
    // Git puts back what it knows before what it doesn't, and stops where the one is in the place of the other.
    let gone: HashSet<&str> = v.iter().filter_map(|f| match f.how { How::Gone => Some(&*f.path), How::Moved => f.was.as_deref(), _ => None }).collect();
    let stuck: Vec<&str> = v.iter().filter(|f| f.fresh).map(|f| &*f.path).filter(|p| gone.contains(p) || p.match_indices('/').any(|(i, _)| gone.contains(&p[..i]))).collect();
    if !stuck.is_empty() { return Err(no(tr!("{} 未暂存，且占用了已提交文件的位置，贮藏后无法恢复。请先暂存", some(&stuck)))); }
    // It would be back with the rest.
    if let Some(f) = was.files.iter().find(|f| f.how == How::Gone && was.staged.iter().any(|s| s.path == f.path && matches!(s.how, How::New | How::Moved))) { return Err(no(tr!("{} 暂存后已被删除，请先取消暂存", shown(&f.path)))); }
    // This makes what `git stash` makes. But that one deletes what others write in the meantime, and this only what it has seen to be in there.
    let (own, new) = (Tmp(at.with_file_name("index.next")), Tmp(at.with_file_name("index.new")));
    twin(&at, &own.0).map_err(no)?;
    let put = |to: &Tmp, how: &[&str], v: Vec<&String>| apart(root, &to.0, &[&["update-index"], how, &["-z", "--stdin"]].concat(), Some(&listing(v)));
    let add = |to: &Tmp, fresh: bool| put(to, &["--add", "--remove", "--replace"], was.files.iter().filter(ours).filter(|f| f.fresh == fresh && f.how != How::Gone).map(|f| &f.path).collect());
    let gone = was.files.iter().filter(ours).filter_map(|f| if f.how == How::Gone { Some(&f.path) } else { f.was.as_ref().filter(|p| std::fs::symlink_metadata(root.join(os(p))).is_err()) }).collect();
    let tree = |of: &Tmp| apart(root, &of.0, &["write-tree"], None).map(|o| say(&o));
    let of = |f: &str| git(root, true, &["log", "-1", "--no-show-signature", "--encoding=UTF-8", f], None).map(|o| say(&o)).map_err(no);
    let on = format!("{}: ", if was.branch.is_empty() { "(no branch)" } else { &was.branch });
    let (last, bare, text) = (on.clone() + &of("--format=%h %s")?, of("--format=%T")?, text.trim());
    let text = if text.is_empty() { format!("WIP on {last}") } else { format!("On {on}{text}") };
    let (id, all) = (|| {
        let staged = tree(&own)?;
        put(&own, &["--force-remove"], gone)?;
        add(&own, false)?;
        let files = tree(&own)?;
        add(&own, true)?;
        let all = tree(&own)?;
        if [&staged, &all].iter().all(|t| **t == bare) { return Err(tr("无可贮藏的更改").into()); }
        let mut on = vec![was.head.clone(), aside(root, &staged, &[&was.head], &format!("index on {last}"))?];
        if v.iter().any(|f| f.fresh) { add(&new, true)?; on.push(aside(root, &tree(&new)?, &[], &format!("untracked files on {last}"))?); }
        let id = aside(root, &files, &on.iter().map(|p| &**p).collect::<Vec<_>>(), &text)?;
        git(root, false, &["stash", "store", "--quiet", &format!("--message={text}"), &id], None)?;
        Ok((id, all))
    })().map_err(|e: String| no(brief(&e)))?;
    if let Err(e) = apart(root, &own.0, &["read-tree", "-m", "-u", &all, &was.head], None) { return Err(match raced(&e) { Some(e) => { forget(root, &id).ok(); no(e) } None => tr!("已贮藏，但本地更改未清理完：{}", brief(&e)) }); }
    std::fs::rename(&own.0, &at).map_err(|e| tr!("已贮藏，但本地更改未清理完：{}", brief(&e.to_string())))?;
    Ok(tr!("已贮藏 {} 个文件的更改", v.iter().map(|f| &f.path).collect::<HashSet<_>>().len()))
}
/// Where it is in the list now, as git takes it.
fn nth(root: &Path, id: &str) -> Result<String, String> { stashes(root).iter().position(|s| s.id == id).map(|i| format!("stash@{{{i}}}")).ok_or_else(|| tr("贮藏不存在").into()) }
/// Where the files are that git didn't know when this was put aside, if there were any.
pub fn fresh(root: &Path, id: &str) -> Option<String> { git(root, true, &["rev-parse", "--verify", "--quiet", &format!("{id}^3")], None).ok().map(|o| say(&o)) }
/// Has back what was put aside. It's found out before whether that can be, and if it can't, nothing is touched and it's still there.
fn unstash(root: &Path, id: &str, drop: bool) -> Result<String, String> {
    let no = |e: String| tr!("应用贮藏失败：{}", e);
    nth(root, id).map_err(no)?;
    let was = free(root).map_err(no)?;
    if was.unborn { return Err(no(tr("尚无提交").into())); }
    // Git puts it together with what's prepared, or else the last commit.
    let ours = if was.staged.is_empty() { "HEAD".to_owned() } else {
        let tree = say(&git(root, false, &["write-tree"], None).map_err(no)?);
        aside(root, &tree, &["HEAD"], "-").map_err(no)?
    };
    let (tree, v) = clash(root, Some(&format!("{id}^1")), &ours, id).map_err(no)?;
    if !v.is_empty() { return Err(tr!("应用贮藏失败：与本地内容有冲突，本地内容未改变，贮藏仍然保留。冲突文件：{}", some(&v))); }
    let list = |a: &[&str]| git(root, true, a, None).map(|o| names(&o).into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>());
    let known: HashSet<String> = list(&["ls-files", "-z"])?.into_iter().collect();
    // It would say so itself, but not before the files are back that it didn't know.
    let (come, new) = differ(root, &ours, &tree)?;
    let staged = |p: &str| was.staged.iter().any(|f| f.path == p) && !was.files.iter().any(|f| f.path == p);
    let v: Vec<&str> = crossing(root, &was, &come, true).into_iter().filter(|p| !come.iter().any(|c| c == p) || !staged(p)).collect();
    if !v.is_empty() { return Err(no(tr!("{} 的更改尚未提交，与贮藏中的内容冲突", some(&v)))); }
    let mut over = in_the_way(root, &come, &known);
    if let Some(c) = fresh(root, id) {
        // A folder may go before that, if all that's in it does.
        let goes: HashSet<String> = come.iter().filter(|p| !new.contains(p)).cloned().collect();
        over.extend(in_the_way(root, &list(&["ls-tree", "-r", "--name-only", "-z", &c])?, &goes));
    }
    if !over.is_empty() { return Err(no(tr!("{} 在本地已存在，应用贮藏会将其覆盖。请先移走", some(&over)))); }
    // What was prepared is prepared again, if that doesn't get in the way of what is now. It's nowhere but in there if the file itself was another one by then.
    let (staged, since) = (differ(root, &format!("{id}^1"), &format!("{id}^2")).map_err(no)?.0, differ(root, &format!("{id}^2"), id).map_err(no)?.0);
    let act = |more: &[&str]| plainly(root, &[&["-c", "submodule.recurse=false", "stash", "apply", "--quiet"], more, &[id]].concat());
    let both = (!staged.is_empty() && was.staged.is_empty()).then(|| act(&["--index"])).filter(|d| !d.as_ref().is_err_and(|e| e.contains("without --index") || e.contains("onflicts in index")));
    let lost: Vec<&String> = if both.is_some() { vec![] } else { staged.iter().filter(|p| since.contains(p)).collect() };
    let done = both.unwrap_or_else(|| act(&[]));
    let now = match (basis(root), &done) {
        (Ok(n), _) => n,
        // It's kept, as nobody knows what has come of it.
        (Err(e), Ok(_)) => return Ok(tr!("已应用贮藏，但无法读取仓库的状态，贮藏仍然保留：{}", e)),
        (Err(_), Err(e)) => return Err(tr!("应用贮藏失败：{}。无法确认是否已写入部分内容，贮藏仍然保留，请查看更改", brief(e))),
    };
    if let Some(h) = now.held() { return Err(tr!("应用贮藏失败：{}。贮藏仍然保留", h)); }
    done.map_err(|e| if now.whole() == was.whole() { no(brief(&e)) } else { tr!("贮藏仅部分应用：{}。贮藏仍然保留，请查看更改", brief(&e)) })?;
    if !lost.is_empty() { return Ok(tr!("已应用贮藏，但 {} 的暂存状态未能恢复，贮藏仍然保留", some(&lost))); }
    if !drop { return Ok(tr("已应用贮藏").into()); }
    forget(root, id).map(|_| tr("已应用并删除贮藏").into()).map_err(|e| tr!("已应用贮藏，但未能删除：{}", e))
}
fn forget(root: &Path, id: &str) -> Result<(), String> {
    for _ in 0..5 {
        let at = nth(root, id)?;
        match take_off(root, &at, id) { Ok(true) => return Ok(()), Ok(false) => {} Err(e) => if nth(root, id)? == at { return Err(e); } }
    }
    Err(tr("贮藏列表持续变化，请重试").into())
}
/// Git only takes the place in the list, and someone else may have put another one there by now. That one is put back then, and false comes.
fn take_off(root: &Path, at: &str, id: &str) -> Result<bool, String> {
    let said = say(&plainly(root, &["stash", "drop", at]).map_err(|e| brief(&e))?);
    let Some(other) = said.rsplit_once('(').map(|s| s.1.trim_end_matches(')')).filter(|o| *o != id) else { return Ok(true) };
    let text = say(&git(root, true, &["log", "-1", "--no-show-signature", "--encoding=UTF-8", "--format=%s", other], None).unwrap_or_default());
    git(root, false, &["stash", "store", "--quiet", &format!("--message={text}"), other], None).map_err(|e| tr!("误删了另一个贮藏，请在终端中运行 git stash store {} 找回。{}", other, e))?;
    Ok(false)
}
/// What would be lost if these were written, other than what's `ours`.
fn in_the_way(root: &Path, come: &[String], ours: &HashSet<String>) -> Vec<String> {
    let mut out = vec![];
    for p in come.iter().filter(|p| !ours.contains(*p)) {
        // Something that isn't a folder where one has to be, or anything where the file goes.
        let above = p.match_indices('/').map(|(i, _)| &p[..i]).find(|a| std::fs::symlink_metadata(root.join(os(a))).is_ok_and(|m| !m.is_dir()));
        if let Some(a) = above { if !ours.contains(a) && !out.iter().any(|o| o == a) { out.push(a.to_owned()); } continue; }
        let at = root.join(os(p));
        let Ok(m) = std::fs::symlink_metadata(&at) else { continue };
        if !m.is_dir() || holds(&at, &ours.iter().filter(|o| o.starts_with(&format!("{p}/"))).map(|o| root.join(os(o))).collect()) { out.push(p.clone()); }
    }
    out
}
/// Pulls if the branch follows one, and then pushes to where the user has said yes to, if there was something to push. `r` is what they have seen, and nothing else goes along but what the pull has made of it.
fn sync(root: &Path, r: &Repo, g: Option<&Goal>, stop: &Stop) -> Vec<Did> {
    let got = match r.upstream.as_ref().map(|_| pull(root, r, None, stop)) { Some(Err(e)) => return vec![Did::Moved, Did::Bad(if g.is_some() { tr!("{}。未推送", e) } else { e })], Some(Ok(t)) => t, None => None };
    let (got, id) = got.map_or((None, r.head.clone()), |(s, id)| (Some(s), id));
    let sent = g.map_or(Ok(None), |g| push(root, g, &id, stop));
    vec![Did::Moved, match (got, sent) { (Some(g), Ok(Some(t))) => Did::Said(tr!("{}，已推送到 {}", g, t)), (None, Ok(Some(t))) => Did::Said(tr!("已推送到 {}", t)), (g, Ok(None)) => Did::Said(g.unwrap_or_else(|| tr("已是最新").into())), (Some(g), Err(e)) => Did::Bad(tr!("{}。{}", g, e)), (None, Err(e)) => Did::Bad(e) }]
}
/// `r` is what the user has seen.
fn run(root: &Path, r: &Repo, op: &Op, stop: &Stop) -> Result<Vec<Did>, String> {
    same(root, r, op)?;
    let act = |a: &[&str], i: Option<&[u8]>| git(root, false, a, i);
    if matches!(op, Op::Stage(_) | Op::Unstage(_)) { free(root)?; }
    let said = |s: String| Ok(vec![Did::Said(s)]);
    let changed = |s: String| Ok(vec![Did::Moved, Did::Said(s)]);
    // What comes from a remote goes into the branch that the user has seen.
    let now = || {
        let n = free(root).map_err(|e| tr!("拉取失败：{}", e))?;
        if n.branch != r.branch { return Err(tr!("拉取失败：{}", moved(&n, &r.branch).unwrap_or_else(|| tr("当前不在分支上").into()))); }
        if let Some(u) = n.upstream.as_ref().filter(|u| r.upstream.as_ref() != Some(u)) { return Err(tr!("拉取失败：{} 现在跟踪 {}，请重新确认", n.branch, u)); }
        Ok(n)
    };
    match op {
        Op::Stage(v) => stage(root, v).map(|_| vec![]),
        Op::Unstage(v) => take_back(root, v).map(|_| vec![]),
        Op::Commit { text, all, seen, amend, on, then } => {
            // It's no use to commit first and find out then.
            if let Then::Push(g) | Then::Sync(g) = then { still_so(root, g, &g.head).map_err(|e| tr!("提交失败：{}", e))?; }
            let text = text.trim();
            let (did, id) = commit(root, text, all.as_deref(), seen, amend.as_deref(), on)?;
            let done = Did::Committed(text.into());
            if *then == Then::Nothing { return Ok(vec![done, Did::Said(did)]); }
            let id = match id { Ok(id) => id, Err(e) => return Ok(vec![done, Did::Bad(tr!("{}。推送失败：{}", did, e))]) };
            // Said while it was committing: that's done, and the rest isn't.
            if stop.asked() { return Ok(vec![done, Did::Said(tr!("{}。{}", did, tr("已取消，未推送")))]); }
            let after = match then {
                Then::Sync(g) => { let mut v = still_so(root, g, &id).map_or_else(|e| vec![Did::Bad(tr!("推送失败：{}", e))], |r| sync(root, &r, Some(g), stop)); for d in &mut v { if let Did::Said(s) | Did::Bad(s) = d { *s = tr!("{}。{}", did, s); } } v.insert(0, done); return Ok(v); }
                Then::Push(g) => push(root, g, &id, stop).map(|t| t.map_or(did.clone(), |t| tr!("{}，已推送到 {}", did, t))).map_err(|e| tr!("{}。{}", did, e)),
                Then::Nothing => Ok(did),
            };
            Ok(vec![done, after.map_or_else(Did::Bad, Did::Said)])
        }
        Op::Push(g) => push(root, g, &g.head, stop)?.map_or(Err(tr("无可推送的提交").into()), |t| said(tr!("已推送到 {}", t))),
        // Files may be others now even if it didn't end well.
        Op::Pull(how) => { let r = now()?; Ok(vec![Did::Moved, pull(root, &r, *how, stop).map_or_else(Did::Bad, |t| Did::Said(t.map_or_else(|| tr("已是最新").into(), |t| t.0)))]) }
        Op::Sync(g) => { let r = g.as_ref().map(|g| still_so(root, g, &g.head).map_err(|e| tr!("同步失败：{}", e))).transpose()?; let n = now()?; Ok(sync(root, &r.unwrap_or(n), g.as_ref(), stop)) }
        Op::Fetch => {
            let Some(first) = r.remotes.first() else { return Err(tr("获取失败：未添加远程仓库").into()) };
            let mut a = vec!["fetch"];
            // Without a branch to follow it asks `origin`, which there may not be.
            if r.upstream.is_none() && !r.remotes.iter().any(|m| m == "origin") { a.push(first); }
            afar(root, &a, stop).map_err(|e| if stop.asked() { tr("已取消获取").into() } else { tr!("获取失败：{}", astray(&e)) })?;
            let n = if r.upstream.is_some() && !r.unborn { many(root, &["HEAD..@{upstream}"]) } else { 0 };
            // Whoever asks for this wants to see how it is now, all of it.
            changed(if n > 0 { tr!("已获取，有 {} 个提交可拉取", n) } else { tr("已获取").into() })
        }
        Op::Undo(id) => {
            let n = free(root).map_err(|e| tr!("撤销失败：{}", e))?;
            if n.branch != r.branch { return Err(tr!("撤销失败：{}", moved(&n, &r.branch).unwrap_or_else(|| tr("当前不在分支上").into()))); }
            mine(root, &n, id, true)?;
            let v = say(&git(root, true, &["rev-list", "--parents", "-n1", id], None)?);
            let before = match v.split(' ').collect::<Vec<_>>()[..] { [_, p] => p.to_owned(), [_, _, _, ..] => return Err(tr("上次提交是合并提交，无法撤销").into()), _ => return Err(tr("这是首次提交，无法撤销").into()) };
            let text = message(root, id)?;
            // Only if it's still that one, which git makes sure of itself.
            act(&["update-ref", "-m", "reset: moving to HEAD~1", "HEAD", &before, id], None).map_err(|e| if head(root) != *id { other(root, true) } else { e })?;
            act(&["update-ref", "ORIG_HEAD", id], None).ok();
            let (long, done) = (text.len() > LONG, tr("已撤销上次提交，其中的更改已保留为暂存状态"));
            Ok(if long { vec![Did::Moved, Did::Said(done.into())] } else { vec![Did::Back(text), Did::Moved, Did::Said(done.into())] })
        }
        Op::Message(id) => { let t = message(root, id)?; if t.len() > LONG { Err(tr("上次的提交说明过长，请在终端中修改").into()) } else { Ok(vec![Did::Says(id.clone(), t)]) } }
        Op::Switch(b) => {
            let here = r.branches.contains(b);
            let on = if here { b.as_str() } else { b.split_once('/').map_or(b.as_str(), |b| b.1) };
            let note = switch(root, b, on, Some(&format!("refs/{}/{b}", if here { "heads" } else { "remotes" })), &["switch", "--no-overwrite-ignore", if here { "--no-guess" } else { "--track" }, b])?;
            changed(tr!("已切换到 {}", on) + &note)
        }
        Op::Branch(b) | Op::BranchAt(b, _) => {
            act(&["check-ref-format", "--branch", b], None).map_err(|_| tr("分支名称无效").to_owned())?;
            let at = if let Op::BranchAt(_, at) = op { Some(&**at) } else { None };
            changed(tr!("已新建分支 {}", b) + &switch(root, b, b, at, &[&["switch", "--no-overwrite-ignore", "--no-track", "--create", b], at.as_slice()].concat())?)
        }
        // Files may be others for a while, even if nothing comes of it.
        Op::Rebase(b) => Ok(vec![Did::Moved, rebase(root, r, b).map_or_else(Did::Bad, Did::Said)]),
        Op::Stash(t) => Ok(vec![Did::Moved, stash(root, r, t).map_or_else(Did::Bad, Did::Said)]),
        Op::Unstash(id, drop) => Ok(vec![Did::Moved, unstash(root, id, *drop).map_or_else(Did::Bad, Did::Said)]),
        Op::Forget(id) => { forget(root, id).map_err(|e| tr!("删除贮藏失败：{}", e))?; said(tr("已删除贮藏").into()) }
        Op::Drop(v) => changed(toss(root, v)?),
        Op::Init => { act(&["init", "--quiet"], None)?; said(tr("已初始化 Git 仓库").into()) }
        Op::Words { agent, model } => {
            let (staged, files) = if r.staged.is_empty() { (false, &r.files) } else { (true, &r.staged) };
            if files.is_empty() { return Err(tr("无更改，无法生成提交说明").into()); }
            let mut d = String::new();
            // One may have been given another name, or copied, without git telling so.
            let shut = hidden(root, files, staged);
            let last: Vec<&str> = r.log.iter().take(8).map(|c| c.title.as_str()).collect();
            // What may be a secret isn't told to anybody.
            for f in files {
                d += &format!("\n### {} {}\n", f.how.letter(), shown(&f.path));
                if hushed(f) { continue; }
                let hunks = diff(root, f, &Of { commit: None, staged, path: f.path.clone() }).hunks;
                if !shut.is_empty() && hunks.iter().flat_map(|h| &h.lines).any(|l| shut.contains(l.2.trim())) { continue; }
                for h in hunks { d += &format!("@@ {} {}\n", h.at, h.about); for (c, _, l) in h.lines { d.push(c); d += &l; d.push('\n'); } if d.len() > ENOUGH { break; } }
                if d.len() > ENOUGH { let mut n = ENOUGH; while !d.is_char_boundary(n) { n -= 1; } d.truncate(n); d += "\n（后面省略）\n"; break; }
            }
            let ask = format!("为下面的改动写一条 git 提交说明。只输出说明本身，不要引号、代码块和解释。第一行不超过 60 个字；改动多时空一行再列出要点。语言和格式照最近的提交。\n\n最近的提交：\n{}\n\n改动：\n{d}", if last.is_empty() { "（还没有，用中文）".into() } else { last.join("\n") });
            let mut c = Command::new(agent);
            c.current_dir(root).args(["ask", "--bare", "--ephemeral", "--timeout", "90s", "--system-prompt", ""]);
            if !model.is_empty() { c.args(["--model", model]); }
            let o = watched(c, Some(ask.as_bytes()), Some(stop)).map_err(|e| if stop.asked() { tr("已取消").into() } else { brief(&e) })?.0;
            let t = say(&o);
            let t = t.trim().trim_matches('`').trim();
            if t.is_empty() { Err(tr("未能生成提交说明").into()) } else { Ok(vec![Did::Words(t.into())]) }
        }
    }
}
/// The lines in those of the files that nobody is told of, as they were and as they are. Short ones are in many files.
fn hidden(root: &Path, files: &[File], staged: bool) -> HashSet<String> {
    let mut out = HashSet::new();
    for f in files.iter().filter(|f| hushed(f)) {
        let kept = |side: &str, p: &str| git(root, true, &["cat-file", "blob", &format!("{side}{p}")], None).unwrap_or_default();
        let was = if f.how == How::New { vec![] } else { kept(if staged { "HEAD:" } else { ":" }, f.was.as_ref().unwrap_or(&f.path)) };
        let is = if f.how == How::Gone { vec![] } else if staged { kept(":", &f.path) } else { std::fs::symlink_metadata(f.at(root)).ok().filter(|m| m.is_file() && m.len() <= MOST as u64).and_then(|_| std::fs::read(f.at(root)).ok()).unwrap_or_default() };
        for d in [was, is] { out.extend(String::from_utf8_lossy(&d).lines().map(|l| line(l).trim().to_owned()).filter(|l| l.len() >= 6)); }
    }
    out
}
/// All that a commit says.
fn message(root: &Path, id: &str) -> Result<String, String> { Ok(clean(&say(&git(root, true, &["log", "-1", "--no-show-signature", "--encoding=UTF-8", "--format=%B", id], None)?)).trim().into()) }
/// A longer message isn't written anew here.
const LONG: usize = 64 << 10;
/// More of the changes than this isn't given to the AI.
const ENOUGH: usize = 60_000;
/// Something that git reads from a file, as what it's given to read is a list of files. It's gone with this.
struct Tmp(PathBuf);
impl Drop for Tmp { fn drop(&mut self) { std::fs::remove_file(&self.0).ok(); } }
fn tmp(s: &str) -> Result<Tmp, String> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let d = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let p = d.join(format!("mi-agent-desktop-{}-{}", std::process::id(), NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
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
        Place(d.canonicalize().unwrap())
    }
    fn sh(d: &Path, c: &str) -> String {
        let o = Command::new("sh").arg("-ec").arg(c).current_dir(d).env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null").output().unwrap();
        assert!(o.status.success(), "{c}: {}", String::from_utf8_lossy(&o.stderr));
        say(&o.stdout)
    }
    const ME: &str = "git config user.name T; git config user.email t@t; git config commit.gpgsign false";
    fn begin(d: &Path) { sh(d, &format!("git init -q -b main; {ME}; printf '1\\n2\\n3\\n' > a/x; printf 'one\\n' > '一 个.txt'; printf 'k\\n' > keep; git add .; git commit -qm '开始'")); }
    /// A bare repository that `main` is pushed to, and someone else who works with it: both are beside the folder's own files.
    fn shared(d: &Path) { begin(d); sh(d, &format!("printf 'far.git\\nother\\n' > .git/info/exclude; git init -q --bare -b main far.git; git remote add origin \"$PWD/far.git\"; git push -q -u origin main; git clone -q far.git other; cd other; {ME}")); }
    fn act(g: &mut Git, op: Op) -> Result<(), &'static str> { if let Some(b) = g.busy { return Err(b); } g.act(g.site().unwrap(), op) }
    fn find(d: &Path, wide: bool, most: usize) -> Found { super::find(d, wide, most, &Known::default()) }
    fn run(d: &Path, r: &Repo, op: &Op) -> Result<Vec<Did>, String> { super::run(d, r, op, &Stop::default()) }
    fn seen(d: &Path, wide: bool, most: usize) -> Repo { match find(&d.join("a"), wide, most) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") } }
    fn at(d: &Path) -> Repo { seen(d, false, COMMITS) }
    fn go(d: &Path, op: Op) -> Result<Vec<Did>, String> { run(d, &at(d), &op) }
    /// What was said when it went well.
    fn ok(d: &Path, op: Op) -> String { match go(d, op).unwrap().pop() { Some(Did::Said(s)) => s, None => String::new(), x => panic!("{x:?}") } }
    fn bad(d: &Path, op: Op) -> String { match go(d, op) { Err(e) => e, Ok(mut v) => match v.pop() { Some(Did::Bad(s)) => s, x => panic!("{x:?}") } } }
    /// What's done with the repository as it is now.
    fn to(d: &Path) -> Option<(u32, String, bool)> { at(d).pushes().map(|(n, g)| (n, g.said(), g.is_new())) }
    fn push(d: &Path) -> Op { Op::Push(at(d).goal.unwrap()) }
    fn sync(d: &Path) -> Op { Op::Sync(at(d).pushes().map(|p| p.1.clone())) }
    fn undo(d: &Path) -> Op { Op::Undo(at(d).head) }
    fn commits(d: &Path, text: &str, all: Option<Vec<File>>) -> Op { Op::Commit { text: text.into(), all, seen: at(d).staged, amend: None, on: at(d).branch, then: Then::Nothing } }
    fn amends(d: &Path, text: &str, all: Option<Vec<File>>) -> Op { Op::Commit { text: text.into(), all, seen: at(d).staged, amend: Some(at(d).head), on: at(d).branch, then: Then::Nothing } }
    fn one(v: &[File], n: &str) -> File { v.iter().find(|f| f.path == n).unwrap_or_else(|| panic!("{n} in {v:?}")).clone() }
    fn names(v: &[File]) -> String { v.iter().map(|f| format!("{}{}", f.how.letter(), f.path)).collect::<Vec<_>>().join(" ") }
    fn short(d: &Path) -> String { sh(d, "git -c core.quotepath=off status --porcelain") }
    fn changed(d: &Path, f: &File, staged: bool) -> Vec<(char, u32, String)> { diff(d, f, &Of { commit: None, staged, path: f.path.clone() }).hunks.into_iter().flat_map(|h| h.lines).collect() }

    #[test]
    fn finds_what_has_changed() {
        let p = place("find");
        let d = &p.0;
        assert_eq!(find(d, false, 9), Found::None);
        begin(d);
        let r = at(d);
        assert_eq!((r.files.len() + r.staged.len(), &*r.branch, r.log.len(), to(d), &r.head, r.midst), (0, "main", 1, None, &r.log[0].id, None));
        sh(d, "printf '1\\n二\\n3\\n4' > a/x; printf 'a\\nb' > '新 文件'; git mv '一 个.txt' '两 个.txt'; rm keep; printf 'x\\0y' > bin; printf 'k' > .env");
        let r = at(d);
        let v: Vec<_> = r.files.iter().map(|f| (f.path.as_str(), f.how, f.fresh, f.lines)).collect();
        assert_eq!(v, [(".env", How::New, true, Some((1, 0))), ("a/x", How::Changed, false, Some((2, 1))), ("bin", How::New, true, None), ("keep", How::Gone, false, Some((0, 1))), ("新 文件", How::New, true, Some((2, 0)))]);
        assert_eq!(r.staged, [File { path: "两 个.txt".into(), was: Some("一 个.txt".into()), how: How::Moved, fresh: false, lines: Some((0, 0)), mark: r.staged[0].mark }]);
        assert_eq!(changed(d, &r.files[1], false), [(' ', 1, "1".into()), ('-', 2, "2".into()), ('+', 2, "二".into()), (' ', 3, "3".into()), ('+', 4, "4".into())]);
        assert_eq!(diff(d, &r.files[2], &Of { path: "bin".into(), ..Of::default() }).note, Some("不是文本文件"));
        assert_eq!((changed(d, &r.files[4], false).len(), changed(d, &r.files[3], false)), (2, vec![('-', 1, "k".into())]));
        assert!(secret("a/.env") && !secret("a/.env.example") && !secret("b/x.rs"));
        assert_eq!(Git::risky(&r.files), [".env"]);
        assert!(all(&r).starts_with("## 已暂存\n\n") && all(&r).contains("## 未暂存") && all(&r).contains("一 个.txt → 两 个.txt"), "{}", all(&r));
    }
    #[test]
    fn both_sides_of_a_file() {
        let p = place("sides");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\n二\\n3\\n' > a/x; git add a/x; printf '1\\n二\\n3\\n4\\n5\\n' > a/x; git mv keep kept; printf 'more\\n' >> kept; git rm -q --cached '一 个.txt'");
        let r = at(d);
        assert_eq!((names(&r.staged), names(&r.files)), ("Ma/x Rkept D一 个.txt".into(), "Ma/x Mkept A一 个.txt".into()));
        assert_eq!((r.staged[0].lines, r.files[0].lines, r.files[1].lines, &r.files[1].was), (Some((1, 1)), Some((2, 0)), Some((1, 0)), &None));
        assert_eq!(changed(d, &r.staged[0], true).iter().filter(|l| l.0 != ' ').cloned().collect::<Vec<_>>(), [('-', 2, "2".into()), ('+', 2, "二".into())]);
        assert_eq!(changed(d, &r.files[0], false).iter().filter(|l| l.0 != ' ').cloned().collect::<Vec<_>>(), [('+', 4, "4".into()), ('+', 5, "5".into())]);
        // Taking it back, of one that was given a new name too.
        go(d, Op::Unstage(vec![r.staged[1].clone()])).unwrap();
        assert_eq!(names(&at(d).staged), "Ma/x D一 个.txt");
        assert_eq!(names(&at(d).files), "Ma/x Dkeep Akept A一 个.txt");
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!((names(&at(d).staged), sh(d, "cat a/x | tail -n 1")), ("".into(), "5".into()));
        // Prepared with both names it's one file again.
        let r = at(d);
        go(d, Op::Stage(r.files.clone())).unwrap();
        assert_eq!((names(&at(d).staged), at(d).files.len()), ("Ma/x Dkeep Akept".into(), 0));
        let git = Git { found: Some(Found::Repo(Arc::new(at(d)))), ..Git::new(None) };
        assert!(git.file(&Of { commit: None, staged: true, path: "a/x".into() }).is_some() && git.file(&Of { path: "a/x".into(), ..Of::default() }).is_none());
    }
    #[test]
    fn odd_names() {
        let p = place("odd");
        let d = &p.0;
        begin(d);
        let all = ["-x", " a", "中文", "new\nline", "tab\there", "*", ":(top)q", "\"quoted\"", "back\\slash", "end "];
        for n in all { std::fs::write(d.join(n), "1\n").unwrap(); }
        let r = at(d);
        assert_eq!(r.files.len(), all.len());
        for n in all { assert_eq!(changed(d, &one(&r.files, n), false), [('+', 1, "1".into())], "{n}"); }
        go(d, Op::Stage(vec![one(&r.files, "*")])).unwrap();
        assert_eq!(names(&at(d).staged), "A*");
        go(d, Op::Stage(r.files.clone())).unwrap();
        for n in all { assert_eq!(changed(d, &one(&at(d).staged, n), true), [('+', 1, "1".into())], "{n}"); }
        go(d, Op::Unstage(vec![one(&at(d).staged, "*")])).unwrap();
        assert_eq!((at(d).staged.len(), names(&at(d).files)), (all.len() - 1, "A*".into()));
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!(ok(d, commits(d, "odd", Some(at(d).files))), "已提交 10 个文件");
        let r = at(d);
        assert_eq!(inside(d, &r.head).unwrap().len(), all.len());
        for n in all { std::fs::write(d.join(n), "1\n2\n").unwrap(); assert_eq!(diff(d, &one(&inside(d, &r.head).unwrap(), n), &Of { commit: Some(r.head.clone()), staged: false, path: n.into() }).hunks.len(), 1); }
        assert_eq!(ok(d, Op::Drop(at(d).files)), "已放弃更改");
        assert_eq!((at(d).files.len(), std::fs::read_to_string(d.join("new\nline")).unwrap()), (0, "1\n".into()));
        std::fs::remove_file(d.join(" a")).unwrap();
        go(d, Op::Stage(at(d).files)).unwrap();
        assert_eq!(names(&at(d).staged), "D a");
    }
    #[test]
    fn a_folder_in_the_place_of_a_file() {
        let p = place("place");
        let d = &p.0;
        begin(d);
        sh(d, "rm keep; mkdir keep; echo 1 > keep/one; echo 2 > keep/two; rm -r a; echo f > a");
        let r = match find(d, false, 9) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") };
        assert_eq!(names(&r.files), "Aa Da/x Dkeep Akeep/one Akeep/two");
        // What's there now would be gone without the bin.
        assert_eq!(run(d, &r, &Op::Drop(vec![one(&r.files, "keep")])).unwrap_err(), "恢复失败：keep 现在是目录");
        assert_eq!(run(d, &r, &Op::Drop(vec![one(&r.files, "a/x")])).unwrap_err(), "未恢复 a/x：a 现在不是目录");
        assert_eq!(sh(d, "cat a keep/one keep/two"), "f\n1\n2");
        // Only what's meant is prepared.
        run(d, &r, &Op::Stage(vec![one(&r.files, "keep")])).unwrap();
        assert_eq!(sh(d, "git diff --cached --name-status"), "D\tkeep");
        run(d, &r, &Op::Drop(vec![one(&r.files, "a"), one(&r.files, "a/x")])).unwrap();
        assert_eq!(sh(d, "cat a/x; git status --porcelain"), "1\n2\n3\nD  keep\n?? keep/");
    }
    #[test]
    fn commits_what_is_prepared() {
        let p = place("commit");
        let d = &p.0;
        begin(d);
        assert_eq!((bad(d, commits(d, "x", None)), bad(d, commits(d, " ", None))), ("无暂存的更改".into(), "请先填写提交说明".into()));
        sh(d, "printf '9\\n' > a/x; git add a/x; printf '10\\n' > a/x; printf 'n\\n' > new; rm keep");
        assert_eq!(ok(d, commits(d, "# 说明\n\n- 一\n\n  二  \n", None)), "已提交 1 个文件");
        assert_eq!((sh(d, "git show --format=%B --name-only HEAD"), short(d)), ("# 说明\n\n- 一\n\n  二\n\n\na/x".into(), " M a/x\n D keep\n?? new".into()));
        let c = at(d).log[0].clone();
        assert_eq!((&*c.title, &*c.body, &*c.who, &*c.mail, c.parents.len(), &c.refs[..], c.here), ("# 说明", "- 一\n\n  二", "T", "t@t", 1, &[Ref { kind: RefKind::Now, name: "main".into() }][..], true));
        // Everything is only what was seen. What someone else has prepared since doesn't come along, and stays as it is.
        let op = commits(d, "二", Some(at(d).files));
        sh(d, "printf '11\\n' > a/x; git add a/x; printf '12\\n' > a/x");
        let was = (short(d), sh(d, "git diff --cached; git diff"));
        assert_eq!(bad(d, op), "提交失败：a/x 已被其他程序暂存，请重新确认要提交的内容");
        assert_eq!(((short(d), sh(d, "git diff --cached; git diff")), sh(d, "git log -1 --format=%s")), (was, "# 说明".into()));
        sh(d, "git reset -q");
        assert_eq!(ok(d, commits(d, "二", Some(at(d).files))), "已提交 3 个文件");
        assert_eq!(short(d), "");
        sh(d, "yes 很长的一行 | head -n 2000 > ../$(basename $PWD)-m; git commit -q --allow-empty -m long -F ../$(basename $PWD)-m 2>/dev/null || (echo 标题; echo; cat ../$(basename $PWD)-m) | git commit -q --allow-empty -F -; rm ../$(basename $PWD)-m");
        assert!((BODY - 3..=BODY).contains(&at(d).log[0].body.len()));
    }
    #[test]
    fn a_hook_that_fails_leaves_everything_as_it_was() {
        let p = place("hook");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\nA\\nB\\n' > a/x; echo z > z; mv keep kept; rm '一 个.txt'; echo t > told; git add -N told; printf '#!/bin/sh\\necho 不行 >&2; exit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit");
        let was = (short(d), sh(d, "git diff --cached; git diff"));
        assert_eq!(bad(d, commits(d, "x", Some(at(d).files))), "提交失败：不行");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        assert_eq!(bad(d, amends(d, "", Some(at(d).files))), "提交失败：不行");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        sh(d, "git add z");
        assert_eq!(bad(d, commits(d, "x", None)), "提交失败：不行");
        sh(d, "git reset -q z");
        // Nor is there anything of it if git doesn't know who it is.
        sh(d, "rm .git/hooks/pre-commit; git config --unset user.name; git config --unset user.email; git config user.useConfigOnly true");
        assert_eq!(bad(d, commits(d, "x", Some(at(d).files))), "提交失败：未设置 Git 用户信息，请先设置 user.name 和 user.email");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        sh(d, "touch .git/index.lock");
        assert!(bad(d, Op::Stage(at(d).files)).starts_with("另一个 Git 正在使用此仓库"));
    }
    #[test]
    fn before_the_first_commit() {
        let p = place("first");
        let d = &p.0;
        run(d, &Repo::default(), &Op::Init).unwrap();
        sh(d, &format!("git symbolic-ref HEAD refs/heads/main; {ME}; echo a > f; echo b > g; git add g; echo c >> g"));
        let r = at(d);
        assert!(r.unborn && r.head.is_empty() && r.log.is_empty() && !r.more && seen(d, true, 9).log.is_empty());
        assert_eq!((names(&r.staged), names(&r.files), r.staged[0].lines, r.files[1].lines), ("Ag".into(), "Af Mg".into(), Some((1, 0)), Some((1, 0))));
        assert_eq!((changed(d, &r.staged[0], true).len(), changed(d, &r.files[1], false).len(), changed(d, &r.files[0], false).len()), (1, 2, 1));
        go(d, Op::Unstage(r.staged)).unwrap();
        assert_eq!((names(&at(d).staged), names(&at(d).files), sh(d, "cat g")), ("".into(), "Af Ag".into(), "b\nc".into()));
        assert_eq!((bad(d, undo(d)), bad(d, amends(d, "x", None)), at(d).stuck()), ("尚无提交".into(), "尚无提交".into(), "推送失败：尚无提交"));
        sh(d, "git reset -q; printf '#!/bin/sh\\nexit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit");
        go(d, commits(d, "一", Some(at(d).files))).unwrap_err();
        assert_eq!((names(&at(d).staged), names(&at(d).files)), ("".into(), "Af Ag".into()));
        sh(d, "rm .git/hooks/pre-commit");
        assert_eq!(ok(d, commits(d, "一", Some(at(d).files))), "已提交 2 个文件");
        assert_eq!(bad(d, undo(d)), "这是首次提交，无法撤销");
        // The first one of all can be read like the others.
        let id = at(d).head;
        assert_eq!((inside(d, &id).unwrap().len(), sums(d, &[id.clone()])[&id]), (2, (2, 3, 0)));
        assert_eq!(ok(d, amends(d, "二", None)), "已修补上次提交");
        assert_eq!(sh(d, "git log --format=%s"), "二");
        // A branch that begins from nothing, while there are others.
        sh(d, "git switch -q --orphan empty");
        assert_eq!((at(d).unborn, at(d).log.len(), seen(d, true, 9).log.len()), (true, 0, 1));
    }
    #[test]
    fn changes_and_takes_back_the_last_commit() {
        let p = place("amend");
        let d = &p.0;
        shared(d);
        assert_eq!((bad(d, amends(d, "x", None)), bad(d, undo(d))), ("上次提交已推送，无法修补".into(), "上次提交已推送，无法撤销".into()));
        sh(d, "echo n > n; git add n; git commit -qm '标题\n\n正文 一\n正文 二'; echo m > m; echo 2 >> n");
        assert_eq!(bad(d, amends(d, "", None)), "无可修补的内容");
        assert_eq!(ok(d, amends(d, "", Some(vec![one(&at(d).files, "m")]))), "已修补上次提交");
        assert_eq!((sh(d, "git log -1 --format=%B --name-only"), short(d), at(d).log.len()), ("标题\n\n正文 一\n正文 二\n\n\nm\nn".into(), " M n".into(), 2));
        assert_eq!(ok(d, amends(d, "新的", None)), "已修补上次提交");
        assert_eq!(at(d).log[0].title, "新的");
        sh(d, "git commit -q --amend -m '标题\n\n正文'; echo s > s; git add s");
        let old = at(d);
        assert_eq!(go(d, undo(d)).unwrap(), [Did::Back("标题\n\n正文".into()), Did::Moved, Did::Said("已撤销上次提交，其中的更改已保留为暂存状态".into())]);
        assert_eq!((short(d), at(d).log.len()), ("A  m\nAM n\nA  s".into(), 1));
        // It isn't the one that was meant any more.
        assert_eq!(run(d, &old, &Op::Undo(old.head.clone())), Err("撤销失败：上次提交已变为“开始”，请重新确认".into()));
        sh(d, "git commit -qm a; git rm -q --cached m n s; git config user.name U");
        assert_eq!(bad(d, amends(d, "", None)), "修补失败：修补后上次提交将不含任何更改，可改为撤销提交");
        sh(d, "git reset -q --hard; git switch -qc side HEAD~1; git commit -q --allow-empty -m side; git switch -q main; git merge -q --no-edit side");
        assert_eq!(bad(d, undo(d)), "上次提交是合并提交，无法撤销");
    }
    #[test]
    fn drops_only_what_is_not_prepared() {
        let p = place("drop");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\nA\\n3\\n' > a/x; git add a/x; printf 'B\\n' > a/x; rm keep; echo n > new; echo t > told; git add -N told; echo s > staged; git add staged; echo 2 >> staged");
        let r = at(d);
        assert_eq!(names(&r.files), "Ma/x Dkeep Anew Mstaged Atold");
        assert_eq!(ok(d, Op::Drop(vec![one(&r.files, "keep")])), "已放弃更改");
        assert_eq!(ok(d, Op::Drop(vec![one(&r.files, "new"), one(&r.files, "told")])), "已移到回收站");
        assert_eq!(ok(d, Op::Drop(at(d).files)), "已放弃更改");
        assert_eq!((short(d), sh(d, "cat a/x staged keep"), at(d).files.len()), ("M  a/x\nA  staged".into(), "1\nA\n3\ns\nk".into(), 0));
        // One that's prepared isn't taken for a new one, nor is another repository moved.
        assert_eq!(bad(d, Op::Drop(vec![one(&at(d).staged, "staged")])), "放弃失败：staged 已发生变化，请重新确认");
        sh(d, "git init -q sub; touch sub/f");
        assert_eq!((names(&at(d).files), bad(d, Op::Drop(at(d).files))), ("Asub/".into(), "放弃失败：sub/ 是另一个 Git 仓库".into()));
        // A new name that git was only told of.
        sh(d, "rm -rf sub; mv keep kept; git add -N kept");
        let r = at(d);
        assert_eq!((names(&r.files), r.files[0].was.as_deref()), ("Rkept".into(), Some("keep")));
        assert_eq!(ok(d, Op::Drop(r.files)), "已放弃更改，新文件已移到回收站");
        assert_eq!((short(d), sh(d, "LC_ALL=C ls")), ("M  a/x\nA  staged".into(), "a\nkeep\nstaged\n一 个.txt".into()));
    }
    #[test]
    fn begins_switches_and_pushes() {
        let p = place("rest");
        let d = &p.0;
        begin(d);
        sh(d, "mv keep f; git add -A; git commit -qm f; git init -q --bare -b main far.git; printf 'far.git\\nother\\n' > .git/info/exclude; git remote add origin ./far.git");
        assert_eq!(to(d), Some((2, "origin/main".into(), true)));
        assert_eq!(ok(d, push(d)), "已推送到 origin/main");
        assert_eq!((to(d), at(d).upstream), (None, Some("origin/main".into())));
        assert_eq!((bad(d, push(d)), at(d).stuck()), ("无可推送的提交".into(), "无可推送的提交"));
        ok(d, Op::Branch("功能/一".into()));
        assert!(go(d, Op::Branch("a..b".into())).is_err() && go(d, Op::Branch("--orphan".into())).is_err());
        sh(d, "echo 2 >> f; git commit -qam 二");
        assert_eq!((at(d).branch, at(d).log[0].here, at(d).log[1].here, to(d)), ("功能/一".into(), true, false, Some((1, "origin/功能/一".into(), true))));
        ok(d, Op::Switch("main".into()));
        assert_eq!((at(d).branch, at(d).branches.len()), ("main".into(), 2));
        let id = sh(d, "git rev-parse 功能/一");
        let v = inside(d, &id).unwrap();
        assert_eq!((v.len(), v[0].path.as_str(), v[0].how, v[0].lines), (1, "f", How::Changed, Some((1, 0))));
        // What isn't committed comes along, unless the other branch has changed that too: then nothing happens at all.
        sh(d, "echo new > n; echo 3 >> h2; git add h2");
        assert_eq!(go(d, Op::Switch("功能/一".into())).unwrap(), [Did::Moved, Did::Said("已切换到 功能/一".into())]);
        assert_eq!((sh(d, "cat n h2"), at(d).files.len(), at(d).staged.len()), ("new\n3".into(), 1, 1));
        sh(d, "echo mine >> f");
        assert_eq!(bad(d, Op::Switch("main".into())), "切换失败：f 的更改尚未提交，与 main 中的内容冲突");
        assert_eq!((at(d).branch, sh(d, "tail -n 1 f; git stash list")), ("功能/一".into(), "mine".into()));
        sh(d, "git restore f; git rm -qf h2; rm n");
        ok(d, Op::Switch("main".into()));
        sh(d, "git worktree add -q ../$(basename $PWD)-w 功能/一");
        assert!(bad(d, Op::Switch("功能/一".into())).starts_with("切换失败：功能/一 已在另一个目录中检出：/"));
        assert!(bad(d, Op::Branch("功能/一".into())).starts_with("新建失败"));
        // Another folder of the same repository is one like any other.
        let w = d.with_file_name(format!("{}-w", d.file_name().unwrap().to_string_lossy()));
        sh(&w, "echo w > w");
        let r = match find(&w, false, 9) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") };
        assert_eq!((&*r.branch, names(&r.files), r.midst), ("功能/一", "Aw".into(), None));
        run(&w, &r, &commits(&w, "w", Some(r.files.clone()))).unwrap();
        sh(d, "git worktree remove --force ../$(basename $PWD)-w");
        assert_eq!(sh(d, "git log -1 --format=%s 功能/一"), "w");
        // Someone else was faster: nothing is overwritten.
        sh(d, &format!("git clone -q far.git other; cd other; {ME}; echo o > o; git add o; git commit -qm o; git push -q; cd ..; echo m >> f; git commit -qam m"));
        assert_eq!(bad(d, push(d)), "推送失败：远程仓库中有本地没有的提交，请先拉取");
        // The commit is there even if it couldn't be pushed.
        sh(d, "echo l > l");
        let v = go(d, Op::Commit { text: "l".into(), all: Some(at(d).files), seen: vec![], amend: None, on: "main".into(), then: Then::Push(at(d).goal.unwrap()) }).unwrap();
        assert_eq!(v, [Did::Committed("l".into()), Did::Bad("已提交 1 个文件。推送失败：远程仓库中有本地没有的提交，请先拉取".into())]);
        sh(d, "printf '#!/bin/sh\\necho 只许看 >&2; exit 1\\n' > far.git/hooks/pre-receive; chmod +x far.git/hooks/pre-receive; git switch -qc x; git config push.default nothing; git config remote.pushDefault nowhere");
        assert_eq!(bad(d, push(d)), "推送失败：远程仓库拒绝：只许看");
        sh(d, "rm far.git/hooks/pre-receive; echo k > k; git add k");
        assert_eq!(ok(d, Op::Commit { text: "k".into(), all: None, seen: at(d).staged, amend: None, on: "x".into(), then: Then::Push(at(d).goal.unwrap()) }), "已提交 1 个文件，已推送到 origin/x");
        // It goes where the branch follows if the user has set it up like that, whatever else is set.
        sh(d, "git fetch -q; git branch -q -u origin/main; git reset -q --hard origin/main; echo 9 > nine; git add nine; git commit -qm nine; git config push.default upstream");
        assert_eq!((ok(d, push(d)), sh(d, "git log -1 --format=%s origin/main")), ("已推送到 origin/main".into(), "nine".into()));
        sh(d, "mv far.git gone.git; echo gone.git >> .git/info/exclude");
        assert_eq!((bad(d, Op::Fetch), bad(d, Op::Pull(None))), ("获取失败：未找到远程仓库，请检查地址".into(), "拉取失败：未找到远程仓库，请检查地址".into()));
    }
    #[test]
    fn pulls_and_goes_on_by_itself() {
        let p = place("pull");
        let d = &p.0;
        shared(d);
        assert_eq!((ok(d, Op::Pull(None)), ok(d, sync(d)), ok(d, Op::Fetch)), ("已是最新".into(), "已是最新".into(), "已获取".into()));
        // Only they have something new.
        sh(d, "cd other; echo 1 > o; git add o; git commit -qm o1; echo 2 > o; git commit -qam o2; git push -q");
        assert_eq!((ok(d, Op::Fetch), at(d).behind, at(d).log.len(), at(d).log[0].here, at(d).log[0].refs.clone()), ("已获取，有 2 个提交可拉取".into(), 2, 3, false, vec![Ref { kind: RefKind::Far, name: "origin/main".into() }]));
        sh(d, "echo mine > o");
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：o 未被 Git 跟踪，远程有同名文件，拉取会覆盖本地文件。请先移走");
        sh(d, "rm o; echo dirty >> keep");
        assert_eq!(go(d, Op::Pull(None)).unwrap(), [Did::Moved, Did::Said("已拉取 2 个提交".into())]);
        assert_eq!((at(d).log.len(), sh(d, "tail -n 1 keep; git stash list")), (3, "dirty".into()));
        // Both have: it's a merge, with nothing set, and what isn't committed stays.
        sh(d, "cd other; echo 3 > o; git commit -qam o3; git push -q; cd ..; echo h > h; git add h; git commit -qm h");
        assert_eq!(ok(d, sync(d)), "已拉取 1 个提交，已与本地提交合并，已推送到 origin/main");
        let r = at(d);
        assert_eq!((r.log[0].parents.len(), r.log.len(), r.ahead, names(&r.files)), (2, 6, 0, "Mkeep".into()));
        assert_eq!((names(&inside(d, &r.head).unwrap()), sums(d, &[r.head.clone()])[&r.head]), ("Mo".into(), (1, 1, 1)));
        // What's prepared stops a merge.
        sh(d, "cd other; git pull -q; echo 4 > o; git commit -qam o4; git push -q; cd ..; echo i > i; git add i; git commit -qm i; echo p > o; git add o");
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：o 的更改尚未提交，与远程的内容冲突");
        assert_eq!(sh(d, "cat o"), "p");
        // Someone who wants it one after the other gets it.
        sh(d, "git restore --staged --worktree o; git config pull.rebase true");
        assert_eq!((ok(d, Op::Pull(None)), at(d).log[0].title.clone(), at(d).log[0].parents.len()), ("已拉取 1 个提交，本地提交已接在其后".into(), "i".into(), 1));
        assert_eq!((short(d), sh(d, "git restore keep; git show -s --format='%an <%ae> %ad|%B|' HEAD; git show -s --format='%an <%ae> %ad|%B|' ORIG_HEAD").split_once("|\n").map(|(a, b)| a == b.trim_end_matches('|'))), (" M keep".into(), Some(true)));
        // Nor does it merge for someone who doesn't want that at all.
        sh(d, "git config pull.rebase false; git config pull.ff only; cd other; echo 5 > o; git commit -qam o5; git push -q");
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：本地和远程都有新提交，Git 设置为仅快进（ff=only），无法合并。可在右上角 ⋮ 菜单中选择合并或变基");
        sh(d, "git switch -q --detach");
        assert_eq!((bad(d, Op::Pull(None)), at(d).stuck(), at(d).goal), ("拉取失败：当前不在分支上".into(), "推送失败：当前不在分支上", None));
    }
    /// All that git knows and all that's there, to see that nothing of it is another one.
    fn state(d: &Path) -> String { sh(d, "git -c core.quotepath=off status --porcelain=v2 --branch --untracked-files=all | grep -v '^# branch.ab'; git ls-files -s; git stash list --format=%H; find . -path ./.git -prune -o -path ./far.git -prune -o -path ./other -prune -o -type f -print | sort | xargs -d '\\n' md5sum") }
    #[test]
    fn a_conflict_leaves_all_as_it_was() {
        let p = place("torn");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; printf 'theirs\\n' > keep; git rm -q a/x; git commit -qam t; git push -q; cd ..; printf 'ours\\n' > keep; echo 4 >> a/x; git commit -qam o; echo two >> '一 个.txt'; echo n > new");
        ok(d, Op::Fetch);
        let was = state(d);
        // It's known before a merge begins.
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：与远程有冲突，本地内容未改变。冲突文件：a/x、keep");
        assert_eq!(go(d, sync(d)).unwrap(), [Did::Moved, Did::Bad("拉取失败：与远程有冲突，本地内容未改变。冲突文件：a/x、keep。未推送".into())]);
        assert_eq!((state(d), at(d).held(), sh(d, "git -C far.git log -1 --format=%s")), (was.clone(), None, "t".into()));
        // The commits here one after the other: the first goes well, and the second doesn't.
        sh(d, "git restore '一 个.txt'; git reset -q --soft HEAD~1; git restore --staged a/x keep; git commit -q --allow-empty -m first; git commit -qam o");
        let was = state(d);
        assert_eq!((bad(d, Op::Pull(Some(true))), state(d)), ("拉取失败：与远程有冲突，本地内容未改变。冲突文件：a/x、keep".into(), was.clone()));
        assert_eq!((bad(d, Op::Rebase("origin/main".into())), state(d)), ("变基失败：与 origin/main 有冲突，本地内容未改变。冲突文件：a/x、keep".into(), was.clone()));
        assert_eq!((at(d).midst, &*at(d).branch), (None, "main"));
        // What a hook doesn't let through isn't begun either.
        sh(d, "git reset -q --hard origin/main; git reset -q --hard HEAD~1; echo m > m; git add m; git commit -qm m");
        make(d, "commit-msg", "echo no >&2; exit 1");
        make(d, "pre-rebase", "echo never >&2; exit 1");
        let was = state(d);
        assert_eq!((bad(d, Op::Pull(Some(false))), bad(d, Op::Pull(Some(true))), state(d)), ("拉取失败：钩子 commit-msg 未通过：no".into(), "拉取失败：钩子 pre-rebase 未通过：never".into(), was));
    }
    #[test]
    fn what_someone_else_has_begun_is_left_to_them() {
        let p = place("begun");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q; git merge -q origin/main >/dev/null 2>&1 || true; echo n > new; echo 9 >> a/x");
        let r = at(d);
        assert_eq!((names(&r.files), r.midst, r.torn, r.held()), ("Ma/x Ukeep Anew".into(), Some("合并"), 1, Some("正在合并，有 1 个冲突文件".into())));
        let shown = changed(d, &one(&r.files, "keep"), false);
        assert!(shown.iter().any(|l| l.0 == '+' && l.2 == "theirs") && one(&r.files, "keep").lines == Some((4, 0)), "{shown:?} {:?}", r.files);
        sh(d, "git branch b");
        let was = state(d);
        let h = "正在合并，有 1 个冲突文件";
        for (op, why) in [(Op::Pull(None), "拉取失败："), (sync(d), "同步失败："), (undo(d), "撤销失败："), (commits(d, "x", None), "提交失败："), (amends(d, "x", None), "提交失败："), (Op::Drop(r.files.clone()), "放弃失败："), (Op::Stash("x".into()), "贮藏失败："), (Op::Rebase("origin/main".into()), "变基失败："), (Op::Stage(r.files.clone()), ""), (push(d), "推送失败：")] {
            assert_eq!(bad(d, op.clone()), format!("{why}{h}"), "{op:?}");
        }
        assert!(bad(d, Op::Switch("b".into())).starts_with("切换失败："));
        assert_eq!((state(d), ok(d, Op::Fetch)), (was, "已获取，有 1 个提交可拉取".into()));
        sh(d, "git add keep");
        assert_eq!(at(d).held(), Some("正在合并，尚未完成".into()));
    }
    #[test]
    fn one_branch_after_another() {
        let p = place("onto");
        let d = &p.0;
        shared(d);
        sh(d, "git switch -qc work; echo w > w; git add w; git commit -qm w1; echo w2 > w; git commit -qam w2; git switch -q main; echo m > m; git add m; git commit -qm m1; git switch -q work; echo dirty >> keep; echo n > new");
        sh(d, "echo mine > m");
        assert_eq!(bad(d, Op::Rebase("main".into())), "变基失败：m 未被 Git 跟踪，main 有同名文件，变基会覆盖本地文件。请先移走");
        sh(d, "rm m");
        assert_eq!(ok(d, Op::Rebase("main".into())), "已变基到 main，本地的 2 个提交已接在其后");
        assert_eq!((sh(d, "git log --format=%s"), short(d), &*at(d).branch), ("w2\nw1\nm1\n开始".into(), " M keep\n?? new".into(), "work"));
        assert_eq!((ok(d, Op::Rebase("main".into())), bad(d, Op::Rebase("gone".into()))), ("main 中无新提交，无需变基".into(), "变基失败：分支 gone 不存在".into()));
        sh(d, "git switch -q main; git reset -q --hard HEAD~1");
        assert_eq!((ok(d, Op::Rebase("work".into())), at(d).log.len()), ("已更新到 work".into(), 4));
        sh(d, "git switch -q --detach");
        assert_eq!(bad(d, Op::Rebase("work".into())), "变基失败：当前不在分支上");
    }
    fn first(d: &Path) -> String { at(d).stashes[0].id.clone() }
    #[test]
    fn changes_are_put_aside_and_come_back() {
        let p = place("aside");
        let d = &p.0;
        begin(d);
        assert_eq!(bad(d, Op::Stash(String::new())), "贮藏失败：无可贮藏的更改");
        sh(d, "printf '*.log\\n' > .git/info/exclude; echo 4 >> a/x; git add a/x; echo 5 >> a/x; echo n > new; git rm -q keep; echo l > k.log; git init -q in; echo q > in/q");
        let was = state(d);
        assert_eq!(ok(d, Op::Stash("-m 写到一半".into())), "已贮藏 3 个文件的更改");
        let v = at(d).stashes;
        assert_eq!((short(d), v.len(), &*v[0].said, &*v[0].on, text(d.join("k.log"))), ("?? in/".into(), 1, "-m 写到一半", "main", "l\n".into()));
        assert_eq!((names(&inside(d, &v[0].id).unwrap()), names(&inside(d, &fresh(d, &v[0].id).unwrap()).unwrap())), ("Ma/x Dkeep".into(), "Anew".into()));
        assert_eq!(ok(d, Op::Unstash(first(d), true)), "已应用并删除贮藏");
        assert_eq!((state(d), at(d).stashes.len()), (was, 0));
        // Without a word on it, and with others above it.
        ok(d, Op::Stash(String::new()));
        let id = first(d);
        sh(d, "echo z > z");
        ok(d, Op::Stash("z".into()));
        assert_eq!(at(d).stashes.iter().map(|s| (&*s.said, &*s.on)).map(|s| format!("{s:?}")).collect::<Vec<_>>(), ["(\"z\", \"main\")", "(\"\", \"main\")"]);
        assert_eq!((ok(d, Op::Unstash(id.clone(), false)), at(d).stashes.len(), names(&at(d).staged)), ("已应用贮藏".into(), 2, "Ma/x Dkeep".into()));
        assert_eq!((ok(d, Op::Forget(id.clone())), at(d).stashes[0].said.clone(), bad(d, Op::Forget(id.clone())), bad(d, Op::Unstash(id, true))), ("已删除贮藏".into(), "z".into(), "删除贮藏失败：贮藏不存在".into(), "应用贮藏失败：贮藏不存在".into()));
    }
    #[test]
    fn what_cannot_come_back_stays_aside() {
        let p = place("asides");
        let d = &p.0;
        begin(d);
        sh(d, "printf '*.log\\n' > .git/info/exclude; echo stashed > keep; echo n > new; echo f > f.log; git add -f f.log");
        ok(d, Op::Stash("s".into()));
        let try_it = |more: &str, why: &str| {
            sh(d, more);
            let was = state(d);
            assert_eq!((bad(d, Op::Unstash(first(d), true)), state(d), at(d).stashes.len()), (why.into(), was, 1), "{more}");
        };
        try_it("echo else > keep; git commit -qam k", "应用贮藏失败：与本地内容有冲突，本地内容未改变，贮藏仍然保留。冲突文件：keep");
        try_it("git reset -q --hard HEAD~1; echo else > keep", "应用贮藏失败：keep 的更改尚未提交，与贮藏中的内容冲突");
        try_it("git add keep; echo more >> a/x", "应用贮藏失败：与本地内容有冲突，本地内容未改变，贮藏仍然保留。冲突文件：keep");
        try_it("git reset -q --hard; echo other > new", "应用贮藏失败：new 在本地已存在，应用贮藏会将其覆盖。请先移走");
        try_it("git add new; git commit -qm new", "应用贮藏失败：new 在本地已存在，应用贮藏会将其覆盖。请先移走");
        try_it("git reset -q --hard HEAD~1; echo mine > f.log", "应用贮藏失败：f.log 在本地已存在，应用贮藏会将其覆盖。请先移走");
        // Changes elsewhere are no matter, prepared or not.
        sh(d, "rm f.log; echo 8 >> a/x; git add a/x; echo 9 >> a/x");
        assert_eq!((ok(d, Op::Unstash(first(d), true)), short(d), text(d.join("a/x"))), ("已应用并删除贮藏".into(), "MM a/x\nA  f.log\n M keep\n?? new".into(), "1\n2\n3\n8\n9\n".into()));
    }
    #[test]
    fn nothing_is_lost_when_it_is_put_aside() {
        let p = place("asided");
        let d = &p.0;
        begin(d);
        // Git would clear the folder that has come in the place of a file, with what it doesn't look at.
        sh(d, "printf '*.log\\n' > .git/info/exclude; rm keep; mkdir keep; echo in > keep/f; echo l > keep/f.log");
        assert_eq!(bad(d, Op::Stash("x".into())), "贮藏失败：keep 被 Git 忽略，或其中有被忽略的文件，贮藏会丢失这些文件。请先移走");
        sh(d, "rm keep/f.log; git add -A keep");
        assert_eq!((ok(d, Op::Stash("x".into())), text(d.join("keep"))), ("已贮藏 2 个文件的更改".into(), "k\n".into()));
        sh(d, "mkdir b; echo b > b/f; git add b; git commit -qm b; rm -r b; echo l > b; echo b >> .git/info/exclude");
        assert_eq!((bad(d, Op::Stash("x".into())), text(d.join("b"))), ("贮藏失败：b 被 Git 忽略，或其中有被忽略的文件，贮藏会丢失这些文件。请先移走".into(), "l\n".into()));
        // One that has a link in the place of its folder.
        sh(d, "rm b; ln -s keep b; echo '*.log' > .git/info/exclude");
        assert_eq!((ok(d, Op::Stash("x".into())), text(d.join("b/f")), ok(d, Op::Unstash(first(d), true)), short(d)), ("已贮藏 2 个文件的更改".into(), "b\n".into(), "已应用并删除贮藏".into(), " D b/f\n?? b".into()));
        // A file that's only here from now on, and hidden.
        sh(d, "rm b; git restore b; git rm -q --cached keep; echo ONLY > keep; echo keep >> .git/info/exclude");
        assert_eq!((bad(d, Op::Stash("x".into())), text(d.join("keep"))), ("贮藏失败：keep 被 Git 忽略，或其中有被忽略的文件，贮藏会丢失这些文件。请先移走".into(), "ONLY\n".into()));
        sh(d, "git reset -q; echo hid > keep; git update-index --assume-unchanged keep; echo n > new");
        assert_eq!((ok(d, Op::Stash("x".into())), text(d.join("keep"))), ("已贮藏 1 个文件的更改".into(), "hid\n".into()));
    }
    #[test]
    fn nothing_of_others_is_taken_back() {
        let p = place("theirs");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q");
        // Someone begins something else right after this has gone well.
        sh(d, "git switch -qc side; echo side > a/x; git commit -qam side; git switch -q main; git reset -q --hard HEAD~1; echo m > a/x; git commit -qam m2");
        make(d, "post-merge", "git cherry-pick side >/dev/null 2>&1; true");
        assert_eq!((ok(d, Op::Pull(None)), at(d).held()), ("已拉取 1 个提交，已与本地提交合并".into(), Some("正在拣选，有 1 个冲突文件".into())));
        // What would stop before it's over isn't begun, nor what has to look at files in between.
        sh(d, "rm .git/hooks/post-merge; git cherry-pick --abort; git reset -q --hard HEAD~1; git config branch.main.mergeOptions --no-commit");
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：不支持 Git 设置的合并选项 --no-commit，请在终端中拉取");
        sh(d, "git config --unset branch.main.mergeOptions");
        make(d, "pre-merge-commit", "exit 1");
        assert_eq!((bad(d, Op::Pull(None)), at(d).midst), ("拉取失败：不支持合并前的钩子 pre-merge-commit，请在终端中拉取".into(), None));
    }
    #[test]
    fn what_is_written_meanwhile_stays() {
        let p = place("meanwhile");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q");
        // Git would put what isn't committed aside before it says that it can't merge.
        sh(d, "git reset -q --hard HEAD~1; echo m > m; git add m; git commit -qm m; echo dirty > keep; echo dirty > '一 个.txt'");
        let was = [trace(&d.join("keep")), trace(&d.join("一 个.txt"))];
        assert_eq!(bad(d, Op::Pull(Some(false))), "拉取失败：keep 的更改尚未提交，与远程的内容冲突");
        assert_eq!([trace(&d.join("keep")), trace(&d.join("一 个.txt"))], was);
    }
    #[test]
    fn what_git_does_not_look_at_is_not_lost() {
        let p = place("flags");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q; git update-index --assume-unchanged a/x '一 个.txt'; git config branch.main.mergeOptions --no-stat");
        // It's no matter as long as they haven't changed.
        assert!(bad(d, Op::Rebase("origin/main".into())).contains("本地内容未改变") && bad(d, Op::Pull(None)).contains("本地内容未改变"));
        sh(d, "echo n > new; touch a/x");
        ok(d, Op::Stash("s".into()));
        ok(d, Op::Unstash(first(d), true));
        sh(d, "echo ONLY > a/x");
        for op in [Op::Rebase("origin/main".into()), Op::Pull(Some(true)), Op::Pull(Some(false))] { assert_eq!((bad(d, op).contains("本地内容未改变"), text(d.join("a/x"))), (true, "ONLY\n".into())); }
        assert_eq!((ok(d, Op::Stash("s".into())), text(d.join("a/x"))), ("已贮藏 1 个文件的更改".into(), "ONLY\n".into()));
        // It's in nobody's way where only something new comes for other files.
        sh(d, "git update-index --no-assume-unchanged a/x; git restore a/x; git reset -q --hard HEAD~1; git update-index --assume-unchanged a/x; echo ONLY > a/x");
        assert_eq!((ok(d, Op::Pull(None)), text(d.join("a/x"))), ("已拉取 1 个提交".into(), "ONLY\n".into()));
        sh(d, "cd other; echo t > a/x; git commit -qam t2; git push -q");
        assert_eq!((bad(d, Op::Pull(None)), text(d.join("a/x")), text(d.join("keep"))), ("拉取失败：有文件已再次更改，或设置了 assume-unchanged 但有更改，未执行任何操作。Entry 'a/x' not uptodate. Cannot merge.".into(), "ONLY\n".into(), "theirs\n".into()));
    }
    #[test]
    fn only_the_stash_that_was_meant_goes() {
        let p = place("drops");
        let d = &p.0;
        begin(d);
        for n in ["一", "二"] { sh(d, &format!("echo {n} > keep; git stash push -q -m {n}")); }
        let v = at(d).stashes;
        // Another one has come on top since it was looked up.
        assert_eq!(take_off(d, "stash@{0}", &v[1].id), Ok(false));
        assert_eq!(at(d).stashes, v);
        assert_eq!((take_off(d, "stash@{1}", &v[1].id), at(d).stashes), (Ok(true), vec![v[0].clone()]));
    }
    #[test]
    fn what_was_prepared_is_not_lost_with_the_stash() {
        let p = place("versions");
        let d = &p.0;
        begin(d);
        sh(d, "echo mid > keep; git add keep; echo end > keep");
        ok(d, Op::Stash("s".into()));
        let id = first(d);
        sh(d, "echo other >> a/x; git add a/x");
        assert_eq!(ok(d, Op::Unstash(id.clone(), true)), "已应用贮藏，但 keep 的暂存状态未能恢复，贮藏仍然保留");
        assert_eq!((text(d.join("keep")), sh(d, &format!("git show {id}^2:keep")), first(d)), ("end\n".into(), "mid".into(), id.clone()));
        // Git finds that it doesn't fit any more only when it tries.
        sh(d, "git reset -q --hard; git stash clear; echo 0 > a/x; git commit -qam 0; printf '1\\n' > a/x; git add a/x; echo 0 > a/x; echo k2 > keep");
        ok(d, Op::Stash("s".into()));
        sh(d, "echo 9 > a/x; git commit -qam 9");
        assert_eq!((ok(d, Op::Unstash(first(d), true)), at(d).stashes.len(), text(d.join("keep"))), ("已应用贮藏，但 a/x 的暂存状态未能恢复，贮藏仍然保留".into(), 1, "k2\n".into()));
    }
    #[test]
    fn work_inside_of_a_repository_inside_stays() {
        let p = place("inside-work");
        let d = &p.0;
        shared(d);
        sh(d, &format!("echo lib >> .git/info/exclude; git init -q -b main lib; cd lib; {ME}; echo 1 > f; git add f; git commit -qm 1; cd ..; git -c protocol.file.allow=always submodule --quiet add \"$PWD/lib\" sub; git commit -qm sub; git push -q; cd sub; {ME}; cd ../other; git pull -q; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git config submodule.recurse true; git config branch.main.mergeOptions --no-stat; echo WORK > sub/f"));
        for how in [false, true] { assert_eq!((bad(d, Op::Pull(Some(how))), text(d.join("sub/f"))), ("拉取失败：与远程有冲突，本地内容未改变。冲突文件：keep".into(), "WORK\n".into())); }
        // What's checked out there isn't this one's to change, nor does it keep the commits here from being done again.
        sh(d, "git -C sub commit -qam work; git reset -q --no-recurse-submodules --hard HEAD~1; echo m > m; git add m; git commit -qm m");
        let id = sh(d, "git -C sub rev-parse HEAD");
        assert_eq!((ok(d, Op::Pull(Some(false))), sh(d, "git -C sub rev-parse HEAD")), ("已拉取 1 个提交，已与本地提交合并".into(), id.clone()));
        sh(d, "git reset -q --no-recurse-submodules --hard HEAD~1");
        assert_eq!((ok(d, Op::Rebase("origin/main".into())), sh(d, "git -C sub rev-parse HEAD"), short(d)), ("已变基到 origin/main，本地的 1 个提交已接在其后".into(), id.clone(), " M sub".into()));
        // Once that's prepared, it still is.
        sh(d, "git branch up; git reset -q --no-recurse-submodules --hard HEAD~1; echo z > z; git add z; git commit -qm z; git add sub");
        assert_eq!((ok(d, Op::Rebase("up".into())), short(d), sh(d, "git show --format= --name-only")), ("已变基到 up，本地的 1 个提交已接在其后".into(), "M  sub".into(), "z".into()));
        // It comes back with the others that were put aside.
        sh(d, "echo k2 > keep");
        ok(d, Op::Stash("s".into()));
        assert_eq!((ok(d, Op::Unstash(first(d), true)), short(d), sh(d, "git -C sub rev-parse HEAD")), ("已应用并删除贮藏".into(), " M keep\nM  sub".into(), id));
    }
    #[test]
    fn what_was_written_for_a_merge_stays() {
        let p = place("merges");
        let d = &p.0;
        shared(d);
        sh(d, "git switch -qc work; echo w > w; git add w; git commit -qm w; git switch -q main; echo m > m; git add m; git commit -qm m; git switch -q work; git merge -q --no-edit main; git switch -q main; echo m2 > m; git commit -qam m2; git switch -q work; git branch clean");
        assert_eq!((ok(d, Op::Rebase("main".into())), sh(d, "git log --format=%s -3")), ("已变基到 main，本地的 1 个提交已接在其后".into(), "w\nm2\nm".into()));
        sh(d, "git reset -q --hard clean; echo ONLY > only; git add only; git commit -q --amend -m '合到一起'");
        let was = state(d);
        assert_eq!((bad(d, Op::Rebase("main".into())), state(d)), ("变基失败：合并提交“合到一起”中有合并时写入的内容，变基会丢失这些内容".into(), was.clone()));
        sh(d, "git push -q origin main; git branch -q -u origin/main; git config pull.rebase merges");
        assert_eq!((bad(d, Op::Pull(None)), sh(d, "cat only")), ("拉取失败：合并提交“合到一起”中有合并时写入的内容，变基会丢失这些内容".into(), "ONLY".into()));
        // Those that are there already aren't counted.
        sh(d, "git switch -q main; git switch -qc again HEAD~1; echo a > a1; git add a1; git commit -qm a1; echo b > b1; git add b1; git commit -qm b1; git switch -q main; git cherry-pick again~1 >/dev/null; git switch -q again");
        assert_eq!(ok(d, Op::Rebase("main".into())), "已变基到 main，本地的 1 个提交已接在其后");
    }
    #[test]
    fn what_was_begun_since_is_seen() {
        let p = place("since");
        let d = &p.0;
        begin(d);
        sh(d, "git switch -qc side; for i in 1 2; do echo $i > keep; git commit -qam s$i; done; git switch -q main; echo c > keep; git commit -qam c; echo n > new");
        let r = at(d);
        // Between two of them only the list of those that are left tells it.
        sh(d, "git cherry-pick main..side >/dev/null 2>&1 || true; echo r > keep; git commit -qam r");
        assert_eq!((at(d).held(), run(d, &r, &Op::Stage(r.files.clone()))), (Some("正在拣选，尚未完成".into()), Err("正在拣选，尚未完成".into())));
        assert_eq!((names(&at(d).staged), bad(d, Op::Stash("x".into()))), (String::new(), "贮藏失败：正在拣选，尚未完成".into()));
        sh(d, "git cherry-pick --quit; echo 1 >> keep; git commit -qam r1; echo 2 >> keep; git commit -qam r2; echo 3 > keep; git commit -qam r3; git revert --no-edit HEAD~1 HEAD~2 >/dev/null 2>&1 || true; echo r > keep; git commit -qam rr");
        assert_eq!(at(d).held(), Some("正在还原，尚未完成".into()));
    }
    #[test]
    fn what_can_come_back_is_put_aside_and_nothing_else() {
        let p = place("comes");
        let d = &p.0;
        begin(d);
        // A file in the place of a folder.
        sh(d, "rm -r a; echo file > a");
        let was = state(d);
        let r = match super::find(d, false, 9, &Known::default()) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") };
        run(d, &r, &Op::Stash("s".into())).unwrap();
        let (id, r) = (sh(d, "git rev-parse stash"), at(d));
        assert_eq!((run(d, &r, &Op::Unstash(id, true)), state(d)), (Ok(vec![Did::Moved, Did::Said("已应用并删除贮藏".into())]), was));
        // The other way round, and a file that's only here from now on.
        sh(d, "rm a; git restore a; rm keep; mkdir keep; echo f > keep/f");
        let why = |f: &str| format!("贮藏失败：{f} 未暂存，且占用了已提交文件的位置，贮藏后无法恢复。请先暂存");
        assert_eq!((bad(d, Op::Stash("s".into())), text(d.join("keep/f"))), (why("keep/f"), "f\n".into()));
        sh(d, "rm -r keep; echo ONLY > keep; git rm -q --cached keep");
        assert_eq!((bad(d, Op::Stash("s".into())), text(d.join("keep")), at(d).stashes.len()), (why("keep"), "ONLY\n".into(), 0));
        // It's said if only some of it came back.
        sh(d, "git add keep; mkdir ro; echo 1 > ro/f; git add ro; git commit -qm ro; echo k2 > keep; echo 2 > ro/f");
        ok(d, Op::Stash("s".into()));
        sh(d, "chmod a-w ro");
        let why = bad(d, Op::Unstash(first(d), true));
        sh(d, "chmod u+w ro");
        assert!(why.starts_with("贮藏仅部分应用：") && why.ends_with("。贮藏仍然保留，请查看更改") && at(d).stashes.len() == 1 && short(d) == " M keep", "{why} {}", short(d));
    }
    #[test]
    fn what_is_wrong_is_said_in_words() {
        let p = place("words");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo o > o; git add o; git commit -qm o; git push -q; cd ..; echo m > m; git add m; git commit -qm m; git fetch -q; echo n > new; echo z > keep; git stash -q; touch .git/index.lock");
        let why = "另一个 Git 正在使用此仓库，请等待完成后重试。如果没有其他 Git 在运行，请删除 .git/index.lock";
        for (op, what) in [(Op::Rebase("origin/main".into()), "变基失败："), (Op::Pull(Some(true)), "拉取失败："), (Op::Pull(None), "拉取失败："), (Op::Stash("s".into()), "贮藏失败："), (Op::Unstash(first(d), true), "应用贮藏失败：")] { assert_eq!(bad(d, op), format!("{what}{why}")); }
        // Git may be new enough and still not manage it.
        let e = clash(d, Some("nothing"), "HEAD", "origin/main").unwrap_err();
        assert!(e.contains("nothing") && !e.contains("2.40"), "{e}");
        let mut c = ask(d, false, &["merge-tree", "--no-such-thing", "a", "b"]);
        assert!(whole({ c.env("LC_ALL", "C"); c }, None).unwrap_err().contains("usage: git merge-tree"));
        // What's set to stop where both have something new still can be told how.
        sh(d, "rm .git/index.lock; git config pull.ff only; git config pull.rebase true");
        assert!(at(d).only && !at(d).rebases && bad(d, Op::Pull(None)).contains("ff=only"));
        assert_eq!(ok(d, Op::Pull(Some(false))), "已拉取 1 个提交，已与本地提交合并");
        sh(d, "git reset -q --hard HEAD~1");
        assert_eq!(ok(d, Op::Pull(Some(true))), "已拉取 1 个提交，本地提交已接在其后");
    }
    #[test]
    fn the_log_and_what_points_to_it() {
        let p = place("log");
        let d = &p.0;
        shared(d);
        sh(d, "git tag one; git tag -a two -m two; git tag tree HEAD^{tree}; echo 1 >> keep; git commit -qam m1; git switch -qc side HEAD~1; for i in 1 2 3; do git commit -q --allow-empty -m s$i; done; git switch -q main; git branch same; echo x > x; git add x; git stash -q; cd other; git switch -qc theirs; git commit -q --allow-empty -m t; git push -q -u origin theirs; cd ..; git fetch -q; git remote set-head origin main");
        let r = at(d);
        assert_eq!(r.log.iter().map(|c| &*c.title).collect::<Vec<_>>(), ["m1", "开始"]);
        let marks = |c: &Commit| c.refs.iter().map(|r| format!("{:?} {}", r.kind, r.name)).collect::<Vec<_>>().join(", ");
        assert_eq!((marks(&r.log[0]), marks(&r.log[1])), ("Now main, Branch same".into(), "Far origin/main, Tag one, Tag two".into()));
        let r = seen(d, true, 200);
        assert_eq!((r.log.len(), r.more, r.log.iter().filter(|c| c.here).count()), (6, false, 4));
        assert_eq!(marks(r.log.iter().find(|c| c.title == "t").unwrap()), "Far origin/theirs");
        assert_eq!((seen(d, true, 5).more, seen(d, true, 5).log.len(), seen(d, true, 6).more), (true, 5, false));
        assert_eq!((r.far.iter().map(|b| &**b).collect::<std::collections::BTreeSet<_>>(), r.branches.len()), (["origin/main", "origin/theirs"].into(), 3));
        sh(d, "git switch -q --detach side");
        let r = at(d);
        assert_eq!((&*r.branch, marks(&r.log[0]), r.log.len(), r.upstream), ("", "Now HEAD, Branch side".into(), 4, None));
        // Clocks that were wrong: a child is before its parent all the same.
        sh(d, "git switch -q main; for i in 9 1 5 3; do GIT_COMMITTER_DATE=\"200$i-01-01T00:00:00Z\" git commit -q --allow-empty -m w$i; done; git merge -q --no-edit side");
        let r = seen(d, true, 200);
        for (i, c) in r.log.iter().enumerate() { assert!(r.log[..i].iter().all(|b| !c.parents.contains(&b.id)), "{}", c.title); }
        assert_eq!(crate::graph::rows(&r.log).iter().zip(&r.log).find(|(_, c)| c.refs.iter().any(|r| r.kind == RefKind::Now)).map(|(r, _)| r.color), Some(0));
        // It follows one that's gone: it would be new there.
        sh(d, "git update-ref -d refs/remotes/origin/main");
        assert!(at(d).upstream.is_none() && to(d).is_some_and(|p| p.2 && p.1 == "origin/main"));
    }
    #[test]
    fn other_kinds_of_repositories() {
        let p = place("kinds");
        let d = &p.0;
        // With longer names for everything in it.
        sh(d, &format!("git init -q -b main --object-format=sha256; {ME}; echo 1 > f; git add f; echo 2 >> f; printf '#!/bin/sh\\nexit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit"));
        assert_eq!((names(&at(d).staged), names(&at(d).files), at(d).staged[0].lines), ("Af".into(), "Mf".into(), Some((1, 0))));
        go(d, Op::Unstage(at(d).staged)).unwrap();
        go(d, commits(d, "x", Some(at(d).files))).unwrap_err();
        assert_eq!((names(&at(d).staged), names(&at(d).files)), ("".into(), "Af".into()));
        sh(d, "rm .git/hooks/pre-commit");
        ok(d, commits(d, "x", Some(at(d).files)));
        let id = at(d).head;
        assert_eq!((id.len(), sums(d, &[id.clone()])[&id]), (64, (1, 2, 0)));
        sh(d, "echo 3 >> f; echo n > n; git add .");
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!((names(&at(d).staged), names(&at(d).files)), ("".into(), "Mf An".into()));
        // Only the end of the history is here, and another repository is a part of this one.
        let p = place("part");
        let d = &p.0;
        begin(d);
        sh(d, "for i in 1 2 3; do git commit -q --allow-empty -m c$i; done; echo part >> .git/info/exclude; git clone -q --depth 2 \"file://$PWD\" part; git -c protocol.file.allow=always submodule --quiet add \"file://$PWD\" sub; git commit -qm sub; cd sub; git config user.name T; git config user.email t@t; git commit -q --allow-empty -m on; echo x > mine");
        let r = match find(&d.join("part"), true, 200) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") };
        assert_eq!((r.log.len(), r.more, r.log[1].parents.len()), (2, false, 0));
        assert_eq!((names(&at(d).files), &at(d).subs[..]), ("Msub".into(), &["sub".to_owned()][..]));
        assert_eq!(bad(d, Op::Drop(at(d).files)), "放弃失败：sub 是另一个 Git 仓库");
        go(d, Op::Stage(at(d).files)).unwrap();
        // What isn't committed in there is that one's own.
        assert_eq!((names(&at(d).staged), names(&at(d).files), sh(d, "cat sub/mine")), ("Msub".into(), "".into(), "x".into()));
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!(at(d).staged.len(), 0);
    }
    #[test]
    fn asks_in_the_background_one_after_the_other() {
        let p = place("sums");
        let d = &p.0;
        begin(d);
        sh(d, "for i in $(seq 1 100); do echo $i >> keep; git commit -qam c$i; done; git mv -- keep '-k 新'; printf '1\\n' > more; printf 'a\\0b' > bin; git add .; git commit -qm last");
        let mut g = Git::new(Some(Waker::idle()));
        let wait = |g: &mut Git, on: &dyn Fn(&Git) -> bool| { let t = std::time::Instant::now(); while !on(g) { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(std::time::Duration::from_millis(5)); g.take(); } };
        g.look(&d.to_string_lossy());
        wait(&mut g, &|g| g.repo().is_some());
        let ids: Vec<String> = g.repo().unwrap().log.iter().map(|c| c.id.clone()).collect();
        let gone = "1".repeat(40);
        let mut all: Vec<&str> = ids.iter().map(|s| &**s).collect();
        all.push(&gone);
        g.sum(&all);
        assert_eq!((g.asks.len(), g.wants.len()), (SUMS, all.len() - SUMS));
        g.sum(&all);
        assert_eq!((g.asks.len(), g.wants.len()), (SUMS, all.len() - SUMS));
        wait(&mut g, &|g| g.asks.is_empty());
        assert_eq!((g.sums.len(), g.sums[&ids[0]], g.sums[&ids[1]], g.sums[&ids[101]]), (102, (3, 1, 0), (1, 1, 0), (3, 5, 0)));
        // Nobody asks again for what can't be found.
        g.sum(&all);
        assert!(g.asks.is_empty() && g.wants.is_empty() && g.dark.len() == 1);
        // More of them, and all of them.
        g.most = 50;
        g.look(&d.to_string_lossy());
        wait(&mut g, &|g| g.repo().is_some_and(|r| r.more));
        g.more();
        g.more();
        assert_eq!(g.most, 50 + STEP);
        wait(&mut g, &|g| g.repo().is_some_and(|r| !r.more && r.log.len() == 102));
        sh(d, "git switch -qc side HEAD~3; git commit -q --allow-empty -m side; git switch -q main");
        g.widen(true);
        wait(&mut g, &|g| g.repo().is_some_and(|r| r.log.len() == 103));
        g.unfold(&ids[0]);
        wait(&mut g, &|g| g.inside[&ids[0]].is_some());
        assert_eq!(names(g.inside[&ids[0]].as_ref().unwrap()), "R-k 新 Abin Amore");
        assert_eq!((act(&mut g, undo(d)), act(&mut g, undo(d)), g.waits, g.cancel()), (Ok(()), Err("正在撤销提交"), false, Some("当前步骤无法取消，即将完成")));
        assert_eq!(g.busy, Some("正在撤销提交"));
        wait(&mut g, &|g| g.busy.is_none() && g.repo().is_some_and(|r| r.staged.len() == 3));
        assert!(!sh(d, "git log --format=%s").contains("last"));
    }
    /// How long a look takes at a large repository. `cargo test --release -- --ignored --nocapture times`
    #[test]
    #[ignore]
    fn times() {
        let p = place("large");
        let d = &p.0;
        // Every tenth commit goes to a branch beside, which is merged after that.
        sh(d, r#"git init -q -b main; awk 'BEGIN {
            n = 60000; print "blob\nmark :1\ndata 2\na\n";
            for (i = 1; i <= n; i++) {
                b = (i % 10 == 5) ? "side" : "main"; t = 1000000000 + i * 60;
                printf "commit refs/heads/%s\nmark :%d\nauthor N <n@n> %d +0000\ncommitter N <n@n> %d +0000\ndata 9\ncommit %d\n", b, i + 1, t, t, i % 10;
                if (i % 10 == 5) printf "from :%d\n", i - 1; else if (i % 10 == 6) printf "from :%d\n", i - 1 - 0; else if (i > 1) printf "from :%d\n", (i % 10 == 6) ? i - 1 : i;
                if (i % 10 == 8) printf "merge :%d\n", i - 2;
                if (i == 1) for (k = 0; k < 5000; k++) printf "M 100644 :1 d%d/f%d\n", k % 50, k;
                printf "M 100644 inline d%d/f%d\ndata %d\n%d\n\n", i % 50, i % 5000, length(i) + 1, i;
            } }' | git fast-import --quiet --force; git reset -q --hard main; git config user.name T; git config user.email t@t; git remote add origin .; git update-ref refs/remotes/origin/main main~50; git branch -q -u origin/main; for i in $(seq 1 300); do echo "create refs/tags/v$i main~$((i * 9))"; done | git update-ref --stdin"#);
        let look = |name: &str, wide: bool, most: usize| {
            let mut v: Vec<_> = (0..5).map(|_| { let t = std::time::Instant::now(); let f = find(d, wide, most); (t.elapsed(), f) }).collect();
            v.sort_by_key(|t| t.0);
            let Found::Repo(r) = v.swap_remove(2).1 else { panic!() };
            eprintln!("{name}: {:?}, {} commits, {} files, {} staged", v[2].0, r.log.len(), r.files.len(), r.staged.len());
            Arc::unwrap_or_clone(r)
        };
        sh(d, "mkdir many; cd many; for i in $(seq 1 40000); do echo $i > f$i; done");
        let known = Known::default();
        for _ in 0..3 { let t = Instant::now(); let Found::Repo(r) = super::find(d, false, 200, &known) else { panic!() }; eprintln!("40000 new files: {:?}, {} of them", t.elapsed(), r.files.len()); }
        sh(d, "rm -rf many");
        eprintln!("{} commits", sh(d, "git rev-list --all --count"));
        look("this branch", false, 200);
        let r = look("everything", true, 200);
        look("everything, 2000", true, 2000);
        let t = std::time::Instant::now();
        let ids: Vec<String> = r.log.iter().take(SUMS).map(|c| c.id.clone()).collect();
        assert_eq!(sums(d, &ids).len(), SUMS);
        eprintln!("numbers for {SUMS}: {:?}", t.elapsed());
        sh(d, "for i in $(seq 0 1499); do echo x >> d$((i % 50))/f$i; done; git add -u; for i in $(seq 0 1999); do echo y >> d$((i % 50))/f$i; done; for i in $(seq 1 1000); do echo n > d1/new$i; done");
        let r = look("4500 changes", false, 200);
        let timed = |name: &str, op: Op, r: &Repo| { let t = std::time::Instant::now(); run(d, r, &op).unwrap(); eprintln!("{name}: {:?}", t.elapsed()); };
        timed("stage 3000", Op::Stage(r.files.clone()), &r);
        let r = look("after that", false, 200);
        timed("unstage 3000", Op::Unstage(r.staged.clone()), &r);
        let r = look("after that", false, 200);
        timed("commit 3000", commits(d, "many", Some(r.files.clone())), &r);
        look("after that", false, 200);
        sh(d, "git remote remove origin");
        look("no remote, everything", true, 200);
    }
    #[test]
    fn a_branch_from_any_commit_and_all_that_one_changed() {
        let p = place("from");
        let d = &p.0;
        begin(d);
        sh(d, "echo n > new; echo 4 >> a/x; git add .; git commit -qm '第二个'; echo z > z; git add z; git commit -qm '第三个'");
        let r = at(d);
        let id = &r.log[1].id;
        let v = inside(d, id).unwrap();
        let s = told(d, &v, &Of { commit: Some(id.clone()), ..Of::default() }, true);
        assert!(v.len() == 2 && s.contains("a/x") && s.contains("+4") && !s.contains("z"), "{s}");
        assert_eq!(ok(d, Op::BranchAt("旧的".into(), r.log[1].id.clone())), "已新建分支 旧的");
        let now = at(d);
        assert_eq!((&*now.branch, &now.head), ("旧的", &r.log[1].id));
        assert_eq!(bad(d, Op::BranchAt("a..b".into(), r.head.clone())), "分支名称无效");
        assert!(bad(d, Op::BranchAt("main".into(), r.head)).contains("分支 main 已存在"));
    }
    #[test]
    fn a_commit_can_be_synced_at_once() {
        let p = place("then");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo o > o; git add o; git commit -qm '别人的'; git push -q");
        sh(d, "echo i > i; git add i");
        let v = go(d, Op::Commit { text: "这里的".into(), all: None, seen: at(d).staged, amend: None, on: "main".into(), then: Then::Sync(at(d).goal.unwrap()) }).unwrap();
        assert_eq!(v[0], Did::Committed("这里的".into()));
        assert!(matches!(v.last(), Some(Did::Said(s)) if s.starts_with("已提交 1 个文件。已拉取 1 个提交") && s.ends_with("推送到 origin/main")), "{v:?}");
        let r = at(d);
        assert_eq!((r.ahead, r.behind, r.log.len()), (0, 0, 4));
        // The commit stays, whatever becomes of the rest.
        sh(d, "rm -rf far.git; echo j > j; git add j");
        let v = go(d, Op::Commit { text: "又一个".into(), all: None, seen: at(d).staged, amend: None, on: "main".into(), then: Then::Sync(at(d).goal.unwrap()) }).unwrap();
        assert!(v[0] == Did::Committed("又一个".into()) && matches!(v.last(), Some(Did::Bad(s)) if s.starts_with("已提交 1 个文件。")), "{v:?}");
    }
    #[test]
    fn lines_that_look_like_headers_are_lines() {
        let d = parse("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@ fn a()\n--- b\n+++ c\n x\n@@ -9 +9,0 @@\n-y\n\\ No newline at end of file\n");
        assert_eq!((d.hunks.len(), d.hunks[0].about.as_str(), &d.hunks[0].lines[..]), (2, "fn a()", &[('-', 1, "-- b".into()), ('+', 1, "++ c".into()), (' ', 2, "x".into())][..]));
        assert_eq!((d.hunks[1].at, &d.hunks[1].lines[..]), (9, &[('-', 9, "y".to_owned())][..]));
    }

    // ---------- What others do meanwhile ----------

    #[test]
    fn only_the_commit_that_was_seen_is_taken_back() {
        let p = place("seen");
        let d = &p.0;
        shared(d);
        sh(d, "echo 1 > 1; git add 1; git commit -qm one");
        let (undo, amend) = (undo(d), amends(d, "new words", None));
        sh(d, "echo 2 > 2; git add 2; git commit -qm 'two, by the AI'");
        // The list knows of it already, but what was asked about is the other one.
        assert_eq!((bad(d, undo), bad(d, amend)), ("撤销失败：上次提交已变为“two, by the AI”，请重新确认".into(), "修补失败：上次提交已变为“two, by the AI”，请重新确认".into()));
        assert_eq!(sh(d, "git log --format=%s"), "two, by the AI\none\n开始");
        // A message is for the branch that it was written on.
        let op = commits(d, "x", None);
        sh(d, "echo 3 > 3; git add 3");
        assert_eq!(bad(d, op.clone()), "提交失败：暂存的文件已发生变化，请重新确认要提交的内容");
        sh(d, "git switch -q -c other");
        assert_eq!(bad(d, op), "提交失败：当前分支是 other，不是 main");
        assert_eq!((sh(d, "git log -1 --format=%s"), short(d)), ("two, by the AI".into(), "A  3".into()));
        // It has a title in two lines, and is told as it is.
        sh(d, "printf 'first\nsecond\n\n  a\tb\n' > .git/m; git commit -qF .git/m");
        let id = at(d).head;
        assert_eq!(go(d, Op::Message(id.clone())).unwrap(), [Did::Says(id, "first\nsecond\n\n  a\tb".into())]);
        assert_eq!((ok(d, amends(d, "first\nsecond\n\n  a\tb", None)), sh(d, "git log -1 --format=%B")), ("已修补上次提交".into(), "first\nsecond\n\n  a\tb\n".trim_end().into()));
    }
    #[test]
    fn it_is_pushed_only_to_where_that_was_said() {
        let p = place("goal");
        let d = &p.0;
        shared(d);
        let far = |b: &str| sh(d, &format!("git -C far.git log -1 --format=%s {b} 2>/dev/null || echo none"));
        // One that was begun from another branch still follows that, and has a place of its own.
        sh(d, "git switch -q -c feature origin/main; echo f > f; git add f; git commit -qm wip");
        let r = at(d);
        assert_eq!((r.upstream.as_deref(), to(d), r.other.as_ref().map(|g| (g.said(), g.astray))), (Some("origin/main"), Some((1, "origin/feature".into(), true)), Some(("origin/main".into(), true))));
        let v = go(d, sync(d)).unwrap();
        assert_eq!((v.last(), far("main"), far("feature"), at(d).upstream.as_deref()), (Some(&Did::Said("已推送到 origin/feature".into())), "开始".into(), "wip".into(), Some("origin/feature")), "{v:?}");
        // It's there by now, but the branch still follows the other one.
        sh(d, "git branch -q -u origin/main; echo g > f; git commit -qam wip2");
        assert_eq!((to(d), ok(d, push(d)), far("main"), far("feature")), (Some((1, "origin/feature".into(), false)), "已推送到 origin/feature".into(), "开始".into(), "wip2".into()));
        // Someone who says so can have it there all the same.
        let op = Op::Push(at(d).other.unwrap());
        assert_eq!((ok(d, op), far("main")), ("已推送到 origin/main".into(), "wip2".into()));

        // What was said yes to doesn't hold any more.
        sh(d, "git switch -q -c two; git push -q -u origin two; echo h > f; git commit -qam mine");
        let (p1, s1, c1) = (push(d), sync(d), Op::Commit { text: "c".into(), all: None, seen: at(d).staged, amend: None, on: "two".into(), then: Then::Push(at(d).goal.unwrap()) });
        sh(d, "echo i > f; git commit -qam 'by the AI'; echo j > f; git add f");
        let why = "出现了新的提交，请重新确认要推送的内容";
        assert_eq!((bad(d, p1), bad(d, s1), bad(d, c1)), (format!("推送失败：{why}"), format!("同步失败：{why}"), format!("提交失败：{why}")));
        assert_eq!((far("two"), short(d)), ("wip2".into(), "M  f".into()));
        // The remote is somewhere else by now.
        let p1 = push(d);
        sh(d, "git init -q --bare ../$(basename $PWD)-x; git remote set-url --push origin \"$PWD-x\"");
        assert_eq!(bad(d, p1), "推送失败：two 的推送目标已不是 origin/two，请重新确认");
        sh(d, "rm -rf \"$PWD-x\"; git config --unset remote.origin.pushurl");
        // Someone commits right after we have, and that isn't pushed along.
        let c1 = Op::Commit { text: "c".into(), all: None, seen: at(d).staged, amend: None, on: "two".into(), then: Then::Push(at(d).goal.unwrap()) };
        sh(d, "printf '#!/bin/sh\\n[ -e .git/once ] && exit; touch .git/once; git commit -q --allow-empty -m theirs\\n' > .git/hooks/post-commit; chmod +x .git/hooks/post-commit");
        assert_eq!(bad(d, c1), "已提交 1 个文件。推送失败：出现了新的提交，请重新确认要推送的内容");
        assert_eq!((far("two"), sh(d, "git log -2 --format=%s")), ("wip2".into(), "theirs\nc".into()));
        sh(d, "rm .git/hooks/post-commit; echo j2 > f; git add f");
        let (p1, s1) = (push(d), sync(d));
        sh(d, "git branch -q -u origin/feature; git config push.default upstream");
        let why = "two 的推送目标已不是 origin/two，请重新确认";
        assert_eq!((bad(d, p1.clone()), bad(d, s1.clone())), (format!("推送失败：{why}"), format!("同步失败：{why}")));
        sh(d, "git reset -q --hard; git switch -q main");
        assert_eq!((bad(d, p1), bad(d, s1)), ("推送失败：当前分支是 main，不是 two".into(), "同步失败：当前分支是 main，不是 two".into()));
        assert_eq!((far("main"), far("two"), far("feature")), ("wip2".into(), "wip2".into(), "wip2".into()));
        // A new branch doesn't follow the one it begins at, whatever is set.
        sh(d, "git config branch.autoSetupMerge always; git config --unset push.default");
        ok(d, Op::BranchAt("three".into(), "origin/main".into()));
        assert_eq!((at(d).upstream, to(d).unwrap().1), (None, "origin/three".into()));
        // With nothing to push, nobody was asked, and only what's there comes.
        sh(d, "git switch -q feature; git branch -q -u origin/feature");
        let s = sync(d);
        sh(d, "echo k > f; git commit -qam unseen");
        assert_eq!((s.clone(), ok(d, s), far("feature")), (Op::Sync(None), "已是最新".into(), "wip2".into()));
    }
    #[test]
    fn what_came_back_is_not_written_over() {
        let p = place("came");
        let d = &p.0;
        begin(d);
        sh(d, "echo 9 >> a/x; rm keep; echo n > new");
        let old = at(d);
        sh(d, "echo 'written since' > keep");
        for v in [vec![one(&old.files, "keep")], old.files.clone()] { assert_eq!(run(d, &old, &Op::Drop(v)), Err("恢复失败：keep 已重新出现，未作更改".into())); }
        assert_eq!((sh(d, "cat keep new"), short(d)), ("written since\nn".into(), " M a/x\n M keep\n?? new".into()));
        // Nor if it's the same as before, or a link to nowhere.
        sh(d, "echo k > keep");
        assert!(run(d, &old, &Op::Drop(vec![one(&old.files, "keep")])).is_err());
        sh(d, "ln -sf nowhere keep");
        assert!(run(d, &old, &Op::Drop(vec![one(&old.files, "keep")])).is_err());
        // One that can't be taken back, and nothing happens to the others.
        sh(d, "rm keep; mkdir keep; echo p > keep/precious; echo keep/precious > .git/info/exclude; echo z > z");
        let r = at(d);
        assert_eq!((names(&r.files), run(d, &r, &Op::Drop(r.files.clone()))), ("Ma/x Dkeep Anew Az".into(), Err("恢复失败：keep 现在是目录".into())));
        assert_eq!(sh(d, "cat keep/precious new z; tail -n 1 a/x"), "p\nn\nz\n9");
        // What's new in there goes to the bin first, and then there's room for it.
        sh(d, "rm .git/info/exclude; mkdir -p keep/a/b");
        let r = at(d);
        assert_eq!((run(d, &r, &Op::Drop(r.files.clone())).unwrap().pop(), short(d), sh(d, "cat keep")), (Some(Did::Said("已放弃更改，新文件已移到回收站".into())), "".into(), "k".into()));
        // More was written into it.
        sh(d, "echo 9 >> a/x");
        let r = at(d);
        sh(d, "echo 10 >> a/x");
        assert_eq!((run(d, &r, &Op::Drop(r.files.clone())), sh(d, "tail -n 1 a/x")), (Err("放弃失败：a/x 已发生变化，请重新确认".into()), "10".into()));
        sh(d, "git restore a/x");
        // One that git has been told of since isn't what was seen.
        sh(d, "echo n > new; echo 9 >> a/x");
        let r = at(d);
        sh(d, "git add new");
        assert_eq!(run(d, &r, &Op::Drop(r.files.clone())), Err("放弃失败：new 已发生变化，请重新确认".into()));
        assert_eq!(sh(d, "cat new; tail -n 1 a/x"), "n\n9");
    }
    #[test]
    fn repositories_inside_are_left_alone() {
        let p = place("nested");
        let d = &p.0;
        begin(d);
        sh(d, &format!("mkdir n e; cd n; git init -q -b main; {ME}; echo 1 > f; git add f; git commit -qm x; cd ../e; git init -q; echo z > z; cd ..; echo n > new"));
        let r = at(d);
        assert_eq!((names(&r.files), r.files.iter().filter(|f| f.is_nested()).count()), ("Ae/ An/ Anew".into(), 2));
        // There's nothing yet that this one could write down of it. Nothing is prepared then.
        assert_eq!((bad(d, Op::Stage(r.files.clone())), bad(d, commits(d, "x", Some(r.files.clone())))), ("暂存失败：e/ 是另一个 Git 仓库，且尚无提交".into(), "暂存失败：e/ 是另一个 Git 仓库，且尚无提交".into()));
        assert_eq!(at(d).staged.len(), 0);
        go(d, Op::Stage(vec![one(&r.files, "n/")])).unwrap();
        assert_eq!(names(&at(d).staged), "An");
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!(names(&at(d).files), "Ae/ An/ Anew");
        assert!(bad(d, Op::Drop(r.files)).contains("是另一个 Git 仓库") && d.join("new").exists());
    }
    #[test]
    fn what_takes_too_long_can_be_stopped() {
        let p = place("stop");
        let d = &p.0;
        shared(d);
        sh(d, "echo 1 > 1; git add 1; git commit -qm one; printf '#!/bin/sh\\necho $$ >> \"%s/.git/pids\"\\nexec sleep 300\\n' \"$PWD\" > .git/ssh; chmod +x .git/ssh; git config core.sshCommand \"$PWD/.git/ssh\"; git remote set-url origin ssh://nowhere.invalid/x");
        let lives = |p: i32| std::fs::read_to_string(format!("/proc/{p}/stat")).is_ok_and(|s| !s.contains(") Z "));
        let r = at(d);
        // Someone else's, which has nothing to do with it.
        let mut own = Command::new("sleep").arg("300").spawn().unwrap();
        for (op, said) in [(push(d), "已取消推送。远程仓库可能已收到提交，请获取后确认"), (Op::Fetch, "已取消获取"), (Op::Pull(None), "已取消拉取")] {
            std::fs::remove_file(d.join(".git/pids")).ok();
            let stop = Stop::default();
            assert!(op.waits());
            let (s, r, at_, o) = (stop.clone(), r.clone(), d.clone(), op.clone());
            let t = std::thread::spawn(move || super::run(&at_, &r, &o, &s));
            let begun = Instant::now();
            let pid: i32 = loop { if let Some(p) = std::fs::read_to_string(d.join(".git/pids")).ok().and_then(|s| s.trim().parse().ok()) { break p; } assert!(begun.elapsed().as_secs() < 20); std::thread::sleep(Duration::from_millis(5)); };
            assert!(lives(pid) && stop.ask(), "{op:?}");
            let v = t.join().unwrap();
            assert!(matches!(&v, Err(e) if e == said) || matches!(&v, Ok(v) if v.last() == Some(&Did::Bad(said.into()))), "{op:?} {v:?}");
            let begun = Instant::now();
            while lives(pid) { assert!(begun.elapsed().as_secs() < 5, "{op:?}"); std::thread::sleep(Duration::from_millis(5)); }
            assert!(!stop.ask() && !d.join(".git/index.lock").exists());
        }
        assert!(lives(own.id() as i32));
        own.kill().unwrap();
        own.wait().unwrap();
        // The commit stays if only the rest was to stop.
        let stop = Stop::default();
        stop.ask();
        sh(d, "echo 2 > 2; git add 2");
        let v = super::run(d, &at(d), &Op::Commit { text: "two".into(), all: None, seen: at(d).staged, amend: None, on: "main".into(), then: Then::Push(at(d).goal.unwrap()) }, &stop).unwrap();
        assert!(v[0] == Did::Committed("two".into()) && v[1] == Did::Said("已提交 1 个文件。已取消，未推送".into()), "{v:?}");
    }
    #[test]
    fn secrets_are_told_to_nobody() {
        for n in [".env", "a/.env.local", "prod.env", ".envrc", "id_ecdsa", "id_dsa", "id_ed25519", "id_ecdsa_sk", ".npmrc", ".netrc", ".pypirc", ".pgpass", "x.jks", "x.KeyStore", "AuthKey.p8", "x.p12", "x.pfx", "x.ppk", "x.pem", "x.key", ".aws/credentials", ".docker/config.json", ".git-credentials", "secrets.toml", "token.txt"] { assert!(secret(n), "{n}"); }
        for n in [".env.example", "id_rsa.pub", "keys.rs", "keyboard.toml", "tokens.css", "tokenizer.rs", "config.json", "environment.ts"] { assert!(!secret(n), "{n}"); }
        let p = place("secret");
        let d = &p.0;
        begin(d);
        sh(d, "echo KEY=old1 > .env; echo KEY=old2 > .npmrc; echo KEY=old3 > id_dsa; echo KEY=old4 > secrets.rs; git add .; git commit -qm e; echo KEY=new1 > .env; mv id_dsa plain; git add -N plain; rm .npmrc; echo KEY=new5 > x.p8; echo KEY=new4 > secrets.rs; echo seen >> keep");
        let r = at(d);
        assert_eq!((names(&r.files), Git::risky(&r.files), Git::touchy(&r.files)), ("M.env D.npmrc Mkeep Rplain Msecrets.rs Ax.p8".into(), vec!["plain".to_owned(), "x.p8".into()], vec![".env".to_owned()]));
        sh(d, "printf '#!/bin/sh\\ncat > \"%s\"\\necho msg\\n' \"$PWD/.git/asked\" > .git/agent; chmod +x .git/agent");
        let ask = || Op::Words { agent: d.join(".git/agent").to_string_lossy().into(), model: String::new() };
        for staged in [false, true] {
            if staged { sh(d, "git add -A"); }
            assert_eq!(go(d, ask()).unwrap(), [Did::Words("msg".into())]);
            let s = sh(d, "cat .git/asked");
            assert!(!s.contains("KEY=") && s.contains("+seen") && s.contains("### M .env"), "{s}");
        }
        // With another name it's still the same.
        sh(d, "git reset -q --hard; printf 'TOKEN=abcdef\nother words\n' > .env; git commit -qam t; cp .env copy.txt; mv .env conf.txt; echo seen >> keep");
        for staged in [false, true] {
            if staged { sh(d, "git add -A"); }
            go(d, ask()).unwrap();
            let s = sh(d, "cat .git/asked");
            assert!(!s.contains("TOKEN") && s.contains("+seen") && s.contains("conf.txt") && s.contains("copy.txt"), "{s}");
        }
    }
    #[test]
    fn looking_runs_nothing_of_the_repository() {
        let p = place("runs");
        let d = &p.0;
        begin(d);
        sh(d, "git -c protocol.file.allow=always submodule --quiet add \"file://$PWD\" sub; git commit -qm sub");
        // Every way there is to name a program for files. The name of one has what's hard to write in it.
        sh(d, "cat > .gitattributes <<E
* filter=x diff=y
keep filter=a=b.c
E
            for k in clean smudge process; do git config filter.x.$k \"touch '$PWD/.git/ran-$k'; cat\"; git config filter.a=b.c.$k \"touch '$PWD/.git/ran-odd-$k'; cat\"; done
            git config filter.x.required true; git config diff.y.textconv \"touch '$PWD/.git/ran-textconv'; cat\"; git config diff.y.command \"touch '$PWD/.git/ran-command'\"; git config diff.external \"touch '$PWD/.git/ran-external'\"; git config core.fsmonitor \"touch '$PWD/.git/ran-fsmonitor'\"
            git config core.pager \"touch '$PWD/.git/ran-pager'\"; echo 9 >> a/x; echo 9 >> keep; echo n > new; touch -d 2001-01-01 '一 个.txt'");
        let ran = || sh(d, "ls .git | grep ^ran || true");
        let r = seen(d, true, 200);
        assert_eq!(names(&r.files), "A.gitattributes Ma/x Mkeep Anew");
        for f in &r.files { diff(d, f, &Of { path: f.path.clone(), ..Of::default() }); }
        assert_eq!(changed(d, &one(&r.files, "a/x"), false).last(), Some(&('+', 4, "9".into())));
        all(&r);
        told(d, &r.files, &Of::default(), true);
        inside(d, &r.head).unwrap();
        sums(d, &[r.head.clone()]);
        crate::head::read(d).unwrap();
        crate::turns::shot(d, &d.join(".git/stores")).unwrap();
        assert_eq!(ran(), "");
        // One in here has its own.
        sh(d, "cd sub; echo '* filter=x' > .gitattributes; git config filter.x.clean \"touch '$PWD/../.git/ran-sub'; cat\"; echo 9 >> a/x; git -c user.name=a -c user.email=b commit -q --allow-empty -m on; rm -f ../.git/ran*");
        assert_eq!(at(d).subs, ["sub"]);
        crate::head::read(d).unwrap();
        assert_eq!(ran(), "");
        // What the user has it do is done in full.
        sh(d, "git config --unset filter.x.process");
        go(d, Op::Stage(vec![one(&r.files, "a/x")])).unwrap();
        assert!(ran().contains("ran-clean"));
    }
    #[test]
    fn names_that_are_no_text() {
        let p = place("bytes");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\n' > \"$(printf 'bad\\377name')\"; printf '1\\n' > \"$(printf 'x\\303')\"; printf '1\\n' > \"$(printf 'own\\364\\217\\276\\200')\"; mkdir \"$(printf '\\200')\"; printf '1\\n' > \"$(printf '\\200/in')\"");
        let r = at(d);
        assert_eq!((r.files.len(), r.files.iter().map(|f| shown(&f.path).into_owned()).collect::<Vec<_>>().concat().matches('\u{fffd}').count()), (4, 7));
        for f in &r.files { assert_eq!((real(&named(&real(&f.path))), changed(d, f, false), f.lines), (real(&f.path), vec![('+', 1, "1".into())], Some((1, 0)))); }
        go(d, Op::Stage(r.files.clone())).unwrap();
        let s = at(d);
        assert_eq!((s.staged.len(), s.files.len()), (4, 0));
        for f in &s.staged { assert_eq!((changed(d, f, true).len(), f.lines), (1, Some((1, 0)))); }
        go(d, Op::Unstage(vec![s.staged[0].clone()])).unwrap();
        assert_eq!((at(d).staged.len(), at(d).files.len()), (3, 1));
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!(ok(d, commits(d, "b", Some(at(d).files))), "已提交 4 个文件");
        let id = at(d).head;
        let v = inside(d, &id).unwrap();
        for f in &v { assert_eq!(diff(d, f, &Of { commit: Some(id.clone()), staged: false, path: f.path.clone() }).hunks.len(), 1); std::fs::write(f.at(d), "2\n").unwrap(); }
        std::fs::remove_file(v[0].at(d)).unwrap();
        let v = at(d).files;
        assert_eq!((v.len(), ok(d, Op::Drop(v)), at(d).files.len()), (4, "已放弃更改".into(), 0));
        sh(d, "printf x > \"$(printf 'gone\\377')\"");
        assert_eq!((ok(d, Op::Drop(at(d).files)), short(d)), ("已移到回收站".into(), "".into()));
    }
    #[test]
    fn a_title_without_end_is_cut() {
        let p = place("title");
        let d = &p.0;
        begin(d);
        sh(d, "head -c 300000 /dev/zero | tr '\\0' 'x' > .git/m; echo '标' >> .git/m; git commit -q --allow-empty -F .git/m");
        let r = at(d);
        assert_eq!((r.log[0].title.len(), bad(d, Op::Message(r.head.clone()))), (TITLE, "上次的提交说明过长，请在终端中修改".into()));
        // It isn't lost, only too much for the field.
        assert_eq!(go(d, undo(d)).unwrap().len(), 2);
    }
    #[test]
    fn only_what_was_chosen_is_taken_out_again() {
        let p = place("out");
        let d = &p.0;
        begin(d);
        sh(d, "mkdir b; mv a/x b/x; touch a/y; git add .; git commit -qm b; rm keep; mkdir keep; echo 1 > keep/one; echo 2 > keep/two; rm -r b; echo f > b; echo n > new; git add -A");
        assert_eq!(names(&at(d).staged), "Ab Db/x Dkeep Akeep/one Akeep/two Anew");
        // A file can't be there together with one that's in it.
        let all = at(d).staged;
        assert_eq!((bad(d, Op::Unstage(vec![one(&all, "keep")])), bad(d, Op::Unstage(vec![one(&all, "b/x")]))), ("取消暂存失败：keep 现在是目录，其中有已暂存的文件，请一起取消暂存".into(), "取消暂存失败：b/x 所在的目录现在是已暂存的文件，请一起取消暂存".into()));
        assert_eq!(names(&at(d).staged).len(), names(&all).len());
        go(d, Op::Unstage(vec![one(&all, "keep/one"), one(&all, "b")])).unwrap();
        assert_eq!(names(&at(d).staged), "Db/x Dkeep Akeep/two Anew");
        go(d, Op::Unstage(vec![one(&all, "keep"), one(&all, "keep/two"), one(&all, "b/x")])).unwrap();
        assert_eq!((names(&at(d).staged), names(&at(d).files), sh(d, "cat b keep/one keep/two")), ("Anew".into(), "Ab Db/x Dkeep Akeep/one Akeep/two".into(), "f\n1\n2".into()));
        // One that was prepared while there was a folder only on the disk.
        sh(d, "git reset -q --hard; git clean -fdq; rm keep; git add -A; mkdir keep; echo 1 > keep/one");
        go(d, Op::Unstage(at(d).staged)).unwrap();
        assert_eq!((names(&at(d).staged), names(&at(d).files)), ("".into(), "Dkeep Akeep/one".into()));
    }
    #[test]
    fn files_are_only_read_when_they_have_changed() {
        let p = place("known");
        let d = &p.0;
        begin(d);
        sh(d, "for i in 1 2 3; do seq $i > n$i; done");
        let known = Known::default();
        let look = || match super::find(d, false, 9, &known) { Found::Repo(r) => r.files.iter().map(|f| f.lines.map(|l| l.0)).collect::<Vec<_>>(), f => panic!("{f:?}") };
        assert_eq!((look(), known.lock().unwrap().len()), (vec![Some(1), Some(2), Some(3)], 3));
        // What's known is believed, so that it's clear that nobody reads them.
        for n in known.lock().unwrap().values_mut() { *n = Some(9); }
        assert_eq!(look(), [Some(9); 3]);
        sh(d, "echo more >> n1; rm n3");
        assert_eq!((look(), known.lock().unwrap().len()), (vec![Some(2), Some(9)], 2));
    }
    #[test]
    fn what_came_of_it_says_where() {
        let p = place("where");
        let d = &p.0;
        begin(d);
        sh(d, "echo 9 >> a/x; mkdir -p two; printf '#!/bin/sh\\ncat > /dev/null\\nsleep .3\\necho msg\\n' > .git/agent; chmod +x .git/agent; git init -q two");
        let mut g = Git::new(Some(Waker::idle()));
        let mut all = vec![];
        let mut wait = |g: &mut Git, on: &dyn Fn(&Git) -> bool| { let t = Instant::now(); while !on(g) { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(Duration::from_millis(5)); all.extend(g.take().1); } };
        g.look(&d.to_string_lossy());
        wait(&mut g, &|g| g.repo().is_some());
        act(&mut g, Op::Words { agent: d.join(".git/agent").to_string_lossy().into(), model: String::new() }).unwrap();
        // Another folder is looked at before it's done.
        g.look(&d.join("two").to_string_lossy());
        assert_eq!((g.busy, act(&mut g, Op::Fetch)), (Some("正在生成提交说明"), Err("正在生成提交说明")));
        wait(&mut g, &|g| g.busy.is_none() && g.repo().is_some());
        assert_eq!((all, g.repo().unwrap().root == d.join("two")), (vec![(d.clone(), Did::Words("msg".into()))], true));
    }
    fn text(p: PathBuf) -> String { std::fs::read_to_string(p).unwrap_or_default() }
    fn make(d: &Path, name: &str, body: &str) { sh(d, &format!("cat > .git/hooks/{name} <<'E'\n#!/bin/sh\n{body}\nE\nchmod +x .git/hooks/{name}")); }
    #[test]
    fn what_git_settles_by_itself_is_taken_back_too() {
        let p = place("late");
        let d = &p.0;
        shared(d);
        // It's told not to: that would end with nothing torn, and still not be over.
        sh(d, "cd other; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q; git config rerere.enabled true; git config rerere.autoUpdate true; git merge -q origin/main >/dev/null 2>&1 || true; echo both > keep; git add keep; git commit -qm x; git reset -q --hard HEAD~1; git config branch.main.mergeOptions --no-stat");
        let was = state(d);
        let why = bad(d, Op::Pull(None));
        assert_eq!(why, "拉取失败：与远程有冲突，本地内容未改变。冲突文件：keep");
        assert_eq!((state(d), at(d).held()), (was, None));
    }
    #[test]
    fn what_fails_without_a_word_has_failed() {
        let mut c = Command::new("sh");
        c.args(["-c", "echo half; exit 1"]);
        assert_eq!(done(c, None), Err("half".into()));
    }
    #[test]
    fn it_is_only_done_where_it_was_asked_about() {
        let p = place("wheres");
        let d = &p.0;
        begin(d);
        sh(d, "printf 'wt\\n' > .git/info/exclude; git worktree add -q -b two wt; echo a > notes.md; echo B-work > wt/notes.md; printf '1\\nq\\n3\\n' > a/x; printf '1\\nB\\n3\\n' > wt/a/x; echo mine > a/notes.md");
        let (w, r) = (d.join("wt"), at(d));
        let why = Err("此目录的 Git 仓库已更换，未执行任何操作，请重新确认".to_owned());
        let ops = [Op::Drop(r.files.clone()), Op::Stage(r.files.clone()), Op::Pull(None), Op::Switch("main".into()), Op::Branch("new".into()), commits(d, "x", Some(r.files.clone()))];
        // Another one is there, there's none that's known of, or it's below that.
        for op in &ops { assert_eq!((run(&w, &r, op), run(d, &Repo::default(), op), run(&d.join("a"), &Repo::default(), op)), (why.clone(), why.clone(), why.clone()), "{op:?}"); }
        assert_eq!((text(w.join("notes.md")), text(w.join("a/x")), text(d.join("notes.md")), text(d.join("a/notes.md"))), ("B-work\n".into(), "1\nB\n3\n".into(), "a\n".into(), "mine\n".into()));
        assert_eq!((at(d).branches.len(), at(d).staged.len(), at(&w).staged.len()), (2, 0, 0));
        assert_eq!(run(d, &Repo::default(), &Op::Init), Err("此目录中刚刚新建了 Git 仓库，请重新确认".into()));
        // It's begun anew in the same place, or gone.
        sh(d, "git worktree remove --force wt; mv .git old; echo gitdir: old > .git");
        assert_eq!(run(d, &r, &ops[0]), why);
        sh(d, "rm .git");
        assert_eq!((run(d, &r, &ops[0]), text(d.join("notes.md"))), (why, "a\n".into()));
        // The folder for it is asked about, and it's done at the top all the same.
        sh(d, "mv old .git");
        let mut g = Git::new(Some(Waker::idle()));
        let wait = |g: &mut Git, on: &dyn Fn(&Git) -> bool| { let t = Instant::now(); while !on(g) { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(Duration::from_millis(5)); g.take(); } };
        g.look(&d.join("a").to_string_lossy());
        assert!(g.site().is_none());
        wait(&mut g, &|g| g.repo().is_some());
        let at_ = g.site().unwrap();
        // What's looked at by then doesn't matter, nor if nothing is.
        g.rest();
        g.act(at_, Op::Drop(vec![one(&r.files, "notes.md")])).unwrap();
        assert!(g.mends);
        wait(&mut g, &|g| g.busy.is_none());
        assert!(!g.mends && !d.join("notes.md").exists() && d.join("a/notes.md").exists());
    }
    #[test]
    fn a_name_with_the_end_of_a_line_in_it() {
        let p = place("line");
        let d = p.0.join("two\nlines");
        std::fs::create_dir_all(d.join("a")).unwrap();
        begin(&d);
        std::fs::write(d.join("new"), "n").unwrap();
        assert_eq!((at(&d).root == d, ok(&d, Op::Drop(at(&d).files)), d.join("new").exists()), (true, "已移到回收站".into(), false));
    }
    #[test]
    fn only_what_was_seen_is_committed() {
        let p = place("exact");
        let d = &p.0;
        begin(d);
        let why = "提交失败：暂存的文件已发生变化，请重新确认要提交的内容";
        let last = || sh(d, "git log -1 --format=%s");
        // The same file, changed like before, but something else is in it.
        sh(d, "echo shown > a/x; git add a/x");
        for more in ["echo OTHER > a/x; git add a/x", "git update-index --chmod=+x a/x"] {
            let op = commits(d, "m", None);
            sh(d, more);
            let was = sh(d, "git diff --cached");
            assert_eq!((bad(d, op), last(), sh(d, "git diff --cached")), (why.into(), "开始".into(), was));
        }
        // It's the same, but what it's compared with isn't.
        let op = commits(d, "m", None);
        sh(d, "t=$(git write-tree); echo base > a/x; git commit -qam base; git read-tree $t; git checkout-index -f a/x");
        assert_eq!((bad(d, op), last()), (why.into(), "base".into()));
        // Another look, and it goes.
        assert_eq!((ok(d, commits(d, "m", None)), sh(d, "git show HEAD:a/x")), ("已提交 1 个文件".into(), "OTHER".into()));
        // A new text for the last one goes by the same.
        let op = amends(d, "better", None);
        sh(d, "echo added > keep; git add keep");
        assert_eq!((bad(d, op), last()), (why.into(), "m".into()));
        sh(d, "git reset -q --hard");
        // With nothing prepared it's the files themselves: written to, as long as before.
        sh(d, "echo two > a/x; echo n > new");
        for f in ["a/x", "new"] {
            let op = commits(d, "all", Some(at(d).files));
            sh(d, &format!("echo owt > {f}"));
            assert_eq!((bad(d, op), last(), at(d).staged.len()), (format!("提交失败：{f} 已发生变化，请重新确认要提交的内容"), "m".into(), 0));
        }
        let op = commits(d, "all", Some(at(d).files));
        sh(d, "rm new");
        assert_eq!(bad(d, op), "提交失败：new 已发生变化，请重新确认要提交的内容");
        sh(d, "echo n > new");
        // Or while they're prepared, by a filter here.
        sh(d, "echo '* filter=f' > .git/info/attributes; git config filter.f.clean 'cat; [ -e .git/late ] && echo late >> new; :'; touch .git/late");
        assert_eq!((bad(d, commits(d, "all", Some(at(d).files))), at(d).staged.len(), last()), ("提交失败：new 已发生变化，请重新确认要提交的内容".into(), 0, "m".into()));
        sh(d, "rm .git/late .git/info/attributes");
        assert_eq!((ok(d, commits(d, "all", Some(at(d).files))), short(d)), ("已提交 2 个文件".into(), "".into()));
        // A repository inside, which is at another commit by now.
        sh(d, &format!("git init -q -b main sub; cd sub; {ME}; git commit -q --allow-empty -m 1; cd ..; git add sub 2>/dev/null; git commit -qm sub; cd sub; git commit -q --allow-empty -m 2"));
        let op = commits(d, "s", Some(at(d).files));
        sh(d, "cd sub; git commit -q --allow-empty -m 3");
        assert_eq!((bad(d, op), ok(d, commits(d, "s", Some(at(d).files)))), ("提交失败：sub 已发生变化，请重新确认要提交的内容".into(), "已提交 1 个文件".into()));
    }
    #[test]
    fn work_nobody_has_seen_is_not_thrown_away() {
        let p = place("unseen");
        let d = &p.0;
        begin(d);
        sh(d, "printf 'a\\0b' > bin; echo q > '\"q\\'; git add .; git commit -qm b; printf 'a\\0c' > bin; printf '1\\nseen\\n3\\n' > a/x; echo n > new; echo r > '\"q\\'");
        // As many lines, no lines at all, or a new one: whatever it is, it's another one.
        for (f, more) in [("a/x", "printf '1\\nhours of work\\n3\\n' > a/x"), ("bin", "printf 'a\\0d' > bin"), ("new", "echo m > new"), ("a/x", "chmod +x a/x")] {
            let v = at(d).files;
            sh(d, more);
            let was = (short(d), sh(d, "git diff --binary; cat new"));
            for v in [v.clone(), vec![one(&v, f)]] { assert_eq!((bad(d, Op::Drop(v)), (short(d), sh(d, "git diff --binary; cat new"))), (format!("放弃失败：{f} 已发生变化，请重新确认"), was.clone())); }
        }
        // Something else is prepared for it, so that's what it would become.
        let v = at(d).files;
        sh(d, "git update-index --cacheinfo 100644,$(git rev-parse HEAD:keep),a/x");
        assert_eq!(bad(d, Op::Drop(v)), "放弃失败：a/x 已发生变化，请重新确认");
        sh(d, "git reset -q");
        // What was thrown away can still be found.
        assert_eq!((ok(d, Op::Drop(at(d).files)), short(d)), ("已放弃更改，新文件已移到回收站".into(), "".into()));
        let lost = sh(d, "git fsck --lost-found >/dev/null 2>&1; cat .git/lost-found/other/*");
        assert!(lost.contains("hours of work") && lost.contains("a\0d") && lost.contains("r\n"), "{lost:?}");
    }
    #[test]
    fn what_went_to_the_bin_is_said() {
        use std::os::unix::fs::PermissionsExt;
        let p = place("bin");
        let d = &p.0;
        begin(d);
        sh(d, "mkdir shut; echo 1 > shut/one; echo 2 > two; echo 3 > three; echo 9 >> a/x");
        let mode = |m| std::fs::set_permissions(d.join("shut"), std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        // Someone who may do everything can't be kept out.
        if std::fs::write(d.join("shut/try"), "").is_ok() { return; }
        assert!(bad(d, Op::Drop(vec![one(&at(d).files, "shut/one")])).starts_with("放弃失败：无法移到回收站。"));
        let why = bad(d, Op::Drop(at(d).files));
        assert!(why.starts_with("仅部分完成：2 个新文件已移到回收站，shut/one 未移走，其他更改未放弃。"), "{why}");
        assert_eq!(names(&at(d).files), "Ma/x Ashut/one");
        mode(0o755);
    }
    /// A repository that was cloned without this one file, which is only to be had by running the program it names.
    fn partly(d: &Path, what: &str) { sh(d, &format!("b=$(git rev-parse {what}); git config core.repositoryformatversion 1; git config extensions.partialClone origin; git remote add origin ssh://nowhere.invalid/x; git config remote.origin.promisor true; git config core.sshCommand \"touch '$PWD/.git/RAN'; false\"; rm -f .git/objects/$(echo $b | cut -c1-2)/$(echo $b | cut -c3-)")); }
    #[test]
    fn a_look_gets_nothing_from_elsewhere() {
        let p = place("lazy");
        let d = &p.0;
        begin(d);
        sh(d, "seq 1 200 > big; git add big; git commit -qm b; cp big big2; echo x >> big2; git rm -q --cached big; git add big2; echo z > keep");
        partly(d, "HEAD:big");
        let ran = || d.join(".git/RAN").exists();
        assert!(crate::head::read(d).unwrap().dirty);
        // Which of them has another name isn't known then, but they're all there.
        let r = at(d);
        assert_eq!((names(&r.staged), names(&r.files)), ("Dbig Abig2".into(), "Abig Mkeep".into()));
        let note = Some("内容尚未下载，请在终端中运行 git diff 以获取");
        assert_eq!(diff(d, &one(&r.staged, "big"), &Of { staged: true, path: "big".into(), ..Of::default() }).note, note);
        assert_eq!(inside(d, &r.head).map_err(Some).unwrap_err().as_deref(), note);
        all(&r);
        told(d, &r.staged, &Of { staged: true, ..Of::default() }, true);
        sums(d, &[r.head.clone()]);
        crate::turns::shot(d, &d.join(".git/stores")).unwrap();
        assert!(!ran());
        // It can still be committed.
        assert_eq!((ok(d, commits(d, "x", None)), ran()), ("已提交 2 个文件".into(), false));
    }
    #[test]
    fn a_repository_inside_runs_nothing_either() {
        let p = place("inner");
        let d = &p.0;
        begin(d);
        sh(d, &format!("git init -q -b main sub; cd sub; {ME}; echo 1 > f; git add f; git commit -qm 1; cd ..; git add sub 2>/dev/null; git commit -qm sub; cd sub; echo 2 > f; git commit -qam 2; git config diff.external \"touch '$PWD/../.git/RAN'; true\"; cd ..; git config diff.submodule diff"));
        let r = at(d);
        let of = Of { path: "sub".into(), ..Of::default() };
        assert_eq!(diff(d, &one(&r.files, "sub"), &of).hunks[0].lines.len(), 2);
        sh(d, "git commit -qam next");
        let id = at(d).head;
        assert_eq!(diff(d, &inside(d, &id).unwrap()[0], &Of { commit: Some(id), ..of }).hunks[0].lines.len(), 2);
        assert!(!d.join(".git/RAN").exists());
    }
    #[test]
    fn hooks_get_what_they_would_from_a_terminal() {
        let p = place("hooks");
        let d = &p.0;
        shared(d);
        make(d, "pre-commit", "if git diff --cached --name-only -- '*.js' | grep -q .; then echo js is not allowed >&2; exit 1; fi");
        sh(d, "echo 1 > b.js; git add b.js");
        assert_eq!((bad(d, commits(d, "m", None)), at(d).log.len()), ("提交失败：js is not allowed".into(), 1));
        sh(d, "rm .git/hooks/pre-commit");
        ok(d, commits(d, "m", None));
        make(d, "pre-push", "if git ls-files -- '*.js' | grep -q .; then echo js stays here >&2; exit 1; fi");
        assert_eq!(bad(d, push(d)), "推送失败：js stays here\nfailed to push some refs to '".to_owned() + &d.join("far.git").to_string_lossy() + "'");
        make(d, "post-checkout", "git ls-files -- '*.js' > .git/seen");
        ok(d, Op::Branch("b".into()));
        assert_eq!(text(d.join(".git/seen")), "b.js\n");
        // This runs it too, and what's restored is no pattern all the same.
        std::fs::remove_file(d.join(".git/seen")).unwrap();
        sh(d, "echo 1 > '*'; git add .; git commit -qm star; echo 2 > '*'; echo 2 > keep");
        ok(d, Op::Drop(vec![one(&at(d).files, "*")]));
        assert_eq!((short(d), text(d.join(".git/seen"))), (" M keep".into(), "b.js\n".into()));
        let c = begun(d);
        let gone: Vec<_> = c.get_envs().filter(|e| e.1.is_none()).map(|e| e.0.to_string_lossy().into_owned()).collect();
        assert!(["GIT_DIR", "GIT_COMMON_DIR", "GIT_LITERAL_PATHSPECS"].iter().all(|v| gone.iter().any(|g| g == v)), "{gone:?}");
    }
    #[test]
    fn it_goes_where_git_would_push_it() {
        let p = place("fork");
        let d = &p.0;
        shared(d);
        sh(d, "git init -q --bare -b main fork.git; echo fork.git >> .git/info/exclude; git remote add fork \"$PWD/fork.git\"; echo 3 > keep; git commit -qam 3");
        assert_eq!(to(d).unwrap().1, "origin/main");
        // The user pushes to a place of their own, and still pulls from the other.
        sh(d, "git config remote.pushDefault fork");
        assert_eq!((to(d), at(d).other, at(d).upstream), (Some((1, "fork/main".into(), true)), None, Some("origin/main".into())));
        sh(d, "cd other; echo o > o; git add o; git commit -qm o; git push -q");
        assert_eq!(ok(d, sync(d)), "已拉取 1 个提交，已与本地提交合并，已推送到 fork/main");
        assert_eq!((sh(d, "git -C fork.git log -1 --format=%p | wc -w"), sh(d, "git -C far.git log -1 --format=%s"), at(d).upstream, to(d)), ("2".into(), "o".into(), Some("origin/main".into()), None));
        // For this branch alone, and then with other names there.
        sh(d, "git config branch.main.pushRemote origin");
        assert_eq!(to(d).unwrap().1, "origin/main");
        sh(d, "git config --unset branch.main.pushRemote; git config remote.fork.push 'refs/heads/*:refs/heads/me/*'");
        assert_eq!((ok(d, push(d)), sh(d, "git -C fork.git branch --format='%(refname:short)'")), ("已推送到 fork/me/main".into(), "main\nme/main".into()));
        // It isn't a branch that it goes to.
        sh(d, "git config remote.fork.push 'refs/heads/*:refs/for/*'");
        assert_eq!((at(d).goal, at(d).stuck()), (None, "推送失败：Git 设置的推送目标不是分支，请在终端中推送"));
        // Nothing is set, and there's only one other place.
        sh(d, "git config --unset remote.fork.push; git config --unset remote.pushDefault; git switch -qc new; git remote remove origin");
        assert_eq!(to(d).unwrap().1, "fork/new");
    }
    #[test]
    fn nothing_else_is_pushed_along() {
        let p = place("along");
        let d = &p.0;
        shared(d);
        sh(d, "git config push.followTags true; echo 2 > keep; git commit -qam 2; git tag -a secret -m x");
        assert_eq!((ok(d, push(d)), sh(d, "git -C far.git tag")), ("已推送到 origin/main".into(), "".into()));
        sh(d, &format!("echo subfar.git >> .git/info/exclude; git init -q --bare -b main subfar.git; git clone -q subfar.git sub 2>/dev/null; cd sub; {ME}; git switch -qc main 2>/dev/null || true; echo 1 > f; git add f; git commit -qm s1; git push -q -u origin main; cd ..; git -c protocol.file.allow=always submodule --quiet add \"$PWD/subfar.git\" sub; git commit -qm sub; git push -q; cd sub; echo 2 > f; git commit -qam s2; cd ..; git add sub; git commit -qm bump; git config push.recurseSubmodules on-demand"));
        assert_eq!(bad(d, push(d)), "推送失败：sub 是另一个 Git 仓库，其中有未推送的提交，请先在该目录中推送");
        assert_eq!((sh(d, "git -C subfar.git log --format=%s -1 main"), sh(d, "git -C far.git log --format=%s -1 main")), ("s1".into(), "sub".into()));
        // Someone who hasn't set that isn't kept from it, as git wouldn't.
        sh(d, "git config --unset push.recurseSubmodules");
        assert_eq!((ok(d, push(d)), sh(d, "git -C subfar.git log --format=%s -1 main")), ("已推送到 origin/main".into(), "s1".into()));
    }
    #[test]
    fn ignored_files_are_not_written_over() {
        let p = place("ignored");
        let d = &p.0;
        shared(d);
        sh(d, "printf 'env.local\\ncache\\n' >> .git/info/exclude; git switch -qc side; echo theirs > env.local; git add -f env.local; git commit -qm env; git switch -q main; echo ONLY > env.local");
        let why = "切换失败：env.local 未被 Git 跟踪，side 中有同名文件，切换会覆盖本地文件。请先移走";
        assert_eq!((bad(d, Op::Switch("side".into())), text(d.join("env.local")), at(d).branch), (why.into(), "ONLY\n".into(), "main".into()));
        let op = Op::BranchAt("new".into(), sh(d, "git rev-parse side"));
        assert_eq!((bad(d, op), text(d.join("env.local")), at(d).branches.len()), (why.replace("side", "new"), "ONLY\n".into(), 2));
        // The remote has it: alone, with commits on both sides, and one after the other.
        let why = |f: &str| format!("拉取失败：{f} 未被 Git 跟踪，远程有同名文件，拉取会覆盖本地文件。请先移走");
        sh(d, "cd other; echo theirs > env.local; echo c > cache; git add -f .; git commit -qm e; git push -q; cd ..; mkdir -p cache/deep; echo c > cache/deep/c");
        let same = |of: &str| { let was = sh(d, "git log -1 --format=%H"); assert_eq!((bad(d, Op::Pull(None)), sh(d, "cat env.local cache/deep/c"), sh(d, "git log -1 --format=%H"), short(d)), (why("cache、env.local"), "ONLY\nc".into(), was, "".into()), "{of}"); };
        same("alone");
        sh(d, "echo m > mine; git add mine; git commit -qm mine");
        same("both");
        sh(d, "git config pull.rebase true");
        same("one after the other");
        sh(d, "rm -r cache; mv env.local away; echo away >> .git/info/exclude");
        assert_eq!((ok(d, Op::Pull(None)), text(d.join("env.local"))), ("已拉取 1 个提交，本地提交已接在其后".into(), "theirs\n".into()));
        ok(d, push(d));
        // A folder of theirs where a file is here.
        sh(d, "echo ONLY > store; echo store >> .git/info/exclude; cd other; git pull -q; mkdir store; echo s > store/s; git add store; git commit -qm s; git push -q");
        assert_eq!((bad(d, Op::Pull(None)), text(d.join("store"))), (why("store"), "ONLY\n".into()));
        sh(d, "rm store");
        ok(d, Op::Pull(None));
        // It's kept here from now on, but not in git. That's no reason to keep out what others do, unless it's to that.
        sh(d, "git rm -q --cached env.local; git commit -qm 'env stays here'; echo ONLY > env.local; git config pull.rebase false; cd other; git pull -q; echo x > x; git add x; git commit -qm x; git push -q");
        assert_eq!((ok(d, Op::Pull(None)), text(d.join("env.local"))), ("已拉取 1 个提交，已与本地提交合并".into(), "ONLY\n".into()));
        sh(d, "cd other; echo more > env.local; git commit -qam more; git push -q");
        assert_eq!((bad(d, Op::Pull(None)), text(d.join("env.local"))), ("拉取失败：与远程有冲突，本地内容未改变。冲突文件：env.local".into(), "ONLY\n".into()));
        // The commits here are taken out for a moment to be done again, and what they took away with them.
        sh(d, "git reset -q --hard HEAD~1; git rm -q --cached env.local 2>/dev/null || true; echo ONLY > env.local; git config pull.rebase true");
        assert_eq!((bad(d, Op::Pull(None)), text(d.join("env.local"))), ("拉取失败：与远程有冲突，本地内容未改变。冲突文件：env.local".into(), "ONLY\n".into()));
    }
    #[test]
    fn pulling_goes_by_what_the_user_has_set() {
        let p = place("halves");
        let d = &p.0;
        shared(d);
        let more = |n: &str| sh(d, &format!("cd other; git pull -q; echo {n} > o{n}; git add .; git commit -qm o{n}; git push -q"));
        more("1");
        // Never without a merge, not even if there's only something new there.
        sh(d, "git config pull.ff false");
        assert_eq!((ok(d, Op::Pull(None)), at(d).log[0].parents.len()), ("已拉取 1 个提交，已与本地提交合并".into(), 2));
        assert!(at(d).log[0].title.starts_with("Merge remote-tracking branch 'origin/main'"));
        // Whoever wants the merges among their own commits to stay does that elsewhere.
        more("2");
        sh(d, "git config --unset pull.ff; git config pull.rebase merges; git switch -qc x; git commit -q --allow-empty -m x; git switch -q main; git commit -q --allow-empty -m y; git merge -q --no-edit x");
        assert_eq!((bad(d, Op::Pull(None)), at(d).log[0].parents.len()), ("拉取失败：本地有合并提交，且 Git 设置为变基时保留合并，请在终端中拉取".into(), 2));
        // The branch is gone there.
        sh(d, "git switch -qc gone; git push -q -u origin gone; git config pull.rebase false; git -C far.git branch -q -D gone");
        assert_eq!(bad(d, Op::Pull(None)), "拉取失败：远程仓库中已无此分支");
        // It follows something else by now than what was asked about.
        let r = at(d);
        sh(d, "git branch -q -u origin/main");
        assert_eq!(run(d, &r, &Op::Pull(None)), Err("拉取失败：gone 现在跟踪 origin/main，请重新确认".into()));
        // Nothing was committed here yet, and something lies about.
        sh(d, &format!("git init -q -b main empty; cd empty; {ME}; git remote add origin ../far.git; git config branch.main.remote origin; git config branch.main.merge refs/heads/main; git config pull.ff false; echo mine > keep"));
        let e = &d.join("empty");
        let at_ = || match find(e, false, 9) { Found::Repo(r) => Arc::unwrap_or_clone(r), f => panic!("{f:?}") };
        ok(d, Op::Fetch);
        sh(e, "git fetch -q");
        assert!(at_().unborn && at_().upstream.is_some(), "{:?}", at_());
        assert_eq!((run(e, &at_(), &Op::Pull(None)).unwrap().pop(), text(e.join("keep"))), (Some(Did::Bad("拉取失败：keep 未被 Git 跟踪，远程有同名文件，拉取会覆盖本地文件。请先移走".into())), "mine\n".into()));
        sh(e, "rm keep");
        assert!(matches!(run(e, &at_(), &Op::Pull(None)).unwrap().pop(), Some(Did::Said(s)) if s.starts_with("已拉取 ")));
        assert_eq!((text(e.join("keep")), at_().unborn), ("k\n".into(), false));
    }
    #[test]
    fn what_a_hook_leaves_running_is_not_waited_for() {
        let p = place("server");
        let d = &p.0;
        begin(d);
        // It goes on writing where the program itself has written.
        make(d, "post-commit", "(sleep 15; echo late; echo late >&2; sleep .2; touch .git/lives) &");
        sh(d, "echo 1 > b; git add b");
        let t = Instant::now();
        assert_eq!(ok(d, commits(d, "m", None)), "已提交 1 个文件");
        assert!(t.elapsed().as_secs_f32() < 13.0, "{:?}", t.elapsed());
        while !d.join(".git/lives").exists() { assert!(t.elapsed().as_secs() < 60); std::thread::sleep(Duration::from_millis(50)); }
        // All that was said comes, however much it was, and in pieces.
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 30 & head -c 300000 /dev/zero | tr '\\0' x; sleep .1; printf end; kill $!; sleep 4 &"]);
        let t = Instant::now();
        let v = done(c, None).unwrap().0;
        assert!(v.len() == 300003 && v.ends_with(b"end") && t.elapsed().as_secs() < 3, "{} {:?}", v.len(), t.elapsed());
        // More than it reads.
        let mut c = Command::new("true");
        c.arg("x");
        assert!(done(c, Some(&vec![b'x'; 1 << 20])).is_ok());
    }
    #[test]
    fn a_push_can_be_left_out_while_it_commits() {
        let p = place("leave");
        let d = &p.0;
        shared(d);
        make(d, "pre-commit", "touch .git/begun; while ! [ -e .git/go ]; do sleep .05; done");
        for (i, then) in [Then::Push(at(d).goal.unwrap()), Then::Sync(at(d).goal.unwrap())].into_iter().enumerate() {
            sh(d, &format!("rm -f .git/begun .git/go; echo {i} > b; git add b"));
            let then = match then { Then::Push(_) => Then::Push(at(d).goal.unwrap()), _ => Then::Sync(at(d).goal.unwrap()) };
            let mut g = Git::new(Some(Waker::idle()));
            let mut all = vec![];
            let mut wait = |g: &mut Git, on: &dyn Fn(&Git) -> bool| { let t = Instant::now(); while !on(g) { assert!(t.elapsed().as_secs() < 30); std::thread::sleep(Duration::from_millis(5)); all.extend(g.take().1); } };
            g.look(&d.to_string_lossy());
            wait(&mut g, &|g| g.repo().is_some());
            act(&mut g, Op::Commit { text: "m".into(), all: None, seen: at(d).staged, amend: None, on: "main".into(), then }).unwrap();
            wait(&mut g, &|_| d.join(".git/begun").exists());
            assert_eq!((g.waits, g.cancel(), g.cancel()), (true, Some("提交后不再推送"), Some("提交后不再推送")));
            std::fs::write(d.join(".git/go"), "").unwrap();
            wait(&mut g, &|g| g.busy.is_none());
            assert_eq!(all.iter().map(|a| &a.1).collect::<Vec<_>>(), [&Did::Committed("m".into()), &Did::Said("已提交 1 个文件。已取消，未推送".into())]);
        }
        assert_eq!((sh(d, "git -C far.git log --format=%s"), at(d).ahead), ("开始".into(), 2));
        // A pull that has begun to change files goes on to its end, and is all there is then.
        assert_eq!((sync(d).rest(), Op::Pull(None).rest(), Op::Sync(None).rest()), (Some("拉取后不再推送"), None, None));
    }
    /// What `git` would sign with: it does something first, as someone else could just then, and signs or doesn't.
    fn signs(d: &Path, first: &str, well: bool) { sh(d, &format!("cat > .git/gpg <<'E'\n#!/bin/sh\ncat > /dev/null\n[ -e .git/once ] || {{ touch .git/once; {first}; }}\n{}\nE\nchmod +x .git/gpg; rm -f .git/once; git config gpg.program \"$PWD/.git/gpg\"; git config commit.gpgsign true", if well { "echo '[GNUPG:] SIG_CREATED D' >&2; echo SIG" } else { "exit 1" })); }
    /// They have something new, and so has this one.
    fn apart_(d: &Path, theirs: &str, ours: &str) { shared(d); sh(d, &format!("cd other; {theirs}; git add .; git commit -qm t; git push -q; cd ..; {ours}; git add .; git commit -qm m; git fetch -q")); }
    #[test]
    fn only_what_it_follows_is_pulled() {
        let p = place("follows");
        let d = &p.0;
        apart_(d, "echo 0 >> a/x; echo t > t", "echo 9 >> a/x");
        // Someone asks for another branch while this is at it.
        sh(d, "cd other; git switch -qc feature; echo f > feature; git add .; git commit -qm f; git push -q origin feature; cd ..; echo 'a/x merge=slow' > .git/info/attributes; git config merge.slow.driver 'git fetch -q origin feature; true'");
        assert_eq!((ok(d, sync(d)), d.join("feature").exists()), ("已拉取 1 个提交，已与本地提交合并，已推送到 origin/main".into(), false));
        assert_eq!(sh(d, "git -C far.git log --format=%s main | LC_ALL=C sort | tr '\\n' ' '"), "Merge remote-tracking branch 'origin/main' m t 开始 ");
    }
    #[test]
    fn what_others_do_meanwhile_is_theirs() {
        const ADD: &str = "echo AI > ai.rs; echo AI > old; git add -A";
        for (i, op) in [Op::Rebase("origin/main".into()), Op::Pull(Some(false))].into_iter().enumerate() { for (j, (how, well)) in [(ADD.to_owned(), false), (ADD.to_owned(), true), (format!("{ADD}; git -c commit.gpgsign=false commit -qm AI"), true)].into_iter().enumerate() {
            let p = place(&format!("while-{i}-{j}"));
            let d = &p.0;
            apart_(d, "echo t > t", "echo m > m");
            sh(d, "echo OLD > old");
            signs(d, &how, well);
            let said = match go(d, op.clone()).unwrap().pop() { Some(Did::Said(s) | Did::Bad(s)) => s, x => panic!("{x:?}") };
            assert_eq!((text(d.join("ai.rs")), text(d.join("old")), at(d).midst, &*at(d).branch), ("AI\n".into(), "AI\n".into(), None, "main"), "{op:?} {j} {said}");
            assert_eq!((names(&at(d).staged), &*at(d).log[0].title == "AI"), if j < 2 { ("Aai.rs Aold".into(), false) } else { (String::new(), true) }, "{op:?} {j} {said}");
            assert!(match j { 1 => said.starts_with("已"), 2 => said.ends_with("出现了新的提交，请重试"), _ => said.contains("：签名失败，") } && d.join("t").exists() == (j == 1), "{said}");
        } }
    }
    #[test]
    fn what_is_in_the_place_of_a_folder_is_not_cleared_away() {
        let p = place("insides");
        let d = &p.0;
        shared(d);
        sh(d, "git switch -qc side; echo f > b; git add b; git commit -qm b; git push -q origin side:main; git switch -qc dirs main; mkdir c; echo f > c/f; git add c; git commit -qm c; git switch -q main; mkdir b; echo ONLY > b/z; echo ONLY > c; git add b c");
        let was = state(d);
        for op in [Op::Switch("side".into()), Op::BranchAt("n".into(), sh(d, "git rev-parse side")), Op::Pull(None), Op::Rebase("side".into())] { assert_eq!((bad(d, op.clone()).contains("b/z 的更改尚未提交，与"), state(d)), (true, was.clone()), "{op:?}"); }
        assert_eq!((bad(d, Op::Switch("dirs".into())), state(d)), ("切换失败：c 的更改尚未提交，与 dirs 中的内容冲突".into(), was));
        // The same for a stash, and before there's a commit.
        sh(d, "git reset -q --hard; echo f > b; git add b; git stash -q; mkdir b; echo ONLY > b/z; git add b");
        assert_eq!((bad(d, Op::Unstash(first(d), true)), text(d.join("b/z"))), ("应用贮藏失败：与本地内容有冲突，本地内容未改变，贮藏仍然保留。冲突文件：b".into(), "ONLY\n".into()));
        sh(d, &format!("git clone -q far.git other/w; cd other/w; {ME}; git checkout -q --orphan main2; git rm -rqf .; git branch -qD main; git branch -qm main; git config branch.main.remote origin; git config branch.main.merge refs/heads/main; mkdir b; echo ONLY > b/z; echo ONLY > keep; echo ONLY > mine; git add ."));
        let w = &d.join("other/w");
        let try_it = || match super::find(w, false, 9, &Known::default()) { Found::Repo(r) => run(w, &r, &Op::Pull(Some(true))).unwrap().pop(), f => panic!("{f:?}") };
        assert_eq!((try_it(), text(w.join("b/z"))), (Some(Did::Bad("拉取失败：b/z、keep 的更改尚未提交，与远程的内容冲突".into())), "ONLY\n".into()));
        sh(w, "git rm -rqf b keep");
        assert_eq!((try_it(), text(w.join("mine")), sh(w, "git status --short")), (Some(Did::Said("已拉取 2 个提交".into())), "ONLY\n".into(), "A  mine".into()));
    }
    #[test]
    fn nothing_is_pushed_that_was_not_seen() {
        let p = place("unseen");
        let d = &p.0;
        shared(d);
        // Someone commits while the remote takes its time.
        sh(d, "echo 1 > f; git add f; git commit -qm seen; printf '#!/bin/sh\\n(cd \"%s\"; echo w > w; git add w; git commit -qm WIP) >&2\\nexec git-upload-pack \"$@\"\\n' \"$PWD\" > .git/slow; chmod +x .git/slow; git config remote.origin.uploadpack \"$PWD/.git/slow\"");
        let far = || sh(d, "git -C far.git log --format=%s main | tr '\\n' ' '");
        assert_eq!((bad(d, sync(d)), far()), ("拉取失败：出现了新的提交，请重试。未推送".into(), "开始 ".into()));
        sh(d, "git config --unset remote.origin.uploadpack");
        // Or prepares something while it commits, or commits.
        for (how, why) in [("echo KEY > more; git add more", "已提交 1 个文件，另有 more 在提交过程中加入。推送失败：提交中有未确认过的文件，请查看后再推送"), ("true", "")] {
            make(d, "pre-commit", how);
            sh(d, &format!("echo '{how}' > g; git add g"));
            let g = at(d).goal.unwrap();
            for then in [Then::Push(g.clone()), Then::Sync(g)] {
                let Op::Commit { text, all, seen, amend, on, .. } = commits(d, "g", None) else { panic!() };
                if seen.is_empty() { continue; }
                let did = go(d, Op::Commit { text, all, seen, amend, on, then }).unwrap().pop();
                assert_eq!((did, far().contains("g ")), if why.is_empty() { (Some(Did::Said("已提交 1 个文件，已推送到 origin/main".into())), true) } else { (Some(Did::Bad(why.into())), false) });
            }
        }
        make(d, "post-commit", "[ -e .git/own ] && exit; touch .git/own; echo h > h; git add h; git commit -qm late; rm .git/own");
        sh(d, "echo 2 > g; git add g");
        let Op::Commit { text, all, seen, amend, on, .. } = commits(d, "again", None) else { panic!() };
        let then = Then::Push(at(d).goal.unwrap());
        assert_eq!((go(d, Op::Commit { text, all, seen, amend, on, then }).unwrap().pop(), far().contains("again")), (Some(Did::Bad("已提交 1 个文件。推送失败：出现了新的提交，请重新确认要推送的内容".into())), false));
    }
    #[test]
    fn what_stops_halfway_is_said() {
        for (i, op) in [Op::Pull(Some(false)), Op::Pull(Some(true)), Op::Rebase("origin/main".into()), Op::Switch("origin/feat".into())].into_iter().enumerate() { for ro in [false, true].into_iter().skip((i == 0) as usize) {
            let p = place(&format!("half-{i}-{ro}"));
            let d = &p.0;
            apart_(d, if ro { "echo t > keep; echo t > a/x" } else { "echo '*.bin filter=lfs' > .gitattributes; echo t > keep; echo 1 > z.bin" }, "echo m > m");
            sh(d, &format!("git -C other push -q origin HEAD:feat; git fetch -q; {}", if ro { "chmod 555 a" } else { "git config filter.lfs.smudge 'echo offline >&2; false'; git config filter.lfs.clean cat; git config filter.lfs.required true" }));
            let said = match go(d, op.clone()) { Err(s) => s, Ok(mut v) => match v.pop() { Some(Did::Bad(s) | Did::Said(s)) => s, x => panic!("{x:?}") } };
            sh(d, "chmod 755 a");
            let r = at(d);
            assert_eq!((r.midst, &*r.branch), (None, if ro && i == 3 { "feat" } else { "main" }), "{said}");
            assert!(said.ends_with("请查看更改") && !r.files.is_empty() && r.files.iter().all(|f| said.contains(&f.path)), "{op:?} {ro} {said} {}", names(&r.files));
        } }
    }
    #[test]
    fn filters_of_the_repository_do_not_get_in_the_way() {
        let p = place("clean");
        let d = &p.0;
        shared(d);
        const SET: &str = "git config filter.lfs.clean 'sed s/^/P:/'; git config filter.lfs.smudge 'sed s/^P://'; git config filter.lfs.required true";
        sh(d, &format!("{SET}; (cd other; {SET}); echo 'keep filter=lfs' > .gitattributes; git add .; git add --renormalize .; git commit -qam lfs; git push -q; cd other; git pull -q; echo theirs > keep; git commit -qam t; git push -q; cd ..; echo mine > keep; git commit -qam m; git fetch -q"));
        let was = sh(d, "git rev-parse HEAD; cat keep");
        for op in [Op::Rebase("origin/main".into()), Op::Pull(Some(true)), Op::Pull(Some(false))] { assert_eq!((bad(d, op).contains("失败：与"), at(d).midst, sh(d, "git rev-parse HEAD; cat keep")), (true, None, was.clone())); }
        // A look can't tell that this hasn't changed. Neither does it keep others from coming, nor is there something to put aside.
        sh(d, "git reset -q --hard HEAD~1; touch keep");
        assert_eq!((names(&at(d).files), bad(d, Op::Stash("s".into()))), ("Mkeep".into(), "贮藏失败：无可贮藏的更改".into()));
        assert_eq!((ok(d, Op::Pull(None)), text(d.join("keep"))), ("已拉取 1 个提交".into(), "theirs\n".into()));
        sh(d, "echo own > keep; echo n > new");
        assert_eq!((ok(d, Op::Stash("s".into())), text(d.join("keep")), ok(d, Op::Unstash(first(d), true)), text(d.join("keep"))), ("已贮藏 2 个文件的更改".into(), "theirs\n".into(), "已应用并删除贮藏".into(), "own\n".into()));
    }
    #[test]
    fn a_commit_that_was_thrown_away_there_is_still_ours() {
        let p = place("fork");
        let d = &p.0;
        shared(d);
        sh(d, "echo i > imp; git add imp; git commit -qm pushed; git push -q; cd other; echo t > t; git add t; git commit -qm t; git push -qf origin main; cd ..; echo m > m; git add m; git commit -qm m; git fetch -q");
        assert_eq!((ok(d, Op::Pull(Some(true))), sh(d, "git log --format=%s | tr '\\n' ' '")), ("已拉取 1 个提交，本地提交已接在其后".into(), "m pushed t 开始 ".into()));
    }
    #[test]
    fn what_is_written_while_it_is_put_aside_stays() {
        let p = place("putting");
        let d = &p.0;
        begin(d);
        sh(d, "echo 'new filter=slow' > .git/info/attributes; git config filter.slow.clean 'mkdir -p d; echo AI > d/ai; echo AI > ai; cat'; mkdir -p e/f; echo n > new; echo z > keep; echo '9' > a/x; git add a/x; git rm -q '一 个.txt'");
        assert_eq!((ok(d, Op::Stash("s".into())), text(d.join("ai")), text(d.join("d/ai")), short(d), d.join("e/f").exists()), ("已贮藏 4 个文件的更改".into(), "AI\n".into(), "AI\n".into(), "?? ai\n?? d/".into(), true));
        sh(d, "rm -r ai d");
        assert_eq!((ok(d, Op::Unstash(first(d), true)), short(d)), ("已应用并删除贮藏".into(), "M  a/x\n M keep\nD  \"一 个.txt\"\n?? new".into()));
        // Someone writes to one of them once it's in there.
        sh(d, "git config filter.slow.clean 'echo LATE >> keep; cat'; echo n2 > new");
        assert!(bad(d, Op::Stash("s".into())).starts_with("贮藏失败：有文件已再次更改，"));
        assert_eq!((text(d.join("keep")).ends_with("LATE\n"), text(d.join("new")), at(d).stashes.len(), names(&at(d).staged)), (true, "n2\n".into(), 0, "Ma/x D一 个.txt".into()));
        // It can't come back like this, and this can.
        sh(d, "git reset -q --hard; rm .git/info/attributes new; echo 1 > f; git add f; rm f");
        assert_eq!(bad(d, Op::Stash("s".into())), "贮藏失败：f 暂存后已被删除，请先取消暂存");
        sh(d, "git reset -q; echo N > n; git add -N n");
        assert_eq!((ok(d, Op::Stash(String::new())), text(d.join("n")), sh(d, "git stash list --format=%gs | cut -c1-12"), ok(d, Op::Unstash(first(d), true)), text(d.join("n"))), ("已贮藏 1 个文件的更改".into(), String::new(), "WIP on main:".into(), "已应用并删除贮藏".into(), "N\n".into()));
        sh(d, "git reset -q --hard; mv a/x moved; git add -N moved");
        assert_eq!((names(&at(d).files), ok(d, Op::Stash(String::new())), short(d), ok(d, Op::Unstash(first(d), true)), d.join("a/x").exists(), text(d.join("moved"))), ("Rmoved".into(), "已贮藏 1 个文件的更改".into(), String::new(), "已应用并删除贮藏".into(), false, "1\n2\n3\n".into()));
    }
    #[test]
    fn another_git_is_waited_for() {
        let p = place("lock");
        let d = &p.0;
        apart_(d, "echo t > t", "echo m > m");
        sh(d, "touch .git/index.lock");
        let lock = d.join(".git/index.lock");
        let h = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(400)); std::fs::remove_file(lock) });
        assert_eq!((ok(d, Op::Rebase("origin/main".into())), h.join().unwrap().is_ok(), d.join(".git/index.lock").exists(), at(d).midst), ("已变基到 origin/main，本地的 1 个提交已接在其后".into(), true, false, None));
    }
    #[test]
    fn a_commit_is_only_undone_on_its_branch() {
        let p = place("undone");
        let d = &p.0;
        begin(d);
        sh(d, "echo 1 > f; git add f; git commit -qm c2; git branch theirs");
        let r = at(d);
        sh(d, "git switch -q theirs");
        assert_eq!((run(d, &r, &Op::Undo(r.head.clone())), &*at(d).log[0].title), (Err("撤销失败：当前分支是 theirs，不是 main".into()), "c2"));
    }
    #[test]
    fn ways_to_merge_are_told_apart() {
        let p = place("ways");
        let d = &p.0;
        apart_(d, "echo t > t", "echo m > m");
        for how in ["branch.main.mergeOptions --ff-only", "merge.ff only", "pull.ff only"] {
            sh(d, &format!("git config {how}"));
            assert_eq!((at(d).only, bad(d, Op::Pull(None))), (true, "拉取失败：本地和远程都有新提交，Git 设置为仅快进（ff=only），无法合并。可在右上角 ⋮ 菜单中选择合并或变基".into()), "{how}");
            assert_eq!(ok(d, Op::Pull(Some(false))), "已拉取 1 个提交，已与本地提交合并", "{how}");
            sh(d, &format!("git reset -q --hard HEAD~1; git config --unset {}", how.split(' ').next().unwrap()));
        }
        sh(d, "git config branch.main.mergeOptions --squash");
        assert_eq!((bad(d, Op::Pull(None)), short(d)), ("拉取失败：不支持 Git 设置的合并选项 --squash，请在终端中拉取".into(), String::new()));
    }
    #[test]
    fn it_is_said_what_to_do_next() {
        let p = place("next");
        let d = &p.0;
        begin(d);
        make(d, "pre-commit", "exit 1");
        sh(d, "echo 1 > f; git add f");
        assert_eq!(bad(d, commits(d, "x", None)), "提交失败：提交钩子未通过，且未说明原因。请在终端中运行 git commit 查看");
        sh(d, "rm .git/hooks/pre-commit");
        signs(d, "true", false);
        assert!(bad(d, commits(d, "x", None)).starts_with("提交失败：签名失败，请检查签名密钥，"));
        sh(d, "git config commit.gpgsign false; for i in 1 2; do echo $i > keep; git commit -qam c$i; done; git format-patch -1 --stdout > .git/p; git reset -q --hard HEAD~2; echo q > keep; git commit -qam q; git am .git/p >/dev/null 2>&1 || true");
        assert_eq!(at(d).held(), Some("正在应用补丁，尚未完成".into()));
    }
    #[test]
    fn what_is_left_out_of_the_folder_stays_out() {
        let p = place("sparse");
        let d = &p.0;
        shared(d);
        sh(d, "mkdir in out; echo 1 > in/f; echo 1 > out/f; git add .; git commit -qm dirs; git push -q; cd other; git pull -q; echo t > out/f; git commit -qam t; git push -q; cd ..; echo m > out/f; git commit -qam m; git fetch -q; git sparse-checkout set --cone in a");
        let was = sh(d, "git ls-files -t; ls");
        assert_eq!((bad(d, Op::Rebase("origin/main".into())), sh(d, "git ls-files -t; ls")), ("变基失败：与 origin/main 有冲突，本地内容未改变。冲突文件：out/f".into(), was.clone()));
        sh(d, "git reset -q --hard HEAD~1");
        assert_eq!((ok(d, Op::Pull(None)), sh(d, "git ls-files -t; ls"), sh(d, "git show :out/f")), ("已拉取 1 个提交".into(), was, "t".into()));
    }
    #[test]
    fn a_file_that_is_missing_after_that_is_named() {
        let p = place("missing");
        let d = &p.0;
        begin(d);
        sh(d, "echo 'keep filter=x' > .git/info/attributes; echo z >> a/x; echo z >> keep; git config filter.x.smudge false; git config filter.x.required true");
        let r = at(d);
        assert!(bad(d, Op::Drop(r.files)).starts_with("仅部分恢复，keep 当前缺失，解决问题后再次放弃更改即可恢复："));
        sh(d, "git config --unset filter.x.smudge; git config filter.x.required false");
        assert_eq!((ok(d, Op::Drop(at(d).files)), short(d), text(d.join("keep"))), ("已放弃更改".into(), String::new(), "k\n".into()));
    }
    #[test]
    fn a_hook_that_fails_afterwards_undoes_nothing() {
        let p = place("after");
        let d = &p.0;
        begin(d);
        sh(d, "git branch b");
        make(d, "post-checkout", "echo no >&2; exit 1");
        let on = || sh(d, "git branch --show-current");
        assert_eq!((ok(d, Op::Switch("b".into())), on()), ("已切换到 b，但钩子 post-checkout 未通过：no".into(), "b".into()));
        assert_eq!((ok(d, Op::Branch("c".into())), on()), ("已新建分支 c，但钩子 post-checkout 未通过：no".into(), "c".into()));
        // One that isn't there by then is none.
        assert_eq!((bad(d, Op::Branch("b".into())), on()), ("新建失败：分支 b 已存在".into(), "c".into()));
        sh(d, "echo z >> a/x; rm keep");
        assert_eq!((ok(d, Op::Drop(at(d).files)), short(d)), ("已放弃更改，但钩子 post-checkout 未通过：no".into(), String::new()));
        make(d, "post-checkout", "exit 1");
        assert_eq!((ok(d, Op::Switch("b".into())), on()), ("已切换到 b，但钩子 post-checkout 未通过".into(), "b".into()));
        // Nothing was done at all.
        sh(d, "echo z >> keep; touch .git/index.lock");
        let was = text(d.join("keep"));
        assert!(bad(d, Op::Drop(at(d).files)).starts_with("放弃失败："));
        assert_eq!(text(d.join("keep")), was);
    }
    #[test]
    fn a_commit_that_is_there_is_said_to_be() {
        let p = place("made");
        let d = &p.0;
        begin(d);
        for (i, (hook, how, undo, why)) in [
            ("post-commit", "git config diff.context -1", "git config --unset diff.context", "已提交 2 个文件，但无法检查提交的内容："),
            ("post-commit", "echo '[' >> .git/config", "sed -i '$d' .git/config", "已提交 2 个文件，但无法读取新提交："),
        ].into_iter().enumerate() {
            sh(d, &format!("echo {i} >> keep; echo {i} > new{i}"));
            make(d, hook, how);
            let v = at(d).files;
            let said = ok(d, commits(d, "x", Some(v)));
            sh(d, &format!("{undo}\nrm .git/hooks/{hook}"));
            assert!(said.starts_with(why), "{said}");
            // What was prepared before isn't put back over it.
            assert_eq!((short(d), sh(d, "git log --format=%s | grep -c x")), (String::new(), (i + 1).to_string()), "{why}");
        }
    }
    #[test]
    fn a_stash_that_is_back_is_said_to_be() {
        let p = place("back");
        let d = &p.0;
        begin(d);
        sh(d, "echo S > keep");
        ok(d, Op::Stash(String::new()));
        make(d, "post-index-change", "grep -q S keep && git config core.bigFileThreshold no; :");
        let id = at(d).stashes[0].id.clone();
        let said = ok(d, Op::Unstash(id.clone(), true));
        sh(d, "rm .git/hooks/post-index-change; sed -i /igFileThreshold/d .git/config");
        assert!(said.starts_with("已应用贮藏，但无法读取仓库的状态，贮藏仍然保留："), "{said}");
        assert_eq!((text(d.join("keep")), at(d).stashes.len()), ("S\n".into(), 1));
    }
    #[test]
    fn why_nothing_can_be_written() {
        for e in ["fatal: unable to write loose object file: No space left on device", "致命错误：无法写入松散对象文件: 设备上没有空间", "fatal: Unable to create '/r/.git/index.lock': No space left on device", "error: unable to write: Disk quota exceeded"] { assert_eq!(brief(e), "磁盘空间或配额不足，请清理后重试"); }
        for e in ["fatal: Unable to create '/r/.git/index.lock': Permission denied", "致命错误：无法创建 '/r/.git/index.lock'：权限不够"] { assert_eq!(brief(e), "无权写入 .git 目录，请检查权限"); }
        for e in ["fatal: Unable to create '/r/.git/index.lock': Read-only file system", "致命错误：无法创建 '/r/.git/index.lock'：只读文件系统"] { assert_eq!(brief(e), "文件系统为只读，无法写入 .git 目录"); }
        for e in ["fatal: Unable to create '/r/.git/index.lock': File exists.\n\nAnother git process seems to be running", "致命错误：无法创建 '/r/.git/index.lock'：文件已存在。"] { assert!(brief(e).starts_with("另一个 Git 正在使用此仓库")); }
        // What isn't known is said as it is, and so is what a remote has no room for, and a file that can't be written.
        for e in ["Unable to create '/r/.git/index.lock': Input/output error", "remote: No space left on device", "unable to unlink old 'ro/f': Permission denied"] { assert_eq!(brief(e), e); }
        let p = place("denied");
        let d = &p.0;
        begin(d);
        sh(d, "echo z > keep; git branch b; git stash -q; echo y > keep; chmod 555 .git");
        let id = at(d).stashes[0].id.clone();
        let said = [bad(d, Op::Stage(at(d).files)), bad(d, Op::Stash(String::new())), bad(d, commits(d, "x", Some(at(d).files))), bad(d, Op::Unstash(id, false))];
        sh(d, "chmod 755 .git");
        for s in &said[..3] { assert!(s.ends_with("无权写入 .git 目录，请检查权限"), "{s}"); }
    }
    /// Others write, stage and commit all the time, and whatever this does, all of it is somewhere and nothing else has changed.
    #[test]
    #[ignore = "takes a while, and each run is another one"]
    fn others_are_at_it_all_the_time() {
        for i in 0..std::env::var("ROUNDS").ok().and_then(|n| n.parse().ok()).unwrap_or(30) {
            let p = place("busy");
            let d = &p.0;
            apart_(d, "echo t > t; echo t > keep", "for i in 1 2 3 4 5 6 7 8; do echo $i > f$i; git add f$i; git commit -qm c$i; done; echo m > m");
            if i % 4 == 3 { sh(d, "seq 400 | while read i; do echo z > n$i; done; echo z > a/x"); }
            let (dir, over) = (d.clone(), Arc::new(std::sync::atomic::AtomicBool::new(false)));
            let h = { let over = over.clone(); std::thread::spawn(move || { let mut n = 0; while !over.load(std::sync::atomic::Ordering::Relaxed) { n += 1; Command::new("sh").args(["-c", &format!("echo {n} > ai{n}; [ $(({n} % 3)) = 0 ] || git add ai{n}; [ $(({n} % 5)) != 0 ] || git -c core.hooksPath=/dev/null commit -qm ai{n}").replace("% 5)) != 0", if i % 8 < 4 { "% 5)) != 9" } else { "% 5)) != 0" })]).current_dir(&dir).stderr(Stdio::null()).env("GIT_CONFIG_GLOBAL", "/dev/null").status().unwrap(); std::thread::sleep(Duration::from_millis(n * 7 % 40)); } n }) };
            let did = go(d, [Op::Rebase("origin/main".into()), Op::Pull(Some(false)), Op::Pull(Some(true)), Op::Stash("s".into())][i % 4].clone());
            over.store(true, std::sync::atomic::Ordering::Relaxed);
            let n = h.join().unwrap();
            for k in 1..=n { assert!(text(d.join(format!("ai{k}"))) == format!("{k}\n") || sh(d, &format!("for c in stash 'stash^3'; do git show $c:ai{k} 2>/dev/null && break; done || true")) == k.to_string(), "{i} {k} of {n} {did:?}"); }
            let r = at(d);
            assert!(r.midst.is_none() && r.files.iter().chain(&r.staged).all(|f| f.path.starts_with("ai") || !f.path.contains(['k', 'f', 't', 'm'])) || i % 4 == 3, "{i} {did:?} {}", short(d));
            println!("{i} {n} {did:?}");
        }
    }
}
