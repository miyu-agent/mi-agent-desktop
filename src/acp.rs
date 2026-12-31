//! The line to `mi acp`: one JSON message per line each way. What they mean is for others.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::words::tr;

/// What an answer says went wrong.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Fault { pub code: i64, pub text: String, pub data: Value }
impl Fault {
    fn of(e: &Value) -> Self { Fault { code: e["code"].as_i64().unwrap_or(0), text: e["message"].as_str().unwrap_or(tr("出错")).into(), data: e["data"].clone() } }
    /// The program ended before it could answer.
    pub fn gone() -> Self { Fault { code: 0, text: tr("mi 已退出").into(), data: Value::Null } }
}
#[derive(Debug)]
pub enum Heard { Answer(u64, Result<Value, Fault>), Told(String, Value), /** It ended. */ Gone }

/// What a line says. None when it's nothing for us, or asks for something nobody here can do.
fn hear(line: &str) -> Option<Heard> {
    let mut m: Value = serde_json::from_str(line).ok()?;
    match (m["id"].as_u64(), m["method"].as_str()) {
        (Some(id), None) => Some(Heard::Answer(id, if m["error"].is_object() { Err(Fault::of(&m["error"])) } else { Ok(m["result"].take()) })),
        (None, Some(k)) => { let k = k.to_owned(); Some(Heard::Told(k, m["params"].take())) }
        _ => None,
    }
}

/// `T` is what a question was about, and comes back with its answer.
pub struct Link<T> { child: Option<Child>, to: Option<mpsc::Sender<String>>, from: mpsc::Receiver<Heard>, next: u64, asked: HashMap<u64, T> }
impl<T> Link<T> {
    /// Starts it. `wake` is called from another thread whenever there's something to be heard. What it says on stderr goes into `log`.
    pub fn open(program: &str, log: Option<std::fs::File>, wake: impl Fn() + Send + 'static) -> Result<Self, String> {
        // What was put there by hand isn't found by programs that the desktop starts, on some systems.
        let own = qingqi::home().join(".local/bin").join(program);
        let known = program.contains('/') || std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(program).is_file()));
        let mut c = if !known && own.is_file() { Command::new(own) } else { Command::new(program) };
        c.arg("acp").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log.map_or_else(Stdio::null, Stdio::from));
        let mut child = c.spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { tr!("未找到程序 {}", program) } else { tr!("{} 无法启动：{}", program, e) })?;
        let (mut stdin, stdout) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        // It may be slow to read, and nobody here is to wait for that.
        let (to, lines) = mpsc::channel::<String>();
        std::thread::spawn(move || for l in lines { if stdin.write_all(l.as_bytes()).and_then(|()| stdin.flush()).is_err() { return; } });
        let (tx, from) = mpsc::channel();
        std::thread::spawn(move || {
            let (mut r, mut l) = (BufReader::new(stdout), Vec::new());
            loop {
                l.clear();
                if !r.read_until(b'\n', &mut l).is_ok_and(|n| n > 0) { break; }
                // A single huge one isn't to be paid for from then on.
                if let Some(h) = hear(&String::from_utf8_lossy(&l)) { if tx.send(h).is_err() { return; } wake(); }
                if l.capacity() > 1 << 20 { l = Vec::new(); }
            }
            if tx.send(Heard::Gone).is_ok() { wake(); }
        });
        Ok(Link { child: Some(child), to: Some(to), from, next: 0, asked: HashMap::new() })
    }
    fn say(&self, m: Value) { if let Some(t) = &self.to { t.send(m.to_string() + "\n").ok(); } }
    pub fn ask(&mut self, method: &str, params: Value, about: T) -> u64 {
        self.next += 1;
        self.asked.insert(self.next, about);
        self.say(json!({"jsonrpc": "2.0", "id": self.next, "method": method, "params": params}));
        self.next
    }
    /// The number of what was asked last.
    pub fn last(&self) -> u64 { self.next }
    pub fn tell(&self, method: &str, params: Value) { self.say(json!({"jsonrpc": "2.0", "method": method, "params": params})); }
    pub fn next(&self) -> Option<Heard> { self.from.try_recv().ok() }
    pub fn about(&mut self, id: u64) -> Option<T> { self.asked.remove(&id) }
    /// All questions that won't be answered any more.
    pub fn left(&mut self) -> Vec<T> { self.asked.drain().map(|a| a.1).collect() }
    /// Lets it finish: it stops what it's doing, and keeps what there is. Takes no longer than this.
    pub fn close(&mut self, most: Duration) {
        self.to = None;
        if let Some(c) = self.child.take() { end(c, most); }
    }
}
/// One that's let go of ends too, and nobody waits for it here.
impl<T> Drop for Link<T> { fn drop(&mut self) { self.to = None; if let Some(c) = self.child.take() { std::thread::spawn(move || end(c, Duration::from_secs(31))); } } }
fn end(mut c: Child, most: Duration) {
    let end = Instant::now() + most;
    while c.try_wait().is_ok_and(|s| s.is_none()) {
        if Instant::now() > end { c.kill().ok(); c.wait().ok(); return; }
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lines_are_told_apart() {
        assert!(matches!(hear(r#"{"jsonrpc":"2.0","id":3,"result":{"a":1}}"#), Some(Heard::Answer(3, Ok(v))) if v["a"] == 1));
        assert!(matches!(hear(r#"{"jsonrpc":"2.0","id":3,"error":{"code":-32603,"message":"未设置模型"}}"#), Some(Heard::Answer(3, Err(f))) if f.text == "未设置模型" && f.data.is_null()));
        assert!(matches!(hear(r#"{"jsonrpc":"2.0","method":"session/update","params":{"b":2}}"#), Some(Heard::Told(m, p)) if m == "session/update" && p["b"] == 2));
        assert!(hear("nonsense").is_none() && hear(r#"{"id":null,"error":{}}"#).is_none() && hear(r#"{"id":1,"method":"x"}"#).is_none());
    }
    #[test]
    fn a_program_that_is_not_there_is_said() { assert_eq!(Link::<()>::open("/no/such", None, || {}).err().unwrap(), "未找到程序 /no/such"); }
    #[test]
    fn talks_to_a_program_and_ends_it() {
        let dir = std::env::temp_dir().join(format!("lmd-acp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("echo");
        // Written by another program, as one that's started here meanwhile would hold it open for writing, and then it can't be run.
        let made = std::process::Command::new("sh").args(["-c", "cat > \"$0\" && chmod +x \"$0\""]).arg(&p).stdin(std::process::Stdio::piped()).spawn().and_then(|mut c| { std::io::Write::write_all(&mut c.stdin.take().unwrap(), b"#!/bin/sh\nread l; echo '{\"id\":1,\"result\":7}'; while read l; do :; done; sleep 0.05\n")?; c.wait() });
        assert!(made.unwrap().success());
        let mut l = Link::open(p.to_str().unwrap(), None, || {}).unwrap();
        assert_eq!(l.ask("x", json!({}), "mine"), 1);
        assert!(matches!(l.from.recv().unwrap(), Heard::Answer(1, Ok(v)) if v == 7));
        assert_eq!((l.about(1), l.about(1)), (Some("mine"), None));
        l.ask("y", json!({}), "left");
        l.close(Duration::from_secs(5));
        assert!(matches!(l.from.recv().unwrap(), Heard::Gone));
        assert_eq!(l.left(), ["left"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
