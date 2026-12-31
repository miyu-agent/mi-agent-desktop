//! A conversation: its turns, what they're made of, and how what LiteMiyu says about it changes them. The same for what's happening now and for what's loaded again.

use std::time::Instant;

use serde_json::Value;

use crate::say::{SEP, count};
use crate::words::{self, known, tr, zh};

/// Where one of our own things is in the messages.
pub fn own(v: &Value) -> &Value { &v["_meta"]["litemiyu"] }
fn str(v: &Value) -> &str { v.as_str().unwrap_or_default() }

#[derive(Clone, PartialEq, Debug)]
pub struct File { pub name: String, pub picture: bool, /** Where it is, if that's known. */ pub src: Option<std::path::PathBuf> }
impl File { /** What it's called. A picture that has no name is called one. */ pub fn said(&self) -> &str { if self.picture { known(&self.name) } else { &self.name } } }
/// The name of a picture that has none.
pub const PICTURE: &str = zh!("图片");
#[derive(Clone, PartialEq, Debug)]
pub enum From { User { text: String, files: Vec<File> }, /** Something in the background, with a line for each. */ Woke(Vec<String>), /** A command, which only leaves a note. */ Nobody }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Kind { Think, Command, View, Agent, Wait, Other }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum State { /** What it's to do is still being written. */ Prepares, Runs, Done, Failed, /** It was stopped. */ Cut }
#[derive(Clone, Debug)]
pub struct Step { pub id: String, pub kind: Kind, pub title: String, /** That's what the model wrote about it, and not only what kind of thing it does. */ pub told: bool, /** What it's about, such as a file. */ pub about: String, pub command: String, /** What was thought, or what came out. */ pub text: String, /** The pictures it was about, or that came of it, as they were written. */ pub pics: Vec<String>, pub state: State, pub since: Option<Instant>, /** In seconds. */ pub took: Option<f32>, /** The user wants to see all of it. */ pub open: bool, /** What it goes on as in the background, and whether it still does. */ pub job: String, pub back: bool }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Tell { /** Something goes on. */ Busy, Packed, Info, Warn, Woke }
#[derive(Clone, Debug)]
pub enum Part { Steps { v: Vec<Step>, /** What the user wants, if they've said. */ open: Option<bool>, /** When it began and when the last of it was over, in milliseconds. */ span: (f64, f64) }, Say(String), /** The user again, in the middle of a turn. */ User(String, Vec<File>), Note { how: Tell, text: String, /** Which packing it's about. */ id: String } }
#[derive(Clone, PartialEq, Debug)]
pub struct Fail { pub class: String, pub title: String, pub about: String }
#[derive(Clone, PartialEq, Debug, Default)]
pub struct End { pub cut: bool, pub line: String, /** Tokens that went in, how many of those were known already, and what came out. */ pub took: Option<[u64; 3]> }

#[derive(Clone, Debug)]
pub struct Turn { /** Ours, which never changes. */ pub key: u32, /** LiteMiyu's, once it's known. */ pub id: Option<i64>, pub from: From, pub parts: Vec<Part>, pub end: Option<End>, pub fail: Option<Fail>, /** What came in from elsewhere and is shown whole: the part it is, and which of that. */ wide: Vec<(u32, u32)>, /** The files that were written in it, once somebody has looked. */ pub made: Option<crate::turns::Made>, /** Changes with everything in it. */ pub age: u32 }

/// A conversation as a document: what was said, and a line for everything that was done.
pub fn paper(title: &str, turns: &[Turn]) -> String {
    use std::fmt::Write;
    let mut o = format!("# {}\n", if title.trim().is_empty() { tr("未命名会话") } else { title.trim() });
    let quote = |s: &str| s.trim().lines().map(|l| format!("> {l}\n")).collect::<String>();
    for t in turns {
        match &t.from {
            From::User { text, files } => { let f: Vec<String> = files.iter().map(|f| format!("[{}]", f.said())).collect(); let s = [text.trim(), &f.join(" ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"); o += &tr!("\n## 你\n\n{}\n", s); }
            From::Woke(v) => { write!(o, "\n{}", quote(&v.join("\n"))).ok(); }
            From::Nobody => {}
        }
        let mut said = false;
        for p in &t.parts {
            if !said && !matches!(p, Part::User(..) | Part::Note { .. }) { said = true; o += tr("\n## 回答\n"); }
            match p {
                Part::Say(s) => { write!(o, "\n{}\n", s.trim()).ok(); }
                Part::User(s, f) => { let f: Vec<String> = f.iter().map(|f| format!("[{}]", f.said())).collect(); let s = [s.trim(), &f.join(" ")].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"); o += &tr!("\n## 你\n\n{}\n", s); said = false; }
                Part::Note { text, .. } => { write!(o, "\n{}", quote(known(text))).ok(); }
                Part::Steps { v, .. } => {
                    o.push('\n');
                    for s in v.iter().filter(|s| s.kind != Kind::Think) {
                        let what = s.command.lines().next().unwrap_or(&s.about).trim();
                        let end = match s.state { State::Failed => tr("（失败）"), State::Cut => tr("（已中断）"), _ => "" };
                        writeln!(o, "- {}{}{end}", s.name().trim(), if what.is_empty() { String::new() } else { tr!("：`{}`", what.replace('`', "'")) }).ok();
                    }
                }
            }
        }
        if let Some(f) = &t.fail { write!(o, "\n{}", quote(&format!("{} {}", f.title, f.about))).ok(); }
    }
    o
}
/// Numbers for turns.
pub fn key() -> u32 { static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1); NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) }

impl Turn {
    pub fn new(from: From) -> Self { Turn { key: key(), id: None, from, parts: vec![], end: None, fail: None, wide: vec![], made: None, age: 0 } }
    #[cfg(test)]
    pub fn user(text: &str, files: Vec<File>) -> Self { Turn::new(From::User { text: text.into(), files }) }
    /** This is said in it. */ pub fn has_note(&self, id: &str) -> bool { !id.is_empty() && self.parts.iter().any(|p| matches!(p, Part::Note { id: i, .. } if i == id)) }
    pub fn touch(&mut self) { self.age += 1; }
    pub fn is_wide(&self, part: u32, sub: u32) -> bool { self.wide.contains(&(part, sub)) }
    /// Shows all of what came in there, or only a line of it.
    pub fn widen(&mut self, part: u32, sub: u32) { if let Some(i) = self.wide.iter().position(|w| *w == (part, sub)) { self.wide.remove(i); } else { self.wide.push((part, sub)); } self.touch(); }
    /// Begins once more, as if nothing had come of it.
    pub fn anew(&mut self) { (self.id, self.parts, self.end, self.fail, self.made) = (None, vec![], None, None, None); self.wide.clear(); self.touch(); }
    /// What tells which files it wrote: what was said, what was done, and when that began.
    pub fn work(&self) -> (String, Vec<String>, f64) {
        let (mut done, mut since) = (vec![], 0.0f64);
        for p in &self.parts { if let Part::Steps { v, span, .. } = p { done.extend(v.iter().filter(|s| !s.command.is_empty()).map(|s| s.command.clone())); if span.0 > 0.0 && (since == 0.0 || span.0 < since) { since = span.0; } } }
        (self.said(), done, since)
    }
    /// What was said in answer, as it was written.
    pub fn said(&self) -> String { self.parts.iter().filter_map(|p| if let Part::Say(s) = p { Some(s.trim()) } else { None }).collect::<Vec<_>>().join("\n\n") }
    fn steps(&mut self) -> &mut Vec<Step> {
        if !matches!(self.parts.last(), Some(Part::Steps { .. })) { self.parts.push(Part::Steps { v: vec![], open: None, span: (0.0, 0.0) }); }
        let Some(Part::Steps { v, .. }) = self.parts.last_mut() else { unreachable!() };
        v
    }
    /// Those of its commands that go on in the background as one of these.
    pub fn backs(&mut self, runs: &[&str]) { let mut any = false; for s in self.parts.iter_mut().filter_map(|p| if let Part::Steps { v, .. } = p { Some(v) } else { None }).flatten().filter(|s| !s.job.is_empty()) { let b = runs.contains(&s.job.as_str()); any |= s.back != b; s.back = b; } if any { self.touch(); } }
    /// Something can be put at its end without tearing apart what's being written or done.
    pub fn is_between(&self, said: bool) -> bool { match self.parts.last() { Some(Part::Say(_)) => said, Some(Part::Steps { v, .. }) => !v.iter().any(Step::is_on), _ => true } }
    fn step(&mut self, id: &str) -> Option<&mut Step> { self.parts.iter_mut().rev().filter_map(|p| if let Part::Steps { v, .. } = p { Some(v) } else { None }).flat_map(|v| v.iter_mut().rev()).find(|s| s.id == id) }
    /// Something went on in the last steps at this time.
    fn spans(&mut self, at: f64) { if let Some(Part::Steps { span, .. }) = self.parts.last_mut() { if span.0 <= 0.0 || at < span.0 { span.0 = at; } span.1 = span.1.max(at); } }
    /// Something is still being thought.
    fn thinks(&self) -> bool { matches!(self.parts.last(), Some(Part::Steps { v, .. }) if v.last().is_some_and(|s| s.kind == Kind::Think && s.state == State::Runs)) }
    /// What was being thought is over once something else comes.
    fn thought(&mut self) { if let Some(Part::Steps { v, .. }) = self.parts.last_mut() && let Some(s) = v.last_mut().filter(|s| s.kind == Kind::Think && s.state == State::Runs) { s.end(State::Done); } }
    /// Nothing in it goes on any more.
    pub fn settle(&mut self) {
        for p in &mut self.parts { match p {
            Part::Steps { v, span, .. } => { v.retain(|s| s.state != State::Prepares); if v.iter().any(|s| s.since.is_some()) { span.1 = now(); } for s in v.iter_mut().filter(|s| s.state == State::Runs) { s.end(if s.kind == Kind::Think { State::Done } else { State::Cut }); } }
            Part::Note { how, .. } if *how == Tell::Busy => *how = Tell::Info,
            _ => {}
        } }
        self.parts.retain(|p| !matches!(p, Part::Steps { v, .. } if v.is_empty()));
        self.touch();
    }
}
impl Step {
    fn end(&mut self, to: State) { if let Some(t) = self.since.take() && self.took.is_none() { self.took = Some(t.elapsed().as_secs_f32()); } self.state = to; }
    /// What it's called. LiteMiyu writes that itself, but for two kinds.
    pub fn name(&self) -> &str { if self.kind == Kind::Wait || self.kind == Kind::Command && !self.told { known(&self.title) } else { &self.title } }
    pub fn is_on(&self) -> bool { matches!(self.state, State::Prepares | State::Runs) }
    /// It's done, and the model waits for that.
    pub fn is_run(&self) -> bool { self.state == State::Runs && self.kind != Kind::Think }
}
/// How long steps took from the first to the last, in seconds: with what went on between them, if that's known.
pub fn span(v: &[Step], (from, to): (f64, f64)) -> f32 { if from > 0.0 && to > from { ((to - from) / 1e3) as f32 } else { v.iter().filter_map(|s| s.took).sum() } }

/// What a command is called. The part in front of an action says what's done, and the rest is what to.
fn named(s: &mut Step, u: &Value) {
    let (title, raw) = (str(&u["title"]), &u["rawInput"]);
    s.command = str(&raw["command"]).trim_end().to_owned();
    let about = str(&raw["description"]);
    s.told = !about.is_empty();
    (s.title, s.about) = if !about.is_empty() { (about.into(), String::new()) } else if !s.command.is_empty() { (zh!("执行命令").into(), String::new()) }
        else if s.kind == Kind::View && u["status"] != "pending" { let (a, b) = title.split_once(' ').unwrap_or((title, "")); (a.into(), b.into()) } else { (title.into(), String::new()) };
    // LiteMiyu only gives the tool's own name for this one, and calls it so in the terminal.
    if s.kind == Kind::Wait { (s.title, s.about) = (if u["status"] == "pending" { zh!("准备定时触发") } else { zh!("定时触发") }.into(), clean(str(&raw["reason"])).trim().into()); }
    if s.title.is_empty() { s.title = str(&u["name"]).into(); }
    s.pics = Some(str(&raw["path"])).filter(|p| s.kind == Kind::View && crate::pics::is_called_so(p)).map(|p| vec![p.to_owned()]).unwrap_or_default();
}
/// LiteMiyu keeps the pictures that other tools make, and says where in what the model gets to read.
fn saved(text: &str) -> Vec<String> { text.lines().filter_map(|l| { let (a, b) = l.strip_prefix("[image/")?.strip_suffix(". Use view to see it]")?.split_once(" bytes, saved to ")?; (a.contains(", ") && b.starts_with('/')).then(|| b.to_owned()) }).take(12).collect() }
fn kind(u: &Value) -> Kind {
    match str(&u["name"]) { "schedule_wakeup" => Kind::Wait, "agent" => Kind::Agent, "view" => Kind::View, _ => match str(&u["kind"]) { "execute" => Kind::Command, "read" if u["name"].is_null() => Kind::View, "think" => Kind::Think, _ => Kind::Other } }
}
/// Without what can't be seen, so that what's copied is what was read: signs for a terminal, and those that turn the order of letters around.
pub fn clean(s: &str) -> String { s.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control() && !matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')).collect() }
/// The words in a list of contents.
fn words(v: &Value) -> String { v.as_array().into_iter().flatten().filter_map(|c| c["content"]["text"].as_str()).collect::<Vec<_>>().join("\n") }
/// The line below a turn, just as LiteMiyu says it: when, with which model, for how long, what it took and how fast it was.
fn end(t: &Value) -> End { End { cut: false, line: t["parts"].as_array().into_iter().flatten().map(str).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(SEP), took: Some(["input", "cacheRead", "output"].map(|k| t[k].as_u64().unwrap_or(0))).filter(|v| v[0] + v[2] > 0) } }
/// Milliseconds since 1970.
pub fn now() -> f64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1e3) }
/// The lines about what started a turn.
pub fn causes(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().map(|c| { let (l, t) = (str(&c["line"]), str(&c["title"]).trim()); if l.is_empty() { t.to_owned() } else if c["kind"] == "timer" && !t.is_empty() && !l.contains(t) { format!("{l}\n{t}") } else { l.to_owned() } }).filter(|s| !s.is_empty()).collect() }
/// What went wrong, in short, and the rest of what's known. LiteMiyu has a colon between them.
pub fn fail(text: &str, class: &str) -> Fail { let (a, b) = text.split_once('：').or_else(|| text.split_once(": ").filter(|_| words::now() == words::Tongue::En)).unwrap_or((text, "")); Fail { class: class.into(), title: a.trim().into(), about: b.trim().into() } }

/// Takes in one update. `live` when it's happening now, and not told again. True if anything that's to be seen of the turns has changed.
pub fn take(turns: &mut Vec<Turn>, u: &Value, live: bool) -> bool {
    let (what, ours) = (str(&u["sessionUpdate"]), own(u));
    if !matches!(what, "user_message_chunk" | "agent_thought_chunk" | "agent_message_chunk" | "tool_call" | "tool_call_update" | "usage_update" | "compaction_update" | "notice") { return false; }
    let number = ours["turn"].as_i64();
    if what == "usage_update" {
        // An object is what the turn before took. A number only says which one it is.
        let (Some(t), Some(l)) = (Some(&ours["turn"]).filter(|t| t.is_object()), turns.last_mut()) else { return false };
        let cut = l.end.as_ref().is_some_and(|e| e.cut);
        let mut e = end(t);
        // One that was stopped says so itself, and one that failed as well.
        if t["error"].is_object() && l.fail.is_none() { l.fail = Some(fail(str(&t["error"]["message"]), str(&t["error"]["data"]["class"]))); }
        e.cut = cut;
        l.end = Some(e);
        if !live { l.settle(); }
        l.touch();
        return true;
    }
    let text = || { let c = &u["content"]; clean(c["text"].as_str().unwrap_or_default()) };
    // Another number is another turn, whoever began it.
    if turns.last().is_none_or(|l| number.is_some() && l.id.is_some() && l.id != number) {
        if !live && let Some(l) = turns.last_mut() { l.settle(); }
        turns.push(Turn { id: number, ..Turn::new(From::Nobody) });
    }
    let fresh = turns.last().is_some_and(|l| l.parts.is_empty() && l.end.is_none());
    if what == "user_message_chunk" && !fresh && number.is_none() { turns.push(Turn::new(From::Nobody)); }
    let t = turns.last_mut().unwrap();
    if t.id.is_none() { t.id = number; }
    t.touch();
    // A thought lasts until something else comes. After a command there's only the wait for the model, which is no part of the steps.
    if live && t.thinks() { t.spans(now()); }
    if what != "agent_thought_chunk" { t.thought(); }
    match what {
        "user_message_chunk" => {
            let woke = &ours["woke"];
            let c = &u["content"];
            let file = match str(&c["type"]) { "resource_link" => Some(File { name: str(&c["name"]).into(), picture: str(&c["mimeType"]).starts_with("image/"), src: qingqi::from_uri(str(&c["uri"])) }), "image" => Some(File { name: PICTURE.into(), picture: true, src: None }), _ => None };
            if woke.is_object() {
                let mut v = causes(&woke["causes"]);
                if v.is_empty() { v.push(text()); }
                if woke["inTurn"] == true || !t.parts.is_empty() { for s in v { t.parts.push(Part::Note { how: Tell::Woke, text: s, id: String::new() }); } }
                else if let From::Woke(o) = &mut t.from { o.extend(v); } else if t.from == From::Nobody { t.from = From::Woke(v); }
                else { for s in v { t.parts.push(Part::Note { how: Tell::Woke, text: s, id: String::new() }); } }
            } else if !t.parts.is_empty() { match (file, t.parts.last_mut()) { (Some(f), Some(Part::User(_, v))) => v.push(f), (Some(f), _) => t.parts.push(Part::User(String::new(), vec![f])), (None, _) => t.parts.push(Part::User(text(), vec![])) } }
            else {
                if t.from == From::Nobody { t.from = From::User { text: String::new(), files: vec![] }; }
                if let From::User { text: s, files } = &mut t.from { match file { Some(f) => files.push(f), None => { let t = text(); *s += if s.is_empty() && !files.is_empty() { t.trim_start_matches('\n') } else { &t }; } } }
                else { t.parts.push(Part::User(text(), vec![])); }
            }
        }
        "agent_thought_chunk" => {
            let s = text();
            let v = t.steps();
            if let Some(l) = v.last_mut().filter(|l| l.kind == Kind::Think && l.state == State::Runs) { l.text += &s; }
            else if !s.trim().is_empty() { v.push(Step { id: String::new(), kind: Kind::Think, title: String::new(), told: false, about: String::new(), command: String::new(), text: s.trim_start().into(), pics: vec![], state: State::Runs, since: live.then(Instant::now), took: None, open: false, job: String::new(), back: false }); }
            if !live && let Some(m) = ours["tookMs"].as_f64() && let Some(l) = v.last_mut() { l.took = Some(m as f32 / 1e3); }
        }
        "agent_message_chunk" => {
            let s = text();
            let note = &ours["notice"];
            if note.is_object() {
                let bad = matches!(str(&note["result"]), "failed" | "bad_params");
                let how = if bad { Tell::Warn } else if matches!(str(&note["command"]), "compact" | "clear") { Tell::Packed } else { Tell::Info };
                // The packing has a note already, which this says better.
                if str(&note["command"]) == "compact" && let Some(Part::Note { how: h, text, .. }) = t.parts.iter_mut().rev().find(|p| matches!(p, Part::Note { id, .. } if !id.is_empty())) { (*h, *text) = (how, s); }
                else { t.parts.push(Part::Note { how, text: s, id: String::new() }); }
            } else if let Some(Part::Say(o)) = t.parts.last_mut() { o.push_str(&s); }
            // Many begin with empty lines, also before they only use a tool.
            else if !s.trim().is_empty() { t.parts.push(Part::Say(s.trim_start().into())); }
        }
        "tool_call" | "tool_call_update" => {
            let id = str(&u["toolCallId"]);
            if ours["discarded"] == true {
                for p in &mut t.parts { if let Part::Steps { v, .. } = p { v.retain(|s| s.id != id); } }
                t.parts.retain(|p| !matches!(p, Part::Steps { v, .. } if v.is_empty()));
                return true;
            }
            if t.step(id).is_none() {
                // One that's over without ever having been there is nothing to show.
                if what == "tool_call_update" && u["title"].is_null() { return false; }
                let k = kind(u);
                t.steps().push(Step { id: id.into(), kind: k, title: String::new(), told: false, about: String::new(), command: String::new(), text: String::new(), pics: vec![], state: State::Runs, since: None, took: None, open: false, job: String::new(), back: false });
            }
            let s = t.step(id).unwrap();
            if u["title"].is_string() { named(s, u); }
            let ran = ours["ranMs"].as_f64().or(ours["tookMs"].as_f64()).map(|m| m as f32 / 1e3);
            let out = words(&u["content"]);
            if s.kind == Kind::Other && out.contains(", saved to /") { s.pics = saved(&out); }
            if !out.is_empty() { s.text = out; }
            match str(&u["status"]) {
                "pending" => s.state = State::Prepares,
                "in_progress" => { s.state = State::Runs; if live && s.since.is_none() { s.since = Some(Instant::now()); } }
                "completed" => { s.took = ran.or(s.took); s.end(State::Done); if s.kind == Kind::Command && let Some((j, _)) = s.text.strip_prefix("Started ").and_then(|r| r.split_once(" in the background")) && j.len() < 12 && j.starts_with('j') { s.job = j.into(); } }
                // It says no more about one that was stopped than what the model is told. That's no error.
                "failed" => { let cut = u["stopped"] == true || !live && s.text.starts_with("The user interrupted the turn "); if cut { s.text.clear(); } s.took = ran.or(s.took); s.end(if cut { State::Cut } else { State::Failed }); }
                _ => {}
            }
        }
        "compaction_update" => {
            let (id, n) = (str(&u["compactionId"]), |k: &str| ours[k].as_u64().unwrap_or(0));
            let (how, text) = match str(&u["status"]) {
                "in_progress" => (Tell::Busy, zh!("正在压缩上下文").into()),
                "completed" => (Tell::Packed, tr!("上下文已压缩：{} → {} token", count(n("before")), count(n("after")))),
                "cancelled" => (Tell::Info, zh!("已中断").into()),
                _ => (Tell::Warn, zh!("上下文压缩失败").into()),
            };
            if let Some(Part::Note { how: h, text: o, .. }) = t.parts.iter_mut().find(|p| matches!(p, Part::Note { id: i, .. } if i == id)) { (*h, *o) = (how, text); }
            else { t.parts.push(Part::Note { how, text, id: id.into() }); }
        }
        _ => t.parts.push(Part::Note { how: if str(&u["severity"]) == "info" { Tell::Info } else { Tell::Warn }, text: str(&u["title"]).into(), id: String::new() }),
    }
    if live { t.spans(now()); }
    else {
        // Calls that go on side by side have the same beginning.
        let (from, took) = (ours["startedAt"].as_f64(), ours["tookMs"].as_f64());
        for at in [from, ours["endedAt"].as_f64().or(from.zip(took).map(|(f, t)| f + t))].into_iter().flatten() { t.spans(at); }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    fn all(lines: &str, live: bool) -> Vec<Turn> { let mut v = vec![]; if live { v.push(Turn::user("目录里有什么？", vec![])); } for l in lines.lines().filter(|l| !l.trim().is_empty()) { take(&mut v, &serde_json::from_str(l.trim()).unwrap(), live); } v }
    fn steps(t: &Turn, i: usize) -> &[Step] { if let Part::Steps { v, .. } = &t.parts[i] { v } else { panic!("{t:?}") } }

    #[test]
    fn pictures_that_steps_are_about() {
        let v = all(r#"
            {"sessionUpdate":"tool_call","toolCallId":"1/a","title":"查看 图/a b.svg","name":"view","kind":"read","status":"in_progress","rawInput":{"path":"图/a b.svg"}}
            {"sessionUpdate":"tool_call","toolCallId":"1/b","title":"查看 a.rs","name":"view","kind":"read","status":"in_progress","rawInput":{"path":"a.rs"}}
            {"sessionUpdate":"tool_call","toolCallId":"1/c","title":"画图","name":"mcp__x__draw","kind":"other","status":"in_progress","rawInput":{}}
            {"sessionUpdate":"tool_call_update","toolCallId":"1/c","status":"completed","content":[{"type":"content","content":{"type":"text","text":"好了\n[image/png, 12 bytes, saved to /tmp/x. y/1.png. Use view to see it]\n[image/png, 12 bytes, could not be saved: no]"}}]}"#, true);
        assert_eq!(steps(&v[0], 0).iter().map(|s| s.pics.clone()).collect::<Vec<_>>(), [vec!["图/a b.svg"], vec![], vec!["/tmp/x. y/1.png"]]);
    }
    /// From the document about the interface.
    #[test]
    fn a_turn_as_it_happens() {
        let v = all(r#"
            {"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"先看看。"}}
            {"sessionUpdate":"tool_call","toolCallId":"1/call_1","title":"准备执行命令","name":"shell","kind":"execute","status":"pending","_meta":{"litemiyu":{"preparing":true}}}
            {"sessionUpdate":"tool_call_update","toolCallId":"1/call_1","title":"执行命令 ls","name":"shell","kind":"execute","status":"in_progress","rawInput":{"command":"ls","description":"列出文件"},"_meta":{"litemiyu":{"preparing":false}}}
            {"sessionUpdate":"tool_call_update","toolCallId":"1/call_1","status":"completed","content":[{"type":"content","content":{"type":"text","text":"README.md\n"}}],"_meta":{"litemiyu":{"ranAt":1798526142924,"ranMs":41}}}
            {"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"\n\n目录里"}}
            {"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"只有一个 README.md。"}}
            {"sessionUpdate":"usage_update","used":1230,"size":128000,"_meta":{"litemiyu":{"session":{},"turn":{"parts":["14:35","relay/model-a","0.5s","2.5k(C83%)","252 tok/s"],"startedAt":"2026-12-29T14:35:42+08:00","model":"relay/model-a","seconds":0.458,"input":2400,"output":60,"cacheRead":2000,"cacheWrite":0,"tokensPerSecond":252}}}}"#, true);
        assert_eq!(v.len(), 1);
        let s = steps(&v[0], 0);
        assert_eq!((s.len(), s[0].kind, s[0].state, s[0].text.as_str()), (2, Kind::Think, State::Done, "先看看。"));
        assert_eq!((s[1].title.as_str(), s[1].command.as_str(), s[1].text.as_str(), s[1].state, s[1].took), ("列出文件", "ls", "README.md\n", State::Done, Some(0.041)));
        assert_eq!((v[0].said().as_str(), v[0].end.as_ref().unwrap().line.as_str()), ("目录里只有一个 README.md。", "14:35 · relay/model-a · 0.5s · 2.5k(C83%) · 252 tok/s"));
    }
    #[test]
    fn what_never_ran_goes_and_what_was_stopped_stays() {
        let mut v = all(r#"
            {"sessionUpdate":"tool_call","toolCallId":"a","title":"准备执行命令","name":"shell","kind":"execute","status":"pending"}
            {"sessionUpdate":"tool_call_update","toolCallId":"a","status":"failed","_meta":{"litemiyu":{"preparing":false,"discarded":true}}}"#, true);
        assert!(v[0].parts.is_empty());
        for l in [r#"{"sessionUpdate":"tool_call","toolCallId":"b","title":"查看 a b.txt","name":"view","kind":"read","status":"in_progress","rawInput":{"path":"a b.txt"}}"#, r#"{"sessionUpdate":"tool_call","toolCallId":"c","title":"准备查看","name":"view","kind":"read","status":"pending"}"#] { take(&mut v, &serde_json::from_str(l).unwrap(), true); }
        v[0].settle();
        let s = steps(&v[0], 0);
        assert_eq!((s.len(), s[0].title.as_str(), s[0].about.as_str(), s[0].state), (1, "查看", "a b.txt", State::Cut));
    }
    /// Loaded again, with a turn that began by itself.
    #[test]
    fn turns_are_told_again() {
        let v = all(r#"
            {"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"在后台运行一个短任务"},"_meta":{"litemiyu":{"turn":4}}}
            {"sessionUpdate":"user_message_chunk","content":{"type":"resource_link","name":"a.png","uri":"file:///a.png","mimeType":"image/png"},"_meta":{"litemiyu":{"turn":4}}}
            {"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"好"},"_meta":{"litemiyu":{"turn":4,"tookMs":1500}}}
            {"sessionUpdate":"tool_call","toolCallId":"4/c","title":"执行命令 sleep 1","name":"shell","kind":"execute","status":"in_progress","rawInput":{"command":"sleep 1"},"_meta":{"litemiyu":{"startedAt":1,"turn":4}}}
            {"sessionUpdate":"tool_call_update","toolCallId":"4/c","status":"completed","content":[],"_meta":{"litemiyu":{"tookMs":116,"ranMs":18,"turn":4}}}
            {"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"已经在后台编译。"},"_meta":{"litemiyu":{"turn":4}}}
            {"sessionUpdate":"usage_update","used":1230,"size":128000,"_meta":{"litemiyu":{"turn":{"parts":["14:36"],"startedAt":"2026-12-29T14:36:13+08:00","model":"relay/model-a","seconds":0.227,"input":2400,"output":60}}}}
            {"sessionUpdate":"user_message_chunk","content":{"type":"text","text":"后台命令完成 · 编译 · 0s"},"_meta":{"litemiyu":{"turn":9,"woke":{"causes":[{"kind":"command","job":"j1","title":"编译","line":"后台命令完成 · 编译 · 0s"}]}}}}
            {"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"已经完成。"},"_meta":{"litemiyu":{"turn":9}}}
            {"sessionUpdate":"usage_update","used":1230,"size":128000,"_meta":{"litemiyu":{"session":{},"turn":9}}}"#, false);
        assert_eq!(v.iter().map(|t| t.id).collect::<Vec<_>>(), [Some(4), Some(9)]);
        assert_eq!(v[0].from, From::User { text: "在后台运行一个短任务".into(), files: vec![File { name: "a.png".into(), picture: true, src: Some("/a.png".into()) }] });
        assert_eq!((steps(&v[0], 0)[0].took, steps(&v[0], 0)[0].state, steps(&v[0], 0)[1].took, steps(&v[0], 0)[1].title.as_str()), (Some(1.5), State::Done, Some(0.018), "执行命令"));
        assert_eq!((v[1].from.clone(), v[1].said().as_str(), v[1].end.clone()), (From::Woke(vec!["后台命令完成 · 编译 · 0s".into()]), "已经完成。", None));
    }
    #[test]
    fn a_time_for_something_has_a_name() {
        let t = all(r#"{"sessionUpdate":"tool_call","toolCallId":"1/a","title":"schedule_wakeup","name":"schedule_wakeup","kind":"other","status":"pending"}"#, true);
        assert_eq!(steps(&t[0], 0)[0].title, "准备定时触发");
        let t = all(r#"{"sessionUpdate":"tool_call","toolCallId":"1/a","title":"schedule_wakeup","name":"schedule_wakeup","kind":"other","status":"in_progress","rawInput":{"delay_seconds":60,"reason":"等编译"}}"#, true);
        assert_eq!((steps(&t[0], 0)[0].title.as_str(), steps(&t[0], 0)[0].about.as_str()), ("定时触发", "等编译"));
    }
    #[test]
    fn packing_has_one_note() {
        let mut v = all("", true);
        v[0].from = From::Nobody;
        let mut on = |l: &str| { take(&mut v, &serde_json::from_str(l).unwrap(), true); let Part::Note { how, text, .. } = v[0].parts.last().unwrap() else { panic!() }; (v[0].parts.len(), *how, text.clone()) };
        assert_eq!(on(r#"{"sessionUpdate":"compaction_update","compactionId":"c1","status":"in_progress","_meta":{"litemiyu":{"trigger":"manual"}}}"#), (1, Tell::Busy, "正在压缩上下文".into()));
        assert_eq!(on(r#"{"sessionUpdate":"compaction_update","compactionId":"c1","status":"completed","_meta":{"litemiyu":{"before":45300,"after":1217}}}"#), (1, Tell::Packed, "上下文已压缩：45.3k → 1.2k token".into()));
        assert_eq!(on(r#"{"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"压缩好了"},"_meta":{"litemiyu":{"notice":{"command":"compact","result":"compacted"}}}}"#), (1, Tell::Packed, "压缩好了".into()));
    }
    #[test]
    fn numbers_as_people_write_them() {
        assert_eq!([12, 1230, 148_000, 2_100_000].map(count), ["12", "1.2k", "148k", "2.1M"]);
        assert_eq!(fail("密钥无效：HTTP 401: x", "auth"), Fail { class: "auth".into(), title: "密钥无效".into(), about: "HTTP 401: x".into() });
    }
    #[test]
    fn steps_take_as_long_as_they_did() {
        let took = |t: &Turn| if let Part::Steps { v, span: s, .. } = &t.parts[0] { span(v, *s) } else { panic!() };
        // Two calls of one request, and what was thought after them.
        let v = all(r#"
            {"sessionUpdate":"tool_call","toolCallId":"a","title":"x","kind":"execute","status":"in_progress","_meta":{"litemiyu":{"startedAt":1000,"turn":1}}}
            {"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed","_meta":{"litemiyu":{"startedAt":1000,"endedAt":3000,"tookMs":2000,"turn":1}}}
            {"sessionUpdate":"tool_call","toolCallId":"b","title":"x","kind":"execute","status":"in_progress","_meta":{"litemiyu":{"startedAt":1000,"turn":1}}}
            {"sessionUpdate":"tool_call_update","toolCallId":"b","status":"failed","content":[{"type":"content","content":{"type":"text","text":"The user interrupted the turn while the call was running. It may have been partly done.\n"}}],"_meta":{"litemiyu":{"startedAt":1000,"endedAt":5000,"tookMs":4000,"turn":1}}}
            {"sessionUpdate":"agent_thought_chunk","content":{"type":"text","text":"想"},"_meta":{"litemiyu":{"startedAt":5000,"endedAt":25000,"tookMs":20000,"turn":1}}}"#, false);
        assert_eq!((took(&v[0]), steps(&v[0], 0)[1].state), (24.0, State::Cut));
        // The wait for the first word after a command isn't one of them.
        let mut v = all(r#"
            {"sessionUpdate":"tool_call","toolCallId":"a","title":"x","kind":"execute","status":"in_progress"}
            {"sessionUpdate":"tool_call_update","toolCallId":"a","status":"completed"}"#, true);
        std::thread::sleep(std::time::Duration::from_millis(60));
        take(&mut v, &serde_json::json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "好"}}), true);
        assert!(took(&v[0]) < 0.05, "{}", took(&v[0]));
    }
}
