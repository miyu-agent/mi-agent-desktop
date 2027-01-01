//! Pictures in the conversation: which files are some, how large they are, and what they look like at the size they're shown in.
//! They're read by a helper that can do nothing else, and forgotten soon after they're out of sight.
//! One that's somewhere on the net is only fetched once the user asks for it, as asking for it tells whoever has it that it was looked at.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, UNIX_EPOCH};

use qingqi::paint::Pixels;
use qingqi::pictures::{Got, LIMIT, Pictures, Want};
use qingqi::window::Waker;

use crate::files::picture;

/// Files that are called like this are pictures, if there's something in them that says so too.
const ENDS: [&str; 12] = ["png", "jpg", "jpeg", "jpe", "gif", "webp", "svg", "svgz", "bmp", "avif", "ico", "jxl"];
pub fn is_called_so(p: &str) -> bool { p.rsplit_once('.').is_some_and(|(_, e)| ENDS.iter().any(|x| e.eq_ignore_ascii_case(x))) }
/// Larger files aren't read, and no more than this is fetched.
const MOST: u64 = 64 << 20;
const FAR: u64 = 20 << 20;
/// So many bytes of what isn't in sight are kept, for when it is again.
const SPARE: usize = 6 << 20;
/// How long a picture takes to show once it's there, in seconds.
const COMES: f32 = 0.16;
/// Their numbers begin where those of the signs can't be.
const FIRST: u32 = 1 << 30;

/// A picture in a file, as the file is now.
#[derive(Clone, PartialEq, Debug)]
pub struct Shot { /** Changes with the file. */ pub id: u64, pub file: PathBuf, /** In its own pixels. */ pub w: u32, pub h: u32, /** It's as sharp at any size. */ pub any: bool }
impl Shot {
    /// How large it is where there's so much room, in pixels. Only what's drawn anew at any size is made larger.
    pub fn fit(&self, w: f32, h: f32) -> (f32, f32) {
        let (a, b) = (self.w.max(1) as f32, self.h.max(1) as f32);
        let k = (w / a).min(h / b);
        let k = if self.any { k } else { k.min(1.0) };
        ((a * k).round().max(1.0), (b * k).round().max(1.0))
    }
}
/// What a file is by now: something else once it changes, and 0 if there's none.
fn stamp(p: &Path) -> u64 {
    // A pipe or a device would keep us waiting.
    let Ok(m) = std::fs::metadata(p) else { return 0 };
    if !m.is_file() || m.len() == 0 || m.len() > MOST { return 0; }
    let mut h = DefaultHasher::new();
    (p, m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok())).hash(&mut h);
    h.finish().max(1)
}
/// How large an SVG wants to be: as it says, or else the shape of what's in it.
fn drawn(s: &str) -> Option<(u32, u32)> {
    let s = &s[s.find("<svg")?..];
    let s = &s[..s.find('>')?];
    let of = |k: &str| { let i = s.match_indices(k).find(|(i, _)| s[..*i].ends_with(char::is_whitespace) && s[i + k.len()..].trim_start().starts_with('='))?.0; let r = s[i + k.len()..].trim_start()[1..].trim_start(); let q = r.chars().next().filter(|c| matches!(c, '"' | '\''))?; r[1..].split(q).next() };
    let n = |v: &str| v.trim().trim_end_matches("px").parse::<f32>().ok().filter(|v| *v >= 1.0 && *v < 1e5);
    let whole = |a: f32, b: f32| (a.round() as u32, b.round() as u32);
    if let (Some(a), Some(b)) = (of("width").and_then(n), of("height").and_then(n)) { return Some(whole(a, b)); }
    let v: Vec<f32> = of("viewBox")?.split([' ', ',']).filter_map(|v| v.parse().ok()).collect();
    if let [_, _, a, b] = v[..] && a > 0.0 && b > 0.0 { // Small numbers would lose the shape.
        let k = (100.0 / a.min(b)).max(1.0); Some(whole(a * k, b * k)) } else { None }
}
/// It was taken with the camera on its side, and is shown upright.
fn is_turned(b: &[u8]) -> bool {
    let Some(i) = b.windows(6).take(4096).position(|w| w == b"Exif\0\0") else { return false };
    let t = &b[i + 6..];
    let little = t.starts_with(b"II");
    let two = |i: usize| t.get(i..i + 2).map(|v| { let v = [v[0], v[1]]; if little { u16::from_le_bytes(v) } else { u16::from_be_bytes(v) } });
    let four = |i: usize| Some(if little { two(i)? as usize | (two(i + 2)? as usize) << 16 } else { (two(i)? as usize) << 16 | two(i + 2)? as usize });
    let Some(at) = four(4) else { return false };
    (0..two(at).unwrap_or(0) as usize).find_map(|n| { let e = at + 2 + n * 12; (two(e)? == 0x112).then(|| two(e + 8))? }).is_some_and(|v| (5..=8).contains(&v))
}
/// The picture in a file, as it is now. It's read for that, so a thread of its own is to ask.
pub fn shot(p: &Path) -> Option<Shot> { let id = stamp(p); if id == 0 { None } else { look(p, id) } }
fn look(p: &Path, id: u64) -> Option<Shot> {
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(1 << 20).read_to_end(&mut b).ok()?;
    let of = |(w, h): (u32, u32), any: bool| (w > 0 && h > 0).then(|| Shot { id, file: p.into(), w, h, any });
    if let Some((k, w, h)) = picture(&b) { return of(if k == "image/jpeg" && is_turned(&b) { (h, w) } else { (w, h) }, false); }
    let end = p.extension()?.to_str()?.to_ascii_lowercase();
    match &*end {
        "svg" => { let s = String::from_utf8_lossy(&b); s.contains("<svg").then(|| of(drawn(&s).unwrap_or((300, 150)), true))? }
        "svgz" => of((300, 300), true),
        "bmp" if b.starts_with(b"BM") => { let n = |i: usize| b.get(i..i + 4).map(|v| i32::from_le_bytes(v.try_into().unwrap()).unsigned_abs()); of((n(18)?, n(22)?), false) }
        // How large those are only their libraries know. They're put in the middle of the room there is.
        "avif" | "ico" | "jxl" => of((1024, 768), false),
        _ => None,
    }
}

enum Is { /** Set once it isn't wanted any more. */ Waits(Arc<AtomicBool>), Here { p: Rc<Pixels>, since: Instant, /** Much of what's behind it can be seen, and how light the rest is. */ clear: Option<f32> }, Bad }
struct Kept { is: Is, seen: u64 }
/// What a picture looks like now.
pub enum Seen { /** Nothing yet, or an earlier one of another size. */ Waits(Option<Rc<Pixels>>), /** How visible it is by now, and what it needs behind it. */ Here(Rc<Pixels>, f32, Option<f32>), Bad }
/// A picture on the net.
#[derive(Clone, PartialEq, Debug, Hash)]
pub enum Net { /** Nobody has asked for it. */ Off, Comes, Here(PathBuf), Bad }

type Key = (u64, u32, u32);
#[derive(Default)]
struct News { got: Vec<Got>, net: Vec<(String, Option<PathBuf>)> }
pub struct Pics { /** What's known of the pages that answers lead to. */ pub cards: crate::cards::Cards, cards_at: Cell<u64>, /** Files that are named in texts. */ pub paths: Rc<crate::paths::Paths>, kept: RefCell<HashMap<Key, Kept>>, asked: RefCell<HashMap<u32, (Key, Form)>>, shots: RefCell<HashMap<PathBuf, (u64, Option<Rc<Shot>>)>>, nets: RefCell<HashMap<String, Net>>, frame: Cell<u64>, next: Cell<u32>, helper: RefCell<Option<Pictures>>, news: Arc<Mutex<News>>, waker: Option<Waker> }

/// Where what's fetched or pasted is, until it's no longer needed.
pub fn folder() -> PathBuf { crate::own::cache().join("pictures") }
/// It's somewhere that means nothing to the user.
/// Each folder may be reached by two names, and what was written down before has the old one.
pub fn is_ours(p: &Path) -> bool { crate::own::by_both(&crate::own::cache()).iter().any(|d| p.starts_with(d.join("pictures"))) || p.starts_with(crate::agent::home()) || [".mi-agent", ".litemiyu"].iter().any(|d| p.starts_with(qingqi::home().join(d))) }
/// A picture as a PNG, whatever it is. What's drawn is made as large as it's sharp on a screen, and one with nothing behind it gets `ground`.
/// A process of its own makes it, as the libraries for that need much and aren't to be trusted.
pub fn png(p: &Path, ground: Option<[u8; 4]>) -> Option<Vec<u8>> {
    let mut b = vec![];
    std::fs::File::open(p).ok()?.take(FAR).read_to_end(&mut b).ok()?;
    if ground.is_none() && matches!(picture(&b), Some(("image/png", ..))) { return Some(b); }
    let mut c = Command::new("/proc/self/exe");
    qingqi::process::die_with_us(&mut c);
    let g = ground.map_or("-".into(), |g| format!("{:02x}{:02x}{:02x}", g[0], g[1], g[2]));
    let o = c.arg("--png").arg(p).arg(g).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    (o.status.success() && o.stdout.starts_with(b"\x89PNG")).then_some(o.stdout)
}
/// That process: the picture goes to its output.
pub fn serve_png(p: &str, ground: &str) -> bool { qingqi::pictures::confine(); encode(p, u32::from_str_radix(ground, 16).ok().filter(|_| ground.len() == 6)).is_some() }
fn encode(p: &str, ground: Option<u32>) -> Option<()> {
    use qingqi::pictures::{Lib, call};
    use std::ffi::{CString, c_char, c_double, c_int, c_void};
    use std::ptr::null_mut;
    type P = *mut c_void;
    /// Writes what cairo gives it to our output.
    unsafe extern "C" fn put(_: P, d: *const u8, n: std::ffi::c_uint) -> c_int { use std::io::Write; let b = unsafe { std::slice::from_raw_parts(d, n as usize) }; if std::io::stdout().write_all(b).is_ok() { 0 } else { 11 } }
    let path = CString::new(p).ok()?;
    let end = Path::new(p).extension().map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    // SAFETY: the types are those in the headers of these libraries, and results are checked before use.
    unsafe {
        if end == "svg" || end == "svgz" {
            let (r, c) = (Lib::open(c"librsvg-2.so.2")?, Lib::open(c"libcairo.so.2")?);
            let svg = call!(r, c"rsvg_handle_new_from_file", (*const c_char, P) -> P, path.as_ptr(), null_mut());
            if svg.is_null() { return None; }
            let (mut a, mut b) = (0.0f64, 0.0f64);
            if call!(r, c"rsvg_handle_get_intrinsic_size_in_pixels", (P, *mut f64, *mut f64) -> c_int, svg, &mut a, &mut b) == 0 || a <= 0.0 || b <= 0.0 { (a, b) = (512.0, 512.0); }
            let k = (3.0f64).min(4096.0 / a.max(b));
            let (w, h) = ((a * k).ceil().max(1.0), (b * k).ceil().max(1.0));
            let s = call!(c, c"cairo_image_surface_create", (c_int, c_int, c_int) -> P, 0, w as c_int, h as c_int);
            let cr = call!(c, c"cairo_create", (P) -> P, s);
            if let Some(g) = ground { let v = |n: u32| (g >> n & 255) as f64 / 255.0; call!(c, c"cairo_set_source_rgb", (P, c_double, c_double, c_double), cr, v(16), v(8), v(0)); call!(c, c"cairo_paint", (P), cr); }
            let area = [0.0f64, 0.0, w, h];
            if call!(r, c"rsvg_handle_render_document", (P, P, *const f64, P) -> c_int, svg, cr, area.as_ptr(), null_mut()) == 0 { return None; }
            return (call!(c, c"cairo_surface_write_to_png_stream", (P, unsafe extern "C" fn(P, *const u8, std::ffi::c_uint) -> c_int, P) -> c_int, s, put, null_mut()) == 0).then_some(());
        }
        let l = Lib::open(c"libgdk_pixbuf-2.0.so.0")?;
        let b = call!(l, c"gdk_pixbuf_new_from_file", (*const c_char, P) -> P, path.as_ptr(), null_mut());
        if b.is_null() { return None; }
        let t = call!(l, c"gdk_pixbuf_apply_embedded_orientation", (P) -> P, b);
        let (mut out, mut n) = (null_mut::<u8>(), 0usize);
        if call!(l, c"gdk_pixbuf_save_to_bufferv", (P, *mut *mut u8, *mut usize, *const c_char, P, P, P) -> c_int, if t.is_null() { b } else { t }, &mut out, &mut n, c"png".as_ptr(), null_mut(), null_mut(), null_mut()) == 0 || out.is_null() { return None; }
        (put(null_mut(), out, n as std::ffi::c_uint) == 0).then_some(())
    }
}
/// Forgets what was put there days ago.
pub fn tidy() {
    let old = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t > Duration::from_secs(3 * 86400));
    for e in std::fs::read_dir(folder()).into_iter().flatten().flatten() { if old(&e.path()) { std::fs::remove_file(e.path()).ok(); } }
}
/// Keeps a picture that's only in memory in a file, which only the user can read.
pub fn keep(b: &[u8]) -> Option<PathBuf> { keep_as(b, "") }
/// The same for one that was called so. What it is, is then known without looking into it for those kinds that can't be told.
pub fn keep_as(b: &[u8], name: &str) -> Option<PathBuf> {
    use std::io::Write;
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    let mut h = DefaultHasher::new();
    b.hash(&mut h);
    let end = match picture(b) { Some((k, ..)) => &k["image/".len()..], None if String::from_utf8_lossy(&b[..b.len().min(4096)]).contains("<svg") => "svg", None => ["bmp", "avif", "ico", "jxl", "svgz"].into_iter().find(|e| b.len() > 200 && name.to_lowercase().ends_with(&format!(".{e}")))? };
    let d = folder();
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&d).ok()?;
    let p = d.join(format!("{:016x}.{end}", h.finish()));
    if p.exists() { return Some(p); }
    // Another window may be at the same.
    let new = d.join(format!("{:016x}.{}.new", h.finish(), std::process::id()));
    std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(b)).and_then(|()| std::fs::rename(&new, &p)).inspect_err(|_| { std::fs::remove_file(&new).ok(); }).ok()?;
    Some(p)
}
fn fetch(url: &str) -> Option<PathBuf> {
    let most = FAR.to_string();
    // Nothing of the user's goes along: no cookies, no name, and not where it was found.
    let mut c = Command::new("curl").args(["-q", "-fsSL", "--proto", "=https,http", "--proto-redir", "=https,http", "--max-redirs", "5", "--connect-timeout", "10", "--max-time", "40", "--max-filesize", &most, "--", url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
    let mut b = vec![];
    // Not every server says how much it's going to send.
    let read = c.stdout.take()?.take(FAR + 1).read_to_end(&mut b);
    if b.len() as u64 > FAR { c.kill().ok(); }
    if !c.wait().ok()?.success() || read.is_err() || b.len() as u64 > FAR { return None; }
    keep(&b)
}

impl Pics {
    pub fn new(waker: Option<Waker>) -> Self { Pics { cards: crate::cards::Cards::new(crate::own::cache().join("cards"), waker.clone()), cards_at: Cell::new(0), kept: Default::default(), asked: Default::default(), shots: Default::default(), nets: Default::default(), frame: Cell::new(1), next: Cell::new(FIRST), helper: RefCell::new(None), news: Default::default(), paths: Rc::new(crate::paths::Paths::new(waker.clone())), waker } }
    /// The picture in a file, if it's one.
    pub fn of(&self, p: &Path) -> Option<Rc<Shot>> {
        let id = stamp(p);
        if id == 0 { return None; }
        if let Some((i, s)) = self.shots.borrow().get(p) && *i == id { return s.clone(); }
        let s = look(p, id).map(Rc::new);
        self.shots.borrow_mut().insert(p.into(), (id, s.clone()));
        s
    }
    /// The one something written means: a path from this folder on, or an address.
    pub fn named(&self, s: &str, dir: &Path) -> Option<Rc<Shot>> {
        if let Net::Here(p) = self.net(s) { return self.of(&p); }
        self.of(&whole(s, dir)?)
    }
    pub fn net(&self, url: &str) -> Net { self.nets.borrow().get(url).cloned().unwrap_or(Net::Off) }
    /// Gets one from the net, as the user has asked for it.
    pub fn fetch(&self, url: &str) {
        if !is_far(url) || matches!(self.net(url), Net::Comes | Net::Here(_)) { return; }
        self.nets.borrow_mut().insert(url.into(), Net::Comes);
        let (n, w, u) = (self.news.clone(), self.waker.clone(), url.to_owned());
        std::thread::spawn(move || { let p = fetch(&u); n.lock().unwrap().net.push((u, p)); if let Some(w) = w { w.wake(); } });
    }
    /// What it looks like in so many pixels, with corners as round as that. It's asked for if it isn't there.
    pub fn see(&self, s: &Shot, w: f32, h: f32, round: f32) -> Seen { self.ask(s, w, h, Form::Round(round)) }
    /// The same of a site's icon: as large as there's room for in a square of that size, without what's empty around it.
    pub fn icon(&self, s: &Shot, n: f32) -> Seen { self.ask(s, n, n, Form::Icon) }
    /// The same of one that fills its place, whatever its own form is. Its corners are round, or only those at the top.
    pub fn cover(&self, s: &Shot, w: f32, h: f32, round: f32, top: bool) -> Seen { self.ask(s, w, h, Form::Cover(round, top)) }
    fn ask(&self, s: &Shot, w: f32, h: f32, form: Form) -> Seen {
        let (w, h) = ((w.round() as u32).clamp(1, 8000), (h.round() as u32).clamp(1, 8000));
        let key = (if matches!(form, Form::Cover(..)) { !s.id } else { s.id }, w, h);
        let mut kept = self.kept.borrow_mut();
        if let Some(k) = kept.get_mut(&key) {
            k.seen = self.frame.get();
            match &k.is { Is::Here { p, since, clear } => return Seen::Here(p.clone(), if qingqi::design::motion() { (since.elapsed().as_secs_f32() / COMES).min(1.0) } else { 1.0 }, *clear), Is::Bad => return Seen::Bad, Is::Waits(_) => {} }
        } else {
            let stop = Arc::new(AtomicBool::new(false));
            kept.insert(key, Kept { is: Is::Waits(stop.clone()), seen: self.frame.get() });
            let id = self.next.replace(self.next.get() + 1);
            self.asked.borrow_mut().insert(id, (key, form));
            let mut o = self.helper.borrow_mut();
            let (n, wake) = (self.news.clone(), self.waker.clone());
            // Without a window nobody would look at it.
            if self.waker.is_none() { return Seen::Waits(None); }
            // One that has as much room across as down would be made square.
            o.get_or_insert_with(|| Pictures::with(|| { let mut c = Command::new("/proc/self/exe"); c.arg("--pictures"); c }, |_| LIMIT, move |g| { n.lock().unwrap().got.push(g); if let Some(w) = &wake { w.wake(); } })).ask({ let (w, h) = match form { Form::Icon => (w * 4, h * 4), Form::Cover(..) => over(s, w, h), Form::Round(_) => (w, h) }; Want { id, file: s.file.clone(), px: w, high: if h == w { h + 1 } else { h }, mask: false, stop: Some(stop) } });
        }
        // The nearest of those there are stands in for it.
        let o = kept.iter_mut().filter(|(k, v)| k.0 == key.0 && matches!(v.is, Is::Here { .. })).min_by_key(|(k, _)| k.1.abs_diff(w));
        Seen::Waits(o.and_then(|(_, v)| { v.seen = self.frame.get(); if let Is::Here { p, .. } = &v.is { Some(p.clone()) } else { None } }))
    }
    /// Takes in what has come. True if there was something, and the addresses that something has come of.
    pub fn take(&self) -> (bool, bool, bool) {
        let n = std::mem::take(&mut *self.news.lock().unwrap());
        let any = !n.got.is_empty();
        for g in n.got {
            let Some((key, form)) = self.asked.borrow_mut().remove(&g.id) else { continue };
            let mut kept = self.kept.borrow_mut();
            let Some(k) = kept.get_mut(&key) else { continue };
            // One that was given up on is asked for again if it's wanted after all.
            if g.data.is_empty() { if matches!(&k.is, Is::Waits(s) if s.load(Relaxed)) { kept.remove(&key); } else { k.is = Is::Bad; } continue; }
            let (w, h) = (g.w as usize, g.h as usize);
            let round = match form {
                Form::Round(r) => r,
                _ => {
                    let (tw, th) = (key.1 as usize, key.2 as usize);
                    let d = if let Form::Cover(r, top) = form { let mut d = middle(&g.data, w, h, tw, th); corners(&mut d, tw, th, r, top); d } else { trimmed(&g.data, w, h, tw) };
                    k.is = Is::Here { p: Rc::new(Pixels::apart(g.id, key.1, key.2, d)), since: Instant::now(), clear: None };
                    continue;
                }
            };
            let (mut d, clear) = (g.data, None);
            let clear = shine(&d).or(clear);
            if clear.is_none() { corners(&mut d, w, h, round, false); }
            k.is = Is::Here { p: Rc::new(Pixels::apart(g.id, g.w, g.h, d)), since: Instant::now(), clear };
        }
        let (net, cards) = (!n.net.is_empty(), self.cards_at.replace(self.cards.epoch()) != self.cards.epoch());
        for (u, p) in n.net { self.nets.borrow_mut().insert(u, p.map_or(Net::Bad, Net::Here)); }
        (any, net, cards)
    }
    /// All that was asked for is there.
    #[cfg(test)]
    pub fn come(&self) { let v = self.asked.borrow().iter().map(|(id, (k, _))| Got { id: *id, w: k.1, h: k.2, full: (k.1, k.2), mask: false, data: vec![255; (k.1 * k.2 * 4) as usize] }).collect(); self.news.lock().unwrap().got = v; self.take(); }
    /// A frame has been drawn: what wasn't in it is only kept for a while.
    pub fn drawn(&self) {
        let now = self.frame.get();
        self.frame.set(now + 1);
        self.shed(now, SPARE);
    }
    fn shed(&self, now: u64, spare: usize) {
        let mut kept = self.kept.borrow_mut();
        for k in kept.values_mut().filter(|k| k.seen < now) { if let Is::Waits(s) = &k.is { s.store(true, Relaxed); } }
        let size = |k: &Kept| if let Is::Here { p, .. } = &k.is { p.data.len() } else { 0 };
        let mut v: Vec<(u64, Key, usize)> = kept.iter().filter(|(_, k)| k.seen < now && !matches!(k.is, Is::Waits(_))).map(|(i, k)| (k.seen, *i, size(k))).collect();
        v.sort_by_key(|v| std::cmp::Reverse(v.0));
        let mut all = 0;
        for (_, i, n) in v { all += n; if all > spare { kept.remove(&i); } }
    }
    /// Keeps only what's in sight.
    pub fn rest(&self) { self.shed(self.frame.get().saturating_sub(1), 0); self.shots.borrow_mut().clear(); }
}
pub fn is_far(s: &str) -> bool { s.starts_with("https://") || s.starts_with("http://") }
/// The file something written means, from this folder on.
pub fn whole(s: &str, dir: &Path) -> Option<PathBuf> {
    if s.starts_with("file:") { return qingqi::from_uri(s); }
    if s.is_empty() || s.contains("://") || s.starts_with("data:") { return None; }
    let p = if let Some(r) = s.strip_prefix("~/") { qingqi::home().join(r) } else { dir.join(s) };
    if p.exists() || !s.contains('%') { return Some(p); }
    // Addresses in Markdown may be written like those on the net.
    qingqi::from_uri(&format!("file://{}", p.to_str()?))
}

/// How light what can be seen of a picture is, if much of what's behind it can be seen too.
fn shine(d: &[u8]) -> Option<f32> {
    let (mut n, mut open, mut ink, mut light) = (0u32, 0u32, 0.0f32, 0.0f32);
    for p in d.as_chunks::<4>().0.iter().step_by((d.len() / 4 / 20_000).max(1)) {
        n += 1;
        if p[3] < 128 { open += 1; }
        ink += p[3] as f32;
        light += p[0] as f32 * 0.07 + p[1] as f32 * 0.72 + p[2] as f32 * 0.21;
    }
    // The corners of a screenshot may be open too.
    (open * 20 > n).then(|| if ink > 0.0 { light / ink } else { 0.5 })
}
/// What's made of a picture: only its corners are round, it's an icon, or it fills its place, with all of its corners round or only those at the top.
#[derive(Clone, Copy)]
enum Form { Round(f32), Icon, Cover(f32, bool) }
/// How large it has to be drawn to fill this.
fn over(s: &Shot, w: u32, h: u32) -> (u32, u32) {
    let (a, b) = (s.w.max(1) as f32, s.h.max(1) as f32);
    let k = (w as f32 / a).max(h as f32 / b);
    (((a * k).ceil() as u32).clamp(w, 8000), ((b * k).ceil() as u32).clamp(h, 8000))
}
/// The middle of a picture, which is made larger if it's too small to fill that: nobody else does.
fn middle(d: &[u8], w: usize, h: usize, to_w: usize, to_h: usize) -> Vec<u8> {
    let mut out = vec![0; to_w * to_h * 4];
    if w == 0 || h == 0 { return out; }
    if w < to_w || h < to_h {
        let k = (to_w as f32 / w as f32).max(to_h as f32 / h as f32);
        let from = |i: usize, to: usize, n: usize| { let p = ((i as f32 + 0.5 - to as f32 / 2.0) / k + n as f32 / 2.0 - 0.5).clamp(0.0, n as f32 - 1.0); (p as usize, (p as usize + 1).min(n - 1), p.fract()) };
        let across: Vec<_> = (0..to_w).map(|x| from(x, to_w, w)).collect();
        for y in 0..to_h {
            let (a, b, v) = from(y, to_h, h);
            for (x, (l, r, u)) in across.iter().enumerate() { for c in 0..4 {
                let at = |x: usize, y: usize| d[(y * w + x) * 4 + c] as f32;
                out[(y * to_w + x) * 4 + c] = ((at(*l, a) * (1.0 - u) + at(*r, a) * u) * (1.0 - v) + (at(*l, b) * (1.0 - u) + at(*r, b) * u) * v).round() as u8;
            } }
        }
        return out;
    }
    let (cw, ch) = (to_w, to_h);
    let (x, y) = ((w - cw) / 2, (h - ch) / 2);
    for i in 0..ch { out[i * to_w * 4..][..cw * 4].copy_from_slice(&d[((y + i) * w + x) * 4..][..cw * 4]); }
    out
}
/// What there is in a picture in the middle of a square with sides of `n`, without what's empty around it.
fn trimmed(d: &[u8], w: usize, h: usize, n: usize) -> Vec<u8> {
    let ink = |x: usize, y: usize| d[(y * w + x) * 4 + 3] > 24;
    let (x0, x1) = ((0..w).find(|x| (0..h).any(|y| ink(*x, y))).unwrap_or(0), (0..w).rfind(|x| (0..h).any(|y| ink(*x, y))).map_or(w, |x| x + 1));
    let (y0, y1) = ((0..h).find(|y| (0..w).any(|x| ink(x, *y))).unwrap_or(0), (0..h).rfind(|y| (0..w).any(|x| ink(x, *y))).map_or(h, |y| y + 1));
    let (cw, ch) = ((x1 - x0) as f32, (y1 - y0) as f32);
    let k = cw.max(ch).max(1.0) / n as f32;
    // From where to where a pixel is in the picture, as far as that's a part of it.
    let from = |i: usize, c: f32, at: usize| { let a = (i as f32 - (n as f32 - c / k) / 2.0) * k; (a.max(0.0) + at as f32, (a + k).min(c) + at as f32) };
    let mut out = vec![0; n * n * 4];
    for y in 0..n { for x in 0..n {
        let ((a, b), (c, e)) = (from(x, cw, x0), from(y, ch, y0));
        if b <= a || e <= c { continue; }
        let mut sum = [0f32; 4];
        for j in c as usize..(e.ceil() as usize).min(h) { for i in a as usize..(b.ceil() as usize).min(w) {
            let part = ((i + 1) as f32).min(b) - (i as f32).max(a);
            let part = part * (((j + 1) as f32).min(e) - (j as f32).max(c));
            for (s, v) in sum.iter_mut().zip(&d[(j * w + i) * 4..]) { *s += *v as f32 * part; }
        } }
        for (o, s) in out[(y * n + x) * 4..].iter_mut().zip(sum) { *o = (s / (k * k)).round().min(255.0) as u8; }
    } }
    out
}
/// Takes away what's outside of round corners.
fn corners(d: &mut [u8], w: usize, h: usize, round: f32, top: bool) {
    let r = round.min(w as f32 / 2.0).min(h as f32 / 2.0);
    if r < 1.0 { return; }
    let n = r.ceil() as usize;
    for y in 0..n { for x in 0..n {
        let (a, b) = (r - x as f32 - 0.5, r - y as f32 - 0.5);
        let on = if a <= 0.0 || b <= 0.0 { 1.0 } else { (r - (a * a + b * b).sqrt() + 0.5).clamp(0.0, 1.0) };
        if on >= 1.0 { continue; }
        for (x, y) in [(x, y), (w - 1 - x, y), (x, h - 1 - y), (w - 1 - x, h - 1 - y)].into_iter().take(if top { 2 } else { 4 }) { for c in &mut d[(y * w + x) * 4..][..4] { *c = (*c as f32 * on).round() as u8; } }
    } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_svg_says_how_large_it_is() {
        assert_eq!(drawn("<?xml?>\n<svg width=\"24px\" stroke-width='3' height='12'>"), Some((24, 12)));
        assert_eq!(drawn("<svg xmlns=\"x\" viewBox=\"0 0 24 12\" width=\"100%\">"), Some((200, 100)));
        assert_eq!((drawn("<svg stroke-width=\"3\">"), drawn("<html>")), (None, None));
    }
    #[test]
    fn the_middle_of_a_picture_fills_its_place() {
        let s = |w, h| Shot { id: 1, file: PathBuf::new(), w, h, any: false };
        assert_eq!([over(&s(400, 100), 100, 50), over(&s(100, 400), 100, 50), over(&s(1200, 630), 520, 272)], [(200, 50), (100, 400), (520, 273)]);
        let d: Vec<u8> = (0..4 * 2).flat_map(|i| [i as u8; 4]).collect();
        assert_eq!(middle(&d, 4, 2, 2, 2).iter().step_by(4).copied().collect::<Vec<_>>(), [1, 2, 5, 6]);
        assert_eq!(middle(&d, 4, 2, 4, 1).iter().step_by(4).copied().collect::<Vec<_>>(), [0, 1, 2, 3]);
        let d = [0u8, 0, 0, 0, 100, 100, 100, 100];
        assert_eq!(middle(&d, 2, 1, 4, 1).iter().step_by(4).copied().collect::<Vec<_>>(), [0, 25, 75, 100]);
    }
    #[test]
    fn nothing_empty_is_left_around_an_icon() {
        // Four by two of ink, off to one side.
        let mut d = vec![0; 12 * 10 * 4];
        for y in 6..8 { for x in 1..5 { d[(y * 12 + x) * 4..][..4].copy_from_slice(&[40, 80, 120, 255]); } }
        let v = trimmed(&d, 12, 10, 8);
        let row = |y: usize| (0..8).map(|x| v[(y * 8 + x) * 4 + 3]).collect::<Vec<_>>();
        assert_eq!([row(1), row(2), row(5), row(6)], [vec![0; 8], vec![255; 8], vec![255; 8], vec![0; 8]]);
        assert_eq!(v[(3 * 8 + 3) * 4..][..4], [40, 80, 120, 255]);
        assert!(trimmed(&vec![0; 16], 2, 2, 5).iter().all(|b| *b == 0));
    }
    #[test]
    fn only_what_can_be_drawn_anew_is_made_larger() {
        let s = |any| Shot { id: 1, file: "a".into(), w: 100, h: 50, any };
        assert_eq!((s(false).fit(400.0, 400.0), s(true).fit(400.0, 400.0), s(false).fit(50.0, 400.0)), ((100.0, 50.0), (400.0, 200.0), (50.0, 25.0)));
    }
    #[test]
    fn files_are_found_as_they_are_written() {
        let d = std::env::temp_dir().join(format!("pics-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let svg = d.join("一 张.svg");
        std::fs::write(&svg, "<svg width='10' height='20'/>").unwrap();
        let p = Pics::new(None);
        for s in ["一 张.svg", "./一 张.svg", "%E4%B8%80%20%E5%BC%A0.svg", &qingqi::to_uri(&svg)] { assert_eq!(p.named(s, &d).map(|s| (s.w, s.h)), Some((10, 20)), "{s}"); }
        assert!(p.named("https://a.b/一 张.svg", &d).is_none() && p.named("", &d).is_none() && p.named(".", &d).is_none());
        let old = p.named("一 张.svg", &d).unwrap();
        std::fs::write(&svg, "<svg width='100' height='20'/>").unwrap();
        let new = p.named("一 张.svg", &d).unwrap();
        assert!(new.w == 100 && new.id != old.id);
        std::fs::write(d.join("a.png"), "no picture").unwrap();
        assert!(p.named("a.png", &d).is_none());
        std::fs::remove_dir_all(&d).ok();
        assert!(p.named("一 张.svg", &d).is_none());
    }
    #[test]
    fn one_taken_on_its_side_is_known() {
        let mut b = b"\xff\xd8\xff\xe1\0\x22Exif\0\0MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0".to_vec();
        assert!(is_turned(&b));
        let n = b.len(); b[n - 3] = 1;
        assert!(!is_turned(&b) && !is_turned(b"\xff\xd8"));
    }
    #[test]
    fn what_shines_through_and_what_does_not() {
        let mut d = [10u8, 20, 30, 255].repeat(400);
        assert_eq!(shine(&d), None);
        corners(&mut d, 20, 20, 6.0, false);
        assert!(d[3] == 0 && d[(19 * 20 + 19) * 4 + 3] == 0 && d[(10 * 20 + 10) * 4 + 3] == 255 && d[10 * 4 + 3] == 255);
        assert_eq!(shine(&[0u8, 0, 0, 0].repeat(300).into_iter().chain([0, 0, 0, 255].repeat(100)).collect::<Vec<_>>()), Some(0.0));
    }
}
