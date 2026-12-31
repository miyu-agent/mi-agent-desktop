//! The browser of the mi window. The window starts this once a page is to be shown, and it starts Chrome or Chromium without a window. Nothing of
//! either is there otherwise.
//!
//! What the window wants comes as lines of JSON, and what it's told goes out the same way. Frames are handed over in memory that both have. The AI gets at
//! the same pages through a socket that only this user can open. Once the window is gone, however that happened, this and Chrome end as well.

mod address;
mod browser;
mod cdp;
mod keys;
mod out;
mod pic;
mod screen;
mod shared;
mod tools;

use std::io::BufRead;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::net::UnixListener;
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use browser::{Browser, Ev, str};

fn main() {
    let arg = |i: usize| std::env::args().nth(i).unwrap_or_default();
    match arg(1).as_str() {
        "mcp" => tools::pass(&arg(2)),
        "serve" => {
            let out = out::Out::new(std::io::stdout());
            if let Err(e) = serve(arg(2).parse().unwrap_or(-1), arg(3).parse().ok(), &out) { out.say(&json!({ "failed": e })); std::process::exit(1); }
        }
        _ => { eprintln!("This belongs to mi-agent-desktop, which starts it by itself."); std::process::exit(2); }
    }
}

/// `frames` is the memory for them, and `calls` where the AI comes in.
fn serve(frames: i32, calls: Option<i32>, out: &out::Out) -> Result<(), String> {
    // Neither is for Chrome.
    for f in [Some(frames), calls].into_iter().flatten() { unsafe { libc::fcntl(f, libc::F_SETFD, libc::FD_CLOEXEC); } }
    let mut first = String::new();
    std::io::stdin().lock().read_line(&mut first).map_err(|e| e.to_string())?;
    let set: Value = serde_json::from_str(&first).map_err(|e| e.to_string())?;
    let home = std::path::PathBuf::from(str(&set["profile"]));
    std::fs::create_dir_all(&home).map_err(|e| format!("{}: {e}", home.display()))?;
    { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o700)).ok(); }
    // Chrome can't have what it knows twice. It's let go of when this ends. Windows from before the program had this name use the same folder, and know the file as this.
    let lock = std::fs::File::create(home.join("litemiyu.lock")).map_err(|e| e.to_string())?;
    // One that was just closed may still be on its way out.
    let until = Instant::now() + Duration::from_secs(4);
    while unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 { if Instant::now() > until { return Err("busy".into()); } std::thread::sleep(Duration::from_millis(40)); }

    let (to, from) = channel();
    let hears = to.clone();
    let (mut chrome, cdp, words) = cdp::start(&str(&set["program"]), &args(&set), move |s| { hears.send(Ev::Said(s)).ok(); })?;
    // It ends by itself, or is ended with us, and never stays behind.
    let end = |chrome: &mut std::process::Child, cdp: &cdp::Cdp| {
        cdp.tell("", "Browser.close", json!({}));
        let until = Instant::now() + Duration::from_secs(3);
        while Instant::now() < until { if !matches!(chrome.try_wait(), Ok(None)) { return; } std::thread::sleep(Duration::from_millis(15)); }
        chrome.kill().ok();
        chrome.wait().ok();
    };
    let r = (|| {
        let screen = screen::Screen::start(cdp.clone(), shared::Shared::open(frames)?, out.clone())?;
        let b = Arc::new(Browser::new(cdp.clone(), out.clone(), screen, &set, to.clone()));
        // Heard before anything else is asked, so that a window that goes meanwhile is noticed.
        std::thread::spawn({ let to = to.clone(); move || { for l in std::io::stdin().lock().lines() { let Ok(l) = l else { break }; if let Ok(v) = serde_json::from_str::<Value>(&l) && to.send(if v["do"] == "end" { Ev::End } else { Ev::Do(v) }).is_err() { return; } } to.send(Ev::End).ok(); } });
        let starts = b.clone();
        let said = out.clone();
        let done = to.clone();
        // It takes a moment, in which what comes is done already.
        std::thread::spawn(move || if let Err(e) = starts.begin() && e != cdp::ENDED { said.say(&json!({ "failed": e })); done.send(Ev::End).ok(); });
        if let Some(f) = calls {
            // SAFETY: handed to us for this.
            let l = unsafe { UnixListener::from_raw_fd(f) };
            l.set_nonblocking(false).ok();
            let (b, key) = (b.clone(), str(&set["key"]));
            std::thread::spawn(move || for s in l.incoming().flatten() { let (b, key) = (b.clone(), key.clone()); std::thread::spawn(move || tools::serve(&b, s, &key)); });
        }
        Ok::<_, String>(b.run(&from))
    })();
    end(&mut chrome, &cdp);
    drop(lock);
    if r? { return Ok(()); }
    // It wasn't asked to.
    let w = words.lock().unwrap().clone();
    Err(format!("ended {}", w.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().trim()))
}

fn args(set: &Value) -> Vec<String> {
    let n = |k: &str, or: f64| set[k].as_f64().filter(|n| *n > 0.0).unwrap_or(or);
    let k = n("k", 1.0);
    let mut v: Vec<String> = [
        "--headless=new", "--remote-debugging-pipe", "--no-first-run", "--no-default-browser-check",
        // There's nobody who could be asked by a window of its own.
        "--deny-permission-prompts", "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication",
        // The keyring may be locked, and Chrome would wait for it without a word.
        "--password-store=basic", "--disable-breakpad", "--disable-crash-reporter", "--hide-crash-restore-bubble",
    ].map(std::borrow::ToOwned::to_owned).into();
    v.push(format!("--user-data-dir={}", str(&set["profile"])));
    v.push(format!("--screen-info={{{}x{} devicePixelRatio={k}}}", (1920.0 * k).round(), (1200.0 * k).round()));
    v.push(format!("--window-size={},{}", n("w", 800.0).round(), n("h", 900.0).round()));
    if let Some(l) = set["language"].as_str().filter(|l| !l.is_empty()) { v.push(format!("--lang={l}")); }
    v.extend(set["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from)));
    v.push("about:blank".into());
    v
}
