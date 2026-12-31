//! The browser: its tabs, what's done in them by the user, and what they say. The AI does the same through `tools`.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::cdp::{Cdp, Said};
use crate::keys::{self, Key};
use crate::out::Out;
use crate::screen::{Pic, Screen};
use crate::address;

/// What runs beside each page, and the little that runs in it.
const PAGE: &str = include_str!("page.js");
const OWN: &str = include_str!("own.js");
/// The name of that world, and of what's called there to tell us something.
const WORLD: &str = "litemiyu";
const CALL: &str = "__lmd";
/// The quality of pictures while something moves. Once nothing does, one without any loss follows.
const QUALITY: u32 = 88;
/// How long nothing has to have moved for that. It's longer each time something moves again soon after.
const STILL: Duration = Duration::from_millis(220);
const STILLEST: Duration = Duration::from_secs(8);
/// A page nobody sees sleeps after this.
const SLEEP: Duration = Duration::from_secs(60);
/// How long something the page wants may come after what the user did.
const JUST: Duration = Duration::from_secs(5);
/// What the AI did is shown for this long.
const SHOWN: Duration = Duration::from_millis(1500);
/// Between two steps of a turn of the wheel.
const STEP: Duration = Duration::from_millis(12);
const SLOW: Duration = Duration::from_secs(10);

pub enum Ev { Said(Said), /** The window wants something. */ Do(Value), /** The window is gone, or doesn't want this any more. */ End, /** A picture without loss, and which frame it's of. */ Still(String, u64, f64, Vec<u8>), /** Chrome has taken in what the pointer or the wheel did. */ Moved, Rolled, /** The AI has done something, or is done. */ Acts }

#[derive(Clone, Debug, PartialEq)]
pub struct Asks { pub kind: String, pub text: String, pub preset: String }
/// A world that a script runs in: in which session, its number, and of which frame.
#[derive(Clone, Debug, PartialEq)]
struct World { session: String, id: i64, frame: String }
#[derive(Default)]
pub struct Tab {
    pub id: u32, /** What Chrome calls it, which is also what its outermost frame is called. */ pub target: String, pub session: String, /** Of frames that have a process of their own. */ kids: Vec<String>, worlds: Vec<World>,
    pub title: String, pub url: String, /** Where it's going, which may be somewhere else entirely. */ goes: Option<String>, /** The world of the page itself: a name that no other ever has, and whose it is. */ pub main: Option<(String, String)>, pub loading: bool, back: Option<i64>, fwd: Option<i64>, pub crashed: bool, pub asks: Option<Asks>, /** What the page has written for its maker, and what went wrong. */ pub log: VecDeque<String>, /** So many times something else was loaded. */ pub loads: u64,
}
impl Tab { /** The world beside the page itself. */ pub fn top(&self) -> Option<i64> { self.worlds.iter().rev().find(|w| w.session == self.session && w.frame == self.target).map(|w| w.id) } }
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Fit { w: f64, h: f64, k: f64, z: f64 }
#[derive(Default)]
pub struct State {
    pub tabs: Vec<Tab>, pub on: u32, next: u32, fit: Fit, /** What it's drawn with now, as Chrome's screen has it. */ dense: f64, /** What Chrome calls its screen, or that it has none that can be changed. */ glass: Option<Option<String>>,
    dark: bool, sees: bool, /** Whose pictures come. */ casts: String, sleeps: bool, /** What's to be opened once there's a tab. */ wants: Option<String>, /** A tab that comes now is one to be looked at. */ front: bool, agent: String,
    /** Where text is written. */ writes: Option<World>, lists: Option<World>, /** The last time the user did something. */ user: Option<Instant>, frames: u64,
    /** What the AI does, and until when that's said. */ ai: Option<(String, Option<[f64; 2]>, Instant)>, pub halted: bool, pub acts: u32, /** The last time the AI has pressed something. */ pub hand: Option<Instant>, /** Where code of the AI runs. */ pub runs: Option<String>, downloads: Vec<(String, String, String)>, pub got: Vec<PathBuf>, search: String, last: String,
}
impl State {
    /// What the page does now comes from what the AI has pressed, and not the user.
    fn is_hers(&self) -> bool { self.hand.is_some_and(|h| h.elapsed() < Duration::from_secs(1) && self.user.is_none_or(|u| u < h)) }
    pub fn tab(&self) -> Option<&Tab> { self.tabs.iter().find(|t| t.id == self.on) }
    fn of(&mut self, session: &str) -> Option<&mut Tab> { self.tabs.iter_mut().find(|t| t.session == session || t.kids.iter().any(|k| k == session)) }
    /// How many of the page's points can be seen across.
    pub fn wide(&self) -> f64 { (self.fit.w / self.fit.z).round() }
    /// Whether a tab that comes of what's pressed next is one to be looked at.
    pub fn set_front(&mut self, on: bool) { self.front = on; }
}
pub struct Browser { pub cdp: Arc<Cdp>, pub s: Mutex<State>, pub out: Out, pub screen: Screen, /** Where this Chrome keeps what it knows, and where downloads go. */ home: PathBuf, downloads: PathBuf, pub to: Sender<Ev> }

/// Text that can be passed on and shown: nothing that isn't seen, and not too much of it.
pub fn clean(s: &str, most: usize) -> String {
    let s: String = s.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !c.is_control() && !matches!(*c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')).take(most + 1).collect();
    if s.chars().count() > most { s.chars().take(most).chain(['…']).collect() } else { s }
}
/// Like `clean`, with its lines kept.
pub fn lines(s: &str, most: usize) -> String { let mut v: String = s.split('\n').map(|l| clean(l, most)).collect::<Vec<_>>().join("\n"); if let Some((i, _)) = v.char_indices().nth(most) { v.truncate(i); v.push('…'); } v }
/// The name something is saved under: never a path, and never one that isn't seen.
pub fn file_name(s: &str) -> String {
    let s = clean(s, 400).replace(['/', '\\'], "_");
    let mut s = s.trim().trim_start_matches('.').to_owned();
    if s.len() > 200 { let end = Path::new(&s).extension().map(|e| format!(".{}", e.to_string_lossy())).filter(|e| e.len() < 20).unwrap_or_default(); let mut n = 200 - end.len(); while !s.is_char_boundary(n) { n -= 1; } s = format!("{}{end}", &s[..n]); }
    if s.is_empty() { "download".into() } else { s }
}
/// Puts a file there under a name that nothing has yet.
fn settle(from: &Path, dir: &Path, name: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    let p = Path::new(name);
    let (stem, end) = (p.file_stem().unwrap_or_default().to_string_lossy().into_owned(), p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default());
    for n in 0..10_000 {
        let to = dir.join(if n == 0 { name.to_owned() } else { format!("{stem} ({n}){end}") });
        // Whoever makes it has it, so nothing that's there is ever lost.
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&to) {
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
            Ok(mut f) => {
                let r = std::fs::rename(from, &to).or_else(|_| std::fs::File::open(from).and_then(|mut i| std::io::copy(&mut i, &mut f)).map(|_| { std::fs::remove_file(from).ok(); }));
                if let Err(e) = r { std::fs::remove_file(&to).ok(); return Err(e); }
                return Ok(to);
            }
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

impl Browser {
    pub fn new(cdp: Arc<Cdp>, out: Out, screen: Screen, set: &Value, to: Sender<Ev>) -> Self {
        let s = |k: &str| set[k].as_str().unwrap_or_default();
        let b = Browser { cdp, out, screen, home: s("profile").into(), downloads: s("downloads").into(), to, s: Mutex::new(State { dark: set["dark"] == true, search: s("search").into(), sees: true, halted: set["halted"] == true, ..State::default() }) };
        { let mut s = b.st(); s.fit = fit(set); s.dense = s.fit.k * s.fit.z; }
        b
    }
    pub fn st(&self) -> MutexGuard<'_, State> { self.s.lock().unwrap() }
    /// The first things Chrome is told. None if it never answers.
    pub fn begin(&self) -> Result<(), String> {
        let v = self.cdp.ask("", "Browser.getVersion", json!({}), Duration::from_secs(20))?;
        // It's one with a window as far as pages are concerned, as there's somebody who looks at it.
        self.st().agent = v["userAgent"].as_str().unwrap_or_default().replace("HeadlessChrome/", "Chrome/");
        let into = self.home.join("incoming");
        // What wasn't finished last time never will be.
        std::fs::remove_dir_all(&into).ok();
        std::fs::create_dir_all(&into).map_err(|e| e.to_string())?;
        self.cdp.tell("", "Browser.setDownloadBehavior", json!({ "behavior": "allowAndName", "downloadPath": into, "eventsEnabled": true }));
        self.cdp.ask("", "Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true }), Duration::from_secs(20))?;
        self.cdp.tell("", "Target.setDiscoverTargets", json!({ "discover": true }));
        self.out.say(&json!({ "up": v["product"] }));
        Ok(())
    }
    /// Does what comes until there's an end to it. False if that was Chrome's own.
    pub fn run(self: &Arc<Self>, from: &Receiver<Ev>) -> bool {
        let mut u = User::default();
        loop {
            let now = Instant::now();
            // Whatever else comes, what's due is done.
            if [u.still, u.roll, u.sleep, u.fade].into_iter().flatten().any(|t| t <= now) { self.due(&mut u, now); }
            let next = [u.still, u.roll, u.sleep, u.fade].into_iter().flatten().min();
            let e = match next { Some(t) => from.recv_timeout(t.saturating_duration_since(now)), None => from.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            match e {
                Ok(Ev::Said(Said::Gone)) => return false,
                Ok(Ev::End) | Err(RecvTimeoutError::Disconnected) => return true,
                Ok(Ev::Said(Said::Frame { session, n, data, about })) => self.frame(&mut u, session, n, data, &about),
                Ok(Ev::Said(Said::Told { session, method, params })) => self.told(&mut u, &session, &method, &params),
                Ok(Ev::Still(session, of, wide, data)) => { self.screen.put(Pic { session, n: None, data, wide, of }); }
                Ok(Ev::Moved) => { u.moves = false; if let Some(m) = u.next.take() { self.moved(&mut u, m); } }
                Ok(Ev::Rolled) => u.rolls = false,
                Ok(Ev::Acts) => { let s = self.st(); u.fade = s.ai.as_ref().map(|a| a.2); if s.acts == 0 && !s.sees && !s.sleeps { u.sleep = Some(Instant::now() + SLEEP); } drop(s); self.acting(); }
                Ok(Ev::Do(v)) => self.act(&mut u, &v),
                Err(RecvTimeoutError::Timeout) => self.due(&mut u, now.max(next.unwrap())),
            }
        }
    }
    fn due(&self, u: &mut User, t: Instant) {
        let past = |w: Option<Instant>| w.is_some_and(|w| w <= t);
        if past(u.still) { (u.still, u.sharp) = (None, Some(t)); self.sharpen(); }
        if past(u.roll) { u.roll = None; self.roll(u); }
        if past(u.sleep) { u.sleep = None; let mut s = self.st(); if !s.sees && s.acts == 0 && !s.sleeps { s.sleeps = true; if let Some(t) = s.tab() { self.cdp.tell(&t.session, "Page.setWebLifecycleState", json!({ "state": "frozen" })); } } }
        if past(u.fade) { u.fade = None; let mut s = self.st(); if s.acts == 0 && s.ai.as_ref().is_some_and(|a| a.2 <= t) { s.ai = None; } else { u.fade = Some(t + SHOWN); } drop(s); self.acting(); }
    }

    // ---------- Pictures ----------

    fn frame(&self, u: &mut User, session: String, n: i64, data: Vec<u8>, about: &Value) {
        let mut s = self.st();
        // From a page that isn't looked at any more.
        if s.casts != session { return self.cdp.tell(&session, "Page.screencastFrameAck", json!({ "sessionId": n })); }
        s.frames += 1;
        let of = s.frames;
        let wide = about["deviceWidth"].as_f64().filter(|w| *w > 0.0).unwrap_or((s.fit.w / s.fit.z).round());
        drop(s);
        if !self.screen.put(Pic { session, n: Some(n), data, wide, of }) { return; }
        let now = Instant::now();
        // What keeps moving isn't stopped for a better picture every time it takes a breath.
        u.wait = if u.sharp.take().is_some_and(|t| now - t < u.wait * 4) { (u.wait * 2).min(STILLEST) } else if u.wait > STILL && u.last.is_some_and(|l| now - l > u.wait) { u.wait / 2 } else { u.wait.max(STILL) };
        u.last = Some(now);
        u.still = Some(now + u.wait);
    }
    /// Asks for a picture without loss.
    fn sharpen(&self) {
        let s = self.st();
        if s.casts.is_empty() { return; }
        let (session, of, wide, to) = (s.casts.clone(), s.frames, (s.fit.w / s.fit.z).round(), self.to.clone());
        drop(s);
        self.cdp.then(&session.clone(), "Page.captureScreenshot", json!({ "format": "png", "optimizeForSpeed": true }), move |r| if let Ok(v) = r && let Some(d) = v["data"].as_str() { to.send(Ev::Still(session, of, wide, d.as_bytes().to_vec())).ok(); });
    }
    /// Has pictures come from the tab that's looked at, and from no other.
    fn cast(&self, s: &mut State) {
        let want = if s.sees && s.fit.w >= 1.0 { s.tab().filter(|t| !t.crashed).map(|t| t.session.clone()).unwrap_or_default() } else { String::new() };
        if want == s.casts { return; }
        if !s.casts.is_empty() { self.cdp.tell(&s.casts, "Page.stopScreencast", json!({})); }
        self.screen.forget();
        s.frames += 1;
        s.casts = want;
        if s.casts.is_empty() { return; }
        self.cdp.tell(&s.casts, "Page.startScreencast", json!({ "format": "jpeg", "quality": QUALITY, "maxWidth": crate::shared::SIDE, "maxHeight": crate::shared::SIDE, "maxFramesInFlight": 2, "sendLastFrame": true }));
    }
    /// The page is as large as the room there is for it, with as many pixels as the screen has there. A larger page is one with less room and more pixels.
    fn size(&self, s: &mut State) {
        let f = s.fit;
        let Some(session) = s.tab().map(|t| t.session.clone()) else { return };
        if f.w < 1.0 || f.h < 1.0 { return; }
        let dense = f.k * f.z;
        if (dense - s.dense).abs() > 0.001 {
            match s.glass.clone() {
                None => {
                    // Asked for once. It's set as soon as its name is known.
                    s.glass = Some(None);
                    let to = self.to.clone();
                    self.cdp.then(&session, "Emulation.getScreenInfos", json!({}), move |r| { let id = r.ok().and_then(|v| v["screenInfos"][0]["id"].as_str().map(str::to_owned)); to.send(Ev::Do(json!({ "do": "glass", "id": id }))).ok(); });
                }
                Some(Some(id)) => {
                    s.dense = dense;
                    let to = self.to.clone();
                    self.cdp.then(&session, "Emulation.updateScreen", json!({ "screenId": id, "width": (1920.0 * f.k).round(), "height": (1200.0 * f.k).round(), "devicePixelRatio": dense }), move |r| if r.is_err() { to.send(Ev::Do(json!({ "do": "glass", "id": null }))).ok(); });
                }
                Some(None) => {}
            }
        }
        // Without such a screen the page has that many pixels all the same, but the pictures of what moves don't.
        let own = if (dense - s.dense).abs() > 0.001 && s.glass == Some(None) { dense } else { 0.0 };
        self.cdp.tell(&session, "Emulation.setDeviceMetricsOverride", json!({ "width": (f.w / f.z).round().max(1.0), "height": (f.h / f.z).round().max(1.0), "deviceScaleFactor": own, "mobile": false }));
    }

    // ---------- Tabs ----------

    fn attach(&self, session: &str, of: &str, p: &Value) {
        let (kind, t) = (p["targetInfo"]["type"].as_str().unwrap_or_default(), &p["targetInfo"]);
        let tell = |m: &str, v: Value| self.cdp.tell(session, m, v);
        if kind != "page" && kind != "iframe" {
            // Workers and the like go on by themselves.
            tell("Runtime.runIfWaitingForDebugger", json!({}));
            return self.cdp.tell(of, "Target.detachFromTarget", json!({ "sessionId": session }));
        }
        let mut s = self.st();
        for m in ["Page.enable", "Runtime.enable", "Log.enable"] { tell(m, json!({})); }
        tell("Runtime.addBinding", json!({ "name": CALL, "executionContextName": WORLD }));
        tell("Page.addScriptToEvaluateOnNewDocument", json!({ "source": PAGE, "worldName": WORLD, "runImmediately": true }));
        tell("Page.addScriptToEvaluateOnNewDocument", json!({ "source": OWN, "runImmediately": true }));
        tell("Target.setAutoAttach", json!({ "autoAttach": true, "waitForDebuggerOnStart": true, "flatten": true }));
        if !s.agent.is_empty() { tell("Emulation.setUserAgentOverride", json!({ "userAgent": s.agent })); }
        tell("Emulation.setEmulatedMedia", media(s.dark));
        if kind == "iframe" {
            if let Some(t) = s.of(of) { t.kids.push(session.into()); }
            return tell("Runtime.runIfWaitingForDebugger", json!({}));
        }
        tell("Page.setInterceptFileChooserDialog", json!({ "enabled": true }));
        tell("Emulation.setFocusEmulationEnabled", json!({ "enabled": true }));
        s.next += 1;
        let id = s.next;
        s.tabs.push(Tab { id, target: str(&t["targetId"]), session: session.into(), url: str(&t["url"]), title: clean(t["title"].as_str().unwrap_or_default(), 200), ..Tab::default() });
        // One that was opened behind the others with the middle button or Ctrl stays there.
        let front = s.on == 0 || std::mem::replace(&mut s.front, true);
        if front { self.turn(&mut s, id, false); }
        let wants = s.wants.take();
        drop(s);
        tell("Runtime.runIfWaitingForDebugger", json!({}));
        if let Some(u) = wants { self.go(session, &u); }
        self.tabs();
    }
    /// Looks at another tab.
    fn turn(&self, s: &mut State, id: u32, raise: bool) {
        s.on = id;
        (s.writes, s.lists) = (None, None);
        if let Some(t) = s.tab() && raise { self.cdp.tell(&t.session, "Page.bringToFront", json!({})); }
        self.size(s);
        self.cast(s);
        self.out.say(&json!({ "write": null, "asks": asks(s.tab()) }));
    }
    fn gone(&self, session: &str) {
        self.cdp.leave(session);
        let mut s = self.st();
        for t in &mut s.tabs { t.kids.retain(|k| k != session); t.worlds.retain(|w| w.session != session); }
        let Some(i) = s.tabs.iter().position(|t| t.session == session) else { return };
        let t = s.tabs.remove(i);
        if s.casts == session { s.casts.clear(); }
        if s.on == t.id { let next = s.tabs.get(i).or(s.tabs.last()).map_or(0, |t| t.id); self.turn(&mut s, next, true); }
        drop(s);
        self.tabs();
    }
    /// Says what tabs there are, if that's something new.
    fn tabs(&self) {
        let mut s = self.st();
        let v = json!({ "tabs": s.tabs.iter().map(|t| json!({ "id": t.id, "title": t.title, "url": t.goes.as_ref().unwrap_or(&t.url), "loading": t.loading, "crashed": t.crashed })).collect::<Vec<_>>(), "on": s.on, "back": s.tab().is_some_and(|t| t.back.is_some()), "fwd": s.tab().is_some_and(|t| t.fwd.is_some()), "zoom": s.fit.z });
        let l = v.to_string();
        if l != s.last { s.last = l; self.out.say(&v); }
    }
    /// Asks where the tab has been.
    fn past(&self, session: &str) {
        let (to, of) = (self.to.clone(), session.to_owned());
        self.cdp.then(session, "Page.getNavigationHistory", json!({}), move |r| if let Ok(v) = r { to.send(Ev::Do(json!({ "do": "past", "session": of, "v": v }))).ok(); });
    }
    pub fn go(&self, session: &str, url: &str) { self.cdp.tell(session, "Page.navigate", json!({ "url": url })); }
    /// Opens an address: in the tab that's looked at if there's nothing in it or `new` is off.
    pub fn open(&self, url: &str, new: bool) {
        let mut s = self.st();
        s.front = true;
        match s.tab() {
            None if s.tabs.is_empty() && s.next == 0 => s.wants = Some(url.into()),
            Some(t) if !new || t.url == "about:blank" && !t.loading && t.back.is_none() => { let to = t.session.clone(); drop(s); self.go(&to, url); }
            _ => { drop(s); self.cdp.tell("", "Target.createTarget", json!({ "url": url })); }
        }
    }
    pub fn step(&self, to: &str) -> bool {
        let s = self.st();
        let Some(t) = s.tab() else { return false };
        match to {
            "reload" if t.crashed => self.go(&t.session, &t.url),
            "reload" => self.cdp.tell(&t.session, "Page.reload", json!({})),
            "fresh" => self.cdp.tell(&t.session, "Page.reload", json!({ "ignoreCache": true })),
            "stop" => self.cdp.tell(&t.session, "Page.stopLoading", json!({})),
            _ => { let Some(e) = (if to == "back" { t.back } else { t.fwd }) else { return false }; self.cdp.tell(&t.session, "Page.navigateToHistoryEntry", json!({ "entryId": e })); }
        }
        true
    }
    pub fn answer(&self, yes: bool, text: Option<&str>) -> bool {
        let mut s = self.st();
        let on = s.on;
        let Some(t) = s.tabs.iter_mut().find(|t| t.id == on) else { return false };
        if t.asks.take().is_none() { return false; }
        self.cdp.tell(&t.session, "Page.handleJavaScriptDialog", match text { Some(x) => json!({ "accept": yes, "promptText": x }), None => json!({ "accept": yes }) });
        drop(s);
        self.out.say(&json!({ "asks": null }));
        true
    }
    pub fn show(&self, id: u32) -> bool { let mut s = self.st(); if !s.tabs.iter().any(|t| t.id == id) { return false; } if s.on != id { self.turn(&mut s, id, true); } drop(s); self.tabs(); true }
    pub fn close(&self, id: u32) -> bool { let s = self.st(); let Some(t) = s.tabs.iter().find(|t| t.id == id) else { return false }; self.cdp.tell("", "Target.closeTarget", json!({ "targetId": t.target })); true }

    // ---------- What Chrome says ----------

    fn told(self: &Arc<Self>, u: &mut User, session: &str, method: &str, p: &Value) {
        match method {
            "Target.attachedToTarget" => self.attach(p["sessionId"].as_str().unwrap_or_default(), session, p),
            "Target.detachedFromTarget" => self.gone(p["sessionId"].as_str().unwrap_or_default()),
            "Target.targetInfoChanged" => {
                let i = &p["targetInfo"];
                let mut s = self.st();
                let Some(t) = s.tabs.iter_mut().find(|t| Some(&*t.target) == i["targetId"].as_str()) else { return };
                t.goes = i["url"].as_str().filter(|u| *u != t.url).map(str::to_owned);
                t.title = clean(i["title"].as_str().unwrap_or_default(), 200);
                let of = t.session.clone();
                drop(s);
                self.past(&of);
                self.tabs();
            }
            "Target.targetCrashed" | "Inspector.targetCrashed" => {
                let mut s = self.st();
                let Some(t) = s.tabs.iter_mut().find(|t| t.session == session || Some(&*t.target) == p["targetId"].as_str()) else { return };
                (t.crashed, t.loading, t.asks) = (true, false, None);
                t.worlds.clear();
                self.cast(&mut s);
                drop(s);
                self.tabs();
            }
            "Page.frameStartedLoading" | "Page.frameStoppedLoading" => {
                let mut s = self.st();
                let Some(t) = s.of(session).filter(|t| Some(&*t.target) == p["frameId"].as_str()) else { return };
                t.loading = method == "Page.frameStartedLoading";
                if !t.loading { t.goes = None; }
                drop(s);
                self.tabs();
            }
            "Page.frameNavigated" if p["frame"]["parentId"].is_null() => {
                let mut s = self.st();
                let Some(t) = s.of(session).filter(|t| t.session == session) else { return };
                let f = &p["frame"];
                (t.url, t.goes) = (f["unreachableUrl"].as_str().or(f["url"].as_str()).unwrap_or_default().to_owned() + f["urlFragment"].as_str().unwrap_or_default(), None);
                let was = std::mem::take(&mut t.crashed);
                t.loads += 1;
                t.log.clear();
                (s.writes, s.lists) = (None, None);
                if was { self.cast(&mut s); }
                drop(s);
                self.out.say(&json!({ "write": null }));
                self.past(session);
                self.tabs();
            }
            "Page.navigatedWithinDocument" => {
                let mut s = self.st();
                let Some(t) = s.tabs.iter_mut().find(|t| t.session == session && Some(&*t.target) == p["frameId"].as_str()) else { return };
                (t.url, t.goes) = (str(&p["url"]), None);
                drop(s);
                self.past(session);
                self.tabs();
            }
            "Runtime.executionContextCreated" => {
                let c = &p["context"];
                let mut s = self.st();
                if c["auxData"]["isDefault"] == true && let Some(t) = s.tabs.iter_mut().find(|t| t.session == session && Some(&*t.target) == c["auxData"]["frameId"].as_str()) { t.main = Some((str(&c["uniqueId"]), str(&c["origin"]))); }
                if c["name"] == WORLD && let Some(t) = s.of(session) { t.worlds.push(World { session: session.into(), id: c["id"].as_i64().unwrap_or(0), frame: str(&c["auxData"]["frameId"]) }); }
            }
            "Runtime.executionContextDestroyed" => if let Some(t) = self.st().of(session) { t.worlds.retain(|w| w.session != session || Some(w.id) != p["executionContextId"].as_i64()); },
            "Runtime.executionContextsCleared" => if let Some(t) = self.st().of(session) { t.worlds.retain(|w| w.session != session); },
            "Runtime.bindingCalled" if p["name"] == CALL => if let Some(v) = p["payload"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()) { self.called(u, session, p["executionContextId"].as_i64().unwrap_or(0), v); },
            "Page.javascriptDialogOpening" => {
                let mut s = self.st();
                let Some(t) = s.of(session) else { return };
                t.asks = Some(Asks { kind: str(&p["type"]), text: lines(p["message"].as_str().unwrap_or_default(), 2000), preset: clean(p["defaultPrompt"].as_str().unwrap_or_default(), 2000) });
                let v = asks(s.tab());
                drop(s);
                self.out.say(&json!({ "asks": v }));
            }
            "Page.javascriptDialogClosed" => { let mut s = self.st(); if let Some(t) = s.of(session) { t.asks = None; } let v = asks(s.tab()); drop(s); self.out.say(&json!({ "asks": v })); }
            // Only the user says which files a page gets, whoever has pressed there.
            "Page.fileChooserOpened" => if let Some(n) = p["backendNodeId"].as_i64() { self.out.say(&json!({ "files": { "session": session, "node": n, "many": p["mode"] == "selectMultiple" } })); },
            "Browser.downloadWillBegin" => {
                let name = file_name(p["suggestedFilename"].as_str().unwrap_or_default());
                let url = str(&p["url"]);
                self.out.say(&json!({ "download": { "name": name, "from": address::host(&url), "state": "begins" } }));
                self.st().downloads.push((str(&p["guid"]), name, url));
            }
            "Browser.downloadProgress" if p["state"] != "inProgress" => {
                let id = str(&p["guid"]);
                let mut s = self.st();
                let Some(i) = s.downloads.iter().position(|d| d.0 == id) else { return };
                let (_, name, _) = s.downloads.remove(i);
                drop(s);
                let from = self.home.join("incoming").join(file_name(&id));
                if p["state"] != "completed" { std::fs::remove_file(&from).ok(); return self.out.say(&json!({ "download": { "name": name, "state": "failed" } })); }
                match settle(&from, &self.downloads, &name) {
                    Ok(to) => { self.out.say(&json!({ "download": { "name": to.file_name().unwrap_or_default().to_string_lossy(), "path": to, "state": "done" } })); self.st().got.push(to); }
                    Err(e) => self.out.say(&json!({ "download": { "name": name, "state": "failed", "why": e.to_string() } })),
                }
            }
            "Runtime.consoleAPICalled" => {
                let text = p["args"].as_array().into_iter().flatten().map(|a| a["value"].as_str().map(str::to_owned).or_else(|| (!a["value"].is_null()).then(|| a["value"].to_string())).unwrap_or_else(|| a["description"].as_str().unwrap_or_default().into())).collect::<Vec<_>>().join(" ");
                self.note(session, p["type"].as_str().unwrap_or("log"), &text);
            }
            "Runtime.exceptionThrown" => { let d = &p["exceptionDetails"]; self.note(session, "error", &format!("{} ({}:{})", d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or_default(), d["url"].as_str().unwrap_or_default(), d["lineNumber"].as_i64().unwrap_or(0) + 1)); }
            "Log.entryAdded" => { let e = &p["entry"]; self.note(session, e["level"].as_str().unwrap_or("log"), &format!("{} {}", e["text"].as_str().unwrap_or_default(), e["url"].as_str().unwrap_or_default())); }
            _ => {}
        }
    }
    fn note(&self, session: &str, kind: &str, text: &str) {
        let mut s = self.st();
        let Some(t) = s.of(session) else { return };
        if t.log.len() >= 200 { t.log.pop_front(); }
        t.log.push_back(format!("{kind}: {}", lines(text, 1000)));
    }
    /// What the script beside the page tells.
    fn called(&self, u: &mut User, session: &str, id: i64, mut v: Value) {
        let mut s = self.st();
        // A tab that isn't looked at has nothing to say here.
        let Some(me) = s.tab().and_then(|t| t.worlds.iter().find(|w| w.session == session && w.id == id)).cloned() else { return };
        let what = str(&v[0]);
        let v = v[1].take();
        match &*what {
            "point" => { let shape = v[0].as_str().unwrap_or("default"); self.out.say(&json!({ "cursor": shape, "link": clean(v[1].as_str().unwrap_or_default(), 400) })); }
            "write" => {
                let k = v[0].as_str().unwrap_or_default();
                if k.is_empty() { if s.writes.as_ref().is_some_and(|w| *w != me) { return; } s.writes = None; return self.out.say(&json!({ "write": null })); }
                let z = s.fit.z;
                // In a frame of another site nobody knows where that is. It's near where the pointer was then.
                let at = v[1].as_array().map(|r| r.iter().map(|n| n.as_f64().unwrap_or(0.0) * z).collect::<Vec<_>>()).unwrap_or_else(|| vec![u.at.0, u.at.1 - 10.0, 1.0, 20.0]);
                s.writes = Some(me);
                self.out.say(&json!({ "write": { "secret": k == "secret", "at": at } }));
            }
            "copy" => {
                // As in every browser, only what the user does can lead to this.
                if s.user.is_none_or(|t| t.elapsed() > JUST) || s.is_hers() { return; }
                self.out.say(&json!({ "copy": { "text": v["text"], "html": v["html"] } }));
            }
            "menu" if !s.is_hers() => { let mut v = v; v["at"] = json!([u.at.0, u.at.1]); self.out.say(&json!({ "menu": v })); }
            // The AI chooses in another way.
            "choose" if !s.is_hers() => {
                let z = s.fit.z;
                let at: Vec<f64> = v["at"].as_array().map(|r| r.iter().map(|n| n.as_f64().unwrap_or(0.0) * z).collect()).unwrap_or_else(|| vec![u.at.0, u.at.1, 1.0, 1.0]);
                s.lists = Some(me);
                self.out.say(&json!({ "choose": { "n": v["n"], "at": at, "v": v["v"] } }));
            }
            _ => {}
        }
    }
    /// Calls a function that the script beside the page has, in the page itself or where text is written.
    pub fn call(&self, there: bool, f: &str, args: &[Value], most: Duration) -> Result<Value, String> {
        let s = self.st();
        let t = s.tab().ok_or("there is no tab")?;
        if t.crashed { return Err("this page has crashed".into()); }
        let top = || t.worlds.iter().rev().find(|w| w.session == t.session && w.frame == t.target);
        let w = if there { s.writes.as_ref().or_else(top) } else { top() }.cloned().ok_or("the page isn't there yet")?;
        drop(s);
        self.run_in(&w.session, Some(w.id), &format!("(...a) => {f}(...a)"), args, most)
    }
    pub fn run_in(&self, session: &str, world: Option<i64>, f: &str, args: &[Value], most: Duration) -> Result<Value, String> {
        let mut p = json!({ "functionDeclaration": f, "arguments": args.iter().map(|a| json!({ "value": a })).collect::<Vec<_>>(), "returnByValue": true, "awaitPromise": true });
        if let Some(w) = world { p["executionContextId"] = w.into(); }
        value(self.cdp.ask(session, "Runtime.callFunctionOn", p, most)?)
    }

    // ---------- What the user does ----------

    fn act(self: &Arc<Self>, u: &mut User, v: &Value) {
        let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
        let s = |k: &str| v[k].as_str().unwrap_or_default();
        let id = v["id"].as_u64().unwrap_or(0) as u32;
        if matches!(s("do"), "down" | "key" | "text" | "paste" | "edit") { self.st().user = Some(Instant::now()); u.wait = STILL; }
        // What moves may look the same after these, while the better picture doesn't.
        if matches!(s("do"), "fit" | "zoom" | "glass" | "dark") { u.still = Some(Instant::now() + STILL); }
        match s("do") {
            "move" => self.moved(u, Move { x: n("x"), y: n("y"), mods: n("mods") as u32 }),
            "down" | "up" => {
                u.at = (n("x"), n("y"));
                let down = s("do") == "down";
                let (name, bit) = match s("button") { "right" => ("right", 2), "middle" => ("middle", 4), _ => ("left", 1) };
                if down { u.held |= bit; } else { u.held &= !bit; }
                u.next = None;
                let mods = n("mods") as u32;
                let mut st = self.st();
                if down { st.front = !(name == "middle" || name == "left" && mods & keys::CTRL != 0 && mods & keys::SHIFT == 0); }
                let (z, Some(to)) = (st.fit.z, st.tab().map(|t| t.session.clone())) else { return };
                drop(st);
                self.cdp.tell(&to, "Input.dispatchMouseEvent", json!({ "type": if down { "mousePressed" } else { "mouseReleased" }, "x": u.at.0 / z, "y": u.at.1 / z, "button": name, "buttons": u.held, "clickCount": n("clicks").max(1.0) as u32, "modifiers": mods }));
            }
            "leave" => { u.next = None; self.mouse(u, -10.0, -10.0, 0); }
            "wheel" => {
                u.at = (n("x"), n("y"));
                u.left = (u.left.0 + n("dx"), u.left.1 + n("dy"));
                (u.notch, u.mods) = (v["wheel"] == true, n("mods") as u32);
                if u.roll.is_none() && !u.rolls { self.roll(u); }
            }
            "key" => self.key(u, v),
            "released" => if let Some((k, m)) = u.down.take() { self.press(&k, m, false, false); },
            "mods" => {
                let now = n("mods") as u32;
                for (bit, name) in [(keys::SHIFT, "Shift"), (keys::CTRL, "Control"), (keys::ALT, "Alt"), (keys::META, "Meta")] { if (now ^ u.mods_down) & bit != 0 && let Some(k) = keys::named(name) { self.press(&k, now, now & bit != 0, false); } }
                u.mods_down = now;
            }
            "text" => self.input("Input.insertText", json!({ "text": s("text") })),
            "compose" => { let len = s("text").encode_utf16().count(); self.input("Input.imeSetComposition", json!({ "text": s("text"), "selectionStart": len, "selectionEnd": len })); }
            "paste" => { let (me, a) = (self.clone(), json!({ "text": v["text"], "html": v["html"], "picture": v["picture"] })); std::thread::spawn(move || { let plain = a["text"].as_str().unwrap_or_default().to_owned(); if me.call(true, "__lmd_paste", &[a], SLOW).is_ok_and(|v| v == true) { me.input("Input.insertText", json!({ "text": plain })); } }); }
            // Like the menu of a field: copy, cut, selectAll, undo, redo.
            "edit" => if let Some((k, m)) = keys::chord(match s("what") { "copy" => "Ctrl+c", "cut" => "Ctrl+x", "all" => "Ctrl+a", "undo" => "Ctrl+z", _ => "Ctrl+Shift+z" }) { self.press(&k, m, true, false); self.press(&k, m, false, false); },
            "pick" => { let w = self.st().lists.clone(); if let Some(w) = w { let (me, a) = (self.clone(), [v["n"].clone(), v["i"].clone()]); std::thread::spawn(move || { me.run_in(&w.session, Some(w.id), "(n, i) => __lmd_pick(n, i)", &a, SLOW).ok(); }); } }
            "files" => { let f: Vec<&str> = v["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect(); if !f.is_empty() { self.cdp.tell(s("session"), "DOM.setFileInputFiles", json!({ "files": f, "backendNodeId": v["node"] })); } }
            "drop" => { let f: Vec<&str> = v["paths"].as_array().into_iter().flatten().filter_map(Value::as_str).collect(); let z = self.st().fit.z; for t in ["dragEnter", "dragOver", "drop"] { self.input("Input.dispatchDragEvent", json!({ "type": t, "x": n("x") / z, "y": n("y") / z, "data": { "items": [], "files": f, "dragOperationsMask": 1 } })); } }
            "go" => { let a = { let s_ = self.st(); address::read(s("to"), &s_.search) }; if let Some(a) = a { self.open(&a, v["new"] == true); } }
            "engine" => { self.st().search = s("search").into(); }
            "new" => { self.st().front = true; self.cdp.tell("", "Target.createTarget", json!({ "url": "about:blank" })); }
            "tab" => { self.show(id); }
            "close" => { self.close(id); }
            "step" => { self.step(s("to")); }
            "answer" => { self.answer(v["yes"] == true, v["text"].as_str()); }
            "fit" => {
                let mut st = self.st();
                let mut f = fit(v);
                if v["z"].is_null() { f.z = st.fit.z; }
                if f == st.fit { return; }
                st.fit = f;
                self.size(&mut st);
                self.cast(&mut st);
                drop(st);
                self.tabs();
            }
            "zoom" => { let mut st = self.st(); let z = next(st.fit.z, n("by") as i32); if z != st.fit.z { st.fit.z = z; self.size(&mut st); } drop(st); self.tabs(); }
            "see" => {
                let mut st = self.st();
                st.sees = v["on"] == true;
                u.sleep = (!st.sees).then(|| Instant::now() + SLEEP);
                if st.sees { self.wake(&mut st); }
                if !st.sees { u.still = None; }
                self.cast(&mut st);
            }
            "dark" => { let mut st = self.st(); st.dark = v["on"] == true; let m = media(st.dark); for t in &st.tabs { for of in [&t.session].into_iter().chain(&t.kids) { self.cdp.tell(of, "Emulation.setEmulatedMedia", m.clone()); } } }
            "shown" => self.screen.shown(),
            // The AI may go on, or not.
            "halt" => { let mut st = self.st(); st.halted = v["on"] == true; if st.halted { if let Some(a) = &mut st.ai { a.2 = Instant::now(); } if let Some(r) = &st.runs { self.cdp.tell(r, "Runtime.terminateExecution", json!({})); } } drop(st); self.to.send(Ev::Acts).ok(); }
            // Only from ourselves.
            "past" => {
                let v_ = &v["v"];
                let i = v_["currentIndex"].as_i64().unwrap_or(0);
                let at = |i: i64| usize::try_from(i).ok().and_then(|i| v_["entries"][i]["id"].as_i64());
                let mut st = self.st();
                // What Chrome begins with is no place to go back to.
                let first = v_["entries"][0]["url"] == "about:blank";
                if let Some(t) = st.of(s("session")) { (t.back, t.fwd) = (at(i - 1).filter(|_| !(first && i == 1)), at(i + 1)); if let Some(u) = usize::try_from(i).ok().and_then(|i| v_["entries"][i]["url"].as_str()) { t.url = u.into(); } }
                drop(st);
                self.tabs();
            }
            "glass" => { let mut st = self.st(); let id = v["id"].as_str().map(str::to_owned); if id.is_none() { st.dense = 0.0; } st.glass = Some(id); self.size(&mut st); }
            _ => {}
        }
    }
    /// A page that has slept goes on.
    fn wake(&self, s: &mut State) { if std::mem::take(&mut s.sleeps) { for t in &s.tabs { self.cdp.tell(&t.session, "Page.setWebLifecycleState", json!({ "state": "active" })); } } }
    fn input(&self, method: &str, v: Value) { let s = self.st(); if let Some(t) = s.tab() { let to = s.writes.as_ref().filter(|_| method.starts_with("Input.i")).map_or(&t.session, |w| &w.session); self.cdp.tell(to, method, v); } }
    fn mouse(&self, u: &mut User, x: f64, y: f64, mods: u32) {
        let s = self.st();
        let (z, Some(to)) = (s.fit.z, s.tab().filter(|t| t.asks.is_none()).map(|t| t.session.clone())) else { return };
        drop(s);
        u.moves = true;
        let done = self.to.clone();
        let button = if u.held & 1 != 0 { "left" } else if u.held & 2 != 0 { "right" } else if u.held & 4 != 0 { "middle" } else { "none" };
        self.cdp.then(&to, "Input.dispatchMouseEvent", json!({ "type": "mouseMoved", "x": x / z, "y": y / z, "button": button, "buttons": u.held, "modifiers": mods }), move |_| { done.send(Ev::Moved).ok(); });
    }
    /// Only the last place counts of those the pointer has been at while the page was busy with one.
    fn moved(&self, u: &mut User, m: Move) { if u.moves { u.next = Some(m); return; } u.at = (m.x, m.y); self.mouse(u, m.x, m.y, m.mods); }
    /// Goes on with what the wheel has turned. A notch is gone along step by step, as a finger would.
    fn roll(&self, u: &mut User) {
        let (dx, dy) = u.left;
        if dx.abs() < 0.5 && dy.abs() < 0.5 { u.left = (0.0, 0.0); return; }
        if u.rolls { u.roll = Some(Instant::now() + STEP); return; }
        let part = |v: f64| if !u.notch || v.abs() < 6.0 { v } else { v * 0.3 };
        let (px, py) = (part(dx), part(dy));
        u.left = (dx - px, dy - py);
        let s = self.st();
        let (z, Some(to)) = (s.fit.z, s.tab().filter(|t| t.asks.is_none()).map(|t| t.session.clone())) else { u.left = (0.0, 0.0); return };
        drop(s);
        u.rolls = true;
        let done = self.to.clone();
        self.cdp.then(&to, "Input.dispatchMouseEvent", json!({ "type": "mouseWheel", "x": u.at.0 / z, "y": u.at.1 / z, "deltaX": px / z, "deltaY": py / z, "modifiers": u.mods }), move |_| { done.send(Ev::Rolled).ok(); });
        u.roll = Some(Instant::now() + STEP);
    }
    pub fn press(&self, k: &Key, mods: u32, down: bool, again: bool) { let s = self.st(); if let Some(t) = s.tab() { self.cdp.tell(&t.session, "Input.dispatchKeyEvent", keys::event(k, mods, down, again)); } }
    fn key(&self, u: &mut User, v: &Value) {
        let mods = v["mods"].as_u64().unwrap_or(0) as u32;
        let again = v["again"] == true;
        let name = v["key"].as_str().unwrap_or_default();
        if !again && let Some((k, m)) = u.down.take() { self.press(&k, m, false, false); }
        let k = if v["named"] == true { keys::named(name) } else { let mut c = name.chars(); c.next().filter(|_| c.next().is_none()).and_then(keys::sign) };
        // A letter that no key has by itself, or several at once.
        let Some(mut k) = k else { return self.input("Input.insertText", json!({ "text": name })) };
        if mods & (keys::CTRL | keys::ALT | keys::META) != 0 { k.text.clear(); }
        self.press(&k, mods, true, again);
        u.down = Some((k, mods));
    }

    // ---------- What the AI does ----------

    /// Says what it does now, and where.
    pub fn does(&self, what: String, at: Option<[f64; 2]>) { self.st().ai = Some((what, at, Instant::now() + SHOWN)); self.to.send(Ev::Acts).ok(); }
    /// Begins with something the AI wants. It's an error if it isn't to.
    pub fn enter(&self) -> Result<Busy<'_>, String> {
        let mut s = self.st();
        if s.halted { return Err("The user has taken over the browser and stopped you. Don't try again by yourself: say what you wanted to do, and wait until they ask you to go on.".into()); }
        s.acts += 1;
        self.wake(&mut s);
        Ok(Busy(self))
    }
    fn acting(&self) {
        let s = self.st();
        let z = s.fit.z;
        let v = json!({ "ai": s.ai.as_ref().map(|(what, at, _)| json!({ "what": what, "at": at.map(|a| a.map(|v| v * z)) })), "halted": s.halted });
        drop(s);
        self.out.say(&v);
    }
}
/// Something the AI does. It's over when this is.
pub struct Busy<'a>(&'a Browser);
impl Drop for Busy<'_> { fn drop(&mut self) { let mut s = self.0.st(); s.acts -= 1; if let Some(a) = &mut s.ai { a.2 = Instant::now() + SHOWN; } drop(s); self.0.to.send(Ev::Acts).ok(); } }

struct Move { x: f64, y: f64, mods: u32 }
/// What the user's hands are at.
struct User { at: (f64, f64), held: u32, /** The page hasn't taken in the last move yet, and where the pointer is by now. */ moves: bool, next: Option<Move>, /** What's left of what the wheel has turned. */ left: (f64, f64), notch: bool, mods: u32, rolls: bool, roll: Option<Instant>, /** The key that's down. */ down: Option<(Key, u32)>, mods_down: u32, /** When a picture without loss is due, how long that waits, and when the last one was asked for. */ still: Option<Instant>, wait: Duration, sharp: Option<Instant>, last: Option<Instant>, sleep: Option<Instant>, fade: Option<Instant> }
impl Default for User { fn default() -> Self { User { at: (0.0, 0.0), held: 0, moves: false, next: None, left: (0.0, 0.0), notch: false, mods: 0, rolls: false, roll: None, down: None, mods_down: 0, still: None, wait: STILL, sharp: None, last: None, sleep: None, fade: None } } }

pub fn str(v: &Value) -> String { v.as_str().unwrap_or_default().into() }
fn asks(t: Option<&Tab>) -> Value { t.and_then(|t| t.asks.as_ref()).map_or(Value::Null, |a| json!({ "kind": a.kind, "text": a.text, "preset": a.preset })) }
fn media(dark: bool) -> Value { json!({ "features": [{ "name": "prefers-color-scheme", "value": if dark { "dark" } else { "light" } }] }) }
fn fit(v: &Value) -> Fit { let n = |k: &str, or: f64| v[k].as_f64().filter(|n| n.is_finite() && *n > 0.0).unwrap_or(or); Fit { w: n("w", 0.0).min(8192.0), h: n("h", 0.0).min(8192.0), k: n("k", 1.0).clamp(0.5, 8.0), z: n("z", 1.0).clamp(0.25, 5.0) } }
/// The sizes a page can be shown in, as in every browser.
const SIZES: [f64; 15] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
fn next(z: f64, by: i32) -> f64 { match by { 0 => 1.0, 1.. => SIZES.iter().copied().find(|s| *s > z + 0.001).unwrap_or(z), _ => SIZES.iter().rev().copied().find(|s| *s < z - 0.001).unwrap_or(z) } }
/// What came of something that ran in a page.
fn value(mut v: Value) -> Result<Value, String> {
    if v["exceptionDetails"].is_object() { let e = &v["exceptionDetails"]; return Err(e["exception"]["description"].as_str().or(e["text"].as_str()).unwrap_or("error").into()); }
    Ok(v["result"]["value"].take())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_stay_in_their_folder() {
        assert_eq!(file_name("../../.bashrc"), "_.._.bashrc");
        assert_eq!(file_name("a/b\\c\n.txt"), "a_b_c .txt");
        assert_eq!(file_name("..."), "download");
        assert_eq!(file_name("photo\u{202e}gnp.exe"), "photognp.exe");
        let n = file_name(&format!("{}.tar", "好".repeat(300)));
        assert!(n.len() <= 200 && n.ends_with(".tar"));
    }
    #[test]
    fn downloads_never_take_the_place_of_another() {
        let d = std::env::temp_dir().join(format!("lmd-web-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..3 { let f = d.join("incoming"); std::fs::write(&f, format!("{i}")).unwrap(); settle(&f, &d.join("to"), "a.b.txt").unwrap(); }
        let r = |n: &str| std::fs::read_to_string(d.join("to").join(n)).unwrap();
        assert_eq!([r("a.b.txt"), r("a.b (1).txt"), r("a.b (2).txt")], ["0", "1", "2"]);
        std::fs::remove_dir_all(d).unwrap();
    }
    #[test]
    fn sizes_go_up_and_down() {
        assert_eq!([next(1.0, 1), next(1.0, -1), next(3.0, 1), next(0.25, -1), next(1.75, 0)], [1.1, 0.9, 3.0, 0.25, 1.0]);
    }
    #[test]
    fn text_is_cleaned() { assert_eq!(clean("a\u{202e}b\tc\u{7}", 9), "ab c"); assert_eq!(clean("abcdef", 3), "abc…"); assert_eq!(lines("a\nb", 9), "a\nb"); }
}
