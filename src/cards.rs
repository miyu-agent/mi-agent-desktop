//! What the pages are called that an answer links to: title, description, site and icon. Each page is asked once and kept on the disk. Nothing is known here of how it's drawn.
//!
//! The addresses come from texts that anybody may have had a hand in. So nothing in the user's own network is ever asked, whatever a name or a redirect says,
//! nothing of the user's goes along, and what comes back is only read as text or as a picture whose kind is known.

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use qingqi::window::Waker;

/// So many are asked at once, and so many more wait. Of more than that the first are forgotten, as they're likely out of sight by now.
const AT_ONCE: usize = 3;
const QUEUE: usize = 200;
/// How long a page may take with all its redirects, and an icon. How much of either is read.
const PAGE_TIME: Duration = Duration::from_secs(8);
const ICON_TIME: Duration = Duration::from_secs(5);
const PAGE: usize = 512 << 10;
const ICON: usize = 256 << 10;
/// The same for the picture of a page.
const SHOT_TIME: Duration = Duration::from_secs(10);
const SHOT: usize = 3 << 20;
/// No picture with more dots than this is drawn, and none with a side that's shorter.
const DOTS: u64 = 30_000_000;
const SMALL: u32 = 64;
const HEAD: usize = 64 << 10;
const HOPS: usize = 5;
/// Longer addresses aren't asked.
const LONG: usize = 2048;
/// How many are kept on the disk, pages and icons each, and how many bytes.
const KEPT: usize = 2000;
const ROOM: u64 = 32 << 20;
/// The same of pictures.
const SHOTS: usize = 200;
const SHOTS_ROOM: u64 = 48 << 20;
/// What most browsers on Linux say, the same for everybody.
const AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0";

/// What's known of a page. All of it is one line each, without anything that could turn the text around it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Card { /** What to call it where there's little room. */ pub name: String, /** Empty if it wouldn't say. */ pub title: String, pub about: String, /** Whose it is. The host, if it doesn't say. */ pub site: String, /** Where the link ends up, without `www.`. */ pub host: String, /** A PNG, JPEG, GIF or WebP. It may come after the rest. */ pub icon: Option<PathBuf>, /** Whose icon it has. */ home: String,
    /** What it says of itself: something to watch, how many seconds of it, and whose it is. */ pub video: bool, pub long: u32, pub by: String,
    /** Where its picture is on the net, and once somebody wanted that, here. */ shot: String, pub picture: Shot }
/// The picture that a page has for uses like this one.
#[derive(Clone, PartialEq, Debug, Default, Hash)]
pub enum Shot { /** It has one, that nobody asked for yet, or that's on the way. */ Waits, Here(PathBuf), #[default] None }

enum Is { Waits, Here(Arc<Card>), /** Not asked again until the program is started anew. */ Bad }
/// A site's icon. `tried` is 1 if only the usual place was looked at, and 2 if the places that a page named were too.
#[derive(Default)]
struct Icon { at: Option<PathBuf>, tried: u8 }
#[derive(Default)]
struct All { off: bool, known: HashMap<String, Is>, queue: VecDeque<(String, bool)>, /** Pages whose picture was asked for. */ shots: HashSet<String>, busy: usize, /** Something was written since it was last looked how much there is. */ wrote: bool, icons: HashMap<String, Icon> }
struct Inner { dir: PathBuf, way: Way, wake: Option<Waker>, epoch: AtomicU64, all: Mutex<All> }
#[derive(Clone)]
pub struct Cards(Arc<Inner>);

impl Cards {
    /// They're kept in `dir`, which is made once there's something to keep.
    pub fn new(dir: PathBuf, wake: Option<Waker>) -> Self { Self::by(dir, wake, Way::default()) }
    fn by(dir: PathBuf, wake: Option<Waker>, way: Way) -> Self { Cards(Arc::new(Inner { dir, way, wake, epoch: AtomicU64::new(0), all: Default::default() })) }
    /// Finds out about a page, unless that's done or on the way. Cheap enough to be called each time the link is laid out.
    pub fn ask(&self, url: &str) {
        let url = bare(url);
        let mut a = self.0.all.lock().unwrap();
        if a.off || a.known.contains_key(url) { return; }
        if !Url::read(url).is_some_and(|u| self.0.way.may(&u) && is_quiet(&u.rest)) { a.known.insert(url.into(), Is::Bad); return; }
        a.known.insert(url.into(), Is::Waits);
        self.wait(a, url, false);
    }
    fn wait(&self, mut a: std::sync::MutexGuard<All>, url: &str, shot: bool) {
        a.queue.push_back((url.into(), shot));
        if a.queue.len() > QUEUE && let Some((u, shot)) = a.queue.pop_front() { if shot { a.shots.remove(&u); } else { a.known.remove(&u); } }
        if a.busy < AT_ONCE { a.busy += 1; let i = self.0.clone(); std::thread::spawn(move || i.work()); }
    }
    /// The same for one that's shown with its picture, which is only loaded for that.
    pub fn show(&self, url: &str) {
        self.ask(url);
        let url = bare(url);
        let mut a = self.0.all.lock().unwrap();
        if a.off || !matches!(a.known.get(url), Some(Is::Here(c)) if c.picture == Shot::Waits) || !a.shots.insert(url.into()) { return; }
        self.wait(a, url, true);
    }
    /// What was written down of a page on an earlier day is known at once, so that nothing comes late of it. That's only a small file.
    pub fn recall(&self, url: &str) {
        let url = bare(url);
        if { let a = self.0.all.lock().unwrap(); a.off || a.known.contains_key(url) } { return; }
        let Some(mut c) = self.0.load(url) else { return };
        if let Some(p) = self.0.drawn(&c.shot).filter(|_| c.picture == Shot::Waits) { c.picture = Shot::Here(p); }
        self.0.put(url, c);
    }
    /// Whether anybody has wanted to know about it.
    #[cfg(test)]
    pub fn was_asked(&self, url: &str) -> bool { self.0.all.lock().unwrap().known.contains_key(bare(url)) }
    /// What's known by now. Until then, and if nothing comes, there's `name_of`.
    pub fn get(&self, url: &str) -> Option<Arc<Card>> {
        let a = self.0.all.lock().unwrap();
        match a.known.get(bare(url)) { Some(Is::Here(c)) if !a.off => Some(c.clone()), _ => None }
    }
    /// Goes up with everything that comes, so that what's laid out with it is laid out again.
    pub fn epoch(&self) -> u64 { self.0.epoch.load(Relaxed) }
    /// Whether anything is asked at all. While it isn't, nothing is known either, so that all links look alike. Being allowed again is also another chance for those that failed.
    pub fn allow(&self, on: bool) {
        let mut a = self.0.all.lock().unwrap();
        if a.off != on { return; }
        a.off = !on;
        a.queue.clear();
        a.shots.clear();
        a.known.retain(|_, k| matches!(k, Is::Here(_)));
        a.icons.retain(|_, i| i.at.is_some());
        self.0.epoch.fetch_add(1, Relaxed);
    }
}
/// Writes down a page as if it had been asked.
#[cfg(test)]
pub fn keep(dir: &Path, url: &str, title: &str, about: &str) {
    let u = Url::read(url).unwrap();
    Cards::new(dir.into(), None).0.store(url, &card(url, &u.shown(), u.site(), title, about, "Site"), "Site");
}
/// The page itself is the same wherever in it the link points.
pub fn bare(url: &str) -> &str { url.split('#').next().unwrap_or(url) }

/// Those that only lead on, so that nobody takes them for the place itself.
const SHORT: [&str; 14] = ["doi.org", "dx.doi.org", "t.co", "youtu.be", "bit.ly", "goo.gl", "g.co", "aka.ms", "b23.tv", "redd.it", "amzn.to", "git.io", "tinyurl.com", "t.cn"];
impl Card {
    /// It ends up at somebody else's, whose name and icon would be taken for those of the link.
    pub fn is_elsewhere(&self, url: &str) -> bool {
        let Some(u) = Url::read(url) else { return false };
        let (a, b) = (u.shown(), self.host.as_str());
        let below = |a: &str, b: &str| a.strip_suffix(b).is_some_and(|r| r.is_empty() || r.ends_with('.'));
        !below(&a, b) && !below(b, &a) && !SHORT.contains(&a.as_str())
    }
}

impl Inner {
    /// Threads end with the queue, so that nothing is left running.
    fn work(&self) {
        loop {
            let mut a = self.all.lock().unwrap();
            // The last one asked for is the one most likely in sight.
            let Some((u, shot)) = a.queue.pop_back() else {
                a.busy -= 1;
                let much = a.busy == 0 && std::mem::take(&mut a.wrote);
                drop(a);
                if much { for d in ["pages", "icons"] { tidy(&self.dir.join(d), KEPT, ROOM); } tidy(&self.dir.join("pictures"), SHOTS, SHOTS_ROOM); }
                return;
            };
            drop(a);
            if shot { self.shot(&u); } else { self.one(&u); }
        }
    }
    /// Asks a site that says it better elsewhere than in its pages. True if it did.
    fn told(&self, url: &str, at: &Url) -> bool {
        let Some(from) = teller(at) else { return false };
        let Some((_, r)) = self.visit(from, As::Told, Instant::now() + ICON_TIME) else { return false };
        let Some([title, by, shot]) = (r.is_good() && r.whole).then(|| told(&r.body)).flatten() else { return false };
        let home = at.site();
        let c = card(url, &at.shown(), home.clone(), &title, "", "YouTube").with(Some(0), &by, &Head { shot, ..Head::default() }.shot(at));
        self.store(url, &c, "YouTube");
        self.put(url, c);
        self.icon(&home, at, vec![], 1);
        true
    }
    /// Gets the picture of a page that's known. What's no picture, or no good as one, is as if there were none.
    fn shot(&self, url: &str) {
        let Some(from) = (match self.all.lock().unwrap().known.get(url) { Some(Is::Here(c)) => Some(c.shot.clone()), _ => None }) else { return };
        let name = self.dir.join("pictures").join(hash(&from));
        let p = self.drawn(&from).or_else(|| {
            let (_, r) = self.visit(Url::read(&from)?, As::Shot, Instant::now() + SHOT_TIME)?;
            let (kind, w, h) = crate::files::picture(&r.body).filter(|_| r.is_good() && r.whole)?;
            let end = kind.strip_prefix("image/").filter(|e| PICTURES.contains(e))?;
            if w.min(h) < SMALL || w as u64 * h as u64 > DOTS || self.is_off() { return None; }
            let p = name.with_extension(end);
            write(&p, &r.body)?;
            Some(p)
        });
        let mut a = self.all.lock().unwrap();
        if a.off { return; }
        a.wrote = true;
        if let Some(Is::Here(c)) = a.known.get_mut(url) { Arc::make_mut(c).picture = p.map_or(Shot::None, Shot::Here); }
        drop(a);
        self.came();
    }
    /// The picture from there, if it was loaded before.
    fn drawn(&self, from: &str) -> Option<PathBuf> { let n = self.dir.join("pictures").join(hash(from)); PICTURES.iter().map(|e| n.with_extension(e)).find(|p| p.is_file()) }
    fn is_off(&self) -> bool { self.all.lock().unwrap().off }
    fn one(&self, url: &str) {
        if let Some(c) = self.load(url) { return self.put(url, c); }
        let Some(u) = Url::read(url) else { return };
        if self.told(url, &u) { return; }
        let Some((at, r)) = self.visit(u.clone(), As::Page, Instant::now() + PAGE_TIME) else {
            if let Some(k) = self.all.lock().unwrap().known.get_mut(url) { *k = Is::Bad; }
            return;
        };
        if at != u && self.told(url, &at) { return; }
        let page = (r.is_good() && r.is_page()).then(|| read(&text(&r.body, &r.kind))).filter(|p| !is_gate(&u, &at, &p.title));
        let (home, links) = match &page { Some(p) => (at.site(), p.icons(&at)), None => (u.site(), vec![]) };
        match &page {
            Some(p) => { let c = card(url, &at.shown(), home.clone(), &p.title, &p.about, &p.site).with(p.film(&u, &at), &p.by, &p.shot(&at)); self.store(url, &c, &p.site); self.put(url, c); }
            // There is something, only nothing that may be read. Its site may still have an icon.
            None => self.put(url, card(url, &u.shown(), home.clone(), "", "", "")),
        }
        self.icon(&home, if page.is_some() { &at } else { &u }, links, 1 + page.is_some() as u8);
    }
    fn put(&self, url: &str, mut c: Card) {
        let there = self.stored(&c.home);
        let mut a = self.all.lock().unwrap();
        if a.off { return; }
        if let Some(p) = there { a.icons.insert(c.home.clone(), Icon { at: Some(p), tried: 2 }); }
        c.icon = a.icons.get(&c.home).and_then(|i| i.at.clone());
        a.known.insert(url.into(), Is::Here(Arc::new(c)));
        drop(a);
        self.came();
    }
    fn came(&self) { self.epoch.fetch_add(1, Relaxed); if let Some(w) = &self.wake { w.wake(); } }

    /// Gets the site's icon if nobody has, and gives it to all of its pages.
    fn icon(&self, home: &str, at: &Url, links: Vec<Url>, how: u8) {
        { let mut a = self.all.lock().unwrap(); let i = a.icons.entry(home.into()).or_default(); if i.at.is_some() || i.tried >= how { return; } i.tried = how; }
        let end = Instant::now() + ICON_TIME;
        let got = links.into_iter().take(2).chain(join(at, "/favicon.ico")).find_map(|u| {
            let (_, r) = self.visit(u, As::Icon, end)?;
            // A page that says there's nothing is no picture either.
            if r.is_good() && r.whole { drawable(&r.body) } else { None }
        });
        let Some((end, b)) = got else { return };
        let p = self.dir.join("icons").join(format!("{}.{end}", hash(home)));
        if self.is_off() || write(&p, &b).is_none() { return; }
        let mut a = self.all.lock().unwrap();
        a.wrote = true;
        a.icons.insert(home.into(), Icon { at: Some(p.clone()), tried: 2 });
        for k in a.known.values_mut() { if let Is::Here(c) = k && c.home == home { Arc::make_mut(c).icon = Some(p.clone()); } }
        drop(a);
        self.came();
    }
    fn stored(&self, home: &str) -> Option<PathBuf> { let n = self.dir.join("icons").join(hash(home)); PICTURES.iter().map(|e| n.with_extension(e)).find(|p| p.is_file()) }
    /// One line each. What they mean is worked out anew when they're read, so that it can be done better one day.
    fn store(&self, url: &str, c: &Card, site: &str) {
        if self.is_off() { return; }
        let s = format!("card 2\n{url}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n", c.host, c.home, c.title, c.about, clean(site, 80), if c.video { c.long.to_string() } else { String::new() }, c.by, c.shot);
        if write(&self.dir.join("pages").join(hash(url)), s.as_bytes()).is_some() { self.all.lock().unwrap().wrote = true; }
    }
    fn load(&self, url: &str) -> Option<Card> {
        let mut s = String::new();
        std::fs::File::open(self.dir.join("pages").join(hash(url))).ok()?.take(16 << 10).read_to_string(&mut s).ok()?;
        let v: Vec<&str> = s.strip_suffix('\n')?.split('\n').collect();
        let ["card 2", u, host, home, title, about, site, long, by, shot] = v[..] else { return None };
        (u == url && !host.is_empty() && !home.is_empty()).then(|| card(url, host, home.into(), title, about, site).with(long.parse().ok(), by, shot))
    }

    /// Follows redirects by itself, as each of them may lead to where it mustn't.
    fn visit(&self, mut u: Url, page: As, end: Instant) -> Option<(Url, Reply)> {
        for _ in 0..=HOPS {
            if self.is_off() { return None; }
            let r = self.way.get(&u, page, end)?;
            if !r.is_moved() { return Some((u, r)); }
            u = join(&u, &r.to)?;
        }
        None
    }
}

/// The kinds of pictures that are kept, as their files end.
const PICTURES: [&str; 4] = ["png", "jpeg", "gif", "webp"];
/// What something is asked for as.
#[derive(Clone, Copy, PartialEq)]
enum As { Page, Icon, Shot, /** JSON. */ Told }
/// How the net is reached. Tests have names and a server of their own.
struct Way { names: fn(&str) -> Vec<IpAddr>, env: fn(&str) -> Option<String>, /** The one port of this computer that may be asked. */ #[cfg(test)] near: u16 }
impl Default for Way {
    fn default() -> Self { Way { names: |h| (h, 0).to_socket_addrs().map(|a| a.map(|a| a.ip()).collect()).unwrap_or_default(), env: |k| std::env::var(k).ok(), #[cfg(test)] near: 0 } }
}
struct Reply { code: u16, kind: String, /** Where it is instead. */ to: String, body: Vec<u8>, /** There was no more than was to be read. */ whole: bool }
impl Reply {
    fn is_good(&self) -> bool { (200..300).contains(&self.code) }
    fn is_moved(&self) -> bool { matches!(self.code, 301 | 302 | 303 | 307 | 308) && !self.to.is_empty() }
    fn is_page(&self) -> bool { let k = self.kind.split(';').next().unwrap_or("").trim(); k.eq_ignore_ascii_case("text/html") || k.eq_ignore_ascii_case("application/xhtml+xml") }
    /// What comes before the page itself, and where that begins. None while there's not enough.
    fn read(b: &[u8]) -> Option<(Self, usize)> {
        let mut at = 0;
        loop {
            let n = at + b[at..].windows(4).position(|w| w == b"\r\n\r\n")? + 4;
            let s = String::from_utf8_lossy(&b[at..n]);
            let code = s.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
            at = n;
            // "Continue" and the like come before the answer.
            if (100..200).contains(&code) { continue; }
            let of = |k: &str| s.lines().skip(1).filter_map(|l| l.split_once(':')).find(|l| l.0.eq_ignore_ascii_case(k)).map(|l| l.1.trim().to_owned()).unwrap_or_default();
            return Some((Reply { code, kind: of("content-type"), to: of("location"), body: vec![], whole: true }, at));
        }
    }
}
const PROXIES: [&str; 8] = ["http_proxy", "HTTP_PROXY", "https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY"];
impl Way {
    fn is_near(&self, _ip: IpAddr, _port: u16) -> bool { #[cfg(test)] { _ip == Ipv4Addr::LOCALHOST && _port == self.near } #[cfg(not(test))] { false } }
    /// What can be told from the address alone.
    fn may(&self, u: &Url) -> bool { match u.ip() { Some(ip) => self.takes(ip, u.port), None => is_public(&u.host) } }
    /// The proxy for it, if the user has one. As curl has it, `HTTP_PROXY` isn't one, since a web server may set that for others.
    fn proxy(&self, u: &Url) -> Option<String> {
        let of = |k: &str| (self.env)(k).filter(|v| !v.trim().is_empty());
        let p = (if u.tls { of("https_proxy").or_else(|| of("HTTPS_PROXY")) } else { of("http_proxy") }).or_else(|| of("all_proxy")).or_else(|| of("ALL_PROXY"))?;
        let not = of("no_proxy").or_else(|| of("NO_PROXY")).unwrap_or_default();
        if not.split([',', ' ']).map(|e| e.trim_start_matches("*.").trim_start_matches('.').to_ascii_lowercase()).any(|e| e == "*" || !e.is_empty() && (u.host == e || u.host.strip_suffix(&e).is_some_and(|r| r.ends_with('.')))) { return None; }
        // It's the proxy that finds names, never this computer for it.
        Some(if let Some(r) = p.strip_prefix("socks5://") { format!("socks5h://{r}") } else if let Some(r) = p.strip_prefix("socks4://") { format!("socks4a://{r}") } else { p })
    }
    /// The addresses of a name, only those that may be asked. A name that has others too keeps these, as some proxies answer with one of each kind.
    fn find(&self, u: &Url, end: Instant) -> Vec<IpAddr> { let mut v = self.found(u, end); v.retain(|ip| self.takes(*ip, u.port)); v.dedup(); v }
    fn takes(&self, ip: IpAddr, port: u16) -> bool { is_open(ip) && !is_beside(ip, &std::fs::read_to_string("/proc/net/if_inet6").unwrap_or_default()) || self.is_near(ip, port) }
    fn found(&self, u: &Url, end: Instant) -> Vec<IpAddr> {
        let (tx, rx) = mpsc::channel();
        let (names, host) = (self.names, u.host.clone());
        // It can take much longer than there's time, and can't be told to stop.
        std::thread::spawn(move || { tx.send(names(&host)).ok(); });
        rx.recv_timeout(end.saturating_duration_since(Instant::now())).unwrap_or_default()
    }
    /// Asks for one thing, without following it anywhere. What's no use is given up on as soon as that's known.
    fn get(&self, u: &Url, page: As, end: Instant) -> Option<Reply> {
        if !self.may(u) { return None; }
        let mut c = Command::new("curl");
        // First of all none of the user's own settings. `-g` as brackets would make many addresses of one.
        c.args(["-q", "-g", "-s", "-i", "--suppress-connect-headers", "--compressed", "--proto", "=http,https", "-A", AGENT, "-H", if page == As::Page { "Accept: text/html,application/xhtml+xml;q=0.9,*/*;q=0.1" } else { "Accept: image/*,*/*;q=0.1" }]);
        for k in PROXIES { c.env_remove(k); }
        // By its environment, as others can see what a program is started with, and there may be a password in it.
        if let Some(p) = self.proxy(u) {
            // It finds the name itself. Where that leads nowhere but into the user's own network, it isn't told to.
            if u.ip().is_none() { let v = self.found(u, end); if !v.is_empty() && !v.iter().any(|ip| self.takes(*ip, u.port)) { return None; } }
            c.env("all_proxy", p);
        }
        else if u.ip().is_none() {
            let v = self.find(u, end);
            if v.is_empty() { return None; }
            // It goes to what was looked at. If it asked again, it could be told something else.
            let v: Vec<String> = v.iter().map(|ip| if ip.is_ipv6() { format!("[{ip}]") } else { ip.to_string() }).collect();
            c.args(["--resolve", &format!("{}:{}:{}", u.host, u.port, v.join(","))]);
        }
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { return None; }
        c.args(["--max-time", &format!("{:.2}", left.as_secs_f32().max(0.05)), "--", &u.text()]);
        qingqi::process::die_with_us(&mut c);
        let mut c = c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().ok()?;
        let r = c.stdout.take().and_then(|o| hear(o, page));
        if r.as_ref().is_none_or(|r| r.1) { c.kill().ok(); }
        let ok = c.wait().ok()?.success();
        r.filter(|r| r.1 || ok).map(|r| r.0)
    }
}
/// Reads an answer as far as it's of use. True if there may be more of it.
fn hear(mut o: impl Read, page: As) -> Option<(Reply, bool)> {
    let (mut b, mut part, most, page) = (vec![], [0; 16 << 10], match page { As::Page => PAGE, As::Icon | As::Told => ICON, As::Shot => SHOT }, page == As::Page);
    let mut r: Option<(Reply, usize)> = None;
    loop {
        let n = o.read(&mut part).ok()?;
        let was = b.len();
        b.extend_from_slice(&part[..n]);
        if r.is_none() {
            r = Reply::read(&b);
            if r.as_ref().is_none_or(|r| r.1 > HEAD) && (n == 0 || b.len() > HEAD) { return None; }
        }
        let Some((h, at)) = &r else { continue };
        let (much, at) = (b.len() - at > most, *at);
        // Only what's in the head of a page is wanted.
        let over = page && b[was.saturating_sub(8).max(at)..].windows(6).any(|w| w.eq_ignore_ascii_case(b"</head"));
        let vain = !h.is_good() || page && !h.is_page();
        if n > 0 && !much && !over && !vain { continue; }
        let mut h = r?.0;
        if !vain { b.truncate(at + most); b.drain(..at); h.body = b; h.whole = !much; }
        return Some((h, n > 0));
    }
}

/// An address on the net. It's put together again from its parts, so that what was looked at and what's asked for can't be two things.
#[derive(Clone, PartialEq, Debug)]
struct Url { tls: bool, /** In small letters, and in those that names on the net are made of. */ host: String, port: u16, /** With its slash, without what's behind `#`. */ rest: String }
impl Url {
    fn read(s: &str) -> Option<Self> {
        if s.len() > LONG || s.chars().any(char::is_control) { return None; }
        let (kind, r) = bare(s).split_once("://")?;
        let tls = if kind.eq_ignore_ascii_case("https") { true } else if kind.eq_ignore_ascii_case("http") { false } else { return None };
        let (whom, rest) = r.split_at(r.find(['/', '?']).unwrap_or(r.len()));
        // A name and password would be in the part before `@`, which no host has.
        let (h, p) = whom.split_at(if whom.starts_with('[') { whom.find(']')? + 1 } else { whom.find(':').unwrap_or(whom.len()) });
        let port = match p.strip_prefix(':') { None if p.is_empty() => 0, Some("") => 0, Some(p) if p.bytes().all(|b| b.is_ascii_digit()) => p.parse().ok().filter(|p| *p != 0)?, _ => return None };
        let mut t = String::from(if rest.starts_with('/') { "" } else { "/" });
        for b in rest.bytes() { if b.is_ascii_graphic() && !b"\"<>\\^`{|}".contains(&b) { t.push(b as char); } else { t += &format!("%{b:02X}"); } }
        Some(Url { tls, host: host(h)?, port: if port != 0 { port } else if tls { 443 } else { 80 }, rest: t })
    }
    fn text(&self) -> String { format!("{}{}", self.origin(), self.rest) }
    fn origin(&self) -> String { let s = if self.tls { "https" } else { "http" }; if self.port == if self.tls { 443 } else { 80 } { format!("{s}://{}", self.host) } else { format!("{s}://{}:{}", self.host, self.port) } }
    fn ip(&self) -> Option<IpAddr> { self.host.trim_matches(['[', ']']).parse().ok() }
    /// As people know it.
    fn shown(&self) -> String { let h = self.host.strip_prefix("www.").filter(|r| r.contains('.')).unwrap_or(&self.host); h.into() }
    /// What an icon belongs to.
    fn site(&self) -> String { if matches!(self.port, 80 | 443) { self.shown() } else { format!("{}:{}", self.shown(), self.port) } }
}
fn host(h: &str) -> Option<String> {
    if let Some(h) = h.strip_prefix('[') { return Some(format!("[{}]", h.strip_suffix(']')?.parse::<Ipv6Addr>().ok()?)); }
    let h = h.replace('。', ".").to_lowercase();
    let h = h.strip_suffix('.').unwrap_or(&h);
    let v: Vec<String> = h.split('.').map(|l| if l.is_ascii() { Some(l.into()) } else { puny(l) }).collect::<Option<_>>()?;
    let last = v.last()?;
    // `127.1` and `0x7f000001` are addresses too for many programs. Only what's written in full is one here.
    if (last.bytes().all(|b| b.is_ascii_digit()) || last.starts_with("0x")) && h.parse::<Ipv4Addr>().is_err() { return None; }
    let ok = |l: &String| (1..=63).contains(&l.len()) && !l.starts_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let h = v.join(".");
    (v.iter().all(ok) && h.len() <= 253).then_some(h)
}
/// Part of a name in letters of other scripts, as it's written on the net (RFC 3492).
fn puny(l: &str) -> Option<String> {
    let v: Vec<u32> = l.chars().map(|c| c as u32).collect();
    // Wide and other forms of common letters would have to be made those first.
    if v.len() > 63 || l.chars().any(|c| !c.is_ascii() && (!c.is_alphanumeric() || ('\u{ff00}'..'\u{fff0}').contains(&c))) { return None; }
    let mut out: String = l.chars().filter(char::is_ascii).collect();
    let basic = out.len() as u32;
    if basic > 0 { out.push('-'); }
    let (mut n, mut d, mut bias, mut done) = (128u32, 0u32, 72u32, basic);
    while (done as usize) < v.len() {
        let m = *v.iter().filter(|c| **c >= n).min()?;
        d = d.checked_add((m - n).checked_mul(done + 1)?)?;
        n = m;
        for c in &v {
            if *c < n { d += 1; }
            if *c != n { continue; }
            let (mut q, mut k) = (d, 36);
            loop {
                let t = k.max(bias + 1).min(bias + 26) - bias;
                let i = if q < t { q } else { t + (q - t) % (36 - t) };
                out.push(if i < 26 { b'a' + i as u8 } else { b'0' + i as u8 - 26 } as char);
                if q < t { break; }
                q = (q - t) / (36 - t);
                k += 36;
            }
            let mut e = if done == basic { d / 700 } else { d / 2 };
            e += e / (done + 1);
            let mut k = 0;
            while e > 455 { e /= 35; k += 36; }
            bias = k + 36 * e / (e + 38);
            (d, done) = (0, done + 1);
        }
        (d, n) = (d + 1, n + 1);
    }
    Some(format!("xn--{out}"))
}
/// What something written in a page or a redirect means there.
fn join(at: &Url, to: &str) -> Option<Url> {
    let to = to.trim();
    let path = at.rest.split('?').next().unwrap_or("/");
    let i = to.find([':', '/', '?', '#']);
    Url::read(&if i.is_some_and(|i| to[i..].starts_with(':')) { to.into() }
        else if to.starts_with("//") { format!("{}:{to}", if at.tls { "https" } else { "http" }) }
        else if to.starts_with('/') { format!("{}{to}", at.origin()) }
        else if to.starts_with('?') { format!("{}{path}{to}", at.origin()) }
        else { format!("{}{}{to}", at.origin(), &path[..=path.rfind('/')?]) })
}
/// It's a name that means the same everywhere, and not one of somebody's own network.
fn is_public(h: &str) -> bool {
    const OWN: [&str; 14] = ["localhost", "localdomain", "local", "internal", "intranet", "private", "lan", "home", "corp", "arpa", "test", "example", "invalid", "onion"];
    h.rsplit_once('.').is_some_and(|(_, end)| !OWN.contains(&end))
}
/// Whether an address is out on the net. 198.18.0.0/15 is for tests of networks, but proxies on this computer answer with it for every name.
fn is_beside(ip: IpAddr, own: &str) -> bool {
    // With IPv6 what's in the same house has addresses of the whole net, and they begin alike.
    let IpAddr::V6(ip) = ip else { return false };
    let half = format!("{:032x}", u128::from(ip));
    own.lines().filter(|l| l.split_whitespace().nth(3) == Some("00")).any(|l| l.get(..16) == Some(&half[..16]))
}
/// Whether an address may be asked without anybody having pressed it. One that's good for something only once isn't used up, and one that carries what isn't an address doesn't get anywhere.
fn is_quiet(rest: &str) -> bool {
    const DO: [&str; 26] = ["confirm", "confirmation", "verify", "verification", "unsubscribe", "token", "reset", "invite", "invitation", "magic", "login", "signin", "logout", "signout", "auth", "oauth", "oauth2", "activate", "delete", "approve", "accept", "callback", "secret", "password", "signature", "apikey"];
    let low = rest.to_ascii_lowercase();
    let query = rest.split_once('?').map_or("", |r| r.1);
    let long = |w: &str| w.len() >= 24 && w.bytes().any(|b| b.is_ascii_digit()) && w.bytes().any(|b| b.is_ascii_alphabetic());
    rest.len() <= 300 && query.len() <= 64 && !low.split(|c: char| !c.is_ascii_alphanumeric()).any(|w| DO.contains(&w) || long(w))
}
fn is_open(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => { let [a, b, c, _] = ip.octets(); !matches!((a, b, c), (0 | 10 | 127 | 224.., ..) | (100, 64..=127, _) | (169, 254, _) | (172, 16..=31, _) | (192, 168, _) | (192, 0, 0 | 2) | (192, 88, 99) | (198, 51, 100) | (203, 0, 113)) }
        IpAddr::V6(ip) => match ip.segments() {
            // How networks without IPv4 reach it, which leads wherever the address in it does.
            [0x64, 0xff9b, 0, 0, 0, 0, a, b] => is_open(Ipv4Addr::from((a as u32) << 16 | b as u32).into()),
            // Tunnels lead to such addresses as well, and the others are only for examples.
            [0x2001, 0 | 0xdb8, ..] | [0x2002, ..] | [0x3fff, ..] => false,
            [a, ..] => a & 0xe000 == 0x2000,
        },
    }
}

/// What to call a page that nobody has asked yet.
pub fn name_of(url: &str) -> String { github(url).unwrap_or_else(|| Url::read(url).map_or_else(|| clean(bare(url), 80), |u| u.shown())) }
/// What's on GitHub is known by its address better than by its title.
fn github(url: &str) -> Option<String> {
    const OWN: [&str; 52] = ["about", "account", "apps", "codespaces", "collections", "contact", "copilot", "customer-stories", "dashboard", "enterprise", "events", "explore", "features", "github-copilot", "home", "issues", "join", "login", "logos", "logout", "marketplace", "mobile", "models", "new", "newsroom", "nonprofit", "notifications", "organizations", "orgs", "partners", "password_reset", "premium-support", "pricing", "pulls", "readme", "resources", "search", "security", "sessions", "settings", "signup", "site", "social-impact", "solutions", "sponsors", "stars", "team", "topics", "trending", "trust-center", "users", "why-github"];
    let u = Url::read(url).filter(|u| u.shown() == "github.com")?;
    let v: Vec<&str> = u.rest.split('?').next()?.split('/').filter(|s| !s.is_empty()).collect();
    let [owner, repo, more @ ..] = &v[..] else { return None };
    if OWN.contains(&&*owner.to_ascii_lowercase()) { return None; }
    let all = format!("{owner}/{}", repo.strip_suffix(".git").unwrap_or(repo));
    Some(clean(&match more {
        ["issues" | "pull" | "discussions", n, ..] if n.bytes().all(|b| b.is_ascii_digit()) => format!("{all}#{n}"),
        ["blob" | "blame", _, .., file] => unescape(file),
        _ => all,
    }, 80))
}
fn unescape(s: &str) -> String {
    let (b, mut v, mut i) = (s.as_bytes(), vec![], 0);
    while i < b.len() { if b[i] == b'%' && let Some(n) = s.get(i + 1..i + 3).filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit())).and_then(|h| u8::from_str_radix(h, 16).ok()) { v.push(n); i += 3; } else { v.push(b[i]); i += 1; } }
    String::from_utf8_lossy(&v).into_owned()
}
fn card(url: &str, host: &str, home: String, title: &str, about: &str, site: &str) -> Card {
    let (mut title, mut about, site) = (clean(title, 200), clean(about, 300), clean(site, 80));
    // What this one adds to all of its pages.
    if host == "bilibili.com" || host.ends_with(".bilibili.com") {
        for t in ["_bilibili", "_哔哩哔哩"] { if let Some(r) = title.strip_suffix(t) { title.truncate(r.len()); } }
        if let Some(n) = about.find("视频播放量 ") { about.truncate(n); }
        about.truncate(about.trim_end_matches([' ', ',', '，', '-']).len());
        if about.starts_with("{$") { about.clear(); }
    }
    let (short, tail) = short(&title, &site, host);
    let site = if !site.is_empty() { site } else { tail.unwrap_or_else(|| host.into()) };
    Card { name: github(url).unwrap_or_else(|| if says(&short) { short } else { site.clone() }), title, about, site, host: host.into(), icon: None, home, ..Card::default() }
}
impl Card {
    /// What it's called where whose it is stands below that.
    pub fn title(&self) -> &str { if self.title.starts_with(&self.name) && !self.name.is_empty() { &self.name } else { &self.title } }
    fn with(self, long: Option<u32>, by: &str, shot: &str) -> Self { Card { video: long.is_some(), long: long.unwrap_or(0), by: clean(by, 60), shot: shot.into(), picture: if shot.is_empty() { Shot::None } else { Shot::Waits }, ..self } }
}
/// Something more than that this is where it begins.
fn says(s: &str) -> bool { !["home", "homepage", "home page", "index", "welcome", "untitled", "首页", "主页"].contains(&&*s.to_lowercase()) && s.chars().any(char::is_alphanumeric) }
/// A title without the site's name at its end, and that name if it's surely one.
fn short(t: &str, site: &str, host: &str) -> (String, Option<String>) {
    let plain = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase();
    let is_site = |s: &str| { let s = plain(s); !s.is_empty() && (s == plain(site) || s == plain(host) || host.rsplit('.').skip(1).map(plain).any(|l| l.len() > 2 && s.contains(&l))) };
    let last = |v: &[&'static str]| v.iter().filter_map(|s| t.rfind(s).map(|i| (i, *s))).max_by_key(|s| s.0);
    // Chinese sites often leave out the spaces, where others would mean one word.
    let Some((i, sep)) = last(&[" - ", " | ", " · ", " – ", " — ", " • ", " :: ", "｜"]).or_else(|| last(&["-", "_", "|", "—"]).filter(|_| !t.is_ascii())) else { return (t.into(), None) };
    let (rest, tail) = (t[..i].trim(), t[i + sep.len()..].trim());
    let (n, sure) = (tail.chars().count(), is_site(tail));
    let likely = site.is_empty() && match sep { "-" | "|" | "—" => false, "_" => n <= 12 && !tail.is_ascii(), _ => n <= 24 };
    if n == 0 || n > 40 || !sure && !likely { return (t.into(), None); }
    // What says nothing without the site's name isn't shortened to that, but gives way to it.
    (if says(rest) || sure { rest.into() } else { t.into() }, sure.then(|| tail.into()))
}
/// One line of so many characters, without those that can't be seen but change what's around them.
fn clean(s: &str, most: usize) -> String {
    let mut out = String::new();
    let mut n = 0;
    for w in s.split(|c: char| c.is_whitespace() || c.is_control()) {
        let mut first = true;
        for c in w.chars().filter(|c| !matches!(c, '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e007f}')) {
            let space = first && !out.is_empty();
            if n + space as usize >= most { return out + "…"; }
            if space { out.push(' '); n += 1; }
            first = false;
            out.push(c);
            n += 1;
        }
    }
    out
}
/// It's not the page, but something in front of it: a check for robots, or where one signs in.
fn is_gate(asked: &Url, at: &Url, title: &str) -> bool {
    const CHECKS: [&str; 42] = ["just a moment", "one moment, please", "please wait", "attention required", "access denied", "access to this page has been denied", "are you a robot", "are you human", "robot check", "robot or human", "captcha", "security check", "security verification", "vercel security checkpoint", "client challenge", "verify you are human", "human verification", "bot verification", "verification required", "verifying your browser", "checking your browser", "checking your browser before accessing", "pardon our interruption", "making sure you're not a bot", "ddos-guard", "forbidden", "403 forbidden", "error", "blocked", "redirecting", "请稍候", "安全验证", "百度安全验证", "人机验证", "访问验证", "安全访问验证", "验证码", "滑动验证", "身份验证", "访问被拒绝", "页面跳转", "正在跳转"];
    const SIGNS_IN: [&str; 6] = ["sign in", "log in", "login", "登录", "用户登录", "请登录"];
    const DOORS: [&str; 13] = ["login", "signin", "sign-in", "sign_in", "logon", "sso", "oauth", "oauth2", "authorize", "passport", "accounts", "captcha", "challenge"];
    let is_door = |u: &Url| { let r = u.rest.split('?').next().unwrap_or("").to_ascii_lowercase(); r.split(['/', '.']).chain(u.host.split('.').take(1)).any(|s| DOORS.contains(&s)) };
    let t = clean(title, 200).to_lowercase().replace('’', "'");
    // Only the whole of it, as others write about such things.
    let is = |v: &[&str]| std::iter::once(&*t).chain([" | ", " - ", " · "].iter().filter_map(|s| t.split_once(s).map(|t| t.0))).any(|s| v.contains(&s.trim().trim_end_matches(['.', '…', '!', '?', '？', '！', ' '])));
    is(&CHECKS) || !is_door(asked) && (is_door(at) || is(&SIGNS_IN))
}

/// What the head of a page says.
#[derive(Default)]
struct Head { title: String, about: String, site: String, base: String, links: Vec<(u32, String)>, /** Where its picture is, whether it's something to watch, how long as it says that, and whose. */ shot: String, film: bool, long: String, by: String }
/// Where YouTube says what something is that's to be watched there. Its pages are written by a script, so there's nothing in them.
fn teller(u: &Url) -> Option<Url> {
    let path = u.rest.split('?').next().unwrap_or("");
    let first = |s: &str| s.split('/').next().unwrap_or("").to_owned();
    let id = match u.shown().as_str() {
        "youtu.be" => first(&path[1..]),
        "youtube.com" | "m.youtube.com" => if path == "/watch" { u.rest.split(['?', '&']).find_map(|p| p.strip_prefix("v="))?.to_owned() } else { first(path.strip_prefix("/shorts/")?) },
        _ => return None,
    };
    if id.is_empty() || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') { return None; }
    Url::read(&format!("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3D{id}"))
}
/// The title it says, whose it is and where its picture is.
fn told(b: &[u8]) -> Option<[String; 3]> {
    let v: serde_json::Value = serde_json::from_slice(b).ok()?;
    let v = ["title", "author_name", "thumbnail_url"].map(|k| v[k].as_str().unwrap_or("").to_owned());
    (!v[0].trim().is_empty()).then_some(v)
}
impl Head {
    /// Where its picture is, as an address that may be asked.
    fn shot(&self, at: &Url) -> String {
        let base = join(at, &self.base).filter(|_| !self.base.is_empty());
        let Some(mut u) = Some(self.shot.trim()).filter(|s| !s.is_empty()).and_then(|s| join(base.as_ref().unwrap_or(at), s)) else { return String::new() };
        // This one only names a very small one, and what's asked for of it is behind the sign.
        if u.host.ends_with(".hdslb.com") && let Some(n) = u.rest.find('@') { u.rest.truncate(n); }
        u.text()
    }
    /// How many seconds there are to watch, 0 if it doesn't say, and nothing if it's something else.
    fn film(&self, from: &Url, at: &Url) -> Option<u32> {
        let is = |u: &Url| { let r = u.rest.as_str(); match u.shown().as_str() { "youtube.com" | "m.youtube.com" => r.starts_with("/watch") || r.starts_with("/shorts/"), "bilibili.com" | "m.bilibili.com" => r.starts_with("/video/") || r.starts_with("/bangumi/play/"), "vimeo.com" => r[1..].starts_with(|c: char| c.is_ascii_digit()), _ => false } };
        (self.film || is(from) || is(at)).then(|| lasts(&self.long))
    }
    /// Where its icons are, the one of the best size first.
    fn icons(&self, at: &Url) -> Vec<Url> {
        let base = join(at, &self.base).filter(|_| !self.base.is_empty());
        let mut v: Vec<_> = self.links.iter().collect();
        v.sort_by_key(|l| l.0);
        v.iter().filter_map(|l| join(base.as_ref().unwrap_or(at), &l.1)).collect()
    }
}
/// How far a size is from what's wanted: it's shown in 16 to about 48 pixels.
fn off_by(side: u32) -> u32 { match side { 32..=64 => 0, 65..=192 => 3, 24..=31 => 4, 193.. => 6, _ => 5 } }
/// Seconds, as a number or as `PT1H2M3S`.
fn lasts(s: &str) -> u32 {
    let s = s.trim();
    if let Ok(n) = s.parse::<f64>() { return n.clamp(0.0, 1e6) as u32; }
    let Some(s) = s.strip_prefix("PT") else { return 0 };
    let (mut all, mut n) = (0u32, 0u32);
    for c in s.chars() { match c { '0'..='9' => n = n.saturating_mul(10).saturating_add(c as u32 - 48), 'H' | 'M' | 'S' => { all = all.saturating_add(n.saturating_mul(match c { 'H' => 3600, 'M' => 60, _ => 1 })); n = 0; } '.' => break, _ => return 0 } }
    all.min(1_000_000)
}
fn read(s: &str) -> Head {
    let low = s.to_ascii_lowercase();
    let (mut h, mut i, mut title) = (Head::default(), 0, None);
    // Those who share it write one title, and those who read it see the other. The first is made for uses like this one.
    let mut said: [String; 17] = Default::default();
    const SAID: [&str; 17] = ["og:title", "twitter:title", "og:description", "description", "twitter:description", "og:site_name", "application-name", "og:image:secure_url", "og:image", "og:image:url", "twitter:image", "twitter:image:src", "video:duration", "og:video:duration", "duration", "author", "og:type"];
    while let Some(n) = s[i..].find('<') {
        i += n + 1;
        if s[i..].starts_with("!--") { let Some(n) = s[i..].find("-->") else { break }; i += n + 3; continue; }
        let n = s[i..].bytes().take_while(u8::is_ascii_alphanumeric).count();
        if n == 0 { continue; }
        let name = &low[i..i + n];
        i += n;
        let (a, n) = parts(&s[i..]);
        i += n;
        let of = |k: &str| a.iter().find(|a| a.0 == k).map_or("", |a| &a.1);
        match name {
            "body" => break,
            "title" | "script" | "style" => {
                let Some(n) = low[i..].find(&format!("</{name}")) else { break };
                if name == "title" && title.is_none() { title = Some(plain(&s[i..i + n])); }
                i += n;
            }
            "meta" => { let k = ["property", "name", "itemprop"].map(of).into_iter().find(|k| !k.is_empty()).unwrap_or(""); if let Some(j) = SAID.iter().position(|s| k.trim().eq_ignore_ascii_case(s)) && said[j].trim().is_empty() { said[j] = of("content").into(); } }
            "base" if h.base.is_empty() => h.base = of("href").into(),
            "link" if h.links.len() < 32 && !of("href").is_empty() => {
                let rel = of("rel").to_ascii_lowercase();
                let (touch, icon) = (rel.contains("apple-touch-icon"), rel.split_whitespace().any(|r| r == "icon"));
                if !touch && !icon { continue; }
                let sizes = of("sizes").to_ascii_lowercase();
                let vector = sizes.contains("any") || of("type").contains("svg") || bare(of("href")).split('?').next().is_some_and(|h| h.ends_with(".svg"));
                let size = sizes.split_whitespace().filter_map(|s| s.split_once('x')?.0.parse().ok()).map(off_by).min();
                // One for a dark window only is likely not to be seen in a light one.
                h.links.push((if vector { 1 } else { size.unwrap_or(if touch { 3 } else { 2 }) } + if of("media").is_empty() { 0 } else { 10 }, of("href").into()));
            }
            _ => {}
        }
    }
    let [a, b, c, d, e, f, g, p1, p2, p3, p4, p5, l1, l2, l3, by, kind] = said;
    let first = |v: Vec<String>| v.into_iter().find(|s| !s.trim().is_empty()).unwrap_or_default();
    (h.title, h.about, h.site) = (first(vec![a, title.unwrap_or_default(), b]), first(vec![c, d, e]), first(vec![f, g]));
    (h.shot, h.long, h.by, h.film) = (first(vec![p1, p2, p3, p4, p5]), first(vec![l1, l2, l3]), by, kind.trim().to_ascii_lowercase().starts_with("video"));
    h
}
/// What's written in a tag, and where it ends.
fn parts(s: &str) -> (Vec<(String, String)>, usize) {
    let (b, mut i, mut v) = (s.as_bytes(), 0, vec![]);
    let space = |i: &mut usize| while b.get(*i).is_some_and(u8::is_ascii_whitespace) { *i += 1; };
    loop {
        while b.get(i).is_some_and(|c| c.is_ascii_whitespace() || *c == b'/') { i += 1; }
        if b.get(i).is_none_or(|c| *c == b'>') { return (v, (i + 1).min(b.len())); }
        let from = i;
        i += 1;
        while b.get(i).is_some_and(|c| !c.is_ascii_whitespace() && !b"/>=".contains(c)) { i += 1; }
        let key = s[from..i].to_ascii_lowercase();
        space(&mut i);
        if b.get(i) != Some(&b'=') { v.push((key, String::new())); continue; }
        i += 1;
        space(&mut i);
        let q = b.get(i).copied().filter(|c| *c == b'"' || *c == b'\'');
        if q.is_some() { i += 1; }
        let from = i;
        while b.get(i).is_some_and(|c| match q { Some(q) => *c != q, None => !c.is_ascii_whitespace() && *c != b'>' }) { i += 1; }
        v.push((key, plain(&s[from..i])));
        if q.is_some() && i < b.len() { i += 1; }
    }
}
/// Text as it's meant, where some characters are written by their names or numbers.
fn plain(s: &str) -> String {
    const SIGNS: &str = "amp& lt< gt> quot\" apos' nbsp\u{a0} iexcl¡ cent¢ pound£ yen¥ sect§ uml¨ copy© laquo« reg® deg° plusmn± sup2² sup3³ acute´ micro\u{b5} para¶ middot· raquo» frac14¼ frac12½ frac34¾ iquest¿ times× divide÷ ndash– mdash— lsquo‘ rsquo’ sbquo‚ ldquo“ rdquo” bdquo„ bull• hellip… lsaquo‹ rsaquo› euro€ trade™ larr← uarr↑ rarr→ darr↓ harr↔ minus− infin∞ ne≠ le≤ ge≥ asymp≈ zwnj\u{200c} zwj\u{200d} lrm\u{200e} rlm\u{200f} shy\u{ad} ensp\u{2002} emsp\u{2003} thinsp\u{2009} lpar( rpar) lsqb[ rsqb] lbrack[ rbrack] vert| verbar| colon: comma, period. num# excl! quest? commat@ sol/ bsol\\ lowbar_ dollar$ percnt% ast* plus+ equals= semi;";
    /// Those with a large first letter mean the large one.
    const LETTERS: &str = "agraveà aacuteá acircâ atildeã aumlä aringå aeligæ ccedilç egraveè eacuteé ecircê eumlë igraveì iacuteí icircî iumlï ethð ntildeñ ograveò oacuteó ocircô otildeõ oumlö oslashø ugraveù uacuteú ucircû uumlü yacuteý thornþ szligß yumlÿ oeligœ scaronš";
    /// What these numbers mean in pages, and what they were in old Windows.
    const OLD: &str = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ";
    let Some(mut i) = s.find('&') else { return s.into() };
    let (mut out, mut from) = (String::with_capacity(s.len()), 0);
    loop {
        let r = &s[i + 1..];
        let got = if let Some(n) = r.strip_prefix('#') {
            let (n, base) = n.strip_prefix(['x', 'X']).map_or((n, 10), |n| (n, 16));
            let k = n.bytes().take_while(|b| (*b as char).is_digit(base)).count();
            (k > 0).then(|| {
                let c = match u32::from_str_radix(&n[..k], base) { Ok(c @ 0x80..=0x9f) => OLD.chars().nth(c as usize - 0x80), Ok(c) if c > 0 => char::from_u32(c), _ => None }.unwrap_or('\u{fffd}');
                (c, r.len() - n.len() + k + n[k..].starts_with(';') as usize)
            })
        } else {
            // In addresses `&copy=1` is what it looks like, so that these have to end properly.
            let k = r.bytes().take_while(u8::is_ascii_alphanumeric).count();
            let of = |all: &str, w: &str| all.split_ascii_whitespace().find_map(|n| n.strip_prefix(w).filter(|c| c.chars().count() == 1)?.chars().next());
            let large = r.starts_with(|c: char| c.is_ascii_uppercase());
            if k == 0 || !r[k..].starts_with(';') { None } else { of(SIGNS, &r[..k]).or_else(|| of(LETTERS, &r[..k].to_ascii_lowercase()).and_then(|c| if large { c.to_uppercase().next() } else { Some(c) })).map(|c| (c, k + 1)) }
        };
        out += &s[from..i];
        from = i;
        if let Some((c, n)) = got { out.push(c); from = i + 1 + n; }
        let Some(n) = s[from.max(i + 1)..].find('&') else { break };
        i = from.max(i + 1) + n;
    }
    out + &s[from..]
}
/// A page as text, by what it says of itself.
fn text(b: &[u8], kind: &str) -> String {
    let name = |s: &str| -> String { s.trim_start_matches([' ', '"', '\'']).chars().take_while(|c| c.is_ascii_alphanumeric() || "-_:.".contains(*c)).take(40).collect::<String>().to_ascii_lowercase() };
    let after = |s: &str| s.find("charset").and_then(|i| s[i + 7..].trim_start().strip_prefix('=').map(name)).filter(|n| !n.is_empty());
    let told = || {
        let s = String::from_utf8_lossy(&b[..b.len().min(4096)]).to_ascii_lowercase();
        s.match_indices("<meta").find_map(|(i, _)| after(s[i..].split('>').next()?))
    };
    let set = if b.starts_with(b"\xef\xbb\xbf") { "utf-8".into() } else if b.starts_with(b"\xff\xfe") || b.starts_with(b"\xfe\xff") { "utf-16".into() } else { after(&kind.to_ascii_lowercase()).or_else(told).unwrap_or_default() };
    // Browsers take the smaller sets for those that grew out of them, and so do those who write pages.
    let set = match &*set { "" | "utf-8" | "utf8" => return String::from_utf8_lossy(b).into_owned(), "gb2312" | "gbk" | "x-gbk" | "gb_2312-80" => "gb18030", "iso-8859-1" | "latin1" | "us-ascii" | "ascii" => "cp1252", "shift_jis" | "shift-jis" | "sjis" | "x-sjis" => "cp932", "euc-kr" | "ks_c_5601-1987" => "cp949", "big5" => "big5-hkscs", s => s };
    convert(b, set).unwrap_or_else(|| String::from_utf8_lossy(b).into_owned())
}
fn convert(b: &[u8], set: &str) -> Option<String> {
    if !set.starts_with(|c: char| c.is_ascii_alphanumeric()) { return None; }
    let mut c = Command::new("iconv");
    c.args(["-c", "-f", set, "-t", "UTF-8"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    qingqi::process::die_with_us(&mut c);
    let mut c = c.spawn().ok()?;
    let mut i = c.stdin.take()?;
    // It doesn't take everything before it has given something.
    let o = std::thread::scope(|s| { s.spawn(move || i.write_all(b).ok()); c.wait_with_output() }).ok()?;
    // It isn't content with a page that was cut off within a character, but has done the rest.
    String::from_utf8(o.stdout).ok().filter(|s| !s.is_empty())
}

/// A picture that can be drawn here, and what kind it is. What's in an ICO is taken out of it, as nothing says how large that would be.
fn drawable(b: &[u8]) -> Option<(&'static str, Vec<u8>)> {
    if b.starts_with(&[0, 0, 1, 0]) { return ico(b).map(|b| ("png", b)); }
    if let Some((k, w, h)) = crate::files::picture(b) { return ((8..=1024).contains(&w) && (8..=1024).contains(&h)).then(|| (&k["image/".len()..], b.to_vec())); }
    // An SVG is more of a program than a picture, and not worth that.
    None
}
fn le(b: &[u8], i: usize, n: usize) -> Option<u32> { Some(b.get(i..i.checked_add(n)?)?.iter().rev().fold(0, |a, b| a << 8 | *b as u32)) }
/// The best of the pictures in an ICO, as a PNG.
fn ico(b: &[u8]) -> Option<Vec<u8>> {
    let mut v: Vec<_> = (0..le(b, 4, 2)?.min(64) as usize).filter_map(|i| { let e = 6 + i * 16; let side = match *b.get(e)? { 0 => 256, w => w as u32 }; Some((off_by(side), std::cmp::Reverse((le(b, e + 6, 2)?, side)), le(b, e + 8, 4)? as usize, le(b, e + 12, 4)? as usize)) }).collect();
    v.sort();
    v.into_iter().find_map(|(.., n, at)| { let d = b.get(at..at.checked_add(n)?.min(b.len()))?; if matches!(crate::files::picture(d), Some(("image/png", 1..=256, 1..=256))) { Some(d.to_vec()) } else { bitmap(d) } })
}
/// A bitmap as it is in an ICO: from the bottom up, and then which of its dots are there at all.
fn bitmap(b: &[u8]) -> Option<Vec<u8>> {
    let (head, w, h, bits) = (le(b, 0, 4)? as usize, le(b, 4, 4)? as usize, le(b, 8, 4)? as usize / 2, le(b, 14, 2)? as usize);
    if !(40..=124).contains(&head) || !(1..=256).contains(&w) || !(1..=256).contains(&h) || le(b, 16, 4)? != 0 || !matches!(bits, 1 | 4 | 8 | 24 | 32) { return None; }
    let colors = if bits > 8 { 0 } else { match le(b, 32, 4)? as usize { 0 => 1 << bits, n => n.min(256) } };
    let (at, row, bare) = (head + colors * 4, (w * bits).div_ceil(32) * 4, w.div_ceil(32) * 4);
    let mut d = vec![0; w * h * 4];
    for y in 0..h { for x in 0..w {
        let r = at + (h - 1 - y) * row;
        let p = match bits { 24 | 32 => b.get(r + x * bits / 8..)?.get(..3)?, _ => { let i = *b.get(r + x * bits / 8)? as usize >> (8 - bits - x * bits % 8) & ((1 << bits) - 1); if i >= colors { return None; } b.get(head + i * 4..)?.get(..3)? } };
        let there = if bits == 32 { *b.get(r + x * 4 + 3)? } else { let m = b.get(at + h * row + (h - 1 - y) * bare + x / 8).copied().unwrap_or(0); if m >> (7 - x % 8) & 1 == 0 { 255 } else { 0 } };
        d[(y * w + x) * 4..][..4].copy_from_slice(&[p[2], p[1], p[0], there]);
    } }
    // Old ones leave this out, and mean that all of it can be seen.
    if d.iter().skip(3).step_by(4).all(|a| *a == 0) { d.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255); }
    Some(png(w, h, &d))
}
/// As plain as a PNG can be. They're small enough not to be packed.
fn png(w: usize, h: usize, d: &[u8]) -> Vec<u8> {
    let rows: Vec<u8> = d.chunks_exact(w * 4).flat_map(|r| std::iter::once(0).chain(r.iter().copied())).collect();
    let mut z = vec![0x78, 1];
    let n = rows.len().div_ceil(65535);
    for (i, c) in rows.chunks(65535).enumerate() { let l = c.len() as u16; z.push((i + 1 == n) as u8); z.extend(l.to_le_bytes()); z.extend((!l).to_le_bytes()); z.extend(c); }
    let (a, b) = rows.iter().fold((1u32, 0u32), |(a, b), x| { let a = (a + *x as u32) % 65521; (a, (b + a) % 65521) });
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = [w as u32, h as u32].map(u32::to_be_bytes).concat();
    head.extend([8, 6, 0, 0, 0]);
    for (k, d) in [(b"IHDR", &head), (b"IDAT", &z), (b"IEND", &vec![])] {
        out.extend((d.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend(k);
        out.extend(d);
        let crc = !out[from..].iter().fold(!0u32, |c, b| (0..8).fold(c ^ *b as u32, |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }));
        out.extend(crc.to_be_bytes());
    }
    out
}

fn hash(s: &str) -> String { let mut h = DefaultHasher::new(); s.hash(&mut h); format!("{:016x}", h.finish()) }
/// Nobody ever finds half of it, or somebody else's to read.
fn write(p: &Path, b: &[u8]) -> Option<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    static NEXT: AtomicU32 = AtomicU32::new(0);
    std::fs::DirBuilder::new().recursive(true).mode(0o700).create(p.parent()?).ok()?;
    let new = p.with_extension(format!("{}-{}.new", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&new).and_then(|mut f| f.write_all(b)).and_then(|()| std::fs::rename(&new, p)).inspect_err(|_| { std::fs::remove_file(&new).ok(); }).ok()
}
/// Forgets the oldest of more than that many, or that much, and what another run left behind half written.
fn tidy(d: &Path, most: usize, room: u64) {
    let mut v: Vec<_> = std::fs::read_dir(d).into_iter().flatten().flatten().filter_map(|e| { let m = e.metadata().ok()?; Some((m.modified().ok()?, m.len(), e.path())) }).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0));
    let mut all = 0;
    for (i, (t, n, p)) in v.into_iter().enumerate() {
        all += n;
        if i >= most || all > room || p.extension().is_some_and(|e| e == "new") && t.elapsed().is_ok_and(|t| t > Duration::from_secs(3600)) { std::fs::remove_file(p).ok(); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    /// A server that answers as `say` has it, and what it was asked.
    fn serve(say: fn(&str, u16) -> Vec<u8>) -> (u16, Arc<Mutex<Vec<String>>>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let (port, asked) = (l.local_addr().unwrap().port(), Arc::new(Mutex::new(vec![])));
        let all = asked.clone();
        std::thread::spawn(move || for c in l.incoming() {
            let (mut c, all) = (c.unwrap(), all.clone());
            std::thread::spawn(move || {
                let (mut b, mut part) = (vec![], [0; 4096]);
                while !b.windows(4).any(|w| w == b"\r\n\r\n") { let n = c.read(&mut part).unwrap_or(0); if n == 0 { return; } b.extend(&part[..n]); }
                let s = String::from_utf8(b).unwrap();
                let path = s.split(' ').nth(1).unwrap().to_owned();
                all.lock().unwrap().push(s);
                if path == "/slow" { std::thread::sleep(Duration::from_secs(60)); }
                c.write_all(&say(&path, port)).ok();
                // More and more of it, until nobody listens.
                if path == "/endless" { while c.write_all(&[b'x'; 65536]).is_ok() {} }
            });
        });
        (port, asked)
    }
    fn answer(kind: &str, b: &[u8]) -> Vec<u8> { [format!("HTTP/1.1 200 OK\r\nSet-Cookie: a=b\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", b.len()).as_bytes(), b].concat() }
    fn moved(to: &str) -> Vec<u8> { format!("HTTP/1.1 302 Found\r\nLocation: {to}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").into_bytes() }
    fn page(title: &str) -> Vec<u8> { answer("text/html", format!("<title>{title}</title>").as_bytes()) }
    fn names(h: &str) -> Vec<IpAddr> {
        let own = IpAddr::from([127, 0, 0, 1]);
        match h { "inside.page.net" => vec![[10, 0, 0, 1].into(), "fd00::1".parse().unwrap()], "none.page.net" => vec![], "both.page.net" => vec![[192, 168, 1, 1].into(), own], _ => vec![own] }
    }
    fn folder(n: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("cards-{n}-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); d }
    fn cards(d: &Path, near: u16) -> Cards { Cards::by(d.into(), None, Way { names, env: |_| None, near }) }
    /// Waits until there's nothing left to do.
    fn done(c: &Cards) { let t = Instant::now(); while c.0.all.lock().unwrap().busy > 0 { assert!(t.elapsed() < Duration::from_secs(30)); std::thread::sleep(Duration::from_millis(5)); } }
    fn one(c: &Cards, url: &str) -> Option<Arc<Card>> { c.ask(url); done(c); c.get(url) }

    #[test]
    fn a_page_is_asked_once_and_kept() {
        let (port, asked) = serve(|p, _| match p {
            "/a?b=1" => answer("text/html; charset=utf-8", "<!doctype html><html><head><!-- <title>no</title> --><script>var a = '<title>no</title>'</script><title>A &amp; B&nbsp;&#8212; it&#39;s\n here | Site</title><meta name=description content='What it&rsquo;s about'><meta property=\"og:site_name\" content=\"Site\"><link rel='icon' sizes=16x16 href=small.png><link rel=icon sizes=48x48 href='good.png?a=1&amp;b=2'></head><body><title>no</title>".as_bytes()),
            "/good.png?a=1&b=2" => answer("image/png", &png(48, 48, &[9; 48 * 48 * 4])),
            _ => page("Another"),
        });
        let d = folder("once");
        let c = cards(&d, port);
        let url = format!("http://www.page.net:{port}/a?b=1#there");
        assert_eq!((c.get(&url), c.epoch()), (None, 0));
        let k = one(&c, &url).unwrap();
        assert_eq!((&*k.name, &*k.title, &*k.about, &*k.site, &*k.host), ("A & B — it's here", "A & B — it's here | Site", "What it’s about", "Site", "page.net"));
        assert_eq!(crate::files::picture(&std::fs::read(k.icon.as_ref().unwrap()).unwrap()), Some(("image/png", 48, 48)));
        assert_eq!((c.epoch(), asked.lock().unwrap().len()), (2, 2));
        for r in &*asked.lock().unwrap() { let r = r.to_lowercase(); assert!(!r.contains("cookie") && !r.contains("referer") && !r.contains("authorization") && !r.contains("there") && !r.contains("curl"), "{r}"); }
        // Again, elsewhere in it, and in another run.
        assert_eq!(one(&c, url.trim_end_matches("#there")), Some(k.clone()));
        let c = cards(&d, port);
        assert_eq!((one(&c, &url), asked.lock().unwrap().len()), (Some(k.clone()), 2));
        // Another page of the site has the icon at once.
        let o = one(&c, &format!("http://page.net:{port}/b")).unwrap();
        assert_eq!((&*o.name, &o.icon, asked.lock().unwrap().len()), ("Another", &k.icon, 3));
        use std::os::unix::fs::PermissionsExt;
        for (p, m) in [(d.join("pages"), 0o700), (d.join("pages").join(hash(bare(&url))), 0o600), (k.icon.clone().unwrap(), 0o600)] { assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, m, "{p:?}"); }
        // What's broken is asked for anew.
        std::fs::write(d.join("pages").join(hash(bare(&url))), "card 2\nhalf").unwrap();
        assert_eq!((one(&cards(&d, port), &url).map(|k| k.name.clone()), asked.lock().unwrap().len()), (Some("A & B — it's here".into()), 4));
        assert!(std::fs::read_dir(d.join("pages")).unwrap().flatten().all(|e| !e.path().to_string_lossy().ends_with(".new")));
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn a_picture_comes_only_for_who_wants_it() {
        let (port, asked) = serve(|p, port| match p {
            "/a" => page("A</title><meta property=og:image content=p.png><meta property=og:type content=video.other><meta property=video:duration content=213><meta name=author content=' Some\none'><title>"),
            "/p.png" => answer("image/png", &png(120, 80, &[9; 120 * 80 * 4])),
            "/small" => page("B</title><meta name=twitter:image content=/s.png><title>"), "/s.png" => answer("image/png", &png(20, 80, &[9; 20 * 80 * 4])),
            "/inside" => page("C</title><meta property=og:image content=/away><title>"), "/away" => moved("http://192.168.1.1/x.png"),
            "/svg" => page("D</title><meta property=og:image content=/v><title>"), "/v" => answer("image/svg+xml", b"<svg/>"),
            "/self" => page(&format!("E</title><meta property=og:image content='http://localhost:{port}/p.png'><title>")),
            "/none" => page("F"),
            _ => b"HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        });
        let d = folder("pictures");
        let c = cards(&d, port);
        let at = |p: &str| format!("http://page.net:{port}{p}");
        let k = one(&c, &at("/a")).unwrap();
        assert_eq!((&k.picture, k.video, k.long, &*k.by), (&Shot::Waits, true, 213, "Some one"));
        assert!(!asked.lock().unwrap().iter().any(|r| r.contains("p.png")));
        let shown = |c: &Cards, u: &str| { c.show(u); done(c); c.show(u); done(c); c.get(u).unwrap().picture.clone() };
        let Shot::Here(p) = shown(&c, &at("/a")) else { panic!() };
        assert_eq!(crate::files::picture(&std::fs::read(&p).unwrap()), Some(("image/png", 120, 80)));
        for u in ["/small", "/inside", "/svg", "/self", "/none"] { assert_eq!(shown(&c, &at(u)), Shot::None, "{u}"); }
        // In another run nothing is asked for again.
        let n = asked.lock().unwrap().len();
        let c = cards(&d, port);
        assert_eq!((shown(&c, &at("/a")), asked.lock().unwrap().len()), (Shot::Here(p), n));
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn some_sites_are_asked_elsewhere() {
        let t = |s: &str| teller(&Url::read(s).unwrap()).map(|t| t.text());
        let y = Some("https://www.youtube.com/oembed?format=json&url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Da_-1".to_owned());
        for u in ["https://www.youtube.com/watch?v=a_-1", "https://m.youtube.com/watch?t=3&v=a_-1", "https://youtu.be/a_-1?si=x", "https://youtube.com/shorts/a_-1/"] { assert_eq!(t(u), y, "{u}"); }
        for u in ["https://www.youtube.com/watch?v=", "https://www.youtube.com/@who", "https://www.youtube.com/watch?v=a%26b", "https://notyoutube.com/watch?v=a", "https://youtu.be/"] { assert_eq!(t(u), None, "{u}"); }
        assert_eq!(told(br#"{"title":"T","author_name":"O","thumbnail_url":"https://i.ytimg.com/a.jpg"}"#), Some(["T".into(), "O".into(), "https://i.ytimg.com/a.jpg".into()]));
        assert_eq!((told(b"{}"), told(b"Not Found")), (None, None));
        let c = |t: &str, a: &str| card("https://www.bilibili.com/video/BV1/", "bilibili.com", "bilibili.com".into(), t, a, "哔哩哔哩");
        let k = c("一个视频_哔哩哔哩_bilibili", "说明, 视频播放量 12、弹幕量 3");
        assert_eq!((&*k.title, &*k.about, &*k.name), ("一个视频", "说明", "一个视频"));
        assert_eq!(&*c("A_哔哩哔哩_bilibili", "{$0}, 视频播放量 undefined").about, "");
    }
    #[test]
    fn it_is_known_what_is_to_be_watched() {
        assert_eq!(["213", "12.7", "PT3M33S", "PT1H2M3S", "PT5M", "soon", "", "-4", "PT99999999999S"].map(lasts), [213, 12, 213, 3723, 300, 0, 0, 0, 1_000_000]);
        let u = |s: &str| Url::read(s).unwrap();
        let f = |s: &str| Head::default().film(&u(s), &u(s));
        assert_eq!(["https://www.youtube.com/watch?v=a", "https://www.bilibili.com/video/BV1/", "https://vimeo.com/12", "https://vimeo.com/about", "https://www.youtube.com/@who", "https://a.org/video/1"].map(f), [Some(0), Some(0), Some(0), None, None, None]);
        let h = Head { shot: "//i0.hdslb.com/bfs/a.jpg@100w_100h_1c.png".into(), ..Head::default() };
        assert_eq!(h.shot(&u("https://www.bilibili.com/video/BV1/")), "https://i0.hdslb.com/bfs/a.jpg");
    }
    #[test]
    fn redirects_are_looked_at_each_time() {
        let (port, asked) = serve(|p, port| match p {
            "/ok" => moved("there/?x"), "/there/?x" => moved(&format!("//both.page.net:{port}/end")), "/end" => page("The end"),
            "/ip" => moved(&format!("http://127.0.0.1:{}/x", port ^ 1)), "/private" => moved("http://192.168.1.1/x"), "/name" => moved("http://inside.page.net/x"), "/local" => moved("http://localhost/x"), "/short" => moved("http://127.1/x"), "/six" => moved("http://[::ffff:127.0.0.1]/x"),
            "/file" => moved("file:///etc/passwd"), "/user" => moved(&format!("http://a:b@page.net:{port}/end")),
            "/round" => moved("/round"), "/in" => moved("/login?next=/in"), "/login?next=/in" => page("Shop"),
            _ => b"HTTP/1.1 404 No\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec(),
        });
        let d = folder("moved");
        let c = cards(&d, port);
        let at = |p: &str| format!("http://page.net:{port}{p}");
        let k = one(&c, &at("/ok")).unwrap();
        assert_eq!((&*k.name, &*k.host), ("The end", "both.page.net"));
        for p in ["/ip", "/private", "/name", "/local", "/short", "/six", "/file", "/user", "/round"] { asked.lock().unwrap().clear(); assert_eq!(one(&c, &at(p)), None, "{p}"); assert_eq!(asked.lock().unwrap().len(), if p == "/round" { HOPS + 1 } else { 1 }, "{p}"); }
        let k = one(&c, &at("/in")).unwrap();
        assert_eq!((&*k.name, &*k.title), ("page.net", ""));
        // Nor is it asked in the first place.
        asked.lock().unwrap().clear();
        for u in [&format!("http://127.0.0.1:{}/", port ^ 1), "http://inside.page.net/", "http://none.page.net/", "http://10.1.2.3/", "http://0x7f.1/", "http://2130706433/", "http://[::1]/", "http://router/", "http://printer.local/", "ftp://page.net/", "file:///etc/passwd", "-o/tmp/x", &format!("http://a@page.net:{port}/end"), &format!("http://page.net:{port}\\@b.net/end")] { assert_eq!(one(&c, u), None, "{u}"); }
        assert!(asked.lock().unwrap().is_empty());
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn too_much_too_slow_and_not_a_page() {
        let (port, asked) = serve(|p, _| match p {
            "/endless" => b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nConnection: close\r\n\r\n<title>Long</title>".to_vec(),
            "/check" => page("Just a moment..."),
            "/denied" => page("Access denied | shop.net used Cloudflare to restrict access"),
            "/about" => page("Access denied for user root - Answers"),
            "/file.pdf" => answer("application/pdf", b"<title>no</title>"),
            "/gone" => b"HTTP/1.1 404 No\r\nContent-Type: text/html\r\nContent-Length: 17\r\nConnection: close\r\n\r\n<title>404</title>".to_vec(),
            "/favicon.ico" => answer("image/png", &vec![b'x'; ICON + 1]),
            _ => vec![],
        });
        let d = folder("much");
        let c = cards(&d, port);
        let at = |p: &str| format!("http://page.net:{port}{p}");
        assert_eq!(one(&c, &at("/endless")).unwrap().name, "Long");
        for p in ["/check", "/denied", "/file.pdf", "/gone"] { let k = one(&c, &at(p)).unwrap(); assert_eq!((&*k.name, &*k.title, &k.icon), ("page.net", "", &None), "{p}"); }
        assert_eq!(one(&c, &at("/about")).unwrap().name, "Access denied for user root");
        assert_eq!(one(&c, &at("/empty")), None);
        // One icon was tried for the page that could name one, and one for the others at most.
        assert!(asked.lock().unwrap().iter().filter(|r| r.contains("/favicon.ico")).count() <= 2);
        // What wasn't got isn't kept for the next run.
        assert_eq!(std::fs::read_dir(d.join("pages")).unwrap().count(), 2);
        let (t, w) = (Instant::now(), Way { names, env: |_| None, near: port });
        assert!(w.get(&Url::read(&at("/slow")).unwrap(), As::Page, t + Duration::from_millis(400)).is_none() && t.elapsed() < Duration::from_secs(3));
        // Finding the name counts too.
        let w = Way { names: |_| { std::thread::sleep(Duration::from_secs(20)); vec![] }, env: |_| None, near: port };
        let t = Instant::now();
        assert!(w.get(&Url::read(&at("/x")).unwrap(), As::Page, t + Duration::from_millis(200)).is_none() && t.elapsed() < Duration::from_secs(3));
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn off_asks_nothing() {
        let (port, asked) = serve(|_, _| page("There"));
        let d = folder("off");
        let c = cards(&d, port);
        let u = format!("http://page.net:{port}/");
        c.allow(false);
        assert!(one(&c, &u).is_none() && asked.lock().unwrap().is_empty());
        c.allow(true);
        assert_eq!(one(&c, &u).unwrap().name, "There");
        c.allow(false);
        assert_eq!(c.get(&u), None);
        c.allow(true);
        assert_eq!(c.get(&u).unwrap().name, "There");
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn only_so_many_at_once() {
        static NOW: AtomicU32 = AtomicU32::new(0);
        static MOST: AtomicU32 = AtomicU32::new(0);
        let (port, asked) = serve(|p, _| { let n = NOW.fetch_add(1, Relaxed) + 1; MOST.fetch_max(n, Relaxed); std::thread::sleep(Duration::from_millis(if p == "/favicon.ico" { 0 } else { 20 })); NOW.fetch_sub(1, Relaxed); page("x") });
        let d = folder("queue");
        let c = cards(&d, port);
        for i in 0..QUEUE + 40 { c.ask(&format!("http://page.net:{port}/{i}")); }
        // The first of those that didn't fit can be asked for again.
        assert!(c.0.all.lock().unwrap().queue.len() <= QUEUE && c.0.all.lock().unwrap().known.len() < QUEUE + 40);
        c.0.all.lock().unwrap().queue.drain(..QUEUE - 30);
        done(&c);
        assert!(MOST.load(Relaxed) <= AT_ONCE as u32 && asked.lock().unwrap().len() < 60);
        std::fs::remove_dir_all(d).ok();
    }
    #[test]
    fn a_proxy_finds_the_names() {
        let (port, asked) = serve(|_, _| page("By proxy"));
        static PORT: AtomicU32 = AtomicU32::new(0);
        PORT.store(port as u32, Relaxed);
        let w = Way { names: |_| panic!("asked"), env: |k| match k { "http_proxy" => Some(format!("http://127.0.0.1:{}", PORT.load(Relaxed))), "NO_PROXY" => Some("localhost, .own.net".into()), _ => None }, near: 0 };
        let get = |u: &str| w.get(&Url::read(u)?, As::Page, Instant::now() + Duration::from_secs(5));
        assert_eq!(read(&text(&get("http://page.net/a").unwrap().body, "")).title, "By proxy");
        assert!(asked.lock().unwrap()[0].starts_with("GET http://page.net/a "));
        for u in ["http://10.0.0.1/", "http://localhost/", "http://a.lan/", "http://box/"] { assert!(get(u).is_none(), "{u}"); }
        assert_eq!(asked.lock().unwrap().len(), 1);
        let p = |u: &str| w.proxy(&Url::read(u).unwrap()).is_some();
        assert_eq!((p("http://a.own.net/"), p("http://own.net/"), p("http://down.net/"), p("https://page.net/")), (false, false, true, false));
        let w = Way { names, env: |k| (k == "ALL_PROXY").then(|| "socks5://127.0.0.1:1".into()), near: 0 };
        assert_eq!(w.proxy(&Url::read("https://a.net").unwrap()).as_deref(), Some("socks5h://127.0.0.1:1"));
    }
    #[test]
    fn which_addresses_are_out_there() {
        for a in ["0.0.0.0", "10.0.0.1", "100.64.0.1", "100.127.9.9", "127.0.0.1", "127.9.9.9", "169.254.169.254", "172.16.0.1", "172.31.9.9", "192.0.0.1", "192.168.0.1", "224.0.0.1", "255.255.255.255", "::", "::1", "::ffff:8.8.8.8", "::ffff:127.0.0.1", "::127.0.0.1", "fc00::1", "fd12::1", "fe80::1", "fec0::1", "ff02::1", "2002:7f00:1::", "2001:0:1::", "2001:db8::1", "64:ff9b::7f00:1", "64:ff9b:1::1"] { assert!(!is_open(a.parse().unwrap()), "{a}"); }
        for a in ["1.1.1.1", "100.63.0.1", "100.128.0.1", "172.15.0.1", "172.32.0.1", "198.18.0.5", "198.19.255.1", "192.0.1.1", "2606:4700::1111", "2001:4860:4860::8888", "64:ff9b::808:808"] { assert!(is_open(a.parse().unwrap()), "{a}"); }
    }
    #[test]
    fn addresses_are_put_together_again() {
        let u = |s: &str| Url::read(s).map(|u| u.text());
        for (a, b) in [("HTTPS://Page.NET", "https://page.net/"), ("http://page.net:80?a b", "http://page.net/?a%20b"), ("https://page.net.:8443/a#b", "https://page.net:8443/a"), ("https://a.net/中?\"{x}", "https://a.net/%E4%B8%AD?%22%7Bx%7D"), ("https://例子.中国/", "https://xn--fsqu00a.xn--fiqs8s/"), ("https://Bücher.de/", "https://xn--bcher-kva.de/"), ("https://[2606:4700:0::1]:444/", "https://[2606:4700::1]:444/"), ("http://1.1.1.1/", "http://1.1.1.1/")] { assert_eq!(u(a).as_deref(), Some(b), "{a}"); }
        for a in ["", "page.net", "http://", "http:///a", "http://a..b/", "http://a.net:0/", "http://a.net:99999/", "http://a.net:+80/", "http://a.net:80:80/", "http://1.2.3/", "http://010.0.0.1/", "http://1.2.3.0x4/", "http://a b.net/", "http://a%2eb.net/", "http://-a.net/", "http://[::1%25lo]/", "http://ａ.net/", "http://a.net/\n", "javascript:alert(1)", "http://a,b.net/", "http://*.net/"] { assert_eq!(u(a), None, "{a}"); }
        let at = Url::read("https://a.net/b/c?d/e").unwrap();
        for (a, b) in [("x.png", "https://a.net/b/x.png"), ("/x", "https://a.net/x"), ("//b.net/x", "https://b.net/x"), ("?x", "https://a.net/b/c?x"), ("http://b.net", "http://b.net/"), (" x:y/z", ""), ("data:image/png;base64,", "")] { assert_eq!(join(&at, a).map(|u| u.text()).unwrap_or_default(), b, "{a}"); }
    }
    #[test]
    fn names_say_the_most() {
        for (a, b) in [("https://www.page.net/a/b", "page.net"), ("https://github.com/rust-lang/rust", "rust-lang/rust"), ("https://github.com/rust-lang/rust.git", "rust-lang/rust"), ("https://github.com/a/b/issues/12#issuecomment-3", "a/b#12"), ("https://github.com/a/b/pull/7/files", "a/b#7"), ("https://github.com/a/b/issues", "a/b"), ("https://github.com/a/b/blob/main/src/%E4%B8%AD.rs#L10-L20", "中.rs"), ("https://github.com/a/b/tree/main/src", "a/b"), ("https://github.com/features/actions", "github.com"), ("https://github.com/a", "github.com"), ("https://gist.github.com/a/b", "gist.github.com"), ("not one", "not one")] { assert_eq!(name_of(a), b, "{a}"); }
        let name = |t: &str, s: &str, h: &str| card(&format!("https://{h}/"), h, h.into(), t, "", s).name;
        for (t, s, h, b) in [("mpv - ArchWiki", "ArchWiki", "wiki.archlinux.org", "mpv"), ("Rust - Wikipedia", "", "en.wikipedia.org", "Rust"), ("serde - Rust", "", "docs.rs", "serde"), ("怎样写代码 - 知乎", "", "zhihu.com", "怎样写代码"), ("怎样写代码-CSDN博客", "", "blog.csdn.net", "怎样写代码"), ("御剑_百度百科", "", "baike.baidu.com", "御剑"), ("Tom - Jerry", "Films", "films.net", "Tom - Jerry"), ("Home | Films", "Films", "a.net", "Films"), ("", "Films", "a.net", "Films"), ("", "", "a.net", "a.net"), ("Why it is - a long story of many words that says a lot", "", "a.net", "Why it is - a long story of many words that says a lot"), ("well-known", "", "known.net", "well-known"), ("首页", "", "a.net", "a.net")] { assert_eq!(name(t, s, h), b, "{t}"); }
        let k = card("https://github.com/a/b", "github.com", "github.com".into(), "GitHub - a/b: Something", "", "GitHub");
        assert_eq!((&*k.name, &*k.title), ("a/b", "GitHub - a/b: Something"));
        assert_eq!(card("https://en.wikipedia.org/x", "en.wikipedia.org", String::new(), "Rust - Wikipedia", "", "").site, "Wikipedia");
    }
    #[test]
    fn text_is_made_plain() {
        assert_eq!(plain("a &lt;b&gt; &amp;amp; &eacute;&Eacute;&OElig;&szlig; &#x4e2d;&#20013 &#147;q&#148; &copy=1 &nope; &#0;&#xffffffff; & &;"), "a <b> &amp; éÉŒß 中中 “q” &copy=1 &nope; \u{fffd}\u{fffd} & &;");
        assert_eq!(clean("  a\u{202e}b\t\n\u{0}c \u{200b} d\u{2028}e ", 200), "ab c d e");
        assert_eq!((clean("中文字", 2), clean("中文", 2), clean("a b", 2)), ("中文…".into(), "中文".into(), "a…".into()));
        for (b, kind, s) in [(&b"<meta charset=gb2312><title>\xd6\xd0\xce\xc4"[..], "text/html", "中文"), (b"<meta http-equiv=Content-Type content='text/html; charset=GBK'>\xd6\xd0", "", "中"), (b"\xd6\xd0", "text/html; charset=\"gbk\"", "中"), (b"<meta charset=gbk>\xe4\xb8\xad", "text/html;charset=UTF-8", "中"), (b"\xe4\xb8\xad", "", "中"), (b"<script src=a charset=gbk></script>\xe4\xb8\xad", "", "中"), (b"\x93\x83e\x94", "text/html; charset=iso-8859-1", "“ƒe”"), (b"\x83\x65\x83\x58\x83\x67", "text/html; charset=Shift_JIS", "テスト"), (b"\xff\xfea\0b\0", "", "ab"), (b"a\xff", "text/html; charset=-x", "a\u{fffd}"), (b"a\xff", "text/html; charset=nope", "a\u{fffd}")] { assert!(text(b, kind).ends_with(s), "{kind} {:?} {s}", text(b, kind)); }
        // It was cut off within a character.
        assert_eq!(text(b"\xd6\xd0\xce", "text/html; charset=gbk"), "中");
    }
    #[test]
    fn heads_are_read_whatever_is_in_them() {
        let h = read("<TITLE lang=a>One</TITLE><meta property=og:title content=\"\"><META NAME=Description CONTENT='x > y'><meta property=\"og:title\" content=\"Two\"><meta content='S' property='og:site_name'/><base href=/b/><link rel='shortcut icon' href=a.ico><link rel=mask-icon href=no.svg><link rel=apple-touch-icon href=t.png><link rel=icon type=image/svg+xml href=v.svg><link rel=icon sizes='16x16 32x32' href=s.png media='(prefers-color-scheme: dark)'><link rel=stylesheet href=x.css>");
        assert_eq!((&*h.title, &*h.about, &*h.site), ("Two", "x > y", "S"));
        assert_eq!(h.icons(&Url::read("https://a.net/c/d").unwrap()).iter().map(|u| u.rest.clone()).collect::<Vec<_>>(), ["/b/v.svg", "/b/a.ico", "/b/t.png", "/b/s.png"]);
        for s in ["<", "<title", "<title>a", "<!--", "<meta content='", "<meta =a =>", "<a b=\"c", "</", "<script>", "<é>", "<link rel=icon href=>", "&#", "&#x;", "<meta a=b/"] { read(s); }
        // It's no slower with much of the same.
        let t = Instant::now();
        for s in ["<", "<!--", "<a ", "<title>", "&", "<meta a='", "&#1"] { read(&s.repeat(PAGE / s.len())); }
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
    }
    #[test]
    fn icons_are_what_can_be_drawn() {
        let entry = |side: u8, bits: u16, n: usize, at: usize| [&[side, side, 0, 0, 1, 0][..], &bits.to_le_bytes(), &(n as u32).to_le_bytes(), &(at as u32).to_le_bytes()].concat();
        let dib = |w: u32, bits: u16, colors: u32, d: &[u8]| [&40u32.to_le_bytes()[..], &w.to_le_bytes(), &(w * 2).to_le_bytes(), &[1, 0], &bits.to_le_bytes(), &[0; 16], &colors.to_le_bytes(), &[0; 4], d].concat();
        // Two dots wide: blue, one that isn't there, and then red and green below, which come first.
        let d = dib(2, 24, 0, &[0, 0, 255, 0, 255, 0, 0, 0, 255, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0, 0, 0b0100_0000, 0, 0, 0]);
        assert_eq!(bitmap(&d), Some(png(2, 2, &[[0, 0, 255, 255], [3, 2, 1, 0], [255, 0, 0, 255], [0, 255, 0, 255]].concat())));
        let one = dib(2, 1, 2, &[[0, 0, 0, 0], [255, 255, 255, 0], [0b1000_0000, 0, 0, 0], [0b0100_0000, 0, 0, 0], [0; 4], [0; 4]].concat());
        assert_eq!(bitmap(&one), Some(png(2, 2, &[[0, 0, 0, 255], [255; 4], [255; 4], [0, 0, 0, 255]].concat())));
        assert_eq!(bitmap(&dib(1, 32, 0, &[1, 2, 3, 0, 0, 0, 0, 0])), Some(png(1, 1, &[3, 2, 1, 255])));
        // The one of the right size is taken, whichever comes first.
        let (a, b) = (dib(16, 32, 0, &[7; 16 * 16 * 4 + 64]), png(32, 32, &[9; 32 * 32 * 4]));
        let f = [&[0, 0, 1, 0, 2, 0][..], &entry(16, 32, a.len(), 38), &entry(32, 32, b.len(), 38 + a.len()), &a, &b].concat();
        assert_eq!(drawable(&f), Some(("png", b.clone())));
        assert_eq!(drawable(&f[..38 + a.len()]).map(|p| crate::files::picture(&p.1).unwrap()), Some(("image/png", 16, 16)));
        for n in 0..38 + 50 { drawable(&f[..n]); }
        assert_eq!((drawable(b"<?xml version='1.0'?><svg/>").map(|d| d.0), drawable(b"<html><svg>").is_none(), drawable(b"nothing").is_none(), drawable(&png(1, 1, &[0; 4])).is_none()), (None, true, true, true));
        // Larger than one part of it may be.
        let p = png(200, 200, &[5; 160_000]);
        let f = folder("png"); write(&f.join("a.png"), &p).unwrap();
        if let Ok(o) = Command::new("python3").args(["-c", "import sys,zlib;b=open(sys.argv[1],'rb').read();n=int.from_bytes(b[33:37],'big');assert zlib.crc32(b[37:41+n])==int.from_bytes(b[41+n:45+n],'big');assert len(zlib.decompress(b[41:41+n]))==200*801"]).arg(f.join("a.png")).output() { assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr)); }
        std::fs::remove_dir_all(f).ok();
    }
    #[test]
    fn the_oldest_go() {
        let d = folder("tidy");
        for i in 0..6u64 { write(&d.join(i.to_string()), &[0; 10]).unwrap(); std::fs::File::options().write(true).open(d.join(i.to_string())).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1000 + i)).unwrap(); }
        let left = || { let mut v: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect(); v.sort(); v.join("") };
        tidy(&d, 4, 1000);
        assert_eq!(left(), "2345");
        tidy(&d, 4, 25);
        assert_eq!(left(), "45");
        std::fs::remove_dir_all(d).ok();
    }
    /// Real pages, to look at by hand: `cargo test real_pages -- --ignored --nocapture`
    #[test]
    fn some_addresses_are_only_for_who_presses_them() {
        assert!(["/a/b", "/watch?v=dQw4w9WgXcQ", "/rust-lang/rust/issues/123", "/search?q=how+to+sort", "/wiki/%E4%B8%AD%E6%96%87"].iter().all(|u| is_quiet(u)));
        assert!(!["/confirm/12", "/list?unsubscribe=1", "/x?token=ab", "/a/0123456789abcdef0123456789abcdef", &format!("/?d={}", "a b".repeat(30)), &format!("/{}", "a/".repeat(200))].iter().any(|u| is_quiet(u)));
        let own = "20010db8000100020000000000000001 02 40 00 80 eth0\nfe800000000000000000000000000001 02 40 20 80 eth0\n";
        assert_eq!(["2001:db8:1:2::9", "2001:db8:1:3::9", "1.1.1.1"].map(|a| is_beside(a.parse().unwrap(), own)), [true, false, false]);
        let c = |h: &str| Card { host: h.into(), ..Card::default() };
        assert_eq!([("a.org", "https://www.a.org/x"), ("docs.a.org", "https://a.org"), ("a.org", "https://evil.net/x"), ("nature.com", "https://doi.org/10.1/x")].map(|(h, u)| c(h).is_elsewhere(u)), [false, false, true, false]);
    }
    #[test]
    #[ignore]
    fn real_pages() {
        let d = folder("real");
        let c = Cards::new(d.clone(), None);
        let all = ["https://github.com/rust-lang/rust/issues/44930", "https://zh.wikipedia.org/wiki/Rust", "https://sspai.com/", "https://docs.rs/serde/latest/serde/", "https://wiki.archlinux.org/title/Mpv", "https://www.zhihu.com/question/19550225", "https://www.youtube.com/watch?v=dQw4w9WgXcQ", "https://www.bilibili.com/video/BV1GJ411x7h7/", "https://www.bilibili.com/video/BV1xx411c7mD", "https://github.com/rust-lang/rust", "https://sspai.com/post/60451", "https://en.wikipedia.org/wiki/Wayland_(protocol)"];
        let t = Instant::now();
        for u in all { c.ask(u); }
        done(&c);
        for u in all { c.show(u); }
        done(&c);
        println!("{:?}", t.elapsed());
        for u in all { println!("{u}\n  {:?}\n  {:?}", c.get(u), c.get(u).and_then(|k| crate::files::picture(&std::fs::read(k.icon.as_ref()?).ok()?))); }
        if std::env::var_os("KEEP").is_none() { std::fs::remove_dir_all(d).ok(); }
    }
}
