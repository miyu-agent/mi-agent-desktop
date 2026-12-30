//! The window: what's shown, what presses and keys do, and when it's drawn again.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use qingqi::area::{Area, Ink};
use qingqi::edit::{Did, TextEdit};
use qingqi::font::Style;
use qingqi::hint::{About, Hint};
use qingqi::keys::{Key, Mods};
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::theme::Theme;
use qingqi::way::Way;
use qingqi::window::{AROUND, Button, Cursor, Event, Popup, Program, Side, Waker, Window};

use crate::bend::{self, Bend, Marks, STEP};
use crate::desk::{Desk, News, Note, Stage, kept};
use crate::files::{self, Added};
use crate::flow::{Flow, View, turning};
use crate::keep::{self, Keep};
use crate::look::{self, Look, Set, Shade, Tone};
use crate::menu::{self, Cmd, Menu, Row};
use crate::page::Act;
use crate::figs::Figs;
use crate::pics::{self, Pics};
use crate::portal::{self, Pick};
use crate::say;
use crate::signs::Signs;
use crate::talk::{From, Part, Tell};
use crate::view::{El, FIELD, Shows};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page { Talk, All, Projects }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus { Say, Find }
/// What a press does.
#[derive(Clone, PartialEq, Debug)]
pub enum Do { Nothing, Side, Veil, Look, New(Option<String>), Page(Page), Open(String), More(String), Project(String), AddProject, Say, Attach, Model, Send, Stop, Unsay(usize), Unfile(usize), Where, Preset, Usage, Bottom, Jump(u32), Filter(u8), Find, Name, No, Yes, Entry(usize, usize), Restart, Again, Timer, Unedit, Show(PathBuf), /** Opens it with the program that's for it. */ Outside(PathBuf), PinAll, DeleteAll, PickNone }
#[derive(Clone, PartialEq, Debug)]
pub enum Dialog { Undo { id: String, turn: i64, turns: usize }, Redo { id: String, key: u32, turns: usize }, Delete(String), DeleteAll(Vec<String>), Rename(String), Costs { id: String, preset: String, text: String }, /** So many sessions are at work. */ Quit(usize), Picture(PathBuf) }
/// A message that's written anew: whose it is, and what was in the field before.
pub struct Edit { id: String, turn: i64, pub key: u32, before: Note }
/// What left the field, and where its text began, in points. The turn that comes of it is newer than `key`.
struct Leaves { from: [f32; 2], key: u32, at: Instant }
enum Msg { Agent, Interface, /** For this session, or the one that isn't there yet. */ Files(Option<String>, Vec<Result<Added, String>>), Chosen(Pick, Result<Vec<PathBuf>, String>) }
/// What has to wait until text can be measured.
enum In { Down { x: f32, y: f32, clicks: u32, extend: bool }, Drag(f32, f32), Up(f32, f32), Key(Key, Mods) }
/// What the pointer has hold of, outside of the conversation.
#[derive(Clone, PartialEq, Debug)]
enum Held { Press(String), Field, Flow, List(f32), Pages(f32), Find, Name }

/// How the window is divided, in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape { pub w: f32, pub h: f32, /** It's too narrow for the sidebar to be beside the rest. */ pub slim: bool, pub docked: bool, pub side: f32, pub stage: f32, pub dock: f32, /** How high the text in the field is. */ pub field: f32 }

pub struct App {
    pub desk: Desk, pub keep: Keep, set: Set, theme: Theme, pub look: Look, pub tone: Tone, pub signs: Signs, pub pics: Pics, pub figs: Figs, pub k: f32, pub born: Instant,
    pub page: Page, pub focus: Focus, pub over_side: bool, /** How far the sidebar is out. */ slide: Way, pub area: Area, pub files: Vec<Added>, /** What was written for a new session. */ home: Note, pub find: TextEdit, pub name: TextEdit, pub filter: u8,
    pub flow: Flow, pub list: Scroll, pub pages: Scroll, pub hot: String, /** Sessions that something is to be done with together, and the one that a range begins at. */ pub picked: Vec<String>, anchor: Option<String>, pub menu: Option<Menu>, menus: u64, pub dialog: Option<Dialog>, pub toast: Option<(String, Instant)>, pub dropping: bool,
    /** The first message, which has no session yet. */ first: Option<Note>, preset: String, since: Instant, /** When LiteMiyu was started. */ begun: Instant, escape: Option<Instant>,
    base: El, over: El, shown: Option<(u64, [f32; 4], El)>, /** Which menu the window knows of. */ popped: Option<u64>, /** What's in it has changed since. */ repop: bool, hint: Hint, mouse: Option<(f32, f32)>, held: Option<Held>, queue: Vec<In>, drawn: Instant, size: (f32, f32), focused: bool, reads: HashMap<u64, Kind>, /** Files that are still being read, by whose they are. */ adds: Vec<Option<String>>, /** It's to be sent once they have been. */ sends: bool, listed: Instant,
    /** Projects in the sidebar, and how far they're open. */ pub opens: HashMap<String, Bend>, /** The sidebar over the rest, a dialog, the user's messages at the right, and what has just been gone to: how far they're there. */ pub drawer: Bend, pub dialog_in: Bend, pub rail_in: Bend, pub came: Bend, /** What was shown last. */ place: (Page, Option<String>, bool), /** The button in the field stops something, and it sends something. */ pub stops: Bend, pub sends_now: Bend,
    marks: (Marks, Marks, Marks), /** The field's box comes down from there. */ lands: Option<(f32, Bend)>, leaves: Option<Leaves>, pub edit: Option<Edit>, /** When the menu was last drawn. */ menu_at: Instant,
    /** Something in the frame turns, and a picture comes. */ pub turns: Cell<bool>, pub comes: Cell<bool>,
    /** What was last saved. */ saved: Keep, /** How long drawing it took. */ cost: Duration, waker: Waker, to: mpsc::Sender<Msg>, from: mpsc::Receiver<Msg>, saves: bool, /** Where LiteMiyu goes when the window does. */ left: Left,
}
type Left = std::rc::Rc<std::cell::RefCell<Option<Desk>>>;
impl Drop for App { fn drop(&mut self) { *self.left.borrow_mut() = Some(std::mem::take(&mut self.desk)); } }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Text, Uris, Picture }

/// So long something is waited for before that's shown.
const LATE: Duration = Duration::from_millis(300);
/// How long LiteMiyu has to have worked to be started again by itself.
const STEADY: Duration = Duration::from_secs(10);
/// How long the sidebar takes, in seconds.
const SLIDE: f32 = 0.24;
const TOAST: Duration = Duration::from_millis(2600);

/// Asks what the desktop looks like by now, and tells whenever that changes.
fn follow_theme(tell: impl Fn() + Send + Clone + 'static) {
    let t = tell.clone();
    std::thread::spawn(move || if qingqi::theme::refresh_interface() { t(); });
    let on = qingqi::watch::Watcher::new(move |_| { std::thread::sleep(Duration::from_millis(150)); qingqi::theme::refresh_interface(); tell(); });
    for d in ["gtk-3.0", "gtk-4.0", "dconf"] { on.add(&qingqi::config_dir().join(d)); }
    // It ends with the program.
    std::mem::forget(on);
}

/// What says what a button does is written like all that's small.
fn explain(l: &look::Look) { let d = qingqi::design::Design::AGREED; qingqi::design::set(qingqi::design::Design { hint: qingqi::design::Hint { text: l.t4, line: (l.t4 * 1.4).round(), ..d.hint }, ..d }); }

impl App {
    pub fn new(theme: Theme, waker: Waker, start: bool, left: Left) -> Self {
        let (to, from) = mpsc::channel();
        let keep = if start { Keep::load(&keep::file()) } else { Keep::default() };
        let (set, wrong) = if start { settings() } else { (Set::default(), vec![]) };
        let mut s = App {
            desk: Desk::default(), look: look::look(set.nums, 1.0), tone: look::tone(&theme, keep.shade.unwrap_or(set.shade)), keep: keep.clone(), set, theme, signs: Signs::default(), pics: Pics::new(start.then(|| waker.clone())), figs: Figs::new(start.then(|| waker.clone())), k: 1.0, born: Instant::now(),
            page: Page::Talk, focus: Focus::Say, over_side: false, slide: Way::new(keep.side as u8 as f32, SLIDE), area: Area::default(), files: vec![], home: Note::default(), find: TextEdit::default(), name: TextEdit::default(), filter: 0,
            flow: Flow::default(), list: Scroll::default(), pages: Scroll::default(), hot: String::new(), picked: vec![], anchor: None, menu: None, menus: 0, dialog: None, toast: None, dropping: false,
            first: None, preset: String::new(), since: Instant::now(), begun: Instant::now(), escape: None, base: qingqi::el::el(), over: qingqi::el::el(), shown: None, popped: None, repop: false, hint: Hint::default(), mouse: None, held: None, queue: vec![], drawn: Instant::now(), size: (0.0, 0.0), focused: true, reads: HashMap::new(), adds: vec![], sends: false, listed: Instant::now(),
            opens: HashMap::new(), drawer: Bend::new(0.0, 0.26), dialog_in: Bend::new(0.0, 0.14), rail_in: Bend::new(0.0, 0.16), came: Bend::new(1.0, 0.18), place: (Page::Talk, None, false), stops: Bend::new(0.0, 0.18), sends_now: Bend::new(0.0, 0.14), marks: Default::default(), lands: None, leaves: None, edit: None, menu_at: Instant::now(),
            turns: Cell::new(false), comes: Cell::new(false), saved: keep.clone(), cost: Duration::ZERO, waker, to, from, saves: start, left,
        };
        s.motion_set(); s.measured(1.0);
        if start {
            if let Some(w) = wrong.first() { s.tell(format!("设置文件{w}")); }
            let (t, w) = (s.to.clone(), s.waker.clone());
            std::thread::spawn(pics::tidy);
            follow_theme(move || if t.send(Msg::Interface).is_ok() { w.wake(); });
            s.launch();
        }
        s
    }
    /// What everything is measured by, at `k` pixels to the point.
    fn measured(&mut self, k: f32) {
        (self.k, self.look) = (k, look::look(self.set.nums, k));
        explain(&self.look);
        if let Some(m) = &mut self.menu { m.forget(); }
    }
    fn motion_set(&mut self) { qingqi::design::set_motion(qingqi::theme::motion() && self.set.nums.motion > 0.0); self.slide = Way::new(self.slide.end(), SLIDE * self.set.nums.motion); }
    /// Starts LiteMiyu.
    fn launch(&mut self) {
        let (t, w) = (self.to.clone(), self.waker.clone());
        let d = qingqi::cache_dir().join("litemiyu-desktop");
        std::fs::create_dir_all(&d).ok();
        self.desk.start(&self.set.agent.clone(), log(&d.join("litemiyu.log")), self.set.nums.turns as u32, move || { t.send(Msg::Agent).ok(); w.wake(); });
        (self.since, self.begun) = (Instant::now(), Instant::now());
    }
    /// Starts it again if it isn't there, for something that needs it.
    fn revive(&mut self) { if self.desk.down.is_some() { self.launch(); } }
    fn save(&mut self) { if self.saves { if let Err(e) = self.keep.share(&self.saved, &keep::file()) { self.tell(format!("没有保存：{e}")); } self.saved = self.keep.clone(); } }
    pub fn tell(&mut self, s: impl Into<String>) { self.toast = Some((s.into(), Instant::now() + TOAST)); }
    pub fn is_home(&self) -> bool { self.desk.now.is_none() }
    pub fn is_dark(&self) -> bool { self.tone.view[0] < 128 }
    pub fn late(&self) -> bool { self.since.elapsed() >= LATE }
    /// Where a new session is to be, and with what.
    pub fn at_home(&self) -> (String, String) { let h = || qingqi::home().to_string_lossy().into_owned(); (Some(self.keep.dir.clone()).filter(|d| std::path::Path::new(d).is_dir()).unwrap_or_else(h), self.preset.clone()) }

    // ---------- Sessions ----------

    /// What's in the field belongs to what's shown.
    fn stow(&mut self) {
        self.sends = false;
        self.unedit();
        let n = Note { text: self.area.edit.text.clone(), files: std::mem::take(&mut self.files) };
        match self.desk.current_mut() { Some(s) if !s.fresh => s.draft = n, _ => self.home = n }
        self.area.set("");
    }
    fn fetch(&mut self) {
        let n = match self.desk.current_mut() { Some(s) if !s.fresh => std::mem::take(&mut s.draft), _ => std::mem::take(&mut self.home) };
        self.area.set(&n.text);
        self.files = n.files;
    }
    /// What was waiting or has been taken back comes before what's in the field.
    fn unite(&mut self, n: Note) {
        let t = [n.text.trim(), self.area.edit.text.trim()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n");
        self.area.set(&t);
        self.files.splice(0..0, n.files);
    }
    /// A file for the field, or what's kept for another one, has been read.
    fn added(&mut self, whose: &Option<String>, f: Added) {
        if self.desk.now == *whose { self.files.push(f); self.focus = Focus::Say; }
        else if let Some(id) = whose { if let Some(s) = self.desk.get_mut(id) { s.draft.files.push(f); } } else { self.home.files.push(f); }
    }
    fn reads_files(&self) -> bool { self.adds.contains(&self.desk.now) || self.reads.values().any(|k| *k != Kind::Text) }
    /// Sends what had to wait for its files.
    fn sent_late(&mut self) { if self.sends && !self.reads_files() { self.sends = false; self.send(); } }
    fn show(&mut self, id: &str) {
        (self.page, self.over_side, self.focus) = (Page::Talk, false, Focus::Say);
        if self.desk.now.as_deref() == Some(id) { return; }
        self.stow();
        self.revive();
        self.desk.open(id);
        self.flow = Flow::default();
        self.since = Instant::now();
        self.fetch();
        if let Some(i) = self.keep.unread.iter().position(|u| u == id) { self.keep.unread.remove(i); self.save(); }
    }
    fn go_home(&mut self, dir: Option<String>) {
        (self.page, self.over_side, self.focus) = (Page::Talk, false, Focus::Say);
        if let Some(d) = dir { self.keep.dir = d; self.save(); }
        if !self.is_home() { self.stow(); self.desk.look_away(); self.flow = Flow::default(); self.fetch(); }
        let (d, p) = self.at_home();
        self.desk.begin(&d, &p);
    }
    fn send(&mut self) {
        let n = Note { text: self.area.edit.text.clone(), files: self.files.clone() };
        if n.is_empty() || !matches!(self.shows(), Shows::Home | Shows::Talk) { return; }
        if self.reads_files() { self.sends = true; return self.tell("附件还在读取，好了就发送"); }
        if n.files.is_empty() && self.edit.is_none() && let Some(c) = n.text.trim().strip_prefix('/').and_then(|t| menu::OWN.iter().find(|c| c.0 == t)) { self.area.set(""); return self.own(c.0); }
        if self.edit.is_some() && self.desk.current().is_some_and(|s| s.busy.is_some()) { return self.tell("AI 正在回答，请先中断"); }
        let shown = !self.area.edit.text.trim().is_empty() || !self.files.is_empty();
        if shown && let Some(r) = self.rect("text") {
            self.leaves = Some(Leaves { from: [r[0], r[1] - self.area.scroll.at], key: self.desk.sessions.iter().flat_map(|s| &s.turns).map(|t| t.key).max().unwrap_or(0), at: Instant::now() });
            if self.is_home() { self.lands = self.rect("box").map(|r| (r[1], Bend::new(0.0, 0.34 * self.set.nums.motion))); }
        }
        self.area.set("");
        self.files.clear();
        self.revive();
        if self.is_home() { self.first = Some(n); self.begin(); return; }
        let id = self.desk.now.clone().unwrap();
        if let Some(e) = self.edit.take() {
            // What was in the field before is still wanted.
            self.area.set(&e.before.text);
            self.files = e.before.files;
            self.desk.edit(&id, e.turn, n);
            return self.flow.follow(false);
        }
        self.desk.say(&id, n);
        self.flow.follow(false);
    }
    /// Says the first message, as soon as there's a session for it.
    fn begin(&mut self) {
        let Some(id) = self.desk.fresh.clone() else { let (d, p) = self.at_home(); return self.desk.begin(&d, &p) };
        let Some(n) = self.first.take() else { return };
        let dir = self.desk.get(&id).map(|s| s.dir.clone()).unwrap_or_default();
        self.desk.say(&id, n);
        self.desk.now = Some(id);
        self.flow = Flow::default();
        self.flow.follow(false);
        self.keep.used(&dir);
        self.save();
    }
    /// The field is as it was before something in it was written anew.
    fn unedit(&mut self) { if let Some(e) = self.edit.take() { self.area.set(&e.before.text); self.files = e.before.files; } }
    /// What LiteMiyu's terminal does with the last message.
    fn own(&mut self, what: &str) {
        let last = self.desk.current().and_then(|s| s.turns.iter().rev().find(|t| t.id.is_some() && matches!(t.from, From::User { .. }))).map(|t| (t.key, t.id));
        let (Some((key, Some(turn))), Some(id)) = (last, self.desk.now.clone()) else { return self.tell("没有可以撤回的内容") };
        match what {
            "undo" => if self.is_free(&id) { self.desk.undo(&id, turn); },
            "redo" => self.anew(key, Act::Redo),
            _ => self.anew(key, Act::Edit),
        }
    }
    fn is_free(&mut self, id: &str) -> bool { let busy = self.desk.get(id).is_some_and(|s| s.busy.is_some()); if busy { self.tell("AI 正在回答，请先中断"); } !busy }
    /// Takes a message back, has it answered once more, or has it written anew.
    fn anew(&mut self, key: u32, a: Act) {
        let Some(id) = self.desk.now.clone() else { return };
        if self.desk.down.is_some() { return self.revive(); }
        let Some((i, n)) = self.desk.get(&id).and_then(|s| Some((s.turns.iter().position(|t| t.key == key)?, s.turns.len()))) else { return };
        if !self.is_free(&id) { return; }
        let t = &self.desk.get(&id).unwrap().turns[i];
        let Some(turn) = t.id else { return };
        match a {
            Act::Undo => self.dialog = Some(Dialog::Undo { id, turn, turns: n - i }),
            Act::Redo if n - i > 1 => self.dialog = Some(Dialog::Redo { id, key, turns: n - i }),
            Act::Redo => { self.desk.again(&id, key); self.flow.follow(false); }
            _ => {
                let From::User { text, files } = &t.from else { return };
                let (text, files) = (text.clone(), files.iter().enumerate().map(|(i, f)| Added { file: f.clone(), block: kept(i) }).collect());
                self.unedit();
                let before = Note { text: self.area.edit.text.clone(), files: std::mem::replace(&mut self.files, files) };
                self.area.set(&text);
                self.edit = Some(Edit { id, turn, key, before });
                self.focus = Focus::Say;
            }
        }
    }
    fn news(&mut self) {
        let mut none = false;
        for n in std::mem::take(&mut self.desk.news) {
            let now = |s: &App, id: &str| s.desk.now.as_deref() == Some(id);
            match n {
                News::Tell(t) => self.tell(t),
                News::Ended(id) => if !(now(self, &id) && self.page == Page::Talk && self.focused) && !self.keep.unread.contains(&id) && !now(self, &id) { self.keep.unread.push(id); self.save(); },
                News::Opened(id) => if now(self, &id) { self.flow = Flow::default(); if self.edit.as_ref().is_some_and(|e| e.id == id) { self.unedit(); } } else if self.desk.fresh.as_ref() == Some(&id) && self.first.is_some() { self.begin(); },
                News::Gone(id, shown) => { if shown { self.desk.now = None; self.flow = Flow::default(); self.fetch(); let (d, p) = self.at_home(); self.desk.begin(&d, &p); } self.picked.retain(|p| *p != id); self.keep.known(|k| k != id); self.save(); }
                News::Unbegun => none = true,
                News::Draft(id) => if now(self, &id) { let n = self.desk.current_mut().map(|s| std::mem::take(&mut s.draft)).unwrap_or_default(); self.unite(n); self.focus = Focus::Say; self.flow.follow(true); },
                News::Costs { session, preset, text } => self.dialog = Some(Dialog::Costs { id: session, preset, text }),
                News::Listed => {
                    let k = self.keep.clone();
                    let all: Vec<String> = self.desk.sessions.iter().map(|s| s.id.clone()).collect();
                    self.keep.known(|i| all.iter().any(|a| a == i));
                    if k != self.keep { self.save(); }
                    if self.is_home() && self.desk.fresh.is_none() { let (d, p) = self.at_home(); self.desk.begin(&d, &p); }
                }
            }
        }
        // It couldn't begin, so what was written is still there to be sent.
        if self.first.is_some() && (none || self.desk.bare || self.desk.down.is_some()) { let n = self.first.take().unwrap(); self.unite(n); }
    }

    // ---------- Doing things ----------

    fn rect(&self, key: &str) -> Option<[f32; 4]> { self.over.find(&|e| e.key == key).or_else(|| self.base.find(&|e| e.key == key)).map(|e| e.rect) }
    fn pop(&mut self, from: menu::From, at: [f32; 4], side: Side, rows: Vec<Row>) {
        // The button it came from closes it.
        if self.menu.as_ref().is_some_and(|m| m.from == from && from != menu::From::Place && from != menu::From::Words) { self.menu = None; return; }
        self.menus += 1;
        self.menu = (!rows.is_empty()).then(|| Menu::new(self.menus, from, at, side, rows));
        self.hint.enough();
    }
    /// A menu above or below the button with this key.
    fn drop(&mut self, key: &str, side: Side, rows: Vec<Row>) { if let Some(r) = self.rect(key) { self.pop(menu::From::Button(key.into()), [r[0], r[1] - 6.0, r[2], r[3] + 12.0], side, rows); } }
    fn models(&mut self) {
        let Some(s) = self.desk.current().or(self.desk.fresh.as_deref().and_then(|f| self.desk.get(f))) else { return };
        let (rows, foot, long) = (menu::models(&s.model, ""), menu::efforts(&s.effort), menu::is_long(&s.model));
        self.drop("model", Side::Above, rows);
        // Half of a row at the end shows that there are more.
        if let Some(m) = &mut self.menu { (m.foot, m.most) = (foot, self.look.h32 * 9.5); if long { m.find = Some(String::new()); m.least = 220.0; } }
    }
    /// Has one more chosen, or no more, or all from the one before to this.
    fn choose(&mut self, id: &str, page: bool, range: bool) {
        let from = self.anchor.clone().or(self.desk.now.clone());
        if range && let Some(f) = from {
            let all = self.order(page);
            let (a, b) = (all.iter().position(|i| *i == f), all.iter().position(|i| i == id));
            if let (Some(a), Some(b)) = (a, b) { self.anchor = Some(f); self.picked = all[a.min(b)..=a.max(b)].to_vec(); return; }
        }
        self.anchor = Some(id.into());
        keep::toggle(&mut self.picked, id);
    }
    fn pin_all(&mut self) {
        let off = self.picked.iter().all(|p| self.keep.pins.contains(p));
        self.keep.pins.retain(|p| !self.picked.contains(p));
        if !off { self.keep.pins.extend(self.picked.iter().cloned()); }
        self.picked.clear();
        self.save();
    }
    fn delete_all(&mut self) { self.dialog = match &self.picked[..] { [] => return, [one] => Some(Dialog::Delete(one.clone())), all => Some(Dialog::DeleteAll(all.to_vec())) }; }
    /// The session that's written to, also when it hasn't begun.
    fn written(&self) -> Option<String> { self.desk.now.clone().or(self.desk.fresh.clone()) }
    fn act(&mut self, d: Do, w: &mut Window) {
        if matches!(d, Do::Open(_) | Do::New(_) | Do::Page(_)) { self.picked.clear(); self.anchor = None; }
        match d {
            Do::PinAll => self.pin_all(),
            Do::DeleteAll => self.delete_all(),
            Do::PickNone => self.picked.clear(),
            Do::Nothing => {}
            Do::Side => if self.is_slim() { self.over_side ^= true; } else { self.keep.side ^= true; self.save(); },
            Do::Veil => self.over_side = false,
            Do::Look => {
                let to = if self.is_dark() { Shade::Light } else { Shade::Dark };
                // The desktop's own colours, if they're like that.
                let own = look::tone(&self.theme, self.set.shade);
                self.keep.shade = if (own.view[0] < 128) == (to == Shade::Dark) { None } else { Some(to) };
                self.save();
                self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade));
            }
            Do::New(d) => { self.desk.bare = false; self.go_home(d); }
            Do::Page(p) => { (self.page, self.over_side) = (p, false); self.pages.to(0.0); if p == Page::All { self.focus = Focus::Find; self.find.set_selection(0, usize::MAX); } self.desk.list(); }
            Do::Open(id) => self.show(&id),
            Do::More(id) if self.picked.len() > 1 && self.picked.contains(&id) => { let v = menu::several(&self.picked, &self.keep); self.drop(&format!("m-{id}"), Side::Below, v); }
            Do::More(id) => { let key = if self.hot == "title" { "title".to_owned() } else { format!("m-{id}") }; if let Some(s) = self.desk.get(&id) { let v = menu::session(s, &self.keep); self.drop(&key, Side::Below, v); } }
            Do::Project(d) => { if self.page == Page::Projects { if !self.keep.open.contains(&d) { self.keep.open.push(d.clone()); } self.keep.side = true; self.go_home(Some(d)); } else { keep::toggle(&mut self.keep.open, &d); } self.save(); }
            Do::AddProject => self.pick(Pick::Dir, w),
            Do::Say => self.focus = Focus::Say,
            Do::Attach => self.drop("attach", Side::Above, menu::attach()),
            Do::Model => self.models(),
            Do::Send => self.send(),
            Do::Stop => if let Some(id) = self.desk.now.clone() { self.desk.stop(&id); },
            Do::Unsay(i) => if let Some(n) = self.desk.now.clone().and_then(|id| self.desk.unsay(&id, i)) { self.unite(n); self.focus = Focus::Say; },
            Do::Unfile(i) => if i < self.files.len() { self.files.remove(i); },
            Do::Where => { let (side, v) = match self.desk.current() { Some(s) => (Side::Above, menu::dir(&s.dir, &self.keep)), None => (Side::Below, menu::dirs(&self.at_home().0, &self.keep)) }; self.drop("where", side, v); }
            Do::Preset => { let (side, now) = match self.desk.current() { Some(s) => (Side::Above, s.preset.0.clone()), None => (Side::Below, if self.preset.is_empty() { self.desk.usual.clone() } else { self.preset.clone() }) }; let v = menu::presets(&self.desk.presets, &now); self.drop("preset", side, v); }
            Do::Timer => if let Some((id, t)) = self.desk.current().and_then(|s| Some((s.id.clone(), s.timer.clone()?))) { self.drop("timer", Side::Above, menu::timer(&id, &t)); },
            Do::Show(p) => self.dialog = Some(Dialog::Picture(p)),
            Do::Outside(p) => if qingqi::apps::open(&[p]).is_err() { self.tell("没有能打开它的程序"); },
            Do::Unedit => { self.unedit(); self.focus = Focus::Say; }
            Do::Usage => if let Some(v) = self.desk.current().map(menu::usage) { self.drop("usage", Side::Above, v); },
            Do::Bottom => self.flow.follow(true),
            Do::Jump(k) => self.flow.go(k),
            Do::Filter(i) => { self.filter = i; self.pages.to(0.0); }
            Do::Find => self.focus = Focus::Find,
            Do::Name => {}
            Do::No => self.dialog = None,
            Do::Yes => self.yes(w),
            Do::Entry(i, j) => if let Some(c) = self.menu.as_ref().and_then(|m| m.cmd(i, j)) { let keep = matches!(c, Cmd::Effort(_) | Cmd::Model(_)); if !keep { self.menu = None; } self.cmd(c, w); if keep { self.renew_menu(); w.redraw_popups(); } },
            Do::Restart => { self.launch(); }
            Do::Again => if let Some(id) = self.desk.now.clone() { self.since = Instant::now(); if let Some(s) = self.desk.get_mut(&id) { s.stage = Stage::Shut; } self.desk.open(&id); },
        }
    }
    fn yes(&mut self, w: &mut Window) {
        if !matches!(self.dialog, Some(Dialog::Quit(_) | Dialog::Picture(_))) { self.revive(); }
        match self.dialog.take() {
            Some(Dialog::Undo { id, turn, .. }) => self.desk.undo(&id, turn),
            Some(Dialog::Redo { id, key, .. }) => { self.desk.again(&id, key); self.flow.follow(false); }
            Some(Dialog::Delete(id)) => { self.picked.clear(); self.desk.delete(&id); }
            Some(Dialog::DeleteAll(v)) => { self.picked.clear(); for id in v { self.desk.delete(&id); } }
            Some(Dialog::Rename(id)) => { let t = self.name.text.trim().to_owned(); self.desk.rename(&id, &t); }
            Some(Dialog::Costs { id, preset, .. }) => self.desk.preset(&id, &preset, true),
            Some(Dialog::Quit(_)) => w.close(),
            Some(Dialog::Picture(_)) | None => {}
        }
    }
    fn cmd(&mut self, c: Cmd, w: &mut Window) {
        match c {
            Cmd::Pin(id) => { keep::toggle(&mut self.keep.pins, &id); self.save(); }
            Cmd::Rename(id) => { let mut e = TextEdit::upto(200); e.insert(self.desk.get(&id).map_or("", |s| &s.title)); e.set_selection(0, usize::MAX); self.name = e; self.dialog = Some(Dialog::Rename(id)); }
            Cmd::CopyId(t) | Cmd::CopyDir(t) => { w.copy_text(&t); self.tell("已复制"); }
            Cmd::PinAll => self.pin_all(),
            Cmd::DeleteAll => self.delete_all(),
            Cmd::Delete(id) => self.dialog = Some(Dialog::Delete(id)),
            Cmd::Model(v) => if let Some(id) = self.written() { self.desk.choose(&id, "model", &v); },
            Cmd::Effort(v) => if let Some(id) = self.written() { self.desk.choose(&id, "effort", &v); },
            Cmd::Dir(d) => self.go_home(Some(d)),
            Cmd::OtherDir => self.pick(Pick::Dir, w),
            Cmd::Preset(p) => match self.desk.now.clone() { Some(id) => self.desk.preset(&id, &p, false), None => { self.preset = p; let (d, p) = self.at_home(); self.desk.begin(&d, &p); } },
            Cmd::Slash(s) => { self.area.set(&s); self.focus = Focus::Say; }
            Cmd::StopTimer(id) => self.desk.stop_timer(&id),
            Cmd::Own(c) => { self.area.set(""); self.own(c); }
            Cmd::Say(s) => if let Some(id) = self.desk.now.clone() { self.desk.say(&id, Note { text: s.into(), files: vec![] }); self.flow.follow(true); },
            Cmd::Files => self.pick(Pick::Files, w),
            Cmd::Pictures => self.pick(Pick::Pictures, w),
            Cmd::Copy => { self.queue.push(In::Key(Key::Command('c'), Mods { ctrl: true, ..Mods::default() })); }
            Cmd::All(false) => if let Some(id) = &self.desk.now && let Some(s) = self.desk.get(id) { self.flow.all(&s.turns); },
            Cmd::All(true) => { self.queue.push(In::Key(Key::Command('a'), Mods { ctrl: true, ..Mods::default() })); }
            Cmd::Paste => self.paste(w),
            Cmd::Show(d) => { if qingqi::apps::spawn(std::process::Command::new("xdg-open").arg(d)).is_err() { self.tell("没有能打开目录的程序"); } }
            Cmd::NewIn(d) => self.go_home(Some(d)),
            Cmd::Project(d) => { if keep::toggle(&mut self.keep.projects, &d) { self.keep.open.push(d); } self.save(); }
        }
    }
    fn pick(&mut self, what: Pick, w: &mut Window) {
        let parent = w.name().map(|n| format!("wayland:{n}")).unwrap_or_default();
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { t.send(Msg::Chosen(what, portal::choose(what, &parent))).ok(); w.wake(); });
    }
    /// Reads files somewhere else, as large pictures take a moment.
    fn add(&mut self, v: Vec<PathBuf>) {
        let (t, w, l, id) = (self.to.clone(), self.waker.clone(), self.desk.limit, self.desk.now.clone());
        self.adds.push(id.clone());
        std::thread::spawn(move || { t.send(Msg::Files(id, v.iter().map(|p| files::add(p, l)).collect())).ok(); w.wake(); });
    }
    fn paste(&mut self, w: &mut Window) {
        let has = w.formats();
        let find = |v: &[&str]| v.iter().find(|m| has.iter().any(|h| h == *m)).map(|m| (*m).to_owned());
        let field = self.focus == Focus::Say && self.dialog.is_none();
        let one = if field { find(&["text/uri-list"]).map(|m| (m, Kind::Uris)) } else { None }
            .or_else(|| find(&["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]).map(|m| (m, Kind::Text)))
            .or_else(|| find(&["image/png", "image/jpeg", "image/webp", "image/gif"]).filter(|_| field).map(|m| (m, Kind::Picture)));
        if let Some((m, k)) = one { let n = w.read(&m); self.reads.insert(n, k); }
    }
    fn pasted(&mut self, k: Kind, d: Vec<u8>) {
        match k {
            Kind::Text => { let s = String::from_utf8_lossy(&d); self.write(&s, false); }
            Kind::Uris => { let s = String::from_utf8_lossy(&d).into_owned(); let v: Vec<PathBuf> = s.lines().filter_map(|l| qingqi::from_uri(l.trim())).collect(); if v.is_empty() { self.write(&s, false); } else { self.add(v); } }
            Kind::Picture => { let (t, w, l, id) = (self.to.clone(), self.waker.clone(), self.desk.limit, self.desk.now.clone()); self.adds.push(id.clone()); std::thread::spawn(move || { t.send(Msg::Files(id, vec![files::paste(d, l)])).ok(); w.wake(); }); }
        }
    }
    /// Puts text wherever it's written now.
    fn write(&mut self, s: &str, typed: bool) {
        if let Some(e) = self.line() { let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect(); e.insert(&s); self.wrote(); return; }
        if self.dialog.is_some() { return; }
        self.over_side = false;
        if typed { self.area.typed(s); } else { self.area.insert(s); }
        self.wrote();
    }
    /// The single line that's written in, if it's one.
    fn line(&mut self) -> Option<&mut TextEdit> { if matches!(self.dialog, Some(Dialog::Rename(_))) { Some(&mut self.name) } else if self.dialog.is_none() && self.focus == Focus::Find && self.page == Page::All { Some(&mut self.find) } else { None } }
    fn has_field(&self) -> bool { self.page == Page::Talk && matches!(self.shows(), Shows::Home | Shows::Talk) && self.dialog.is_none() }
    /// Text has changed. A command that's begun is completed from a menu.
    fn wrote(&mut self) {
        self.escape = None;
        if self.focus == Focus::Find { self.pages.to(0.0); }
        let t = &self.area.edit.text;
        let begun = t.starts_with('/') && !t[1..].contains(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_'))) && self.has_field();
        let of = self.written();
        let rows = if begun { of.and_then(|id| self.desk.get(&id)).map(|s| { let mut v = menu::slash(&s.commands, t); if s.turns.iter().any(|t| t.id.is_some()) && self.edit.is_none() { v.extend(menu::own(t)); } v }).unwrap_or_default() } else { vec![] };
        if self.menu.as_ref().is_some_and(|m| m.from == menu::From::Words) || !rows.is_empty() { self.menu = None; }
        if !rows.is_empty() && let Some(r) = self.rect("box") {
            self.pop(menu::From::Words, [r[0], r[1] - 6.0, r[2], r[3] + 12.0], if self.is_home() { Side::Below } else { Side::Above }, rows);
            if let Some(m) = &mut self.menu { m.least = 300.0; m.step(1); }
        }
    }
    fn filter_menu(&mut self) {
        self.renew_menu();
        let Some(m) = &mut self.menu else { return };
        m.at_row = None;
        if m.find.as_ref().is_some_and(|f| !f.is_empty()) { m.step(1); } else { m.wanted = true; }
        m.scroll.to(0.0);
    }
    /// The models, when that's what the menu holds, as they are by now. It stays where and as large as it is.
    fn renew_menu(&mut self) {
        let Some(s) = self.written().and_then(|id| self.desk.get(&id)) else { return };
        let Some(m) = self.menu.as_mut().filter(|m| m.from == menu::From::Button("model".into())) else { return };
        self.repop |= m.renew(menu::models(&s.model, m.find.as_deref().unwrap_or_default()), menu::efforts(&s.effort));
    }

    // ---------- Keys ----------

    fn key(&mut self, k: Key, m: Mods, p: &mut Painter, w: &mut Window) {
        self.hint.enough();
        if let Some(n) = &mut self.menu {
            match (&k, m.ctrl) {
                (Key::Escape, _) => { self.menu = None; return; }
                (Key::Up | Key::Down, _) => { n.step(if k == Key::Down { 1 } else { -1 }); w.redraw_popups(); return; }
                (Key::Enter | Key::Tab, false) if n.at_row.is_some() && !m.shift => { let i = n.at_row.unwrap(); self.act(Do::Entry(i, 0), w); self.menu = None; return; }
                (Key::Left | Key::Right, _) if n.has_models() || n.foot.is_some() => { if let Some(c) = n.turn(if k == Key::Right { 1 } else { -1 }) { self.cmd(c, w); self.renew_menu(); w.redraw_popups(); } return; }
                (Key::Text(t), _) if n.find.is_some() => { n.find.as_mut().unwrap().push_str(t); self.filter_menu(); return w.redraw_popups(); }
                (Key::Backspace, _) if n.find.is_some() => { n.find.as_mut().unwrap().pop(); self.filter_menu(); return w.redraw_popups(); }
                _ => if n.from != menu::From::Words { self.menu = None; if !matches!(k, Key::Command(_)) { return; } }
            }
        }
        if let Some(d) = &self.dialog {
            match k { Key::Escape => { self.dialog = None; return; } Key::Enter if !matches!(d, Dialog::Rename(_)) || self.name.preedit.is_empty() => return self.yes(w), _ => {} }
        } else {
            match (&k, m.ctrl) {
                (Key::Command('n'), _) => return self.act(Do::New(None), w),
                (Key::Command('k'), _) => return self.act(Do::Page(Page::All), w),
                (Key::Command('b'), _) => return self.act(Do::Side, w),
                (Key::Command('q' | 'w'), _) => return self.close(w),
                (Key::End, true) if self.page == Page::Talk => return self.flow.follow(true),
                (Key::Home, true) if self.page == Page::Talk => return self.flow.top(),
                (Key::PageUp | Key::PageDown, _) => { let by = if k == Key::PageUp { -1.0 } else { 1.0 }; if self.page == Page::Talk { self.flow.page(by); } else { crate::flow::roll(&mut self.pages, by); } return; }
                (Key::Escape, _) => return self.escape(),
                (Key::Delete, _) if !self.picked.is_empty() => return self.delete_all(),
                _ => {}
            }
            if self.page == Page::Talk && self.flow.has_selection() && matches!(k, Key::Command('c')) && self.area.edit.range().is_empty() { return self.copy(p, w); }
        }
        if let Some(e) = self.line() {
            match e.press(&k, m) { Did::Copy(s) | Did::Cut(s) => w.copy_text(&s), Did::Paste => return self.paste(w), _ => {} }
            return self.wrote();
        }
        if !self.has_field() { return; }
        self.focus = Focus::Say;
        if k == Key::Enter && !m.shift && !m.ctrl && !m.alt { return self.send(); }
        let k = if k == Key::Enter { Key::Text("\n".into()) } else { k };
        if let Key::Text(t) = &k { return self.write(t, true); }
        match self.area.press(p, &k, m) { Did::Copy(s) | Did::Cut(s) => { w.copy_text(&s); self.wrote(); } Did::Paste => self.paste(w), Did::Typed => self.wrote(), _ => {} }
    }
    fn escape(&mut self) {
        if !self.picked.is_empty() { return self.picked.clear(); }
        if self.over_side { self.over_side = false; return; }
        if self.page != Page::Talk { self.page = Page::Talk; self.focus = Focus::Say; return; }
        if self.flow.clear() { return; }
        if self.edit.is_some() { return self.unedit(); }
        let Some(id) = self.desk.current().filter(|s| s.busy.is_some()).map(|s| s.id.clone()) else { return };
        if self.escape.is_some_and(|e| e.elapsed().as_secs_f32() * 1000.0 < self.set.nums.escape) { self.escape = None; self.toast = None; self.desk.stop(&id); } else { self.escape = Some(Instant::now()); self.tell("再按一次 Esc 中断"); }
    }
    fn close(&mut self, w: &mut Window) { let n = self.desk.busy(); if n > 0 && self.desk.down.is_none() { self.menu = None; self.dialog = Some(Dialog::Quit(n)); } else { w.close(); } }
    fn copy(&mut self, p: &mut Painter, w: &mut Window) {
        let Some(s) = self.desk.now.as_ref().and_then(|n| self.desk.sessions.iter().find(|s| s.id == *n)) else { return };
        let r = self.base.find(&|e| e.key == "talk").map_or([0.0; 4], |e| e.rect);
        let mut v = View { p, k: self.k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir: std::path::Path::new(&s.dir), busy: s.busy.is_some(), waits: s.retry.is_some(), pointer: None, floor: f32::MAX };
        let t = self.flow.copy(&mut v, &s.turns);
        if !t.is_empty() { w.copy_text(&t); }
    }

    /// What was pressed in the conversation.
    fn pressed(&mut self, turn: u32, a: Act, w: &mut Window) {
        let Some(id) = self.desk.now.clone() else { return };
        let n = self.desk.get(&id).map_or(0, |s| s.turns.len());
        let set = self.set.clone();
        let Some(s) = self.desk.get_mut(&id) else { return };
        let Some(i) = s.turns.iter().position(|t| t.key == turn) else { return };
        let live = s.busy.is_some() && i + 1 == n;
        let t = &mut s.turns[i];
        let copied = match a {
            Act::Group(p) => { let now = crate::page::is_open(t, p as usize, live, &set); if let Some(Part::Steps { open, .. }) = t.parts.get_mut(p as usize) { *open = Some(!now); } t.touch(); self.flow.stay(); None }
            Act::Step(p, j) => { if let Some(Part::Steps { v, .. }) = t.parts.get_mut(p as usize) && let Some(s) = v.get_mut(j as usize) { s.open ^= true; } t.touch(); self.flow.stay(); None }
            Act::Copy(s) => Some(s.to_string()),
            Act::CopyAsk => if let From::User { text, .. } = &t.from { Some(text.clone()) } else { None },
            Act::CopyTurn => Some(t.said()),
            Act::Undo | Act::Redo | Act::Edit => { self.anew(turn, a); None }
            Act::Again if self.desk.down.is_some() => { self.revive(); None }
            Act::Again => { self.desk.again(&id, turn); self.flow.follow(false); None }
            Act::Model => { self.models(); None }
            Act::Show(p) => { self.dialog = Some(Dialog::Picture(p)); None }
            Act::Turn(id) => { self.figs.turn(id); self.flow.stay(); self.flow.again(); None }
            Act::Fetch(u) => { self.pics.fetch(&u); self.flow.stay(); self.flow.renew(); None }
            Act::Link(u) => {
                // Only what a browser or a mail program is for. Anything else could run something here.
                if ["https://", "http://", "mailto:"].iter().any(|p| u.starts_with(p)) { if qingqi::apps::spawn(std::process::Command::new("xdg-open").arg(&*u)).is_err() { self.tell("没有能打开链接的程序"); } } else { w.copy_text(&u); self.tell("已复制链接的地址"); }
                None
            }
        };
        if let Some(t) = copied { w.copy_text(&t); self.tell(format!("已复制 {} 个字符", t.chars().count())); }
    }

    // ---------- The pointer ----------

    fn is_slim(&self) -> bool { self.size.0 < self.look.n.narrow }
    /// How wide the sidebar is when it's out.
    pub fn wide(&self) -> f32 { self.look.n.side.min(self.size.0 * 0.5) }
    /// Has the sidebar go where it belongs. Where what's beside it would have to be laid out anew all the time, it's there at once.
    fn slides(&mut self) {
        let to = (!self.is_slim() && self.keep.side) as u8 as f32;
        if self.size.0 - self.wide() >= self.look.n.column && !self.is_slim() { self.slide.go(to); } else { self.slide.put(to); }
    }
    fn shape(&self, high: f32) -> Shape {
        let (w, h) = self.size;
        let slim = self.is_slim();
        let docked = !slim && self.keep.side;
        let side = if slim { 0.0 } else { (self.wide() * self.slide.now()).round() };
        let stage = w - side;
        Shape { w, h, slim, docked, side, stage, dock: (self.look.n.column - 60.0).min(stage - if slim { 16.0 } else { 36.0 }).max(80.0), field: high }
    }
    /// What's under a point that can be pressed. A dialog and a menu let nothing below them be.
    fn hit(&self, x: f32, y: f32) -> Option<&El> { let want = |e: &El| e.action.is_some(); self.over.hit(x, y, &want).or_else(|| self.base.hit(x, y, &want)) }
    fn in_menu(&self, x: f32, y: f32) -> Option<Option<&El>> { let (_, r, e) = self.shown.as_ref().filter(|s| self.menu.as_ref().is_some_and(|m| m.id == s.0))?; (x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]).then(|| e.hit(x - r[0] + AROUND, y - r[1] + AROUND, &|e| e.action.is_some())) }
    fn on_flow(&self, x: f32, y: f32) -> bool { self.page == Page::Talk && matches!(self.shows(), Shows::Talk) && self.flow.has(x, y) && self.over.hit(x, y, &|e| e.action.is_some()).is_none() }
    /// Sets what's lit. True if that's something else than before.
    fn point(&mut self, w: &mut Window) -> bool {
        let Some((x, y)) = self.mouse else { return !std::mem::take(&mut self.hot).is_empty() };
        let (hot, cursor, about) = if self.menu.is_some() {
            let e = self.in_menu(x, y).flatten();
            (e.map(|e| e.key.clone()).unwrap_or_default(), if e.is_some_and(|e| matches!(e.action, Some(Do::Entry(..)))) { Cursor::Pointer } else { Cursor::Default }, None)
        } else if self.on_flow(x, y) {
            (String::new(), self.flow.cursor(x, y), self.flow.hint(x, y).map(|(key, text, at)| About { key, text: text.into(), at, within: None }))
        } else {
            let e = self.hit(x, y);
            let c = match e.map(|e| (e.key.as_str(), e.action.as_ref())) { Some((k, Some(Do::Say))) => if k == "say" { Cursor::Text } else { Cursor::Default }, Some((_, Some(Do::Find | Do::Name))) => Cursor::Text, None | Some((_, None | Some(Do::Nothing | Do::Veil | Do::No))) if e.is_none_or(|e| e.key != "no") => Cursor::Default, _ => Cursor::Pointer };
            (e.map(|e| e.key.clone()).unwrap_or_default(), c, e.and_then(About::of))
        };
        w.set_cursor(cursor);
        let said = self.hint.over(about);
        if let Some(t) = self.hint.next() { w.wake_after(t.saturating_duration_since(Instant::now())); }
        let new = hot != self.hot;
        self.hot = hot;
        new || said
    }
    fn down(&mut self, b: Button, (x, y): (f32, f32), clicks: u32, extend: bool, w: &mut Window) {
        self.hint.enough();
        self.toast = self.toast.take().filter(|_| b != Button::Left);
        if let Some(m) = &self.menu {
            let inside = self.in_menu(x, y);
            if let Some(e) = inside { if b == Button::Left && let Some(a) = e.and_then(|e| e.action.clone()) { self.act(a, w); w.redraw_popups(); } return; }
            // The button a menu came from only closes it.
            let from = m.from.clone();
            if b == Button::Left && let menu::From::Button(k) = &from && self.hit(x, y).is_some_and(|e| e.key == *k) { self.menu = None; return; }
            self.menu = None;
        }
        match b {
            Button::Left => {}
            Button::Right => return self.right(x, y),
            Button::Back => return self.escape(),
            _ => return,
        }
        if self.on_flow(x, y) { self.held = Some(Held::Flow); self.queue.push(In::Down { x, y, clicks, extend }); return; }
        for (key, held) in [("list", true), ("page", false)] {
            if let Some(r) = self.rect(key) && x >= r[0] + r[2] - 10.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] && (key == "list" || self.dialog.is_none()) {
                let s = if held { &mut self.list } else { &mut self.pages };
                if s.handle().is_some() { let g = s.grab(y - r[1]); s.drag(y - r[1], g); self.held = Some(if held { Held::List(g) } else { Held::Pages(g) }); return; }
            }
        }
        let Some((key, act)) = self.hit(x, y).map(|e| (e.key.clone(), e.action.clone())) else { self.flow.clear(); return };
        self.flow.clear();
        match act {
            Some(Do::Say) => { self.focus = Focus::Say; if key == "say" { self.held = Some(Held::Field); self.queue.push(In::Down { x, y, clicks, extend }); } }
            Some(Do::Find | Do::Name) => {
                let of = if key == "name" { "name-text" } else { "find-text" };
                let name = key == "name";
                if !name { self.focus = Focus::Find; }
                let at = self.over.find(&|e| e.key == of).or_else(|| self.base.find(&|e| e.key == of)).map(|e| e.byte_at(if name { &self.name } else { &self.find }, x));
                if let Some(b) = at { let e = if name { &mut self.name } else { &mut self.find }; if clicks > 1 { e.set_selection(0, usize::MAX); } else { e.go(b, extend); } }
                self.held = Some(if name { Held::Name } else { Held::Find });
            }
            Some(_) => self.held = Some(Held::Press(key)),
            None => {}
        }
    }
    fn right(&mut self, x: f32, y: f32) {
        let at = [x, y, 1.0, 1.0];
        if self.on_flow(x, y) { let v = menu::words(self.flow.has_selection(), false); return self.pop(menu::From::Place, at, Side::Below, v); }
        let Some((key, act)) = self.hit(x, y).map(|e| (e.key.clone(), e.action.clone())) else { return };
        if key == "say" { self.focus = Focus::Say; let v = menu::words(!self.area.edit.range().is_empty(), true); self.flow.clear(); return self.pop(menu::From::Place, at, Side::Below, v); }
        match act {
            Some(Do::Open(id) | Do::More(id)) if self.picked.len() > 1 && self.picked.contains(&id) => { let v = menu::several(&self.picked, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); }
            Some(Do::Open(id) | Do::More(id)) => if let Some(s) = self.desk.get(&id) { let v = menu::session(s, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); },
            Some(Do::Project(d)) => { let v = menu::dir(&d, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); }
            _ => {}
        }
    }
    /// Those things that need to know where text is.
    fn catch_up(&mut self, p: &mut Painter, w: &mut Window) {
        let mut again = 0;
        while !self.queue.is_empty() && again < 8 {
            again += 1;
            for i in std::mem::take(&mut self.queue) { match i {
                In::Key(k, m) => self.key(k, m, p, w),
                In::Down { x, y, clicks, extend } => match self.held { Some(Held::Flow) | None if self.flow.has(x, y) => self.flow.down(p, (x, y), clicks, extend), Some(Held::Field) => self.area.down(p, x, y, clicks, extend), _ => {} },
                In::Drag(x, y) => match self.held { Some(Held::Flow) => { self.flow.motion(p, x, y); } Some(Held::Field) => self.area.drag(p, x, y), _ => {} },
                In::Up(x, y) => { self.held = None; if let Some((t, a)) = self.flow.up(x, y) { self.pressed(t, a, w); } }
            } }
        }
    }

    fn take(&mut self) -> bool {
        let mut any = false;
        while let Ok(m) = self.from.try_recv() {
            match m {
                Msg::Agent => { if self.desk.hear() { any = true; self.news(); self.set.chinese = self.desk.chinese; self.renew_menu(); }
                    // Once is an accident. If it goes on like that, someone has to look at it.
                    if self.desk.died && self.begun.elapsed() > STEADY { self.launch(); self.tell("LiteMiyu 意外退出，已经重新启动"); }
                    continue; }
                Msg::Interface => { let t = qingqi::theme::load(); self.motion_set(); if t != self.theme { self.theme = t; self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade)); any = true; } continue; }
                Msg::Files(id, v) => {
                    if let Some(i) = self.adds.iter().position(|a| *a == id) { self.adds.swap_remove(i); }
                    for f in v { match f { Ok(f) => self.added(&id, f), Err(e) => { self.sends = false; self.tell(e); } } }
                    self.sent_late();
                }
                Msg::Chosen(Pick::Dir, Ok(v)) => if let Some(d) = v.first().map(|d| d.to_string_lossy().into_owned()) {
                    if self.page == Page::Projects { if !self.keep.projects.contains(&d) { self.keep.projects.push(d.clone()); self.keep.open.push(d); self.save(); } } else { self.go_home(Some(d)); }
                },
                Msg::Chosen(_, Ok(v)) => if !v.is_empty() { self.add(v); },
                Msg::Chosen(_, Err(_)) => self.tell("系统的文件选择窗口打不开，请检查 xdg-desktop-portal"),
            }
            any = true;
        }
        let (come, net) = self.pics.take();
        let drawn = self.figs.take();
        if net { self.flow.renew(); }
        if drawn { self.flow.again(); }
        any || come || net || drawn
    }
    /// Draws again, though not more often than that's any use while an answer is written.
    fn soon(&mut self, w: &mut Window) {
        // What takes long to draw is drawn less often, so that it never takes more than half of the time.
        if std::mem::take(&mut self.repop) { w.redraw_popups(); }
        let one = Duration::from_secs_f32(1.0 / self.set.nums.frames).max(self.cost * 2);
        match one.checked_sub(self.drawn.elapsed()).filter(|_| self.desk.current().is_some_and(|s| s.busy.is_some())) { Some(d) => w.redraw_briefly_in(d), None => w.redraw_briefly() }
    }
}
/// Where what LiteMiyu says on stderr goes: after what's there, as that may be about what went wrong before.
fn log(p: &std::path::Path) -> Option<std::fs::File> {
    if std::fs::metadata(p).is_ok_and(|m| m.len() > 1 << 20) { std::fs::rename(p, p.with_extension("log.old")).ok(); }
    std::fs::OpenOptions::new().create(true).append(true).open(p).ok()
}
/// The user's settings, and what's wrong with them.
fn settings() -> (Set, Vec<String>) { std::fs::read_to_string(keep::settings()).map(|s| look::read(&s)).unwrap_or_default() }

impl Program for App {
    fn event(&mut self, e: Event, w: &mut Window) {
        match e {
            Event::Wake => { if self.take() { self.soon(w); } return; }
            Event::Timer => { self.hint.due(Instant::now()); return w.redraw_briefly(); }
            Event::Key(k) => self.queue.push(In::Key(k, w.key_mods())),
            Event::Focus(on) => {
                self.focused = on;
                if !on { return; }
                let (mut s, wrong) = settings();
                s.chinese = self.desk.chinese;
                if s != self.set && self.saves { self.set = s; self.measured(self.k); self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade)); self.motion_set(); if let Some(x) = wrong.first() { self.tell(format!("设置文件{x}")); } }
                // Sessions may have come and gone in a terminal.
                if self.listed.elapsed() > Duration::from_secs(2) { self.listed = Instant::now(); self.desk.list(); }
            }
            Event::Motion(x, y) => {
                self.mouse = Some((x, y));
                match self.held {
                    Some(Held::Flow | Held::Field) => { self.queue.push(In::Drag(x, y)); return w.redraw(); }
                    Some(Held::List(g)) => { if let Some(r) = self.rect("list") { self.list.drag(y - r[1], g); } return w.redraw(); }
                    Some(Held::Pages(g)) => { if let Some(r) = self.rect("page") { self.pages.drag(y - r[1], g); } return w.redraw(); }
                    Some(Held::Find | Held::Name) => {
                        let name = self.held == Some(Held::Name);
                        let of = if name { "name-text" } else { "find-text" };
                        let at = self.over.find(&|e| e.key == of).or_else(|| self.base.find(&|e| e.key == of)).map(|e| e.byte_at(if name { &self.name } else { &self.find }, x));
                        if let Some(b) = at { (if name { &mut self.name } else { &mut self.find }).go(b, true); }
                        return w.redraw_briefly();
                    }
                    _ => {}
                }
                let flow = self.on_flow(x, y);
                let new = self.point(w);
                if self.menu.is_some() { if new { if let Some(m) = &mut self.menu { m.at_row = None; } w.redraw_popups(); } return; }
                // What's lit in the conversation is known only once it's drawn.
                if !new && !(flow && self.flow.lights(x, y)) { return; }
            }
            Event::Leave => { self.mouse = None; self.hint.over(None); let lit = self.flow.lights(-1.0, -1.0); if !self.point(w) && !lit { return; } }
            Event::Down { button, x, y, clicks } => { self.mouse = Some((x, y)); let extend = w.mods().shift; self.down(button, (x, y), clicks, extend, w); }
            Event::Up { button: Button::Left, x, y } => {
                self.mouse = Some((x, y));
                match self.held.clone() {
                    Some(Held::Flow | Held::Field) => self.queue.push(In::Up(x, y)),
                    Some(Held::Press(k)) => { self.held = None; if let Some(a) = self.hit(x, y).filter(|e| e.key == k).and_then(|e| e.action.clone()) { let m = w.mods(); match a { Do::Open(id) if m.ctrl || m.shift => self.choose(&id, k.starts_with("a-"), m.shift), a => self.act(a, w) } } }
                    _ => self.held = None,
                }
            }
            Event::Scroll { dy, wheel, end, .. } => {
                let Some((x, y)) = self.mouse else { return };
                self.hint.enough();
                if let Some(m) = &mut self.menu { m.scroll.wheel(dy, wheel, end); return w.redraw(); }
                if self.dialog.is_some() { return; }
                let on = |r: Option<[f32; 4]>| r.is_some_and(|r| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]);
                if on(self.rect("list")) { self.list.wheel(dy, wheel, end); } else if on(self.rect("say")) && self.area.scroll.most() > 0.0 { self.area.scroll.wheel(dy, wheel, end); } else if self.page != Page::Talk { self.pages.wheel(dy, wheel, end); } else { self.flow.wheel(dy, wheel, end); }
                return w.redraw();
            }
            Event::Preedit(_) if self.menu.as_ref().is_some_and(|m| m.find.is_some()) => return,
            Event::Preedit(t) => { if let Some(e) = self.line() { e.preedit = t; } else if self.has_field() { self.area.compose(t); } else { return; } }
            Event::Commit(t) => { if let Some(m) = self.menu.as_mut().filter(|m| m.find.is_some()) { m.find.as_mut().unwrap().push_str(&t); self.filter_menu(); w.redraw_popups(); } else { self.write(&t, true); } }
            Event::Erase(a, b) => { if let Some(e) = self.line() { let c = e.sel.1; e.set_selection(c.saturating_sub(a), c + b); e.insert(""); } else { self.area.erase_around(a, b); } self.wrote(); }
            Event::Data(n, d) => { let Some(k) = self.reads.remove(&n) else { return }; if let Some(d) = d { self.pasted(k, d); } self.sent_late(); }
            Event::DragOver(..) => { if self.dropping || !self.has_field() { return; } self.dropping = true; }
            Event::DragLeave => self.dropping = false,
            Event::Dropped { uris, .. } => { self.dropping = false; let v: Vec<PathBuf> = uris.lines().filter_map(|l| qingqi::from_uri(l.trim())).collect(); if !v.is_empty() && self.has_field() { self.add(v); } }
            Event::Dismissed(id) => if self.menu.as_ref().is_some_and(|m| m.id == id) { self.menu = None; },
            Event::Close => self.close(w),
            Event::Up { .. } | Event::Released | Event::Mods(_) | Event::DragEnd => return,
        }
        w.redraw_briefly();
    }

    fn draw(&mut self, p: &mut Painter, w: &mut Window, size: (f32, f32), k: f32) {
        let from = Instant::now();
        // Text this small is only clear when a letter looks the same wherever it is.
        if !p.fonts.whole { (p.fonts.whole, p.fonts.close) = (true, true); p.forget(); }
        if self.k != k { self.menu = None; self.measured(k); }
        self.size = (size.0 / k, size.1 / k);
        self.catch_up(p, w);
        if !self.is_slim() { self.over_side = false; }
        self.slides();
        let dt = self.drawn.elapsed().as_secs_f32().clamp(0.003, STEP);
        let mut moves = self.bends(dt);
        self.turns.take(); self.comes.take();
        self.toast = self.toast.take().filter(|t| t.1 > Instant::now());

        // The field is as high as what's written in it.
        let home = matches!(self.shows(), Shows::Home);
        let letters = self.letters();
        let inner = self.shape(0.0).dock - FIELD[0] - FIELD[2];
        let all = self.area.fit(p, k, inner, letters);
        let field = all.max(letters.line).min((self.look.n.composer - FIELD[1] - FIELD[3]).min(self.size.1 * 0.4)).max(letters.line);
        let shape = self.shape(field);
        self.area.edit.focused = self.has_field() && self.focus == Focus::Say && self.focused;
        self.name.focused = self.focused;
        self.find.focused = self.focus == Focus::Find && self.dialog.is_none() && self.focused;

        let mut glides = self.list.glide() | self.pages.glide() | self.area.scroll.glide();
        p.begin(size.0, size.1);
        self.base = self.frame(p, &shape);
        // What's under the pointer may be something else by now.
        if self.menu.is_none() && self.held.is_none() && self.point(w) { self.base = self.frame(p, &shape); }
        moves |= self.marks.0.place(&mut self.base, dt, 0.2 * self.set.nums.motion);
        for (key, page) in [("list", false), ("page", true)] {
            let Some((h, all)) = self.base.find(&|e| e.key == key && e.scroll.is_some()).map(|e| (e.rect[3], e.content)) else { continue };
            let s = if page { &mut self.pages } else { &mut self.list };
            let was = s.at;
            s.fit(h, all);
            glides |= s.at != was;
        }
        let first = p.quads.len();
        self.base.paint(p, k, if self.menu.is_some() { "" } else { &self.hot }, self.held.is_some());
        // What's cut off at the end of a list fades away towards it.
        for (key, s) in [("list", &self.list), ("page", &self.pages)] { if let Some(r) = self.rect(key) { menu::fade(&mut p.quads[first..], r.map(|v| v * k), (s.at > 0.5, s.at < s.most() - 0.5), k); } }
        let mut next: Option<Duration> = None;
        let mut sooner = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));

        let talk = self.rect("talk").filter(|_| self.page == Page::Talk);
        if let Some(r) = talk && let Some(s) = self.desk.now.as_ref().and_then(|n| self.desk.sessions.iter().find(|s| s.id == *n)) {
            let floor = if self.lands.is_some() { self.rect("dock").map_or(f32::MAX, |r| r[1]) } else { f32::MAX };
            let clear = self.dialog.is_none() && self.menu.is_none() && !(shape.slim && self.over_side);
            let mut v = View { p, k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir: std::path::Path::new(&s.dir), busy: s.busy.is_some(), waits: s.retry.is_some(), pointer: self.mouse.filter(|_| clear), floor };
            if let Some(l) = &self.leaves {
                let new = s.turns.last().filter(|t| t.key > l.key && matches!(t.from, From::User { .. }));
                if let Some(t) = new { self.flow.fly(t.key, l.from); }
                if new.is_some() || l.at.elapsed() > Duration::from_secs(3) { self.leaves = None; }
            }
            let from = v.p.quads.len();
            if let Some(d) = self.flow.draw(&mut v, &s.turns) { sooner(d); }
            let f = self.came.now();
            if f < 1.0 { for q in &mut p.quads[from..] { q.color[3] = (q.color[3] as f32 * f) as u8; } }
        }
        // From now on they're open because that's wanted.
        for (key, part) in std::mem::take(&mut self.flow.kept) { if let Some(t) = self.desk.current_mut().and_then(|s| s.turns.iter_mut().find(|t| t.key == key)) { if let Some(Part::Steps { open, .. }) = t.parts.get_mut(part) { *open = Some(true); } t.touch(); sooner(Duration::ZERO); } }
        if self.desk.current().is_some_and(|s| s.more) && self.flow.is_near_top() && let Some(id) = self.desk.now.clone() { self.desk.earlier(&id); }

        if let Some(r) = self.rect("pulse") && let Some(d) = self.pulse(p, r) { sooner(d); }

        // The text that's being written.
        let mut caret = None;
        if let Some(r) = self.rect("text") {
            let hint = self.tone.faint;
            // What was written there is still on its way out.
            let ink = Ink { text: self.tone.ink, hint: look::a(hint, hint[3] as f32 / 255.0 * ((self.flow.flown() - 0.4) / 0.6).max(0.0)), select: self.tone.select };
            let c = self.area.paint(p, r, &ink, if home { "想做什么？输入 / 看所有命令" } else { "输入 / 看所有命令" });
            if self.area.edit.focused { caret = Some(c); }
        }
        for (key, page) in [("list", false), ("page", true)] { if let Some(r) = self.rect(key) { let held = if page { matches!(self.held, Some(Held::Pages(_))) } else { matches!(self.held, Some(Held::List(_))) }; if let Some(d) = self.bar(p, r, page, held) { sooner(d); } } }

        let mut over = self.over(&shape, talk);
        over.layout(p, k, [0.0, 0.0, self.size.0, self.size.1]);
        moves |= self.marks.1.place(&mut over, dt, 0.14 * self.set.nums.motion);
        over.paint(p, k, if self.menu.is_some() { "" } else { &self.hot }, self.held.is_some());
        self.over = over;
        self.pics.drawn();
        if self.comes.get() { sooner(Duration::ZERO); }
        if caret.is_none() { for of in ["name-text", "find-text"] { if let Some(f) = self.over.find(&|e| e.key == of).or_else(|| self.base.find(&|e| e.key == of)).and_then(|e| e.field.as_ref()).filter(|f| f.focused) { caret = Some(f.caret); break; } } }
        w.set_ime(caret);

        if let Some((x, y)) = self.mouse { let about = if self.menu.is_some() { None } else if self.on_flow(x, y) { self.flow.hint(x, y).map(|(key, text, at)| About { key, text: text.into(), at, within: None }) } else { self.hit(x, y).and_then(About::of) }; self.hint.still(|| about); }
        let t = self.tone;
        if let Some(e) = self.hint.view::<Do>(p, k, self.size, t.menu, t.ink, t.edge) { e.paint(p, k, "", false); }
        if self.hint.moving() { sooner(Duration::ZERO); }
        if let Some(t) = self.hint.next() { sooner(t.saturating_duration_since(Instant::now())); }

        if let Some(m) = &mut self.menu && !m.is_measured() { m.measure(p, k, &self.look, self.size.1); w.redraw_popups(); }
        // It may have come or gone just now.
        if self.menu.as_ref().map(|m| m.id) != self.popped { w.redraw_popups(); }
        if let Some(m) = &mut self.menu && m.scroll.glide() { w.redraw_popups(); sooner(Duration::ZERO); }

        if self.turns.get() && qingqi::design::motion() { sooner(turning(self.born).1); }
        if let Some((_, end)) = &self.toast { sooner(end.saturating_duration_since(Instant::now())); }
        if matches!(self.shows(), Shows::Waits) && !self.late() { sooner(LATE.saturating_sub(self.since.elapsed())); }
        if self.flow.is_pulling() && let Some((x, y)) = self.mouse { self.queue.push(In::Drag(x, y)); sooner(Duration::from_millis(16)); }
        if !self.queue.is_empty() || self.slide.moving() || moves { sooner(Duration::ZERO); }
        self.drawn = Instant::now();
        self.cost = self.drawn - from;
        w.set_title(&match self.desk.current().filter(|s| !s.title.is_empty() && self.page == Page::Talk) { Some(s) => format!("{} · LiteMiyu", s.title), None => "LiteMiyu".into() });
        if glides { w.redraw(); } else { match next { Some(Duration::ZERO) => if self.flow.moves() || self.slide.moving() || self.lands.is_some() || self.drawer.moving() { w.redraw() } else { w.redraw_briefly() }, Some(d) => w.redraw_briefly_in(d), None => {} } }
    }

    fn popups(&mut self) -> Vec<Popup> {
        let v: Vec<Popup> = self.menu.as_ref().and_then(|m| Some(Popup { id: m.id, at: m.at, side: m.side, size: m.size? })).into_iter().collect();
        self.popped = v.first().map(|p| p.id);
        if v.is_empty() { self.shown = None; }
        v
    }
    fn draw_popup(&mut self, id: u64, p: &mut Painter, w: &mut Window, place: [f32; 4], k: f32) {
        let Some(m) = self.menu.as_mut().filter(|m| m.id == id) else { return };
        let mut e = m.view(k, &self.look, &self.tone, &self.signs, place[3]);
        e.layout(p, k, [AROUND, AROUND, place[2], place[3]]);
        if self.shown.as_ref().is_none_or(|s| s.0 != id) { self.marks.2 = Marks::default(); }
        let dt = std::mem::replace(&mut self.menu_at, Instant::now()).elapsed().as_secs_f32().clamp(0.003, STEP);
        if self.marks.2.place(&mut e, dt, 0.16 * self.set.nums.motion) { w.redraw_popups(); }
        if std::mem::take(&mut m.goes) { w.redraw_briefly(); }
        let from = p.quads.len();
        e.paint(p, k, &self.hot, false);
        if let Some(l) = e.find(&|e| e.key == "menu-rows") { crate::menu::fade(&mut p.quads[from..], l.rect.map(|v| v * k), m.more(), k); }
        self.shown = Some((id, place, e));
    }
    fn idle(&mut self) { if let Some(s) = self.desk.current() { self.flow.forget(&s.turns); } self.flow.rest(); self.signs.forget(); self.pics.rest(); self.figs.rest(); qingqi::memory::release(); }
}
impl App {
    /// Has everything that's on its way go on. True while something still is.
    fn bends(&mut self, dt: f32) -> bool {
        let m = self.set.nums.motion;
        for d in &self.keep.projects { let to = self.keep.open.contains(d) as u8 as f32; self.opens.entry(d.clone()).or_insert_with(|| Bend::new(to, 0.22)).go(to); }
        let empty = self.area.edit.text.trim().is_empty() && self.files.is_empty();
        let stops = empty && self.desk.current().is_some_and(|s| s.busy.is_some());
        let b = |v: bool| v as u8 as f32;
        self.drawer.go(b(self.over_side));
        self.stops.go(b(stops));
        self.sends_now.go(b(!empty));
        // These are only shown on their way in.
        if self.dialog.is_some() { self.dialog_in.go(1.0); } else { self.dialog_in.put(0.0); }
        if self.hot.starts_with("rail") { self.rail_in.go(1.0); } else { self.rail_in.put(0.0); }
        let place = (self.page, self.desk.now.clone(), matches!(self.shows(), Shows::Talk));
        if place != self.place {
            // What was just sent is there from the beginning.
            if self.leaves.is_none() && self.lands.is_none() && (place.2 || place.0 != Page::Talk) { self.came.put(0.0); self.came.go(1.0); }
            self.place = place;
        }
        if self.lands.is_some() && matches!(self.shows(), Shows::Talk) && let Some((_, l)) = &mut self.lands { if l.end() == 0.0 { l.go(1.0); } else if !l.moving() { self.lands = None; } }
        if self.lands.is_some() && self.leaves.as_ref().is_none_or(|l| l.at.elapsed() > Duration::from_secs(2)) && self.lands.as_ref().is_some_and(|l| l.1.end() == 0.0) { self.lands = None; }
        let mut any = self.lands.is_some();
        for b in self.opens.values_mut().chain([&mut self.drawer, &mut self.stops, &mut self.sends_now, &mut self.dialog_in, &mut self.rail_in, &mut self.came]).chain(self.lands.as_mut().map(|l| &mut l.1)) { b.step(if m > 0.0 { dt / m } else { 1.0 }); any |= b.moving(); }
        any
    }
    /// All that isn't on top or in the conversation, in its place.
    fn frame(&self, p: &mut Painter, shape: &Shape) -> El {
        let mut e = self.base(p, shape);
        e.layout(p, self.k, [0.0, 0.0, self.size.0, self.size.1]);
        // The field comes down from the middle once something has been said.
        if let Some((from, b)) = &self.lands && matches!(self.shows(), Shows::Talk) && let Some(y) = e.find(&|e| e.key == "box").map(|e| e.rect[1]) && let Some(d) = bend::find(&mut e, "dock") { bend::shift(d, 0.0, ((from - y) * (1.0 - b.now()) * self.k).round() / self.k); }
        e
    }
    /// What stands above the field while it works, as LiteMiyu has it: a light runs along the words. After that comes what keeps it.
    fn pulse(&self, p: &mut Painter, r: [f32; 4]) -> Option<Duration> {
        let s = self.desk.current()?;
        let (since, k, t) = (s.busy?, self.k, &self.tone);
        let st = |bold| Style { size: (self.look.t3 * k * 64.0) as i32, bold, mono: false };
        let line = p.line(&say::pulse(since.elapsed(), s.live().map_or(0, |t| t.key)), st(true));
        let (x, y, (up, tall)) = ((r[0] + 14.0) * k, r[1] * k, p.fonts.line(st(true)));
        let y = (y + ((r[3] - 8.0) * k - tall) / 2.0 + up).round();
        let from = p.quads.len();
        p.text(&line, st(true), x.round(), y, t.link);
        let moves = qingqi::design::motion();
        if moves { crate::flow::glow(&mut p.quads[from..], x, line.width, since, say::SWEEP.as_millis() as f32, t.link, look::mix(t.link, t.ink, 0.85), line.width * 0.3); }
        let more = if let Some(r) = &s.retry { Some((r.clone(), t.warn)) } else { matches!(s.live().and_then(|t| t.parts.last()), Some(Part::Note { how: Tell::Busy, .. })).then(|| ("正在压缩上下文".into(), t.dim)) };
        if let Some((m, c)) = more {
            // The words before it change, and this doesn't jump about with them.
            let at = x + line.width.max(self.look.t3 * k * 7.0) + 12.0 * k;
            if let Some(m) = qingqi::el::fit(p, &m, st(false), (r[0] + r[2] - 8.0) * k - at, qingqi::el::Cut::End).pop() { let l = p.line(&m, st(false)); p.text(&l, st(false), at.round(), y, c); }
        }
        Some(if moves { crate::flow::FRAME } else { Duration::from_millis(1000 - since.elapsed().as_millis() as u64 % 1000) })
    }
    /// The bar of something that scrolls. Says when it looks different by itself.
    fn bar(&mut self, p: &mut Painter, r: [f32; 4], page: bool, held: bool) -> Option<Duration> {
        let (k, t) = (self.k, self.tone);
        let over = self.held.is_none() && self.menu.is_none() && self.mouse.is_some_and(|(x, y)| x >= r[0] + r[2] - 10.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]);
        let s = if page { &mut self.pages } else { &mut self.list };
        s.bar.update(s.at, held || over);
        if let Some((top, h)) = s.handle() && s.bar.shown() > 0.0 {
            let (w, c) = if held || over { (7.0, t.dim) } else { (5.0, look::a(t.ink, 0.3)) };
            p.rect([((r[0] + r[2] - 2.0 - w) * k).round(), ((r[1] + top + 2.0) * k).round(), (w * k).round(), ((h - 4.0) * k).round()], w * k / 2.0, look::a(c, c[3] as f32 / 255.0 * s.bar.shown()));
        }
        if s.bar.moving() { Some(Duration::ZERO) } else { s.bar.next().map(|t| t.saturating_duration_since(Instant::now())) }
    }
}
/// Everything it started ends, and what there is of it is kept.
pub fn finish(mut desk: Desk) { desk.stop_all(Duration::from_secs(31)); }
