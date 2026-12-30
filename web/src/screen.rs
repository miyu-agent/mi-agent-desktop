//! Turns pictures into frames for the window, one at a time. The newest one counts: what comes while the window hasn't shown the last one yet takes the place of what waits.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use serde_json::json;

use crate::cdp::Cdp;
use crate::out::Out;
use crate::pic::{Jpeg, Png, unbase};
use crate::shared::{ROOM, SIDE, Shared};

/// `wide` is how many of the page's points it shows across. `n` is what Chrome wants to hear once it can send another one.
pub struct Pic { pub session: String, pub n: Option<i64>, pub data: Vec<u8>, pub wide: f64, /** Which frame it's from. */ pub of: u64 }
#[derive(Default)]
struct Waits { pic: Option<Pic>, /** The window has shown the last one. */ ready: bool, /** The one that came last, to know when nothing has changed. */ last: Vec<u8>, of: u64, /** Those that were never shown, as something newer had come. Chrome hears of them with the next one that is, or it would go on at full speed for a window that nobody sees. */ owed: Vec<(String, i64)> }
#[derive(Clone)]
pub struct Screen { w: Arc<(Mutex<Waits>, Condvar)>, cdp: Arc<Cdp> }
impl Screen {
    pub fn start(cdp: Arc<Cdp>, mut to: Shared, out: Out) -> Result<Self, String> {
        let mut jpeg = Jpeg::open().ok_or("libturbojpeg")?;
        let png = Png::open();
        let s = Screen { w: Arc::new((Mutex::new(Waits { ready: true, ..Waits::default() }), Condvar::new())), cdp };
        let me = s.clone();
        std::thread::spawn(move || loop {
            let p = { let mut w = me.w.1.wait_while(me.w.0.lock().unwrap(), |w| w.pic.is_none() || !w.ready).unwrap(); w.ready = false; w.pic.take().unwrap() };
            let i = loop { if let Some(i) = to.free() { break i; } std::thread::sleep(Duration::from_millis(4)); };
            let size = unbase(&p.data).and_then(|b| {
                if b.starts_with(b"\x89PNG") { return png.as_ref()?.read(&b, |w, h| (w.max(h) <= SIDE && w * h * 4 <= ROOM).then(|| to.slot(i, w * h * 4))); }
                let (w, h) = jpeg.size(&b).filter(|(w, h)| w.max(h) <= &SIDE)?;
                jpeg.read(&b, (w, h), to.slot(i, w * h * 4)).then_some((w, h))
            });
            me.done(&p);
            // One that can't be read is as if there hadn't been any.
            let Some((w, h)) = size else { me.shown(); continue };
            to.give(i);
            out.say(&json!({ "frame": [i, w, h, w as f64 / p.wide.max(1.0)], "sharp": p.n.is_none() }));
        });
        Ok(s)
    }
    fn done(&self, p: &Pic) {
        let owed = std::mem::take(&mut self.w.0.lock().unwrap().owed);
        for (to, n) in owed.into_iter().chain(p.n.map(|n| (p.session.clone(), n))) { self.cdp.tell(&to, "Page.screencastFrameAck", json!({ "sessionId": n })); }
    }
    /// The window has shown what it had.
    pub fn shown(&self) { self.w.0.lock().unwrap().ready = true; self.w.1.notify_all(); }
    /// Nothing that came before is the same as what comes next.
    pub fn forget(&self) { let mut w = self.w.0.lock().unwrap(); (w.last, w.of) = (vec![], u64::MAX); if let Some(p) = w.pic.take() { drop(w); self.done(&p); } }
    /// Has it shown. False if it's what's there already, or if something newer has come since.
    pub fn put(&self, p: Pic) -> bool {
        let mut w = self.w.0.lock().unwrap();
        if p.n.is_some() {
            if w.last == p.data { w.of = p.of; drop(w); self.done(&p); return false; }
            w.last.clone_from(&p.data);
        } else if w.of != p.of { return false; }
        w.of = p.of;
        if let Some(Pic { session, n: Some(n), .. }) = w.pic.replace(p) { w.owed.push((session, n)); }
        drop(w);
        self.w.1.notify_all();
        true
    }
}
