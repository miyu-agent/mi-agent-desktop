//! Starting Chrome, and the line to it. It's asked and answers through two pipes that only it and this program have, so no other
//! program on this computer can get at it, as it could with a port.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

/// What everything that's still asked is answered with once Chrome isn't there any more.
pub const ENDED: &str = "the browser has ended";
type Answer = Result<Value, String>;
type Then = Box<dyn FnOnce(Answer) + Send>;
/// What Chrome says by itself.
pub enum Said { Told { session: String, method: String, params: Value }, /** A picture of a page, still as it came: whose, its number, the JPEG in letters, and what's said about it. */ Frame { session: String, n: i64, data: Vec<u8>, about: Value }, Gone }

/// Asks from any thread.
pub struct Cdp { to: Sender<Vec<u8>>, waits: Mutex<Option<HashMap<u64, (String, Then)>>>, next: AtomicU64 }
impl Cdp {
    fn put(&self, session: &str, method: &str, params: Value, then: Option<Then>) -> bool {
        let id = self.next.fetch_add(1, Relaxed) + 1;
        let mut m = json!({ "id": id, "method": method, "params": params });
        if !session.is_empty() { m["sessionId"] = session.into(); }
        if let Some(t) = then {
            let mut w = self.waits.lock().unwrap();
            match &mut *w { Some(w) => { w.insert(id, (session.into(), t)); } None => { drop(w); t(Err(ENDED.into())); return false; } }
        }
        let mut b = m.to_string().into_bytes();
        b.push(0);
        self.to.send(b).is_ok()
    }
    /// Without anybody caring what comes of it.
    pub fn tell(&self, session: &str, method: &str, params: Value) { self.put(session, method, params, None); }
    /// `f` runs on the thread that listens, so it must not wait for anything.
    pub fn then(&self, session: &str, method: &str, params: Value, f: impl FnOnce(Answer) + Send + 'static) { self.put(session, method, params, Some(Box::new(f))); }
    /// This tab isn't there any more, so nothing will come of what it was asked.
    pub fn leave(&self, session: &str) {
        let gone: Vec<Then> = self.waits.lock().unwrap().as_mut().map(|w| w.extract_if(|_, v| v.0 == session).map(|(_, v)| v.1).collect()).unwrap_or_default();
        for t in gone { t(Err("the tab was closed".into())); }
    }
    /// Waits for the answer.
    pub fn ask(&self, session: &str, method: &str, params: Value, most: Duration) -> Answer {
        let (a, b): (Sender<Answer>, Receiver<Answer>) = channel();
        self.then(session, method, params, move |r| { a.send(r).ok(); });
        b.recv_timeout(most).unwrap_or_else(|_| Err("the page doesn't answer".into()))
    }
    fn heard(&self, b: Vec<u8>, say: &impl Fn(Said)) {
        if let Some(f) = frame(&b) { return say(f); }
        let Ok(mut m) = serde_json::from_slice::<Value>(&b) else { return };
        drop(b);
        if let Some(id) = m["id"].as_u64() {
            let t = self.waits.lock().unwrap().as_mut().and_then(|w| w.remove(&id));
            if let Some((_, t)) = t { t(if m["error"].is_object() { Err(m["error"]["message"].as_str().unwrap_or("error").into()) } else { Ok(m["result"].take()) }); }
        } else if let Some(k) = m["method"].as_str() {
            if k == "Page.screencastFrame" && let Some(d) = m["params"]["data"].as_str() { return say(Said::Frame { session: m["sessionId"].as_str().unwrap_or_default().into(), n: m["params"]["sessionId"].as_i64().unwrap_or(0), about: m["params"]["metadata"].clone(), data: d.as_bytes().to_vec() }); }
            say(Said::Told { method: k.into(), session: m["sessionId"].as_str().unwrap_or_default().into(), params: m["params"].take() });
        }
    }
}

fn find(b: &[u8], what: &[u8]) -> Option<usize> { b.windows(what.len()).position(|w| w == what) }
/// Pictures are nearly all that comes, and long. Their letters are taken out without looking at each of them for what JSON may have there.
fn frame(b: &[u8]) -> Option<Said> {
    let head = &b[..b.len().min(200)];
    find(head, b"\"method\":\"Page.screencastFrame\"")?;
    let from = find(head, b"\"data\":\"")? + 8;
    let end = from + b[from..].iter().position(|c| *c == b'"')?;
    let rest = [&b[..from], &b[end..]].concat();
    let m: Value = serde_json::from_slice(&rest).ok()?;
    let p = &m["params"];
    Some(Said::Frame { session: m["sessionId"].as_str()?.into(), n: p["sessionId"].as_i64()?, about: p["metadata"].clone(), data: b[from..end].to_vec() })
}

fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
    let mut p = [0; 2];
    // SAFETY: the two are ours from here on.
    unsafe { if libc::pipe2(p.as_mut_ptr(), libc::O_CLOEXEC) != 0 { return Err(std::io::Error::last_os_error()); } Ok((OwnedFd::from_raw_fd(p[0]), OwnedFd::from_raw_fd(p[1]))) }
}

/// Starts it with those two pipes as 3 and 4. This thread has to live as long as it does, as the kernel ends it with this thread. `say` is called from another one.
pub fn start(program: &str, args: &[String], say: impl Fn(Said) + Send + 'static) -> Result<(Child, Arc<Cdp>, Arc<Mutex<String>>), String> {
    let wrong = |e: std::io::Error| e.to_string();
    let ((theirs, ours), (mine, its)) = (pipe().map_err(wrong)?, pipe().map_err(wrong)?);
    let mut c = Command::new(program);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    // It's never to show a window, whatever it's asked for.
    for k in ["WAYLAND_DISPLAY", "DISPLAY", "WAYLAND_SOCKET"] { c.env_remove(k); }
    let (r, w): (RawFd, RawFd) = (theirs.as_raw_fd(), its.as_raw_fd());
    let us = std::process::id();
    // SAFETY: only system calls, between fork and exec.
    unsafe {
        c.pre_exec(move || {
            let bad = || Err(std::io::Error::last_os_error());
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) != 0 { return bad(); }
            if libc::getppid() as u32 != us { return Err(std::io::ErrorKind::Interrupted.into()); }
            // Out of the way first, as either may be 3 or 4 itself.
            let (r, w) = (libc::fcntl(r, libc::F_DUPFD, 10), libc::fcntl(w, libc::F_DUPFD, 10));
            if r < 0 || w < 0 || libc::dup2(r, 3) < 0 || libc::dup2(w, 4) < 0 { return bad(); }
            libc::close(r); libc::close(w);
            // Not the terminal's, so that Ctrl+C there doesn't end it before us.
            libc::setsid();
            Ok(())
        });
    }
    let mut child = c.spawn().map_err(|e| format!("{program}: {e}"))?;
    drop((theirs, its));
    // What it says when it can't start.
    let words = Arc::new(Mutex::new(String::new()));
    if let Some(mut e) = child.stderr.take() {
        let words = words.clone();
        std::thread::spawn(move || { let mut b = [0; 4096]; while let Ok(n) = e.read(&mut b) && n > 0 { let mut w = words.lock().unwrap(); if w.len() < 8192 { w.push_str(&String::from_utf8_lossy(&b[..n])); } } });
    }
    let (to, lines) = channel::<Vec<u8>>();
    std::thread::spawn(move || { let mut f = std::fs::File::from(ours); for l in lines { if f.write_all(&l).is_err() { return; } } });
    let cdp = Arc::new(Cdp { to, waits: Mutex::new(Some(HashMap::new())), next: AtomicU64::new(0) });
    let hears = cdp.clone();
    std::thread::spawn(move || {
        let mut f = std::fs::File::from(mine);
        let (mut all, mut b) = (Vec::with_capacity(1 << 16), vec![0; 1 << 16]);
        while let Ok(n) = f.read(&mut b) && n > 0 {
            let mut part = &b[..n];
            while let Some(i) = part.iter().position(|c| *c == 0) {
                all.extend_from_slice(&part[..i]);
                part = &part[i + 1..];
                let next = Vec::with_capacity(all.len().min(1 << 20) + 1024);
                hears.heard(std::mem::replace(&mut all, next), &say);
            }
            all.extend_from_slice(part);
        }
        // Nobody waits for ever.
        let left = hears.waits.lock().unwrap().take();
        for (_, (_, t)) in left.into_iter().flatten() { t(Err(ENDED.into())); }
        say(Said::Gone);
    });
    Ok((child, cdp, words))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pictures_are_taken_out() {
        let m = br#"{"method":"Page.screencastFrame","params":{"data":"/9j/4AAQ+w==","metadata":{"deviceWidth":300},"sessionId":7},"sessionId":"AB"}"#;
        let Some(Said::Frame { session, n, data, about }) = frame(m) else { panic!() };
        assert_eq!((session.as_str(), n, &data[..], about["deviceWidth"].as_f64()), ("AB", 7, &b"/9j/4AAQ+w=="[..], Some(300.0)));
        // One that only talks of it isn't one.
        assert!(frame(br#"{"method":"Runtime.bindingCalled","params":{"payload":"\"method\":\"Page.screencastFrame\" \"data\":\"x\""}}"#).is_none());
        assert!(frame(br#"{"id":1,"result":{}}"#).is_none());
    }
}
