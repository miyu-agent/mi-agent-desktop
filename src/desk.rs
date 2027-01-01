//! All sessions and what goes on in them: what's asked of mi, and what its answers change. It knows nothing of windows.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::acp::{Fault, Heard, Link};
use crate::files::{Added, Limit, back};
use crate::talk::{self, End, From, Part, Turn, causes, fail, own};
use crate::words::{tr, tr_as, zh};

fn str(v: &Value) -> &str { v.as_str().unwrap_or_default() }

/// A message that hasn't been sent yet.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Note { pub text: String, pub files: Vec<Added> }
impl Note {
    pub fn is_empty(&self) -> bool { self.text.trim().is_empty() && self.files.is_empty() }
    /// Several as one.
    fn all(v: impl IntoIterator<Item = Note>) -> Note { let v: Vec<Note> = v.into_iter().collect(); Note { text: v.iter().map(|n| n.text.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n"), files: v.into_iter().flat_map(|n| n.files).collect() } }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum Stage { /** Only its name is known. */ #[default] Shut, Opens, Open, /** It's open somewhere else. */ Locked, /** It couldn't be opened, and why. */ Bad(String) }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Choice { pub now: String, /** Value, name, and what there is to say about it. */ pub all: Vec<(String, String, String)> }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Use { pub used: u64, /** The window that's really used, or 0 if nobody knows it. */ pub size: u64, /** What the user has set for this session, if anything, and what it would be without that. */ pub set: Option<u64>, pub usual: Option<u64>, /** mi tells those two. */ pub tells: bool, /** At how many percent it's packed. */ pub line: Option<u64>, /** What mi itself shows of it. */ pub parts: Vec<String>, pub cost: String, pub total: u64, pub input: u64, pub output: u64, pub cached: u64, /** How often it was packed or cleared. */ pub folds: u64, pub bad: bool }

/// What's sent in place of a message that's taken back: the same once more, or this.
enum Again { Same, With(Note) }
/// Something that's done again and again, or once at a certain time.
#[derive(Clone, PartialEq, Debug)]
pub struct Timer { /** Only once, which the AI has set itself. */ pub once: bool, /** In seconds, if it's always as long. */ pub every: Option<u64>, /** What's to be done, unless the AI decides that too. */ pub what: String, /** In milliseconds since 1970, once that's known. */ pub next: Option<i64>, /** How often it has been done. */ pub count: u64 }
/// How something in the background stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goes { Runs, Done, Failed, Stopped }
/// A command in the background, or a subagent.
#[derive(Clone, PartialEq, Debug)]
pub struct Job { pub id: String, pub agent: bool, /** It knows what was said before it was sent out. */ pub fork: bool, pub title: String, pub command: String, pub goes: Goes, /** How it ended, or what it does right now, as mi says it. */ pub said: String, /** In milliseconds since 1970. */ pub since: i64, /** How long it took, in milliseconds. */ pub took: u64, /** Which subagent it's from. */ pub parent: Option<String>, pub session: String, /** It listens. */ pub talks: bool, /** It does something right now, and doesn't only wait. */ pub works: bool, pub tokens: u64 }
/// What one of them wrote, or its end.
#[derive(Clone, PartialEq, Debug)]
pub struct Out { pub text: String, /** What was before that isn't there. */ pub cut: bool, /** What there is to say if it's nothing. */ pub note: String, /** When it was asked for. */ at: Instant, asked: bool }
/// Stands for something that was sent along with a message, until that comes back.
pub fn kept(i: usize) -> Value { json!({"kept": i}) }

/// A message that mi has, and that isn't in the conversation yet: what it calls it, once that's known.
pub struct Handed { key: u32, id: Option<String>, waits: bool, /** It's to be taken back, and that hasn't been answered yet. */ back: bool, at: Instant, pub note: Note }
impl Handed {
    /// One that goes out at once isn't seen to wait.
    pub fn is_seen(&self) -> bool { self.waits || self.at.elapsed() > Duration::from_millis(250) }
}

#[derive(Default)]
pub struct Session {
    pub id: String, pub title: String, pub dir: String, /** When it was last used, in seconds since 1970. */ pub at: i64, pub stage: Stage, pub turns: Vec<Turn>,
    /** Since when it's been answering. */ pub busy: Option<Instant>, /** The message that's answered, or waits for that, and its turn. */ asked: Option<(u32, Note)>, /** The turn that was begun without one. */ woke: Option<u32>, /** The turn that ended last. */ ended: Option<u32>, /** It was told to stop, and hasn't yet. */ stops: bool, /** What waits is said all at once then. */ hurries: bool, /** A message that mi didn't take, and its turn. */ lost: Option<(u32, Note)>, /** What mi says while it waits to ask once more. */ pub retry: Option<String>, /** What it's asked to take back is to be sent again. */ again: Option<(u32, Again)>,
    before: Option<String>, /** There's more before what's loaded, and whether it's on its way. */ pub more: bool, pub loads: bool,
    pub model: Choice, pub effort: Choice, pub preset: (String, String), pub usage: Use, /** Name and what it does. */ pub commands: Vec<(String, String)>,
    pub jobs: u64, pub timer: Option<Timer>, /** What mi passes on as soon as it can, and what's said once the turn is over. */ pub handed: Vec<Handed>, pub queue: Vec<Note>, pub draft: Note, /** Its last turn failed, and nobody has looked at it. */ pub mark: bool,
    /** It was begun here, and nothing has been said in it. */ pub fresh: bool, /** Its title was taken away, and it's asked what it's called now. */ unnamed: bool,
    /** What goes on in the background, or did, and how much more of that there was. */ pub tasks: Vec<Job>, pub lost_tasks: u64, pub outs: HashMap<String, Out>, /** What ended and hasn't found its place in the text yet. */ reports: Vec<(String, String)>, /** It's a subagent: whose, and which one. */ pub agent: Option<(String, String)>,
}
impl Session {
    /// Nothing would be lost by closing it.
    /// How many commands and subagents run, those that a subagent has begun too.
    pub fn at_work(&self) -> u64 { (self.tasks.iter().filter(|j| j.goes == Goes::Runs).count() as u64).max(self.jobs) }
    fn backs(&mut self) { let v: Vec<&str> = self.tasks.iter().filter(|t| t.goes == Goes::Runs && !t.agent).map(|t| t.id.as_str()).collect(); for t in &mut self.turns { t.backs(&v); } }
    /// Puts what ended meanwhile where the model is now, once that's between two things or all is over.
    fn report(&mut self, of: Option<u32>, said: bool, over: bool) {
        if self.reports.is_empty() { return; }
        let key = of.or(self.woke).or(self.asked.as_ref().map(|a| a.0));
        let Some(t) = self.turns.iter_mut().rev().find(|t| Some(t.key) == key).filter(|t| over || t.is_between(said)) else { return };
        for (id, text) in self.reports.drain(..) { t.parts.push(Part::Note { how: talk::Tell::Woke, text, id: format!("job:{id}") }); }
        t.touch();
    }
    fn is_idle(&self) -> bool { self.busy.is_none() && self.jobs == 0 && self.timer.is_none() && self.queue.is_empty() && self.handed.is_empty() }
    /// Something runs that has to be over before anything can be said.
    pub fn runs(&self) -> bool { self.live().is_some_and(|t| matches!(t.parts.last(), Some(Part::Steps { v, .. }) if v.iter().any(|s| s.is_run()))) }
    /// mi does something itself for this. Clearing takes nothing after it: with that it's a message.
    pub fn is_command(&self, n: &Note) -> bool { n.files.is_empty() && self.commands.iter().any(|(c, _)| n.text.trim().strip_prefix('/').and_then(|t| t.strip_prefix(c.as_str())).is_some_and(|r| r.is_empty() || c != "clear" && r.starts_with(char::is_whitespace))) }
    /// All that waits to be said.
    pub fn waits(&self) -> impl Iterator<Item = &Note> { self.handed.iter().filter(|h| h.is_seen()).map(|h| &h.note).chain(&self.queue) }
    /// Turns that are over and whose files nobody has looked for yet: what tells about them.
    pub fn unlooked(&mut self) -> Vec<(u32, Option<i64>, String, Vec<String>, f64)> {
        let live = self.goes();
        self.turns.iter_mut().filter(|t| Some(t.key) != live && t.made.is_none()).map(|t| { t.made = Some(Default::default()); let w = t.work(); (t.key, t.id, w.0, w.1, w.2) }).filter(|t| t.4 > 0.0).collect()
    }
    /// The turn that's going on.
    pub fn goes(&self) -> Option<u32> { self.busy.and_then(|_| self.live().map(|t| t.key)) }
    /// The turn that something is done in now.
    pub fn live(&self) -> Option<&Turn> { let k = self.woke.or(self.asked.as_ref().map(|a| a.0)); self.turns.iter().rev().find(|t| Some(t.key) == k).or(self.turns.last()) }
}
#[derive(Clone, PartialEq, Debug)]
pub struct Preset { pub id: String, pub name: String }

pub enum About { Hello, List, /** All of them again, for what this one is called without a title of its own. */ Called(String), /** Where, and with which preset. */ New(String, String), Load(String), More(String), Say(String, u32), /** Which session, what of it, and what that was before. */ Set(String, String, String), /** It's to be said in the middle of a turn there. */ Hand(String, u32), /** That's to be taken back. */ Back(String, u32), Undo(String), /** And what was typed for it, if that was. */ Rename(String, Option<String>), Delete(String), Presets, Preset(String, String), /** Only what went wrong matters. */ Aid, /** It says itself what came of it. */ Says, Stopped, Spoken(String), /** What goes on in this one in the background. */ Jobs(String), /** What one of those wrote. */ Output(String, String), /** This subagent is looked at. */ View(String), /** What's in the context of this one. */ Context(String), /** Something about settings, by its number. */ Config(u64), /** What couldn't be read of them. */ Faults, /** The window of this one was set, by what was typed. */ Window(String, String), /** It says itself what came of what was typed. */ Typed(String, String), Nothing }
/// What whoever shows it should know.
#[derive(Clone, PartialEq, Debug)]
pub enum News { /** Say this for a moment. */ Tell(String), /** This session has ended a turn. */ Ended(String), /** Something was done in this one that may have changed files. */ Did(String), /** It has been opened, begun or loaded again: what was known of its turns means nothing now. */ Opened(String), /** This one has been deleted by the user, and whether it was looked at. */ Gone(String, bool), /** The same, but it only can't be found right now, and may come back. */ Lost(String, bool), /** There's no new session, though one was wanted. */ Unbegun, /** Its message is to be written again. */ Draft(String), /** Changing to this preset has a price, as is said here, with what can be done. */ Costs { session: String, preset: String, text: String }, /** What's in the context of this one, if that can be told. */ Context(String, Option<Value>), /** All sessions are known, and whether there are any. */ Listed(bool), /** What was typed in this session has been done, and what's to be said of that. Else why not. */ Ran { id: String, typed: String, said: Result<String, String> }, /** What came of what was asked about settings. */ Config(u64, Result<Value, Fault>), /** What was said in this one: which turn, when, and the beginning of it. */ Spoken(String, Vec<(i64, i64, String)>) }

pub struct Desk {
    #[cfg(test)] pub asks: Vec<(String, Value, Option<About>)>,
    /** The commands that mi hasn't answered yet: where they were typed, and what. */ typed: Vec<(String, String)>,
    link: Option<Link<About>>, pub sessions: Vec<Session>, pub presets: Vec<Preset>, pub usual: String, pub limit: Limit, /** It can tell what's in a context. */ tells: bool, /** It can take in what's said in the middle of a turn. */ pub says: bool, /** All that it can do, as it says itself. */ pub can: Value,
    /** Why nothing works, if that's so. */ pub down: Option<String>, /** The program for it is still being looked for. */ seeks: bool, /** It wasn't found. */ pub missing: bool, /** It's from before anything can be asked that's asked here. */ pub old: bool, /** What mi couldn't read of its settings, and whether that's known by now. It's asked for once there's no model. */ pub broken: Option<String>, /** Lines of it that were passed over. */ pub ignored: Vec<String>, pub knows: bool, looks: bool, /** What it calls itself. */ pub name: String, /** It worked, and then ended by itself. */ pub died: bool, pub ready: bool, pub listed: bool, /** There's no model yet. */ pub bare: bool, /** There are some, but none that new sessions have. */ pub unset: bool, /** What the user has is still in the folder from before, so nothing may be begun or written in the new one. */ pub unmoved: bool,
    /** A new session that nothing has been said in, and one that's on its way with the directory and preset it's for. */ pub fresh: Option<String>, coming: Option<(String, String)>, /** The one that's looked at. */ pub now: Option<String>,
    pub news: Vec<News>, /** What the AI can use besides mi's own tools, for every session that's opened. */ pub servers: Vec<Value>, turns: u32, told: Vec<String>, /** One that's to be looked at as soon as it has been loaded. */ pub next: Option<String>,
}
impl Default for Desk { fn default() -> Self { Desk { #[cfg(test)] asks: vec![], typed: vec![], servers: vec![], link: None, sessions: vec![], presets: vec![], usual: String::new(), limit: Limit::default(), tells: false, says: false, can: Value::Null, down: None, seeks: false, old: false, broken: None, ignored: vec![], knows: false, looks: false, name: String::new(), died: false, missing: false, unset: false, ready: false, listed: false, bare: false, unmoved: false, fresh: None, coming: None, now: None, news: vec![], turns: 12, told: vec![], next: None } } }

/// Seconds since 1970 of a time written like `2026-12-29T06:36:14.889Z`.
pub fn time(s: &str) -> i64 {
    let n = |a: usize, b: usize| s.get(a..b).and_then(|t| t.parse::<i64>().ok());
    let (Some(y), Some(m), Some(d), Some(h), Some(i), Some(e)) = (n(0, 4), n(5, 7), n(8, 10), n(11, 13), n(14, 16), n(17, 19)) else { return 0 };
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 719_469;
    days * 86400 + h * 3600 + i * 60 + e
}
pub fn unix() -> i64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
/// What a session is called after its first message.
fn heading(text: &str, file: Option<&talk::File>) -> String { if text.trim().is_empty() { file.map_or(String::new(), |f| f.said().into()) } else { title(text) } }
/// What it will be called until mi says so: the beginning of what was said, as long as there.
fn title(s: &str) -> String { let l = s.trim().lines().next().unwrap_or_default(); match l.char_indices().nth(50) { Some((n, _)) => format!("{}…", l[..n].trim_end()), None => l.into() } }

impl Desk {
    pub fn get(&self, id: &str) -> Option<&Session> { self.sessions.iter().find(|s| s.id == id) }
    pub fn get_mut(&mut self, id: &str) -> Option<&mut Session> { self.sessions.iter_mut().find(|s| s.id == id) }
    pub fn current(&self) -> Option<&Session> { self.now.as_deref().and_then(|n| self.get(n)) }
    pub fn current_mut(&mut self) -> Option<&mut Session> { let n = self.now.clone()?; self.get_mut(&n) }
    /// Those that are something to show in a list: not the one that hasn't begun.
    pub fn listed(&self) -> impl Iterator<Item = &Session> { self.sessions.iter().filter(|s| !s.fresh && s.agent.is_none()) }

    /// It's going to be started, once it's known which program that is. Until then nothing can be asked.
    pub fn awaits(&mut self) { (self.link, self.down, self.died, self.ready, self.seeks, self.missing) = (None, None, false, false, true, false); (self.old, self.knows, self.looks) = (false, false, false); }
    /// There's none.
    pub fn lacks(&mut self, why: String) { (self.down, self.seeks, self.missing) = (Some(why), false, true); }
    /// Starts mi, or starts it again.
    pub fn start(&mut self, program: &str, log: Option<std::fs::File>, turns: u32, wake: impl Fn() + Send + 'static) {
        (self.turns, self.down, self.died, self.ready, self.seeks, self.missing) = (turns, None, false, false, false, false);
        (self.old, self.knows, self.looks) = (false, false, false);
        match Link::open(program, log, wake) {
            Ok(mut l) => { l.ask("initialize", json!({"protocolVersion": 1, "clientCapabilities": {"session": {"notices": {}, "compaction": {}}, "_meta": {"litemiyu": {}}}, "clientInfo": {"name": "mi-agent-desktop", "title": crate::own::SHOWN, "version": env!("CARGO_PKG_VERSION")}}), About::Hello); self.link = Some(l); }
            Err(e) => self.down = Some(e),
        }
    }
    /// What was asked for in this way, and its answer, as if there were somebody to ask.
    #[cfg(test)]
    pub fn asked(&self, method: &str) -> Vec<&Value> { self.asks.iter().filter(|a| a.0.ends_with(method)).map(|a| &a.1).collect() }
    #[cfg(test)]
    pub fn reply(&mut self, method: &str, r: Result<Value, Fault>) { let a = self.asks.iter_mut().find(|a| a.0.ends_with(method) && a.2.is_some()).unwrap().2.take().unwrap(); self.answer(a, r); }
    #[cfg(test)]
    fn ask(&mut self, method: &str, params: Value, about: About) { self.asks.push((method.into(), params, Some(about))); }
    #[cfg(not(test))]
    fn ask(&mut self, method: &str, params: Value, about: About) { if let Some(l) = &mut self.link { l.ask(method, params, about); } }
    /// Asks something about settings. What comes of it is news with this number. None if there's nobody to ask.
    pub fn config(&mut self, method: &str, params: Value) -> Option<u64> { if !self.ready || self.unmoved { return None; } let l = self.link.as_mut()?; let n = l.last() + 1; l.ask(method, params, About::Config(n)); Some(n) }
    /// Nobody waits for that any more.
    pub fn never_mind(&mut self, n: u64) { if let Some(l) = &self.link { l.tell("$/cancel_request", json!({"requestId": n})); } }
    /// Settings have changed: which presets there are, and what it speaks.
    pub fn relearn(&mut self) { self.ask("_litemiyu/presets/list", json!({}), About::Presets); }
    /// The session that nothing has been said in is of before that.
    pub fn renew(&mut self) { self.coming = None; if let Some(f) = self.fresh.take() { self.drop(&f); } }
    /// There may be a model by now. A session that was begun without one doesn't know of that.
    pub fn retry(&mut self) { if self.bare || self.unset { self.renew(); (self.bare, self.unset) = (false, false); } }
    /// The same, but until it's known better there's still none.
    pub fn look_again(&mut self) { if self.bare || self.unset { self.renew(); } }
    /// Whether there's a model may be another thing in a moment.
    pub fn is_looking(&self) -> bool { self.coming.is_some() || self.looks }
    /// Without a model, it matters whether that's since mi couldn't read what was written.
    fn look_why(&mut self) { if self.can["settings"].is_u64() { self.looks = true; self.ask("_litemiyu/settings/list", json!({}), About::Faults); } else { (self.broken, self.ignored, self.knows) = (None, vec![], true); } }
    pub fn stop_all(&mut self, wait: Duration) { if let Some(mut l) = self.link.take() { l.close(wait); } }
    pub fn busy(&self) -> usize { self.sessions.iter().filter(|s| s.busy.is_some() || s.jobs > 0 || s.timer.is_some()).count() }

    // ---------- What the user wants ----------

    pub fn list(&mut self) { if self.ready { self.ask("session/list", json!({}), About::List); } }
    /// A session that something can be said in, there and with this preset. The one before it, if nobody said anything, goes.
    pub fn begin(&mut self, dir: &str, preset: &str) {
        let of = (dir.to_owned(), preset.to_owned());
        if !self.ready || self.unmoved || self.coming.as_ref() == Some(&of) { return; }
        if let Some(f) = self.fresh.clone() {
            if self.coming.is_none() && self.get(&f).is_some_and(|s| s.dir == dir && (preset.is_empty() || s.preset.0 == preset)) { return; }
            self.fresh = None;
            self.drop(&f);
        }
        let about = About::New(of.0.clone(), of.1.clone());
        self.coming = Some(of);
        let own = if preset.is_empty() { json!({}) } else { json!({"preset": preset}) };
        self.ask("session/new", json!({"cwd": dir, "mcpServers": self.servers, "_meta": {"litemiyu": own}}), about);
    }
    fn drop(&mut self, id: &str) { self.ask("session/close", json!({"sessionId": id}), About::Nothing); self.sessions.retain(|s| s.id != id); }
    /// Opens it. The one that was looked at is closed if nothing goes on in it, so that it can be opened elsewhere, and costs nothing here.
    pub fn open(&mut self, id: &str) {
        self.part(Some(id));
        (self.now, self.next) = (Some(id.into()), None);
        self.load(id);
    }
    /// Asks what's in the context of this session. False if it can't be told, and then nothing comes.
    pub fn context(&mut self, id: &str) -> bool {
        let can = self.tells && self.get(id).is_some_and(|s| s.agent.is_none() && s.stage == Stage::Open);
        if can { self.ask("_litemiyu/session/context", json!({"sessionId": id}), About::Context(id.into())); }
        can
    }
    /// Has it loaded while something else is still looked at. True if there's nothing to wait for.
    pub fn prepare(&mut self, id: &str) -> bool {
        self.next = Some(id.into());
        self.load(id);
        self.get(id).is_none_or(|s| s.stage != Stage::Opens)
    }
    fn load(&mut self, id: &str) {
        let (turns, ready, servers) = (self.turns, self.ready, self.servers.clone());
        let Some(s) = self.get_mut(id) else { return };
        s.mark = false;
        if !ready || matches!(s.stage, Stage::Open | Stage::Opens) { return; }
        s.stage = Stage::Opens;
        (s.turns, s.before, s.more, s.loads) = (vec![], None, false, false);
        let p = json!({"sessionId": id, "cwd": s.dir, "mcpServers": servers, "_meta": {"litemiyu": {"replay": {"turns": turns}}}});
        self.ask("session/load", p, About::Load(id.into()));
    }
    /// The session that's looked at, or whose subagent is.
    pub fn root(&self) -> Option<&Session> { let s = self.current()?; match &s.agent { Some((p, _)) => self.get(p), None => Some(s) } }
    /// Leaves what's looked at for another one. A subagent's own session stays while one of its subagents is looked at.
    fn part(&mut self, to: Option<&str>) {
        let Some(old) = self.now.clone().filter(|o| Some(o.as_str()) != to) else { return };
        let of = |d: &Desk, id: &str| d.get(id).and_then(|s| s.agent.as_ref()).map_or_else(|| id.to_owned(), |a| a.0.clone());
        let (root, next) = (of(self, &old), to.map(|t| of(self, t)));
        if root != old { self.leave(&old); }
        if next.as_ref() != Some(&root) { self.leave(&root); }
    }
    /// Looks at what a subagent does. All of it is told again, and then what's new.
    pub fn look_into(&mut self, root: &str, job: &str) -> Option<String> {
        let p = self.get(root)?;
        let j = p.tasks.iter().find(|j| j.id == job && j.agent)?;
        let (id, busy) = (j.session.clone(), (j.goes == Goes::Runs && j.works).then(Instant::now));
        if id.is_empty() || self.now.as_ref() == Some(&id) { return None; }
        let s = Session { id: id.clone(), title: j.title.clone(), dir: p.dir.clone(), at: p.at, stage: Stage::Opens, agent: Some((root.into(), job.into())), busy, ..Session::default() };
        self.part(Some(root));
        self.sessions.retain(|s| s.id != id);
        self.sessions.push(s);
        (self.now, self.next) = (Some(id.clone()), None);
        self.ask("_litemiyu/session/agents/view", json!({"sessionId": root, "job": job}), About::View(id.clone()));
        Some(id)
    }
    /// Has what one of them wrote read again, unless that was just done. Nothing is told when there's more.
    pub fn peek(&mut self, root: &str, job: &str) -> Option<Duration> {
        const EACH: Duration = Duration::from_secs(1);
        let s = self.get_mut(root)?;
        let runs = s.tasks.iter().find(|j| j.id == job)?.goes == Goes::Runs;
        if let Some(o) = s.outs.get(job) {
            if o.asked { return None; }
            if let Some(left) = EACH.checked_sub(o.at.elapsed()) { return runs.then_some(left); }
            if !runs { return None; }
        }
        let o = s.outs.entry(job.into()).or_insert_with(|| Out { text: String::new(), cut: false, note: String::new(), at: Instant::now(), asked: true });
        (o.asked, o.at) = (true, Instant::now());
        self.ask("_litemiyu/session/jobs/output", json!({"sessionId": root, "job": job, "maxBytes": 16384}), About::Output(root.into(), job.into()));
        None
    }
    pub fn stop_job(&mut self, root: &str, job: &str) { self.ask("_litemiyu/session/jobs/stop", json!({"sessionId": root, "job": job}), About::Aid); }
    fn leave(&mut self, id: &str) {
        if let Some((p, j)) = self.get(id).and_then(|s| s.agent.clone()) { self.ask("_litemiyu/session/agents/unview", json!({"sessionId": p, "job": j}), About::Nothing); return self.sessions.retain(|s| s.id != id); }
        let Some(s) = self.get_mut(id) else { return };
        if s.stage != Stage::Open || !s.is_idle() || s.fresh { return; }
        s.stage = Stage::Shut;
        s.turns.clear();
        s.tasks.clear();
        s.outs.clear();
        self.ask("session/close", json!({"sessionId": id}), About::Nothing);
    }
    /// Nothing is looked at.
    pub fn look_away(&mut self) { self.part(None); self.now = None; }
    pub fn earlier(&mut self, id: &str) {
        let turns = self.turns;
        let Some(s) = self.get_mut(id) else { return };
        let Some(b) = s.before.clone().filter(|_| s.more && !s.loads && s.stage == Stage::Open) else { return };
        s.loads = true;
        self.ask("_litemiyu/session/history", json!({"sessionId": id, "before": b, "turns": turns}), About::More(id.into()));
    }
    /// Says something. In the middle of a turn mi puts it in as soon as that can be, and if it doesn't know how to, it's kept until the turn is over.
    /// Says it there. The turn that this has begun, if it has at once.
    pub fn say(&mut self, id: &str, n: Note) -> Option<u32> {
        let was = self.get(id).and_then(|s| s.turns.last()).map(|t| t.key);
        self.put(id, n, None);
        self.get(id)?.turns.last().filter(|t| Some(t.key) != was && matches!(t.from, From::User { .. })).map(|t| t.key)
    }
    /// The same, in the place of a turn that's there already.
    fn put(&mut self, id: &str, n: Note, at: Option<u32>) {
        if let Some((p, j)) = self.get(id).and_then(|s| s.agent.clone()) { return self.ask("_litemiyu/session/agents/say", json!({"sessionId": p, "job": j, "prompt": [{"type": "text", "text": n.text.trim()}]}), About::Aid); }
        let Some(s) = self.get_mut(id) else { return };
        if s.busy.is_some() || s.stage != Stage::Open { if self.says && self.takes(id, &n) { return self.hand(id, n, false); } self.get_mut(id).unwrap().queue.push(n); return; }
        let text = n.text.trim().to_owned();
        let command = s.is_command(&n);
        if s.title.is_empty() { s.title = heading(&text, n.files.first().map(|f| &f.file)); }
        (s.busy, s.lost, s.mark, s.at) = (Some(Instant::now()), None, false, unix());
        let from = if command { From::Nobody } else { From::User { text: text.clone(), files: n.files.iter().map(|f| f.file.clone()).collect() } };
        let key = if let Some(t) = s.turns.iter_mut().find(|t| Some(t.key) == at) { t.from = from; t.anew(); t.key } else { let t = Turn::new(from); let k = t.key; s.turns.push(t); k };
        s.asked = Some((key, n.clone()));
        let was = std::mem::take(&mut s.fresh);
        let p = blocks(&n);
        if was { self.fresh = None; }
        self.ask("session/prompt", json!({"sessionId": id, "prompt": p}), About::Say(id.into(), key));
    }
    /// It can be put into what goes on there.
    fn takes(&self, id: &str, n: &Note) -> bool { self.get(id).is_some_and(|s| s.busy.is_some() && s.stage == Stage::Open && s.agent.is_none() && s.again.is_none() && !s.stops && s.queue.is_empty() && !s.is_command(n)) }
    fn hand(&mut self, id: &str, n: Note, now: bool) {
        let Some(s) = self.get_mut(id) else { return };
        let mut p = json!({"sessionId": id});
        if now { p["now"] = true.into(); }
        let key = talk::key();
        if !n.is_empty() { p["prompt"] = blocks(&n).into(); s.handed.push(Handed { key, id: None, waits: false, back: false, at: Instant::now(), note: n }); }
        self.ask("_litemiyu/session/say", p, About::Hand(id.into(), key));
    }
    /// Doesn't wait for a command that's running: it's stopped, and all that waits is said as one. True if there's something like that.
    pub fn hurry(&mut self, id: &str, n: Note) -> bool {
        let says = self.says;
        let Some(s) = self.get_mut(id).filter(|s| s.busy.is_some() && s.agent.is_none() && s.runs()) else { return false };
        if says && s.queue.is_empty() { if n.is_empty() && s.handed.is_empty() { return true; } if !s.stops && !s.is_command(&n) { s.stops = true; self.hand(id, n, true); return true; } }
        if !n.is_empty() { s.queue.push(n); }
        if s.queue.is_empty() { return true; }
        s.hurries = true;
        self.stop(id);
        true
    }
    /// Takes one back that's waiting. One that mi has comes back once it says so.
    pub fn unsay(&mut self, id: &str, i: usize) -> Option<Note> {
        let s = self.get_mut(id)?;
        let n = s.handed.iter().filter(|h| h.is_seen()).count();
        if i >= n { return (i - n < s.queue.len()).then(|| s.queue.remove(i - n)); }
        let h = s.handed.iter_mut().filter(|h| h.is_seen()).nth(i)?;
        let (key, m) = (h.key, h.id.clone()?);
        h.back = true;
        self.ask("_litemiyu/session/unsay", json!({"sessionId": id, "message": m}), About::Back(id.into(), key));
        None
    }
    /// Takes back the one that was said last. None if none waits, or it's already on its way back. One that mi has comes later.
    pub fn unsay_last(&mut self, id: &str) -> Option<Option<Note>> {
        let s = self.get_mut(id)?;
        if let Some(n) = s.queue.pop() { return Some(Some(n)); }
        let i = s.handed.iter().filter(|h| h.is_seen()).enumerate().filter(|h| !h.1.back && h.1.id.is_some()).last()?.0;
        Some(self.unsay(id, i))
    }
    pub fn stop(&mut self, id: &str) {
        let Some(s) = self.get_mut(id).filter(|s| s.busy.is_some()) else { return };
        if let Some((p, j)) = s.agent.clone() { return self.ask("_litemiyu/session/agents/interrupt", json!({"sessionId": p, "job": j}), About::Aid); }
        s.stops = true;
        if let Some(l) = &self.link { l.tell("session/cancel", json!({"sessionId": id})); }
    }
    /// The model or how hard it thinks.
    pub fn choose(&mut self, id: &str, what: &str, value: &str) {
        let Some(s) = self.get_mut(id) else { return };
        let c = if what == "model" { &mut s.model } else { &mut s.effort };
        let was = std::mem::replace(&mut c.now, value.into());
        self.ask("session/set_config_option", json!({"sessionId": id, "configId": what, "value": value}), About::Set(id.into(), what.into(), was));
    }
    pub fn undo(&mut self, id: &str, turn: i64) { self.ask("_litemiyu/session/undo", json!({"sessionId": id, "turn": turn}), About::Undo(id.into())); }
    /// It has this title now, or none of its own: then it's called after the first message, as mi does it.
    fn called(&mut self, id: &str, to: &str) {
        let Some(s) = self.get_mut(id) else { return };
        if !to.is_empty() { (s.unnamed, s.title) = (false, to.into()); return; }
        // What came in by itself isn't a message. A command can be one, but what was typed isn't known any more.
        let all = s.stage == Stage::Open && !s.more;
        match s.turns.iter().find(|t| !matches!(t.from, From::Woke(_))).map(|t| &t.from) {
            Some(From::User { text, files }) if all => (s.unnamed, s.title) = (false, heading(text, files.first())),
            None if all => (s.unnamed, s.title) = (false, String::new()),
            _ => if !std::mem::replace(&mut s.unnamed, true) { self.ask("session/list", json!({}), About::Called(id.into())); }
        }
    }
    /// Gives it another title, or none. `typed` is the command that says so, and is told of once it's done.
    pub fn rename(&mut self, id: &str, to: &str, typed: Option<&str>) {
        if self.get(id).is_some_and(|s| matches!(s.stage, Stage::Locked | Stage::Bad(_))) { return self.news.push(News::Tell(tr("会话未打开，无法重命名").into())); }
        if let Some(t) = typed && self.asks_already(id, t) { return; }
        // Only an open one can be, and this one may not be.
        let shut = self.get(id).is_some_and(|s| s.stage == Stage::Shut);
        if shut { let p = json!({"sessionId": id, "cwd": self.get(id).unwrap().dir, "mcpServers": []}); self.ask("session/resume", p, About::Aid); }
        self.ask("_litemiyu/session/rename", json!({"sessionId": id, "title": to}), About::Rename(id.into(), typed.map(Into::into)));
        if shut { self.ask("session/close", json!({"sessionId": id}), About::Nothing); }
    }
    pub fn delete(&mut self, id: &str) {
        if self.get(id).is_some_and(|s| matches!(s.stage, Stage::Open | Stage::Opens)) { self.ask("session/close", json!({"sessionId": id}), About::Nothing); }
        self.ask("session/delete", json!({"sessionId": id}), About::Delete(id.into()));
    }
    pub fn preset(&mut self, id: &str, preset: &str, now: bool) { self.ask("_litemiyu/session/preset", json!({"sessionId": id, "preset": preset, "how": if now { "now" } else { "ask" }}), About::Preset(id.into(), preset.into())); }
    /// Sends the message of a turn that failed again, in place of that turn.
    pub fn again(&mut self, id: &str, key: u32) {
        let Some(s) = self.get_mut(id).filter(|s| s.busy.is_none()) else { return };
        let Some(i) = s.turns.iter().position(|t| t.key == key) else { return };
        match (s.turns[i].id, &s.turns[i].from) {
            // It comes back with everything that was sent along with it, and goes out again. Nothing of that is seen: it stays where it is.
            (Some(n), _) => { s.turns.truncate(i + 1); s.turns[i].anew(); (s.again, s.busy) = (Some((key, Again::Same)), Some(Instant::now())); self.undo(id, n); }
            // mi never kept it.
            (None, From::User { text, .. }) => { let n = s.lost.take().filter(|l| l.0 == key).map_or_else(|| Note { text: text.clone(), files: vec![] }, |l| l.1); s.turns.truncate(i + 1); self.put(id, n, Some(key)); }
            _ => {}
        }
    }

    /// Sends this in place of the message of that turn, which goes with all that came after it.
    pub fn edit(&mut self, id: &str, turn: i64, n: Note) { 
        let Some(s) = self.get_mut(id).filter(|s| s.busy.is_none()) else { return };
        let Some(i) = s.turns.iter().position(|t| t.id == Some(turn)) else { return };
        s.turns.truncate(i + 1);
        let key = s.turns[i].key;
        // What's kept of its files is only known once it has come back.
        let old = if let From::User { files, .. } = &s.turns[i].from { files.clone() } else { vec![] };
        s.turns[i].from = From::User { text: n.text.trim().into(), files: n.files.iter().map(|f| f.block["kept"].as_u64().and_then(|i| old.get(i as usize)).unwrap_or(&f.file).clone()).collect() };
        s.turns[i].anew();
        (s.again, s.busy) = (Some((key, Again::With(n))), Some(Instant::now()));
        self.undo(id, turn);
    }
    /// Everything that goes on in it ends, and nothing begins by itself after that.
    pub fn stop_everything(&mut self, id: &str) { if let Some(s) = self.get_mut(id) && s.busy.is_some() { s.stops = true; } self.ask("_litemiyu/session/stop_all", json!({"sessionId": id}), About::Stopped); }
    /// All that was said in it, for a list of that. What isn't here yet is there as well.
    pub fn spoken(&mut self, id: &str) { self.ask("_litemiyu/session/spoken", json!({"sessionId": id}), About::Spoken(id.into())); }
    /// Sets the window of a session to so many tokens, or with 0 to what it is without that. None if this mi can't.
    pub fn window(&mut self, id: &str, to: u64, typed: &str) -> Option<()> {
        self.can["window"].as_u64().filter(|n| *n > 0)?;
        if self.asks_already(id, typed) { return Some(()); }
        self.ask("_litemiyu/session/window", json!({"sessionId": id, "window": to}), About::Window(id.into(), typed.into()));
        Some(())
    }
    /// Whether the same was typed there just before, and has no answer yet. If not it's remembered: whoever keeps Enter down means it once.
    fn asks_already(&mut self, id: &str, typed: &str) -> bool { let is = self.typed.iter().any(|t| t.0 == id && t.1 == typed); if !is { self.typed.push((id.into(), typed.into())); } is }
    /// That has its answer.
    pub fn settled(&mut self, id: &str, typed: &str) { self.typed.retain(|t| !(t.0 == id && t.1 == typed)); }
    /// It isn't running, or not ready yet.
    pub fn is_off(&self) -> bool { self.down.is_some() || self.seeks || self.link.is_some() && !self.ready }
    /// The AI does something there, or one of its subagents does. A command in the background isn't that.
    pub fn works(&self, id: &str) -> bool { self.get(id).is_some_and(|s| s.busy.is_some() || s.tasks.iter().any(|j| j.agent && j.works && j.goes == Goes::Runs)) }
    /// Begins a loop in the middle of a turn, or ends one: that has no need to wait. False if this mi can't.
    pub fn turn_loop(&mut self, id: &str, words: &str, typed: &str) -> bool {
        if self.can["loop"].as_u64().is_none_or(|n| n < 3) { return false; }
        if self.asks_already(id, typed) { return true; }
        let (what, mut p) = (if matches!(words, "off" | "stop" | "clear") { "stop" } else { "start" }, json!({"sessionId": id}));
        if what == "start" { p["words"] = words.into(); }
        self.ask(&format!("_litemiyu/session/loop/{what}"), p, About::Typed(id.into(), typed.into()));
        true
    }
    pub fn stop_timer(&mut self, id: &str) { self.ask("_litemiyu/session/loop/stop", json!({"sessionId": id}), About::Says); }

    // ---------- What comes of it ----------

    /// Takes in all there is to hear. True if anything has changed.
    pub fn hear(&mut self) -> bool {
        let mut any = false;
        while let Some(h) = self.link.as_ref().and_then(|l| l.next()) {
            any = true;
            match h {
                Heard::Told(k, v) => self.told(&k, v),
                Heard::Answer(id, r) => if let Some(a) = self.link.as_mut().and_then(|l| l.about(id)) { self.answer(a, r); },
                Heard::Gone => {
                    let left = self.link.take().map(|mut l| l.left()).unwrap_or_default();
                    for a in left { if !matches!(a, About::Hello) { self.answer(a, Err(Fault::gone())); } }
                    self.down = Some(zh!("mi 已退出，未完成的回答已中断。").into());
                    self.died = self.ready;
                    self.ready = false;
                    (self.fresh, self.coming) = (None, None);
                    if let Some((p, _)) = self.current().and_then(|s| s.agent.clone()) { self.now = Some(p); }
                    self.sessions.retain(|s| !s.fresh && s.agent.is_none());
                    for s in &mut self.sessions { let h = std::mem::take(&mut s.handed); if !h.is_empty() { s.draft = Note::all(h.into_iter().map(|h| h.note).chain([std::mem::take(&mut s.draft)])); self.news.push(News::Draft(s.id.clone())); } for k in [s.woke.take(), s.asked.take().map(|a| a.0)].into_iter().flatten() { over(s, k, true); } s.busy = None; if s.stage != Stage::Shut { s.stage = Stage::Shut; } (s.jobs, s.timer, s.loads) = (0, None, false); s.tasks.clear(); s.outs.clear(); }
                }
            }
        }
        any
    }

    #[cfg(test)]
    pub fn told_said(&mut self, id: &str, m: &str) { self.told("_litemiyu/session/said", json!({"sessionId": id, "messages": [m], "state": "delivered"})); }
    #[cfg(test)]
    pub fn runs_job(&mut self, id: &str, agent: bool, works: bool) { let j = Job { id: "j".into(), agent, fork: false, title: String::new(), command: String::new(), goes: Goes::Runs, said: String::new(), since: 0, took: 0, parent: None, session: String::new(), talks: false, works, tokens: 0 }; self.get_mut(id).unwrap().tasks = vec![j]; }
    fn told(&mut self, k: &str, v: Value) {
        let id = str(&v["sessionId"]).to_owned();
        let Some(s) = self.sessions.iter_mut().find(|s| s.id == id) else { return };
        match k {
            "session/update" => {
                let u = &v["update"];
                match str(&u["sessionUpdate"]) {
                    "available_commands_update" => s.commands = u["availableCommands"].as_array().into_iter().flatten().map(|c| (str(&c["name"]).to_owned(), str(&c["description"]).to_owned())).collect(),
                    "config_option_update" => options(s, &u["configOptions"]),
                    "session_info_update" => { if let Some(t) = u["updatedAt"].as_str() { s.at = time(t); } if let Some(t) = u.get("title") { self.called(&id, str(t)); } }
                    what => {
                        if what == "usage_update" { usage(s, u); }
                        let live = s.stage == Stage::Open;
                        if live && matches!(what, "agent_thought_chunk" | "tool_call" | "compaction_update") { s.report(None, true, false); }
                        // What a turn took is said once it's over, when another may have begun.
                        let n = own(u)["turn"].as_i64();
                        let key = if what == "usage_update" && n.is_none() { s.ended } else { s.woke.or(s.asked.as_ref().map(|a| a.0)) };
                        // A command is no turn of mi's: what comes of it has the number of whatever turn was before.
                        let asked = s.asked.as_ref().filter(|a| live && s.woke.is_none() && s.is_command(&a.1)).map(|a| a.0);
                        let note = &own(u)["notice"];
                        if let Some(key) = asked && note.is_object() && !matches!(str(&note["result"]), "compacted" | "cleared" | "started" | "stopped") {
                            // Nothing has become of it. That's said for a moment, and leaves nothing behind.
                            if let Some(t) = s.turns.iter_mut().find(|t| t.key == key) { t.parts.clear(); t.touch(); }
                            return self.news.push(News::Tell(str(&u["content"]["text"]).to_owned()));
                        }
                        let began = (live && what == "compaction_update").then(|| s.turns.iter().rposition(|t| t.has_note(str(&u["compactionId"])))).flatten();
                        let its = asked.filter(|_| what == "compaction_update" || note.is_object()).and_then(|k| s.turns.iter().position(|t| t.key == k));
                        let i = if let Some(i) = began.or(its) { Some(i) } else if live { s.turns.iter().rposition(|t| n.is_some() && t.id == n).or_else(|| s.turns.iter().rposition(|t| Some(t.key) == key)) } else { None };
                        let rest = i.map(|i| s.turns.split_off(i + 1)).unwrap_or_default();
                        // What was stopped is told of as failed.
                        let mut other = (live && s.stops && u["status"] == "failed").then(|| { let mut u = u.clone(); u["stopped"] = true.into(); u });
                        if began.or(its).is_some() && let Some(o) = other.get_or_insert_with(|| u.clone())["_meta"]["litemiyu"].as_object_mut() { o.remove("turn"); }
                        let any = talk::take(&mut s.turns, other.as_ref().unwrap_or(u), live);
                        s.turns.extend(rest);
                        if u["status"] == "completed" { s.backs(); }
                        if any && live && s.retry.is_some() && what != "usage_update" { s.retry = None; }
                        if live && what == "tool_call_update" && matches!(str(&u["status"]), "completed" | "failed") { self.news.push(News::Did(id)); }
                    }
                }
            }
            "_litemiyu/session/retry" => s.retry = (v["state"] == "waiting").then(|| str(&v["line"]).into()),
            "_litemiyu/session/said" => {
                let is = |h: &Handed| v["messages"].as_array().into_iter().flatten().any(|m| m.as_str() == h.id.as_deref());
                let (gone, left) = std::mem::take(&mut s.handed).into_iter().partition(is);
                s.handed = left;
                let n = Note::all(gone.into_iter().map(|h| h.note));
                if n.is_empty() { return; }
                if v["state"] != "delivered" { s.draft = Note::all([n, std::mem::take(&mut s.draft)]); return self.news.push(News::Draft(id)); }
                let key = s.woke.or(s.asked.as_ref().map(|a| a.0));
                let Some(t) = s.turns.iter_mut().rev().find(|t| Some(t.key) == key) else { return };
                let (text, files) = (n.text, n.files.into_iter().map(|f| f.file).collect());
                // It's what has begun this one.
                if t.parts.is_empty() && (t.from == From::Nobody || matches!(&t.from, From::Woke(v) if v.is_empty())) { t.from = From::User { text, files }; }
                else { t.settle(); t.parts.push(Part::User(text, files)); }
                t.touch();
                (s.at, s.retry) = (unix(), None);
            }
            "_litemiyu/session/woke" => if v["state"] == "started" {
                // It wasn't passed on after all, so this turn is about it.
                for j in v["causes"].as_array().into_iter().flatten().map(|c| format!("job:{}", str(&c["job"]))) { if let Some(t) = s.turns.last_mut() { let n = t.parts.len(); t.parts.retain(|p| !matches!(p, Part::Note { id, .. } if *id == j)); if t.parts.len() < n { t.touch(); } } }
                let mut t = Turn::new(match causes(&v["causes"]) { c if c.is_empty() => From::Nobody, c => From::Woke(c) });
                t.id = v["turn"].as_i64();
                (s.busy, s.woke, s.at) = (Some(Instant::now()), Some(t.key), unix());
                // A message that was sent just before is only answered after this.
                let i = s.turns.iter().position(|t| t.parts.is_empty() && s.asked.as_ref().is_some_and(|a| a.0 == t.key)).unwrap_or(s.turns.len());
                s.turns.insert(i, t);
            } else {
                let cut = v["stopReason"] == "cancelled";
                let Some(k) = s.woke.take() else { return };
                if let Some(t) = s.turns.iter_mut().find(|t| t.key == k) { if v["error"].is_object() { t.fail = Some(fail(str(&v["error"]["message"]), str(&v["error"]["data"]["class"]))); s.mark = true; } if cut { t.end = Some(End { cut, line: String::new(), took: None }); } }
                over(s, k, cut || v["error"].is_object());
                self.after(&id, cut || v["error"].is_object());
                self.list();
            },
            "_litemiyu/session/jobs" => self.jobs(&id, &v),
            "_litemiyu/session/loop" => { let l = &v["loop"]; s.timer = l.is_object().then(|| Timer { once: l["pace"] == "once", every: l["every"].as_u64(), what: if l["auto"] == true { String::new() } else { str(&l["prompt"]).trim().into() }, next: l["next"].as_i64(), count: l["count"].as_u64().unwrap_or(0) }); }
            "_litemiyu/session/preset" | "_litemiyu/session/preset/state" => preset(s, &v["preset"]),
            "_litemiyu/session/notice" => { let t = str(&v["text"]).to_owned(); if !self.told.contains(&t) { self.news.push(News::Tell(t.clone())); self.told.push(t); } }
            _ => {}
        }
    }
    /// What goes on in the background there.
    fn jobs(&mut self, id: &str, v: &Value) {
        let Some(s) = self.get_mut(id) else { return };
        s.jobs = v["running"]["commands"].as_u64().unwrap_or(0) + v["running"]["agents"].as_u64().unwrap_or(0);
        s.lost_tasks = v["omitted"].as_u64().unwrap_or(0);
        let new: Vec<Job> = v["jobs"].as_array().into_iter().flatten().map(|j| {
            let goes = match str(&j["state"]) { "running" => Goes::Runs, "failed" => Goes::Failed, "stopped" => Goes::Stopped, _ => Goes::Done };
            let agent = j["kind"] == "agent";
            let said = if goes == Goes::Runs { str(&j["status"]) } else { str(&j["label"]).trim_start_matches(['（', '(']).trim_end_matches(['）', ')']) };
            Job { id: str(&j["job"]).into(), agent, fork: j["fork"] == true, took: j["tookMs"].as_u64().unwrap_or(0), title: str(&j["title"]).into(), command: str(&j["command"]).into(), goes, said: said.into(), since: j["startedAt"].as_i64().unwrap_or(0), parent: j["parent"].as_str().map(str::to_owned), session: str(&j["session"]).into(), talks: j["talkable"] == true, works: j["activity"]["working"] == true, tokens: j["activity"]["tokens"].as_u64().unwrap_or_else(|| s.tasks.iter().find(|o| o.id == str(&j["job"])).map_or(0, |o| o.tokens)) }
        }).collect();
        // What it wrote last is still to be read, and what a subagent says changes with what it does.
        s.outs.retain(|k, _| new.iter().any(|n| n.id == *k));
        for n in &new { if s.tasks.iter().any(|o| o.id == n.id && (o.goes != n.goes || o.agent && o.said != n.said)) && let Some(o) = s.outs.get_mut(&n.id) { o.at = o.at.checked_sub(Duration::from_secs(9)).unwrap_or(o.at); o.asked = false; if n.goes != Goes::Runs { s.outs.remove(&n.id); } } }
        // One of them is over, or a subagent goes on with something else.
        let did = new.iter().any(|n| s.tasks.iter().any(|o| o.id == n.id && o.goes == Goes::Runs && (n.goes != Goes::Runs || n.agent && o.said != n.said)));
        // What ends while the model is at work is passed on to it in between, and nothing says when. It's told here as mi tells it later.
        if s.busy.is_some() { for n in new.iter().filter(|n| n.goes != Goes::Runs && n.parent.is_none() && s.tasks.iter().any(|o| o.id == n.id && o.goes == Goes::Runs)) {
            // As mi writes it, in whole seconds.
            let took = || if n.took < 60_000 { format!("{}s", n.took / 1000) } else { crate::say::took(n.took as f32 / 1e3) };
            let line = match (n.agent, n.goes) { (true, Goes::Done) => tr!("子代理完成 · {} · {}", n.title, took()), (true, Goes::Failed) => tr!("子代理出错 · {}", n.title), (true, _) => tr!("子代理已停止 · {}", n.title), (_, Goes::Done) => tr!("后台命令完成 · {} · {}", n.title, took()), (_, Goes::Failed) => tr!("后台命令失败 · {}", n.title), _ => tr!("后台命令已停止 · {}", n.title) };
            s.reports.push((n.id.clone(), line));
        } }
        s.tasks = new;
        s.backs();
        s.report(None, false, false);
        let all: Vec<(String, bool)> = s.tasks.iter().filter(|j| j.agent).map(|j| (j.session.clone(), j.goes == Goes::Runs && j.works)).collect();
        for (of, works) in all { if let Some(a) = self.get_mut(&of).filter(|a| a.agent.is_some()) {
            if works { a.busy.get_or_insert_with(Instant::now); } else if a.busy.take().is_some() && let Some(t) = a.turns.last_mut() { t.settle(); }
        } }
        if did { self.news.push(News::Did(id.into())); }
    }
    /// A turn is over. What was kept is said now, unless it went wrong: then it's to be written again.
    fn after(&mut self, id: &str, bad: bool) {
        self.news.push(News::Ended(id.into()));
        let Some(s) = self.get_mut(id) else { return };
        let hurries = std::mem::take(&mut s.hurries);
        if s.queue.is_empty() || !bad && s.busy.is_some() { return; }
        if hurries {
            let n = Note::all(std::iter::once(std::mem::take(&mut s.draft)).chain(s.queue.drain(..)));
            self.say(id, n);
        } else if bad {
            let all: Vec<Note> = s.queue.drain(..).chain([std::mem::take(&mut s.draft)]).collect();
            s.draft = Note::all(all);
            self.news.push(News::Draft(id.into()));
        } else { let n = s.queue.remove(0); self.say(id, n); }
    }

    fn answer(&mut self, a: About, r: Result<Value, Fault>) {
        match (a, r) {
            (About::Hello, Ok(v)) => {
                (self.ready, self.name) = (true, str(&v["agentInfo"]["name"]).into());
                let can = &v["agentCapabilities"]["_meta"]["litemiyu"];
                self.tells = can["context"].is_u64();
                // That it can use any at all is what it says there, not only those with an address.
                if v["agentCapabilities"]["mcpCapabilities"]["http"] != true { self.servers.clear(); }
                self.says = can["say"].is_u64();
                self.can = can.clone();
                if let (Some(b), Some(s)) = (can["picture"]["maxBytes"].as_u64(), can["picture"]["maxSide"].as_u64()) { self.limit = Limit { bytes: b as usize, side: s as u32 }; }
                if !can.is_object() { self.down = Some(zh!("mi 版本过旧，请更新后使用。").into()); (self.ready, self.old) = (false, true); return; }
                self.list();
                self.ask("_litemiyu/presets/list", json!({}), About::Presets);
                // What was looked at when the one before ended.
                if let Some(n) = self.now.clone() { self.open(&n); }
            }
            (About::Hello, Err(e)) => self.down = Some(e.text),
            (About::List, Ok(v)) => {
                for i in v["sessions"].as_array().into_iter().flatten() {
                    let (id, t, at) = (str(&i["sessionId"]), str(&i["title"]), time(str(&i["updatedAt"])));
                    match self.sessions.iter_mut().find(|s| s.id == id) { Some(s) => { s.at = at; if !t.is_empty() { s.title = t.into(); } } None => self.sessions.push(Session { id: id.into(), title: t.into(), dir: str(&i["cwd"]).into(), at, ..Session::default() }) }
                }
                let all: Vec<&str> = v["sessions"].as_array().into_iter().flatten().map(|i| str(&i["sessionId"])).collect();
                let now = self.now.clone();
                // Deleted elsewhere. One that's open here is still there.
                self.sessions.retain(|s| s.stage != Stage::Shut || now.as_deref() == Some(&s.id) || all.contains(&s.id.as_str()));
                self.sessions.sort_by_key(|s| std::cmp::Reverse(s.at));
                self.listed = true;
                let any = !all.is_empty();
                self.news.push(News::Listed(any));
            }
            (About::List, Err(e)) => { self.listed = true; self.news.push(News::Tell(e.text)); }
            (About::New(dir, p), Ok(v)) => {
                let id = str(&v["sessionId"]).to_owned();
                // Another one is wanted by now.
                if self.coming.as_ref().is_none_or(|c| (&c.0, &c.1) != (&dir, &p)) { return self.ask("session/close", json!({"sessionId": id}), About::Nothing); }
                self.coming = None;
                let mut s = Session { id: id.clone(), dir, stage: Stage::Open, at: unix(), fresh: true, ..Session::default() };
                options(&mut s, &v["configOptions"]);
                // mi begins one all the same, and nothing can be said in it.
                self.unset = s.model.now.is_empty() && !s.model.all.is_empty();
                self.bare = self.unset && s.model.all.iter().all(|m| m.0.is_empty());
                preset(&mut s, &own(&v)["preset"]);
                self.sessions.insert(0, s);
                self.fresh = Some(id.clone());
                self.news.push(News::Opened(id));
                if self.unset { self.look_why(); }
            }
            (About::Faults, r) => {
                let v = r.unwrap_or_default();
                self.broken = v["broken"].as_str().map(Into::into);
                self.ignored = v["ignored"].as_array().into_iter().flatten().filter_map(Value::as_str).map(Into::into).collect();
                (self.looks, self.knows) = (false, true);
            }
            (About::New(dir, p), Err(e)) => { if self.coming.as_ref().is_none_or(|c| (&c.0, &c.1) != (&dir, &p)) { return; } self.coming = None; self.news.push(News::Unbegun); if e.code == -32603 && !e.data.is_object() || e.data["class"] == "no_model" { self.bare = true; self.look_why(); } else { self.news.push(News::Tell(e.text)); } }
            (About::Load(id), Ok(v)) => {
                let Some(s) = self.get_mut(&id) else { return };
                options(s, &v["configOptions"]);
                preset(s, &own(&v)["preset"]);
                let h = &own(&v)["history"];
                (s.before, s.more) = (h["before"].as_str().map(str::to_owned), h["more"] == true);
                tidy(&mut s.turns);
                s.stage = Stage::Open;
                self.news.push(News::Opened(id.clone()));
                self.ask("_litemiyu/session/jobs/list", json!({"sessionId": id}), About::Jobs(id.clone()));
                if self.next.as_deref() == Some(&id) {} else if self.now.as_deref() != Some(&id) { self.leave(&id); } else if let Some(s) = self.get_mut(&id) && !s.queue.is_empty() { let n = s.queue.remove(0); self.say(&id, n); }
            }
            (About::Load(id), Err(e)) => {
                if e.code == -32002 { self.sessions.retain(|s| s.id != id); let shown = self.now.as_ref() == Some(&id); self.news.extend([News::Tell(tr("会话不存在").into()), News::Lost(id, shown)]); return; }
                let Some(s) = self.get_mut(&id) else { return };
                // It has no other sign than its words.
                s.stage = if e.code == -32603 && !e.data.is_object() && (e.text.contains("其他窗口") || e.text.contains("another window")) { Stage::Locked } else { Stage::Bad(e.text) };
            }
            (About::More(id), r) => {
                let Some(s) = self.get_mut(&id) else { return };
                s.loads = false;
                match r {
                    Ok(v) => {
                        let mut t = vec![];
                        for u in v["updates"].as_array().into_iter().flatten() { talk::take(&mut t, u, false); }
                        if let Some(l) = t.last_mut() { l.settle(); }
                        tidy(&mut t);
                        (s.before, s.more) = (v["before"].as_str().map(str::to_owned), v["more"] == true);
                        // Nothing can be seen of some, and then the ones before them are wanted.
                        let none = t.is_empty() && s.more;
                        t.append(&mut s.turns);
                        s.turns = t;
                        if none { self.earlier(&id); }
                    }
                    // What was packed or taken back has changed it all.
                    Err(e) if e.data["reason"] == "stale_cursor" && s.busy.is_none() => self.reload(&id),
                    Err(_) => s.more = false,
                }
            }
            (About::Say(id, key), r) => {
                let Some(s) = self.get_mut(&id) else { return };
                let i = s.turns.iter().position(|t| t.key == key);
                let mut bad = false;
                let note = s.asked.take_if(|a| a.0 == key);
                // It began something by itself in just that moment.
                if let (Err(e), Some(i), Some(_)) = (&r, i, s.woke) && e.data["reason"] == "busy" && let Some((_, n)) = note { s.turns.remove(i); return s.queue.insert(0, n); }
                let (cut, turn) = match &r { Ok(v) => (v["stopReason"] == "cancelled", own(v)["turn"].as_i64()), Err(e) => (false, own(&e.data)["turn"].as_i64()) };
                if let Some(t) = i.map(|i| &mut s.turns[i]) {
                    t.id = turn.or(t.id);
                    if cut { t.end = Some(End { cut, line: String::new(), took: None }); }
                    if let Ok(v) = &r && v["stopReason"] == "max_turn_requests" { t.parts.push(Part::Note { how: talk::Tell::Warn, text: zh!("请求模型次数已达上限，可继续").into(), id: String::new() }); }
                    if let Err(e) = &r { t.fail = Some(fail(&e.text, str(&e.data["class"]))); (bad, s.mark) = (true, true); if t.id.is_none() { s.lost = note; } }
                }
                over(s, key, cut);
                // A command that nothing is to be seen of leaves no empty place.
                if let Some(i) = i && r.is_ok() && s.turns[i].from == From::Nobody && s.turns[i].parts.is_empty() { s.turns.remove(i); }
                self.after(&id, cut || bad);
                self.list();
            }
            (About::Hand(id, key), Ok(v)) => if let Some(h) = self.get_mut(&id).and_then(|s| s.handed.iter_mut().find(|h| h.key == key)) { (h.id, h.waits) = (v["message"].as_str().map(Into::into), v["state"] == "waiting"); },
            (About::Hand(id, key), Err(e)) => {
                let Some(s) = self.get_mut(&id) else { return };
                let Some(i) = s.handed.iter().position(|h| h.key == key) else { return };
                let n = s.handed.remove(i).note;
                match str(&e.data["reason"]) {
                    // It has just ended: then it's said the usual way, now or as soon as we know of that.
                    "idle" | "command" => if s.busy.is_some() { s.queue.push(n); } else { self.say(&id, n); },
                    _ => { s.draft = Note::all([n, std::mem::take(&mut s.draft)]); self.news.push(News::Draft(id)); self.news.push(News::Tell(e.text)); }
                }
            }
            (About::Back(id, key), Ok(_)) => if let Some(s) = self.get_mut(&id) && let Some(i) = s.handed.iter().position(|h| h.key == key) {
                let n = s.handed.remove(i).note;
                s.draft = Note::all([n, std::mem::take(&mut s.draft)]);
                self.news.push(News::Draft(id));
            },
            // It went out just before. That's told of by itself.
            (About::Back(id, key), Err(_)) => if let Some(h) = self.get_mut(&id).and_then(|s| s.handed.iter_mut().find(|h| h.key == key)) { h.back = false; },
            (About::Set(id, ..), Ok(v)) => if let Some(s) = self.get_mut(&id) { options(s, &v["configOptions"]); },
            (About::Undo(id), Ok(v)) => {
                let Some(s) = self.get_mut(&id) else { return };
                let gone: Vec<i64> = v["turns"].as_array().into_iter().flatten().filter_map(Value::as_i64).collect();
                let first = s.turns.iter().position(|t| t.id.is_some_and(|i| gone.contains(&i)));
                if let Some(i) = first { s.turns.truncate(i); }
                let p = v["prompt"].as_array().cloned().unwrap_or_default();
                let n = Note { text: p.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"), files: p.iter().filter_map(back).collect() };
                s.mark = false;
                if let Some((key, a)) = s.again.take() {
                    // What was sent along with it and is still wanted goes out as it came back.
                    let n = if let Again::With(mut w) = a { w.files = w.files.into_iter().filter_map(|f| match f.block["kept"].as_u64() { Some(i) => n.files.get(i as usize).cloned(), None => Some(f) }).collect(); w } else { n };
                    s.busy = None;
                    // It was told to stop before it had begun, or there's nothing left of it.
                    if std::mem::take(&mut s.stops) || n.is_empty() { s.turns.retain(|t| t.key != key); if !n.is_empty() { s.draft = n; self.news.push(News::Draft(id.clone())); } if !self.get(&id).is_some_and(|s| s.queue.is_empty()) { self.after(&id, true); } return; }
                    return self.put(&id, n, Some(key));
                }
                let old = std::mem::take(&mut s.draft);
                s.draft = Note { text: [n.text.as_str(), old.text.as_str()].into_iter().filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n"), files: n.files.into_iter().chain(old.files).collect() };
                // Cursors from before mean nothing now.
                if s.more { self.reload(&id); }
                self.news.push(News::Draft(id));
            }
            (About::Undo(id), Err(e)) => {
                if let Some(s) = self.get_mut(&id) && let Some((_, a)) = s.again.take() {
                    (s.busy, s.stops) = (None, false);
                    if let Again::With(mut n) = a { n.files.retain(|f| f.block["kept"].is_null()); s.draft = n; self.news.push(News::Draft(id.clone())); }
                    // It was made to look as if it had worked.
                    self.reload(&id);
                }
                self.news.push(News::Tell(e.text));
            }
            (About::Rename(id, typed), Ok(v)) => {
                if let Some(t) = typed { let said = if to_none(&t) { tr("已清除标题").to_owned() } else { tr!("已改名：{}", str(&v["title"])) }; self.news.push(News::Ran { id: id.clone(), typed: t, said: Ok(said) }); }
                self.called(&id, str(&v["title"]));
            }
            (About::Called(id), r) => {
                // It may have got another title meanwhile.
                let Some(s) = self.get_mut(&id).filter(|s| s.unnamed) else { return };
                s.unnamed = false;
                // Nobody knows then, and what it was called is better than nothing.
                let Ok(v) = r else { return };
                s.title = v["sessions"].as_array().into_iter().flatten().find(|i| i["sessionId"] == *id).map_or("", |i| str(&i["title"])).into();
            }
            (About::Rename(id, Some(typed)), Err(e)) => self.news.push(News::Ran { id, typed, said: Err(unnamed(&e)) }),
            (About::Typed(id, typed), r) => self.news.push(News::Ran { id, typed, said: r.map(|v| str(&v["said"]).to_owned()).map_err(|e| e.text) }),
            // Those of its subagents go with it.
            (About::Delete(id), Ok(_)) => for id in self.sessions.iter().filter(|s| s.agent.as_ref().is_some_and(|a| a.0 == id)).map(|s| s.id.clone()).chain([id.clone()]).collect::<Vec<_>>() { self.sessions.retain(|s| s.id != id); let shown = self.now.as_ref() == Some(&id); if shown { self.now = None; } self.news.push(News::Gone(id, shown)); },
            (About::Delete(id), Err(e)) => { if let Some(s) = self.get_mut(&id) && s.stage == Stage::Open { s.stage = Stage::Shut; } self.news.push(News::Tell(e.text)); if self.now.as_ref() == Some(&id) { self.open(&id); } }
            (About::Presets, Ok(v)) => { self.presets = v["presets"].as_array().into_iter().flatten().map(|p| Preset { id: str(&p["id"]).into(), name: str(&p["name"]).into() }).collect(); self.usual = str(&v["default"]).into(); }
            (About::Preset(id, p), Ok(v)) => {
                if v["ask"].is_object() { self.news.push(News::Costs { session: id, preset: p, text: str(&v["ask"]["text"]).into() }); return; }
                if let Some(s) = self.get_mut(&id) { preset(s, &v["preset"]); }
                if let Some(t) = v["said"].as_str() { self.news.push(News::Tell(t.into())); }
            }
            (About::Rename(..), Err(e)) if e.code == -32002 => {}
            (About::Config(n), r) => self.news.push(News::Config(n, r)),
            (About::Stopped, Ok(v)) => {
                let n = |k: &str| v[k].as_u64().unwrap_or(0);
                let all: Vec<String> = [(v["turn"] == true).then(|| tr("这次回答").into()), (n("commands") > 0).then(|| tr!("{} 个后台命令", n("commands"))), (n("agents") > 0).then(|| tr!("{} 个子代理", n("agents"))), (v["loop"] == true).then(|| tr_as("循环", "stop").into())].into_iter().flatten().collect();
                self.news.push(News::Tell(if all.is_empty() { tr("没有运行中的任务").into() } else { tr!("已停止 {}", all.join(tr("、"))) }));
            }
            (About::Spoken(id), Ok(v)) => { let all = v["items"].as_array().into_iter().flatten().map(|i| (i["turn"].as_i64().unwrap_or(0), i["at"].as_i64().unwrap_or(0) / 1000, { let t = str(&i["text"]).trim(); if t.is_empty() { tr("[图片]").into() } else { t.to_owned() } })).collect(); self.news.push(News::Spoken(id, all)); }
            (About::Stopped | About::Spoken(_), Err(e)) => self.news.push(News::Tell(e.text)),
            (About::Says, r) => { let t = match r { Ok(v) => str(&v["said"]).to_owned(), Err(e) => e.text }; if !t.is_empty() { self.news.push(News::Tell(t)); } }
            (About::Set(id, what, was), Err(e)) => { if let Some(s) = self.get_mut(&id) { (if what == "model" { &mut s.model } else { &mut s.effort }).now = was; } self.news.push(News::Tell(e.text)); }
            (About::Rename(..), Err(e)) => self.news.push(News::Tell(unnamed(&e))),
            (About::Preset(..) | About::Aid, Err(e)) => self.news.push(News::Tell(e.text)),
            (About::Jobs(id), Ok(v)) => self.jobs(&id, &v),
            (About::Window(id, typed), Ok(v)) => {
                let Some(s) = self.get_mut(&id) else { return };
                let (was, u) = (s.usage.size, &mut s.usage);
                window(u, &v);
                let mut all = vec![if u.size == 0 { tr("上下文窗口未知").to_owned() } else { tr!("上下文窗口 {}", crate::say::window(u.set, u.usual).unwrap_or_else(|| crate::say::count(u.size))) }];
                all.extend(crate::say::smaller(u.set, u.size));
                // It has no line to tell where nothing is packed by itself, or where it didn't know how much fits.
                if u.set.is_some() && u.line.or((was == 0).then_some(100)).is_some_and(|l| u.used * 100 > u.size * l) { all.push(tr("已达到自动压缩线，下次请求前自动压缩").into()); }
                self.news.push(News::Ran { id, typed, said: Ok(all.join("\n")) });
            }
            (About::Window(id, typed), Err(e)) => self.news.push(News::Ran { id, typed, said: Err(crate::say::range(&e.text).unwrap_or(e.text)) }),
            (About::Context(id), r) => self.news.push(News::Context(id, r.ok())),
            (About::Output(id, job), r) => if let Some(o) = self.get_mut(&id).and_then(|s| s.outs.get_mut(&job)) {
                o.asked = false;
                match r { Ok(v) => (o.text, o.cut, o.note) = (str(&v["text"]).into(), v["truncated"] == true, str(&v["note"]).into()), Err(e) => o.note = e.text }
            },
            (About::View(id), Ok(_)) => if let Some(s) = self.get_mut(&id) {
                s.stage = Stage::Open;
                if s.busy.is_none() && let Some(t) = s.turns.last_mut() { t.settle(); }
                self.news.push(News::Opened(id));
            },
            (About::View(id), Err(e)) => if let Some(s) = self.get_mut(&id) { s.stage = Stage::Bad(e.text); },
            (About::Jobs(_) | About::Presets | About::Nothing | About::Aid, _) => {}
        }
    }
    /// Has what's there sent again. It isn't closed for that, as that would end what goes on in the background.
    pub fn reload(&mut self, id: &str) {
        if let Some(s) = self.get_mut(id) { s.stage = Stage::Shut; }
        if self.now.as_deref() == Some(id) { self.open(id); }
    }
}
/// Why it has no other title, said so that one knows what that's about.
fn unnamed(e: &Fault) -> String { tr!("重命名失败：{}", e.text) }
/// This turn is over, and something else may go on.
fn over(s: &mut Session, key: u32, cut: bool) {
    s.stops = false;
    s.report(Some(key), true, true);
    (s.busy, s.retry, s.ended) = ((s.woke.is_some() || s.asked.is_some()).then(Instant::now), None, Some(key));
    if let Some(t) = s.turns.iter_mut().find(|t| t.key == key) { t.settle(); if cut && t.end.is_none() && t.fail.is_none() { t.end = Some(End { cut: true, line: String::new(), took: None }); } }
}
/// As it's sent. The words come first, as the session is named after what comes first.
fn blocks(n: &Note) -> Vec<Value> { let t = n.text.trim(); (!t.is_empty()).then(|| json!({"type": "text", "text": t})).into_iter().chain(n.files.iter().map(|f| f.block.clone())).collect() }
/// Those that nothing can be seen of are left out.
fn tidy(v: &mut Vec<Turn>) { v.retain(|t| t.from != From::Nobody || !t.parts.is_empty() || t.fail.is_some()); }
fn options(s: &mut Session, v: &Value) {
    for o in v.as_array().into_iter().flatten() {
        let list = o["options"].as_array().into_iter().flatten().flat_map(|o| if o["options"].is_array() { o["options"].as_array().unwrap().iter().collect() } else { vec![o] });
        let c = Choice { now: str(&o["currentValue"]).into(), all: list.map(|o| (str(&o["value"]).into(), str(&o["name"]).into(), str(&o["description"]).into())).collect() };
        match str(&o["id"]) { "model" => s.model = c, "effort" => s.effort = c, _ => {} }
    }
    // A model that has only one way to think doesn't offer any.
    if v.is_array() && !v.as_array().unwrap().iter().any(|o| o["id"] == "effort") { s.effort = Choice::default(); }
}
fn preset(s: &mut Session, v: &Value) { if v.is_object() { s.preset = (str(&v["id"]).into(), str(&v["name"]).into()); } }
fn usage(s: &mut Session, u: &Value) {
    let v = &own(u)["session"];
    if !v.is_object() { if let Some(n) = u["used"].as_u64() { (s.usage.used, s.usage.size) = (n, u["size"].as_u64().unwrap_or(0)); } return; }
    let (c, n) = (&v["context"], |k: &str| v[k].as_u64().unwrap_or(0));
    // Nothing is left for a moment when the first message is sent once more. The numbers don't go away for that.
    let used = c["used"].as_u64().or(u["used"].as_u64()).unwrap_or(0);
    let used = if used == 0 && s.busy.is_some() { s.usage.used } else { used };
    s.usage = Use { used, line: c["compactionLine"].as_u64(), parts: v["parts"].as_array().into_iter().flatten().filter_map(Value::as_str).map(Into::into).collect(), cost: str(&v["cost"]).into(), total: n("total"), input: n("input"), output: n("output"), cached: n("cacheRead"), folds: n("compactions"), bad: matches!(str(&c["state"]), "failed" | "over"), ..Use::default() };
    window(&mut s.usage, c);
}
/// How large the window is, as mi tells it wherever it does.
/// `/rename -` takes the title away.
fn to_none(typed: &str) -> bool { typed.split_once(char::is_whitespace).is_some_and(|t| t.1.trim() == "-") }
fn window(u: &mut Use, v: &Value) { (u.size, u.set, u.usual, u.tells) = (v["window"].as_u64().unwrap_or(0), v["set"].as_u64(), v["default"].as_u64(), v.get("set").is_some()); }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nothing_can_be_asked_while_the_program_is_looked_for() {
        let mut d = desk();
        d.awaits();
        assert!(d.is_off() && d.down.is_none() && !d.ready && !d.died);
        d.lacks("未找到程序 mi".into());
        assert!(d.is_off() && d.down.as_deref() == Some("未找到程序 mi"));
        d.awaits();
        d.start("/none/mi", None, 1, || {});
        assert_eq!((d.is_off(), d.down.as_deref()), (true, Some("未找到程序 /none/mi")));
        // What it can do goes by what it says of that, whatever it's called.
        for name in ["litemiyu", "mi-agent", "x"] { let mut d = Desk::default(); d.answer(About::Hello, Ok(json!({"agentInfo": {"name": name}, "agentCapabilities": {"_meta": {"litemiyu": {"say": 1}}}}))); assert_eq!((d.ready, d.says, &*d.name), (true, true, name)); }
    }
    fn desk() -> Desk {
        let mut d = Desk::default();
        d.answer(About::Hello, Ok(json!({"agentCapabilities": {"_meta": {"litemiyu": {"picture": {"maxBytes": 9, "maxSide": 8}}}}})));
        d.answer(About::List, Ok(json!({"sessions": [{"sessionId": "a", "cwd": "/x", "title": "一", "updatedAt": "2026-12-29T06:36:14.889Z"}, {"sessionId": "b", "cwd": "/y", "title": "二", "updatedAt": "2026-12-30T06:36:14.889Z"}]})));
        d.news.clear();
        d
    }
    fn update(d: &mut Desk, id: &str, u: Value) { d.told("session/update", json!({"sessionId": id, "update": u})); }
    fn says(d: &mut Desk, id: &str, t: &str) { update(d, id, json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": t}})); }
    fn note(t: &str) -> Note { Note { text: t.into(), files: vec![] } }
    fn begun() -> Desk { let mut d = desk(); d.begin("/x", ""); d.answer(About::New("/x".into(), String::new()), Ok(json!({"sessionId": "n", "configOptions": [{"id": "model", "currentValue": "p/m", "options": [{"value": "p/m", "name": "m", "description": "p"}]}], "_meta": {"litemiyu": {"preset": {"id": "full", "name": "全部功能"}}}}))); d.now = Some("n".into()); d.news.clear(); d }

    #[test]
    fn times_are_read() {
        assert_eq!([time("1970-01-01T00:00:00Z"), time("2026-12-29T06:36:14.889Z"), time("2024-02-29T00:00:01Z"), time(""), time("x")], [0, 1_798_526_174, 1_709_164_801, 0, 0]);
    }
    #[test]
    fn a_new_session_is_one_once_something_is_said() {
        let mut d = begun();
        assert_eq!((d.listed().count(), d.sessions.len(), d.fresh.as_deref(), d.limit.side), (2, 3, Some("n"), 8));
        assert_eq!((d.current().unwrap().model.now.as_str(), d.current().unwrap().preset.1.as_str()), ("p/m", "全部功能"));
        // The same place again is the same one.
        d.begin("/x", "full");
        assert!(d.coming.is_none());
        d.say("n", note("  你好\n第二行"));
        assert_eq!((d.listed().count(), d.fresh.as_ref(), d.get("n").unwrap().title.as_str()), (3, None, "你好"));
        assert!(d.get("n").unwrap().busy.is_some());
        // Another one goes when somewhere else is wanted.
        d.begin("/y", "");
        assert_eq!(d.coming, Some(("/y".into(), String::new())));
    }
    #[test]
    fn only_what_is_said_at_once_is_told_of() {
        let mut d = begun();
        // Its turn, by which the field's text is known on its way there.
        let key = d.say("n", note("一"));
        assert_eq!(key, d.get("n").unwrap().turns.last().map(|t| t.key));
        // This waits until that's done, a command is no turn of somebody's, and there's no such session.
        assert_eq!([d.say("n", note("二")), d.say("nobody", note("三"))], [None; 2]);
        d.get_mut("n").unwrap().queue.clear();
        d.answer(About::Say("n".into(), key.unwrap()), Ok(json!({"stopReason": "end_turn"})));
        assert!(d.get("n").unwrap().busy.is_none() && d.say("n", note("四")) > key);
    }
    #[test]
    fn what_waits_can_be_said_at_once() {
        let mut d = begun();
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        d.say("n", note("二"));
        // Nothing runs that it would have to wait for.
        assert!(!d.hurry("n", note("三")));
        d.get_mut("n").unwrap().turns[0].parts.push(Part::Steps { v: vec![crate::talk::Step { id: "x".into(), kind: crate::talk::Kind::Command, title: "x".into(), told: true, about: "a.rs".into(), command: "ls -l\nls".into(), text: "one\ntwo".into(), pics: vec![], state: crate::talk::State::Runs, since: None, took: Some(1.2), open: false, job: String::new(), back: false }], open: None, span: (1.0, 0.0) });
        assert!(d.hurry("n", note("三")));
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "cancelled"})));
        let s = d.get("n").unwrap();
        assert!(s.queue.is_empty() && s.draft.is_empty() && s.busy.is_some());
        assert_eq!(s.turns.last().unwrap().from, From::User { text: "二\n三".into(), files: vec![] });
    }
    #[test]
    fn what_is_said_meanwhile_is_put_in() {
        let mut d = begun();
        d.says = true;
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        says(&mut d, "n", "好");
        for t in ["二", "三", "四"] { d.say("n", note(t)); }
        let k: Vec<u32> = d.get("n").unwrap().handed.iter().map(|h| h.key).collect();
        for (i, k) in k.iter().enumerate() { d.answer(About::Hand("n".into(), *k), Ok(json!({"message": format!("m{i}"), "state": "waiting"}))); }
        assert_eq!((d.get("n").unwrap().waits().count(), d.unsay("n", 1)), (3, None));
        d.answer(About::Back("n".into(), k[1]), Ok(json!({})));
        assert_eq!((d.get("n").unwrap().draft.text.as_str(), d.get("n").unwrap().waits().count()), ("三", 2));
        d.told("_litemiyu/session/said", json!({"sessionId": "n", "messages": ["m0", "m2"], "state": "delivered", "turn": 4}));
        says(&mut d, "n", "接着");
        let s = d.get("n").unwrap();
        assert_eq!((s.turns.len(), s.waits().count()), (1, 0));
        assert!(matches!(&s.turns[0].parts[..], [Part::Say(a), Part::User(b, _), Part::Say(c)] if a == "好" && b == "二\n四" && c == "接着"));
        // What wasn't sent comes back before the turn is over.
        d.get_mut("n").unwrap().draft = Note::default();
        d.say("n", note("五"));
        let k = d.get("n").unwrap().handed[0].key;
        d.answer(About::Hand("n".into(), k), Ok(json!({"message": "m5", "state": "waiting"})));
        d.told("_litemiyu/session/said", json!({"sessionId": "n", "messages": ["m5"], "state": "returned"}));
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "cancelled"})));
        assert_eq!((d.get("n").unwrap().draft.text.as_str(), d.get("n").unwrap().busy), ("五", None));
        // It came too late, and is said as always.
        d.say("n", note("六"));
        d.say("n", note("七"));
        let (key, k) = (d.get("n").unwrap().turns[1].key, d.get("n").unwrap().handed[0].key);
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn"})));
        d.answer(About::Hand("n".into(), k), Err(Fault { code: -32600, text: "x".into(), data: json!({"reason": "idle"}) }));
        assert_eq!(d.get("n").unwrap().turns[2].from, From::User { text: "七".into(), files: vec![] });
        // It has begun a turn of its own.
        let key = d.get("n").unwrap().turns[2].key;
        d.say("n", note("八"));
        let k = d.get("n").unwrap().handed[0].key;
        d.answer(About::Hand("n".into(), k), Ok(json!({"message": "m8", "state": "sent"})));
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "cancelled"})));
        assert_eq!(d.get("n").unwrap().handed.len(), 1);
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "started", "turn": 9, "causes": [{"kind": "user", "job": "", "title": "", "line": ""}]}));
        d.told("_litemiyu/session/said", json!({"sessionId": "n", "messages": ["m8"], "state": "delivered", "turn": 9}));
        assert_eq!((&d.get("n").unwrap().turns[3].from, d.get("n").unwrap().turns[3].id), (&From::User { text: "八".into(), files: vec![] }, Some(9)));
    }
    #[test]
    fn what_is_said_meanwhile_waits() {
        let mut d = begun();
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        d.say("n", note("二"));
        d.say("n", note("三"));
        says(&mut d, "n", "好");
        assert_eq!((d.get("n").unwrap().queue.len(), d.get("n").unwrap().turns.len()), (2, 1));
        assert_eq!(d.unsay("n", 5), None);
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn", "_meta": {"litemiyu": {"turn": 4}}})));
        let s = d.get("n").unwrap();
        assert_eq!((s.queue.len(), s.turns.len(), s.turns[0].id, s.turns[0].said().as_str(), s.busy.is_some()), (1, 2, Some(4), "好", true));
        // Stopped: what waited is to be written again.
        let key = s.turns[1].key;
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "cancelled"})));
        let s = d.get("n").unwrap();
        assert!(s.queue.is_empty() && s.busy.is_none() && s.draft.text == "三" && s.turns[1].end.as_ref().unwrap().cut);
        assert_eq!(d.news, [News::Ended("n".into()), News::Ended("n".into()), News::Draft("n".into())]);
    }
    #[test]
    fn failed_ones_can_be_sent_again() {
        let mut d = begun();
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        d.told("_litemiyu/session/retry", json!({"sessionId": "n", "state": "waiting", "attempt": 2, "limit": 16, "waitMs": 5000, "line": "重试 2/16：HTTP 503"}));
        assert_eq!(d.get("n").unwrap().retry.as_deref(), Some("重试 2/16：HTTP 503"));
        d.answer(About::Say("n".into(), key), Err(Fault { code: -32603, text: "密钥无效：HTTP 401".into(), data: json!({"class": "auth", "_meta": {"litemiyu": {"turn": 1}}}) }));
        let s = d.get("n").unwrap();
        assert!(s.mark && s.retry.is_none() && s.turns[0].fail.as_ref().unwrap().title == "密钥无效");
        d.again("n", key);
        d.answer(About::Undo("n".into()), Ok(json!({"turns": [1], "prompt": [{"type": "text", "text": "一"}]})));
        let s = d.get("n").unwrap();
        assert_eq!((s.turns.len(), s.busy.is_some(), s.draft.is_empty(), s.turns[0].fail.is_none()), (1, true, true, true));
        // One mi never kept.
        let key = s.turns[0].key;
        d.answer(About::Say("n".into(), key), Err(Fault { code: -32603, text: "未设置模型".into(), data: json!({"class": "no_model"}) }));
        d.again("n", key);
        assert_eq!((d.get("n").unwrap().turns.len(), d.get("n").unwrap().busy.is_some()), (1, true));
    }
    #[test]
    fn messages_are_written_anew() {
        let mut d = begun();
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn", "_meta": {"litemiyu": {"turn": 1}}})));
        let file = |i| Added { file: crate::talk::File { name: "a".into(), picture: true, src: None }, block: kept(i) };
        let new = Added { file: crate::talk::File { name: "b".into(), picture: false, src: Some("/b".into()) }, block: json!({"type": "resource_link", "name": "b", "uri": "file:///b"}) };
        let back = json!({"turns": [1], "prompt": [{"type": "text", "text": "一"}, {"type": "resource_link", "name": "x", "uri": "file:///x"}, {"type": "resource_link", "name": "y", "uri": "file:///y"}]});
        d.edit("n", 1, Note { text: "二".into(), files: vec![file(1), new.clone()] });
        d.answer(About::Undo("n".into()), Ok(back));
        // The first file wasn't wanted any more.
        let s = d.get("n").unwrap();
        assert_eq!((s.turns.len(), s.busy.is_some(), s.draft.is_empty(), s.turns[0].from.clone()), (1, true, true, From::User { text: "二".into(), files: vec![crate::talk::File { name: "y".into(), picture: false, src: Some("/y".into()) }, new.file.clone()] }));
        let key = s.turns[0].key;
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn", "_meta": {"litemiyu": {"turn": 2}}})));
        // It can't be taken back: what was written isn't lost.
        d.edit("n", 2, Note { text: "三".into(), files: vec![file(0), new.clone()] });
        d.answer(About::Undo("n".into()), Err(Fault { code: -32600, text: "忙".into(), data: json!({"reason": "busy"}) }));
        // What came after it is still there too, so all of it is read once more.
        let s = d.get("n").unwrap();
        assert_eq!((s.turns.len(), s.stage.clone(), s.draft.clone()), (0, Stage::Opens, Note { text: "三".into(), files: vec![new] }));
    }
    #[test]
    fn what_is_done_later_is_known() {
        let mut d = begun();
        d.told("_litemiyu/session/loop", json!({"sessionId": "n", "loop": {"id": "t1", "pace": "once", "prompt": "再看一次", "auto": false, "next": 1_798_526_467_869i64, "count": 0}}));
        assert_eq!(d.get("n").unwrap().timer, Some(Timer { once: true, every: None, what: "再看一次".into(), next: Some(1_798_526_467_869), count: 0 }));
        assert_eq!(d.busy(), 1);
        d.told("_litemiyu/session/loop", json!({"sessionId": "n", "loop": {"id": "t2", "pace": "fixed", "every": 300, "prompt": "x", "auto": true, "count": 2}}));
        assert_eq!(d.get("n").unwrap().timer.as_ref().map(|t| (t.once, t.every, t.what.is_empty(), t.next)), Some((false, Some(300), true, None)));
        d.told("_litemiyu/session/loop", json!({"sessionId": "n", "loop": null}));
        assert_eq!(d.busy(), 0);
    }
    #[test]
    fn sessions_open_and_close() {
        let mut d = desk();
        assert_eq!(d.listed().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["b", "a"]);
        d.open("a");
        update(&mut d, "a", json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "问"}, "_meta": {"litemiyu": {"turn": 9}}}));
        says(&mut d, "a", "答");
        d.answer(About::Load("a".into()), Ok(json!({"configOptions": [], "_meta": {"litemiyu": {"history": {"before": "0.t9", "more": true}}}})));
        assert_eq!((d.get("a").unwrap().turns.len(), d.get("a").unwrap().stage.clone(), d.get("a").unwrap().more), (1, Stage::Open, true));
        d.earlier("a");
        d.answer(About::More("a".into()), Ok(json!({"updates": [{"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "先问"}, "_meta": {"litemiyu": {"turn": 2}}}], "before": "0.t2", "more": false})));
        assert_eq!(d.get("a").unwrap().turns.iter().map(|t| t.id).collect::<Vec<_>>(), [Some(2), Some(9)]);
        // Another one is looked at: this one closes, unless something goes on in it.
        d.open("b");
        assert_eq!((d.get("a").unwrap().stage.clone(), d.get("a").unwrap().turns.len()), (Stage::Shut, 0));
        d.answer(About::Load("b".into()), Err(Fault { code: -32603, text: "会话已在其他窗口打开".into(), data: Value::Null }));
        assert_eq!(d.get("b").unwrap().stage, Stage::Locked);
        d.open("a");
        d.answer(About::Load("a".into()), Err(Fault { code: -32002, text: "会话不存在".into(), data: Value::Null }));
        assert!(d.get("a").is_none() && d.news.contains(&News::Lost("a".into(), true)) && !d.news.iter().any(|n| matches!(n, News::Gone(..))));
    }
    #[test]
    fn what_comes_of_a_command_is_where_it_was_given() {
        let mut d = begun();
        update(&mut d, "n", json!({"sessionUpdate": "available_commands_update", "availableCommands": [{"name": "compact", "description": ""}]}));
        d.say("n", note("一"));
        let key = d.get("n").unwrap().turns[0].key;
        update(&mut d, "n", json!({"sessionUpdate": "agent_message_chunk", "content": {"text": "好"}, "_meta": {"litemiyu": {"turn": 5}}}));
        d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn", "_meta": {"litemiyu": {"turn": 5}}})));
        let end = |d: &mut Desk| { let key = d.get("n").unwrap().turns.last().unwrap().key; d.answer(About::Say("n".into(), key), Ok(json!({"stopReason": "end_turn"}))); };
        let word = |r: &str, t: &str| json!({"sessionUpdate": "agent_message_chunk", "content": {"text": t}, "_meta": {"litemiyu": {"turn": 5, "notice": {"command": "compact", "result": r}}}});
        // Nothing was done. That's said for a moment, and leaves neither words nor an empty place.
        d.news.clear();
        d.say("n", note("/compact"));
        update(&mut d, "n", word("nothing_to_compact", "没有可压缩的内容"));
        end(&mut d);
        assert!(d.news.contains(&News::Tell("没有可压缩的内容".into())));
        assert_eq!((d.get("n").unwrap().turns.len(), d.get("n").unwrap().turns[0].parts.len(), d.get("n").unwrap().busy.is_some()), (1, 1, false));
        // It takes a while, and has another number in the end than at first.
        d.say("n", note("/compact"));
        let pack = |s: &str, turn: i64| json!({"sessionUpdate": "compaction_update", "compactionId": "c1", "status": s, "_meta": {"litemiyu": {"turn": turn, "before": 91000, "after": 40800}}});
        update(&mut d, "n", pack("in_progress", 5));
        assert_eq!((d.get("n").unwrap().turns.len(), d.get("n").unwrap().turns[0].parts.len(), d.get("n").unwrap().turns[1].parts.len()), (2, 1, 1));
        update(&mut d, "n", pack("completed", 9));
        update(&mut d, "n", word("compacted", "上下文已压缩：91k → 40.8k token"));
        end(&mut d);
        let s = d.get("n").unwrap();
        assert_eq!((s.turns.len(), s.turns[0].parts.len()), (2, 1));
        assert!(matches!(&s.turns[1].parts[..], [Part::Note { how: talk::Tell::Packed, text, .. }] if text == "上下文已压缩：91k → 40.8k token"), "{:?}", s.turns[1].parts);
    }
    #[test]
    fn a_message_waits_for_what_began_by_itself() {
        let mut d = begun();
        let answer = |t: i64| Ok(json!({"stopReason": "end_turn", "_meta": {"litemiyu": {"turn": t}}}));
        let took = |t: &str| json!({"sessionUpdate": "usage_update", "used": 1, "size": 2, "_meta": {"litemiyu": {"session": {"total": 1}, "turn": {"parts": [t, "1.0s"]}}}});
        d.say("n", note("一"));
        d.say("n", note("二"));
        let one = d.get("n").unwrap().turns[0].key;
        d.answer(About::Say("n".into(), one), answer(1));
        let two = d.get("n").unwrap().turns[1].key;
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "started", "turn": 2, "causes": [{"line": "循环"}]}));
        update(&mut d, "n", took("a"));
        says(&mut d, "n", "循环的回答");
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "ended", "turn": 2, "stopReason": "end_turn"}));
        assert!(d.get("n").unwrap().busy.is_some());
        update(&mut d, "n", took("b"));
        says(&mut d, "n", "二的回答");
        d.answer(About::Say("n".into(), two), answer(3));
        update(&mut d, "n", took("c"));
        let s = d.get("n").unwrap();
        assert!(s.busy.is_none());
        assert_eq!(s.turns.iter().map(|t| (t.id, t.said(), t.end.clone().unwrap().line)).collect::<Vec<_>>(), [(Some(1), "".into(), "a · 1.0s".into()), (Some(2), "循环的回答".into(), "b · 1.0s".to_string()), (Some(3), "二的回答".to_string(), "c · 1.0s".into())]);
        // It wasn't taken, as something else began in that moment: it's said later.
        d.say("n", note("三"));
        let three = d.get("n").unwrap().turns[3].key;
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "started", "turn": 4, "causes": []}));
        d.answer(About::Say("n".into(), three), Err(Fault { code: -32600, text: "上一条消息尚未处理完毕".into(), data: json!({"reason": "busy"}) }));
        assert_eq!((d.get("n").unwrap().queue.len(), d.get("n").unwrap().turns.len()), (1, 4));
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "ended", "turn": 4, "stopReason": "end_turn"}));
        assert_eq!((d.get("n").unwrap().queue.len(), d.get("n").unwrap().turns.len(), d.get("n").unwrap().busy.is_some()), (0, 5, true));
    }
    #[test]
    fn what_fails_is_as_it_was() {
        let mut d = begun();
        d.choose("n", "model", "p/x");
        d.answer(About::Set("n".into(), "model".into(), "p/m".into()), Err(Fault { code: 1, text: "不行".into(), data: Value::Null }));
        assert_eq!(d.get("n").unwrap().model.now, "p/m");
        // Two new ones shortly after each other: only the last one is wanted.
        d.say("n", note("一"));
        d.begin("/p", "");
        d.begin("/q", "");
        d.answer(About::New("/p".into(), String::new()), Ok(json!({"sessionId": "p"})));
        assert!(d.fresh.is_none() && d.get("p").is_none());
        d.answer(About::New("/q".into(), String::new()), Ok(json!({"sessionId": "q"})));
        assert_eq!((d.fresh.as_deref(), d.get("q").unwrap().dir.as_str()), (Some("q"), "/q"));
        d.begin("/r", "nope");
        d.news.clear();
        d.answer(About::New("/r".into(), "nope".into()), Err(Fault { code: -32602, text: "没有这个预设".into(), data: json!({"reason": "x"}) }));
        assert_eq!(d.news, [News::Unbegun, News::Tell("没有这个预设".into())]);
    }
    #[test]
    fn begins_by_itself_and_ends() {
        let mut d = begun();
        d.told("_litemiyu/session/jobs", json!({"sessionId": "n", "running": {"commands": 1, "agents": 1}}));
        assert_eq!((d.get("n").unwrap().jobs, d.busy()), (2, 1));
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "started", "turn": 7, "causes": [{"line": "后台命令完成"}]}));
        says(&mut d, "n", "完成了");
        assert!(d.get("n").unwrap().busy.is_some());
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "ended", "turn": 7, "stopReason": "end_turn"}));
        let s = d.get("n").unwrap();
        assert_eq!((s.busy.is_none(), s.turns.len(), &s.turns[0].from, s.turns[0].said().as_str()), (true, 1, &From::Woke(vec!["后台命令完成".into()]), "完成了"));
        // For sessions nobody knows, and things nobody has heard of.
        d.told("session/update", json!({"sessionId": "zz", "update": {"sessionUpdate": "x"}}));
        d.told("foo", json!(null));
        update(&mut d, "n", json!({"sessionUpdate": "usage_update", "used": 5, "size": 10, "_meta": {"litemiyu": {"session": {"context": {"used": 5, "window": 10, "compactionLine": 80, "state": null}, "parts": ["Σ9(C50%)", "¥0.1"], "total": 9, "input": 8, "output": 1, "cacheRead": 4, "compactions": 2, "cost": "¥0.1"}}}}));
        assert_eq!(d.get("n").unwrap().usage, Use { used: 5, size: 10, line: Some(80), parts: vec!["Σ9(C50%)".into(), "¥0.1".into()], cost: "¥0.1".into(), total: 9, input: 8, output: 1, cached: 4, folds: 2, bad: false, ..Use::default() });
    }
    #[test]
    fn what_was_typed_for_a_title_is_told_of() {
        let mut d = begun();
        let mut told = |typed: Option<&str>, r: Result<Value, Fault>| { d.news.clear(); d.answer(About::Rename("n".into(), typed.map(Into::into)), r); (d.news.pop(), d.get("n").unwrap().title.clone()) };
        let ok = |t: &str| Ok(json!({"title": t}));
        let ran = |t: &str, s: &str| Some(News::Ran { id: "n".into(), typed: t.into(), said: Ok(s.into()) });
        let not = |t: &str| Some(News::Ran { id: "n".into(), typed: t.into(), said: Err("重命名失败：不行".into()) });
        assert_eq!(told(Some("rename 新的"), ok("新的")), (ran("rename 新的", "已改名：新的"), "新的".into()));
        assert_eq!(told(Some("rename 计划 -"), ok("计划 -")), (ran("rename 计划 -", "已改名：计划 -"), "计划 -".into()));
        // In a window of its own one sees that it's done.
        assert_eq!(told(None, ok("别的")), (None, "别的".into()));
        let no = |code: i64| Err(Fault { code, text: "不行".into(), data: Value::Null });
        assert_eq!(told(Some("rename x"), no(-32600)), (not("rename x"), "别的".into()));
        assert_eq!(told(Some("rename x"), no(-32002)).0, not("rename x"));
        assert_eq!((told(None, no(-32600)).0, told(None, no(-32002)).0), (Some(News::Tell("重命名失败：不行".into())), None));
        assert_eq!(told(Some("rename -"), ok("说过的话")), (ran("rename -", "已清除标题"), "说过的话".into()));
    }
    #[test]
    fn without_a_title_it_is_called_after_its_first_message() {
        let user = |t: &str| Turn::user(t, vec![]);
        let woke = || Turn::new(From::Woke(vec!["后台命令完成".into()]));
        // What's there, whether that's all, and what it's called then: `None` if that has to be asked for.
        let cases = [
            (vec![user("第一句\n第二行"), user("第二句")], false, Some("第一句")), (vec![woke(), user("人说的")], false, Some("人说的")), (vec![], false, Some("")),
            (vec![Turn::user("", vec![talk::File { name: "b.rs".into(), picture: false, src: None }])], false, Some("b.rs")),
            (vec![user("后来的")], true, None), (vec![Turn::new(From::Nobody), user("后来的")], false, None),
        ];
        for (n, (turns, more, want)) in cases.into_iter().enumerate() {
            for way in 0..3 {
                let mut d = begun();
                d.asks.clear();
                { let s = d.get_mut("n").unwrap(); (s.title, s.turns, s.more) = ("自己起的".into(), turns.clone(), more); }
                // mi says it in both ways, one right after the other.
                if way != 1 { update(&mut d, "n", json!({"sessionUpdate": "session_info_update", "title": null})); }
                if way != 0 { d.answer(About::Rename("n".into(), None), Ok(json!({"title": null}))); }
                let asked = d.asked("session/list").len();
                if let Some(want) = want { assert_eq!((asked, d.get("n").unwrap().title.as_str()), (0, want), "{n} {way}"); continue; }
                // Until that's known it isn't called after another message.
                assert_eq!((asked, d.get("n").unwrap().title.as_str()), (1, "自己起的"), "{n} {way}");
                d.reply("session/list", Ok(json!({"sessions": [{"sessionId": "m", "title": "别的会话"}, {"sessionId": "n", "title": "最早的"}]})));
                assert_eq!(d.get("n").unwrap().title, "最早的", "{n} {way}");
            }
        }
        // One that isn't open has none of its messages here.
        let mut d = begun();
        d.asks.clear();
        { let s = d.get_mut("n").unwrap(); (s.title, s.stage) = ("自己起的".into(), Stage::Shut); }
        d.answer(About::Rename("n".into(), None), Ok(json!({"title": null})));
        // It gets another one before the answer is there, which is about what was.
        d.answer(About::Rename("n".into(), None), Ok(json!({"title": "又起的"})));
        d.reply("session/list", Ok(json!({"sessions": [{"sessionId": "n", "title": "最早的"}]})));
        assert_eq!(d.get("n").unwrap().title, "又起的");
        // All of it was loaded bit by bit, and there's still a place that was the beginning once.
        { let s = d.get_mut("n").unwrap(); (s.turns, s.stage, s.more, s.before) = (vec![user("第一句")], Stage::Open, false, Some("0.t1".into())); }
        d.answer(About::Rename("n".into(), None), Ok(json!({"title": null})));
        assert_eq!((d.get("n").unwrap().title.as_str(), d.asked("session/list").len()), ("第一句", 1));
        // If that can't be told the title stays.
        { let s = d.get_mut("n").unwrap(); (s.title, s.more) = ("又起的".into(), true); }
        d.answer(About::Rename("n".into(), None), Ok(json!({"title": null})));
        d.reply("session/list", Err(Fault { code: -32603, text: "不行".into(), data: Value::Null }));
        assert_eq!((d.get("n").unwrap().title.as_str(), d.asked("session/list").len()), ("又起的", 2));
        // Something else about it says nothing of its title.
        update(&mut d, "n", json!({"sessionUpdate": "session_info_update", "updatedAt": "2026-12-29T06:36:14.889Z"}));
        assert_eq!((d.get("n").unwrap().title.as_str(), d.asked("session/list").len()), ("又起的", 2));
    }
    #[test]
    fn a_session_has_a_window_of_its_own() {
        let mut d = begun();
        assert_eq!(d.window("n", 200_000, "/context 200k"), None);
        d.can = json!({"window": 1});
        assert_eq!(d.window("n", 200_000, "/context 200k"), Some(()));
        let used = |d: &mut Desk, used: u64, window: Value| update(d, "n", json!({"sessionUpdate": "usage_update", "used": used, "size": 1, "_meta": {"litemiyu": {"session": {"context": {"used": used, "window": window, "default": 1_000_000, "set": null, "compactionLine": 80, "state": null}}}}}));
        used(&mut d, 1000, json!(1_000_000));
        let told = |d: &mut Desk, r: Result<Value, Fault>| { d.news.clear(); d.answer(About::Window("n".into(), "/context x".into()), r); match d.news.pop() { Some(News::Ran { typed, said: Ok(s), .. }) => { assert_eq!(typed, "/context x"); s } Some(News::Ran { said: Err(e), .. }) => format!("! {e}"), n => panic!("{n:?}") } };
        let says = |w: u64, usual: Value, set: Value| Ok(json!({"window": w, "default": usual, "set": set}));
        assert_eq!(told(&mut d, says(200_000, json!(1_000_000), json!(200_000))), "上下文窗口 200k（本会话设置，默认 1M）");
        let u = &d.get("n").unwrap().usage;
        assert_eq!((u.size, u.set, u.usual, u.tells, u.used), (200_000, Some(200_000), Some(1_000_000), true, 1000));
        // It may be set to just what it would be anyway, and nobody may know what that is.
        assert_eq!(told(&mut d, says(1_000_000, json!(1_000_000), json!(1_000_000))), "上下文窗口 1M（本会话设置，默认 1M）");
        assert_eq!(told(&mut d, says(64_000, json!(null), json!(64_000))), "上下文窗口 64k（本会话设置）");
        assert_eq!(told(&mut d, says(1_000_000, json!(1_000_000), json!(null))), "上下文窗口 1M");
        assert_eq!(told(&mut d, Ok(json!({"window": null, "default": null, "set": null}))), "上下文窗口未知");
        // The model's service has told of a smaller one. That isn't the user's.
        assert_eq!(told(&mut d, says(128_000, json!(1_000_000), json!(200_000))), "上下文窗口 200k（本会话设置，默认 1M）\n模型服务的实际窗口较小，为 128k");
        // More is there than fits before it's packed.
        used(&mut d, 7000, json!(1_000_000));
        assert_eq!(told(&mut d, says(8000, json!(1_000_000), json!(8000))), "上下文窗口 8k（本会话设置，默认 1M）\n已达到自动压缩线，下次请求前自动压缩");
        assert_eq!(told(&mut d, Err(Fault { code: -32602, text: "应为 0，或者 8000 到 100000000 的整数".into(), data: Value::Null })), "! 上下文窗口应为 0，或者 8k 到 100M");
        assert_eq!(told(&mut d, Err(Fault { code: -32600, text: "正在压缩".into(), data: Value::Null })), "! 正在压缩");
        assert_eq!(d.get("n").unwrap().usage.set, Some(8000));
    }
    fn jobs(d: &mut Desk, works: bool, state: &str) {
        d.told("_litemiyu/session/jobs", json!({"sessionId": "n", "running": {"commands": 1, "agents": 1}, "jobs": [
            {"job": "j1", "kind": "command", "title": "编译", "command": "make", "state": "running", "startedAt": 5, "label": "（运行中 0s）", "parent": null},
            {"job": "j2", "kind": "agent", "title": "数文件", "command": null, "state": state, "startedAt": 6, "label": "（完成 5s）", "parent": null, "session": "sub", "talkable": true, "status": "思考中", "activity": {"working": works, "tokens": 12}},
            {"job": "j2.1", "kind": "command", "title": "看", "command": "ls", "state": "failed", "startedAt": 7, "label": "（失败 退出码 1）", "parent": "j2"}], "omitted": 2}));
    }
    #[test]
    fn what_ends_while_the_model_works_is_told_in_between() {
        let mut d = begun();
        d.say("n", note("派一个"));
        update(&mut d, "n", json!({"sessionUpdate": "tool_call", "toolCallId": "1/a", "title": "执行命令 make", "name": "shell", "kind": "execute", "status": "in_progress", "rawInput": {"command": "make", "run_in_background": true}}));
        update(&mut d, "n", json!({"sessionUpdate": "tool_call_update", "toolCallId": "1/a", "status": "completed", "content": [{"type": "content", "content": {"type": "text", "text": "Started j1 in the background. When it ends …"}}]}));
        jobs(&mut d, true, "running");
        let step = |d: &Desk| { let Part::Steps { v, .. } = &d.get("n").unwrap().turns[0].parts[0] else { panic!() }; (v[0].job.clone(), v[0].back) };
        assert_eq!(step(&d), ("j1".into(), true));
        says(&mut d, "n", "正在写");
        d.told("_litemiyu/session/jobs", json!({"sessionId": "n", "running": {}, "jobs": [{"job": "j1", "kind": "command", "title": "编译", "state": "done", "tookMs": 12000, "label": "（完成 12s）", "parent": null}], "omitted": 0}));
        says(&mut d, "n", "一半");
        let kinds = |d: &Desk| d.get("n").unwrap().turns[0].parts.iter().map(|p| match p { Part::Say(s) | Part::Note { text: s, .. } => s.clone(), _ => "-".into() }).collect::<Vec<_>>();
        assert_eq!((step(&d).1, kinds(&d)), (false, vec!["-".into(), "正在写一半".to_owned()]));
        update(&mut d, "n", json!({"sessionUpdate": "agent_thought_chunk", "content": {"type": "text", "text": "想"}}));
        assert_eq!(kinds(&d), ["-", "正在写一半", "后台命令完成 · 编译 · 12s", "-"]);
        // It comes with a turn of its own after all.
        d.told("_litemiyu/session/woke", json!({"sessionId": "n", "state": "started", "turn": 7, "causes": [{"kind": "command", "job": "j1", "title": "编译", "line": "后台命令完成 · 编译 · 12s"}]}));
        assert_eq!(kinds(&d), ["-", "正在写一半", "-"]);
    }
    #[test]
    fn what_goes_on_in_the_background() {
        let mut d = begun();
        d.say("n", note("派一个"));
        d.now = Some("n".into());
        jobs(&mut d, true, "running");
        let s = d.get("n").unwrap();
        assert_eq!((s.jobs, s.lost_tasks, s.tasks.len(), s.tasks[1].said.as_str(), s.tasks[2].said.as_str(), s.tasks[2].parent.as_deref(), s.tasks[2].goes), (2, 2, 3, "思考中", "失败 退出码 1", Some("j2"), Goes::Failed));
        // What it wrote is asked for once, and again while it runs.
        assert_eq!(d.peek("n", "j1"), None);
        assert!(d.get("n").unwrap().outs["j1"].asked);
        d.answer(About::Output("n".into(), "j1".into()), Ok(json!({"text": "好\n", "truncated": true, "note": null})));
        assert_eq!((d.get("n").unwrap().outs["j1"].text.as_str(), d.get("n").unwrap().outs["j1"].cut), ("好\n", true));
        assert!(d.peek("n", "j1").is_some_and(|w| w <= Duration::from_secs(1)));
        // One is looked at, and where it's from stays.
        assert_eq!(d.look_into("n", "j1"), None);
        assert_eq!(d.look_into("n", "j2").as_deref(), Some("sub"));
        assert_eq!((d.now.as_deref(), d.root().unwrap().id.as_str(), d.get("n").unwrap().stage.clone(), d.listed().any(|s| s.id == "sub")), (Some("sub"), "n", Stage::Open, false));
        update(&mut d, "sub", json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "数一数"}, "_meta": {"litemiyu": {"turn": 1}}}));
        d.answer(About::View("sub".into()), Ok(json!({"job": "j2"})));
        says(&mut d, "sub", "有三个");
        let s = d.current().unwrap();
        assert_eq!((s.turns.len(), s.turns[0].said().as_str(), s.busy.is_some(), s.stage.clone()), (1, "有三个", true, Stage::Open));
        jobs(&mut d, false, "done");
        assert!(d.current().unwrap().busy.is_none());
        // Said to it, it's not a turn of ours.
        d.say("sub", note("再数"));
        assert!(d.current().unwrap().queue.is_empty() && d.current().unwrap().busy.is_none());
        // The user deletes what it belongs to, and it goes too.
        d.news.clear();
        d.answer(About::Delete("n".into()), Ok(json!({})));
        assert!(d.get("sub").is_none() && d.get("n").is_none() && d.now.is_none());
        assert_eq!(d.news, [News::Gone("sub".into(), true), News::Gone("n".into(), false)]);
    }
    #[test]
    fn nothing_is_begun_or_written_where_the_data_is_not_yet() {
        let mut d = desk();
        d.unmoved = true;
        d.begin("/x", "");
        assert!(d.asked("session/new").is_empty() && d.config("_litemiyu/providers/add", json!({})).is_none());
        d.unmoved = false;
        d.begin("/x", "");
        assert_eq!(d.asked("session/new").len(), 1);
    }
}
