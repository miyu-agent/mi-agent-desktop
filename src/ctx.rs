//! What's in the context of a session: its parts in the order they're sent, about how much each of them takes, and the texts in it.
//! mi tells the whole request if it can. If it can't, the session's log is read, which has all but what mi itself says, and that's said to be missing.

use std::collections::HashSet;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};

use qingqi::el::{self, Color, col, row};
use serde_json::Value;

use crate::app::{App, Do};
use crate::look::a;
use crate::say::{SEP, context, count, shares, tenths};
use crate::signs::Sign;
use crate::talk::{From, Kind, Part, State, Tell, Turn};
use crate::view::El;
use crate::words::{tr, tr_as, zh};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum Sort { Prompt, Tools, Past, User, Say, Think, Run, View, Tool, Note, Picture, /** What nobody has told us. */ Rest }
const SORTS: [Sort; 11] = [Sort::Prompt, Sort::Tools, Sort::Past, Sort::User, Sort::Say, Sort::Think, Sort::Run, Sort::View, Sort::Tool, Sort::Note, Sort::Picture];
impl Sort {
    pub fn name(self) -> &'static str { tr_as(match self { Sort::Prompt => zh!("提示词"), Sort::Tools => zh!("工具说明"), Sort::Past => zh!("压缩后的历史"), Sort::User => zh!("你的消息"), Sort::Say => zh!("回答"), Sort::Think => zh!("思考"), Sort::Run => zh!("执行命令"), Sort::View => zh!("查看"), Sort::Tool => zh!("其他工具"), Sort::Note => zh!("自动附带的信息"), Sort::Picture => zh!("图片"), Sort::Rest => zh!("未列出的部分") }, "kind") }
    pub fn sign(self) -> Sign { match self { Sort::Prompt => Sign::Paper, Sort::Tools => Sign::Wrench, Sort::Past => Sign::Zip, Sort::User => Sign::Person, Sort::Say => Sign::Chats, Sort::Think => Sign::Atom, Sort::Run => Sign::Shell, Sort::View => Sign::Eye, Sort::Tool => Sign::Wrench, Sort::Note => Sign::Info, Sort::Picture => Sign::Pic, Sort::Rest => Sign::More } }
    /// Far enough from each other, on a dark ground and on a light one.
    pub fn colour(self, dark: bool) -> Color {
        let (d, l) = match self {
            Sort::Prompt => (0x9aa5b8, 0x64748b), Sort::Tools => (0x6b7a90, 0x94a3b8), Sort::Past => (0xb98a63, 0x92613a), Sort::User => (0x62aef5, 0x2f7fd1), Sort::Say => (0x5bc894, 0x1f9d63), Sort::Think => (0xb896f2, 0x8457d6),
            Sort::Run => (0xefa75a, 0xd07a1c), Sort::View => (0x4cc3cc, 0x12909b), Sort::Tool => (0xe5819f, 0xcc4a70), Sort::Note => (0xcdbb62, 0xa08a1e), Sort::Picture => (0xd886d4, 0xb347ae), Sort::Rest => (0x6d747d, 0xa7aeb8),
        };
        let c = if dark { d } else { l };
        [(c >> 16) as u8, (c >> 8) as u8, c as u8, 255]
    }
}
/// What a text is, in the part that it's in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Of { /** All there is. */ Text, /** What a tool is for, and what it takes. */ About, Takes, /** What one was called with, what came of it, and what went wrong. */ In, Out, Bad }
impl Of { pub fn name(self) -> &'static str { match self { Of::Text => "", Of::About => tr("说明"), Of::Takes => tr("参数"), Of::In => tr_as("输入", "part"), Of::Out => tr_as("输出", "part"), Of::Bad => tr_as("错误", "part") } } }
/// One thing in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Bit { pub sort: Sort, pub name: String, /** Where it is in the request, or in the log. */ pub at: String, pub text: Vec<(Of, String)>, /** Pictures that come with it. */ pub pics: Vec<PathBuf>, pub tokens: u64, /** So many tokens are before it. */ pub before: u64 }
#[derive(Clone, Debug, PartialEq)]
pub struct Context { pub of: String, pub bits: Vec<Bit>, pub all: u64, /** What isn't told, and how much that is, if that can be said: all of it is at the beginning. */ pub lack: Option<(String, u64)> }

fn s(v: &Value) -> &str { v.as_str().unwrap_or_default() }
/// The beginning of a text, for a list.
fn line(t: &str) -> String { t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default().chars().take(120).collect() }
/// About how many tokens it is.
pub fn weigh(t: &str) -> f64 { let ascii = t.bytes().filter(u8::is_ascii).count(); ascii as f64 / 3.9 + (t.chars().count() - ascii) as f64 * 0.75 }
fn pretty(v: &Value) -> String { serde_json::to_string_pretty(v).unwrap_or_default() }
/// What's written as JSON, one thing a line, in the order it's in. As it is if it isn't JSON.
fn laid(t: &str) -> String {
    if serde_json::from_str::<Value>(t).is_err() { return t.into(); }
    let (mut out, mut deep, mut quoted, mut skip) = (String::with_capacity(t.len() * 5 / 4), 0usize, false, false);
    let mut c = t.trim().chars().peekable();
    let feed = |out: &mut String, deep: usize| { out.push('\n'); for _ in 0..deep { *out += "  "; } };
    while let Some(x) = c.next() {
        if quoted { out.push(x); if skip { skip = false; } else if x == '\\' { skip = true; } else if x == '"' { quoted = false; } continue; }
        match x {
            '"' => { quoted = true; out.push(x); }
            '{' | '[' => {
                out.push(x);
                while c.peek().is_some_and(|n| n.is_whitespace()) { c.next(); }
                if let Some(e) = c.next_if(|n| matches!(n, '}' | ']')) { out.push(e); } else { deep += 1; feed(&mut out, deep); }
            }
            '}' | ']' => { deep = deep.saturating_sub(1); feed(&mut out, deep); out.push(x); }
            ',' => { out.push(x); feed(&mut out, deep); }
            ':' => out += ": ",
            x if x.is_whitespace() => {}
            x => out.push(x),
        }
    }
    out
}
impl Bit {
    fn new(sort: Sort, name: impl Into<String>, at: &str, text: impl Into<String>) -> Self { Bit { sort, name: name.into(), at: at.into(), text: vec![(Of::Text, text.into())], pics: vec![], tokens: 0, before: 0 } }
    /// A text that's called by how it begins.
    fn of(sort: Sort, at: &str, t: &str) -> Self { Bit::new(sort, line(t), at, t.trim_matches('\n')) }
    fn picture(name: String, at: &str, file: Option<PathBuf>) -> Self { Bit { text: file.iter().map(|p| (Of::Text, p.display().to_string())).collect(), pics: file.into_iter().collect(), ..Bit::new(Sort::Picture, name, at, "") } }
    fn weight(&self) -> f64 { if self.sort == Sort::Picture { 1000.0 } else { self.text.iter().map(|t| weigh(&t.1)).sum::<f64>() + 6.0 } }
    pub fn called(&self) -> &str { if self.name.is_empty() { self.sort.name() } else { &self.name } }
    /// It's a tool that was called.
    pub fn is_call(&self) -> bool { self.text.iter().any(|t| t.0 == Of::In) }
    /// What it's shown under: 1 is the prompt, 2 the tools, and 3 the messages.
    pub fn group(&self) -> u8 { match self.sort { Sort::Prompt => 1, Sort::Tools => 2, _ => 3 } }
}

/// What mi puts around things that it tells the model, and what each of them is.
const TAGS: &[(&str, &str)] = &[("user", zh!("个人资料")), ("command-ended", zh!("后台命令结束")), ("scheduled-task", zh!("定时触发")), ("loop-wakeup", zh!("定时触发")), ("turn-ended", zh!("上一轮的结果")), ("session-message", zh!("其他会话的消息")), ("user-shell", zh!("你执行的命令")), ("subagent-report", zh!("子代理的报告")), ("subagent-message", zh!("子代理的消息")),
    ("skills-changed", zh!("技能变化")), ("memory", zh!("记忆")), ("tool-guide", zh!("工具用法")), ("image-description", zh!("图片描述")), ("reply-cut", zh!("回答被中断")), ("reply-empty", zh!("回答为空")), ("output-limit", zh!("达到输出上限")), ("log-damaged", zh!("记录损坏")), ("fork", zh!("派生的对话")),
    ("active-command", zh!("正在运行的任务")), ("active-subagent", zh!("正在运行的任务")), ("active-jobs", zh!("正在运行的任务")), ("active-wakeup", zh!("正在运行的任务")), ("active-loop", zh!("正在运行的任务")), ("conversation-checkpoint", zh!("压缩后的历史"))];
/// What it tells in single lines, by how they begin. Those that follow each other belong together.
const LINES: &[(&str, &str)] = &[("The local machine runs ", zh!("本机")), ("You run in ", zh!("本机")), ("<env ", zh!("环境")), ("<env/", zh!("环境")), ("<session id=", zh!("环境")), ("<model ", zh!("环境")), ("Need the result of a ", zh!("工具用法")), ("Before doing a job by hand", zh!("工具用法")), ("The user profile above no longer applies.", zh!("个人资料")), ("No skills are available now.", zh!("技能"))];
const SKILLS: &str = "Skills you can use, each with its instructions in the file:";
/// What comes before the words of the user: which of these it is, how far it goes, and whether that's a line of several.
fn told(t: &str) -> Option<(&'static str, usize, bool)> {
    let end = t.find('\n').unwrap_or(t.len());
    if let Some((_, name)) = LINES.iter().find(|(b, _)| t.starts_with(b)) { return Some((name, end, true)); }
    if t.starts_with(SKILLS) {
        let more: usize = t[end..].split_inclusive('\n').skip(1).take_while(|l| l.starts_with("- ") && l.trim_end().ends_with("SKILL.md)")).map(str::len).sum();
        return Some((zh!("技能"), (end + 1 + more).min(t.len()), false));
    }
    let (n, name) = TAGS.iter().find(|(n, _)| t.strip_prefix('<').and_then(|r| r.strip_prefix(n)).is_some_and(|r| r.starts_with([' ', '>', '/', '\n'])))?;
    let head = t.find('>')? + 1;
    if t[..head].ends_with("/>") { return Some((name, head, false)); }
    let close = format!("</{n}>");
    let end = t.find(&close)? + close.len();
    Some((if *n != "memory" { name } else if t[..head].contains("scope=\"all projects\"") { zh!("全局记忆") } else { zh!("项目记忆") }, end, false))
}
/// Takes off what mi has put before a message. The rest is what the user said.
fn notes<'a>(t: &'a str, at: &str, own: &HashSet<&str>, out: &mut Vec<Bit>) -> &'a str {
    let (mut rest, mut last) = (t.trim_start_matches('\n'), "");
    while !own.contains(rest.trim()) && let Some((name, end, single)) = told(rest) {
        let text = rest[..end].trim_end();
        match out.last_mut().filter(|_| single && last == name) {
            Some(b) => { let l = &mut b.text[0].1; *l += "\n"; *l += text; }
            None => out.push(Bit::new(if text.starts_with("<conversation-checkpoint") { Sort::Past } else { Sort::Note }, tr(name), at, text)),
        }
        last = if single { name } else { "" };
        rest = rest[end..].trim_start_matches('\n');
    }
    rest
}
fn words(t: &str, at: &str, out: &mut Vec<Bit>) { if !t.trim().is_empty() { out.push(Bit::of(Sort::User, at, t)); } }

/// What comes with a message: a text, or a list of texts and pictures.
fn pieces(v: &Value) -> (String, usize) {
    if let Some(t) = v.as_str() { return (t.into(), 0); }
    let (mut all, mut n) = (String::new(), 0);
    for p in v.as_array().into_iter().flatten() {
        match s(&p["type"]) { "text" | "input_text" | "output_text" => all += s(&p["text"]), "image_url" | "input_image" | "image" | "input_file" | "document" | "file" => n += 1, _ => {} }
    }
    (all, n)
}
/// A tool that was called: under which number, where it is by now, and the file it was about.
struct Call { id: String, i: usize, file: String }
/// Takes a request apart.
struct Taker<'a> { dir: &'a Path, own: HashSet<&'a str>, out: Vec<Bit>, calls: Vec<Call>, /** Calls whose pictures come later. */ waits: Vec<usize> }
/// What's said instead of a result that's only pictures, and before those.
const LATER: &str = "The tool returned only images or files";
const HERE: &str = "Images and files returned by the tool calls above.";
impl Taker<'_> {
    fn call(&mut self, id: &str, name: &str, args: &Value, at: &str) {
        let (v, raw) = match args { Value::String(t) => (serde_json::from_str(t).unwrap_or(Value::Null), laid(t)), v => (v.clone(), pretty(v)) };
        let of = |k: &str| s(&v[k]).to_owned();
        let (sort, title) = match name { "shell" => (Sort::Run, Some(of("description")).filter(|d| !d.trim().is_empty())), "view" => (Sort::View, Some(of("path"))), "schedule_wakeup" => (Sort::Tool, Some(tr("定时触发").into())), _ => (Sort::Tool, Some(name.into())) };
        // The title says what it's for already.
        let text = if name == "shell" && let Some(c) = v["command"].as_str() {
            let mut rest = v.clone();
            if let Some(o) = rest.as_object_mut() { o.remove("command"); if title.is_some() { o.remove("description"); } }
            if rest.as_object().is_some_and(|o| o.is_empty()) { c.to_owned() } else { format!("{}\n\n{}", c.trim_end(), pretty(&rest)) }
        } else { raw };
        self.calls.push(Call { id: id.into(), i: self.out.len(), file: if name == "view" { of("path") } else { String::new() } });
        self.out.push(Bit { text: vec![(Of::In, text)], ..Bit::new(sort, line(&title.unwrap_or_else(|| of("command"))), at, "") });
    }
    /// The result of a call goes to where it was called. `bad` is whether it went wrong, if that's said.
    fn result(&mut self, id: &str, t: &str, bad: Option<bool>, files: Vec<Option<PathBuf>>, at: &str) {
        let c = self.calls.iter().rposition(|c| c.id == id);
        let i = match c { Some(c) => self.calls[c].i, None => { self.out.push(Bit { text: vec![], ..Bit::new(Sort::Tool, tr("结果"), at, "") }); self.out.len() - 1 } };
        let (text, wrong) = outcome(t, bad);
        let b = &mut self.out[i];
        if !text.is_empty() || wrong.is_none() { b.text.push((Of::Out, text)); }
        if let Some(w) = wrong { b.text.push((Of::Bad, w)); }
        if files.is_empty() { if t.starts_with(LATER) && let Some(c) = c { self.waits.push(c); } return; }
        b.pics.extend(files.iter().flatten().cloned());
        let name = b.name.clone();
        for f in files { self.out.push(Bit::picture(called(&f).unwrap_or_else(|| name.clone()), at, f)); }
    }
    fn file(&self, c: usize) -> Option<PathBuf> { Some(&self.calls[c].file).filter(|f| !f.is_empty()).map(|f| self.dir.join(f)) }
    fn user(&mut self, v: &Value, at: &str) {
        let (mut all, mut n) = pieces(v);
        if all.starts_with(HERE) {
            let mut waits = std::mem::take(&mut self.waits);
            // Which of them is of which call is only known if each has one.
            if waits.len() != n { waits.clear(); }
            for c in waits { if let Some(f) = self.file(c) { let b = &mut self.out[self.calls[c].i]; b.pics.push(f.clone()); self.out.push(Bit::picture(called(&Some(f.clone())).unwrap_or_default(), at, Some(f))); n -= 1; } }
            for _ in 0..n { self.out.push(Bit::picture(String::new(), at, None)); }
            return words(&all[HERE.len()..], at, &mut self.out);
        }
        // A picture is announced by its name.
        let mut names = vec![];
        while let Some(i) = all.find("<image name=\"") && let Some(j) = all[i..].find('>').map(|j| i + j + 1) {
            let of = |k: &str| all[i..j].split_once(k).and_then(|r| r.1.split('"').next()).unwrap_or_default().to_owned();
            names.push((of(" name=\""), Some(of(" path=\"")).filter(|p| p.starts_with('/')).map(PathBuf::from)));
            all.replace_range(i..j, "");
        }
        let all = if names.is_empty() { all } else { all.replace("</image>", "") };
        let rest = notes(&all, at, &self.own, &mut self.out);
        words(rest, at, &mut self.out);
        let mut names = names.into_iter();
        for _ in 0..n { let (name, file) = names.next().unwrap_or_default(); self.out.push(Bit::picture(name, at, file)); }
    }
    /// All of it, from what mi would send.
    fn whole(mut self, v: &Value) -> Vec<Bit> {
        let r = &v["request"];
        let (named, list) = if r["messages"].is_array() { ("messages", &r["messages"]) } else { ("input", &r["input"]) };
        let list: Vec<&Value> = list.as_array().into_iter().flatten().collect();
        let is_prompt = |m: &Value| matches!(s(&m["role"]), "system" | "developer");
        // Each part of the prompt that's sent as such is one.
        for (v, at) in [(&r["system"], "system"), (&r["instructions"], "instructions")] {
            if let Some(v) = v.as_array() { for (i, p) in v.iter().enumerate() { if !s(&p["text"]).is_empty() { self.out.push(Bit::new(Sort::Prompt, "", &format!("{at}[{i}]"), s(&p["text"]).trim_matches('\n'))); } } }
            else if !s(v).is_empty() { self.out.push(Bit::new(Sort::Prompt, "", at, s(v).trim_matches('\n'))); }
        }
        for (i, m) in list.iter().enumerate().filter(|m| is_prompt(m.1)) { let t = pieces(&m["content"]).0; if !t.is_empty() { self.out.push(Bit::new(Sort::Prompt, "", &format!("{named}[{i}]"), t.trim_matches('\n'))); } }
        // Several of them are told apart by how they begin.
        if self.out.len() > 1 { for b in &mut self.out { b.name = line(&b.text[0].1); } }
        for (i, t) in r["tools"].as_array().into_iter().flatten().enumerate() {
            let f = if t["function"].is_object() { &t["function"] } else { t };
            let takes = if f["parameters"].is_null() { &f["input_schema"] } else { &f["parameters"] };
            self.out.push(Bit { text: [(Of::About, s(&f["description"]).to_owned()), (Of::Takes, if takes.is_null() { String::new() } else { pretty(takes) })].into_iter().filter(|t| !t.1.is_empty()).collect(), ..Bit::new(Sort::Tools, s(&f["name"]), &format!("tools[{i}]"), "") });
        }
        for (i, m) in list.into_iter().enumerate().filter(|m| !is_prompt(m.1)) {
            let at = &format!("{named}[{i}]")[..];
            match (s(&m["role"]), s(&m["type"])) {
                ("tool", _) => { let (t, n) = pieces(&m["content"]); self.returned(s(&m["tool_call_id"]), &t, None, n, at); }
                (_, "function_call") => self.call(s(&m["call_id"]), s(&m["name"]), &m["arguments"], at),
                (_, "function_call_output") => { let (t, n) = pieces(&m["output"]); self.returned(s(&m["call_id"]), &t, None, n, at); }
                (_, "reasoning") => { let mut t: Vec<&str> = m["summary"].as_array().into_iter().chain(m["content"].as_array()).flatten().map(|p| s(&p["text"])).collect(); if t.concat().is_empty() { t = vec![s(&m["encrypted_content"])]; } self.think(&t.join("\n\n"), at); }
                ("assistant", _) => {
                    self.think(&[s(&m["reasoning_content"]), s(&m["reasoning"])].concat(), at);
                    for p in m["content"].as_array().into_iter().flatten() {
                        match s(&p["type"]) { "thinking" | "redacted_thinking" => self.think(&[s(&p["thinking"]), s(&p["data"])].concat(), at), "tool_use" => self.call(s(&p["id"]), s(&p["name"]), &p["input"], at), "text" | "output_text" => self.answer(s(&p["text"]), at), _ => {} }
                    }
                    if let Some(t) = m["content"].as_str() { self.answer(t, at); }
                    for c in m["tool_calls"].as_array().into_iter().flatten() { self.call(s(&c["id"]), s(&c["function"]["name"]), &c["function"]["arguments"], at); }
                }
                _ => {
                    for p in m["content"].as_array().into_iter().flatten().filter(|p| s(&p["type"]) == "tool_result") { let (t, n) = pieces(&p["content"]); self.returned(s(&p["tool_use_id"]), &t, p["is_error"].as_bool(), n, at); }
                    self.user(&m["content"], at);
                }
            }
        }
        self.apart()
    }
    /// A result that has its pictures with it.
    fn returned(&mut self, id: &str, t: &str, bad: Option<bool>, n: usize, at: &str) {
        let file = self.calls.iter().rposition(|c| c.id == id).and_then(|c| self.file(c)).filter(|_| n == 1);
        self.result(id, t, bad, vec![file; n], at);
    }
    fn think(&mut self, t: &str, at: &str) { if !t.trim().is_empty() { self.out.push(Bit::of(Sort::Think, at, t)); } }
    fn answer(&mut self, t: &str, at: &str) { if !t.trim().is_empty() { self.out.push(Bit::of(Sort::Say, at, t)); } }
    /// Something else may stand before the first words of the user, if that mi is newer than this. What those are is known from the conversation.
    fn apart(mut self) -> Vec<Bit> {
        let Some(i) = self.out.iter().position(|b| b.sort == Sort::User) else { return self.out };
        let t = self.out[i].text[0].1.clone();
        // The longest, as one may end like another.
        if !self.own.contains(t.trim()) && let Some(o) = self.own.iter().filter(|o| t.ends_with(**o)).max_by_key(|o| o.len()) {
            let at = self.out[i].at.clone();
            self.out[i] = Bit::new(Sort::Note, tr("mi 的说明"), &at, t[..t.len() - o.len()].trim());
            self.out.insert(i + 1, Bit::of(Sort::User, &at, o));
        }
        self.out
    }
    /// One line of the log.
    fn logged(&mut self, v: &Value, at: &str) {
        let files = || -> Vec<Option<PathBuf>> { v["images"].as_array().into_iter().flatten().map(|p| Some(s(&p["path"])).filter(|p| p.starts_with('/')).map(PathBuf::from)).collect() };
        match s(&v["k"]) {
            "user" => {
                let rest = notes(s(&v["context"]), at, &self.own, &mut self.out);
                if !rest.trim().is_empty() { self.out.push(Bit::new(Sort::Note, tr("mi 的说明"), at, rest.trim())); }
                words(s(&v["text"]), at, &mut self.out);
                for (f, p) in files().into_iter().zip(v["images"].as_array().into_iter().flatten()) { self.out.push(Bit::picture(s(&p["name"]).into(), at, f)); }
            }
            "assistant" => {
                self.think(s(&v["reasoning"]), at);
                self.answer(s(&v["text"]), at);
                for c in v["calls"].as_array().into_iter().flatten() { self.call(s(&c["id"]), s(&c["name"]), &c["args"], at); }
            }
            "tool" => { let f = files(); self.result(s(&v["id"]), s(&v["output"]), v["ok"].as_bool().map(|b| !b), f, at) }
            _ => {}
        }
    }
}
fn called(f: &Option<PathBuf>) -> Option<String> { Some(f.as_ref()?.file_name()?.to_string_lossy().into_owned()) }
/// What a tool wrote, and what went wrong: mi says that in a last line when a command ends badly.
fn outcome(t: &str, bad: Option<bool>) -> (String, Option<String>) {
    let t = t.trim_end();
    let (before, last) = t.rsplit_once('\n').unwrap_or(("", t));
    if bad != Some(false) && last.strip_prefix("Exit status ").is_some_and(|n| n.parse::<i32>().is_ok()) { return (before.trim_end().into(), Some(last.into())); }
    if bad == Some(true) || bad.is_none() && t.starts_with("There is no file or directory at ") { return (String::new(), Some(t.into())); }
    (t.into(), None)
}

/// What's in the log of a session that would still be sent, and whether there's a history that isn't written there. None if it can't be read.
fn logged(f: impl Read, mut t: Taker) -> Option<(Vec<Bit>, bool)> {
    let mut f = BufReader::with_capacity(1 << 16, f);
    // Most of it may have been packed away since, so it's only read once it's known what still counts.
    let (mut kept, mut l, mut listed) = (Vec::<(u64, Vec<u8>)>::new(), vec![], false);
    let is_pack = |l: &[u8]| l.starts_with(b"{\"k\":\"compact\"");
    for row in 0u64.. {
        l.clear();
        if f.read_until(b'\n', &mut l).ok()? == 0 { break; }
        let kind = l.strip_prefix(b"{\"k\":\"").and_then(|l| l.split(|b| *b == b'"').next()).unwrap_or_default();
        if !matches!(kind, b"user" | b"assistant" | b"tool" | b"compact" | b"withdraw" | b"revert") { continue; }
        // An old one, and it isn't known what was taken back.
        if kind == b"revert" { return None; }
        if !matches!(kind, b"compact" | b"withdraw") { kept.push((row, std::mem::take(&mut l))); continue; }
        let Ok(v) = serde_json::from_slice::<Value>(&l) else { continue };
        match kind {
            b"compact" => { let upto = v["upto"].as_u64()?; kept.retain(|k| k.0 >= upto && !is_pack(&k.1)); kept.insert(0, (row, std::mem::take(&mut l))); }
            _ => { let skip: Vec<(u64, u64)> = v["skip"].as_array()?.iter().filter_map(|p| Some((p[0].as_u64()?, p[1].as_u64()?))).collect(); if skip.len() != v["skip"].as_array()?.len() { return None; } kept.retain(|k| !skip.iter().any(|s| (s.0..s.1).contains(&k.0))); }
        }
    }
    for (row, l) in &kept {
        let Ok(v) = &serde_json::from_slice::<Value>(l) else { continue };
        let at = tr!("日志第 {} 行", row + 1);
        if v["k"] == "compact" {
            let past = s(&v["summary"]);
            if !past.is_empty() { t.out.push(Bit::new(Sort::Past, tr("压缩后的历史"), &at, past.trim())); } else if v["trigger"] != "clear" { listed = true; }
            notes(s(&v["context"]), &at, &t.own, &mut t.out);
        } else { t.logged(v, &at); }
    }
    Some((t.out, listed))
}
/// What's known of it from the conversation alone, since it was last packed.
fn guess(turns: &[Turn]) -> Vec<Bit> {
    let mut out = vec![];
    for t in turns {
        match &t.from {
            From::User { text, files } => {
                words(text, "", &mut out);
                for f in files { if f.picture { out.push(Bit::picture(f.said().into(), "", None)); } else { out.push(Bit::new(Sort::User, f.said(), "", "")); } }
            }
            From::Woke(v) => out.push(Bit::new(Sort::Note, v.first().map_or("", |s| s), "", v.join("\n"))),
            From::Nobody => {}
        }
        for p in &t.parts {
            match p {
                Part::Say(t) => out.push(Bit::of(Sort::Say, "", t)),
                Part::User(t, _) => out.push(Bit::of(Sort::User, "", t)),
                Part::Note { how: Tell::Packed, .. } => out.clear(),
                Part::Note { .. } => {}
                Part::Steps { v, .. } => for s in v {
                    let name = if s.about.is_empty() { s.name() } else { s.about.as_str() };
                    out.push(match s.kind { Kind::Think => Bit::of(Sort::Think, "", &s.text), k => Bit { text: vec![(Of::In, s.command.clone()), (if s.state == State::Failed { Of::Bad } else { Of::Out }, s.text.clone())], ..Bit::new(match k { Kind::Command => Sort::Run, Kind::View => Sort::View, _ => Sort::Tool }, if k == Kind::Command { line(s.name()) } else { name.to_owned() }, "", "") } });
                },
            }
        }
    }
    out
}
impl Context {
    /// `told` is the request if mi tells it, and `log` the session's log, if there is one. `dir` is where the session is.
    pub fn of(id: &str, told: Option<&Value>, turns: &[Turn], used: u64, dir: &Path, log: Option<impl Read>) -> Self {
        let own: HashSet<&str> = turns.iter().filter_map(|t| match &t.from { From::User { text, .. } => Some(text.trim()), _ => None }).filter(|t| !t.is_empty()).collect();
        let taker = || Taker { dir, own: own.clone(), out: vec![], calls: vec![], waits: vec![] };
        if let Some(bits) = told.map(|v| taker().whole(v)).filter(|b| !b.is_empty()) { return Context { of: id.into(), bits, all: 0, lack: None }.share(used); }
        let (bits, listed) = log.and_then(|f| logged(f, taker())).filter(|b| !b.0.is_empty()).unwrap_or_else(|| (guess(turns), false));
        let lack = if listed { tr("提示词、工具说明和压缩后的历史") } else { tr("提示词和工具说明") };
        Context { of: id.into(), bits, all: 0, lack: Some((lack.into(), 0)) }.share(used)
    }
    /// So many tokens there are in all, as the model has counted them. Each part is only an estimate, and together they're that.
    fn share(mut self, used: u64) -> Self {
        let sum: f64 = self.bits.iter().map(Bit::weight).sum();
        let by = if used == 0 || sum == 0.0 || self.lack.is_some() && sum <= used as f64 { 1.0 } else { used as f64 / sum };
        // That far off it's about something else, such as before the first answer.
        let by = if self.lack.is_none() && !(0.25..4.0).contains(&by) { 1.0 } else { by };
        for b in &mut self.bits { b.tokens = (b.weight() * by).round() as u64; }
        let own: u64 = self.bits.iter().map(|b| b.tokens).sum();
        // Where less was counted than what's known seems to be, nothing can be said of the rest.
        if let Some(l) = &mut self.lack && by == 1.0 { l.1 = used.saturating_sub(own); }
        let mut at = self.lack.as_ref().map_or(0, |l| l.1);
        for b in &mut self.bits { b.before = at; at += b.tokens; }
        self.all = at.max(1);
        self
    }
    /// How much there is of each sort, and how many, the most of all first.
    pub fn sums(&self) -> Vec<(Sort, u64, usize)> {
        let mut v: Vec<(Sort, u64, usize)> = self.lack.iter().filter(|l| l.1 > 0).map(|l| (Sort::Rest, l.1, 1)).chain(SORTS.iter().map(|s| { let v = self.bits.iter().filter(|b| b.sort == *s); (*s, v.clone().map(|b| b.tokens).sum(), v.count()) }).filter(|v| v.2 > 0)).collect();
        v.sort_by_key(|v| std::cmp::Reverse(v.1));
        v
    }
}
/// The log of a session, if it has one here.
pub fn log(id: &str) -> Option<std::fs::File> {
    if id.is_empty() || id.starts_with('.') || id.contains('/') { return None; }
    let p = crate::agent::home().join("data/sessions").join(id).join("log.jsonl");
    // Nothing that would keep us waiting.
    std::fs::File::open(&p).ok().filter(|f| f.metadata().is_ok_and(|m| m.is_file() && m.len() < 256 << 20))
}

/// It's all but time to pack it: a sixteenth of the way is left at most.
fn is_due(used: u64, size: u64, line: u64) -> bool { size > 0 && line > 0 && used * 1600 >= size * line * 15 }
/// What the bar shows of them, in so much room. Those that could hardly be seen are one at its end: which they are, and how much that is.
fn slices(sums: &[(Sort, u64, usize)], all: u64, room: f32) -> (Vec<(Sort, u64)>, (Vec<Sort>, u64)) {
    let (mut v, mut rest) = (vec![], (vec![], 0));
    for (s, n, _) in sums { if *n * 100 < all || (*n as f32 / all.max(1) as f32 * room) < 2.0 { rest.0.push(*s); rest.1 += n; } else { v.push((*s, *n)); } }
    (v, rest)
}

/// How wide each of these is in so much room, with one between two of them. None is too small to be seen, and the largest has less for that. What's nothing isn't there.
fn widths(v: &[u64], room: f32) -> Vec<f32> {
    const LEAST: f32 = 4.0;
    let (all, n) = (v.iter().sum::<u64>().max(1) as f32, v.iter().filter(|n| **n > 0).count());
    let room = room - n.saturating_sub(1) as f32;
    let mut out: Vec<f32> = v.iter().map(|n| if *n > 0 { (*n as f32 / all * room).max(LEAST) } else { 0.0 }).collect();
    if let Some(i) = (0..v.len()).max_by_key(|i| v[*i]) { out[i] -= (out.iter().sum::<f32>() - room).max(0.0); }
    out
}
/// So many tenths of a percent, and whether it's something all the same.
fn little(tenth: u64, n: u64) -> String { if tenth == 0 && n > 0 { "<0.1%".into() } else { tenths(tenth) + "%" } }

/// How far all of the page is from its sides. What lights up under the pointer reaches out as far as the second.
const SIDE: f32 = 14.0;
const OUT: f32 = 6.0;

impl App {
    /// What's in the context, at the right: how much room is left, what takes it, and what it has cost.
    pub fn context(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let Some(s) = self.desk.current() else { return col() };
        let u = &s.usage;
        let mut e = col().w_full().grow(1.0).key("shelf").px(OUT).pb(18.0).scroll(self.panel.scroll.at);
        let Some(c) = self.ctx.as_ref().filter(|c| c.of == s.id) else { return e.child(self.nothing(if u.used == 0 { tr("上下文为空") } else { tr("正在读取") }, None)); };
        let near = u.size > 0 && u.used * 800 >= u.size * u.line.unwrap_or(80) * 7;
        let used = if u.used > 0 { u.used } else { c.all };
        let idle = s.agent.is_none() && s.busy.is_none();
        let line = || row().w_full().px(SIDE - OUT);
        let room = w - SIDE * 2.0;
        e = e.child(line().pr(0.0).h(36.0).gap(8.0).center_y().child(row().key("ctx-all").hint(tr("总数由模型报告，各部分为估算值")).on_press(Do::Nothing).grow(1.0).child(self.t(context(used, u.size), if near || u.bad { t.warn } else { t.ink })))
            .child(row().key("raw").label(tr("明细")).hint(tr("按发送顺序查看各部分原文")).h(28.0).px(8.0).gap(6.0).radius(l.r6).center_y().hover(t.over).on_press(Do::Raw(0)).child(self.sign(Sign::Lines, 14.0, t.dim)).child(self.small(tr("明细"), t.dim))));
        // How full it is, and of what.
        let sums = c.sums();
        let of = u.size.max(used).max(1) as f32;
        let full = (used as f32 / of * room).clamp(4.0, room);
        let (big, (small, few)) = slices(&sums, c.all, full);
        let v: Vec<(Sort, u64, String)> = big.iter().map(|(s, n)| (*s, *n, s.name().to_owned())).chain((few > 0).then(|| (Sort::Rest, few, small.iter().map(|s| s.name()).collect::<Vec<_>>().join(tr("、"))))).collect();
        let by = (full - v.len().saturating_sub(1) as f32) / c.all as f32;
        // More than what's seen can be pointed at, and there's nothing between two of them.
        let (mut x, last) = (0.0, v.len().saturating_sub(1));
        let mut bar = row().h(8.0).w(room).radius(2.0).fill(t.soft).key("ctx-bar").children(v.into_iter().enumerate().map(|(i, (s, n, name))| {
            let (at, wide, l, r) = (x, n as f32 * by, if i > 0 { 0.5 } else { 0.0 }, if i < last { 0.5 } else { 0.0 });
            x += wide + 1.0;
            row().pin(Some(at - l), Some(-6.0), None, None).size(l + wide + r, 20.0).pl(l).center_y().key(format!("cb-{s:?}-{n}")).on_press(Do::Nothing).hint(tr!("{} 约 {}", name, count(n))).child(el::el().h(8.0).w(wide).radius(2.0).fill(s.colour(self.is_dark())))
        }));
        if let Some(p) = u.line.filter(|_| u.size > 0) { bar = bar.child(el::el().size(2.0, 14.0).pin(Some(p as f32 / 100.0 * room - 1.0), Some(-3.0), None, None).fill(a(t.ink, 0.55))); }
        e = e.child(line().child(bar));
        // Whether it's time to pack it.
        let left = u.line.filter(|_| u.size > 0).map(|p| match (u.size * p / 100).saturating_sub(used) { 0 => tr("发送下一条消息前自动压缩").into(), n => tr!("再使用 {} 后自动压缩", count(n)) });
        if let Some(left) = left {
            let mut r = line().h(32.0).center_y().child(self.small(left, if near { t.warn } else { t.dim }).grow(1.0));
            // mi counts both as one.
            if u.folds > 0 { r = r.key("ctx-folds").on_press(Do::Nothing).hint(tr!("已压缩或清空 {} 次", u.folds)); }
            e = e.child(r);
        }
        // What can be done about it. They stay where they are while it works, but can't be pressed.
        if s.agent.is_none() {
            let b = |label: &'static str, sign: Sign, key: &str, main: bool, act: Do| {
                let ink = if !idle { t.faint } else if main { t.on } else { t.ink };
                let b = row().key(key).label(label).h(l.h32).grow(1.0).gap(7.0).radius(l.r10).center().fill(if main && idle { t.accent } else { t.soft }).child(self.sign(sign, 14.0, ink)).child(self.t(label, ink));
                if !idle { b } else if main { b.hover(a(t.on, 0.08)).press(a(t.on, 0.15)).on_press(act) } else { b.hover(t.over).press(t.press).on_press(act) }
            };
            let due = is_due(used, u.size, u.line.unwrap_or(80));
            e = e.child(line().pt(2.0).pb(8.0).gap(8.0).child(b(tr_as("压缩上下文", "button"), Sign::Zip, "ctx-zip", due, Do::Order("/compact"))).child(b(tr_as("清空上下文", "button"), Sign::Bin, "ctx-clear", false, Do::Order("/clear"))));
        }
        // Each sort, and what there is of it. Numbers end at the same places.
        let cell = |w: f32, s: String| row().w(w).child(el::el().grow(1.0)).child(self.t(s, t.dim));
        // They're of the same as the number on top, and add up to it.
        let whole = if c.all.abs_diff(used) * 50 <= used { used } else { c.all };
        let parts = shares(&sums.iter().map(|s| s.1).collect::<Vec<_>>(), whole, if u.size > 0 { u.size } else { whole });
        for ((s, n, many), tenth) in sums.iter().zip(parts) {
            let mut r = row().key(format!("cs-{s:?}")).label(s.name()).w_full().h(l.h32).px(SIDE - OUT).gap(8.0).radius(l.r10).center_y()
                .child(el::el().size(8.0, 8.0).radius(2.5).fill(s.colour(self.is_dark()))).child(row().grow(1.0).gap(8.0).center_y().child(self.t(s.name(), t.ink)).children((*many > 1).then(|| self.t(many.to_string(), t.dim))))
                .child(row().child(cell(52.0, count(*n))).child(cell(56.0, little(tenth, *n))));
            r = if *s == Sort::Rest { r.on_press(Do::Nothing).hint(tr!("当前版本的 mi 未列出{}", c.lack.as_ref().map_or("", |l| &l.0))) } else { r.hover(t.over).on_press(Do::RawSort(*s)) };
            e = e.child(r);
        }
        // What all turns took, and what that was: read again from what the service had kept, new to it, and written by the model.
        let v = [u.cached.min(u.input), u.input.saturating_sub(u.cached), u.output];
        let whole: u64 = v.iter().sum();
        if whole > 0 || !u.cost.is_empty() {
            let all = [(!u.cost.is_empty()).then(|| u.cost.clone()), (whole > 0).then(|| tr!("{} token", count(u.total.max(whole))))].into_iter().flatten().collect::<Vec<_>>().join(SEP);
            e = e.child(line().pt(10.0).child(el::el().w(room).h(1.0).fill(t.line)))
                .child(line().pt(4.0).h(38.0).gap(12.0).center_y().child(self.small(tr("用量"), t.faint)).child(el::el().grow(1.0)).child(self.small(all, t.dim)));
        }
        if whole > 0 {
            // Shades of one colour, as those above stand for something else.
            let names = [tr("缓存命中"), tr("新的输入"), tr("输出")];
            let hot = self.hot.strip_prefix("cu-").or(self.hot.strip_prefix("cr-")).and_then(|k| k.parse::<usize>().ok());
            let shade = |i: usize| a(t.ink, [0.24, 0.56, 0.92][i]);
            let (mut x, wide) = (0.0, widths(&v, room));
            let last = v.iter().rposition(|n| *n > 0).unwrap_or(0);
            let bar = row().h(8.0).w(room).children((0..3).filter(|i| v[*i] > 0).map(|i| {
                let (at, l, r) = (x, if x > 0.0 { 0.5 } else { 0.0 }, if i < last { 0.5 } else { 0.0 });
                x += wide[i] + 1.0;
                row().pin(Some(at - l), Some(-6.0), None, None).size(l + wide[i] + r, 20.0).pl(l).center_y().key(format!("cu-{i}")).on_press(Do::Nothing).child(el::el().h(8.0).w(wide[i]).radius(2.0).fill(shade(i)).shown(if hot.is_some_and(|h| h != i) { 0.3 } else { 1.0 }))
            }).collect::<Vec<_>>());
            e = e.child(line().pt(2.0).pb(8.0).child(bar));
            for (i, tenth) in shares(&v, whole, whole).into_iter().enumerate() {
                e = e.child(row().key(format!("cr-{i}")).label(names[i]).w_full().h(l.h32).px(SIDE - OUT).gap(8.0).radius(l.r10).center_y().fill(if hot == Some(i) { t.over } else { [0; 4] }).on_press(Do::Nothing)
                    .child(el::el().size(8.0, 8.0).radius(2.5).fill(shade(i))).child(self.t(names[i], t.ink).grow(1.0)).child(row().child(cell(52.0, count(v[i]))).child(cell(56.0, little(tenth, v[i])))));
            }
        }
        e
    }
    /// Something over everything else, which is left by pressing beside it.
    pub fn shaded(&self, e: El) -> El { col().key("shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().fill(self.tone.shade).on_press(Do::No).child(e) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn seen(v: &[Bit]) -> Vec<String> {
        v.iter().map(|b| format!("{:?} {} @{} {}{}", b.sort, b.name, b.at, b.text.iter().map(|(o, t)| if *o == Of::Text { t.replace('\n', "↵") } else { format!("{o:?}={}", t.replace('\n', "↵")) }).collect::<Vec<_>>().join(" "), b.pics.iter().map(|p| format!(" [{}]", p.display())).collect::<String>())).collect()
    }
    const NO: Option<std::fs::File> = None;
    fn whole(v: &Value, turns: &[Turn]) -> Vec<Bit> { Context::of("a", Some(v), turns, 0, Path::new("/x"), NO).bits }
    fn from_log(l: &str) -> Context { Context::of("a", None, &[], 5000, Path::new("/x"), Some(l.as_bytes())) }

    #[test]
    fn a_request_is_taken_apart_for_every_kind_of_interface() {
        let tool = json!({"name": "shell", "description": "跑", "parameters": {}});
        let chat = json!({"driver": "openai-chat", "request": {"messages": [{"role": "system", "content": "你是"}, {"role": "user", "content": "<command-ended id=\"j1\">\n好\n</command-ended>\n<env cwd=\"/x\"/>\n看看 <env a>\n第二行"},
            {"role": "assistant", "reasoning_content": "想", "content": "先看", "tool_calls": [{"id": "a", "function": {"name": "shell", "arguments": "{\"command\":\"ls\",\"description\":\"列出\",\"timeout\":9}"}}, {"id": "b", "function": {"name": "view", "arguments": "{\"path\":\"图.png\"}"}}]},
            {"role": "tool", "tool_call_id": "b", "content": "The tool returned only images or files, in the next message.\n"}, {"role": "tool", "tool_call_id": "a", "content": "一\nExit status 2\n"}, {"role": "user", "content": [{"type": "text", "text": "Images and files returned by the tool calls above.\n"}, {"type": "image_url", "image_url": {"url": ""}}]},
            {"role": "user", "content": [{"type": "text", "text": "\n<image name=\"图片 1\" path=\"/a\">\n"}, {"type": "image_url", "image_url": {"url": ""}}, {"type": "text", "text": "</image>\n这张"}]}], "tools": [{"type": "function", "function": tool}]}});
        assert_eq!(seen(&whole(&chat, &[])), ["Prompt  @messages[0] 你是", "Tools shell @tools[0] About=跑 Takes={}", "Note 后台命令结束 @messages[1] <command-ended id=\"j1\">↵好↵</command-ended>", "Note 环境 @messages[1] <env cwd=\"/x\"/>", "User 看看 <env a> @messages[1] 看看 <env a>↵第二行",
            "Think 想 @messages[2] 想", "Say 先看 @messages[2] 先看", "Run 列出 @messages[2] In=ls↵↵{↵  \"timeout\": 9↵} Out=一 Bad=Exit status 2", "View 图.png @messages[2] In={↵  \"path\": \"图.png\"↵} Out=The tool returned only images or files, in the next message. [/x/图.png]", "Picture 图.png @messages[5] /x/图.png [/x/图.png]", "User 这张 @messages[6] 这张", "Picture 图片 1 @messages[6] /a [/a]"]);
        let responses = json!({"request": {"instructions": "你是", "input": [{"role": "user", "content": "看看"}, {"type": "reasoning", "summary": [{"text": "想"}], "encrypted_content": "密"}, {"type": "function_call", "call_id": "a", "name": "shell", "arguments": "{\"command\":\"ls\"}"}, {"type": "function_call_output", "call_id": "a", "output": [{"type": "input_text", "text": "一"}, {"type": "input_image", "image_url": ""}]}, {"role": "assistant", "content": "好"}], "tools": [tool]}});
        assert_eq!(seen(&whole(&responses, &[])), ["Prompt  @instructions 你是", "Tools shell @tools[0] About=跑 Takes={}", "User 看看 @input[0] 看看", "Think 想 @input[1] 想", "Run ls @input[2] In=ls Out=一", "Picture ls @input[3] ", "Say 好 @input[4] 好"]);
        let anthropic = json!({"request": {"system": [{"type": "text", "text": "你是"}, {"type": "text", "text": "# 规则\n先看"}], "messages": [{"role": "user", "content": [{"type": "text", "text": "<conversation-checkpoint>\n早\n</conversation-checkpoint>\n看看"}]}, {"role": "assistant", "content": [{"type": "thinking", "thinking": "想", "signature": "x"}, {"type": "tool_use", "id": "a", "name": "别的", "input": {"n": 1}}]}, {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "a", "is_error": true, "content": "不行"}, {"type": "text", "text": "接着"}]}], "tools": [{"name": "shell", "description": "跑", "input_schema": {}}]}});
        assert_eq!(seen(&whole(&anthropic, &[])), ["Prompt 你是 @system[0] 你是", "Prompt # 规则 @system[1] # 规则↵先看", "Tools shell @tools[0] About=跑 Takes={}", "Past 压缩后的历史 @messages[0] <conversation-checkpoint>↵早↵</conversation-checkpoint>", "User 看看 @messages[0] 看看", "Think 想 @messages[1] 想", "Tool 别的 @messages[1] In={↵  \"n\": 1↵} Bad=不行", "User 接着 @messages[2] 接着"]);
        let c = Context::of("a", Some(&chat), &[], 2000, Path::new("/x"), NO);
        assert!(c.lack.is_none() && c.all.abs_diff(2000) < 12, "{}", c.all);
        assert!(c.bits[0].before == 0 && c.bits.windows(2).all(|w| w[0].before + w[0].tokens == w[1].before));
    }
    const FACTS: &str = "The local machine runs Arch Linux.\nYou run in LiteMiyu 0.1.0.\n<user>\nname: 小林\n</user>\n<env time=\"x\"/>\n<session id=\"1\"/>\n<model name=\"m\"/>\nNeed the result of a background command or subagent? End your turn.\n\nBefore doing a job by hand: x\n<memory folder=\"/m\" scope=\"all projects\">\n- a\n</memory>\n<memory folder=\"/p\" project=\"/x\">\n- b\n</memory>\nSkills you can use, each with its instructions in the file:\n- one: does (/a/SKILL.md)\n\n";
    #[test]
    fn what_comes_along_is_known_and_the_words_of_the_user_are_theirs() {
        let of = |t: &str, turns: &[Turn]| whole(&json!({"request": {"messages": [{"role": "user", "content": t}]}}), turns).into_iter().map(|b| (b.name, b.text[0].1.lines().count())).collect::<Vec<_>>();
        let facts = [("本机", 2), ("个人资料", 3), ("环境", 3), ("工具用法", 2), ("全局记忆", 3), ("项目记忆", 3), ("技能", 2)].map(|(n, l)| (n.to_owned(), l));
        assert_eq!(of(&format!("{FACTS}- 改一改\n- 测试"), &[]), [&facts[..], &[("- 改一改".into(), 2)]].concat());
        // It has called itself something else before, and logs from then are still there.
        assert_eq!(of(&format!("{}- 改一改", FACTS.replace("mi 0.1.0", "mi 2027.1.1")), &[]), [&facts[..], &[("- 改一改".into(), 1)]].concat());
        // Something that isn't known here yet, but what the user said is.
        let mut turns = vec![];
        crate::talk::take(&mut turns, &json!({"sessionUpdate": "user_message_chunk", "content": {"type": "text", "text": "<env x> 是什么"}}), false);
        assert_eq!(of("New facts: 1\n<env x> 是什么", &turns), [("mi 的说明".to_owned(), 1), ("<env x> 是什么".to_owned(), 1)]);
        assert_eq!(of("<env x> 是什么", &turns), [("<env x> 是什么".to_owned(), 1)]);
        assert_eq!(of("<memory> 没有写完", &[]), [("<memory> 没有写完".to_owned(), 1)]);
    }
    #[test]
    fn the_log_has_what_the_request_would() {
        let l = |v: Value| { let mut o = v.as_object().unwrap().clone(); let k = o.remove("k").unwrap(); format!("{{\"k\":{k},{}\n", &Value::from(o).to_string()[1..]) };
        let first = [l(json!({"k": "user", "context": FACTS, "text": "早的"})), l(json!({"k": "assistant", "text": "好"})), "坏的一行\n".into(), l(json!({"k": "user", "text": "看图", "images": [{"name": "图片 1", "path": "/b/1"}]})),
            l(json!({"k": "assistant", "reasoning": "想", "calls": [{"id": "c", "name": "view", "args": "{\"path\":\"a.png\"}"}, {"id": "d", "name": "shell", "args": "{\"command\":\"x\"}"}]})), l(json!({"k": "tool", "id": "c", "ok": true, "output": "", "images": [{"path": "/x/a.png"}]})), l(json!({"k": "tool", "id": "d", "ok": false, "output": "没有\nExit status 1\n"}))].concat();
        let c = from_log(&first);
        assert_eq!(c.lack.as_ref().unwrap().0, "提示词和工具说明");
        assert_eq!(seen(&c.bits)[7..], ["User 早的 @日志第 1 行 早的", "Say 好 @日志第 2 行 好", "User 看图 @日志第 4 行 看图", "Picture 图片 1 @日志第 4 行 /b/1 [/b/1]", "Think 想 @日志第 5 行 想", "View a.png @日志第 5 行 In={↵  \"path\": \"a.png\"↵} Out= [/x/a.png]", "Run x @日志第 5 行 In=x Out=没有 Bad=Exit status 1", "Picture a.png @日志第 6 行 /x/a.png [/x/a.png]"]);
        // Once it's packed there's what was written down of it, what's told again, and what came after.
        let pack = |more: Value| { let mut v = json!({"k": "compact", "upto": 3, "context": "<env cwd=\"/x\"/>\n", "summary": ""}); v.as_object_mut().unwrap().extend(more.as_object().unwrap().clone()); format!("{first}{}", l(v)) };
        let names = |c: &Context| c.bits.iter().map(|b| b.name.clone()).collect::<Vec<_>>();
        let c = from_log(&pack(json!({"summary": "做了一半"})));
        assert_eq!(names(&c)[..3], ["压缩后的历史", "环境", "看图"]);
        let c = from_log(&pack(json!({"list": 1})));
        assert_eq!((c.lack.as_ref().unwrap().0.as_str(), &names(&c)[..2]), ("提示词、工具说明和压缩后的历史", &["环境".to_owned(), "看图".to_owned()][..]));
        let c = from_log(&pack(json!({"trigger": "clear", "upto": 7})));
        assert_eq!((c.lack.as_ref().unwrap().0.as_str(), names(&c)), ("提示词和工具说明", vec!["环境".to_owned()]));
        // What was taken back isn't sent.
        assert_eq!(names(&from_log(&format!("{first}{}", l(json!({"k": "withdraw", "skip": [[3, 7]]}))))).last().unwrap(), "好");
    }
    #[test]
    fn without_either_the_conversation_is_counted() {
        let mut turns = vec![];
        for (what, more) in [("user_message_chunk", "旧的"), ("agent_message_chunk", "好")] { crate::talk::take(&mut turns, &json!({"sessionUpdate": what, "content": {"type": "text", "text": more}}), false); }
        let of = |turns: &[Turn], used| Context::of("a", None, turns, used, Path::new("/x"), NO);
        let c = of(&turns, 1000);
        assert_eq!((c.all, c.bits.iter().map(|b| b.sort).collect::<Vec<_>>(), c.sums()[0].0), (1000, vec![Sort::User, Sort::Say], Sort::Rest));
        assert_eq!(c.bits[0].before, c.lack.as_ref().unwrap().1);
        // More was said than what's left of it, so all of it is less.
        let c = of(&turns, 7);
        assert!(c.all <= 8 && c.lack.as_ref().unwrap().1 == 0 && c.sums().len() == 2);
        assert_eq!(of(&[], 0).sums(), []);
    }
    #[test]
    fn the_bar_has_what_can_be_seen() {
        let v = [(Sort::Run, 900, 3), (Sort::Think, 82, 2), (Sort::User, 9, 1), (Sort::Prompt, 9, 1)];
        assert_eq!(slices(&v, 1000, 300.0), (vec![(Sort::Run, 900), (Sort::Think, 82)], (vec![Sort::User, Sort::Prompt], 18)));
        // In less room more of them go together.
        assert_eq!(slices(&v, 1000, 20.0).0, [(Sort::Run, 900)]);
        assert_eq!(slices(&[], 1, 20.0), (vec![], (vec![], 0)));
    }
    #[test]
    fn what_it_took_adds_up() {
        let said = |v: [u64; 3]| { let all = v.iter().sum(); shares(&v, all, all).into_iter().zip(v).map(|(t, n)| little(t, n)).collect::<Vec<_>>().join(" ") };
        assert_eq!(said([1_581_200, 92_100, 12_100]), "93.8% 5.5% 0.7%");
        assert_eq!(said([1, 1, 1]), "33.4% 33.3% 33.3%");
        // Hardly anything is still something, and nothing is nothing.
        assert_eq!((said([999_999_999, 0, 20]), said([0, 900, 100])), ("100% 0% <0.1%".into(), "0% 90% 10%".into()));
        for v in [[1_581_200, 92_100, 12_100], [999_999_999, 1, 20], [0, 5, 1], [0, 0, 7]] {
            let w = widths(&v, 262.0);
            let n = v.iter().filter(|n| **n > 0).count();
            assert!((w.iter().sum::<f32>() + n as f32 - 1.0 - 262.0).abs() < 0.01, "{w:?}");
            assert!(w.iter().zip(v).all(|(w, n)| if n > 0 { *w >= 4.0 } else { *w == 0.0 }), "{w:?}");
        }
    }
    #[test]
    fn it_is_due_shortly_before_it_is_packed() {
        assert!(!is_due(91_000, 128_000, 80) && is_due(96_000, 128_000, 80) && is_due(120_000, 128_000, 80));
        assert!(!is_due(18_000, 128_000, 16) && is_due(19_300, 128_000, 16));
        assert!(!is_due(9, 0, 80) && !is_due(120_000, 128_000, 0));
    }
    #[test]
    fn arguments_are_laid_out_in_their_order() {
        assert_eq!(laid(r#"{"b":[1, {"a":"x, {y}\\\""}],"c":{ },"d":[]}"#), "{\n  \"b\": [\n    1,\n    {\n      \"a\": \"x, {y}\\\\\\\"\"\n    }\n  ],\n  \"c\": {},\n  \"d\": []\n}");
        assert_eq!((laid("ls -l"), laid("")), ("ls -l".into(), String::new()));
    }
}
