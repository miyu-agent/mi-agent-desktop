//! What git says about a folder, and what the user has it do. It's all done by the program `git`, somewhere else than where the window is drawn.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::mpsc;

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
/// More of a message than this isn't kept, and more commits than that aren't counted.
const BODY: usize = 8 << 10;
const COUNT: &str = "-n1000";
/// It's found out for so many commits at a time how much they changed.
const SUMS: usize = 40;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum How { Changed, New, Gone, Moved, /** Both sides have changed it. */ Torn }
impl How { /** In a word, on a mark beside the name. */ pub fn word(self) -> &'static str { tr_as(match self { How::Changed => zh!("修改"), How::New => zh!("新建"), How::Gone => zh!("删除"), How::Moved => zh!("改名"), How::Torn => zh!("冲突") }, "file") }
    pub fn letter(self) -> &'static str { match self { How::Changed => "M", How::New => "A", How::Gone => "D", How::Moved => "R", How::Torn => "U" } }
    pub fn of(l: &str) -> Option<How> { [How::Changed, How::New, How::Gone, How::Moved, How::Torn].into_iter().find(|h| h.letter() == l) } }
#[derive(Clone, PartialEq, Debug, Hash)]
pub struct File { pub path: String, /** What it was called. */ pub was: Option<String>, pub how: How, /** Git doesn't know it yet. */ pub fresh: bool, /** Lines that are new and gone, if it has lines. */ pub lines: Option<(u32, u32)> }
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub enum RefKind { /** The branch that's checked out, or `HEAD` if none is. */ Now, Branch, /** What a remote had when it was last asked. */ Far, Tag }
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Hash)]
pub struct Ref { pub kind: RefKind, pub name: String }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Commit { pub id: String, pub title: String, /** The message after the title, or the beginning of it. */ pub body: String, pub who: String, pub mail: String, pub at: i64, /** No remote has it yet, as far as is known. */ pub here: bool, pub parents: Vec<String>, /** What points to it, in the order of the kinds. */ pub refs: Vec<Ref> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Repo { pub root: PathBuf, /** Empty when none is checked out. */ pub branch: String, /** The commit that's checked out, or empty. */ pub head: String, /** Nothing was committed yet. */ pub unborn: bool, /** The branch at a remote that this one follows, if it's there. */ pub upstream: Option<String>, /** So many commits aren't in that one, or at no remote if none is followed: 1000 stands for more then. */ pub ahead: u32, pub behind: u32,
    /** What a commit would take: how what's prepared differs from the last commit. */ pub staged: Vec<File>, /** How the files themselves differ from what's prepared, and those git doesn't know. */ pub files: Vec<File>, /** Both sides have changed them, and it isn't settled yet. */ pub torn: Vec<File>,
    /** A child is always before its parents. */ pub log: Vec<Commit>, /** There are more commits than those. */ pub more: bool, pub remotes: Vec<String>, /** Local ones first, those used last before the others, and then the ones that only a remote has. */ pub branches: Vec<String>, pub far: Vec<String>, /** What git is in the middle of, in a word for people. */ pub midst: Option<&'static str> }
impl Repo {
    /// So many commits would be pushed, and where to. The last says that the branch is new there.
    pub fn pushes(&self) -> Option<(u32, String, bool)> { let (to, new) = self.goal()?; (new || self.ahead > 0).then_some((self.ahead, to, new)) }
    /// Where the branch is pushed to, if that can be done at all.
    pub fn goes(&self) -> Option<String> { self.goal().map(|g| g.0) }
    /// The same, and whether it's new there.
    fn goal(&self) -> Option<(String, bool)> {
        if self.branch.is_empty() || self.unborn { return None; }
        if let Some(u) = &self.upstream { return Some((u.clone(), false)); }
        let r = self.remotes.iter().find(|r| *r == "origin").or(self.remotes.first())?;
        Some((format!("{r}/{}", self.branch), true))
    }
}
#[derive(Clone, PartialEq, Debug)]
pub enum Found { /** There's no repository. */ None, Repo(Box<Repo>), Bad(String) }

/// Something whose changes can be shown: a file in a commit, as it's prepared for one, or as it is.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct Of { pub commit: Option<String>, /** What's prepared, if it's in no commit. */ pub staged: bool, pub path: String }
#[derive(Clone, PartialEq, Debug)]
pub struct Hunk { /** The line it begins at, and which one that was before. */ pub at: u32, pub old: u32, /** What it's in, like the name of a function. */ pub about: String, /** `+`, `-` or a space, the number of the line, and the line. */ pub lines: Vec<(char, u32, String)> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Diff { pub hunks: Vec<Hunk>, /** Why there's nothing to show, or not all of it. */ pub note: Option<&'static str> }

/// What comes after a commit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Then { Nothing, Push, Sync }
/// What the user wants done. Nothing is ever forced, put aside or thrown away for it.
#[derive(Clone, PartialEq, Debug)]
pub enum Op {
    /** Prepares files as they are now. One that's torn counts as settled then. */ Stage(Vec<File>), /** Takes back what was prepared. The files stay as they are. */ Unstage(Vec<File>),
    /** Commits what's prepared. */ Commit { /** Empty to keep the message there is, of the last commit or for the merge. */ text: String, /** These are prepared before, and it's undone if no commit comes of it. */ all: Option<Vec<File>>, /** The last commit is replaced. */ amend: bool, then: Then },
    /** From `Repo::files`: new ones go to the bin, others become what's prepared. */ Drop(Vec<File>),
    Push, Pull, Fetch, /** Pulls, and pushes if that went well. */ Sync, /** Takes back the last commit. What was in it is prepared again. */ Undo,
    Switch(String), Branch(String), /** A new branch that begins at a commit. */ BranchAt(String, String), Init, /** Has a message written for what's prepared, or for everything if nothing is: the program that asks the AI, and which model. */ Words { agent: String, model: String },
}
impl Op { pub fn said(&self) -> &'static str { match self { Op::Stage(_) => tr("正在暂存"), Op::Unstage(_) => tr("正在取消暂存"), Op::Commit { .. } => tr("正在提交"), Op::Push => tr("正在推送"), Op::Pull => tr("正在拉取"), Op::Fetch => tr("正在获取"), Op::Sync => tr("正在同步"), Op::Undo => tr("正在撤销提交"), Op::Switch(_) | Op::Branch(_) | Op::BranchAt(..) => tr("正在切换分支"), Op::Drop(_) => tr("正在放弃改动"), Op::Init => tr("正在建立仓库"), Op::Words { .. } => tr("正在写提交说明") } } }

/// Files, and lines that are new and gone.
type Sum = (u32, u32, u32);
enum Came { Found(PathBuf, Found), Inside(String, Result<Vec<File>, String>), Sums(HashMap<String, Sum>), Did(bool, Result<Vec<Did>, String>) }

/// The folder that's looked at, and what's known of it.
pub struct Git {
    dir: Option<PathBuf>, pub found: Option<Found>, /** Another one each time that's something else. */ pub age: u32, /** The log is of everything, and not only of the branch that's checked out and the one it follows. */ pub wide: bool, /** So many commits are in it at most. */ pub most: usize,
    /** Commits that are open, and the files in them. */ pub inside: HashMap<String, Option<Rc<Vec<File>>>>,
    /** How much commits changed, as far as it was asked for and is known. */ pub sums: HashMap<String, Sum>, /** It's asked now for these, and then for those. */ asks: Vec<String>, wants: Vec<String>, /** Nothing can be found out about them. */ dark: HashSet<String>,
    pub busy: Option<&'static str>, looks: bool, again: bool, to: mpsc::Sender<Came>, from: mpsc::Receiver<Came>, waker: Option<Waker>,
}
/// What came of something.
#[derive(Clone, PartialEq, Debug)]
pub enum Did { Said(String), /** It went wrong. */ Bad(String), /** This is the message. */ Words(String), Committed, /** Files here are others now. */ Moved }

impl Git {
    pub fn new(waker: Option<Waker>) -> Git { let (to, from) = mpsc::channel(); Git { dir: None, found: None, age: 0, wide: false, most: COMMITS, inside: HashMap::new(), sums: HashMap::new(), asks: vec![], wants: vec![], dark: HashSet::new(), busy: None, looks: false, again: false, to, from, waker } }
    fn aside(&self, f: impl FnOnce() -> Came + Send + 'static) {
        let Some(w) = self.waker.clone() else { return };
        let t = self.to.clone();
        std::thread::spawn(move || { t.send(f()).ok(); w.wake(); });
    }
    /// Which commit something is from, for people.
    pub fn told(r: &Repo, id: &str) -> String { let title = r.log.iter().find(|c| c.id == id).map_or("", |c| &c.title); tr!("提交 {}{}{}", &id[..id.len().min(7)], if title.is_empty() { "" } else { crate::say::SEP }, title) }
    pub fn repo(&self) -> Option<&Repo> { match &self.found { Some(Found::Repo(r)) => Some(r), _ => None } }
    /// Looks at this folder, and once more if it's looked at already, as something may have changed since it began.
    pub fn look(&mut self, dir: &str) {
        let dir = PathBuf::from(dir);
        if self.dir.as_ref() != Some(&dir) { (self.found, self.dir) = (None, Some(dir.clone())); self.age += 1; self.forget(); }
        if self.looks { self.again = true; return; }
        self.looks = true;
        let (wide, most) = (self.wide, self.most);
        self.aside(move || { let f = find(&dir, wide, most); Came::Found(dir, f) });
    }
    /// Looks at the same folder again.
    pub fn anew(&mut self) { if let Some(d) = self.dir.clone() { self.look(&d.to_string_lossy()); } }
    /// The log is of everything from now on, or only of what's checked out.
    pub fn widen(&mut self, wide: bool) { if self.wide != wide { (self.wide, self.most) = (wide, COMMITS); self.anew(); } }
    /// Has more commits read, if there are more.
    pub fn more(&mut self) { if self.repo().is_some_and(|r| r.more && r.log.len() >= self.most) { self.most += STEP; self.anew(); } }
    fn forget(&mut self) { self.most = COMMITS; self.inside.clear(); self.sums.clear(); self.wants.clear(); self.dark.clear(); }
    /// Nothing of it is wanted any more.
    pub fn rest(&mut self) { (self.dir, self.found) = (None, None); self.age += 1; self.forget(); }
    /// The file that this is about.
    pub fn file(&self, of: &Of) -> Option<&File> {
        let one = |v: &'_ [File]| v.iter().position(|f| f.path == of.path);
        if let Some(c) = &of.commit { let v = self.inside.get(c)?.as_ref()?; return one(v).map(|i| &v[i]); }
        let r = self.repo()?;
        if of.staged { return one(&r.staged).map(|i| &r.staged[i]); }
        one(&r.files).map(|i| &r.files[i]).or_else(|| one(&r.torn).map(|i| &r.torn[i]))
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
    pub fn risky(files: &[File]) -> Vec<String> { files.iter().filter(|f| matches!(f.how, How::New | How::Moved) && secret(&f.path)).map(|f| f.path.clone()).collect() }
    pub fn act(&mut self, op: Op) {
        if self.busy.is_some() { return; }
        let root = match (&self.found, &self.dir) { (Some(Found::Repo(r)), _) => r.root.clone(), (_, Some(d)) => d.clone(), _ => return };
        self.busy = Some(op.said());
        let r = self.repo().cloned().unwrap_or_default();
        self.aside(move || { let d = run(&root, &r, &op); Came::Did(!matches!(op, Op::Words { .. }), d) });
    }
    /// Takes in what has come. True if there's something new to see.
    pub fn take(&mut self) -> (bool, Vec<Did>) {
        let (mut any, mut did) = (false, vec![]);
        while let Ok(c) = self.from.try_recv() {
            match c {
                Came::Found(d, f) => {
                    self.looks = false;
                    if std::mem::take(&mut self.again) || self.dir.as_ref() != Some(&d) { self.anew(); }
                    if self.dir.as_ref() != Some(&d) || self.found.as_ref() == Some(&f) { continue; }
                    self.found = Some(f);
                    self.age += 1;
                    any = true;
                }
                Came::Inside(id, Ok(v)) => if let Some(i) = self.inside.get_mut(&id) { *i = Some(Rc::new(v)); any = true; },
                Came::Inside(id, Err(e)) => { self.inside.remove(&id); did.push(Did::Bad(e)); }
                Came::Sums(v) => {
                    // They may be of the folder before this one, where they hurt nobody.
                    for id in std::mem::take(&mut self.asks) { if !v.contains_key(&id) { self.dark.insert(id); } }
                    any |= !v.is_empty();
                    self.sums.extend(v);
                    self.count();
                }
                Came::Did(looks, r) => {
                    self.busy = None;
                    any = true;
                    match r { Ok(v) => did.extend(v), Err(e) => did.push(Did::Bad(e)) }
                    if looks { self.anew(); }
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

/// How some files differ on the side that's meant, as a text for the right. If that's in a commit, it's against the one before.
pub fn told(root: &Path, v: &[File], of: &Of, named: bool) -> String {
    let (was, is) = match &of.commit { Some(c) => (format!("{c}^:"), Some(format!("{c}:"))), None if of.staged => ("HEAD:".into(), Some(":".into())), None => (":".to_owned(), None) };
    let v: Vec<One> = v.iter().map(|f| One::of(f, if f.how == How::Torn { "HEAD:" } else { &was }, is.as_deref())).collect();
    crate::sides::told(&v, &[], root, &|a, i| git(root, true, a, i), &|o| diff(root, &o.file, &Of { path: o.file.path.clone(), ..of.clone() }), named)
}
/// All that isn't committed.
pub fn all(r: &Repo) -> String {
    let parts = [(tr("已暂存"), true, &r.staged), (tr("冲突"), false, &r.torn), (tr("没有暂存"), false, &r.files)];
    let many = parts.iter().filter(|p| !p.2.is_empty()).count() > 1;
    parts.iter().filter(|p| !p.2.is_empty()).map(|(name, staged, v)| format!("{}{}", if many { format!("## {name}\n\n") } else { String::new() }, told(&r.root, v, &Of { staged: *staged, ..Of::default() }, true))).collect()
}
/// What git writes, or what it says is wrong. `looks` is for what changes nothing: it takes no locks then, so that nobody else has to wait, and starts nothing that the repository names.
pub fn git(root: &Path, looks: bool, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> { done(ask(root, looks, args), input).map(|o| o.0) }
fn ask(root: &Path, looks: bool, args: &[&str]) -> Command {
    let mut c = Command::new("git");
    for v in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_OBJECT_DIRECTORY", "GIT_PREFIX"] { c.env_remove(v); }
    c.arg("-C").arg(root).args(["-c", "core.quotepath=off", "-c", "color.ui=false"]);
    if looks { c.args(["-c", "core.fsmonitor=false", "-c", "status.renames=true", "-c", "log.showRoot=true"]).env("GIT_OPTIONAL_LOCKS", "0"); }
    // A test knows nothing of the user.
    if cfg!(test) { c.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_SYSTEM", "/dev/null"); }
    c.args(args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_LITERAL_PATHSPECS", "1").env("GIT_PAGER", "cat").env("GIT_EDITOR", "true").env("GIT_SEQUENCE_EDITOR", "true");
    c
}
/// Runs it in the one language that what it says is understood in. If it fails, everything it said comes.
fn plainly(root: &Path, args: &[&str]) -> Result<Vec<u8>, String> {
    let mut c = ask(root, false, args);
    c.env("LC_ALL", "C.UTF-8").env("LANGUAGE", "C");
    whole(c, None).map(|o| o.0)
}
/// Goes to another branch as git does it by itself: what isn't committed is taken along, and if it can't be, nothing happens.
fn switch(root: &Path, to: &str, args: &[&str]) -> Result<(), String> { plainly(root, args).map(|_| ()).map_err(|e| refused(to, &e)) }
/// The files that git won't write over, for people. They stand in a list in what it says.
fn held(e: &str) -> Option<String> {
    let files: Vec<&str> = e.lines().skip_while(|l| !l.contains("would be overwritten")).filter(|l| l.starts_with(['\t', ' '])).map(str::trim).filter(|l| !l.is_empty()).collect();
    (!files.is_empty()).then(|| some(&files))
}
/// The first few names.
pub fn some<S: AsRef<str>>(v: &[S]) -> String { let s = v.iter().take(3).map(AsRef::as_ref).collect::<Vec<_>>().join(tr("、")); if v.len() > 3 { tr!("{} 等 {} 个文件", s, v.len()) } else { s } }
/// Why git didn't, for people.
fn refused(to: &str, e: &str) -> String {
    if let Some(v) = held(e) { return tr!("没有切换：{} 的改动还没提交，和 {} 里的有冲突", v, to); }
    if let Some((_, at)) = e.split_once("already used by worktree at ").or_else(|| e.split_once("already checked out at ")) { return tr!("没有切换：{} 已经在另一个目录里打开了，在 {}", to, crate::keep::short(at.trim().trim_matches('\''))); }
    if e.contains("resolve your current index") { return tr("没有切换：先解决冲突").into(); }
    if let Some((_, what)) = e.split_once("cannot switch branch ") { return tr!("没有切换：正在 {}，先完成或者放弃它", what.lines().next().unwrap_or_default().trim_start_matches("while ").trim_start_matches("in the middle of ").trim_start_matches("a ").trim_start_matches("an ").trim_end_matches(" session")); }
    if e.contains("already exists") { return tr!("没有新建：已经有 {} 这个分支了", to); }
    tr!("没有切换：{}", brief(e))
}
/// Why it didn't work out with a remote, for people.
fn astray(e: &str) -> String {
    let has = |v: &[&str]| v.iter().any(|s| e.contains(s));
    if let Some(l) = e.lines().find(|l| l.contains("[remote rejected]")) {
        // It may have said more about that itself.
        let v: Vec<&str> = e.lines().filter_map(|l| l.strip_prefix("remote:")).map(str::trim).filter(|l| !l.is_empty()).take(4).collect();
        return tr!("远程仓库拒绝了：{}", if v.is_empty() { l.rsplit_once('(').map_or(l, |l| l.1.trim_end_matches(')')).to_owned() } else { v.join("\n") });
    }
    if has(&["[rejected]"]) { return tr("远程仓库里有这里没有的提交，先拉取").into(); }
    if has(&["Could not resolve host", "Connection refused", "Connection timed out", "Connection reset", "Network is unreachable", "No route to host", "Failed to connect", "Couldn't connect"]) { return tr("连不上远程仓库，检查网络").into(); }
    if has(&["Host key verification failed"]) { return tr("还没有信任过这个服务器，先在终端里连接一次").into(); }
    if has(&["Authentication failed", "could not read Username", "could not read Password", "terminal prompts disabled", "Permission denied (", "Invalid username or token"]) { return tr("远程仓库不接受登录，检查密钥或者登录信息").into(); }
    if has(&["ouldn't find remote ref", "no such ref was fetched"]) { return tr("远程仓库里已经没有这个分支").into(); }
    if has(&["does not appear to be a git repository", "Repository not found", "repository not found", "does not exist"]) { return tr("找不到远程仓库，检查地址").into(); }
    brief(e)
}
/// Runs it without a terminal, so that nothing it starts can wait for an answer there. What it wrote comes also if it failed with 1 and had nothing to say about that.
pub fn done(c: Command, input: Option<&[u8]>) -> Result<(Vec<u8>, i32), String> { whole(c, input).map_err(|e| brief(&e)) }
/// The end of what went wrong.
fn brief(e: &str) -> String {
    let v: Vec<&str> = e.lines().collect();
    v[v.len().saturating_sub(6)..].iter().map(|l| l.trim_start_matches("fatal: ").trim_start_matches("error: ")).collect::<Vec<_>>().join("\n")
}
fn whole(mut c: Command, input: Option<&[u8]>) -> Result<(Vec<u8>, i32), String> {
    unsafe { c.pre_exec(|| { libc::setsid(); Ok(()) }); }
    let name = c.get_program().to_string_lossy().into_owned();
    let mut p = c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { tr!("没有安装 {}", name) } else { tr!("{}：{}", name, e) })?;
    // Written from elsewhere, as it may write before it has read everything.
    let feed = input.map(|i| { let (mut to, i) = (p.stdin.take().unwrap(), i.to_vec()); std::thread::spawn(move || { to.write_all(&i).ok(); }) });
    let o = p.wait_with_output().map_err(|e| e.to_string())?;
    if let Some(f) = feed { f.join().ok(); }
    let said = String::from_utf8_lossy(&o.stderr).trim().to_owned();
    if o.status.success() || o.status.code() == Some(1) && said.is_empty() && !o.stdout.is_empty() { return Ok((o.stdout, o.status.code().unwrap_or(0))); }
    // The hints are for a terminal.
    let said = said.lines().filter(|l| !l.starts_with("hint:") && !l.trim().is_empty()).collect::<Vec<_>>().join("\n");
    if !said.is_empty() { return Err(said); }
    let t = String::from_utf8_lossy(&o.stdout).trim().lines().last().unwrap_or_default().to_owned();
    Err(if t.is_empty() { tr!("{} 没有完成", name) } else { t })
}
pub fn say(v: &[u8]) -> String { String::from_utf8_lossy(v).trim_end_matches('\n').to_owned() }
fn words(v: &[u8]) -> Vec<String> { String::from_utf8_lossy(v).split('\0').map(str::to_owned).collect() }

fn find(dir: &Path, wide: bool, most: usize) -> Found {
    let root = match git(dir, true, &["rev-parse", "--show-toplevel"], None) {
        Ok(r) if !say(&r).is_empty() => PathBuf::from(say(&r)),
        Ok(_) => return Found::None,
        // It says this in the user's language, and is asked again in one that's known.
        Err(e) => return if dir.ancestors().any(|d| d.join(".git").exists()) { Found::Bad(e) } else { Found::None },
    };
    match repo(&root, wide, most) { Ok(r) => Found::Repo(Box::new(r)), Err(e) => Found::Bad(e) }
}
/// Where it is and what isn't committed, without any lines counted.
fn basis(root: &Path) -> Result<Repo, String> {
    let look = |a: &[&str]| git(root, true, a, None);
    let mut r = Repo { root: root.into(), ..Repo::default() };
    status(&String::from_utf8_lossy(&look(&["status", "--porcelain=v2", "-z", "--branch", "--untracked-files=all"])?), &mut r);
    r.remotes = say(&look(&["remote"]).unwrap_or_default()).lines().map(Into::into).collect();
    // A branch that follows another one here has nobody to push to.
    if r.upstream.as_ref().is_some_and(|u| !r.remotes.iter().any(|m| u.starts_with(&format!("{m}/")))) { (r.upstream, r.ahead, r.behind) = (None, 0, 0); }
    const MIDST: [(&str, &str); 5] = [("rebase-merge", zh!("变基")), ("rebase-apply", zh!("变基")), ("MERGE_HEAD", zh!("合并")), ("CHERRY_PICK_HEAD", zh!("拣选")), ("REVERT_HEAD", zh!("还原"))];
    let mut a = vec!["rev-parse"];
    for m in MIDST { a.extend(["--git-path", m.0]); }
    r.midst = say(&look(&a).unwrap_or_default()).lines().zip(MIDST).find(|(p, _)| root.join(p).exists()).map(|(_, m)| m.1);
    Ok(r)
}
fn repo(root: &Path, wide: bool, most: usize) -> Result<Repo, String> {
    let look = |a: &[&str]| git(root, true, a, None);
    let mut r = basis(root)?;
    let lines = |v: &mut Vec<File>, side: &[&str]| {
        if v.iter().all(|f| f.fresh) { return; }
        let mut a = vec!["diff", "--no-ext-diff", "--no-textconv", "-M", "--numstat", "-z"];
        a.extend(side);
        let n: HashMap<_, _> = numbers(&look(&a).unwrap_or_default()).into_iter().map(|c| (c.0, c.1)).collect();
        for f in v { f.lines = n.get(&f.path).copied().flatten(); }
    };
    lines(&mut r.staged, &["--cached"]);
    lines(&mut r.files, &[]);
    lines(&mut r.torn, &["HEAD"]);
    for f in r.files.iter_mut().filter(|f| f.fresh) { f.lines = count(&root.join(&f.path)); }
    let refs: Vec<String> = words(&look(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)%00", "refs/heads", "refs/remotes"]).unwrap_or_default()).iter().map(|s| s.trim().to_owned()).collect();
    r.branches = refs.iter().filter_map(|s| s.strip_prefix("refs/heads/")).map(Into::into).collect();
    let far: Vec<&str> = refs.iter().filter_map(|s| s.strip_prefix("refs/remotes/")).collect();
    r.far = far.iter().filter(|b| !b.ends_with("/HEAD") && b.split_once('/').is_some_and(|(_, n)| !r.branches.iter().any(|l| l == n))).map(|b| (*b).to_owned()).collect();
    if r.upstream.is_none() && !r.unborn && !r.remotes.is_empty() { r.ahead = many(root, &["HEAD", "--not", "--remotes"]); }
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
        let mut body = clean(c[7].trim());
        if body.len() > BODY { let mut n = BODY; while !body.is_char_boundary(n) { n -= 1; } body.truncate(n); }
        Commit { here: here.as_ref().is_none_or(|h| h.contains(&id)), id, title: clean(&c[6]), body, who: clean(&c[2]), mail: clean(&c[3]), at: c[4].parse().unwrap_or(0), parents: c[1].split(' ').filter(|p| !p.is_empty()).map(Into::into).collect(), refs: marks(&c[5]) }
    }).collect();
    r.more = r.log.len() > most;
    r.log.truncate(most);
    r.log = order(r.log);
    Ok(r)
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
                let (path, was) = if what == "1" { (nth(8), None) } else { (nth(9), v.next().map(str::to_owned)) };
                for (c, to) in rest.chars().zip([&mut r.staged, &mut r.files]) {
                    let how = match c { '.' => continue, 'D' => How::Gone, 'R' | 'C' => How::Moved, 'A' => How::New, _ => How::Changed };
                    to.push(File { path: path.clone(), was: was.clone().filter(|_| how == How::Moved), how, fresh: false, lines: None });
                }
            }
            "u" => r.torn.push(File { path: nth(10), was: None, how: How::Torn, fresh: false, lines: None }),
            "?" => r.files.push(File { path: rest.into(), was: None, how: How::New, fresh: true, lines: None }),
            _ => {}
        }
    }
    // It follows one that was never there, or that's gone.
    if !found && !r.unborn { r.upstream = None; }
    for v in [&mut r.staged, &mut r.files, &mut r.torn] { v.sort_by(|a, b| a.path.cmp(&b.path)); }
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
pub fn inside(root: &Path, id: &str) -> Result<Vec<File>, String> {
    let o = git(root, true, &["show", "--no-show-signature", "--no-ext-diff", "--no-textconv", "--diff-merges=first-parent", "--format=", "--raw", "--numstat", "-M", "-z", id], None)?;
    Ok(listed(&o))
}
/// How much each of these changed, against its first parent. Those that aren't there are left out.
fn sums(root: &Path, ids: &[String]) -> HashMap<String, Sum> {
    let mut c = ask(root, true, &["log", "--no-walk=unsorted", "--ignore-missing", "--no-show-signature", "--no-ext-diff", "--no-textconv", "--diff-merges=first-parent", "-M", "--numstat", "-z", "--format=%x01%H"]);
    // What a remote has kept to itself isn't fetched for a number.
    c.args(ids).env("GIT_NO_LAZY_FETCH", "1");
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
/// How this file differs, on the side that's meant.
pub fn diff(root: &Path, f: &File, of: &Of) -> Diff {
    const HOW: [&str; 4] = ["--no-ext-diff", "--no-textconv", "-M", "--no-color"];
    let fresh = f.fresh && of.commit.is_none() && !of.staged;
    if fresh && std::fs::symlink_metadata(root.join(&f.path)).is_ok_and(|m| m.len() > MOST as u64) { return Diff { hunks: vec![], note: Some(zh!("文件太大，没有显示")) }; }
    if fresh && f.path.ends_with('/') { return Diff { hunks: vec![], note: Some(zh!("这是另一个 git 仓库")) }; }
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
    match git(root, true, &a, None) { Ok(o) => parse(&String::from_utf8_lossy(&o[..o.len().min(MOST)])), Err(_) => Diff { hunks: vec![], note: Some(zh!("读不出改动")) } }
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
            else if l.starts_with("@@@ ") { d.note = Some(zh!("两边都改过，先解决冲突")); return d; }
            continue;
        }
        let Some(h) = d.hunks.last_mut() else { continue };
        n += 1;
        if n > LINES { d.note = Some(zh!("后面还有，没有全部显示")); break; }
        let (sign, text) = match l.chars().next() { Some(c @ ('+' | '-' | ' ')) => (c, &l[1..]), Some('\\') => { n -= 1; continue } _ => (' ', l) };
        let at = if sign == '-' { a } else { b };
        if sign != '+' { a += 1; left = left.saturating_sub(1); }
        if sign != '-' { b += 1; right = right.saturating_sub(1); }
        h.lines.push((sign, at, text.strip_suffix('\r').unwrap_or(text).chars().take(2000).collect::<String>().replace('\t', "    ").chars().filter(|c| !c.is_control()).collect()));
    }
    d
}

fn paths(v: &[File]) -> Vec<u8> { listing(v.iter().flat_map(|f| f.was.iter().chain([&f.path]))) }
/// Names one after the other, as git reads them. Another repository in here ends with a line that isn't in its name.
fn listing<S: AsRef<str>>(v: impl IntoIterator<Item = S>) -> Vec<u8> { v.into_iter().flat_map(|p| [p.as_ref().trim_end_matches('/').as_bytes(), &[0]].concat()).collect() }
const LIST: [&str; 2] = ["--pathspec-from-file=-", "--pathspec-file-nul"];
/// Exactly these are prepared: by its path, a folder that has taken the place of a file would come with everything in it.
fn stage(root: &Path, v: &[File]) -> Result<(), String> { if v.is_empty() { return Ok(()); } git(root, false, &["update-index", "--add", "--remove", "--replace", "-z", "--stdin"], Some(&paths(v))).map(|_| ()) }
/// What's prepared of these, as git can be given it again.
fn kept(root: &Path, v: &[File]) -> Result<Vec<u8>, String> {
    if v.is_empty() { return Ok(vec![]); }
    let of: HashSet<&[u8]> = v.iter().flat_map(|f| f.was.iter().chain([&f.path])).map(|p| p.as_bytes()).collect();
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
    if !told.is_empty() { act(&["update-index", "--force-remove", "-z", "--stdin"], &listing(&told))?; act(&["add", "--intent-to-add", "--force", LIST[0], LIST[1]], &listing(&told))?; }
    Ok(())
}
/// The commit that's checked out, or empty.
fn head(root: &Path) -> String { git(root, true, &["rev-parse", "--verify", "--quiet", "HEAD"], None).map(|o| say(&o)).unwrap_or_default() }
/// The last commit may be changed: it's the one that the user sees, and nobody else has it.
fn mine(root: &Path, r: &Repo, undo: bool) -> Result<(), String> {
    if r.unborn { return Err(tr("还没有提交").into()); }
    if let Some(m) = r.midst { return Err(if undo { tr!("正在{}，不能撤销上一个提交", tr_as(m, "git")) } else { tr!("正在{}，不能修改上一个提交", tr_as(m, "git")) }); }
    if head(root) != r.head { return Err(tr("仓库刚刚有变化，请再试一次").into()); }
    if many(root, &["HEAD", "--not", "--remotes"]) == 0 { return Err(if undo { tr("上一个提交已经推送，不能撤销") } else { tr("上一个提交已经推送，不能修改") }.into()); }
    Ok(())
}
/// Takes back what was changed in the files themselves. What git never had goes to the bin, and the others become what's prepared.
fn toss(root: &Path, v: &[File]) -> Result<String, String> {
    if v.iter().any(|f| f.how == How::Torn) { return Err(tr("先解决冲突，再放弃改动").into()); }
    if let Some(f) = v.iter().find(|f| f.path.ends_with('/')) { return Err(tr!("没有放弃：{} 是另一个 git 仓库", f.path)); }
    let is_new = |f: &&File| matches!(f.how, How::New | How::Moved);
    let told: Vec<&str> = v.iter().filter(is_new).filter(|f| !f.fresh).map(|f| &*f.path).collect();
    if !told.is_empty() {
        // Something that's prepared isn't meant here.
        let new = words(&git(root, true, &["diff", "--name-only", "--no-renames", "--diff-filter=A", "-z"], None)?);
        if told.iter().any(|t| !new.iter().any(|n| n == t)) { return Err(tr("仓库刚刚有变化，请再试一次").into()); }
    }
    let bins: Vec<PathBuf> = v.iter().filter(is_new).map(|f| root.join(&f.path)).filter(|p| std::fs::symlink_metadata(p).is_ok()).collect();
    for b in bins.chunks(200) {
        if cfg!(test) { for p in b { std::fs::remove_file(p).map_err(|e| e.to_string())?; } continue; }
        let mut c = Command::new("gio");
        c.args(["trash", "--"]).args(b);
        done(c, None)?;
    }
    if !told.is_empty() { git(root, false, &["reset", "--quiet", LIST[0], LIST[1]], Some(&listing(&told)))?; }
    let back: Vec<&str> = v.iter().filter_map(|f| match f.how { How::New => None, How::Moved => f.was.as_deref(), _ => Some(&*f.path) }).collect();
    for p in &back {
        // Git would clear the way for a file, with everything that's there now.
        let at = root.join(p);
        let is = |p: &Path, dir: bool| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() == dir);
        if is(&at, true) && std::fs::read_dir(&at).is_ok_and(|mut d| d.next().is_some()) { return Err(tr!("没有恢复：{} 现在是一个目录", p)); }
        if let Some(a) = at.ancestors().skip(1).take_while(|a| *a != root).find(|a| is(a, false)) { return Err(tr!("没有恢复 {}：{} 现在不是目录", p, a.strip_prefix(root).unwrap_or(a).display())); }
    }
    if !back.is_empty() { git(root, false, &["restore", "--worktree", "--no-recurse-submodules", LIST[0], LIST[1]], Some(&listing(&back)))?; }
    Ok(if back.is_empty() { tr("已移到回收站") } else if bins.is_empty() { tr("已放弃改动") } else { tr("已放弃改动，新文件移到了回收站") }.into())
}
fn commit(root: &Path, r: &Repo, text: &str, all: &[File], amend: bool) -> Result<String, String> {
    if !r.torn.is_empty() { return Err(tr!("没有提交：先解决 {} 的冲突", some(&r.torn.iter().map(|f| &*f.path).collect::<Vec<_>>()))); }
    if text.is_empty() && !amend && r.midst.is_none() { return Err(tr("先写提交说明").into()); }
    if amend { mine(root, r, false)?; }
    let was = kept(root, all)?;
    stage(root, all)?;
    let made = (|| {
        let n = words(&git(root, true, &["diff", "--cached", "--name-only", "--no-ext-diff", "-M", "-z"], None)?).iter().filter(|p| !p.is_empty()).count();
        if n == 0 && !amend && r.midst.is_none() { return Err(tr("没有暂存的改动").into()); }
        if n == 0 && amend && text.is_empty() { return Err(tr("没有要修改的内容").into()); }
        let msg = tmp(text)?;
        let file = format!("--file={}", msg.0.display());
        let mut a = vec!["commit", "--quiet"];
        if amend { a.push("--amend"); }
        // The message that git has ready for a merge has remarks in it.
        if text.is_empty() { a.push("--no-edit"); if !amend { a.push("--cleanup=strip"); } } else { a.extend([&*file, "--cleanup=whitespace"]); }
        git(root, false, &a, None).map_err(|e| {
            if git(root, true, &["var", "GIT_COMMITTER_IDENT"], None).is_err() || git(root, true, &["var", "GIT_AUTHOR_IDENT"], None).is_err() { return tr("没有提交：git 还不知道你是谁，先设置 user.name 和 user.email").into(); }
            if amend && git(root, true, &["diff", "--cached", "--name-only", "HEAD~1"], None).is_ok_and(|o| o.is_empty()) { return tr("没有修改：这样上一个提交里就没有改动了，可以撤销它").into(); }
            e
        })?;
        Ok(if amend { tr("已修改上一个提交").into() } else if n == 0 { tr("已提交").into() } else { tr!("已提交 {} 个文件", n) })
    })();
    // It's as it was if nothing came of it.
    if made.is_err() && !all.is_empty() { unstage(root, all, &was).map_err(|e| tr!("没有提交，暂存的内容也没能恢复：{}", e))?; }
    made
}
/// Pushes the branch exactly where it says, whatever is set, and never with force. Tells where to, or nothing if there was nothing to push.
fn push(root: &Path, r: &Repo) -> Result<Option<String>, String> {
    let Some((to, new)) = r.goal() else { return Err(if r.branch.is_empty() { tr("没有推送：不在分支上") } else if r.unborn { tr("没有推送：还没有提交") } else { tr("没有推送：还没有添加远程仓库") }.into()) };
    let own = format!("refs/heads/{}", r.branch);
    if new { plainly(root, &["push", "--set-upstream", to.split_once('/').map_or("origin", |t| t.0), &format!("{own}:{own}")]).map_err(|e| tr!("没有推送：{}", astray(&e)))?; return Ok(Some(to)); }
    if many(root, &["@{upstream}..HEAD"]) == 0 { return Ok(None); }
    let v = words(&git(root, true, &["for-each-ref", "--format=%(upstream:remotename)%00%(upstream:remoteref)%00", &own], None)?);
    let (Some(at), Some(name)) = (v.first().filter(|s| !s.is_empty()), v.get(1).filter(|s| !s.is_empty())) else { return Err(tr!("没有推送：找不到 {}", to)) };
    plainly(root, &["push", at, &format!("{own}:{name}")]).map_err(|e| tr!("没有推送：{}", astray(&e)))?;
    Ok(Some(to))
}
/// Gets what the remote has and puts it together with what's here, as the user has git set up. What can't be put together stays as git leaves it.
/// Tells what came, and nothing if there was nothing new.
fn pull(root: &Path, r: &Repo) -> Result<Option<String>, String> {
    let Some(up) = &r.upstream else { return Err(if r.branch.is_empty() { tr("没有拉取：不在分支上") } else { tr("没有拉取：这个分支还不在远程仓库里") }.into()) };
    if let Some(m) = r.midst { return Err(tr!("没有拉取：正在{}，先完成它", tr_as(m, "git"))); }
    if !r.torn.is_empty() { return Err(tr("没有拉取：先解决冲突").into()); }
    let set = |k: &str| git(root, true, &["config", "--get", k], None).ok().map(|o| say(&o)).filter(|v| !v.is_empty());
    let rebase = set(&format!("branch.{}.rebase", r.branch)).or_else(|| set("pull.rebase")).is_some_and(|v| !["false", "no", "off", "0"].contains(&&*v.to_lowercase()));
    let was = head(root);
    let mut a = vec!["pull", "--no-edit", "--no-autostash"];
    // With nothing set, git would ask which way it is. Someone who wants no merges has said so.
    if !rebase && set("pull.ff").is_none_or(|v| v != "only") { a.push("--no-rebase"); }
    if let Err(e) = plainly(root, &a) {
        let torn: Vec<String> = words(&git(root, true, &["diff", "--name-only", "--diff-filter=U", "-z"], None).unwrap_or_default()).into_iter().filter(|p| !p.is_empty()).collect();
        if !torn.is_empty() { return Err(tr!("拉取以后有冲突：{}。{}", some(&torn), if rebase { tr("解决以后在终端里运行 git rebase --continue，运行 git rebase --abort 可以放弃") } else { tr("解决以后暂存并提交") })); }
        return Err(tr!("没有拉取：{}", if let Some(v) = held(&e) { tr!("{} 的改动还没提交，和远程的有冲突", v) }
            else if ["You have unstaged changes", "contains uncommitted changes"].iter().any(|s| e.contains(s)) { tr("先提交这里的改动").into() }
            else if e.contains("Not possible to fast-forward") { tr("两边都有新的提交，git 设置了 pull.ff=only，不合并").into() }
            else if e.contains("unrelated histories") { tr("两边的提交没有共同的来源").into() } else { astray(&e) }));
    }
    let now = head(root);
    if now == was { return Ok(None); }
    let n = if was.is_empty() { many(root, &["HEAD"]) } else { many(root, &[&format!("{was}..{up}")]) };
    let same = git(root, true, &["rev-parse", "@{upstream}"], None).is_ok_and(|o| say(&o) == now);
    Ok(Some(tr!("已拉取 {} 个提交{}", n, if same { "" } else if rebase { tr("，这里的提交接在后面") } else { tr("，和这里的合并了") })))
}
fn run(root: &Path, r: &Repo, op: &Op) -> Result<Vec<Did>, String> {
    tell(root, r, op).map_err(|e| if e.contains("index.lock") { tr("另一个 git 正在用这个仓库，等它完成再试。没有别的 git 在运行时，删除 .git/index.lock").into() } else { e })
}
fn tell(root: &Path, r: &Repo, op: &Op) -> Result<Vec<Did>, String> {
    let act = |a: &[&str], i: Option<&[u8]>| git(root, false, a, i);
    let said = |s: String| Ok(vec![Did::Said(s)]);
    let moved = |s: String| Ok(vec![Did::Moved, Did::Said(s)]);
    match op {
        Op::Stage(v) => stage(root, v).map(|_| vec![]),
        Op::Unstage(v) => { if !v.is_empty() { act(&["reset", "--quiet", LIST[0], LIST[1]], Some(&paths(v)))?; } Ok(vec![]) }
        Op::Commit { text, all, amend, then } => {
            let did = commit(root, r, text.trim(), all.as_deref().unwrap_or_default(), *amend)?;
            let after = match then {
                Then::Nothing => Ok(did),
                Then::Push => basis(root).and_then(|r| push(root, &r)).map(|t| t.map_or(did.clone(), |t| tr!("{}，推送到 {}", did, t))).map_err(|e| tr!("{}。{}", did, e)),
                Then::Sync => { let mut v = basis(root).and_then(|r| tell(root, &r, &Op::Sync)).unwrap_or_else(|e| vec![Did::Bad(e)]); for d in &mut v { if let Did::Said(s) | Did::Bad(s) = d { *s = tr!("{}。{}", did, s); } } v.insert(0, Did::Committed); return Ok(v); }
            };
            Ok(vec![Did::Committed, after.map_or_else(Did::Bad, Did::Said)])
        }
        Op::Push => push(root, r)?.map_or(Err(tr("没有可以推送的提交").into()), |t| said(tr!("已推送到 {}", t))),
        // Files may be others now even if it didn't end well.
        Op::Pull => Ok(vec![Did::Moved, pull(root, r).map_or_else(Did::Bad, |t| Did::Said(t.unwrap_or_else(|| tr("已经是最新的").into())))]),
        Op::Sync => {
            let got = match r.upstream.as_ref().map(|_| pull(root, r)) { Some(Err(e)) => return Ok(vec![Did::Moved, Did::Bad(e)]), Some(Ok(t)) => t, None => None };
            let sent = basis(root).and_then(|r| push(root, &r));
            Ok(vec![Did::Moved, match (got, sent) { (Some(g), Ok(Some(t))) => Did::Said(tr!("{}，推送到 {}", g, t)), (None, Ok(Some(t))) => Did::Said(tr!("已推送到 {}", t)), (g, Ok(None)) => Did::Said(g.unwrap_or_else(|| tr("已经是最新的").into())), (Some(g), Err(e)) => Did::Bad(tr!("{}。{}", g, e)), (None, Err(e)) => Did::Bad(e) }])
        }
        Op::Fetch => {
            let Some(first) = r.remotes.first() else { return Err(tr("没有获取：还没有添加远程仓库").into()) };
            let mut a = vec!["fetch"];
            // Without a branch to follow it asks `origin`, which there may not be.
            if r.upstream.is_none() && !r.remotes.iter().any(|m| m == "origin") { a.push(first); }
            plainly(root, &a).map_err(|e| tr!("没有获取：{}", astray(&e)))?;
            let n = if r.upstream.is_some() && !r.unborn { many(root, &["HEAD..@{upstream}"]) } else { 0 };
            said(if n > 0 { tr!("已获取，有 {} 个提交可以拉取", n) } else { tr("已获取").into() })
        }
        Op::Undo => {
            mine(root, r, true)?;
            match say(&git(root, true, &["rev-list", "--parents", "-n1", "HEAD"], None)?).split(' ').count() { 0 | 1 => return Err(tr("这是第一个提交，不能撤销").into()), 2 => {} _ => return Err(tr("上一个提交是合并，不能撤销").into()) }
            let text = say(&git(root, true, &["log", "-1", "--no-show-signature", "--encoding=UTF-8", "--format=%B"], None)?);
            act(&["reset", "--quiet", "--soft", "HEAD~1"], None)?;
            Ok(vec![Did::Words(text.trim().into()), Did::Moved, Did::Said(tr("已撤销上一个提交，里面的改动都在暂存里").into())])
        }
        Op::Switch(b) => {
            switch(root, b, &["switch", if r.branches.contains(b) { "--no-guess" } else { "--track" }, b])?;
            moved(tr!("已切换到 {}", if r.branches.contains(b) { b.as_str() } else { b.split_once('/').map_or(b.as_str(), |b| b.1) }))
        }
        Op::Branch(b) => { act(&["check-ref-format", "--branch", b], None).map_err(|_| tr("分支不能叫这个名字").to_owned())?; switch(root, b, &["switch", "--create", b])?; moved(tr!("已新建分支 {}", b)) }
        Op::BranchAt(b, at) => { act(&["check-ref-format", "--branch", b], None).map_err(|_| tr("分支不能叫这个名字").to_owned())?; switch(root, b, &["switch", "--create", b, at])?; moved(tr!("已新建分支 {}", b)) }
        Op::Drop(v) => moved(toss(root, v)?),
        Op::Init => { act(&["init", "--quiet"], None)?; said(tr("已建立 git 仓库").into()) }
        Op::Words { agent, model } => {
            let (staged, files) = if r.staged.is_empty() { (false, &r.files) } else { (true, &r.staged) };
            if files.is_empty() { return Err(tr("没有要写说明的改动").into()); }
            let mut d = String::new();
            let last: Vec<&str> = r.log.iter().take(8).map(|c| c.title.as_str()).collect();
            // What may be a secret isn't told to anybody.
            let shut = Git::risky(files);
            for f in files {
                d += &format!("\n### {} {}\n", f.how.letter(), f.path);
                if shut.contains(&f.path) { continue; }
                for h in diff(root, f, &Of { commit: None, staged, path: f.path.clone() }).hunks { d += &format!("@@ {} {}\n", h.at, h.about); for (c, _, l) in h.lines { d.push(c); d += &l; d.push('\n'); } if d.len() > ENOUGH { break; } }
                if d.len() > ENOUGH { let mut n = ENOUGH; while !d.is_char_boundary(n) { n -= 1; } d.truncate(n); d += "\n（后面省略）\n"; break; }
            }
            let ask = format!("为下面的改动写一条 git 提交说明。只输出说明本身，不要引号、代码块和解释。第一行不超过 60 个字；改动多时空一行再列出要点。语言和格式照最近的提交。\n\n最近的提交：\n{}\n\n改动：\n{d}", if last.is_empty() { "（还没有，用中文）".into() } else { last.join("\n") });
            let mut c = Command::new(agent);
            c.current_dir(root).args(["ask", "--bare", "--ephemeral", "--timeout", "90s", "--system-prompt", ""]);
            if !model.is_empty() { c.args(["--model", model]); }
            let o = done(c, Some(ask.as_bytes()))?.0;
            let t = say(&o);
            let t = t.trim().trim_matches('`').trim();
            if t.is_empty() { Err(tr("没有写出提交说明").into()) } else { Ok(vec![Did::Words(t.into())]) }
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
    fn seen(d: &Path, wide: bool, most: usize) -> Repo { match find(&d.join("a"), wide, most) { Found::Repo(r) => *r, f => panic!("{f:?}") } }
    fn at(d: &Path) -> Repo { seen(d, false, COMMITS) }
    fn go(d: &Path, op: Op) -> Result<Vec<Did>, String> { run(d, &at(d), &op) }
    /// What was said when it went well.
    fn ok(d: &Path, op: Op) -> String { match go(d, op).unwrap().pop() { Some(Did::Said(s)) => s, None => String::new(), x => panic!("{x:?}") } }
    fn bad(d: &Path, op: Op) -> String { match go(d, op) { Err(e) => e, Ok(mut v) => match v.pop() { Some(Did::Bad(s)) => s, x => panic!("{x:?}") } } }
    fn commits(text: &str, all: Option<Vec<File>>) -> Op { Op::Commit { text: text.into(), all, amend: false, then: Then::Nothing } }
    fn amends(text: &str, all: Option<Vec<File>>) -> Op { Op::Commit { text: text.into(), all, amend: true, then: Then::Nothing } }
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
        assert_eq!((r.files.len() + r.staged.len(), &*r.branch, r.log.len(), r.pushes(), &r.head, r.midst), (0, "main", 1, None, &r.log[0].id, None));
        sh(d, "printf '1\\n二\\n3\\n4' > a/x; printf 'a\\nb' > '新 文件'; git mv '一 个.txt' '两 个.txt'; rm keep; printf 'x\\0y' > bin; printf 'k' > .env");
        let r = at(d);
        let v: Vec<_> = r.files.iter().map(|f| (f.path.as_str(), f.how, f.fresh, f.lines)).collect();
        assert_eq!(v, [(".env", How::New, true, Some((1, 0))), ("a/x", How::Changed, false, Some((2, 1))), ("bin", How::New, true, None), ("keep", How::Gone, false, Some((0, 1))), ("新 文件", How::New, true, Some((2, 0)))]);
        assert_eq!(r.staged, [File { path: "两 个.txt".into(), was: Some("一 个.txt".into()), how: How::Moved, fresh: false, lines: Some((0, 0)) }]);
        assert_eq!(changed(d, &r.files[1], false), [(' ', 1, "1".into()), ('-', 2, "2".into()), ('+', 2, "二".into()), (' ', 3, "3".into()), ('+', 4, "4".into())]);
        assert_eq!(diff(d, &r.files[2], &Of { path: "bin".into(), ..Of::default() }).note, Some("不是文本文件"));
        assert_eq!((changed(d, &r.files[4], false).len(), changed(d, &r.files[3], false)), (2, vec![('-', 1, "k".into())]));
        assert!(secret("a/.env") && !secret("a/.env.example") && !secret("b/x.rs"));
        assert_eq!(Git::risky(&r.files), [".env"]);
        assert!(all(&r).starts_with("## 已暂存\n\n") && all(&r).contains("## 没有暂存") && all(&r).contains("一 个.txt → 两 个.txt"), "{}", all(&r));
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
        let git = Git { found: Some(Found::Repo(Box::new(at(d)))), ..Git::new(None) };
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
        assert_eq!(ok(d, commits("odd", Some(at(d).files))), "已提交 10 个文件");
        let r = at(d);
        assert_eq!(inside(d, &r.head).unwrap().len(), all.len());
        for n in all { std::fs::write(d.join(n), "1\n2\n").unwrap(); assert_eq!(diff(d, &one(&inside(d, &r.head).unwrap(), n), &Of { commit: Some(r.head.clone()), staged: false, path: n.into() }).hunks.len(), 1); }
        assert_eq!(ok(d, Op::Drop(at(d).files)), "已放弃改动");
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
        let r = match find(d, false, 9) { Found::Repo(r) => *r, f => panic!("{f:?}") };
        assert_eq!(names(&r.files), "Aa Da/x Dkeep Akeep/one Akeep/two");
        // What's there now would be gone without the bin.
        assert_eq!(run(d, &r, &Op::Drop(vec![one(&r.files, "keep")])).unwrap_err(), "没有恢复：keep 现在是一个目录");
        assert_eq!(run(d, &r, &Op::Drop(vec![one(&r.files, "a/x")])).unwrap_err(), "没有恢复 a/x：a 现在不是目录");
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
        assert_eq!((bad(d, commits("x", None)), bad(d, commits(" ", None))), ("没有暂存的改动".into(), "先写提交说明".into()));
        sh(d, "printf '9\\n' > a/x; git add a/x; printf '10\\n' > a/x; printf 'n\\n' > new; rm keep");
        assert_eq!(ok(d, commits("# 说明\n\n- 一\n\n  二  \n", None)), "已提交 1 个文件");
        assert_eq!((sh(d, "git show --format=%B --name-only HEAD"), short(d)), ("# 说明\n\n- 一\n\n  二\n\n\na/x".into(), " M a/x\n D keep\n?? new".into()));
        let c = at(d).log[0].clone();
        assert_eq!((&*c.title, &*c.body, &*c.who, &*c.mail, c.parents.len(), &c.refs[..], c.here), ("# 说明", "- 一\n\n  二", "T", "t@t", 1, &[Ref { kind: RefKind::Now, name: "main".into() }][..], true));
        // The others are prepared before, and what is already comes along.
        sh(d, "git add new");
        assert_eq!(ok(d, commits("二", Some(at(d).files))), "已提交 3 个文件");
        assert_eq!(short(d), "");
        sh(d, "yes 很长的一行 | head -n 2000 > ../$(basename $PWD)-m; git commit -q --allow-empty -m long -F ../$(basename $PWD)-m 2>/dev/null || (echo 标题; echo; cat ../$(basename $PWD)-m) | git commit -q --allow-empty -F -; rm ../$(basename $PWD)-m");
        assert!((BODY - 3..=BODY).contains(&at(d).log[0].body.len()));
    }
    #[test]
    fn a_hook_that_fails_leaves_everything_as_it_was() {
        let p = place("hook");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\nA\\n3\\n' > a/x; git add a/x; printf '1\\nA\\nB\\n' > a/x; echo z > z; git mv keep kept; rm '一 个.txt'; echo t > told; git add -N told; printf '#!/bin/sh\\necho 不行 >&2; exit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit");
        let was = (short(d), sh(d, "git diff --cached; git diff"));
        assert_eq!(bad(d, commits("x", Some(at(d).files))), "不行");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        assert_eq!(bad(d, amends("", Some(at(d).files))), "不行");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        assert_eq!(bad(d, commits("x", None)), "不行");
        // Nor is there anything of it if git doesn't know who it is.
        sh(d, "rm .git/hooks/pre-commit; git config --unset user.name; git config --unset user.email; git config user.useConfigOnly true");
        assert_eq!(bad(d, commits("x", Some(at(d).files))), "没有提交：git 还不知道你是谁，先设置 user.name 和 user.email");
        assert_eq!((short(d), sh(d, "git diff --cached; git diff")), was);
        sh(d, "touch .git/index.lock");
        assert!(bad(d, Op::Stage(at(d).files)).starts_with("另一个 git 正在用这个仓库"));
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
        assert_eq!((bad(d, Op::Undo), bad(d, amends("x", None)), bad(d, Op::Push)), ("还没有提交".into(), "还没有提交".into(), "没有推送：还没有提交".into()));
        sh(d, "git add f; printf '#!/bin/sh\\nexit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit");
        go(d, commits("一", Some(at(d).files))).unwrap_err();
        assert_eq!((names(&at(d).staged), names(&at(d).files)), ("Af".into(), "Ag".into()));
        sh(d, "rm .git/hooks/pre-commit");
        assert_eq!(ok(d, commits("一", Some(at(d).files))), "已提交 2 个文件");
        assert_eq!(bad(d, Op::Undo), "这是第一个提交，不能撤销");
        // The first one of all can be read like the others.
        let id = at(d).head;
        assert_eq!((inside(d, &id).unwrap().len(), sums(d, &[id.clone()])[&id]), (2, (2, 3, 0)));
        assert_eq!(ok(d, amends("二", None)), "已修改上一个提交");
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
        assert_eq!((bad(d, amends("x", None)), bad(d, Op::Undo)), ("上一个提交已经推送，不能修改".into(), "上一个提交已经推送，不能撤销".into()));
        sh(d, "echo n > n; git add n; git commit -qm '标题\n\n正文 一\n正文 二'; echo m > m; echo 2 >> n");
        assert_eq!(bad(d, amends("", None)), "没有要修改的内容");
        assert_eq!(ok(d, amends("", Some(vec![one(&at(d).files, "m")]))), "已修改上一个提交");
        assert_eq!((sh(d, "git log -1 --format=%B --name-only"), short(d), at(d).log.len()), ("标题\n\n正文 一\n正文 二\n\n\nm\nn".into(), " M n".into(), 2));
        assert_eq!(ok(d, amends("新的", None)), "已修改上一个提交");
        assert_eq!(at(d).log[0].title, "新的");
        sh(d, "git commit -q --amend -m '标题\n\n正文'; echo s > s; git add s");
        let old = at(d);
        assert_eq!(go(d, Op::Undo).unwrap(), [Did::Words("标题\n\n正文".into()), Did::Moved, Did::Said("已撤销上一个提交，里面的改动都在暂存里".into())]);
        assert_eq!((short(d), at(d).log.len()), ("A  m\nAM n\nA  s".into(), 1));
        // It isn't the one that was meant any more.
        assert_eq!(run(d, &old, &Op::Undo), Err("仓库刚刚有变化，请再试一次".into()));
        sh(d, "git commit -qm a; git rm -q --cached m n s; git config user.name U");
        assert_eq!(bad(d, amends("", None)), "没有修改：这样上一个提交里就没有改动了，可以撤销它");
        sh(d, "git reset -q --hard; git switch -qc side HEAD~1; git commit -q --allow-empty -m side; git switch -q main; git merge -q --no-edit side");
        assert_eq!(bad(d, Op::Undo), "上一个提交是合并，不能撤销");
    }
    #[test]
    fn drops_only_what_is_not_prepared() {
        let p = place("drop");
        let d = &p.0;
        begin(d);
        sh(d, "printf '1\\nA\\n3\\n' > a/x; git add a/x; printf 'B\\n' > a/x; rm keep; echo n > new; echo t > told; git add -N told; echo s > staged; git add staged; echo 2 >> staged");
        let r = at(d);
        assert_eq!(names(&r.files), "Ma/x Dkeep Anew Mstaged Atold");
        assert_eq!(ok(d, Op::Drop(vec![one(&r.files, "keep")])), "已放弃改动");
        assert_eq!(ok(d, Op::Drop(vec![one(&r.files, "new"), one(&r.files, "told")])), "已移到回收站");
        assert_eq!(ok(d, Op::Drop(at(d).files)), "已放弃改动");
        assert_eq!((short(d), sh(d, "cat a/x staged keep"), at(d).files.len()), ("M  a/x\nA  staged".into(), "1\nA\n3\ns\nk".into(), 0));
        // One that's prepared isn't taken for a new one, nor is another repository moved.
        assert_eq!(bad(d, Op::Drop(vec![one(&at(d).staged, "staged")])), "仓库刚刚有变化，请再试一次");
        sh(d, "git init -q sub; touch sub/f");
        assert_eq!((names(&at(d).files), bad(d, Op::Drop(at(d).files))), ("Asub/".into(), "没有放弃：sub/ 是另一个 git 仓库".into()));
        // A new name that git was only told of.
        sh(d, "rm -rf sub; mv keep kept; git add -N kept");
        let r = at(d);
        assert_eq!((names(&r.files), r.files[0].was.as_deref()), ("Rkept".into(), Some("keep")));
        assert_eq!(ok(d, Op::Drop(r.files)), "已放弃改动，新文件移到了回收站");
        assert_eq!((short(d), sh(d, "LC_ALL=C ls")), ("M  a/x\nA  staged".into(), "a\nkeep\nstaged\n一 个.txt".into()));
    }
    #[test]
    fn begins_switches_and_pushes() {
        let p = place("rest");
        let d = &p.0;
        begin(d);
        sh(d, "mv keep f; git add -A; git commit -qm f; git init -q --bare -b main far.git; printf 'far.git\\nother\\n' > .git/info/exclude; git remote add origin ./far.git");
        assert_eq!(at(d).pushes(), Some((2, "origin/main".into(), true)));
        assert_eq!(ok(d, Op::Push), "已推送到 origin/main");
        assert_eq!((at(d).pushes(), at(d).upstream), (None, Some("origin/main".into())));
        assert_eq!(bad(d, Op::Push), "没有可以推送的提交");
        ok(d, Op::Branch("功能/一".into()));
        assert!(go(d, Op::Branch("a..b".into())).is_err() && go(d, Op::Branch("--orphan".into())).is_err());
        sh(d, "echo 2 >> f; git commit -qam 二");
        assert_eq!((at(d).branch, at(d).log[0].here, at(d).log[1].here, at(d).pushes()), ("功能/一".into(), true, false, Some((1, "origin/功能/一".into(), true))));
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
        assert_eq!(bad(d, Op::Switch("main".into())), "没有切换：f 的改动还没提交，和 main 里的有冲突");
        assert_eq!((at(d).branch, sh(d, "tail -n 1 f; git stash list")), ("功能/一".into(), "mine".into()));
        sh(d, "git restore f; git rm -qf h2; rm n");
        ok(d, Op::Switch("main".into()));
        sh(d, "git worktree add -q ../$(basename $PWD)-w 功能/一");
        assert!(bad(d, Op::Switch("功能/一".into())).starts_with("没有切换：功能/一 已经在另一个目录里打开了，在 /"));
        assert!(bad(d, Op::Branch("功能/一".into())).starts_with("没有新建"));
        // Another folder of the same repository is one like any other.
        let w = d.with_file_name(format!("{}-w", d.file_name().unwrap().to_string_lossy()));
        sh(&w, "echo w > w");
        let r = match find(&w, false, 9) { Found::Repo(r) => *r, f => panic!("{f:?}") };
        assert_eq!((&*r.branch, names(&r.files), r.midst), ("功能/一", "Aw".into(), None));
        run(&w, &r, &commits("w", Some(r.files.clone()))).unwrap();
        sh(d, "git worktree remove --force ../$(basename $PWD)-w");
        assert_eq!(sh(d, "git log -1 --format=%s 功能/一"), "w");
        // Someone else was faster: nothing is overwritten.
        sh(d, &format!("git clone -q far.git other; cd other; {ME}; echo o > o; git add o; git commit -qm o; git push -q; cd ..; echo m >> f; git commit -qam m"));
        assert_eq!(bad(d, Op::Push), "没有推送：远程仓库里有这里没有的提交，先拉取");
        // The commit is there even if it couldn't be pushed.
        sh(d, "echo l > l");
        let v = go(d, Op::Commit { text: "l".into(), all: Some(at(d).files), amend: false, then: Then::Push }).unwrap();
        assert_eq!(v, [Did::Committed, Did::Bad("已提交 1 个文件。没有推送：远程仓库里有这里没有的提交，先拉取".into())]);
        sh(d, "printf '#!/bin/sh\\necho 只许看 >&2; exit 1\\n' > far.git/hooks/pre-receive; chmod +x far.git/hooks/pre-receive; git switch -qc x; git config push.default nothing; git config remote.pushDefault nowhere");
        assert_eq!(bad(d, Op::Push), "没有推送：远程仓库拒绝了：只许看");
        sh(d, "rm far.git/hooks/pre-receive; echo k > k; git add k");
        assert_eq!(ok(d, Op::Commit { text: "k".into(), all: None, amend: false, then: Then::Push }), "已提交 1 个文件，推送到 origin/x");
        // It goes where the branch follows, whatever that's called there and else is set.
        sh(d, "git fetch -q; git branch -q -u origin/main; git reset -q --hard origin/main; echo 9 > nine; git add nine; git commit -qm nine");
        assert_eq!((ok(d, Op::Push), sh(d, "git log -1 --format=%s origin/main")), ("已推送到 origin/main".into(), "nine".into()));
        sh(d, "mv far.git gone.git; echo gone.git >> .git/info/exclude");
        assert_eq!((bad(d, Op::Fetch), bad(d, Op::Pull)), ("没有获取：找不到远程仓库，检查地址".into(), "没有拉取：找不到远程仓库，检查地址".into()));
    }
    #[test]
    fn pulls_and_goes_on_by_itself() {
        let p = place("pull");
        let d = &p.0;
        shared(d);
        assert_eq!((ok(d, Op::Pull), ok(d, Op::Sync), ok(d, Op::Fetch)), ("已经是最新的".into(), "已经是最新的".into(), "已获取".into()));
        // Only they have something new.
        sh(d, "cd other; echo 1 > o; git add o; git commit -qm o1; echo 2 > o; git commit -qam o2; git push -q");
        assert_eq!((ok(d, Op::Fetch), at(d).behind, at(d).log.len(), at(d).log[0].here, at(d).log[0].refs.clone()), ("已获取，有 2 个提交可以拉取".into(), 2, 3, false, vec![Ref { kind: RefKind::Far, name: "origin/main".into() }]));
        sh(d, "echo mine > o");
        assert_eq!(bad(d, Op::Pull), "没有拉取：o 的改动还没提交，和远程的有冲突");
        sh(d, "rm o; echo dirty >> keep");
        assert_eq!(go(d, Op::Pull).unwrap(), [Did::Moved, Did::Said("已拉取 2 个提交".into())]);
        assert_eq!((at(d).log.len(), sh(d, "tail -n 1 keep; git stash list")), (3, "dirty".into()));
        // Both have: it's a merge, with nothing set, and what isn't committed stays.
        sh(d, "cd other; echo 3 > o; git commit -qam o3; git push -q; cd ..; echo h > h; git add h; git commit -qm h");
        assert_eq!(ok(d, Op::Sync), "已拉取 1 个提交，和这里的合并了，推送到 origin/main");
        let r = at(d);
        assert_eq!((r.log[0].parents.len(), r.log.len(), r.ahead, names(&r.files)), (2, 6, 0, "Mkeep".into()));
        assert_eq!((names(&inside(d, &r.head).unwrap()), sums(d, &[r.head.clone()])[&r.head]), ("Mo".into(), (1, 1, 1)));
        // What's prepared stops a merge.
        sh(d, "cd other; git pull -q; echo 4 > o; git commit -qam o4; git push -q; cd ..; echo i > i; git add i; git commit -qm i; echo p > o; git add o");
        assert_eq!(bad(d, Op::Pull), "没有拉取：o 的改动还没提交，和远程的有冲突");
        assert_eq!(sh(d, "cat o"), "p");
        // Someone who wants it one after the other gets it.
        sh(d, "git restore --staged --worktree o; git config pull.rebase true");
        assert_eq!(bad(d, Op::Pull), "没有拉取：先提交这里的改动");
        sh(d, "git config rebase.autoStash true");
        assert_eq!(bad(d, Op::Pull), "没有拉取：先提交这里的改动");
        sh(d, "git restore keep");
        assert_eq!((ok(d, Op::Pull), at(d).log[0].title.clone(), at(d).log[0].parents.len()), ("已拉取 1 个提交，这里的提交接在后面".into(), "i".into(), 1));
        // Nor does it merge for someone who doesn't want that at all.
        sh(d, "git config pull.rebase false; git config pull.ff only; cd other; echo 5 > o; git commit -qam o5; git push -q");
        assert_eq!(bad(d, Op::Pull), "没有拉取：两边都有新的提交，git 设置了 pull.ff=only，不合并");
        sh(d, "git switch -q --detach");
        assert_eq!((bad(d, Op::Pull), bad(d, Op::Push), bad(d, Op::Sync)), ("没有拉取：不在分支上".into(), "没有推送：不在分支上".into(), "没有推送：不在分支上".into()));
    }
    #[test]
    fn a_conflict_stays_for_the_user() {
        let p = place("torn");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; printf 'theirs\\n' > keep; git rm -q a/x; git commit -qam t; git push -q; cd ..; printf 'ours\\n' > keep; echo 4 >> a/x; git commit -qam o");
        assert_eq!(go(d, Op::Sync).unwrap(), [Did::Moved, Did::Bad("拉取以后有冲突：a/x、keep。解决以后暂存并提交".into())]);
        let r = at(d);
        assert_eq!((names(&r.torn), r.files.len(), r.midst, r.ahead), ("Ua/x Ukeep".into(), 0, Some("合并"), 1));
        let shown = changed(d, &r.torn[1], false);
        assert!(shown.iter().any(|l| l.0 == '+' && l.2 == "theirs") && r.torn[1].lines == Some((4, 0)), "{shown:?} {:?}", r.torn);
        assert_eq!((bad(d, Op::Pull), bad(d, Op::Undo), bad(d, amends("x", None))), ("没有拉取：正在合并，先完成它".into(), "正在合并，不能撤销上一个提交".into(), "没有提交：先解决 a/x、keep 的冲突".into()));
        assert_eq!((bad(d, commits("x", None)), bad(d, Op::Drop(r.torn.clone()))), ("没有提交：先解决 a/x、keep 的冲突".into(), "先解决冲突，再放弃改动".into()));
        sh(d, "printf 'both\\n' > keep");
        go(d, Op::Stage(r.torn)).unwrap();
        assert_eq!((names(&at(d).staged), at(d).torn.len()), ("Mkeep".into(), 0));
        assert_eq!(bad(d, amends("x", None)), "正在合并，不能修改上一个提交");
        // Git has a message ready for it, without the remarks.
        assert_eq!(ok(d, commits("", None)), "已提交 1 个文件");
        assert!(sh(d, "git log -1 --format=%B").starts_with("Merge branch 'main' of ") && !sh(d, "git log -1 --format=%B").contains('#'));
        assert_eq!((at(d).log[0].parents.len(), at(d).midst), (2, None));
        assert_eq!(ok(d, Op::Sync), "已推送到 origin/main");
        sh(d, "git config pull.rebase true; cd other; git pull -q; printf 'theirs 2\\n' > keep; git commit -qam t2; git push -q; cd ..; printf 'ours 2\\n' > keep; git commit -qam o2");
        assert!(bad(d, Op::Pull).starts_with("拉取以后有冲突：keep。解决以后在终端里运行 git rebase --continue"));
        assert_eq!((at(d).midst, at(d).branch, at(d).torn.len()), (Some("变基"), "".into(), 1));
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
        assert_eq!((&r.far[..], r.branches.len()), (&["origin/theirs".to_owned()][..], 3));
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
        assert!(at(d).upstream.is_none() && at(d).pushes().is_some_and(|p| p.2 && p.1 == "origin/main"));
    }
    #[test]
    fn other_kinds_of_repositories() {
        let p = place("kinds");
        let d = &p.0;
        // With longer names for everything in it.
        sh(d, &format!("git init -q -b main --object-format=sha256; {ME}; echo 1 > f; git add f; echo 2 >> f; printf '#!/bin/sh\\nexit 1\\n' > .git/hooks/pre-commit; chmod +x .git/hooks/pre-commit"));
        go(d, commits("x", Some(at(d).files))).unwrap_err();
        assert_eq!((names(&at(d).staged), names(&at(d).files), at(d).staged[0].lines), ("Af".into(), "Mf".into(), Some((1, 0))));
        sh(d, "rm .git/hooks/pre-commit");
        ok(d, commits("x", Some(at(d).files)));
        let id = at(d).head;
        assert_eq!((id.len(), sums(d, &[id.clone()])[&id]), (64, (1, 2, 0)));
        // Only the end of the history is here, and another repository is a part of this one.
        let p = place("part");
        let d = &p.0;
        begin(d);
        sh(d, "for i in 1 2 3; do git commit -q --allow-empty -m c$i; done; echo part >> .git/info/exclude; git clone -q --depth 2 \"file://$PWD\" part; git -c protocol.file.allow=always submodule --quiet add \"file://$PWD\" sub; git commit -qm sub; cd sub; git config user.name T; git config user.email t@t; git commit -q --allow-empty -m on; echo x > mine");
        let r = match find(&d.join("part"), true, 200) { Found::Repo(r) => *r, f => panic!("{f:?}") };
        assert_eq!((r.log.len(), r.more, r.log[1].parents.len()), (2, false, 0));
        assert_eq!(names(&at(d).files), "Msub");
        assert_eq!(bad(d, Op::Drop(at(d).files)), "没有恢复：sub 现在是一个目录");
        go(d, Op::Stage(at(d).files)).unwrap();
        assert_eq!((names(&at(d).staged), names(&at(d).files), sh(d, "cat sub/mine")), ("Msub".into(), "Msub".into(), "x".into()));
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
        g.act(Op::Undo);
        g.act(Op::Undo);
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
            *r
        };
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
        timed("commit 3000", commits("many", Some(r.files.clone())), &r);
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
        assert_eq!(bad(d, Op::BranchAt("a..b".into(), r.head.clone())), "分支不能叫这个名字");
        assert!(bad(d, Op::BranchAt("main".into(), r.head)).contains("已经有 main"));
    }
    #[test]
    fn a_commit_can_be_synced_at_once() {
        let p = place("then");
        let d = &p.0;
        shared(d);
        sh(d, "cd other; echo o > o; git add o; git commit -qm '别人的'; git push -q");
        sh(d, "echo i > i; git add i");
        let v = go(d, Op::Commit { text: "这里的".into(), all: None, amend: false, then: Then::Sync }).unwrap();
        assert_eq!(v[0], Did::Committed);
        assert!(matches!(v.last(), Some(Did::Said(s)) if s.starts_with("已提交 1 个文件。已拉取 1 个提交") && s.ends_with("推送到 origin/main")), "{v:?}");
        let r = at(d);
        assert_eq!((r.ahead, r.behind, r.log.len()), (0, 0, 4));
        // The commit stays, whatever becomes of the rest.
        sh(d, "rm -rf far.git; echo j > j; git add j");
        let v = go(d, Op::Commit { text: "又一个".into(), all: None, amend: false, then: Then::Sync }).unwrap();
        assert!(v[0] == Did::Committed && matches!(v.last(), Some(Did::Bad(s)) if s.starts_with("已提交 1 个文件。")), "{v:?}");
    }
    #[test]
    fn lines_that_look_like_headers_are_lines() {
        let d = parse("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,2 @@ fn a()\n--- b\n+++ c\n x\n@@ -9 +9,0 @@\n-y\n\\ No newline at end of file\n");
        assert_eq!((d.hunks.len(), d.hunks[0].about.as_str(), &d.hunks[0].lines[..]), (2, "fn a()", &[('-', 1, "-- b".into()), ('+', 1, "++ c".into()), (' ', 2, "x".into())][..]));
        assert_eq!((d.hunks[1].at, &d.hunks[1].lines[..]), (9, &[('-', 9, "y".to_owned())][..]));
    }
}
