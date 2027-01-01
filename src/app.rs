//! The window: what's shown, what presses and keys do, and when it's drawn again.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use qingqi::area::{Area, Ink};
use qingqi::edit::{Did, TextEdit};
use qingqi::el::Grip;
use qingqi::fade::Fade;
use qingqi::font::Style;
use qingqi::hint::{About, Hint};
use qingqi::keys::{Key, Mods};
use qingqi::paint::Painter;
use qingqi::scroll::Scroll;
use qingqi::theme::Theme;
use qingqi::way::Way;
use qingqi::window::{AROUND, Button, Cursor, Event, Formats, Popup, Program, Side, Take, Waker, Window};

use crate::bend::{self, Bend, Marks, STEP};
use crate::ctx::{self, Context, Sort};
use crate::desk::{Desk, News, Note, Stage, kept};
use crate::files::{self, Added};
use crate::flow::{Flow, View, turning};
use crate::git::{Git, Of, Op, Site};
use crate::keep::{self, Keep};
use crate::look::{self, Look, Set, Shade, Tone};
use crate::menu::{self, Cmd, Menu, Row};
use crate::page::Act;
use crate::leaf::{self, Came, Go, Holds, Leaf, Past, Step, Whence};
use crate::panel::{self, Panel, Tab};
use crate::past::{self, Picker, Recall, Said};
use crate::figs::Figs;
use crate::pics::{self, Pics};
use crate::portal::{self, Pick};
use crate::raw::Raw;
use crate::say;
use crate::signs::Signs;
use crate::talk::{self, From, Part, Tell};
use crate::turns::{self, Made};
use crate::view::{BESIDE, El, FIELD, Shows, across};
use crate::settings::Settings;
use crate::words::{self, tr, zh};

mod guide;
mod hunt;
pub use hunt::names;
mod settings;
mod settings_pages;
mod settings_view;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page { Talk, All, Projects }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus { Say, Find, /** What a commit is to say. */ Words, /** The files that aren't committed. */ Git, /** What goes on in the background. */ Tree, /** The files that turns have changed. */ Shelf, /** The browser page. */ Web }
/// What a press does.
#[derive(Clone, PartialEq, Debug)]
pub enum Do { /** Something in the guide. */ Guide(crate::guide::Press), Nothing, Side, Veil, /** The edge of what's at the left, or at the right. */ Grip(bool), Look, New(Option<String>), Page(Page), /** Looks for a session, and goes to one that was found. */ Hunt, Found(String), Open(String), More(String), Project(String), AddProject, Say, Attach, Model, Send, Stop, Unsay(usize), Unfile(usize), Where, Preset, Usage, Bottom, Jump(u32), Filter(u8), Find, Name, No, Yes, Entry(usize), /** One in the menu beside that. */ Under(usize), Restart, Again, Timer, Unedit, Show(PathBuf), /** Opens it with the program that's for it. */ Outside(PathBuf), PinAll, DeleteAll, PickNone, /** What's looked for in a menu is written there. */ Seek, /** Text in a menu that can be selected. */ Read, /** One of the list of what was typed. */ Said(usize), Unpick, /** What's at the right. */ Panel, Tab(Tab), /** What goes on in the background, wherever that's shown. */ Tasks, /** The output of a command. */ Peek(String), /** The conversation of a subagent, or the one it's from. */ Into(String), Halt(String), /** Shows what's below a row of the tree or in a folder of the list, or doesn't any more. */ Limb(String), Whole(String), Take(String), Shut, /** One of what's open at the right, and to close it. */ Sheet(u32), Shed(u32), /** The list of files that have changed comes out of its button. */ Drop, /** The branches there are. */ Branch, /** Something on the page about the repository. */ Git(crate::changes::Go), /** How one has changed. */ See(Of), AllChanges, Words, WriteWords, Init, /** Shows how a file has changed, or what's in it, and what a turn did, or all of them. */ Flip, /** What was looked at before, and after that. */ Back, Forth, /** A file of those listed. */ Past(usize), /** What all turns of the session did. */ Every, /** Every part of the context as it's sent, from this one on, or from the largest of a sort. */ Raw(usize), RawSort(Sort), /** In that window: another part, only one kind of them, one of the texts of a call, and what's shown to the clipboard. */ RawAt(usize), RawOnly(u8), RawPart(Option<ctx::Of>), RawCopy, /** A command, as if it had been typed. */ Order(&'static str), /** Something in the window for settings. */ Set(crate::settings::Press), /** Something on the browser page. */ Web(crate::webview::Act) }
#[derive(Clone, PartialEq, Debug)]
pub enum Dialog { Undo { id: String, turn: i64, turns: usize }, Redo { id: String, key: u32, turns: usize }, Delete(String), DeleteAll(Vec<String>), Rename(String), Costs { id: String, preset: String, text: String }, /** So many sessions are at work where the files will be others. */ Switch(Op, usize, Site), /** Something that git is only to do once it's been said what that means. It may be said to go without asking from then on. */ Git { title: String, about: String, yes: &'static str, bad: bool, always: bool, then: Op, /** Where it was asked about. */ at: Site }, /** A new branch from this commit. */ BranchAt(String, Site), /** Changes of so many files are to be put aside, and what else there is to say. */ Stash(usize, Option<String>, Site), /** What git had to say. */ Said(String), /** So many sessions are at work, or git still is. */ Quit(usize), Picture(PathBuf), /** Commands and keys. */ Help, /** Every part of the context. */ Raw, Settings, /** The first steps. */ Guide, /** Sessions are looked for. */ Hunt }
/// A message that's written anew: whose it is, and what was in the field before.
pub struct Edit { id: String, turn: i64, pub key: u32, before: Note }
/// What left the field, and where its text began, in points. The turn that it has become, which it hasn't yet while there's no session for it.
struct Leaves { from: [f32; 2], key: Option<u32> }
use crate::head::Head;
enum Msg { /** Something for the right: which time that was asked for, and how. */ Came(u32, Step, Came), /** The files that turns of a session have changed, and what they were looked for for. */ Past((String, usize), Option<Past>, String), Agent, /** Which program there is for that, and the how manieth time it was looked for. */ Found(u32, Result<String, String>), Interface, /** What came of turns of this session. */ Made(String, Vec<(u32, Made)>), /** Which branch a folder is on. */ Head(String, Option<Head>), /** What was opened, or its folder. */ Opened(Result<bool, String>), /** For this session, or the one that isn't there yet. */ Files(Option<String>, Vec<Result<Added, String>>), Chosen(Pick, Result<Vec<PathBuf>, String>), Clip(Option<Formats>), /** Where something was saved, and what it's called. */ Saved(&'static str, Result<PathBuf, String>) }
/// What's saved: text, or a picture, which has another ground if it has none.
enum What { Text(String), Picture(PathBuf, Option<[u8; 4]>) }
/// What came of a command: it's done, it's nothing of ours, or there's no such thing.
#[derive(PartialEq)]
enum Ran { Yes, Theirs, No }
/// What has to wait until text can be measured.
enum In { Down { x: f32, y: f32, clicks: u32, extend: bool }, Drag(f32, f32), Up(f32, f32), Key(Key, Mods), /** From an input method. */ Write(String) }
/// What the pointer has hold of, outside of the conversation.
#[derive(Clone, PartialEq, Debug)]
pub enum Held { Press(String), Field, Words, /** The text in a menu. */ Read, Flow, /** The conversation's text at the right. */ Leaf, /** The text of a part of the context. */ Raw, List(f32), Pages(f32), Find, Name, /** What's written in among the settings, in one line or in several. */ Set, SetArea, Seek, /** The bar of a list about the repository, and where it was taken. */ Bar(&'static str, f32), /** The edge between the changes and the history. */ Split(f32), /** The edge of what's at the left or at the right, and how far from it that was taken. */ Grip(bool, f32), /** The browser page. */ Web }

/// How the window is divided, in points.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shape { pub w: f32, pub h: f32, /** It's too narrow for the sidebar to be beside the rest. */ pub slim: bool, pub docked: bool, pub side: f32, pub stage: f32, /** How much of it is taken at the right. */ pub panel: f32, pub dock: f32, /** How high the text in the field is. */ pub field: f32 }

pub struct App {
    pub web: crate::web::Web, pub hands: crate::webview::Hands,
    pub desk: Desk, pub keep: Keep, pub set: Set, theme: Theme, pub look: Look, pub tone: Tone, pub signs: Signs, pub pics: Pics, pub figs: Figs, pub k: f32, pub born: Instant,
    pub page: Page, pub focus: Focus, pub over_side: bool, /** How far the sidebar is out. */ slide: Way, /** It lies over the rest as long as the pointer is there. When that changes, and that it doesn't come out until the pointer was elsewhere. */ pub peek: bool, peek_at: Option<Instant>, peek_off: bool, /** How far it has gone from there to its own place. */ pub pins: Bend, pub area: Area, pub files: Vec<Added>, /** What was written for a new session. */ home: Note, pub find: TextEdit, pub name: TextEdit, pub filter: u8,
    pub flow: Flow, pub list: Scroll, pub pages: Scroll, pub hot: String, /** Sessions that something is to be done with together, and the one that a range begins at. */ pub picked: Vec<String>, anchor: Option<String>, pub menu: Option<Menu>, menus: u64, pub dialog: Option<Dialog>, pub toast: Option<(String, Instant)>, pub dropping: bool,
    /** The first message, which has no session yet. */ first: Option<Note>, preset: String, since: Instant, /** When mi was started. */ begun: Instant, escape: Option<Instant>,
    pub panel: Panel, /** The menu is about what's at the right. */ in_leaf: bool, mid: El, /** The list beside what's open, as it was drawn. */ pub side: Option<crate::tabs::Side>, mid_marks: Marks,
    base: El, over: El, shown: Option<(u64, [f32; 4], El)>, /** The same of the one beside it. */ shown_by: Option<(u64, [f32; 4], El)>, /** When that closes, with the pointer on another line. */ strays: Option<Instant>, /** Which menu the window knows of. */ popped: Option<(u64, bool)>, /** What's in it has changed since. */ repop: bool, pub hint: Hint, pub mouse: Option<(f32, f32)>, pub held: Option<Held>, queue: Vec<In>, drawn: Instant, size: (f32, f32), pub focused: bool, reads: HashMap<u64, Kind>, /** Files that are still being read, by whose they are. */ adds: Vec<Option<String>>, /** It's to be sent once they have been. */ sends: bool, listed: Instant,
    /** Projects in the sidebar, and how far they're open. */ pub opens: HashMap<String, Bend>, /** The sidebar over the rest, a dialog, the user's messages at the right: how far they're there. */ pub drawer: Bend, pub dialog_in: Bend, pub rail_in: Bend, /** The button in the field stops something, and it sends something. */ pub stops: Bend, pub sends_now: Bend,
    marks: (Marks, Marks, Marks, Marks), /** The field's box comes down from there. */ lands: Option<(f32, Bend)>, leaves: Option<Leaves>, pub edit: Option<Edit>, /** The list of commands comes and goes. */ fade: Fade<Do>, /** When the menu was last drawn. */ menu_at: Instant,
    /** Something in the frame turns, and a picture comes. */ pub turns: Cell<bool>, pub comes: Cell<bool>,
    /** The folder that's worked in, and which branch that's on. */ pub head: (String, Option<Head>), /** That's being read, and whether it's to be read again after that. */ heeds: Option<bool>, /** The session it was read for last. */ head_of: Option<String>,
    /** What was typed before: the list of it, and what the arrows bring back. */ pub picker: Option<Picker>, recall: Option<Recall>, /** This turn is to be gone to once it's there. */ seeks: Option<(String, i64)>, /** This session is to be saved as a document once all of it is there. */ exports: Option<String>, /** What the clipboard is to get, and whether the window is to close. */ clip: Option<Formats>, quits: bool, /** The window for settings is to open. */ opens_sets: bool, pub help: Scroll,
    /** What's known of the repository that's worked in. */ pub git: Git, /** Looks for sessions. */ pub hunt: hunt::Hunt, /** What the next commit is to say, and what was begun for other folders. */ pub words: Area, pub begun_words: HashMap<String, crate::changes::Begun>, pub words_of: String, /** Something was done where the repository is, so it has to be looked at by then. */ stale: Option<Instant>, /** What was chosen with the keys on a page. */ pub at_row: Option<String>, /** What was in the field as it was cleared, the last first, and what was put aside. */ cleared: Vec<String>, aside: Option<Note>,
    /** What was there as the turns began that go on, by session. */ watch: HashMap<String, (u32, turns::Start)>, /** So often something was asked for at the right: only the last one counts. And whether the list there may be another by now, with what it's being read for. */ pub asks: u32, made: usize, listing: Option<(String, usize)>,
    /** What's in the context, as long as that's looked at, and what it was asked for. */ pub ctx: Option<Context>, /** The window for settings, as long as it's open. */ pub sets: Option<Box<Settings>>, /** How that comes and goes. */ sets_seen: settings::Seen, /** The first steps, as long as they're there, whether they were put off, and how far the next one is from its place. */ pub guide: Option<Box<crate::guide::Guide>>, guide_off: bool, /** The first run was left half way, if that's known. */ guide_left: Option<bool>, guide_turn: Bend, ctx_key: Option<(String, u64, usize, bool)>, pub raw: Raw,
    /** What the portal knows our window by. */ handle: String,
    /** What was last saved. */ saved: Keep, /** How long drawing it took. */ cost: Duration, /** Which program mi is, once that was started, and how often it was. */ program: String, launches: u32, waker: Waker, to: mpsc::Sender<Msg>, from: mpsc::Receiver<Msg>, saves: bool, /** Where mi goes when the window does. */ left: Left,
}
type Left = std::rc::Rc<std::cell::RefCell<Option<Desk>>>;
impl Drop for App { fn drop(&mut self) { self.guide_keep(); *self.left.borrow_mut() = Some(std::mem::take(&mut self.desk)); } }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind { Text, Uris, Picture }

const RUNS: &str = zh!("可执行文件不会直接打开，已打开所在目录");
/// So long something is waited for before that's shown.
const LATE: Duration = Duration::from_millis(300);
/// Between the field and the list of commands, and as much room as that has to have below it.
const APART: f32 = 6.0;
const ENOUGH: f32 = 240.0;
/// With the pointer on another line, the menu beside one stays for this long, so that one gets there across the corner.
const STRAY: Duration = Duration::from_millis(300);
/// So long after something was done it's looked at what has become of files.
const SOON: Duration = Duration::from_millis(300);
/// How long mi has to have worked to be started again by itself.
const STEADY: Duration = Duration::from_secs(10);
/// How long the sidebar takes, in seconds.
const SLIDE: f32 = 0.24;
/// The narrowest that both sides can be.
pub const LEAST: (f32, f32) = (190.0, 300.0);
/// So near to the edge the pointer brings the sidebar out, after so long, and it goes so long after the pointer has.
const EDGE: f32 = 5.0;
const COMES: Duration = Duration::from_millis(160);
const GOES: Duration = Duration::from_millis(320);
/// As mi says it.
const BUSY: &str = zh!("回答进行中，请中断或等待完成");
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
            web: crate::web::Web::new(start.then(|| waker.clone()), set.web.clone()), hands: Default::default(),
            desk: Desk::default(), look: look::look(set.all(), 1.0), tone: look::tone(&theme, keep.shade.unwrap_or(set.shade)), keep: keep.clone(), set, theme, signs: Signs::default(), pics: Pics::new(start.then(|| waker.clone())), figs: Figs::new(start.then(|| waker.clone())), k: 1.0, born: Instant::now(),
            page: Page::Talk, focus: Focus::Say, over_side: false, slide: Way::new(keep.side as u8 as f32, SLIDE), peek: false, peek_at: None, peek_off: false, pins: Bend::new(1.0, SLIDE), area: Area::default(), files: vec![], home: Note::default(), find: TextEdit::default(), name: TextEdit::default(), filter: 0,
            flow: Flow::default(), list: Scroll::default(), pages: Scroll::default(), hot: String::new(), picked: vec![], anchor: None, menu: None, menus: 0, dialog: None, toast: None, dropping: false,
            first: None, preset: String::new(), since: Instant::now(), begun: Instant::now(), escape: None, panel: Panel::new(keep.panel), in_leaf: false, mid: qingqi::el::el(), side: None, mid_marks: Marks::default(), base: qingqi::el::el(), over: qingqi::el::el(), shown: None, shown_by: None, strays: None, popped: None, repop: false, hint: Hint::default(), mouse: None, held: None, queue: vec![], drawn: Instant::now(), size: (0.0, 0.0), focused: true, reads: HashMap::new(), adds: vec![], sends: false, listed: Instant::now(),
            opens: HashMap::new(), drawer: Bend::new(0.0, 0.26), dialog_in: Bend::new(0.0, 0.14), guide: None, guide_off: false, guide_left: None, guide_turn: Bend::new(0.0, 0.2), rail_in: Bend::new(0.0, 0.16), stops: Bend::new(0.0, 0.18), sends_now: Bend::new(0.0, 0.14), marks: Default::default(), lands: None, leaves: None, edit: None, fade: Fade::default(), menu_at: Instant::now(),
            head: Default::default(), heeds: None, head_of: None, turns: Cell::new(false), comes: Cell::new(false), picker: None, recall: None, seeks: None, exports: None, clip: None, quits: false, opens_sets: false, sets_seen: Default::default(), git: Git::new(start.then(|| waker.clone())), hunt: hunt::Hunt::new(start.then(|| waker.clone())), words: Area::default(), begun_words: HashMap::new(), words_of: String::new(), stale: None, at_row: None, cleared: vec![], aside: None, watch: HashMap::new(), asks: 0, made: 0, listing: None, ctx: None, sets: None, ctx_key: None, raw: Raw::default(), handle: String::new(), help: Scroll::default(), saved: keep.clone(), cost: Duration::ZERO, program: String::new(), launches: 0, waker, to, from, saves: start, left,
        };
        s.git.wide = s.keep.every;
        s.motion_set(); s.pics.cards.allow(s.set.pages); s.measured(1.0);
        if start {
            if let Some(w) = wrong.first() { s.tell(tr!("设置文件{}", w)); }
            let (t, w) = (s.to.clone(), s.waker.clone());
            std::thread::spawn(|| { pics::tidy(); turns::tidy(&turns::stores()); });
            follow_theme(move || if t.send(Msg::Interface).is_ok() { w.wake(); });
            s.web.begin();
            s.launch();
        }
        s
    }
    /// What everything is measured by, at `k` pixels to the point.
    fn measured(&mut self, k: f32) {
        (self.k, self.look) = (k, look::look(self.set.all(), k));
        explain(&self.look);
        if let Some(m) = &mut self.menu { m.forget(); }
    }
    fn motion_set(&mut self) { qingqi::design::set_motion(qingqi::theme::motion() && self.set.nums.motion > 0.0); self.slide = Way::new(self.slide.end(), SLIDE * self.set.nums.motion); }
    /// Goes by what the user's file says by now.
    fn reread(&mut self) {
        let (s, wrong) = settings();
        if s == self.set || !self.saves { return; }
        self.web.set(s.web.clone());
        self.set = s;
        self.pics.cards.allow(self.set.pages);
        self.lend();
        self.measured(self.k);
        self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade));
        self.motion_set();
        if words::now() != self.set.speaks() { self.speak(); }
        if let Some(x) = wrong.first() { self.tell(tr!("设置文件{}", x)); }
    }
    /// It's another language from now on. What's written anew all the time follows by itself, and the rest is read or laid out again.
    fn speak(&mut self) {
        words::set(self.set.speaks());
        self.flow.renew();
        self.panel.flow.renew();
        (self.ctx, self.ctx_key, self.panel.past) = (None, None, None);
        self.panel.fade();
        self.panel.bench.rest();
        self.git.anew();
        self.panel.mark();
        if self.panel.on.is_some() { self.panel.late = true; self.again(); }
    }
    /// Has the desktop say that an answer is there, if nobody looks.
    fn announce(&self, id: &str) { if self.set.notify && !self.focused && let Some(s) = self.desk.get(id).filter(|s| s.agent.is_none()) { crate::notify::send(&s.title, if s.mark { tr("出错，未完成") } else { tr("回答完成") }); } }
    /// The AI of the next session may use the browser page, or not.
    fn lend(&mut self) { self.desk.servers = self.web.server().filter(|_| self.set.lends).into_iter().collect(); }
    /// Starts mi. Which program that is may have to be found out first, and nobody waits for that here.
    fn launch(&mut self) {
        (self.since, self.begun) = (Instant::now(), Instant::now());
        self.launches += 1;
        if self.set.agent != crate::agent::AUTO { return self.run(self.set.agent.clone()); }
        self.desk.awaits();
        let (n, t, w) = (self.launches, self.to.clone(), self.waker.clone());
        std::thread::spawn(move || if t.send(Msg::Found(n, crate::agent::find())).is_ok() { w.wake(); });
    }
    fn run(&mut self, program: String) {
        let (t, w) = (self.to.clone(), self.waker.clone());
        self.lend();
        self.desk.start(&program, log(), self.set.nums.turns as u32, move || { t.send(Msg::Agent).ok(); w.wake(); });
        (self.program, self.begun) = (program, Instant::now());
    }
    /// By its name it's known where its files are, and some of its settings are only there.
    fn named(&mut self) {
        if !self.saves || !self.desk.ready { return; }
        let was = (crate::agent::home(), self.desk.unmoved);
        crate::agent::is_called(&self.desk.name);
        self.desk.unmoved = crate::agent::is_unmoved();
        if (crate::agent::home(), self.desk.unmoved) != was { self.desk.bare = false; self.reread(); }
    }
    /// This session isn't there, for whatever reason. What's remembered of it isn't touched.
    fn lost(&mut self, id: &String, shown: bool) {
        self.panel.forget(id);
        if self.desk.next.as_ref() == Some(id) { self.desk.next = None; }
        if shown { self.desk.now = None; self.flow = Flow::default(); self.fetch(); let (d, p) = self.at_home(); self.desk.begin(&d, &p); }
        self.picked.retain(|p| p != id);
    }
    /// Starts it again if it isn't there, for something that needs it.
    fn revive(&mut self) { if self.desk.down.is_some() { self.launch(); } }
    /// Nothing can be asked of mi now. It's started if it isn't there, and that's said.
    fn is_off(&mut self) -> bool {
        if !self.desk.is_off() { return false; }
        self.revive();
        self.tell(match &self.desk.down { Some(e) => tr!("mi 启动失败：{}", e), None => tr("mi 正在启动，请稍后再试").into() });
        true
    }
    pub fn save(&mut self) { if self.saves { if let Err(e) = self.keep.share(&self.saved, &keep::file()) { self.tell(tr!("保存失败：{}", e)); } self.saved = self.keep.clone(); } }
    pub fn tell(&mut self, s: impl Into<String>) { self.toast = Some((s.into(), Instant::now() + TOAST)); }
    pub fn size(&self) -> (f32, f32) { self.size }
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
        (self.picker, self.recall) = (None, None);
        // Where one is on the way to, there's still something to be gone to.
        self.seeks = self.seeks.take().filter(|s| self.desk.next.as_ref() == Some(&s.0));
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
        self.over_side = false;
        if self.desk.now.as_deref() == Some(id) { self.desk.next = None; (self.page, self.focus) = (Page::Talk, Focus::Say); return; }
        self.revive();
        self.since = Instant::now();
        // What's there stays until the other one can be shown, so that nothing empty is ever seen between them.
        if self.desk.prepare(id) { self.turn_to(id); }
    }
    /// The one that was to be shown is there by now, or takes so long that this has to be said.
    fn arrive(&mut self) { if let Some(id) = self.desk.next.clone() && (self.late() || self.desk.get(&id).is_none_or(|s| s.stage != Stage::Opens)) { self.turn_to(&id); } }
    fn turn_to(&mut self, id: &str) {
        (self.page, self.focus) = (Page::Talk, Focus::Say);
        // It's about what was there before.
        self.menu = None;
        self.stow();
        self.desk.open(id);
        (self.flow, self.leaves) = (Flow::default(), None);
        self.fetch();
        if let Some(i) = self.keep.unread.iter().position(|u| u == id) { self.keep.unread.remove(i); self.save(); }
    }
    fn go_home(&mut self, dir: Option<String>) {
        (self.page, self.over_side, self.focus) = (Page::Talk, false, Focus::Say);
        self.desk.next = None;
        if let Some(d) = dir { self.keep.dir = d; self.save(); }
        if !self.is_home() { self.stow(); self.desk.look_away(); (self.flow, self.leaves) = (Flow::default(), None); self.fetch(); }
        let (d, p) = self.at_home();
        self.desk.begin(&d, &p);
    }
    fn send(&mut self) {
        let n = Note { text: self.area.edit.text.clone(), files: self.files.clone() };
        if n.is_empty() || !matches!(self.shows(), Shows::Home | Shows::Talk) { return; }
        if let Some(a) = self.desk.current().and_then(|s| s.agent.clone()) {
            if !self.desk.root().and_then(|r| r.tasks.iter().find(|j| j.id == a.1)).is_some_and(|j| j.talks) { return self.tell(tr("子代理已停止，无法继续对话")); }
            self.remember(&n.text);
            self.area.set("");
            let id = self.desk.now.clone().unwrap();
            self.desk.say(&id, Note { text: n.text, files: vec![] });
            return self.flow.follow(false);
        }
        if self.reads_files() { self.sends = true; return self.tell(tr("正在读取附件，完成后自动发送")); }
        if n.files.is_empty() && self.edit.is_none() { match self.command(&n.text) { Ran::Yes => return self.remember(&n.text), Ran::No => return self.tell(tr("命令不存在")), Ran::Theirs => {} } }
        if self.edit.is_some() && self.desk.current().is_some_and(|s| s.busy.is_some()) { return self.tell(tr(BUSY)); }
        self.remember(&n.text);
        let shown = !self.area.edit.text.trim().is_empty() || !self.files.is_empty();
        let from = self.rect("text").filter(|_| shown).map(|r| [r[0], r[1] - self.area.scroll.at]);
        self.leaves = None;
        if from.is_some() && self.is_home() { self.lands = self.rect("box").map(|r| (r[1], Bend::new(0.0, 0.34 * self.set.nums.motion))); }
        self.area.set("");
        self.files.clear();
        self.revive();
        if self.is_home() { (self.first, self.leaves) = (Some(n), from.map(|from| Leaves { from, key: None })); self.begin(); return; }
        let id = self.desk.now.clone().unwrap();
        if let Some(e) = self.edit.take() {
            // What was in the field before is still wanted.
            self.area.set(&e.before.text);
            self.files = e.before.files;
            self.desk.edit(&id, e.turn, n);
            return self.flow.follow(false);
        }
        // Only what's said at once goes there. What waits is shown above the field.
        self.leaves = self.desk.say(&id, n).and_then(|k| Some(Leaves { from: from?, key: Some(k) }));
        self.flow.follow(false);
    }
    fn remember(&mut self, t: &str) { self.recall = None; self.cleared.clear(); if self.saves { past::add(&past::file(), t, self.desk.now.as_deref()).ok(); } }
    /// Whose words are to be found again: everyone's, or only those of this session.
    fn typed(&self) -> Vec<Said> { if self.set.own.shared { past::read(None) } else { self.desk.now.as_deref().map(|id| past::read(Some(id))).unwrap_or_default() } }
    /// Brings back what was typed before, or goes back towards what's in the field now. False if there's nothing like that.
    fn bring(&mut self, older: bool) -> bool {
        if self.recall.is_none() {
            if !older || self.edit.is_some() { return false; }
            let draft = self.area.edit.text.clone();
            let all: Vec<String> = self.cleared.iter().cloned().chain(self.typed().into_iter().map(|s| s.text)).filter(|t| t.starts_with(&*draft) && *t != draft).collect();
            if all.is_empty() { return false; }
            self.recall = Some(Recall { all, at: 0, draft });
        }
        let r = self.recall.as_mut().unwrap();
        let at = if older { (r.at + 1).min(r.all.len()) } else { r.at.saturating_sub(1) };
        if at == r.at { return true; }
        r.at = at;
        let t = if at == 0 { r.draft.clone() } else { r.all[at - 1].clone() };
        self.area.set(&t);
        if at == 0 { self.recall = None; }
        true
    }
    fn look_back(&mut self) {
        let all = self.typed();
        if all.is_empty() { return self.tell(tr("暂无历史记录")); }
        self.menu = None;
        self.picker = Some(Picker::new(false, all));
    }
    /// Takes the one that's chosen in the list.
    fn chosen(&mut self) {
        let Some(p) = self.picker.take() else { return };
        let Some(s) = p.now().cloned() else { return };
        self.focus = Focus::Say;
        if let Some(turn) = s.turn { self.seeks = self.desk.now.clone().map(|id| (id, turn)); return; }
        self.recall = Some(Recall { all: vec![s.text.clone()], at: 1, draft: self.area.edit.text.clone() });
        self.area.set(&s.text);
    }
    /// Goes to the turn that was chosen, and saves what's to be saved, once enough is loaded.
    fn reach(&mut self) {
        // Another session is on its way, or it's there and is being told of. Then it's gone to later.
        let waits = self.seeks.as_ref().is_some_and(|s| self.desk.next.as_ref() == Some(&s.0) || self.desk.now.as_ref() == Some(&s.0) && self.desk.down.is_none() && self.desk.get(&s.0).is_some_and(|s| matches!(s.stage, Stage::Shut | Stage::Opens)));
        let Some(s) = self.desk.current() else { self.exports = None; if !waits { self.seeks = None; } return };
        let (id, more, loads) = (s.id.clone(), s.more, s.loads);
        if !waits && let Some((of, turn)) = &self.seeks {
            let key = s.turns.iter().find(|t| t.id == Some(*turn)).map(|t| t.key);
            if *of != id || key.is_some() || !more { if let Some(k) = key { self.flow.go(k); } self.seeks = None; } else if !loads { self.desk.earlier(&id); }
        }
        if let Some(of) = self.exports.clone() {
            if of != id { self.exports = None; } else if !more { self.exports = None; self.export(); } else if !loads { self.desk.earlier(&id); }
        }
    }
    fn export(&mut self) {
        let Some(s) = self.desk.current() else { return };
        let end: String = s.id.chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
        let t = talk::paper(&s.title, &s.turns);
        self.keep_as(What::Text(t), format!("mi-session-{end}.md"), tr("已导出到"));
    }
    /// Asks where to, and saves it there.
    fn keep_as(&mut self, what: What, name: String, said: &'static str) {
        let parent = self.handle.clone();
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || {
            let r = match portal::choose(Pick::Save, &parent, &name) {
                Err(_) => Err(tr("无法打开文件选择窗口，请检查 xdg-desktop-portal").into()),
                Ok(v) => { let Some(to) = v.into_iter().next() else { return }; put(&what, &to).map(|()| to.clone()).map_err(|e| tr!("无法保存 {}：{}", to.display(), e)) }
            };
            t.send(Msg::Saved(said, r)).ok();
            w.wake();
        });
    }
    /// Whether that's a command and nothing to be said: one of ours, or one that nobody knows.
    fn is_order(&self, t: &str) -> bool { matches!(self.parsed(t), Ok(_) | Err(Ran::No)) }
    /// Which command of ours that is, what it was called and what's behind that.
    fn parsed<'a>(&self, t: &'a str) -> Result<(&'static menu::Own, &'a str, &'a str), Ran> {
        let Some(t) = t.trim().strip_prefix('/') else { return Err(Ran::Theirs) };
        let (name, rest) = t.split_once(char::is_whitespace).map_or((t, ""), |(a, b)| (a, b.trim()));
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) || !name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_')) { return Err(Ran::Theirs); }
        let there = self.written().and_then(|id| self.desk.get(&id));
        let Some(c) = menu::known(name) else { return Err(if !rest.is_empty() || there.is_some_and(|s| s.commands.iter().any(|c| c.0 == name)) { Ran::Theirs } else { Ran::No }) };
        if !rest.is_empty() && !menu::TAKES.contains(&c.name) { Err(Ran::Theirs) } else { Ok((c, name, rest)) }
    }
    /// Does what a command says, if it's one of ours.
    fn command(&mut self, t: &str) -> Ran {
        let (c, name, rest) = match self.parsed(t) { Ok(o) => o, Err(r) => return r };
        let t = t.trim().trim_start_matches('/');
        if matches!(c.name, "context" | "rename") && !rest.is_empty() && self.is_off() { return Ran::Yes; }
        if c.name == "context" && !rest.is_empty() { self.set_window(t, rest); return Ran::Yes; }
        let id = self.desk.now.clone();
        let busy = self.desk.current().is_some_and(|s| s.busy.is_some());
        if c.inside && id.is_none() {
            self.tell(match c.name { "undo" => tr("没有可撤回的消息"), "redo" => tr("没有可重新运行的消息"), "edit" => tr("没有可编辑的消息"), "copy" => tr("没有可复制的回答"), "stop" => tr("没有运行中的任务"), "jump" => tr("没有可跳转的消息"), "clear" | "compact" | "context" => tr("上下文为空"), _ => tr("暂无会话") });
            self.area.set("");
            return Ran::Yes;
        }
        // A message that waits for a command to end is taken back first, and the command goes on.
        if busy && c.name == "undo" && let Some(n) = self.desk.unsay_last(id.as_deref().unwrap_or_default()) { self.area.set(""); if let Some(n) = n { self.unite(n); } return Ran::Yes; }
        // What can't be done now stays in the field, and so does what mi may still refuse.
        if busy && matches!(c.name, "undo" | "redo" | "edit" | "clear" | "compact") { self.tell(tr!("回答进行中，不能使用 /{}，请中断或等待完成", name)); return Ran::Yes; }
        if c.name == "delete" && id.as_deref().is_some_and(|id| self.desk.works(id)) { self.tell(tr("回答进行中，请先中断再删除当前会话")); return Ran::Yes; }
        let id = id.unwrap_or_default();
        if busy && c.name == "loop" && self.desk.turn_loop(&id, rest, t) { return Ran::Yes; }
        if c.theirs { return Ran::Theirs; }
        if c.name == "rename" && !rest.is_empty() { self.desk.rename(&id, if rest == "-" { "" } else { rest }, Some(t)); return Ran::Yes; }
        self.area.set("");
        let same = |a: &str| a.eq_ignore_ascii_case(rest);
        match c.name {
            "new" => {
                if !rest.is_empty() { match self.desk.presets.iter().find(|p| same(&p.name) || same(&p.id)) { Some(p) => self.preset = p.id.clone(), None => { self.tell(tr!("预设 {} 不存在", rest)); return Ran::Yes; } } }
                let dir = self.desk.current().map(|s| s.dir.clone());
                self.desk.retry();
                self.go_home(dir);
            }
            "sessions" => { (self.page, self.focus) = (Page::All, Focus::Find); self.pages.to(0.0); self.find = TextEdit::new(rest); self.desk.list(); }
            "rename" => self.rename(&id),
            "delete" => self.dialog = Some(Dialog::Delete(id)),
            "undo" | "redo" | "edit" => self.own(c.name),
            "jump" => self.desk.spoken(&id),
            "stop" => self.desk.stop_everything(&id),
            "model" => { self.models(); if let Some(m) = &mut self.menu && let Some(f) = &mut m.find && !rest.is_empty() { f.insert(rest); self.filter_menu(); } }
            "effort" => {
                let of = self.written().and_then(|id| self.desk.get(&id).and_then(|s| s.effort.all.iter().find(|o| same(&o.0) || same(&o.1)).map(|o| (id, o.0.clone()))));
                match of { Some((id, v)) if !rest.is_empty() => self.desk.choose(&id, "effort", &v), _ => { self.models(); if let Some(m) = &mut self.menu { m.open(true, self.look.h32 * 9.5); } } }
            }
            "preset" => match self.desk.presets.iter().find(|p| same(&p.name) || same(&p.id)).map(|p| p.id.clone()) { Some(p) => self.use_preset(p), None if rest.is_empty() => self.presets(), None => self.tell(tr!("预设 {} 不存在", rest)) },
            "status" | "context" => { let v = self.desk.current().map(if c.name == "status" { menu::status } else { menu::usage }).unwrap_or_default(); let key = if self.rect("usage").is_some() { "usage" } else { "where" }; self.drop(key, Side::Above, v); }
            "copy" => match self.desk.current().and_then(|s| s.turns.iter().rev().map(|t| t.said()).find(|t| !t.is_empty())) { Some(t) => { self.tell(tr!("已复制 {} 个字符", t.chars().count())); self.clip = Some(plain(&t)); } None => self.tell(tr("没有可复制的回答")) },
            "export" => { self.exports = Some(id); self.tell(tr("正在导出")); }
            "config" => self.opens_sets = true,
            "help" => { self.help.to(0.0); self.dialog = Some(Dialog::Help); }
            _ => self.quits = true,
        }
        Ran::Yes
    }
    /// Has the session have a window of its own. What was typed stays until that's done.
    fn set_window(&mut self, typed: &str, to: &str) {
        let Some(id) = self.written() else { return self.tell(tr("暂无会话")) };
        if self.desk.can["window"].as_u64().is_none_or(|n| n == 0) { return self.tell(tr("当前版本的 mi 不支持设置上下文窗口，请更新")); }
        match say::meant(to) { Some(n) => { self.desk.window(&id, n, typed); } None => self.tell(tr("用法：/context 200k，或 /context default 恢复默认")) }
    }
    fn rename(&mut self, id: &str) { let mut e = TextEdit::upto(200); e.insert(self.desk.get(id).map_or("", |s| &s.title)); e.set_selection(0, usize::MAX); self.name = e; self.dialog = Some(Dialog::Rename(id.into())); }
    fn presets(&mut self) { let (side, now) = match self.desk.current() { Some(s) => (Side::Above, s.preset.0.clone()), None => (Side::Below, if self.preset.is_empty() { self.desk.usual.clone() } else { self.preset.clone() }) }; let v = menu::presets(&self.desk.presets, &now); self.drop("preset", side, v); }
    fn use_preset(&mut self, p: String) { match self.desk.now.clone() { Some(id) => self.desk.preset(&id, &p, false), None => { self.preset = p; let (d, p) = self.at_home(); self.desk.begin(&d, &p); } } }
    /// Says the first message, as soon as there's a session for it.
    fn begin(&mut self) {
        let Some(id) = self.desk.fresh.clone() else { let (d, p) = self.at_home(); return self.desk.begin(&d, &p) };
        let Some(n) = self.first.take() else { return };
        let dir = self.desk.get(&id).map(|s| s.dir.clone()).unwrap_or_default();
        let made = self.desk.say(&id, n);
        self.leaves = self.leaves.take().filter(|_| made.is_some()).map(|l| Leaves { key: made, ..l });
        self.desk.now = Some(id);
        self.flow = Flow::default();
        self.flow.follow(false);
        self.keep.used(&dir);
        self.save();
    }
    /// The field is as it was before something in it was written anew.
    fn unedit(&mut self) { if let Some(e) = self.edit.take() { self.area.set(&e.before.text); self.files = e.before.files; } }
    /// What mi's terminal does with the last message.
    fn own(&mut self, what: &str) {
        let last = self.desk.current().and_then(|s| s.turns.iter().rev().find(|t| t.id.is_some() && matches!(t.from, From::User { .. }))).map(|t| (t.key, t.id));
        let (Some((key, Some(turn))), Some(id)) = (last, self.desk.now.clone()) else { return self.tell(match what { "undo" => tr("没有可撤回的消息"), "redo" => tr("没有可重新运行的消息"), _ => tr("没有可编辑的消息") }) };
        match what {
            "undo" => if self.is_free(&id) { self.desk.undo(&id, turn); },
            "redo" => self.anew(key, Act::Redo),
            _ => self.anew(key, Act::Edit),
        }
    }
    fn is_free(&mut self, id: &str) -> bool { let busy = self.desk.get(id).is_some_and(|s| s.busy.is_some()); if busy { self.tell(tr(BUSY)); } !busy }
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
    /// A command has been done, so it goes from where it was typed: from the field, or from what's kept for that session.
    fn untype(&mut self, id: &str, typed: &str) {
        let is = |t: &str| t.trim().strip_prefix('/') == Some(typed);
        if self.written().as_deref() == Some(id) {
            // While a message is written anew, what was there before waits.
            match &mut self.edit { Some(e) => if is(&e.before.text) { e.before.text.clear(); }, None => if is(&self.area.edit.text) { self.area.set(""); } }
        } else if self.desk.fresh.as_deref() == Some(id) { if is(&self.home.text) { self.home.text.clear(); } }
        else if let Some(s) = self.desk.get_mut(id) && is(&s.draft.text) { s.draft.text.clear(); }
    }
    fn news(&mut self) {
        let mut none = false;
        for n in std::mem::take(&mut self.desk.news) {
            let now = |s: &App, id: &str| s.desk.now.as_deref() == Some(id);
            match n {
                News::Tell(t) => self.tell(t),
                News::Ran { id, typed, said } => { self.desk.settled(&id, &typed); if said.is_ok() { self.untype(&id, &typed); } self.tell(match said { Ok(t) | Err(t) => t }); }
                News::Config(n, r) => { let mut r = Some(r); self.guide_came(n, &mut r); if let Some(r) = r { self.sets_came(n, r); } }
                News::Did(id) => self.stirred(&id),
                News::Ended(id) if { self.announce(&id); false } => {}
                News::Ended(id) if now(self, &id) && { self.heads(true); false } => {}
                News::Ended(id) => if !(now(self, &id) && self.page == Page::Talk && self.focused) && !self.keep.unread.contains(&id) && !now(self, &id) { self.keep.unread.push(id); self.save(); },
                News::Opened(id) => if now(self, &id) { self.flow = Flow::default(); if self.edit.as_ref().is_some_and(|e| e.id == id) { self.unedit(); } } else if self.desk.fresh.as_ref() == Some(&id) && self.first.is_some() { self.begin(); },
                News::Gone(id, shown) => { if self.saves { turns::forget(&id); } self.keep.known(|k| k != id); self.save(); self.lost(&id, shown); }
                News::Lost(id, shown) => self.lost(&id, shown),
                // Whoever writes already has something else in mind.
                News::Spoken(id, v) => if now(self, &id) && self.page == Page::Talk && self.dialog.is_none() && self.area.text().is_empty() {
                    let mut v: Vec<Said> = v.into_iter().map(|(turn, at, text)| Said { at, text, turn: Some(turn) }).collect();
                    v.sort_by_key(|s| std::cmp::Reverse(s.turn));
                    if v.is_empty() { self.tell(tr("没有可跳转的消息")); } else { self.menu = None; self.picker = Some(Picker::new(true, v)); }
                },
                News::Unbegun => none = true,
                News::Draft(id) => if now(self, &id) { let n = self.desk.current_mut().map(|s| std::mem::take(&mut s.draft)).unwrap_or_default(); self.unite(n); self.focus = Focus::Say; self.flow.follow(true); },
                // While the window is open what it shows stays, and is asked for again after that.
                News::Context(id, v) => if matches!(self.dialog, Some(Dialog::Raw)) { self.ctx_key = None; } else if self.ctx_key.as_ref().is_some_and(|k| k.0 == id) { self.ctx = self.take_apart(&id, v.as_ref()); },
                News::Costs { session, preset, text } => self.dialog = Some(Dialog::Costs { id: session, preset, text }),
                News::Listed(any) => {
                    let k = self.keep.clone();
                    let all: Vec<String> = self.desk.sessions.iter().map(|s| s.id.clone()).collect();
                    // Without any at all it's rather that they can't be found right now.
                    if any { self.keep.listed(|i| all.iter().any(|a| a == i)); }
                    if k != self.keep { self.save(); }
                    if self.is_home() && self.desk.fresh.is_none() { let (d, p) = self.at_home(); self.desk.begin(&d, &p); }
                }
            }
        }
        self.arrive();
        // It couldn't begin, so what was written is still there to be sent.
        if self.first.is_some() && (none || self.desk.bare || self.desk.down.is_some()) { let n = self.first.take().unwrap(); self.unite(n); }
    }

    // ---------- Doing things ----------

    pub fn seen(&self, key: &str) -> Option<&El> { self.over.find(&|e| e.key == key).or_else(|| self.side_list()?.find(&|e| e.key == key)).or_else(|| self.mid.find(&|e| e.key == key)).or_else(|| self.base.find(&|e| e.key == key)) }
    pub fn rect(&self, key: &str) -> Option<[f32; 4]> { self.seen(key).map(|e| e.rect) }
    pub fn pop(&mut self, from: menu::From, at: [f32; 4], side: Side, rows: Vec<Row>) {
        // The button it came from closes it.
        if self.menu.as_ref().is_some_and(|m| m.from == from && from != menu::From::Place && from != menu::From::Words) { self.menu = None; return; }
        self.menus += 1;
        self.menu = (!rows.is_empty()).then(|| Menu::new(self.menus, from, at, side, rows));
        self.hint.enough();
    }
    /// A menu right above or below the button with this key. It may lie over the field.
    pub fn drop(&mut self, key: &str, side: Side, rows: Vec<Row>) { if let Some(r) = self.rect(key) { self.pop(menu::From::Button(key.into()), [r[0], r[1] - 6.0, r[2], r[3] + 12.0], side, rows); } }
    fn models(&mut self) {
        let Some(s) = self.desk.current().or(self.desk.fresh.as_deref().and_then(|f| self.desk.get(f))) else { return };
        let (rows, foot, long) = (menu::models(&s.model, ""), menu::efforts(&s.effort), menu::is_long(&s.model));
        self.drop("model", Side::Above, rows);
        // Half of a row at the end shows that there are more.
        if let Some(m) = &mut self.menu { (m.foot, m.most) = (foot, self.look.h32 * 9.5); if long { m.find = Some(TextEdit::default()); m.least = 220.0; } }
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
    fn delete_all(&mut self) { self.to_delete(self.picked.clone()); }
    /// Asks whether these are to be deleted. If the AI works in one of them that isn't even asked, as in the terminal, and they stay chosen.
    fn to_delete(&mut self, mut v: Vec<String>) {
        if self.keeps(&v) { return; }
        self.dialog = match v.len() { 0 => return, 1 => Some(Dialog::Delete(v.remove(0))), _ => Some(Dialog::DeleteAll(v)) };
    }
    /// Whether one of these can't be deleted now, which is said.
    fn keeps(&mut self, v: &[String]) -> bool { let works = v.iter().any(|id| self.desk.works(id)); if works { self.tell(tr(BUSY)); } works }
    /// It has been agreed to. Something may have begun in one of them meanwhile.
    fn deletes(&mut self, v: Vec<String>) { if self.keeps(&v) { return; } self.picked.clear(); for id in v { self.desk.delete(&id); } }
    /// The session that's written to, also when it hasn't begun.
    fn written(&self) -> Option<String> { self.desk.now.clone().or(self.desk.fresh.clone()) }
    pub fn act(&mut self, d: Do, w: &mut Window) {
        if matches!(d, Do::Open(_) | Do::New(_) | Do::Page(_)) { self.picked.clear(); self.anchor = None; }
        match d {
            Do::PinAll => self.pin_all(),
            Do::DeleteAll => self.delete_all(),
            Do::PickNone => self.picked.clear(),
            Do::Nothing => {}
            Do::Side => {
                let peeked = std::mem::take(&mut self.peek);
                self.peek_off = true;
                if self.is_slim() { self.over_side ^= true; } else {
                    self.keep.side ^= true;
                    // From where it lies it goes to where it belongs.
                    if peeked && self.keep.side && self.drawer.now() > 0.0 { self.pins.put(0.0); self.pins.go(1.0); }
                    if self.keep.side { self.drawer.put(0.0); }
                    self.save();
                }
            }
            Do::Grip(_) => {}
            Do::Veil => (self.over_side, self.panel.over) = (false, false),
            Do::Panel => if self.has_panel() {
                // What runs is what one wants to see first.
                if !self.has_out() && self.panel.on.is_none() && !(self.panel.tab == Tab::Web && self.web.runs()) && self.desk.root().is_some_and(|s| s.jobs > 0) { self.panel.tab = Tab::Tasks; }
                if self.fits() { self.keep.panel ^= true; self.save(); } else { self.panel.over ^= true; } self.look_git(); } else { self.tell(tr("开始对话后可使用右栏")); },
            Do::Tab(t) => { if t != self.panel.tab { self.panel.scroll.to(0.0); } self.panel.drop = false; self.panel.tab = t; self.look_git(); }
            Do::Tasks => { self.panel.tab = Tab::Tasks; self.bring_out(); }
            Do::Raw(i) => self.raw_open(i),
            Do::RawSort(s) => self.raw_sort(s),
            Do::RawAt(i) => self.raw_to(i),
            Do::RawOnly(f) => self.raw_only(f),
            Do::RawPart(of) => self.raw_part(of),
            Do::RawCopy => self.raw_copy(w),
            Do::Order(c) => self.cmd(Cmd::Say(c), w),
            Do::Peek(j) => { (self.panel.at, self.focus) = (Some(format!("job-{j}")), Focus::Tree); self.panel.open = if self.panel.open.as_ref() == Some(&j) { None } else { Some(j) } }
            Do::Limb(k) => if self.panel.tab == Tab::File { self.shelf_turn(&k); } else { self.limb_turn(&k); },
            Do::Into(j) => { self.panel.at = Some(if j.is_empty() { crate::tree::MAIN.into() } else { format!("job-{j}") }); self.look_into(&j); }
            Do::Halt(j) => if let Some(id) = self.desk.root().map(|s| s.id.clone()) { self.desk.stop_job(&id, &j); },
            Do::Take(j) => if let Some(o) = self.desk.root().and_then(|s| s.outs.get(&j)) { let t = panel::told(&o.text); w.copy_text(&t); self.tell(tr!("已复制 {} 个字符", t.chars().count())); },
            Do::Whole(j) => {
                self.visit(Go::Output(j), Step::New(Some(Tab::Tasks)));
            }
            Do::Shut => { self.asks += 1; self.panel.shut(); }
            Do::Web(a) => return self.web_act(a, w),
            Do::Sheet(id) => self.to_tab(id),
            Do::Shed(id) => self.shut_tab(id),
            Do::Drop => self.panel.drop ^= true,
            Do::Flip if self.panel.late => {}
            Do::Flip => {
                let to = match self.panel.leaf.as_ref().map(|l| &l.go) {
                    Some(Go::File { of: Some((m, i, w)), .. }) => Go::Turn { made: m.clone(), one: Some(*i), whence: w.clone() },
                    Some(Go::Turn { made, one: Some(i), whence }) => Go::File { path: made.items[*i].path.clone(), spot: None, of: Some((made.clone(), *i, whence.clone())) },
                    _ => return,
                };
                self.visit(to, Step::Same);
            }
            Do::Back => match self.panel.was.last() { Some((g, _)) => { let g = g.clone(); self.visit(g, Step::Back); } None => { let next = self.panel.left(); self.act(Do::Shut, w); self.panel.next = next; } },
            Do::Forth => if let Some((g, _)) = self.panel.next.last() { let g = g.clone(); self.visit(g, Step::Forth); },
            Do::Past(n) => if let Some(p) = self.panel.past.as_ref().and_then(|p| p.1.as_ref()) && let Some(f) = p.made.items.get(n) {
                self.panel.at = Some(format!("see-{}", f.path.display()));
                let (made, whence) = (p.made.clone(), p.whence.clone());
                if let Some(go) = shown_as(made, n, whence) { self.peek_at(go); }
            },
            Do::Every => { self.panel.drop = false; if let Some(s) = self.desk.root() { let g = Go::Session { goes: s.busy.is_some(), whence: Whence { session: s.id.clone(), name: self.called(&s.id), ..Whence::default() } }; self.visit(g, Step::New(Some(Tab::File))); } }
            Do::Look => {
                let to = if self.is_dark() { Shade::Light } else { Shade::Dark };
                // The desktop's own colours, if they're like that.
                let own = look::tone(&self.theme, self.set.shade);
                self.keep.shade = if (own.view[0] < 128) == (to == Shade::Dark) { None } else { Some(to) };
                self.save();
                self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade));
            }
            Do::New(d) => { self.desk.retry(); self.go_home(d); }
            Do::Hunt => self.hunt_begin(),
            Do::Found(id) => self.hunt_go(id),
            Do::Page(p) => { self.desk.next = None; self.picker = None; (self.page, self.over_side) = (p, false); self.at_row = None; self.pages.to(0.0); if p == Page::All { self.focus = Focus::Find; self.find.set_selection(0, usize::MAX); } self.desk.list(); }
            Do::Open(id) => if self.page == Page::All { self.hunt_go(id); } else { self.show(&id); },
            Do::More(id) if self.picked.len() > 1 && self.picked.contains(&id) => { let v = menu::several(&self.picked, &self.keep); self.drop(&format!("m-{id}"), Side::Below, v); }
            Do::More(id) => { let key = if self.hot == "title" { "title".to_owned() } else { format!("m-{id}") }; if let Some(s) = self.desk.get(&id) { let v = menu::session(s, &self.keep); self.drop(&key, Side::Below, v); } }
            Do::Project(d) => { if self.page == Page::Projects { if !self.keep.open.contains(&d) { self.keep.open.push(d.clone()); } self.keep.side = true; self.go_home(Some(d)); } else { keep::toggle(&mut self.keep.open, &d); } self.save(); }
            Do::AddProject => self.pick(Pick::Dir, w),
            Do::Say => self.focus = Focus::Say,
            Do::Attach => { let said = self.desk.current().is_some_and(|s| !s.turns.is_empty()); self.drop("attach", Side::Above, menu::attach(said)); }
            Do::Git(g) => self.git_go(g, w),
            Do::See(of) => if let (Some(f), Some(r)) = (self.git.file(&of).cloned(), self.git.repo()) {
                let from = of.commit.as_ref().map_or(String::new(), |c| Git::title(r, c));
                let g = Go::Git { root: r.root.clone(), file: Some(f), of, from };
                let step = self.after_git(); self.visit(g, step);
            } else if let (Some(c), Some(r)) = (of.commit.clone().filter(|_| of.path.is_empty()), self.git.repo()) {
                let from = r.stashes.iter().find(|s| of.staged && s.id == c).map_or_else(|| Git::title(r, &c), crate::changes::called);
                let g = Go::Git { root: r.root.clone(), file: None, from, of };
                let step = self.after_git(); self.visit(g, step);
            },
            Do::AllChanges => self.cmd(Cmd::Changes, w),
            Do::Words => self.focus = Focus::Words,
            Do::WriteWords => {
                if self.program.is_empty() { self.is_off(); return; }
                let model = self.desk.root().map_or(String::new(), |s| s.model.now.clone());
                self.git_do(Op::Words { agent: self.program.clone(), model });
            }
            Do::Init => self.git_do(Op::Init),
            Do::Branch => {
                let d = self.place();
                self.git.look(&d);
                let rows = menu::branches(&self.git, "");
                // It's opened from where it was pressed: under the field, or at the right.
                if self.hot == "git-branch" && let Some(r) = self.rect("git-branch") { self.pop(menu::From::Button("branch".into()), [r[0], r[1] - 6.0, r[2], r[3] + 12.0], Side::Below, rows); }
                else { self.drop("branch", if self.is_home() { Side::Below } else { Side::Above }, rows); }
                if let Some(m) = &mut self.menu { (m.find, m.least, m.most) = (Some(TextEdit::default()), 280.0, self.look.h32 * 9.5); }
            }
            Do::Model => self.models(),
            Do::Send => self.send(),
            Do::Stop => if let Some(id) = self.desk.now.clone() { self.desk.stop(&id); },
            Do::Unsay(i) => if let Some(n) = self.desk.now.clone().and_then(|id| self.desk.unsay(&id, i)) { self.unite(n); self.focus = Focus::Say; },
            Do::Unfile(i) => if i < self.files.len() { self.files.remove(i); },
            Do::Where => { let (side, v) = match self.desk.current() { Some(s) => (Side::Above, menu::dir(&s.dir, &self.keep)), None => (Side::Below, menu::dirs(&self.at_home().0, &self.keep)) }; self.drop("where", side, v); }
            Do::Preset => self.presets(),
            Do::Seek | Do::Read => {}
            Do::Said(i) => { if let Some(p) = &mut self.picker { p.at = i; } self.chosen(); }
            Do::Unpick => self.picker = None,
            Do::Timer => if let Some((id, t)) = self.desk.current().and_then(|s| Some((s.id.clone(), s.timer.clone()?))) { self.drop("timer", Side::Above, menu::timer(&id, &t)); },
            Do::Show(p) => self.dialog = Some(Dialog::Picture(p)),
            Do::Outside(p) => self.outside(p),
            Do::Unedit => { self.unedit(); self.focus = Focus::Say; }
            Do::Usage => if self.has_out() && self.panel.tab == Tab::Context { self.act(Do::Panel, w); } else { self.act(Do::Tab(Tab::Context), w); self.bring_out(); },
            Do::Bottom => self.flow.follow(true),
            Do::Jump(k) => self.flow.go(k),
            Do::Filter(i) => { self.at_row = None; self.filter = i; self.pages.to(0.0); }
            Do::Find => self.focus = Focus::Find,
            Do::Name => {}
            Do::No => if self.in_sets() { self.sets_close(); } else { self.dialog = None; },
            Do::Set(a) => self.sets_act(a, w),
            Do::Guide(a) => self.guide_act(a, w),
            Do::Yes => self.yes(w),
            Do::Entry(i) => {
                if self.menu.as_ref().is_some_and(|m| m.foot_at() == Some(i)) { return self.sub_menu(false, w); }
                if let Some(c) = self.menu.as_ref().and_then(|m| m.cmd(i)) { let keep = matches!(c, Cmd::Model(_)); if !keep { self.menu = None; } self.cmd(c, w); if keep { self.renew_menu(); w.redraw_popups(); } }
            }
            // The first menu stays, where one sees what was chosen.
            Do::Under(i) => if let Some(m) = &mut self.menu && let Some(c) = m.sub.as_ref().and_then(|s| s.cmd(i)) { m.shut(); self.cmd(c, w); self.renew_menu(); w.redraw_popups(); },
            Do::Restart => { self.launch(); }
            Do::Again => if let Some(id) = self.desk.now.clone() { self.since = Instant::now(); if let Some(s) = self.desk.get_mut(&id) { s.stage = Stage::Shut; } self.desk.open(&id); },
        }
    }
    fn yes(&mut self, w: &mut Window) {
        if !matches!(self.dialog, Some(Dialog::Quit(_) | Dialog::Picture(_) | Dialog::Help | Dialog::Raw | Dialog::Settings | Dialog::Guide | Dialog::Hunt)) { self.revive(); }
        match self.dialog.take() {
            Some(Dialog::Undo { id, turn, .. }) => self.desk.undo(&id, turn),
            Some(Dialog::Redo { id, key, .. }) => { self.desk.again(&id, key); self.flow.follow(false); }
            Some(Dialog::Delete(id)) => self.deletes(vec![id]),
            Some(Dialog::DeleteAll(v)) => self.deletes(v),
            Some(Dialog::Rename(id)) if self.is_off() => self.dialog = Some(Dialog::Rename(id)),
            Some(Dialog::Rename(id)) => { let t = self.name.text.trim().to_owned(); self.desk.rename(&id, &t, None); }
            Some(Dialog::Costs { id, preset, .. }) => self.desk.preset(&id, &preset, true),
            Some(Dialog::Quit(_)) => w.close(),
            Some(Dialog::Switch(op, _, at)) => self.git_at(at, op),
            Some(Dialog::Git { then, at, .. }) => self.git_at(at, then),
            Some(Dialog::BranchAt(id, at)) => { let b = self.name.text.trim().to_owned(); if b.is_empty() { self.dialog = Some(Dialog::BranchAt(id, at)); } else { self.go_to(at, Op::BranchAt(b, id)); } }
            Some(Dialog::Stash(n, said, at)) => self.put_aside(n, said.is_some(), at),
            Some(Dialog::Said(_)) => {}
            Some(Dialog::Picture(_) | Dialog::Help | Dialog::Raw | Dialog::Settings | Dialog::Guide | Dialog::Hunt) | None => {}
        }
    }
    fn cmd(&mut self, c: Cmd, w: &mut Window) {
        match c {
            Cmd::Web(a) => self.web_act(a, w),
            Cmd::Pin(id) => { keep::toggle(&mut self.keep.pins, &id); self.save(); }
            Cmd::Rename(id) => self.rename(&id),
            Cmd::CopyId(t) | Cmd::CopyDir(t) => { w.copy_text(&t); self.tell(tr("已复制")); }
            Cmd::PinAll => self.pin_all(),
            Cmd::DeleteAll => self.delete_all(),
            Cmd::Delete(id) => self.to_delete(vec![id]),
            Cmd::Model(v) => if let Some(id) = self.written() { self.desk.choose(&id, "model", &v); },
            Cmd::Effort(v) => if let Some(id) = self.written() { self.desk.choose(&id, "effort", &v); },
            Cmd::Dir(d) => self.go_home(Some(d)),
            Cmd::OtherDir => self.pick(Pick::Dir, w),
            Cmd::Preset(p) => self.use_preset(p),
            Cmd::Slash(s) => { self.area.set(&s); self.focus = Focus::Say; }
            Cmd::StopTimer(id) => self.desk.stop_timer(&id),
            Cmd::Own(c) => { self.area.set(&format!("/{c}")); self.send(); }
            Cmd::Large(p) => self.dialog = Some(Dialog::Picture(p)),
            Cmd::Outside(p) => self.act(Do::Outside(p), w),
            Cmd::Edit(p, n) => { let (with, t, w) = (self.set.own.opener.clone(), self.to.clone(), self.waker.clone()); std::thread::spawn(move || { if t.send(Msg::Opened(crate::editor::open(&with, &p, n).map(|()| false))).is_ok() { w.wake(); } }); }
            Cmd::Follow(u) => { self.follow_link(&u, self.in_leaf, w); }
            Cmd::CopyPicture(p) => {
                let (g, t, w) = (self.ground(&p), self.to.clone(), self.waker.clone());
                std::thread::spawn(move || { t.send(Msg::Clip(pics::png(&p, g).map(|b| vec![("image/png".into(), b)]))).ok(); w.wake(); });
            }
            Cmd::SavePicture(p) => {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let end = p.extension().map_or("png".into(), |e| e.to_string_lossy().to_lowercase());
                let name = if crate::figs::is_one(&p) { tr("图.png").into() } else if pics::is_ours(&p) { tr!("图片.{}", end) } else { name };
                let g = self.ground(&p);
                self.keep_as(What::Picture(p, g), name, tr("已保存到"));
            }
            Cmd::Say(s) => if let Some(id) = self.desk.now.clone() { self.desk.say(&id, Note { text: s.into(), files: vec![] }); self.flow.follow(true); },
            Cmd::Files => self.pick(Pick::Files, w),
            Cmd::Set(a) => self.sets_act(a, w),
            Cmd::Guide(a) => self.guide_act(a, w),
            Cmd::Export => { self.command("/export"); }
            Cmd::Switch(b) => if self.git.repo().is_none_or(|r| r.branch != b) { self.go_from(Op::Switch(b)); },
            Cmd::NewBranch(b) => self.go_from(Op::Branch(b)),
            Cmd::Do(d) => self.act(d, w),
            Cmd::Changes => if let Some(r) = self.git.repo().cloned() {
                let from = self.from_git();
                self.visit(Go::Changes(Arc::new(r)), Step::New(from));
            },
            Cmd::Copy => { self.queue.push(In::Key(Key::Command('c'), Mods { ctrl: true, ..Mods::default() })); }
            Cmd::All(false) if matches!(self.dialog, Some(Dialog::Raw)) => self.raw.page.all(),
            Cmd::All(false) if self.in_leaf => if let Some((_, v)) = reads(&self.panel.leaf, self.panel.tab) { self.panel.flow.all(v); },
            Cmd::All(false) => if let Some(id) = &self.desk.now && let Some(s) = self.desk.get(id) { self.flow.all(&s.turns); },
            Cmd::All(true) => { self.queue.push(In::Key(Key::Command('a'), Mods { ctrl: true, ..Mods::default() })); }
            Cmd::Paste => self.paste(w),
            Cmd::Show(d) => self.outside(d.into()),
            Cmd::Link(u) => { if crate::paths::open(&self.set.own.opener, std::ffi::OsStr::new(&u)).is_err() { self.tell(tr("未找到可打开链接的程序")); } }
            Cmd::NewIn(d) => self.go_home(Some(d)),
            Cmd::Project(d) => { if keep::toggle(&mut self.keep.projects, &d) { self.keep.open.push(d); } self.save(); }
        }
    }
    /// What's drawn here is made for its own ground, and nothing can be read of it on another.
    fn ground(&self, p: &std::path::Path) -> Option<[u8; 4]> { crate::figs::is_one(p).then(|| look::over(self.tone.view, self.tone.code)) }
    fn pick(&mut self, what: Pick, w: &mut Window) {
        let parent = w.name().map(|n| format!("wayland:{n}")).unwrap_or_default();
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { t.send(Msg::Chosen(what, portal::choose(what, &parent, ""))).ok(); w.wake(); });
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
    pub fn write(&mut self, s: &str, typed: bool) {
        self.recall = None;
        if let Some(e) = self.line() { let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect(); e.insert(&s); self.wrote(); return; }
        if let Some(a) = self.long() { if typed { a.typed(s); } else { a.insert(s); } return self.guide_wrote(); }
        if self.dialog.is_some() { return; }
        if self.in_words() { if typed { self.words.typed(s); } else { self.words.insert(s); } return; }
        self.over_side = false;
        if typed { self.area.typed(s); } else { self.area.insert(s); }
        self.wrote();
    }
    /// The single line that's written in, if it's one.
    fn line(&mut self) -> Option<&mut TextEdit> { if self.menu.as_ref().is_some_and(|m| m.find.is_some()) { self.menu.as_mut().unwrap().find.as_mut() } else if self.picker.is_some() { self.picker.as_mut().map(|p| &mut p.find) } else if matches!(self.dialog, Some(Dialog::Rename(_) | Dialog::BranchAt(..) | Dialog::Stash(..))) { Some(&mut self.name) } else if self.is_hunting() { Some(&mut self.hunt.find) } else if self.in_guide() { self.guide_line() } else if self.in_sets() { self.sets_line() } else if self.dialog.is_none() && self.focus == Focus::Find && self.page == Page::All { Some(&mut self.find) } else if self.in_web() { self.web.line() } else { None } }
    fn has_field(&self) -> bool { self.page == Page::Talk && matches!(self.shows(), Shows::Home | Shows::Talk) && self.dialog.is_none() && self.picker.is_none() }
    /// Text has changed. A command that's begun is completed from a menu.
    fn wrote(&mut self) {
        self.escape = None;
        if self.menu.as_ref().is_some_and(|m| m.find.is_some()) { self.repop = true; return self.filter_menu(); }
        if self.in_guide() { if let Some(g) = &mut self.guide { g.wrote(); } return; }
        if self.in_sets() { return self.sets_wrote(); }
        if self.is_hunting() { return self.hunt_wrote(); }
        if let Some(p) = &mut self.picker { return p.filter(); }
        if self.focus == Focus::Find && self.page == Page::All { self.pages.to(0.0); self.at_row = None; self.hunt_wrote(); }
        if self.in_web() { return; }
        let t = &self.area.edit.text;
        let begun = t.starts_with('/') && !t[1..].contains(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_'))) && self.has_field() && self.desk.current().is_none_or(|s| s.agent.is_none());
        let of = self.written();
        let rows = if begun { of.and_then(|id| self.desk.get(&id)).map(|s| if self.edit.is_some() { vec![] } else { menu::slash(&s.commands, t, self.is_home()) }).unwrap_or_default() } else { vec![] };
        self.hot.clear();
        // The list that's there already has other rows from now on, and is as high as they are.
        if let Some(m) = self.menu.as_mut().filter(|m| m.from == menu::From::Words && !rows.is_empty()) { (m.rows, m.size) = (rows, None); return m.turn(true); }
        if self.menu.as_ref().is_some_and(|m| m.from == menu::From::Words) || !rows.is_empty() { self.menu = None; }
        if !rows.is_empty() && let Some(r) = self.rect("box") {
            let all = self.written().and_then(|id| self.desk.get(&id)).map(|s| menu::slash(&s.commands, "/", self.is_home())).unwrap_or_default();
            self.pop(menu::From::Words, r, if self.is_home() { Side::Below } else { Side::Above }, rows);
            if let Some(m) = &mut self.menu { (m.least, m.also) = (300.0, all); m.turn(true); }
        }
    }
    fn has_slash(&self) -> bool { self.menu.as_ref().is_some_and(|m| m.from == menu::From::Words) }
    /// The list of commands at the field, laid out for a window so large: it ends where the field begins, or begins below that where nothing has been said yet and there's room.
    fn slash(&mut self, p: &mut Painter) -> Option<El> {
        let ([x, y, _, h], (w, all)) = (self.rect("box").filter(|_| self.has_slash())?, self.size);
        let m = self.menu.as_mut()?;
        let (up, down) = (y - APART - 8.0, all - y - h - APART - 8.0);
        let below = m.side == Side::Below && (down >= ENOUGH || down >= up);
        let most = if below { down } else { up }.clamp(80.0, 508.0);
        if m.most != most { (m.most, m.size, m.wanted) = (most, None, true); }
        if !m.is_measured() { m.measure(p, self.k, &self.look, all); }
        let (wide, high) = m.size?;
        let e = m.view(self.k, &self.look, &self.tone, &self.signs, high);
        Some(e.floats().shown(self.fade.shown()).pin(Some(x.min(w - wide - 8.0).max(8.0)), Some(if below { y + h + APART } else { y - APART - high }), None, None).size(wide, high))
    }
    fn filter_menu(&mut self) {
        self.renew_menu();
        let Some(m) = &mut self.menu else { return };
        m.turn(m.find.as_ref().is_some_and(|f| !f.text.is_empty()));
    }
    /// The models, when that's what the menu holds, as they are by now. It stays where and as large as it is. The same goes for branches.
    /// Opens the menu that's beside the last line of the first.
    fn sub_menu(&mut self, keys: bool, w: &mut Window) { self.strays = None; if let Some(m) = &mut self.menu { m.open(keys, self.look.h32 * 9.5); } w.redraw_briefly(); w.redraw_popups(); }
    /// Opens or closes it as the pointer goes. On its way there that may cross other lines, so it closes only after a moment.
    fn stray(&mut self, w: &mut Window) {
        let Some(m) = &self.menu else { self.strays = None; return };
        let on = m.foot_at().is_some_and(|i| self.hot == m.key(i));
        if m.sub.is_none() { self.strays = None; if on { self.sub_menu(false, w); } return; }
        if on || !self.hot.starts_with("entry-") { self.strays = None; return; }
        let end = *self.strays.get_or_insert_with(|| Instant::now() + STRAY);
        let left = end.saturating_duration_since(Instant::now());
        if left.is_zero() { self.strays = None; if let Some(m) = &mut self.menu { m.sub = None; } w.redraw_popups(); } else { w.wake_after(left); }
    }
    fn renew_menu(&mut self) {
        if let Some(v) = self.menu.as_ref().and_then(|m| self.sets_menu(m)) { if let Some(m) = &mut self.menu { self.repop |= m.renew(v, None); } return; }
        if let Some(v) = self.menu.as_ref().and_then(|m| match &m.from { menu::From::Button(k) => self.more_of(k, m.find.as_ref().map_or("", |f| &f.text)), _ => None }) { if v.is_empty() { self.menu = None; } else if let Some(m) = &mut self.menu { self.repop |= m.renew(v, None); } return; }
        if let Some(m) = self.menu.as_mut().filter(|m| m.from == menu::From::Button("branch".into())) {
            let waits = m.rows.len() == 1 && self.git.found.is_some() && m.find.as_ref().is_none_or(|f| f.text.is_empty());
            let new = m.renew(menu::branches(&self.git, m.find.as_ref().map_or("", |f| &f.text)), None);
            // It was as large as there was to see while that was read.
            if new && waits { m.forget(); m.wanted = true; }
            self.repop |= new;
            return;
        }
        let Some(s) = self.written().and_then(|id| self.desk.get(&id)) else { return };
        let Some(m) = self.menu.as_mut().filter(|m| m.from == menu::From::Button("model".into())) else { return };
        self.repop |= m.renew(menu::models(&s.model, m.find.as_ref().map_or("", |f| &f.text)), menu::efforts(&s.effort));
    }

    // ---------- Keys ----------

    fn key(&mut self, k: Key, m: Mods, p: &mut Painter, w: &mut Window) {
        self.hint.enough();
        if let Some(n) = &mut self.menu {
            // Only one line is lit: where the pointer rests isn't it any more.
            if matches!(k, Key::Up | Key::Down | Key::Left | Key::Right) && !self.hot.is_empty() { self.hot.clear(); w.redraw_popups(); }
            match (&k, m.ctrl) {
                (Key::Escape | Key::Left, _) if n.sub.as_ref().is_some_and(|s| k == Key::Escape || s.at_row.is_some()) => { n.shut(); w.redraw_popups(); return; }
                (Key::Escape, _) => { self.menu = None; return; }
                _ if n.text.is_some() && let Some(s) = n.reads(&k) => { if !s.is_empty() { w.copy_text(&s); } w.redraw_popups(); return w.redraw(); }
                (Key::Up | Key::Down, _) if n.sub.as_ref().is_some_and(|s| s.at_row.is_some()) => { n.sub.as_mut().unwrap().step(if k == Key::Down { 1 } else { -1 }); w.redraw_popups(); return; }
                (Key::Home | Key::End, _) if n.sub.as_ref().is_some_and(|s| s.at_row.is_some()) => { n.sub.as_mut().unwrap().end(k == Key::End); w.redraw_popups(); return; }
                (Key::Enter | Key::Tab, false) if let Some(i) = n.sub.as_ref().and_then(|s| s.at_row) => return self.act(Do::Under(i), w),
                (Key::Right, _) if n.foot.is_some() && (n.at_row == n.foot_at() || n.find.as_ref().is_none_or(|f| f.text.is_empty())) => return self.sub_menu(true, w),
                (Key::Up | Key::Down, _) => { n.sub = None; n.step(if k == Key::Down { 1 } else { -1 }); w.redraw_popups(); return; }
                (Key::Tab, false) if n.from == menu::From::Words && n.at_row.is_some() => { if let Some(Cmd::Own(c)) = n.cmd(n.at_row.unwrap()) { self.area.set(&format!("/{c} ")); self.menu = None; return; } return self.enter(w); }
                (Key::Enter | Key::Tab, false) if n.at_row.is_some() && !m.shift => return self.enter(w),
                _ if n.find.is_some() => {
                    n.sub = None;
                    match n.find.as_mut().unwrap().press(&k, m) { Did::Copy(s) => w.copy_text(&s), Did::Cut(s) => { w.copy_text(&s); self.filter_menu(); } Did::Typed => self.filter_menu(), Did::Paste => self.paste(w), _ => {} }
                    return w.redraw_popups();
                }
                _ => if n.from != menu::From::Words { self.menu = None; if !matches!(k, Key::Command(_)) { return; } }
            }
        }
        if self.dialog.is_none() && let Some(n) = &mut self.picker {
            match (&k, m.ctrl) {
                (Key::Escape, _) => { self.picker = None; return; }
                (Key::Up, _) | (Key::Command('k' | 'r'), _) => return n.step(-1),
                (Key::Down, _) | (Key::Command('j'), _) => return n.step(1),
                (Key::PageUp, _) => return n.step(-8),
                (Key::PageDown, _) => return n.step(8),
                (Key::Enter, _) => return self.chosen(),
                _ => match n.find.press(&k, m) { Did::Copy(s) => w.copy_text(&s), Did::Cut(s) => { w.copy_text(&s); n.filter(); } Did::Typed => n.filter(), Did::Paste => self.paste(w), _ => {} }
            }
            return;
        }
        if self.in_guide() { return self.guide_key(k, m, p, w); }
        if self.in_sets() { return self.sets_key(k, m, p, w); }
        if self.is_hunting() { return self.hunt_key(k, m, w); }
        if let Some(Dialog::Raw) = self.dialog { return self.raw_key(k, m, w); }
        if let Some(d) = &self.dialog {
            match k { Key::Escape => { self.dialog = None; return; }
                // That has to be meant.
                Key::Enter if matches!(d, Dialog::Git { then: Op::Push(g), .. } if g.astray) => return,
                Key::Enter if !matches!(d, Dialog::Rename(_) | Dialog::BranchAt(..) | Dialog::Stash(..)) || self.name.preedit.is_empty() => return self.yes(w), _ => {} }
        } else {
            if k == Key::Escape && self.panel.drop { self.panel.drop = false; return; }
            if self.in_git() && self.git_key(&k, m, w) || self.in_tree() && self.tree_key(&k, m, w) || self.in_shelf() && self.shelf_key(&k, m, w) { return; }
            match (&k, m.ctrl) {
                (Key::Command(','), _) => return self.act(Do::Set(crate::settings::Press::Begin(crate::settings::Topic::Common)), w),
                (Key::Command('n'), _) => return self.act(Do::New(None), w),
                (Key::Command('k'), _) => return self.act(Do::Hunt, w),
                (Key::Command('b'), _) if m.shift => return self.act(Do::Panel, w),
                (Key::Command('b'), _) => return self.act(Do::Side, w),
                (Key::Command('w'), _) | (Key::Escape, _) if self.in_words() => { if k == Key::Escape { self.focus = Focus::Say; } else { self.words.press(p, &Key::Backspace, Mods { ctrl: true, ..Mods::default() }); } return; }
                (Key::Command('w'), _) if self.has_field() && !self.area.edit.text.is_empty() => return self.edits(p, Key::Backspace, Mods { ctrl: true, ..Mods::default() }, w),
                (Key::Command('q'), _) => return self.close(w),
                (Key::Command('w'), _) => { if let Some(d) = self.one_to_shut() { self.act(d, w); } return; }
                (Key::Left | Key::Right, false) if m.alt && !m.shift && (self.is_reading() || k == Key::Right && self.goes_forth()) => return self.act(if k == Key::Left { Do::Back } else { Do::Forth }, w),
                (Key::Up | Key::Down, false) if m.alt && !m.shift => return self.beside(if k == Key::Up { -1 } else { 1 }, w),
                _ if self.page != Page::Talk && self.page_key(&k, m, w) => return,
                (Key::Command('r'), _) if self.has_field() && !self.in_words() => return self.look_back(),
                (Key::End, true) if self.page == Page::Talk && !self.in_words() => return self.flow.follow(true),
                (Key::Home, true) if self.page == Page::Talk && !self.in_words() => return self.flow.top(),
                (Key::PageUp | Key::PageDown, _) => { let by = if k == Key::PageUp { -1.0 } else { 1.0 }; if self.page == Page::Talk { self.flow.page(by); } else { crate::flow::roll(&mut self.pages, by); } return; }
                (Key::Escape, _) => return self.escape(),
                (Key::Delete, _) if !self.picked.is_empty() => return self.delete_all(),
                _ => {}
            }
            if matches!(k, Key::Command('c')) && self.panel.flow.has_selection() && self.area.edit.range().is_empty() { return self.copy_leaf(p, w); }
            if self.page == Page::Talk && self.flow.has_selection() && matches!(k, Key::Command('c')) && self.area.edit.range().is_empty() { return self.copy(p, w); }
        }
        if self.in_words() {
            match (&k, m.ctrl) {
                (Key::Enter, true) => return self.commit_now(),
                (Key::Tab, _) => { self.focus = Focus::Say; return; }
                _ => {}
            }
            let k = match k { Key::Enter | Key::Command('j') => Key::Text("\n".into()), k => k };
            match self.words.press(p, &k, m) { Did::Copy(s) | Did::Cut(s) => w.copy_text(&s), Did::Paste => self.paste(w), _ => {} }
            return;
        }
        if let Some(e) = self.line() {
            match e.press(&k, m) { Did::Copy(s) | Did::Cut(s) => w.copy_text(&s), Did::Paste => return self.paste(w), _ => {} }
            return self.wrote();
        }
        // All there is to do on these pages is to go on with the guide.
        if k == Key::Enter && self.dialog.is_none() && self.page != Page::All && (self.is_guided() || self.desk.missing) { return self.guide_act(crate::guide::Press::Open, w); }
        if !self.has_field() { return; }
        self.focus = Focus::Say;
        if k == Key::Enter && !m.shift && !m.alt { return if m.ctrl { self.hurry() } else { self.send() }; }
        // The keys that mi has for the same.
        let k = match k {
            Key::Enter | Key::Command('j') => Key::Text("\n".into()),
            Key::Command('h') => Key::Backspace,
            Key::Command('e') => return self.edits(p, Key::End, Mods { ctrl: true, ..Mods::default() }, w),
            Key::Backspace if m.alt => return self.edits(p, Key::Backspace, Mods { ctrl: true, ..Mods::default() }, w),
            Key::Command('s') => return self.lay_aside(),
            Key::Command('c') if self.area.edit.range().is_empty() && !self.area.edit.text.is_empty() => return self.clear(),
            k => k,
        };
        self.edits(p, k, m, w);
    }
    /// Has the command that's running stopped, and says at once what waits and what's in the field. Otherwise it's like sending.
    fn hurry(&mut self) {
        let n = Note { text: self.area.edit.text.clone(), files: self.files.clone() };
        let Some(id) = self.desk.now.clone().filter(|_| self.edit.is_none() && !self.reads_files()) else { return self.send() };
        // A command is only done, and nothing is stopped for that.
        if n.files.is_empty() && self.desk.current().is_some_and(|s| s.agent.is_none()) && (self.is_order(&n.text) || self.desk.current().unwrap().is_command(&n)) { self.menu = None; return self.send(); }
        if !self.desk.hurry(&id, n.clone()) { return self.send(); }
        if n.is_empty() { return; }
        self.remember(&n.text);
        self.area.set("");
        self.files.clear();
        self.wrote();
        self.flow.follow(false);
    }
    /// Empties the field. The up key brings back what was in it, until something is sent.
    fn clear(&mut self) {
        self.cleared.insert(0, self.area.edit.text.clone());
        self.cleared.truncate(3);
        self.area.set("");
        self.wrote();
        self.recall = None;
        self.tell(tr("已清空，按 ↑ 恢复"));
    }
    /// Puts what's in the field aside, or gets it back.
    fn lay_aside(&mut self) {
        let n = Note { text: self.area.edit.text.clone(), files: self.files.clone() };
        if n.is_empty() { let Some(n) = self.aside.take() else { return self.tell(tr("无暂存内容")) }; self.area.set(&n.text); self.files = n.files; }
        else if self.aside.is_some() { return self.tell(tr("已有暂存内容，清空输入框后按 Ctrl+S 取回")); }
        else { self.aside = Some(n); self.area.set(""); self.files.clear(); self.tell(tr("已暂存，再按 Ctrl+S 取回")); }
        self.wrote();
    }
    fn edits(&mut self, p: &mut Painter, k: Key, m: Mods, w: &mut Window) {
        if let Key::Text(t) = &k { return self.write(t, true); }
        // From an empty field one gets to what's listed at the right, and back to the session that it belongs to.
        if self.focus == Focus::Say && !m.shift && !m.ctrl && !m.alt && self.area.edit.text.is_empty() && self.recall.is_none() {
            if k == Key::Down && (self.tree_in() || self.shelf_in()) { return; }
            if k == Key::Left && self.desk.current().is_some_and(|s| s.agent.is_some()) { return self.act(Do::Into(String::new()), w); }
        }
        match self.area.press(p, &k, m) { Did::Copy(s) | Did::Cut(s) => { w.copy_text(&s); self.wrote(); } Did::Paste => self.paste(w), Did::Typed => { self.recall = None; self.wrote(); } Did::No if matches!(k, Key::Up | Key::Down) && !m.shift && self.area.edit.range().is_empty() => { self.bring(k == Key::Up); } _ => {} }
    }
    /// Does what's chosen in the menu, which closes. That may open another one.
    fn enter(&mut self, w: &mut Window) {
        let Some((id, i)) = self.menu.as_ref().and_then(|m| Some((m.id, m.at_row?))) else { return };
        if self.menu.as_ref().is_some_and(|m| m.foot_at() == Some(i)) { return self.sub_menu(true, w); }
        self.act(Do::Entry(i), w);
        if self.menu.as_ref().is_some_and(|m| m.id == id) { self.menu = None; }
    }
    fn escape(&mut self) {
        if self.panel.over { if self.is_reading() { self.asks += 1; self.panel.shut(); } else { self.panel.over = false; } return; }
        if !self.picked.is_empty() { return self.picked.clear(); }
        if self.over_side { self.over_side = false; return; }
        if self.peek { (self.peek, self.peek_off) = (false, true); return; }
        if self.page != Page::Talk { self.page = Page::Talk; self.focus = Focus::Say; return; }
        if self.flow.clear() { return; }
        if self.edit.is_some() { return self.unedit(); }
        // What's open at the right goes first, wherever it was opened from. Only then it's about the answer.
        if self.is_reading() { self.asks += 1; return self.panel.shut(); }
        let Some(id) = self.desk.current().filter(|s| s.busy.is_some()).map(|s| s.id.clone()) else { return };
        if self.escape.is_some_and(|e| e.elapsed().as_secs_f32() * 1000.0 < self.set.nums.escape) { self.escape = None; self.toast = None; self.desk.stop(&id); } else { self.escape = Some(Instant::now()); self.tell(tr("再按一次 Esc 中断")); }
    }
    /// What Ctrl+W closes: the tab or the file that's at the right, wherever the keys go, and never the window.
    fn one_to_shut(&self) -> Option<Do> {
        if self.page != Page::Talk || !self.has_out() { return None; }
        match self.panel.tab { Tab::Web => Some(self.web.on).filter(|on| *on != 0).map(|on| Do::Web(crate::webview::Act::Close(on))), Tab::File => self.panel.on.map(Do::Shed), _ => None }
    }
    fn close(&mut self, w: &mut Window) { if let Some(d) = self.holds_up() { self.menu = None; self.dialog = Some(d); } else { w.close(); } }
    /// What has to be asked before this ends: something is at work that would end with it.
    fn holds_up(&self) -> Option<Dialog> { let n = if self.desk.down.is_none() { self.desk.busy() } else { 0 }; (n > 0 || self.git.mends).then_some(Dialog::Quit(n)) }
    /// What's in the context is known as long as it's looked at.
    fn look_ctx(&mut self) {
        let raw = matches!(self.dialog, Some(Dialog::Raw));
        // Its text may be long, and goes with it.
        if !raw && !self.raw.page.is_empty() { self.raw = Raw::default(); }
        if raw { return; }
        if !self.has_out() || self.panel.tab != Tab::Context { (self.ctx, self.ctx_key) = (None, None); return; }
        let Some(s) = self.desk.current().filter(|s| s.stage == Stage::Open) else { return };
        let key = (s.id.clone(), s.usage.used, s.turns.len(), s.busy.is_some());
        if self.ctx_key.as_ref() == Some(&key) { return; }
        self.ctx_key = Some(key.clone());
        if !self.desk.context(&key.0) { self.ctx = self.take_apart(&key.0, None).filter(|c| !c.bits.is_empty()); }
    }
    fn take_apart(&self, id: &str, told: Option<&serde_json::Value>) -> Option<Context> { let s = self.desk.get(id)?; Some(Context::of(id, told, &s.turns, s.usage.used, std::path::Path::new(&s.dir), if told.is_none() { ctx::log(id) } else { None })) }
    /// The text at the right.
    fn draw_leaf(&mut self, p: &mut Painter) -> Option<Duration> {
        let r = self.rect("leaf")?;
        let (dir, v) = reads(&self.panel.leaf, self.panel.tab)?;
        let clear = self.dialog.is_none() && self.menu.is_none();
        let mut q = View { plain: true, p, k: self.k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir, busy: false, waits: false, pointer: self.mouse.filter(|_| clear), floor: f32::MAX };
        let d = self.panel.flow.draw(&mut q, v);
        self.pics.paths.look();
        if std::mem::take(&mut self.panel.flow.lost) { self.tell(tr("标题不存在")); return Some(Duration::ZERO); }
        d
    }
    fn copy_leaf(&mut self, p: &mut Painter, w: &mut Window) {
        let Some(r) = self.rect("leaf") else { return };
        let Some((dir, v)) = reads(&self.panel.leaf, self.panel.tab) else { return };
        let mut q = View { plain: true, p, k: self.k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir, busy: false, waits: false, pointer: None, floor: f32::MAX };
        let t = self.panel.flow.copy(&mut q, v);
        if !t.is_empty() { w.copy_text(&t); }
    }
    fn copy(&mut self, p: &mut Painter, w: &mut Window) {
        let Some(s) = self.desk.now.as_ref().and_then(|n| self.desk.sessions.iter().find(|s| s.id == *n)) else { return };
        let r = self.base.find(&|e| e.key == "talk").map_or([0.0; 4], |e| e.rect);
        let mut v = View { plain: s.agent.is_some(), p, k: self.k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir: std::path::Path::new(&s.dir), busy: s.busy.is_some(), waits: s.retry.is_some(), pointer: None, floor: f32::MAX };
        let t = self.flow.copy(&mut v, &s.turns);
        if !t.is_empty() { w.copy_text(&t); }
    }

    /// What was pressed in the text at the right.
    fn pressed_leaf(&mut self, a: Act, w: &mut Window) {
        match a {
            Act::Copy(s) => { w.copy_text(&s); self.tell(tr!("已复制 {} 个字符", s.chars().count())); }
            Act::Show(p) => self.dialog = Some(Dialog::Picture(p)),
            Act::File(p) => self.visit(Go::File { path: p, spot: None, of: None }, Step::New(None)),
            Act::Line(p, n) => self.visit(Go::File { path: p, spot: Some(crate::paths::Spot::Line(n)), of: None }, Step::New(None)),
            Act::Place(p) => if let Some(d) = p.parent() { self.outside(d.into()); },
            Act::Turn(id) => { self.figs.turn(id); let open = self.figs.is_open(id); self.panel.flow.opened_leaf(Act::Turn(id), open); self.panel.flow.again(); }
            Act::Fetch(u) => { self.pics.fetch(&u); self.panel.flow.stay(); self.panel.flow.renew(); }
            Act::Link(u) => self.follow_link(&u, true, w),
            Act::Jump(p, u) => self.panel.flow.jump_leaf(p, &u),
            Act::Asked => (),
            _ => {}
        }
    }
    /// Has a browser or a mail program open what's for them. A file is shown at the right if there's something of it to be seen there. Anything else could run something here. It leads on from the folder of the file at the right, if it's in there, or from the one the session is in.
    fn follow_link(&mut self, u: &str, inside: bool, w: &mut Window) {
        if crate::flow::is_net(u) { if self.web.is_there() && self.has_panel() && !u.starts_with("mailto:") { return self.web_go(u, true); } return self.cmd(Cmd::Link(u.into()), w); }
        // Only what's read at the right has titles to go to.
        if let Some(t) = u.strip_prefix('#') {
            let Some(l) = self.panel.leaf.as_ref().filter(|_| inside) else { return self.tell(tr("标题不存在")) };
            let at = (l.go.clone(), Some(self.panel.flow.scroll.at));
            self.panel.was.push(at);
            self.panel.next.clear();
            if let Some((_, Some(s))) = crate::paths::aims(&format!("x#{t}"), std::path::Path::new("/")).into_iter().next() { self.panel.flow.aim(s); }
            return;
        }
        if let Some(s) = crate::paths::scheme(u) { return self.tell(tr!("不支持打开 {}: 链接，可右键复制", s)); }
        let dir = self.panel.leaf.as_ref().filter(|_| inside).and_then(|l| l.file.as_ref()?.parent()).map_or_else(|| PathBuf::from(self.place()), Into::into);
        self.visit(Go::Link { to: u.into(), dir }, Step::New((!inside).then_some(Tab::File)));
    }
    /// What a session is called.
    fn called(&self, id: &str) -> String { self.desk.get(id).map_or(String::new(), |s| crate::view::named(&s.title)) }
    /// Something is read at the right.
    fn is_reading(&self) -> bool { self.panel.tab == Tab::File && self.panel.on.is_some() && self.has_out() }
    /// From the list one can go back to what one left for it.
    fn goes_forth(&self) -> bool { self.panel.tab == Tab::File && self.panel.on.is_none() && !self.panel.next.is_empty() && self.has_out() }
    /// Has something got for the right. Until it's there, what was there stays.
    pub fn visit(&mut self, go: Go, step: Step) {
        self.panel_follows();
        // A web page is best seen as one.
        if let Go::File { path, .. } = &go && !matches!(step, Step::Again | Step::Back | Step::Forth) && self.web.is_there() && self.has_panel() && crate::webview::is_page(path) && path.is_file() { let p = path.clone(); return self.web_file(&p); }
        self.asks += 1;
        self.panel.closed.clear();
        // One goes on writing where one was. Escape closes it all the same.
        if matches!(step, Step::New(Some(Tab::File)) | Step::Peek(Some(Tab::File))) { self.focus = Focus::Say; }
        if let Go::Output(j) = &go {
            let Some((o, n)) = self.desk.root().and_then(|s| Some((s.outs.get(j)?, s.tasks.iter().find(|t| t.id == *j)?))) else {
                if step == Step::Again { return self.lacks(zh!("命令输出不存在")); }
                self.tell(tr("命令输出不存在"));
                if self.panel.late { self.again(); }
                return;
            };
            let text = format!("{}{}", if o.cut { tr("> 输出过长，仅显示末尾部分。\n\n") } else { "" }, leaf::fenced(&panel::told(&o.text), "", false));
            let l = Leaf { name: if n.title.is_empty() { n.command.clone() } else { n.title.clone() }, many: 0, about: tr("后台命令的输出").into(), lines: None, file: None, holds: leaf::page(text), go };
            return self.panel.look(l, step);
        }
        // Another program only comes up if that was asked for.
        let with = matches!(step, Step::New(_) | Step::Peek(_)).then(|| self.set.own.opener.clone());
        let (n, t, w) = (self.asks, self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { if t.send(Msg::Came(n, step, leaf::get(go, with.as_deref()))).is_ok() { w.wake(); } });
    }
    /// Shows how a file has changed, wherever it's asked for. Only what nothing can be seen of that way is shown as it is.
    fn show_file(&mut self, made: Arc<Made>, n: usize, whence: Whence) {
        if let Some(go) = shown_as(made, n, whence) { self.visit(go, Step::New(Some(Tab::File))); }
    }
    /// What's in the tab that's on isn't there any more, which is said in its place.
    fn lacks(&mut self, why: &'static str) {
        let Some(o) = self.panel.now() else { return };
        let l = Leaf { go: o.go.clone(), name: o.name.clone(), many: o.many, about: String::new(), lines: None, file: None, holds: Holds::None(why) };
        self.panel.look(l, Step::Again);
    }
    /// What a turn has made, as its card tells of it: without what was only cleared away.
    fn without_passing(&self, id: &str, turn: u32, made: Arc<Made>) -> Arc<Made> {
        let v = self.desk.get(id).map_or(vec![], |s| crate::turns::passing(s.turns.iter().take_while(|t| t.key != turn).filter_map(|t| t.made.as_ref()), &made));
        if v.is_empty() || v.len() == made.items.len() { return made; }
        let mut m = Made::clone(&made);
        for i in v.into_iter().rev() { m.items.remove(i); if i < m.each.len() { m.each.remove(i); } }
        m.into()
    }
    /// What the list at the right is about: the session, and how often there was something new in it.
    fn look_past(&mut self) {
        if !self.has_out() || self.panel.tab != Tab::File { return; }
        let Some(s) = self.desk.root() else { return };
        let key = (s.id.clone(), self.made);
        if self.panel.past.as_ref().is_some_and(|p| p.0.0 != key.0) { self.panel.past = None; self.panel.next.clear(); }
        if self.panel.past.as_ref().is_some_and(|p| p.0 == key) || self.listing.as_ref() == Some(&key) || !self.saves { return; }
        self.listing = Some(key.clone());
        let (goes, dir, whence) = (s.busy.is_some(), PathBuf::from(&s.dir), Whence { session: s.id.clone(), name: self.called(&s.id), ..Whence::default() });
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { let (v, lost) = leaf::past(whence, goes, &dir); if t.send(Msg::Past(key, v, lost)).is_ok() { w.wake(); } });
    }
    /// Nothing is selected any more but what's on the browser page.
    pub fn web_leave(&mut self) { self.flow.clear(); self.panel.flow.clear(); }
    /// Has the user choose files that the browser page wants.
    pub fn web_files(&self, v: serde_json::Value) {
        let Some(give) = self.web.files(v) else { return };
        let (t, w, over) = (self.to.clone(), self.waker.clone(), self.handle.clone());
        std::thread::spawn(move || match crate::portal::choose(Pick::Files, &over, "") { Ok(p) => give(p), Err(e) => if t.send(Msg::Chosen(Pick::Files, Err(e))).is_ok() { w.wake(); } });
    }
    /// What was pressed in the conversation.
    fn pressed(&mut self, turn: u32, a: Act, w: &mut Window) {
        let Some(id) = self.desk.now.clone() else { return };
        let n = self.desk.get(&id).map_or(0, |s| s.turns.len());
        let set = self.set.clone();
        let Some(s) = self.desk.get_mut(&id) else { return };
        let Some(i) = s.turns.iter().position(|t| t.key == turn) else { return };
        let live = s.busy.is_some() && i + 1 == n;
        let title = s.title.clone();
        let t = &mut s.turns[i];
        let made = if matches!(a, Act::File(_) | Act::Line(..) | Act::Diff(_)) { t.made.clone().map(|m| (Arc::new(m), Whence { session: id.clone(), name: crate::view::named(&title), turn: t.id, begun: t.work().2 })) } else { None };
        let copied = match a {
            Act::Asked => { self.flow.to_asked(); None }
            Act::Group(p) => { let now = crate::page::is_open(t, p as usize, live, &set); if let Some(Part::Steps { open, .. }) = t.parts.get_mut(p as usize) { *open = Some(!now); } t.touch(); self.flow.opened(turn, Act::Group(p), !now); None }
            Act::Step(p, j) => { let mut opens = false; if let Some(Part::Steps { v, .. }) = t.parts.get_mut(p as usize) && let Some(s) = v.get_mut(j as usize) { s.open ^= true; if s.open { opens = true; } let open = crate::page::is_wide(s, &set); self.flow.opened(turn, Act::Step(p, j), open); }
                // Those among which one was opened aren't folded up by themselves any more.
                if opens && let Some(Part::Steps { open, .. }) = t.parts.get_mut(p as usize) && open.is_none() { *open = Some(true); }
                t.touch(); None }
            Act::Note(p, sub) => { t.widen(p, sub); self.flow.opened(turn, Act::Note(p, sub), t.is_wide(p, sub)); None }
            Act::Copy(s) => Some(s.to_string()),
            Act::CopyAsk => if let From::User { text, .. } = &t.from { Some(text.clone()) } else { None },
            Act::CopyTurn => Some(t.said()),
            Act::Undo | Act::Redo | Act::Edit => { self.anew(turn, a); None }
            Act::Again if self.desk.down.is_some() => { self.revive(); None }
            Act::Again => { self.desk.again(&id, turn); self.flow.follow(false); None }
            Act::Model => { self.models(); None }
            Act::Show(p) => { self.dialog = Some(Dialog::Picture(p)); None }
            Act::Turn(id) => { self.figs.turn(id); self.flow.opened(turn, Act::Turn(id), self.figs.is_open(id)); self.flow.again(); None }
            Act::File(_) | Act::Line(..) => { let (p, spot) = match a { Act::File(p) => (p, None), Act::Line(p, n) => (p, Some(crate::paths::Spot::Line(n))), _ => return }; let of = made.and_then(|(m, w)| Some((m.item(&p)?, m, w))).map(|(n, m, w)| (m, n, w)); self.visit(Go::File { path: p, spot, of }, Step::New(Some(Tab::File))); None }
            Act::Diff(n) => { if let Some((made, whence)) = made { if let Some(n) = n { self.show_file(made, n as usize, whence); } else { let made = self.without_passing(&id, turn, made); self.visit(Go::Turn { made, one: None, whence }, Step::New(Some(Tab::File))); } } None }
            Act::Place(p) => { if let Some(d) = p.parent() { self.outside(d.into()); } None }
            Act::Fetch(u) => { self.pics.fetch(&u); self.flow.stay(); self.flow.renew(); None }
            Act::Link(u) => { self.follow_link(&u, false, w); None }
            Act::Jump(p, u) => { self.flow.jump(turn, p, &u); None }
        };
        if let Some(t) = copied { w.copy_text(&t); self.tell(tr!("已复制 {} 个字符", t.chars().count())); }
    }

    /// There's something that the right could be about.
    pub fn has_panel(&self) -> bool { self.page == Page::Talk && self.desk.root().is_some_and(|s| !s.fresh) }
    /// There's room for it beside the conversation.
    pub fn fits(&self) -> bool { self.beside_side(true) - BESIDE.0 >= LEAST.1 }
    pub fn has_out(&self) -> bool { self.has_panel() && if self.fits() { self.keep.panel } else { self.panel.over } }
    pub fn bring_out(&mut self) { if !self.has_out() { if self.fits() { self.keep.panel = true; self.save(); } else { self.panel.over = true; } self.look_git(); } }
    /// Shows what a subagent does, or with no name what it was sent by.
    fn look_into(&mut self, job: &str) {
        let Some(root) = self.desk.root().map(|s| s.id.clone()) else { return };
        if !self.fits() { self.panel.over = false; }
        if job.is_empty() { return self.show(&root); }
        if self.desk.current().is_some_and(|s| s.agent.as_ref().is_some_and(|a| a.1 == job)) { return; }
        self.stow();
        self.since = Instant::now();
        if self.desk.look_into(&root, job).is_some() { self.flow = Flow::default(); }
        self.fetch();
    }
    /// Opens a file or a folder with the user's program for it. The disk it's on may take its time.
    fn outside(&self, p: PathBuf) {
        let (with, t, w) = (self.set.own.opener.clone(), self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { let r = if p.exists() { crate::paths::show(&with, &p) } else { Err(tr("文件不存在").into()) }; if t.send(Msg::Opened(r)).is_ok() { w.wake(); } });
    }
    /// Has what's in the folder written down as a turn begins, and has somebody look for what came of it once it's over.
    fn survey(&mut self) {
        if !self.saves { return; }
        let over: Vec<String> = self.watch.iter().filter(|(id, w)| self.desk.get(id).is_none_or(|s| s.goes() != Some(w.0))).map(|w| w.0.clone()).collect();
        for id in over {
            let Some((key, start)) = self.watch.remove(&id) else { continue };
            let Some(s) = self.desk.get_mut(&id) else { continue };
            let dir = PathBuf::from(&s.dir);
            let Some(t) = s.turns.iter_mut().find(|t| t.key == key) else { continue };
            t.made = Some(Made::default());
            let (turn, acts, (said, done, begun)) = (t.id, turns::acts(t), t.work());
            if begun <= 0.0 { continue; }
            let (t, w) = (self.to.clone(), self.waker.clone());
            std::thread::spawn(move || {
                let m = turns::came(Some((&start, acts)), &said, &done, &dir, begun, &turns::stores());
                if let Some(turn) = turn && m.trees.is_some() { turns::keep(&id, turn, begun, &m); }
                if t.send(Msg::Made(id, vec![(key, m)])).is_ok() { w.wake(); }
            });
        }
        let new: Vec<(String, u32, PathBuf)> = self.desk.sessions.iter().filter(|s| s.agent.is_none() && !self.watch.contains_key(&s.id)).filter_map(|s| Some((s.id.clone(), s.goes()?, PathBuf::from(&s.dir)))).collect();
        for (id, key, dir) in new {
            let start = turns::Start::default();
            let to = start.clone();
            std::thread::spawn(move || to.set(turns::shot(&dir, &turns::stores())));
            self.watch.insert(id, (key, start));
        }
        let Some(s) = self.desk.current_mut() else { return };
        let v = s.unlooked();
        if v.is_empty() { return; }
        let (id, dir) = (s.id.clone(), PathBuf::from(&s.dir));
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || {
            let mut kept = turns::kept(&id);
            let v: Vec<_> = v.into_iter().map(|(key, turn, said, done, begun)| (key, match turn.and_then(|n| kept.remove(&n)).filter(|k| (k.0 - begun).abs() < 2000.0) { Some(k) => k.1, None => turns::came(None, &said, &done, &dir, begun, &turns::stores()) })).filter(|m| !m.1.is_empty()).collect();
            if !v.is_empty() && t.send(Msg::Made(id, v)).is_ok() { w.wake(); }
        });
    }
    /// Whether the right is about the repository.
    pub fn has_git(&self) -> bool { self.has_out() && self.panel.tab == Tab::Git }
    /// One file after the other can be looked at from the page about the repository, and going back leads to that.
    fn after_git(&self) -> Step { if self.panel.tab == Tab::File && self.from_git().is_some() { Step::Peek(Some(Tab::Git)) } else { Step::New(Some(Tab::Git)) } }
    /// Where to go back to, if that's where this was opened. One file after the other can be looked at from there.
    fn from_git(&self) -> Option<Tab> { (self.has_git() || self.has_out() && self.panel.tab == Tab::File && self.panel.on.is_some() && self.panel.from() == Some(Tab::Git)).then_some(Tab::Git) }
    /// The edge between the changes and the history is being moved.
    pub fn splits(&self) -> bool { matches!(self.held, Some(Held::Split(_))) }
    /// Has the repository looked at, if that's to be seen.
    fn look_git(&mut self) {
        if !self.has_git() || !self.saves { return; }
        let d = self.place();
        self.words_for(&d);
        self.git.look(&d);
    }
    /// What a commit is to say is being written.
    fn in_words(&self) -> bool { self.focus == Focus::Words && self.panel.tab == Tab::Git && self.dialog.is_none() && self.picker.is_none() && self.has_out() && self.rect("words").is_some() }
    /// Goes to a branch, once it's clear that nobody is in the middle of something there.
    fn go_from(&mut self, op: Op) { if let Some(at) = self.site() { self.go_to(at, op); } }
    fn go_to(&mut self, at: Site, op: Op) {
        let Some(root) = at.seen.as_ref().map(|r| r.root.clone()) else { return };
        let n = self.busy_in(&root);
        if n > 0 { self.dialog = Some(Dialog::Switch(op, n, at)); } else { self.git_at(at, op); }
    }
    /// Puts everything aside. If sessions have begun to work there since it was asked about, that's asked first.
    fn put_aside(&mut self, n: usize, said: bool, at: Site) {
        let loses = self.loses(&at).filter(|_| !said);
        if loses.is_some() { self.dialog = Some(Dialog::Stash(n, loses, at)); } else { let t = self.name.text.trim().to_owned(); self.git_at(at, Op::Stash(t)); }
    }
    /// So many sessions are at work in there.
    pub fn busy_in(&self, root: &std::path::Path) -> usize { self.desk.sessions.iter().filter(|s| (s.busy.is_some() || s.jobs > 0) && s.agent.is_none() && std::path::Path::new(&s.dir).starts_with(root)).count() }
    /// What was asked about the repository that was looked at before isn't asked about another one.
    fn stay(&mut self) {
        if let Some(Dialog::Git { at, .. } | Dialog::Switch(.., at) | Dialog::BranchAt(_, at) | Dialog::Stash(.., at)) = &self.dialog && at.dir != std::path::Path::new(&self.place()) { self.dialog = None; self.tell(tr("目录已切换，未执行刚才的操作")); }
    }
    /// How wide a page is.
    fn page_wide(&self) -> f32 { self.size.0 - if !self.is_slim() && self.keep.side { self.wide() } else { 0.0 } }
    /// Goes on by so many on a page, from what was chosen there, and shows it.
    fn go_on(&mut self, by: isize) {
        let all = self.page == Page::All;
        let v = if all { self.order(true) } else { self.keep.projects.clone() };
        if v.is_empty() { self.at_row = None; return; }
        let now = self.at_row.as_ref().and_then(|r| v.iter().position(|i| i == r));
        let i = now.map_or(if by == isize::MAX { v.len() - 1 } else { 0 }, |i| (i as isize).saturating_add(by).clamp(0, v.len() as isize - 1) as usize);
        self.at_row = Some(v[i].clone());
        // Not under what's above it, and with a little of what comes next.
        let (y, h) = if all { self.row_at(i) } else { self.card_at(i, across(self.page_wide())) };
        let (at, view) = (self.pages.at, self.pages.view);
        if i == 0 { self.pages.to(0.0); } else if y < at + 8.0 { self.pages.to(y - 8.0); } else if y + h > at + view - 16.0 { self.pages.to(y + h - view + 16.0); }
    }
    /// What the keys do on a page. False if that's for others.
    fn page_key(&mut self, k: &Key, m: Mods, w: &mut Window) -> bool {
        let all = self.page == Page::All;
        let find = all && !self.find.text.is_empty();
        let n = if all { 1 } else { across(self.page_wide()) as isize };
        let screen = ((self.pages.view / if all { crate::view::ROW } else { self.card_at(0, 1).1 + 12.0 }) as isize - 1).max(1) * n;
        match k {
            Key::Up if !m.alt => self.go_on(-n),
            Key::Down if !m.alt => self.go_on(n),
            Key::Left if !all => self.go_on(-1),
            Key::Right if !all => self.go_on(1),
            Key::PageUp => self.go_on(-screen),
            Key::PageDown => self.go_on(screen),
            // While something is looked for, these are for its text.
            Key::Home if !find || m.ctrl => self.go_on(isize::MIN),
            Key::End if !find || m.ctrl => self.go_on(isize::MAX),
            Key::Tab if all => { self.filter = (self.filter + if m.shift { 3 } else { 1 }) % 4; self.at_row = None; self.pages.to(0.0); }
            Key::Enter => {
                // With something looked for, the first is as good as chosen.
                if self.at_row.is_none() && find && self.hunt_waits(self.order(true).first().cloned()) { return true; }
                let id = self.at_row.clone().or_else(|| find.then(|| self.order(true).into_iter().next()).flatten());
                if let Some(id) = id { self.act(if all { Do::Open(id) } else { Do::Project(id) }, w); }
            }
            Key::Delete if all && (!find || self.find.sel == (self.find.text.len(), self.find.text.len())) => if self.picked.is_empty() { if let Some(id) = self.at_row.clone() { self.to_delete(vec![id]); } } else { self.delete_all(); },
            _ => return false,
        }
        true
    }
    /// The session after this one in the sidebar, or before it.
    fn beside(&mut self, by: isize, w: &mut Window) {
        let v = self.order(false);
        if v.is_empty() { return; }
        let i = match self.desk.now.as_ref().and_then(|n| v.iter().position(|i| i == n)) { Some(i) => (i as isize + by).rem_euclid(v.len() as isize) as usize, None if by > 0 => 0, None => v.len() - 1 };
        self.act(Do::Open(v[i].clone()), w);
    }
    /// The folder that's worked in, or would be.
    pub fn place(&self) -> String { match self.desk.current().filter(|_| !self.is_home()) { Some(s) => s.dir.clone(), None => self.at_home().0 } }
    /// Files may be others now where this session works. If that's in the repository that's to be seen, it's looked at again in a moment, together with what's done until then.
    fn stirred(&mut self, id: &str) {
        if self.stale.is_some() || !self.has_git() { return; }
        let Some(dir) = self.desk.get(id).map(|s| std::path::Path::new(&s.dir)) else { return };
        let near = self.git.repo().map_or_else(|| dir == std::path::Path::new(&self.place()), |r| dir.starts_with(&r.root) || r.root.starts_with(dir));
        // Where looking takes long, it's done less often.
        if near { self.stale = Some(Instant::now() + SOON.max(self.git.took * 3).min(Duration::from_secs(5))); }
    }
    /// Has its branch read, if that's another folder than before or something may have changed there.
    pub fn heads(&mut self, anew: bool) {
        if !self.saves { return; }
        let d = self.place();
        let anew = anew || self.head_of != self.desk.now;
        if self.head.0 == d && !anew { return; }
        self.look_git();
        self.head_of.clone_from(&self.desk.now);
        if self.head.0 != d { self.head = (d.clone(), None); }
        self.read_head(d);
    }
    fn read_head(&mut self, d: String) {
        // One at a time: what it says would be old, so it's read once more after that.
        if self.heeds.is_some() { self.heeds = Some(true); return; }
        self.heeds = Some(false);
        let (t, w) = (self.to.clone(), self.waker.clone());
        std::thread::spawn(move || { let h = crate::head::read(std::path::Path::new(&d)); if t.send(Msg::Head(d, h)).is_ok() { w.wake(); } });
    }

    // ---------- The pointer ----------

    pub fn is_slim(&self) -> bool { self.size.0 < self.look.n.narrow }
    /// How wide the sidebar is when it's out.
    pub fn wide(&self) -> f32 { self.keep.wide.0.map_or(self.look.n.side, f32::from).max(LEAST.0).min(480.0).min(self.size.0 * 0.5).round() }
    /// Has the sidebar come out while the pointer rests at the edge or on its button, and go once it's elsewhere. Says when to look again.
    fn peep(&mut self) -> Option<Duration> {
        let now = Instant::now();
        if self.keep.side && !self.is_slim() || self.over_side { (self.peek, self.peek_at) = (false, None); return None; }
        let at = self.mouse.filter(|m| m.1 >= 0.0 && m.1 < self.size.1);
        let zone = at.is_some_and(|(x, y)| (0.0..EDGE).contains(&x) || (8.0..8.0 + self.look.h38).contains(&x) && y < crate::view::HEAD);
        if !zone { self.peek_off = false; }
        let free = self.menu.is_none() && self.held.is_none() && self.dialog.is_none();
        let changes = if self.peek { free && self.picked.is_empty() && !zone && at.is_none_or(|(x, _)| x > self.wide() + 20.0) } else { zone && !self.peek_off && free };
        if !changes { self.peek_at = None; return None; }
        let due = *self.peek_at.get_or_insert(now + if self.peek { GOES } else { COMES });
        if due > now { return Some(due - now); }
        (self.peek, self.peek_at) = (!self.peek, None);
        Some(Duration::ZERO)
    }
    pub fn grips_on(&self, right: bool) -> bool { matches!(self.held, Some(Held::Grip(r, _)) if r == right) }
    /// Where the edge is that can be taken: at the right of the sidebar, or at the left of what's at the right.
    fn grips(&self, right: bool) -> f32 { if right { self.size.0 - self.panel_wide() - if self.fits() { 0.0 } else { 8.0 } } else { self.wide() + if self.keep.side && !self.is_slim() { 0.0 } else { 8.0 } } }
    pub fn sides_move(&self) -> bool { self.slide.moving() }
    /// How much of the window what's at the left takes, or will take.
    pub fn side_wide(&self, end: bool) -> f32 { if self.is_slim() { 0.0 } else { (self.wide() * if end { self.keep.side as u8 as f32 } else { self.slide.now() }).round() } }
    /// Has both sides go where they belong. What's between them is laid out anew all the while.
    pub fn slides(&mut self) {
        let to = (!self.is_slim() && self.keep.side) as u8 as f32;
        let right = (self.has_panel() && self.fits() && self.keep.panel) as u8 as f32;
        if self.fits() { self.panel.over = false; }
        if !self.has_panel() { self.panel.over = false; }
        self.panel.slide.go(right);
        let web = (self.panel.tab == Tab::Web) as u8 as f32;
        // Where nobody sees it, there's nothing to go through.
        if self.panel.slide.now() == 0.0 && self.panel.drawer.now() == 0.0 { self.panel.kind.put(web); } else { self.panel.kind.go(web); }
        self.slide.go(to);
    }
    pub fn shape(&self, high: f32) -> Shape {
        let (w, h) = self.size;
        let slim = self.is_slim();
        let docked = !slim && self.keep.side;
        let side = self.side_wide(false);
        let panel = (self.panel_wide() * self.panel.slide.now()).round();
        let stage = w - side - panel;
        Shape { w, h, slim, docked, side, stage, panel, dock: (self.look.n.column - 60.0).min(stage - if slim { 16.0 } else { 36.0 }).max(80.0), field: high }
    }
    /// What's under a point that can be pressed. A dialog and a menu let nothing below them be.
    pub fn hit(&self, x: f32, y: f32) -> Option<&El> { let want = |e: &El| e.action.is_some(); self.over.hit(x, y, &want).or_else(|| self.side_list()?.hit(x, y, &want)).or_else(|| self.mid.hit(x, y, &want)).or_else(|| self.base.hit(x, y, &want)) }
    fn in_menu(&self, x: f32, y: f32) -> Option<Option<&El>> {
        let m = self.menu.as_ref()?;
        if self.has_slash() { let r = self.over.find(&|e| e.key == menu::SLASH)?.rect; return (x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]).then(|| self.over.hit(x, y, &|e| e.action.is_some())); }
        let on = |s: &'_ Option<(u64, [f32; 4], El)>, id: u64| s.as_ref().is_some_and(|(of, r, _)| *of == id && x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]);
        let at = if m.sub.as_ref().is_some_and(|s| on(&self.shown_by, s.id)) { &self.shown_by } else if on(&self.shown, m.id) { &self.shown } else { return None };
        at.as_ref().map(|(_, r, e)| e.hit(x - r[0] + AROUND, y - r[1] + AROUND, &|e| e.action.is_some()))
    }
    /// The text in the menu, and where a point of the window is there.
    fn menu_text(&mut self, x: f32, y: f32) -> Option<(&mut Area, f32, f32)> { let (_, r, _) = self.shown.as_ref()?; let (x, y) = (x - r[0] + AROUND, y - r[1] + AROUND); Some((self.menu.as_mut()?.text.as_mut()?, x, y)) }
    fn on_flow(&self, x: f32, y: f32) -> bool { self.page == Page::Talk && matches!(self.shows(), Shows::Talk) && self.flow.has(x, y) && !self.covered(x, y) && self.mid.hit(x, y, &|e| e.action.is_some()).is_none() }
    fn covered(&self, x: f32, y: f32) -> bool { self.over.hit(x, y, &|e| e.action.is_some()).is_some() }
    /// It's in the text at the right.
    fn on_leaf(&self, x: f32, y: f32) -> bool { reads(&self.panel.leaf, self.panel.tab).is_some() && self.rect("leaf").is_some() && self.panel.flow.has(x, y) && if matches!(self.dialog, Some(Dialog::Raw)) { self.over.hit(x, y, &|e| e.action.is_some()).is_some_and(|e| e.key == "dialog") } else { !self.covered(x, y) } }
    /// The text that's under a point: the conversation, or what's at the right.
    fn text_at(&self, x: f32, y: f32) -> Option<&Flow> { if self.on_leaf(x, y) { Some(&self.panel.flow) } else if self.on_flow(x, y) { Some(&self.flow) } else { None } }
    /// Sets what's lit. True if that's something else than before.
    fn point(&mut self, w: &mut Window) -> bool {
        let Some((x, y)) = self.mouse else { return !std::mem::take(&mut self.hot).is_empty() };
        let (hot, cursor, about) = if self.menu.is_some() {
            let e = self.in_menu(x, y).flatten();
            (e.map(|e| e.key.clone()).unwrap_or_default(), if e.is_some_and(|e| matches!(e.action, Some(Do::Entry(_) | Do::Under(_)))) { Cursor::Pointer } else if e.is_some_and(|e| matches!(e.action, Some(Do::Seek | Do::Read))) { Cursor::Text } else { Cursor::Default }, None)
        } else if let Some(f) = self.text_at(x, y) {
            (String::new(), f.cursor(x, y), f.hint(x, y).map(|(key, text, at)| About { key, text: text.into(), at, within: None }))
        } else {
            let on = self.on_web(x, y);
            let e = self.hit(x, y);
            let c = if on { self.web_cursor() } else { match e.map(|e| (e.key.as_str(), e.action.as_ref())) { Some((_, Some(Do::Grip(_)))) => Cursor::ColResize, Some((_, Some(Do::Git(crate::changes::Go::Split)))) => Cursor::RowResize, Some((_, Some(Do::Words))) => Cursor::Text, Some(("raw-text", _)) => Cursor::Text, Some((k, Some(Do::Say))) => if k == "say" { Cursor::Text } else { Cursor::Default }, Some((_, Some(Do::Find | Do::Name | Do::Set(crate::settings::Press::Field(_)) | Do::Guide(crate::guide::Press::Field(_)) | Do::Web(crate::webview::Act::Address | crate::webview::Act::Reply)))) => Cursor::Text, Some((_, Some(Do::Set(crate::settings::Press::Several(_))))) => Cursor::Default, None | Some((_, None | Some(Do::Nothing | Do::Veil | Do::No | Do::Unpick))) if e.is_none_or(|e| e.key != "no") => Cursor::Default, _ => Cursor::Pointer } };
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
            if let Some(e) = inside { if b == Button::Left && let Some(a) = e.and_then(|e| e.action.clone()) { if a == Do::Seek { self.seek(x, clicks, extend); } else if a == Do::Read { self.held = Some(Held::Read); self.queue.push(In::Down { x, y, clicks, extend }); w.redraw(); } else { self.act(a, w); } w.redraw_popups(); } return; }
            // The button a menu came from only closes it.
            let from = m.from.clone();
            if b == Button::Left && let menu::From::Button(k) = &from && self.hit(x, y).is_some_and(|e| e.key == *k) { self.menu = None; return; }
            self.menu = None;
        }
        match b {
            Button::Left => {}
            Button::Right => { if self.on_top(x, y) != Grip::Free || self.on_leaf(x, y) || self.on_flow(x, y) || !w.grip(Grip::Free, b, x, y, clicks) { self.right(x, y); } return; }
            Button::Back | Button::Forward if self.is_reading() && self.rect("panel").is_some_and(|r| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]) => return self.act(if b == Button::Back { Do::Back } else { Do::Forth }, w),
            Button::Back => return self.escape(),
            Button::Middle => { if let Some(Do::Sheet(id) | Do::Shed(id)) = self.hit(x, y).and_then(|e| e.action.clone()) { self.shut_tab(id); } return; }
            _ => return,
        }
        if self.dialog.is_none() && self.tabs_down(x, y, clicks) { return; }
        if self.on_leaf(x, y) { self.flow.clear(); self.held = Some(Held::Leaf); self.queue.push(In::Down { x, y, clicks, extend }); return; }
        self.panel.flow.clear();
        if self.on_flow(x, y) { self.held = Some(Held::Flow); self.queue.push(In::Down { x, y, clicks, extend }); return; }
        for (key, held) in [("list", true), ("page", false)] {
            if let Some(r) = self.rect(key) && x >= r[0] + r[2] - 10.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3] && (key == "list" || self.dialog.is_none()) {
                let s = if held { &mut self.list } else { &mut self.pages };
                if s.handle().is_some() { let g = s.grab(y - r[1]); s.drag(y - r[1], g); self.held = Some(if held { Held::List(g) } else { Held::Pages(g) }); return; }
            }
        }
        for of in ["files", "log", "raw-list", "raw-text"] {
            let Some(r) = self.rect(of).filter(|r| self.dialog.is_none() != of.starts_with("raw") && x >= r[0] + r[2] - 8.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]) else { continue };
            let s = self.scroll_of(of);
            if s.handle().is_some() { let g = s.grab(y - r[1]); s.drag(y - r[1], g); self.held = Some(Held::Bar(of, g)); return; }
        }
        if self.on_raw(x, y) { self.raw_down(x, y, clicks, extend); self.held = Some(Held::Raw); return; }
        // What's a title as well comes once more if the window wasn't moved by it.
        if w.grip(self.on_top(x, y), b, x, y, clicks) { self.flow.clear(); return; }
        let Some((key, act)) = self.hit(x, y).map(|e| (e.key.clone(), e.action.clone())) else { self.flow.clear(); return };
        self.flow.clear();
        if self.in_guide() && self.guide_down(&key, act.as_ref(), (x, y), clicks, extend) { return; }
        if self.in_sets() && self.sets_down(&key, act.as_ref(), (x, y), clicks, extend) { return; }
        match act {
            Some(Do::Git(crate::changes::Go::Split)) => { if clicks > 1 { self.keep.log = None; self.save(); } else { self.held = Some(Held::Split(y - self.split_at())); } }
            Some(Do::Grip(right)) => {
                if clicks > 1 { if right { self.let_go(); } else { self.keep.wide.0 = None; } self.save(); return; }
                self.held = Some(Held::Grip(right, x - self.grips(right)));
            }
            Some(Do::Words) => { self.focus = Focus::Words; self.held = Some(Held::Words); self.queue.push(In::Down { x, y, clicks, extend }); }
            Some(Do::Say) => { self.focus = Focus::Say; if key == "say" { self.held = Some(Held::Field); self.queue.push(In::Down { x, y, clicks, extend }); } }
            Some(Do::Find) if self.is_hunting() => if let Some(b) = self.over.find(&|e| e.key == "hunt-text").map(|e| e.byte_at(&self.hunt.find, x)) { if clicks > 1 { self.hunt.find.set_selection(0, usize::MAX); } else { self.hunt.find.go(b, extend); } },
            Some(Do::Find) if self.picker.is_some() => { if let Some(p) = &mut self.picker && let Some(b) = self.over.find(&|e| e.key == "said-find").map(|e| e.byte_at(&p.find, x)) { if clicks > 1 { p.find.set_selection(0, usize::MAX); } else { p.find.go(b, extend); } } }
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
    /// Whether the window is moved from there: by its top, or that of what lies over it, where there's nothing to press but a title.
    fn on_top(&self, x: f32, y: f32) -> Grip {
        let strip = |r: [f32; 4], h: f32| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + h;
        if !strip([0.0, 0.0, self.size.0, 0.0], crate::view::HEAD) && !self.over.find(&|e| e.key == "dialog").is_some_and(|e| strip(e.rect, 44.0)) { return Grip::No; }
        match self.hit(x, y) { None => Grip::Free, Some(e) => match e.action { Some(Do::Nothing) => Grip::Free, Some(Do::More(_)) if e.key == "title" => Grip::Lent, _ => Grip::No } }
    }
    /// Puts the caret where the pointer is in what's looked for in the menu.
    fn seek(&mut self, x: f32, clicks: u32, extend: bool) {
        let Some((r, e)) = self.shown.as_ref().and_then(|s| Some((s.1, s.2.find(&|e| e.key == "menu-find")?))) else { return };
        let Some(f) = self.menu.as_mut().and_then(|m| m.find.as_mut()) else { return };
        if clicks > 1 { f.set_selection(0, usize::MAX); } else { let b = e.byte_at(f, x - r[0] + AROUND); f.go(b, extend); }
        self.held = Some(Held::Seek);
    }
    fn right(&mut self, x: f32, y: f32) {
        let at = [x, y, 1.0, 1.0];
        if let Some(f) = self.text_at(x, y) {
            let mut v = if let Some(p) = f.shot(x, y) { menu::shot(&p, false) } else if let Some(p) = f.file(x, y) { menu::file(&p.0) } else if let Some(u) = f.link(x, y) { menu::link(u.0) } else { menu::words(f.has_selection(), false) };
            // A line of a file can be gone to in an editor.
            if let Some((n, p)) = f.line(x, y).filter(|_| self.on_leaf(x, y)) && let Some(p) = p.or_else(|| self.panel.leaf.as_ref()?.file.clone()) { v.extend(menu::line(p, n)); }
            self.in_leaf = self.on_leaf(x, y);
            return self.pop(menu::From::Place, at, Side::Below, v);
        }
        if self.on_raw(x, y) { let v = menu::words(!self.raw.page.chosen().is_empty(), false); return self.pop(menu::From::Place, at, Side::Below, v); }
        let Some((key, act)) = self.hit(x, y).map(|e| (e.key.clone(), e.action.clone())) else { return };
        if key == "picture" && let Some(Dialog::Picture(p)) = &self.dialog { let v = menu::shot(p, true); return self.pop(menu::From::Place, at, Side::Below, v); }
        if key == "say" { self.focus = Focus::Say; let v = menu::words(!self.area.edit.range().is_empty(), true); self.flow.clear(); return self.pop(menu::From::Place, at, Side::Below, v); }
        match act {
            Some(Do::Open(id) | Do::More(id)) if self.picked.len() > 1 && self.picked.contains(&id) => { let v = menu::several(&self.picked, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); }
            Some(Do::Open(id) | Do::More(id)) => if let Some(s) = self.desk.get(&id) { let v = menu::session(s, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); },
            Some(Do::Show(p)) => self.pop(menu::From::Place, at, Side::Below, menu::shot(&p, false)),
            Some(Do::See(of)) => { let v = self.file_menu(&of); self.pop(menu::From::Place, at, Side::Below, v); }
            Some(Do::Git(crate::changes::Go::Unfold(id))) => { let v = self.commit_menu(&id); self.pop(menu::From::Place, at, Side::Below, v); }
            Some(Do::Project(d)) => { let v = menu::dir(&d, &self.keep); self.pop(menu::From::Place, at, Side::Below, v); }
            _ => {}
        }
    }
    /// Those things that need to know where text is.
    fn catch_up(&mut self, p: &mut Painter, w: &mut Window) {
        let mut again = 0;
        self.arrive();
        self.panel_follows();
        self.stay();
        // Nothing else has to come for these, so they don't wait for the queue.
        let late = (self.flow.late(), self.panel.flow.late());
        // What's typed meanwhile is for the one that's to be there in a moment.
        if self.desk.next.is_some() { return; }
        if let Some((t, a)) = late.0 { self.pressed(t, a, w); }
        if let Some((_, a)) = late.1 { self.pressed_leaf(a, w); }
        while !self.queue.is_empty() && again < 8 {
            again += 1;
            for i in std::mem::take(&mut self.queue) { match i {
                In::Key(k, m) => self.key(k, m, p, w),
                In::Write(t) => self.write(&t, true),
                In::Down { x, y, clicks, extend } => match self.held { Some(Held::Leaf) => self.panel.flow.down(p, (x, y), clicks, extend), Some(Held::Flow) | None if self.flow.has(x, y) => self.flow.down(p, (x, y), clicks, extend), Some(Held::Field) => self.area.down(p, x, y, clicks, extend), Some(Held::Words) => self.words.down(p, x, y, clicks, extend), Some(Held::Read) => if let Some((a, x, y)) = self.menu_text(x, y) { a.down(p, x, y, clicks, extend); w.redraw_popups(); }, Some(Held::SetArea) => if let Some(a) = self.long() { a.down(p, x, y, clicks, extend); }, _ => {} },
                In::Drag(x, y) => match self.held { Some(Held::Leaf) => { self.panel.flow.motion(p, x, y); } Some(Held::Flow) => { self.flow.motion(p, x, y); } Some(Held::Field) => self.area.drag(p, x, y), Some(Held::Words) => self.words.drag(p, x, y), Some(Held::Read) => if let Some((a, x, y)) = self.menu_text(x, y) { a.drag(p, x, y); w.redraw_popups(); }, Some(Held::SetArea) => if let Some(a) = self.long() { a.drag(p, x, y); }, _ => {} },
                In::Up(x, y) if self.held == Some(Held::Leaf) => { self.held = None; if let Some((_, a)) = self.panel.flow.up(x, y) { self.pressed_leaf(a, w); } }
                In::Up(x, y) => { self.held = None; if let Some((t, a)) = self.flow.up(x, y) { self.pressed(t, a, w); } }
            } }
        }
    }

    pub fn take(&mut self) -> bool {
        let mut any = false;
        while let Ok(m) = self.from.try_recv() {
            match m {
                Msg::Found(n, r) => if n == self.launches { match r { Ok(p) => self.run(p), Err(e) => self.desk.lacks(e) } }
                Msg::Agent => { if self.desk.hear() { any = true; self.named(); self.news(); self.sets_can(); self.renew_menu(); }
                    // Once is an accident. If it goes on like that, someone has to look at it.
                    if self.desk.died && self.begun.elapsed() > STEADY { self.launch(); self.tell(tr("mi 意外退出，已重新启动")); }
                    continue; }
                Msg::Interface => { let t = qingqi::theme::load(); self.motion_set(); if t != self.theme { self.theme = t; self.tone = look::tone(&self.theme, self.keep.shade.unwrap_or(self.set.shade)); self.panel.sized = None; any = true; } continue; }
                Msg::Files(id, v) => {
                    if let Some(i) = self.adds.iter().position(|a| *a == id) { self.adds.swap_remove(i); }
                    for f in v { match f { Ok(f) => self.added(&id, f), Err(e) => { self.sends = false; self.tell(e); } } }
                    self.sent_late();
                }
                Msg::Chosen(Pick::Dir, Ok(v)) => if let Some(d) = v.first().map(|d| d.to_string_lossy().into_owned()) {
                    if self.page == Page::Projects { if !self.keep.projects.contains(&d) { self.keep.projects.push(d.clone()); self.keep.open.push(d); self.save(); } } else { self.go_home(Some(d)); }
                },
                Msg::Made(id, v) => {
                    self.made += 1;
                    let mut on = false;
                    if let Some(s) = self.desk.get_mut(&id) { for (k, m) in v { if let Some(t) = s.turns.iter_mut().find(|t| t.key == k) { t.made = Some(m); t.touch(); on = true; } } }
                    if !on { continue; }
                }
                Msg::Head(d, h) => {
                    let more = self.heeds.take() == Some(true);
                    let new = self.head.0 == d && self.head.1 != h;
                    if new { self.head.1 = h; }
                    if more || self.head.0 != d { self.heads(true); }
                    if !new { continue; }
                }
                // Something else was wanted since.
                Msg::Came(n, ..) if n != self.asks => continue,
                Msg::Came(_, step, c) => match c {
                    // Its tab was closed while it was on its way.
                    Came::Here(g) if self.panel.closed.iter().any(|c| c.is(&g.go)) => if self.panel.late { self.again(); },
                    Came::Here(g) => {
                        let g = *g;
                        self.panel.look(Leaf { go: g.go, name: g.name, many: g.many, about: g.about, lines: g.lines, file: g.file, holds: g.text.map_or(Holds::Picture, leaf::page) }, step);
                        if step != Step::Again { self.bring_out(); }
                    }
                    Came::None(_) if step == Step::Again => self.lacks(zh!("文件不存在")),
                    Came::Unfit if step == Step::Again => self.lacks(zh!("无法显示此文件")),
                    c => {
                        // One can't go there any more, but further.
                        match step { Step::Back => { self.panel.was.pop(); } Step::Forth => { self.panel.next.pop(); } _ => {} }
                        match c { Came::Outside(Ok(false)) => {} Came::Outside(Ok(true)) => self.tell(tr(RUNS)), Came::Outside(Err(e)) => self.tell(e), Came::None(p) => self.tell(tr!("文件不存在：{}", keep::short(&crate::paths::plainly(&p).to_string_lossy()))), Came::Unfit => self.tell(tr("无法显示此文件")), Came::Here(_) => {} }
                        // What the tab has in it was still to come when this was asked for.
                        if self.panel.late { self.again(); }
                    }
                },
                Msg::Past(key, v, lost) => { self.listing = None; if self.desk.root().is_none_or(|s| s.id != key.0) { continue; } self.panel.past = Some((key, v, lost)); if self.panel.lacks() { self.panel.late = true; self.again(); } }
                Msg::Opened(Ok(false)) => continue,
                Msg::Opened(Ok(true)) => self.tell(tr(RUNS)),
                Msg::Opened(Err(e)) => self.tell(e),
                Msg::Clip(Some(f)) => { self.clip = Some(f); self.tell(tr("已复制图片")); }
                Msg::Clip(None) => self.tell(tr("无法复制此图片")),
                Msg::Saved(said, Ok(p)) => self.tell(format!("{said} {}", keep::short(&p.to_string_lossy()))),
                Msg::Saved(_, Err(e)) => self.tell(e),
                Msg::Chosen(_, Ok(v)) => if !v.is_empty() { self.add(v); },
                Msg::Chosen(_, Err(_)) => self.tell(tr("无法打开文件选择窗口，请检查 xdg-desktop-portal")),
            }
            any = true;
        }
        any |= self.hunt_take();
        let (looked, did) = self.git.take();
        if looked {
            any = true; self.files_came(); self.renew_menu();
            // It was found on another branch than what's said below the field, which was read before.
            let old = |r: &crate::git::Repo, h: &Head| r.midst.is_none() && (!h.loose && !r.branch.is_empty() && h.name != r.branch || h.dirty == (r.staged.is_empty() && r.files.is_empty()));
            if self.saves && self.git.repo().zip(self.head.1.as_ref()).is_some_and(|(r, h)| old(r, h)) { self.read_head(self.head.0.clone()); }
        }
        for (of, d) in did { self.git_did(&of.to_string_lossy(), d); }
        self.survey();
        self.heads(false);
        let there = self.pics.paths.take();
        let (come, net, cards) = self.pics.take();
        let drawn = self.figs.take();
        if net { self.flow.renew(); self.panel.flow.renew(); }
        // Only what's in sight shows what a page is called.
        if cards { self.flow.again_seen(); self.panel.flow.again_seen(); }
        if drawn { self.flow.again(); self.panel.flow.again(); }
        any || come || net || cards || drawn || there
    }
    /// Draws again, though not more often than that's any use while an answer is written.
    fn soon(&mut self, w: &mut Window) {
        // What takes long to draw is drawn less often, so that it never takes more than half of the time.
        if std::mem::take(&mut self.repop) { w.redraw_popups(); }
        let one = Duration::from_secs_f32(1.0 / self.set.nums.frames).max(self.cost * 2);
        match one.checked_sub(self.drawn.elapsed()).filter(|_| self.desk.current().is_some_and(|s| s.busy.is_some())) { Some(d) => w.redraw_briefly_in(d), None => w.redraw_briefly() }
    }
}
/// What this program itself has to say about how it started goes to the same place.
pub fn note(lines: impl Iterator<Item = String>) {
    use std::io::Write;
    let mut f = log();
    for l in lines { eprintln!("{}: {l}", crate::own::NAME); if let Some(f) = &mut f { writeln!(f, "{}: {l}", crate::own::NAME).ok(); } }
}
/// Where what mi says on stderr goes: after what's there, as that may be about what went wrong before.
fn log() -> Option<std::fs::File> {
    let p = &crate::own::cache().join("mi.log");
    std::fs::create_dir_all(p.parent()?).ok();
    if std::fs::metadata(p).is_ok_and(|m| m.len() > 1 << 20) { std::fs::rename(p, p.with_extension("log.old")).ok(); }
    std::fs::OpenOptions::new().create(true).append(true).open(p).ok()
}
/// The user's settings, and what's wrong with them.
fn settings() -> (Set, Vec<String>) {
    let (mut s, w) = std::fs::read_to_string(keep::settings()).map(|s| look::read(&s)).unwrap_or_default();
    s.own = std::fs::read_to_string(crate::agent::home().join("config/config.toml")).map(|s| look::Own::read(&s)).unwrap_or_default();
    s.own.whole = s.whole.unwrap_or(s.own.whole);
    (s, w)
}

impl Program for App {
    // There may be no title bar although the compositor says it's its own, so the top of the window is one.
    fn moves(&self) -> bool { true }
    fn event(&mut self, e: Event, w: &mut Window) {
        // The page has its own copies of what was dropped on it.
        if self.web_event(&e, w) { if let Event::Dropped { land, .. } = e { land.done(Take::Copy); } return; }
        match e {
            Event::Wake => { if self.take() { self.soon(w); } return; }
            Event::Timer => { self.hint.due(Instant::now()); if self.strays.is_some() { self.stray(w); } return w.redraw_briefly(); }
            Event::Key(k) => self.queue.push(In::Key(k, w.key_mods())),
            Event::Focus(on) => {
                self.focused = on;
                // A menu would be shut by the compositor.
                if !on { if self.has_slash() { self.menu = None; w.redraw_briefly(); } return; }
                self.reread();
                self.guide_again();
                // Sessions may have come and gone in a terminal.
                self.heads(true);
                if self.listed.elapsed() > Duration::from_secs(2) { self.listed = Instant::now(); self.desk.list(); }
            }
            Event::Motion(x, y) => {
                self.mouse = Some((x, y));
                if self.flow.leaves(x, y) | self.panel.flow.leaves(x, y) { w.redraw(); }
                match self.held {
                    Some(Held::Flow | Held::Field | Held::Leaf | Held::Words | Held::SetArea | Held::Read) => { self.queue.push(In::Drag(x, y)); return w.redraw(); }
                    Some(Held::Raw) => { self.raw.page.drag(x, y); return w.redraw(); }
                    Some(Held::Set) => { if self.in_guide() { self.guide_drag(x); } else { self.sets_drag(x); } return w.redraw_briefly(); }
                    Some(Held::List(g)) => { if let Some(r) = self.rect("list") { self.list.drag(y - r[1], g); } return w.redraw(); }
                    Some(Held::Pages(g)) => { if let Some(r) = self.rect("page") { self.pages.drag(y - r[1], g); } return w.redraw(); }
                    Some(Held::Bar(of, g)) => { if let Some(r) = self.rect(of) { self.scroll_of(of).drag(y - r[1], g); } return w.redraw(); }
                    Some(Held::Split(by)) => { self.split_to(y - by); return w.redraw(); }
                    Some(Held::Seek) => { self.seek(x, 1, true); return w.redraw_popups(); }
                    Some(Held::Grip(right, by)) => {
                        let to = x - by;
                        if right { self.pull(self.size.0 - if self.fits() { 0.0 } else { 8.0 } - to); }
                        else { let r = if self.keep.side && !self.is_slim() { 0.0 } else { 8.0 }; self.keep.wide.0 = Some((to - r).clamp(LEAST.0, 480.0) as u16); }
                        return w.redraw();
                    }
                    Some(Held::Find | Held::Name) => {
                        let name = self.held == Some(Held::Name);
                        let of = if name { "name-text" } else { "find-text" };
                        let at = self.over.find(&|e| e.key == of).or_else(|| self.base.find(&|e| e.key == of)).map(|e| e.byte_at(if name { &self.name } else { &self.find }, x));
                        if let Some(b) = at { (if name { &mut self.name } else { &mut self.find }).go(b, true); }
                        return w.redraw_briefly();
                    }
                    _ => {}
                }
                let (flow, leaf) = (self.on_flow(x, y), self.on_leaf(x, y));
                let new = self.point(w);
                match self.peep() { Some(Duration::ZERO) => return w.redraw_briefly(), Some(d) => w.wake_after(d), None => {} }
                if self.menu.is_some() { if new { if let Some(m) = &mut self.menu { m.at_row = None; if let Some(s) = &mut m.sub { s.at_row = None; } } if self.has_slash() { w.redraw_briefly(); } w.redraw_popups(); } return self.stray(w); }
                // What's lit in the conversation is known only once it's drawn.
                let mut lit = flow && self.flow.lights(x, y);
                lit |= if leaf { self.panel.flow.lights(x, y) } else { self.panel.flow.lights(-1.0, -1.0) };
                if !new && !lit { return; }
            }
            Event::Leave => { self.mouse = None; if self.peek { w.redraw_briefly(); } self.hint.over(None); let lit = self.flow.lights(-1.0, -1.0) | self.panel.flow.lights(-1.0, -1.0); if !self.point(w) && !lit { return; } }
            Event::Down { button, x, y, clicks } => { self.mouse = Some((x, y)); let extend = w.mods().shift; self.down(button, (x, y), clicks, extend, w); }
            Event::Up { button: Button::Left, x, y } => {
                self.mouse = Some((x, y));
                if matches!(self.held, Some(Held::Grip(..) | Held::Split(_))) { self.save(); }
                match self.held.clone() {
                    Some(Held::Flow | Held::Field | Held::Leaf | Held::Words | Held::SetArea | Held::Read) => self.queue.push(In::Up(x, y)),
                    Some(Held::Press(k)) => { self.held = None; if let Some(a) = self.hit(x, y).filter(|e| e.key == k).and_then(|e| e.action.clone()) { let m = w.mods(); match a { Do::Open(id) if m.ctrl || m.shift => self.choose(&id, k.starts_with("a-"), m.shift), Do::See(of) if of.commit.is_none() && (m.ctrl || m.shift) => self.pick_file(of, m.shift), a => { if let Do::See(of) = &a && of.commit.is_none() { self.only_file(of); } self.act(a, w) } } } }
                    _ => { self.raw.page.up(); self.held = None; }
                }
            }
            Event::Scroll { dx, dy, wheel, end } => {
                let stroke = std::mem::take(&mut self.panel.stroke);
                if !end && !wheel { self.panel.stroke = stroke; }
                let Some((x, y)) = self.mouse else { return };
                self.hint.enough();
                let over = self.in_menu(x, y).flatten().is_some_and(|e| e.action == Some(Do::Read));
                if over && let Some(a) = self.menu.as_mut().and_then(|m| m.text.as_mut()) { a.scroll.wheel(dy, wheel, end); return w.redraw(); }
                if let Some(m) = &mut self.menu { let by = m.sub.as_mut().filter(|s| self.shown_by.as_ref().is_some_and(|(id, r, _)| *id == s.id && x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3])); by.map_or(&mut m.scroll, |s| &mut s.scroll).wheel(dy, wheel, end); return w.redraw(); }
                if self.is_hunting() { self.hunt.scroll.wheel(dy, wheel, end); return w.redraw(); }
                if self.in_guide() { self.guide_wheel((x, y), dy, wheel, end); return w.redraw(); }
                if self.in_sets() { self.sets_wheel((x, y), dy, wheel, end); return w.redraw(); }
                if matches!(self.dialog, Some(Dialog::Help)) { self.help.wheel(dy, wheel, end); return w.redraw(); }
                if let Some(Dialog::Raw) = self.dialog { self.raw_wheel(x, dy, wheel, end); return w.redraw(); }
                if self.dialog.is_some() { return; }
                if let Some(p) = &mut self.picker { p.scroll.wheel(dy, wheel, end); return w.redraw(); }
                let on = |r: Option<[f32; 4]>| r.is_some_and(|r| x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]);
                if on(self.rect("leaf-rows")) { self.panel.scroll.wheel(dy, wheel, end); return w.redraw(); }
                if on(self.rect("leaf-tabs")) { self.panel.tabs_wheel(dx, dy, wheel, end); return w.redraw(); }
                if on(self.rect("leaf")) { self.panel.flow.wheel(dy, wheel, end); } else if on(self.rect("tasks")) { self.panel.scroll.wheel(dy, wheel, end); } else if on(self.rect("shelf")) { self.panel.scroll.wheel(dy, wheel, end); } else if on(self.rect("files")) { self.panel.bench.files.wheel(dy, wheel, end); } else if on(self.rect("log")) { self.panel.bench.log.wheel(dy, wheel, end); } else if on(self.rect("words")) { self.words.scroll.wheel(dy, wheel, end); } else if on(self.rect("panel")) { return; } else if on(self.rect("list")) { self.list.wheel(dy, wheel, end); } else if on(self.rect("say")) && self.area.scroll.most() > 0.0 { self.area.scroll.wheel(dy, wheel, end); } else if self.page != Page::Talk { self.pages.wheel(dy, wheel, end); } else { self.flow.wheel(dy, wheel, end); }
                return w.redraw();
            }
            Event::Preedit(t) => { if self.desk.next.is_some() { return; } if let Some(e) = self.line() { e.preedit = t; if self.menu.is_some() { w.redraw_popups(); } } else if let Some(a) = self.long() { a.compose(t); } else if self.in_words() { self.words.compose(t); } else if self.has_field() { if !t.is_empty() { self.focus = Focus::Say; } self.area.compose(t); } else { return; } }
            Event::Commit(t) => if self.desk.next.is_some() { self.queue.push(In::Write(t)); } else { self.write(&t, true); },
            Event::Erase(a, b) => { if let Some(e) = self.line() { let c = e.sel.1; e.set_selection(c.saturating_sub(a), c + b); e.insert(""); } else if let Some(s) = self.long() { s.erase_around(a, b); self.guide_wrote(); return w.redraw(); } else if self.in_words() { self.words.erase_around(a, b); return w.redraw(); } else { self.area.erase_around(a, b); } self.wrote(); }
            Event::Data(n, d) => { let Some(k) = self.reads.remove(&n) else { return }; if let Some(d) = d { self.pasted(k, d); } self.sent_late(); }
            Event::DragOver(..) => { if self.dropping || !self.has_field() { return; } self.dropping = true; }
            Event::DragLeave => self.dropping = false,
            Event::Dropped { uris, land, .. } => { self.dropping = false; let v: Vec<PathBuf> = uris.lines().filter_map(|l| qingqi::from_uri(l.trim())).collect(); if !v.is_empty() && self.has_field() { self.add(v); land.done(Take::Copy); } }
            Event::Dismissed(id) => if self.menu.as_ref().is_some_and(|m| m.id == id) { self.menu = None; } else if let Some(m) = &mut self.menu && m.sub.as_ref().is_some_and(|s| s.id == id) { m.sub = None; },
            Event::Close => self.close(w),
            Event::Up { .. } | Event::Released | Event::Mods(_) | Event::DragEnd | Event::DragDone | Event::DragFiles => return,
        }
        w.redraw_briefly();
    }

    fn draw(&mut self, p: &mut Painter, w: &mut Window, size: (f32, f32), k: f32) {
        let from = Instant::now();
        // Text this small is only clear when a letter looks the same wherever it is.
        if !p.fonts.whole { (p.fonts.whole, p.fonts.close) = (true, true); p.forget(); }
        if self.k != k { self.menu = None; self.measured(k); }
        self.size = (size.0 / k, size.1 / k);
        self.handle = w.name().map(|n| format!("wayland:{n}")).unwrap_or_default();
        self.catch_up(p, w);
        self.reach();
        if let Some(f) = self.clip.take() { w.copy(f); }
        if std::mem::take(&mut self.quits) { self.close(w); }
        if std::mem::take(&mut self.opens_sets) { self.act(Do::Set(crate::settings::Press::Begin(crate::settings::Topic::Common)), w); }
        if !self.is_slim() { self.over_side = false; }
        self.panel_shares();
        self.slides();
        let peeps = self.peep();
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
        self.words.edit.focused = self.focused && self.in_words() && self.menu.as_ref().is_none_or(|m| m.find.is_none());
        self.area.edit.focused = self.has_field() && self.focus == Focus::Say && self.focused && self.menu.as_ref().is_none_or(|m| m.find.is_none());
        self.name.focused = self.focused;
        self.find.focused = self.focus == Focus::Find && self.dialog.is_none() && self.focused;

        if self.focus == Focus::Git && !self.in_git() && self.dialog.is_none() { self.focus = Focus::Say; }
        if self.stale.is_some_and(|t| t <= Instant::now()) { self.stale = None; self.heads(true); }
        self.bench_ready(p, letters);
        self.tabs_ready(p);
        let mut glides = self.panel.scroll.glide() | self.panel.strip.glide() | self.panel.bench.files.glide() | self.panel.bench.log.glide() | self.list.glide() | self.pages.glide() | self.area.scroll.glide();
        self.survey();
        self.heads(false);
        self.look_ctx();
        self.look_past();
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
        if let Some((h, all)) = self.base.find(&|e| e.key == "tasks" || e.key == "shelf").map(|e| (e.rect[3], e.content)) { self.panel.scroll.fit(h, all); }
        let first = p.quads.len();
        self.base.paint(p, k, if self.menu.is_some() { "" } else { &self.hot }, self.held.is_some());
        // What's cut off at the end of a list fades away towards it.
        for (key, s) in [("list", &self.list), ("page", &self.pages), ("tasks", &self.panel.scroll), ("shelf", &self.panel.scroll), ("files", &self.panel.bench.files), ("log", &self.panel.bench.log)] { if let Some(r) = self.base.find(&|e| e.key == key).map(|e| e.rect) { menu::fade(&mut p.quads[first..], r.map(|v| v * k), (s.at > 0.5, s.at < s.most() - 0.5), k); } }
        let mut next: Option<Duration> = None;
        let mut sooner = |d: Duration| next = Some(next.map_or(d, |n| n.min(d)));
        if let Some(d) = peeps { sooner(d); }

        let talk = self.rect("talk").filter(|_| self.page == Page::Talk);
        if let Some(r) = talk && let Some(s) = self.desk.now.as_ref().and_then(|n| self.desk.sessions.iter().find(|s| s.id == *n)) {
            let floor = if self.lands.is_some() { self.rect("dock").map_or(f32::MAX, |r| r[1]) } else { f32::MAX };
            let clear = self.dialog.is_none() && self.menu.is_none() && !self.over_side;
            let mut v = View { plain: s.agent.is_some(), p, k, rect: r, look: &self.look, tone: &self.tone, set: &self.set, signs: &self.signs, pics: &self.pics, figs: &self.figs, dir: std::path::Path::new(&s.dir), busy: s.busy.is_some(), waits: s.retry.is_some(), pointer: self.mouse.filter(|_| clear), floor };
            // Only the turn that was said from the field just now, and only where that's looked at.
            if let Some(Leaves { from, key: Some(k) }) = self.leaves { if s.turns.last().is_some_and(|t| t.key == k) { self.flow.fly(k, from); } self.leaves = None; }
            if let Some(d) = self.flow.draw(&mut v, &s.turns) { sooner(d); }
            self.pics.paths.look();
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
            let c = self.area.paint(p, r, &ink, if home { tr("输入消息，或输入 / 查看命令") } else if self.desk.current().is_some_and(|s| s.agent.is_some()) { tr("向子代理发送消息") } else { tr("输入 / 查看命令") });
            // What's written while a file is chosen is for here too, and an input method has to be ready for it.
            if self.area.edit.focused || self.in_git() && self.has_field() && self.focused { caret = Some(c); }
        }
        for key in ["list", "page"] { if let Some(r) = self.rect(key) { let held = if key == "page" { matches!(self.held, Some(Held::Pages(_))) } else { matches!(self.held, Some(Held::List(_))) }; if let Some(d) = self.bar(p, r, key, held) { sooner(d); } } }

        // What's at the right lies over all that, if there's no room beside it.
        let mut mid = self.mid(&shape);
        mid.layout(p, k, [0.0, 0.0, self.size.0, self.size.1]);
        moves |= self.mid_marks.place(&mut mid, dt, 0.2 * self.set.nums.motion);
        if let Some((h, all)) = mid.find(&|e| e.key == "tasks" || e.key == "shelf").map(|e| (e.rect[3], e.content)) { self.panel.scroll.fit(h, all); }
        let first = p.quads.len();
        mid.paint(p, k, if self.menu.is_some() { "" } else { &self.hot }, self.held.is_some());
        for (key, s) in [("tasks", &self.panel.scroll), ("shelf", &self.panel.scroll), ("files", &self.panel.bench.files), ("log", &self.panel.bench.log)] { if let Some(r) = mid.find(&|e| e.key == key).map(|e| e.rect) { menu::fade(&mut p.quads[first..], r.map(|v| v * k), (s.at > 0.5, s.at < s.most() - 0.5), k); } }
        self.mid = mid;
        if let Some(d) = self.bench_drawn(p) { sooner(d); }
        self.side_drawn(p);
        self.tabs_drawn(p);
        for key in ["files", "log"] { if let Some(r) = self.rect(key) { let held = matches!(self.held, Some(Held::Bar(of, _)) if of == key); if let Some(d) = self.bar(p, r, key, held) { sooner(d); } } }
        if let Some(r) = self.rect("words-text") {
            self.words.fit(p, k, r[2], letters);
            let ink = Ink { text: self.tone.ink, hint: self.tone.faint, select: self.tone.select };
            let on = self.git.repo().map_or("", |r| &r.branch);
            // What git is at is said here while there's nothing else.
            let v = match self.bench_busy() { Some(b) => vec![b.to_owned()], None if on.is_empty() => vec![tr("提交说明（Ctrl+Enter 提交）").into(), tr("提交说明").into()], None => vec![tr!("提交说明（Ctrl+Enter 提交到 {}）", on), tr!("提交说明（提交到 {}）", on), tr("提交说明（Ctrl+Enter 提交）").into(), tr("提交说明").into()] };
            let hint = v.into_iter().find(|s| p.line(s, Style { size: (letters.size * k * 64.0) as i32, bold: false, mono: false }).width <= r[2] * k).unwrap_or_default();
            let c = self.words.paint(p, r, &ink, &hint);
            if self.words.edit.focused { caret = Some(c); }
        }
        if let Some(d) = self.draw_leaf(p) { sooner(d); }
        let of_web = self.web_draw(p);
        if let Some(d) = self.web.due() { sooner(d); }
        // What runs says for how long, and what's shown of it may have become more.
        if (self.rect("tasks").is_some()) && let Some(root) = self.desk.root().map(|s| s.id.clone()) {
            if self.desk.root().is_some_and(|s| s.jobs > 0) { sooner(Duration::from_millis(1000 - (talk::now() as u64) % 1000)); }
            if let Some(j) = self.panel.open.clone() && let Some(d) = self.desk.peek(&root, &j) { sooner(d.max(Duration::from_millis(50))); }
        }
        if let Some(n) = &mut self.menu && let Some(f) = &mut n.find { f.focused = self.focused; }
        let room = self.rect("box").filter(|_| self.picker.is_some());
        if let Some(r) = room && let Some(n) = &mut self.picker { n.find.focused = self.focused && self.dialog.is_none(); n.place(r, self.look.h32, self.look.h38); glides |= n.scroll.glide(); }
        self.sets_ready();
        moves |= self.sets_moves(dt);
        let top = p.quads.len();
        // It fades in from the next picture on, even if nothing else happens.
        let had = self.dialog.is_some();
        self.guide_ready();
        moves |= !had && self.dialog.is_some();
        glides |= self.hunt_ready();
        self.raw_ready(p);
        let mut over = self.over(&shape, talk);
        let open = self.menu.as_ref().filter(|m| m.from == menu::From::Words).map(|m| m.id);
        moves |= self.fade.update(open, |_| menu::SLASH.into(), &self.over, &self.hot);
        over = over.children(self.fade.old()).children(self.slash(p));
        over.layout(p, k, [0.0, 0.0, self.size.0, self.size.1]);
        if let Some((h, all)) = over.find(&|e| e.key == "shelf").map(|e| (e.rect[3], e.content)) { self.panel.scroll.fit(h, all); }
        moves |= self.marks.1.place(&mut over, dt, 0.14 * self.set.nums.motion);
        let mut dialog = 0..0;
        for e in &over.kids { let from = p.quads.len(); e.paint(p, k, if self.menu.is_some() && !self.has_slash() { "" } else { &self.hot }, self.held.is_some()); if e.key == "shade" { dialog = from..p.quads.len(); } if e.key == "sets-left" { self.sets_leaves(p); } }
        self.over = over;
        let last = p.quads.len();
        for (c, again) in [self.sets_drawn(p, top), self.guide_drawn(p, top)] { caret = caret.or(c); if let Some(d) = again { sooner(d); } }
        if self.in_sets() { self.sets_swells(p, dialog, true); self.sets_swells(p, last..p.quads.len(), false); }
        for (key, s) in [("said", self.picker.as_ref().map(|n| &n.scroll)), ("help", Some(&self.help)), ("hunt-list", Some(&self.hunt.scroll)), ("shelf", Some(&self.panel.scroll))] { if let Some(s) = s && let Some(e) = self.over.find(&|e| e.key == key) { menu::fade(&mut p.quads[top..], e.rect.map(|v| v * k), (s.at > 0.5, s.at < s.most() - 0.5), k); } }
        if let Some((h, all)) = self.over.find(&|e| e.key == "help" && e.scroll.is_some()).map(|e| (e.rect[3], e.content)) { self.help.fit(h, all); glides |= self.help.glide(); }
        let (moved, again) = self.raw_draw(p, top);
        glides |= moved;
        if let Some(d) = again { sooner(d); }
        for key in ["raw-list", "raw-text"] { if let Some(r) = self.rect(key) { let held = matches!(self.held, Some(Held::Bar(of, _)) if of == key); if let Some(d) = self.bar(p, r, key, held) { sooner(d); } } }
        self.pics.drawn();
        if self.comes.get() { sooner(Duration::ZERO); }
        if caret.is_none() { for of in ["said-find", "name-text", "find-text", "at-"] { if let Some(f) = self.over.find(&|e| e.key == of || of == "at-" && e.field.as_ref().is_some_and(|f| f.focused)).or_else(|| self.base.find(&|e| e.key == of)).and_then(|e| e.field.as_ref()).filter(|f| f.focused) { caret = Some(f.caret); break; } } }
        if self.in_web() { caret = of_web; if self.web.at == crate::web::At::Reply { caret = self.web_caret(); } }
        if self.menu.as_ref().is_none_or(|m| m.find.is_none()) { w.set_ime(caret); }

        if let Some((x, y)) = self.mouse { let about = if self.menu.is_some() { None } else if let Some(f) = self.text_at(x, y) { f.hint(x, y).map(|(key, text, at)| About { key, text: text.into(), at, within: None }) } else { self.hit(x, y).and_then(About::of) }; self.hint.still(|| about); }
        let t = self.tone;
        if let Some(e) = self.hint.view::<Do>(p, k, self.size, t.menu, t.ink, t.edge) { e.paint(p, k, "", false); }
        if self.hint.moving() { sooner(Duration::ZERO); }
        if let Some(t) = self.hint.next() { sooner(t.saturating_duration_since(Instant::now())); }

        if let Some(m) = &mut self.menu { if !m.is_measured() { m.measure(p, k, &self.look, self.size.1); w.redraw_popups(); } if let Some(s) = m.sub.as_mut().filter(|s| !s.is_measured()) { s.measure(p, k, &self.look, self.size.1); w.redraw_popups(); } }
        // It may have come or gone just now.
        if self.menu.as_ref().filter(|m| m.from != menu::From::Words).map(|m| (m.id, m.sub.is_some())) != self.popped { w.redraw_popups(); }
        if let Some(m) = &mut self.menu && (m.scroll.glide() | m.text.as_mut().is_some_and(|a| a.scroll.glide()) | m.sub.as_mut().is_some_and(|s| s.scroll.glide())) { w.redraw_popups(); sooner(Duration::ZERO); }

        if self.turns.get() && qingqi::design::motion() { sooner(turning(self.born).1); }
        if let Some((_, end)) = &self.toast { sooner(end.saturating_duration_since(Instant::now())); }
        if let Some(t) = self.stale { sooner(t.saturating_duration_since(Instant::now())); }
        if (self.desk.next.is_some() || matches!(self.shows(), Shows::Waits)) && !self.late() { sooner(LATE.saturating_sub(self.since.elapsed())); }
        if self.flow.is_pulling() && let Some((x, y)) = self.mouse { self.queue.push(In::Drag(x, y)); sooner(Duration::from_millis(16)); }
        if !self.queue.is_empty() || self.slide.moving() || moves { sooner(Duration::ZERO); }
        self.drawn = Instant::now();
        self.cost = self.drawn - from;
        w.set_title(&match self.desk.current().filter(|s| !s.title.is_empty() && self.page == Page::Talk) { Some(s) => format!("{} · {}", s.title, crate::own::SHOWN), None => crate::own::SHOWN.into() });
        if glides { w.redraw(); } else { match next { Some(Duration::ZERO) => if self.flow.moves() || self.panel.flow.moves() || self.panel.slide.moving() || self.panel.kind.moving() || self.panel.drawer.moving() || self.slide.moving() || self.lands.is_some() || self.drawer.moving() { w.redraw() } else { w.redraw_briefly() }, Some(d) => w.redraw_briefly_in(d), None => {} } }
    }

    fn popups(&mut self) -> Vec<Popup> {
        let mut v: Vec<Popup> = self.menu.as_ref().filter(|m| m.from != menu::From::Words).and_then(|m| Some(Popup { id: m.id, at: m.at, side: m.side, size: m.size? })).into_iter().collect();
        // The one beside it has its first line level with the one it belongs to. That's known once the first has been drawn.
        if let (Some(m), Some(of), Some((id, _, e))) = (&self.menu, v.first().copied(), &self.shown) && *id == m.id && let Some(s) = &m.sub && let (Some((w, h)), Some(r)) = (s.size, m.foot_at().and_then(|i| e.find(&|e| e.key == m.key(i))).map(|e| e.rect)) {
            v.push(Popup { id: s.id, at: [0.0, r[1] - AROUND - menu::EDGE - menu::APART, of.size.0, r[3] + (menu::EDGE + menu::APART) * 2.0], side: Side::Beside, size: (w + menu::APART * 2.0, h + menu::APART * 2.0) });
        }
        self.popped = v.first().map(|p| (p.id, v.len() > 1));
        if v.is_empty() { self.shown = None; }
        if v.len() < 2 { self.shown_by = None; }
        v
    }
    fn draw_popup(&mut self, id: u64, p: &mut Painter, w: &mut Window, place: [f32; 4], k: f32) {
        if let Some(s) = self.menu.as_mut().and_then(|m| m.sub.as_mut()).filter(|s| s.id == id) {
            let mut e = s.view(k, &self.look, &self.tone, &self.signs, place[3] - menu::APART * 2.0);
            e.layout(p, k, [AROUND + menu::APART, AROUND + menu::APART, place[2] - menu::APART * 2.0, place[3] - menu::APART * 2.0]);
            if self.shown_by.as_ref().is_none_or(|s| s.0 != id) { self.marks.3 = Marks::default(); }
            let dt = std::mem::replace(&mut self.menu_at, Instant::now()).elapsed().as_secs_f32().clamp(0.003, STEP);
            if self.marks.3.place(&mut e, dt, 0.16 * self.set.nums.motion) { w.redraw_popups(); }
            if std::mem::take(&mut s.goes) { w.redraw_briefly(); }
            let from = p.quads.len();
            e.paint(p, k, &self.hot, false);
            if let Some(l) = e.find(&|e| e.key == "menu-rows") { crate::menu::fade(&mut p.quads[from..], l.rect.map(|v| v * k), s.more(), k); }
            self.shown_by = Some((id, place, e));
            return;
        }
        let Some(m) = self.menu.as_mut().filter(|m| m.id == id) else { return };
        let first = self.shown.as_ref().is_none_or(|s| s.0 != id);
        if first && m.sub.is_some() { w.redraw_popups(); }
        let mut e = m.view(k, &self.look, &self.tone, &self.signs, place[3]);
        e.layout(p, k, [AROUND, AROUND, place[2], place[3]]);
        if self.shown.as_ref().is_none_or(|s| s.0 != id) { self.marks.2 = Marks::default(); }
        let dt = std::mem::replace(&mut self.menu_at, Instant::now()).elapsed().as_secs_f32().clamp(0.003, STEP);
        if self.marks.2.place(&mut e, dt, 0.16 * self.set.nums.motion) { w.redraw_popups(); }
        if std::mem::take(&mut m.goes) { w.redraw_briefly(); }
        let from = p.quads.len();
        e.paint(p, k, &self.hot, false);
        m.read(p, k, &e, &self.tone);
        if let Some(l) = e.find(&|e| e.key == "menu-rows") { crate::menu::fade(&mut p.quads[from..], l.rect.map(|v| v * k), m.more(), k); }
        // It's written in the menu, and the input method has to know where.
        if m.find.is_some() && let Some(f) = e.find(&|e| e.key == "menu-find").and_then(|e| e.field.as_ref()).filter(|f| f.focused) { let c = f.caret; w.set_ime(Some([c[0] - AROUND + place[0], c[1] - AROUND + place[1], c[2], c[3]])); }
        self.shown = Some((id, place, e));
    }
    fn idle(&mut self) { if !self.has_out() && self.menu.is_none() && self.git.busy.is_none() { self.git.rest(); self.panel.bench.rest(); } if let Some(s) = self.desk.current() { self.flow.forget(&s.turns); } self.flow.rest(); self.panel.flow.rest();
        // What isn't in sight is laid out again when it is.
        if !self.is_reading() && self.panel.leaf.as_ref().is_some_and(|l| !matches!(l.go, Go::Output(_))) { self.panel.anew(); }
        self.signs.forget(); self.pics.rest(); self.figs.rest(); qingqi::memory::release(); }
}
impl App {
    /// Has everything that's on its way go on. True while something still is.
    fn bends(&mut self, dt: f32) -> bool {
        let m = self.set.nums.motion;
        for d in &self.keep.projects { let to = self.keep.open.contains(d) as u8 as f32; self.opens.entry(d.clone()).or_insert_with(|| Bend::new(to, 0.22)).go(to); }
        let empty = self.area.edit.text.trim().is_empty() && self.files.is_empty();
        let stops = empty && self.desk.current().is_some_and(|s| s.busy.is_some());
        let b = |v: bool| v as u8 as f32;
        self.drawer.go(b(self.over_side || self.peek));
        self.panel.drawer.go(b(self.panel.over));
        self.stops.go(b(stops));
        self.sends_now.go(b(!empty));
        // These are only shown on their way in.
        if self.dialog.is_some() { self.dialog_in.go(1.0); } else { self.dialog_in.put(0.0); }
        if self.hot.starts_with("rail") { self.rail_in.go(1.0); } else { self.rail_in.put(0.0); }
        if self.lands.is_some() && matches!(self.shows(), Shows::Talk) && let Some((_, l)) = &mut self.lands { if l.end() == 0.0 { l.go(1.0); } else if !l.moving() { self.lands = None; } }
        if self.lands.is_some() && self.leaves.as_ref().is_none_or(|l| l.key.is_none() && self.first.is_none()) && self.lands.as_ref().is_some_and(|l| l.1.end() == 0.0) { self.lands = None; }
        let mut any = self.lands.is_some();
        for b in self.opens.values_mut().chain([&mut self.drawer, &mut self.pins, &mut self.panel.slide, &mut self.panel.drawer, &mut self.panel.kind, &mut self.stops, &mut self.sends_now, &mut self.dialog_in, &mut self.guide_turn, &mut self.rail_in]).chain(self.lands.as_mut().map(|l| &mut l.1)) { b.step(if m > 0.0 { dt / m } else { 1.0 }); any |= b.moving(); }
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
    /// What stands above the field while it works, as mi has it: a light runs along the words. After that comes what keeps it.
    fn pulse(&self, p: &mut Painter, r: [f32; 4]) -> Option<Duration> {
        let s = self.desk.current()?;
        let (since, k, t) = (s.busy?, self.k, &self.tone);
        let st = Style { size: (self.look.t3 * k * 64.0) as i32, bold: false, mono: false };
        let line = p.line(&say::pulse(since.elapsed(), s.live().map_or(0, |t| t.key)), st);
        let (x, y, (up, tall)) = ((r[0] + 14.0) * k, r[1] * k, p.fonts.line(st));
        let y = (y + ((r[3] - 8.0) * k - tall) / 2.0 + up).round();
        let from = p.quads.len();
        p.text(&line, st, x.round(), y, t.dim);
        let moves = qingqi::design::motion();
        if moves { crate::flow::glow(&mut p.quads[from..], x, line.width, since, say::SWEEP.as_millis() as f32, t.dim, t.ink, line.width * 0.3); }
        let more = if let Some(r) = &s.retry { Some((r.clone(), t.warn)) } else { matches!(s.live().and_then(|t| t.parts.last()), Some(Part::Note { how: Tell::Busy, .. })).then(|| (tr("正在压缩上下文").into(), t.dim)) };
        if let Some((m, c)) = more {
            // The words before it change, and this doesn't jump about with them.
            let at = x + line.width.max(self.look.t3 * k * 7.0) + 12.0 * k;
            if let Some(m) = qingqi::el::fit(p, &m, st, (r[0] + r[2] - 8.0) * k - at, qingqi::el::Cut::End).pop() { let l = p.line(&m, st); p.text(&l, st, at.round(), y, c); }
        }
        Some(if moves { crate::flow::FRAME } else { Duration::from_millis(1000 - since.elapsed().as_millis() as u64 % 1000) })
    }
    /// The bar of something that scrolls. Says when it looks different by itself.
    fn scroll_of(&mut self, of: &str) -> &mut Scroll { match of { "page" => &mut self.pages, "files" => &mut self.panel.bench.files, "log" => &mut self.panel.bench.log, "raw-list" => &mut self.raw.list, "raw-text" => &mut self.raw.page.scroll, _ => &mut self.list } }
    fn bar(&mut self, p: &mut Painter, r: [f32; 4], of: &str, held: bool) -> Option<Duration> {
        let (k, t) = (self.k, self.tone);
        let over = self.held.is_none() && self.menu.is_none() && self.mouse.is_some_and(|(x, y)| x >= r[0] + r[2] - 10.0 && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]);
        let s = self.scroll_of(of);
        s.bar.update(s.at, held || over);
        if let Some((top, h)) = s.handle() && s.bar.shown() > 0.0 {
            let (w, c) = if held || over { (7.0, t.dim) } else { (5.0, look::a(t.ink, 0.3)) };
            p.rect([((r[0] + r[2] - 2.0 - w) * k).round(), ((r[1] + top + 2.0) * k).round(), (w * k).round(), ((h - 4.0) * k).round()], w * k / 2.0, look::a(c, c[3] as f32 / 255.0 * s.bar.shown()));
        }
        if s.bar.moving() { Some(Duration::ZERO) } else { s.bar.next().map(|t| t.saturating_duration_since(Instant::now())) }
    }
}
/// How a file has changed, or what's in it if nothing is to be seen of that.
fn shown_as(made: Arc<Made>, n: usize, whence: Whence) -> Option<Go> {
    let i = made.items.get(n)?;
    Some(if leaf::differs(i) { Go::Turn { made, one: Some(n), whence } } else { Go::File { path: i.path.clone(), spot: None, of: Some((made.clone(), n, whence)) } })
}
/// What's read apart from the conversation: where files that are named in it are, and the text.
fn reads<'a>(leaf: &'a Option<Leaf>, tab: Tab) -> Option<(&'a std::path::Path, &'a [talk::Turn])> {
    match leaf { Some(Leaf { file, holds: Holds::Text(v), .. }) if tab == Tab::File => Some((file.as_ref().and_then(|p| p.parent()).unwrap_or(std::path::Path::new("/")), v)), _ => None }
}
/// What the clipboard has of text.
fn plain(t: &str) -> Formats { ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"].map(|m| (m.into(), t.as_bytes().to_vec())).into() }
/// Saves it. A picture becomes a PNG if that's what the name says.
fn put(what: &What, to: &std::path::Path) -> std::io::Result<()> {
    let end = |p: &std::path::Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    match what {
        What::Text(t) => std::fs::write(to, t),
        What::Picture(p, _) if end(p) == end(to) || end(to) != "png" => std::fs::copy(p, to).map(|_| ()),
        What::Picture(p, g) => std::fs::write(to, pics::png(p, *g).ok_or_else(|| std::io::Error::other(tr("无法转换此图片")))?),
    }
}
/// Everything it started ends, and what there is of it is kept.
pub fn finish(mut desk: Desk) { desk.stop_all(Duration::from_secs(31)); }

/// The window's own side of it, without a window or anything that's started.
#[cfg(test)]
pub fn app() -> App {
    let f = [0.5; 4];
    let t = qingqi::theme::Theme { chrome: f, view: f, text: f, accent: f, accent_text: f, menu: f, border: f, selected: f, airy: false, icon_theme: String::new(), font: String::new(), font_size: 14.0 };
    let mut s = App::new(t, Waker::idle(), false, Default::default());
    (s.desk.ready, s.desk.listed) = (true, true);
    s
}
#[cfg(test)]
impl App {
    /// The window is so wide, and all is where it goes.
    pub fn sized(&mut self, w: f32) { self.size = (w, 900.0); self.rests(); }
    /// This is what's between the sides.
    pub fn put(&mut self, mut e: El, p: &mut Painter, r: [f32; 4]) { e.layout(p, 1.0, r); self.mid = e; }
    pub fn rests(&mut self) { self.slides(); self.slide = Way::new(self.slide.end(), SLIDE); for b in [&mut self.panel.slide, &mut self.panel.kind, &mut self.panel.drawer] { b.put(b.end()); } self.slides(); let k = &mut self.panel.kind; k.put(k.end()); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::desk::Session;
    fn talks() -> App {
        let mut s = app();
        let mut one = Session::default();
        (one.id, one.stage, one.commands) = ("a".into(), Stage::Open, [("clear", ""), ("compact", ""), ("loop", ""), ("review", "看看")].map(|(a, b)| (a.into(), b.into())).into());
        (s.desk.sessions, s.desk.now) = (vec![one], Some("a".into()));
        s.sized(1300.0);
        let mut e = qingqi::el::el().key("box");
        e.rect = [300.0, 700.0, 700.0, 80.0];
        s.base = e;
        s
    }
    #[test]
    fn the_list_of_commands_stays_at_the_field() {
        let (mut s, mut p) = (talks(), Painter::new("sans"));
        let mut place = |s: &mut App| { let mut e: El = qingqi::el::el().size(1300.0, 900.0).children(s.slash(&mut p)); e.layout(&mut p, 1.0, [0.0, 0.0, 1300.0, 900.0]); e.kids.first().map(|e| e.rect) };
        let typed = |s: &mut App, t: &str| { s.area.set(t); s.wrote(); s.menu.as_ref().map(|m| (m.id, m.rows.len(), m.at_row)) };
        let Some((id, all, Some(0))) = typed(&mut s, "/") else { panic!() };
        let r = place(&mut s).unwrap();
        // Something else is chosen, and once more is typed that's the first again, in the same list, which ends where it did and is as wide.
        for _ in 0..3 { s.menu.as_mut().unwrap().step(1); }
        for (t, n) in [("/c", 5), ("/co", 4), ("/con", 2), ("/co", 4), ("/", all)] {
            assert_eq!(typed(&mut s, t), Some((id, n, Some(0))), "{t}");
            let q = place(&mut s).unwrap();
            assert_eq!((q[0], q[2], q[1] + q[3]), (300.0, r[2], 694.0), "{t}");
            assert!(q[3] <= r[3] && (n == all || q[3] == n as f32 * s.look.h32 + menu::EDGE * 2.0), "{t}");
        }
        // The first key goes from there, and it's no menu of the compositor's.
        s.menu.as_mut().unwrap().step(1);
        assert_eq!((s.menu.as_ref().unwrap().at_row, s.popups().len()), (Some(1), 0));
        assert_eq!((typed(&mut s, "/cox"), place(&mut s)), (None, None));
        assert!(typed(&mut s, "/co").is_some_and(|m| m.0 != id));
        // Where nothing has been said yet it's below, as long as there's room.
        s.desk.now = None; s.desk.fresh = Some("a".into()); s.page = Page::Talk;
        s.base.rect[1] = 400.0; s.menu = None; typed(&mut s, "/");
        assert_eq!(place(&mut s).unwrap()[1], 486.0);
        s.base.rect[1] = 700.0;
        let q = place(&mut s).unwrap(); assert_eq!(q[1] + q[3], 694.0);
    }
    #[test]
    fn each_session_has_its_own_at_the_right() {
        let mut s = talks();
        for id in ["b", "c", "d", "e", "f", "g", "h", "i"] { let mut n = Session::default(); (n.id, n.stage) = (id.into(), Stage::Open); s.desk.sessions.push(n); }
        let leaf = |n: &str| Leaf { go: Go::File { path: format!("/none/{n}").into(), spot: None, of: None }, name: n.into(), many: 0, about: String::new(), lines: None, file: None, holds: leaf::page("一行\n\n".repeat(200)) };
        let to = |s: &mut App, id: &str| { s.turn_to(id); s.panel_follows(); };
        let sees = |s: &App| (s.panel.tab, s.panel.leaf.as_ref().map(|l| l.name.clone()), s.panel.was.len(), s.panel.flow.down_to());
        to(&mut s, "a");
        s.panel.look(leaf("one"), Step::New(Some(Tab::File)));
        s.panel.look(leaf("two"), Step::New(Some(Tab::File)));
        s.panel.flow = Flow::read(70.0);
        s.panel.open = Some("job".into());
        // Another one begins with nothing, on the page for what's looked at.
        to(&mut s, "b");
        assert_eq!((sees(&s), s.panel.open.clone(), s.panel.past.is_none()), ((Tab::File, None, 0, 0.0), None, true));
        // What was asked for in one isn't shown in another that one has gone to since.
        let n = { s.visit(Go::File { path: "/none/late".into(), spot: None, of: None }, Step::New(None)); s.asks };
        to(&mut s, "c");
        assert_ne!(s.asks, n);
        s.panel.tab = Tab::Git;
        to(&mut s, "a");
        assert_eq!((sees(&s), s.panel.open.as_deref()), ((Tab::File, Some("two".into()), 1, 70.0), Some("job")));
        for id in ["b", "c", "a", "c"] { to(&mut s, id); }
        assert_eq!(sees(&s), (Tab::Git, None, 0, 0.0));
        // One whose page isn't kept any more has that got again.
        for id in ["d", "e", "f", "g", "h", "i"] { to(&mut s, id); }
        let n = s.asks;
        to(&mut s, "a");
        assert_eq!((sees(&s), s.asks, s.panel.tabs.len(), s.panel.now().map(|o| (&*o.name, o.at))), ((Tab::File, None, 1, 70.0), n + 2, 2, Some(("two", Some(70.0)))));
        s.panel.look(leaf("two"), Step::Again);
        assert_eq!((sees(&s), s.panel.next.len()), ((Tab::File, Some("two".into()), 1, 70.0), 0));
        // In another language all that was put away is made anew.
        s.panel.past = Some((("a".into(), 0), None, String::new()));
        to(&mut s, "c");
        s.panel.fade();
        to(&mut s, "a");
        assert_eq!((sees(&s), s.panel.past.is_none(), s.panel.late), ((Tab::File, None, 1, 70.0), true, true));
        s.panel.look(leaf("two"), Step::Again);
        // It's gone along with the session, and nobody who comes after it has it.
        to(&mut s, "b");
        s.desk.sessions.retain(|s| s.id != "a");
        s.desk.news.push(News::Gone("a".into(), false)); s.news();
        let mut n = Session::default(); (n.id, n.stage) = ("a".into(), Stage::Open); s.desk.sessions.push(n);
        to(&mut s, "a");
        assert_eq!(sees(&s), (Tab::File, None, 0, 0.0));
    }
    #[test]
    fn a_rest_forgets_no_place() {
        let mut s = talks();
        s.turn_to("a"); s.panel_follows();
        s.panel.look(Leaf { go: Go::File { path: "/none/one".into(), spot: None, of: None }, name: "one".into(), many: 0, about: String::new(), lines: None, file: None, holds: leaf::page("一行".into()) }, Step::New(Some(Tab::File)));
        s.panel.flow = Flow::read(70.0);
        s.panel.tab = Tab::Git;
        for _ in 0..3 { s.idle(); assert_eq!(s.panel.flow.down_to(), 70.0); }
    }
    #[test]
    fn only_what_the_user_deletes_is_forgotten() {
        let mut s = talks();
        (s.keep.pins, s.keep.unread) = (vec!["a".into(), "sub".into()], vec!["a".into()]);
        s.desk.news.push(News::Lost("a".into(), true)); s.news();
        assert_eq!((s.keep.pins.len(), s.keep.unread.len(), s.desk.now.as_ref()), (2, 1, None));
        for i in ["a", "sub"] { s.desk.news.push(News::Gone(i.into(), false)); } s.news();
        assert!(s.keep.pins.is_empty() && s.keep.unread.is_empty());
    }
    #[test]
    fn an_empty_list_forgets_nothing() {
        let mut s = app();
        s.keep.unread = (0..150).map(|n| n.to_string()).collect();
        s.desk.news.push(News::Listed(false)); s.news();
        assert_eq!(s.keep.unread.len(), 150);
        s.desk.news.push(News::Listed(true)); s.news();
        assert_eq!((s.keep.unread.len(), &*s.keep.unread[0]), (100, "50"));
    }
    #[test]
    fn data_that_is_not_moved_is_said_before_all_else() {
        let mut s = app();
        for bare in [true, false] { (s.desk.bare, s.desk.unmoved) = (bare, true); assert!(matches!(s.shows(), Shows::Unmoved) && !s.has_field()); }
        s.desk.down = Some("x".into());
        assert!(matches!(s.shows(), Shows::Down(_)));
        (s.desk.down, s.desk.unmoved) = (None, false);
        assert!(matches!(s.shows(), Shows::Home));
    }
    #[test]
    fn a_menu_is_right_at_its_button() {
        let (mut s, mut p) = (talks(), Painter::new("sans"));
        let of = s.desk.get_mut("a").unwrap();
        (of.dir, of.preset) = ("/home".into(), ("x".into(), "全部功能".into()));
        (of.usage.used, of.usage.size) = (3000, 128000);
        s.desk.presets = ["x", "y"].map(|id| crate::desk::Preset { id: id.into(), name: id.into() }).into();
        let shape = s.shape(20.0);
        s.base = s.frame(&mut p, &shape);
        for (key, typed) in [("attach", ""), ("where", ""), ("preset", "/preset"), ("usage", "/status"), ("usage", "/context")] {
            let r = s.rect(key).unwrap_or_else(|| panic!("{key}"));
            s.menu = None;
            if typed.is_empty() { s.drop(key, Side::Above, menu::attach(true)); } else { s.area.set(typed); s.send(); }
            let m = s.menu.as_ref().unwrap();
            assert_eq!((&m.from, m.side, m.at), (&menu::From::Button(key.into()), Side::Above, [r[0], r[1] - 6.0, r[2], r[3] + 12.0]), "{typed}");
        }
    }
    fn two() -> App { let mut s = talks(); let mut b = Session::default(); (b.id, b.stage) = ("b".into(), Stage::Open); s.desk.sessions.push(b); s.desk.can = serde_json::json!({"window": 1, "loop": 3}); s }
    fn no(t: &str) -> crate::acp::Fault { crate::acp::Fault { code: -32600, text: t.into(), data: serde_json::Value::Null } }
    /// Waits until something has come.
    fn comes(s: &mut App) { for _ in 0..600 { if s.take() { return; } std::thread::sleep(Duration::from_millis(5)); } panic!("nothing came"); }
    #[test]
    fn what_comes_back_at_the_right_opens_nothing() {
        for wide in [1300.0, 800.0] {
            let mut s = talks();
            s.sized(wide);
            let f = std::env::temp_dir().join(format!("lmd-back-{wide}-{}.md", std::process::id()));
            std::fs::write(&f, "一行").unwrap();
            for id in ["b", "c", "d", "e", "f", "g", "h", "i"] { let mut n = Session::default(); (n.id, n.stage) = (id.into(), Stage::Open); s.desk.sessions.push(n); }
            let to = |s: &mut App, id: &str| { s.turn_to(id); s.panel_follows(); };
            to(&mut s, "a");
            s.panel.look(Leaf { go: Go::File { path: f.clone(), spot: None, of: None }, name: "x".into(), many: 0, about: String::new(), lines: None, file: None, holds: leaf::page("一行".into()) }, Step::New(Some(Tab::File)));
            for id in ["b", "c", "d", "e", "f", "g", "h", "i"] { to(&mut s, id); }
            (s.keep.panel, s.panel.over) = (false, false);
            // It's left once more before that has been read again.
            to(&mut s, "a"); to(&mut s, "b"); to(&mut s, "a");
            comes(&mut s);
            while s.panel.leaf.is_none() { comes(&mut s); }
            assert_eq!((s.keep.panel, s.panel.over, s.has_out(), s.panel.next.len()), (false, false, false, 0), "{wide}");
            // Whoever asks for it sees it.
            s.visit(Go::File { path: f.clone(), spot: None, of: None }, Step::New(None));
            comes(&mut s);
            assert!(s.has_out(), "{wide}");
            std::fs::remove_file(f).ok();
        }
    }
    #[test]
    fn a_waiting_message_is_taken_back_first() {
        let mut s = two();
        s.desk.says = true;
        s.desk.get_mut("a").unwrap().busy = Some(Instant::now());
        let field = |s: &App| (s.area.edit.text.clone(), s.files.len());
        for t in ["一", "二"] { s.area.set(t); if t == "二" { s.files.push(crate::files::Added { file: crate::talk::File { name: "x".into(), picture: false, src: None }, block: serde_json::json!({"type": "x"}) }); } s.send(); }
        for m in ["m1", "m2"] { s.desk.reply("session/say", Ok(serde_json::json!({"message": m, "state": "waiting"}))); }
        assert_eq!(field(&s), (String::new(), 0));
        s.area.set("/undo"); s.send();
        assert_eq!((field(&s), s.desk.asked("unsay").last().map(|p| p["message"].clone())), ((String::new(), 0), Some("m2".into())));
        // Again, before that one is back.
        s.area.set("/rewind"); s.hurry();
        assert_eq!((s.desk.asked("unsay").len(), s.desk.asked("unsay").last().map(|p| p["message"].clone())), (2, Some("m1".into())));
        s.desk.reply("unsay", Ok(serde_json::json!({}))); s.news();
        assert_eq!(field(&s), ("二".into(), 1));
        // That one had just gone out. With nothing left it isn't possible, and what goes on isn't stopped.
        s.desk.reply("unsay", Err(no("不在了"))); s.news();
        s.desk.told_said("a", "m1");
        (s.area.edit.text, s.files) = (String::new(), vec![]);
        s.area.set("/undo"); s.send();
        assert_eq!((field(&s).0, s.toast.as_ref().map(|t| t.0.clone()), s.desk.asked("unsay").len()), ("/undo".into(), Some("回答进行中，不能使用 /undo，请中断或等待完成".into()), 2));
        // One that's only kept here is back at once. The others don't do that.
        s.desk.get_mut("a").unwrap().queue.push(Note { text: "三".into(), files: vec![] });
        for t in ["/redo", "/edit"] { s.area.set(t); s.send(); assert_eq!(field(&s).0, t); }
        s.area.set("/undo"); s.send();
        assert_eq!((field(&s).0, s.desk.get("a").unwrap().busy.is_some()), ("三".into(), true));
    }
    #[test]
    fn what_came_of_a_command_is_for_where_it_was_typed() {
        let ok = serde_json::json!({"title": "x", "said": "好", "window": 200_000});
        for (t, m, busy) in [("/rename x", "session/rename", false), ("/context 200k", "session/window", false), ("/loop 5m 看", "loop/start", true)] {
            let begin = || { let mut s = two(); s.desk.get_mut("a").unwrap().busy = busy.then(Instant::now); s.area.set(t); s.send(); s };
            // Pressed again and again it's still asked for once, and after the answer it can be asked for again.
            let mut s = begin();
            s.send(); s.hurry();
            assert_eq!((s.desk.asked(m).len(), &*s.area.edit.text), (1, t));
            s.desk.reply(m, Err(no("不行"))); s.news();
            s.send();
            assert_eq!((s.desk.asked(m).len(), &*s.area.edit.text), (2, t));
            // Somebody else has typed the same meanwhile.
            let mut s = begin();
            s.turn_to("b"); s.area.set(t);
            s.desk.reply(m, Ok(ok.clone())); s.news();
            assert_eq!((&*s.area.edit.text, &*s.desk.get("a").unwrap().draft.text), (t, ""));
            // Another session may well want the same.
            let mut s = begin();
            s.turn_to("b"); s.desk.get_mut("b").unwrap().busy = busy.then(Instant::now); s.area.set(t); s.send();
            assert_eq!(s.desk.asked(m).len(), 2);
            // A message is written anew, and what was typed before waits below that.
            let mut s = begin();
            s.edit = Some(Edit { id: "a".into(), turn: 1, key: 1, before: Note { text: t.into(), files: vec![] } }); s.area.set(t);
            s.desk.reply(m, Ok(ok.clone())); s.news();
            assert_eq!((&*s.area.edit.text, s.edit.as_ref().map(|e| e.before.text.clone())), (t, Some(String::new())));
        }
    }
    #[test]
    fn without_mi_nothing_that_was_typed_is_lost() {
        for t in ["/rename x", "/rename -", "/context 200k"] {
            let mut s = two();
            s.set.agent = "/none/mi".into();
            s.desk.get_mut("a").unwrap().turns = vec![crate::talk::Turn::user("说了什么", vec![])];
            (s.desk.down, s.desk.ready) = (Some("退出了".into()), false);
            s.area.set(t); s.send();
            assert_eq!((&*s.area.edit.text, s.toast.is_some(), s.desk.asks.len()), (t, true, 0), "{t}");
        }
        // This is said like a message, once it can be.
        let mut s = two();
        s.set.agent = "/none/mi".into();
        (s.desk.down, s.desk.ready) = (Some("退出了".into()), false);
        s.desk.get_mut("a").unwrap().turns = vec![crate::talk::Turn::user("说了什么", vec![])];
        s.desk.get_mut("a").unwrap().stage = Stage::Shut;
        s.area.set("/loop 5m 看"); s.send();
        assert_eq!(s.desk.get("a").unwrap().queue.iter().map(|n| &*n.text).collect::<Vec<_>>(), ["/loop 5m 看"]);
    }
    #[test]
    fn what_works_is_not_deleted() {
        let mut s = two();
        s.desk.get_mut("b").unwrap().busy = Some(Instant::now());
        let says = |s: &App| (s.dialog.is_some(), s.toast.as_ref().map(|t| t.0.clone()), s.picked.len());
        let not = Some("回答进行中，请中断或等待完成".to_owned());
        // One of them is enough, and all stay chosen.
        for v in [vec!["b"], vec!["a", "b"]] {
            let n = v.len();
            (s.picked, s.toast, s.dialog) = (v.into_iter().map(Into::into).collect(), None, None);
            s.delete_all();
            assert_eq!(says(&s), (false, not.clone(), n));
        }
        // It has begun while that was asked.
        s.deletes(vec!["a".into(), "b".into()]);
        assert_eq!((says(&s), s.desk.asks.len()), ((false, not.clone(), 2), 0));
        // So is a subagent that works, but no command in the background.
        s.desk.get_mut("b").unwrap().busy = None;
        for (agent, works, asks) in [(true, true, false), (true, false, true), (false, true, true)] {
            s.desk.runs_job("b", agent, works);
            (s.picked, s.toast, s.dialog) = (vec!["b".into()], None, None);
            s.delete_all();
            assert_eq!(says(&s).0, asks, "{agent} {works}");
        }
    }
    #[test]
    fn the_window_is_held_by_its_top() {
        let (mut s, mut p) = (talks(), Painter::new("sans"));
        s.desk.sessions[0].title = "说了什么".into();
        let shape = s.shape(20.0);
        s.base = s.frame(&mut p, &shape);
        let title = s.rect("title").unwrap();
        let on = |s: &App, x: f32, y: f32| s.on_top(x, y);
        assert!(s.moves());
        // Free room and the title, but no button, and nothing below.
        assert_eq!((on(&s, title[0] + title[2] + 60.0, 20.0), on(&s, title[0] + 5.0, title[1] + 5.0), on(&s, title[0] + title[2] + 60.0, 60.0)), (Grip::Free, Grip::Lent, Grip::No));
        let mut seen = 0;
        for key in ["panel-out", "panel-shut", "fold", "tab-git", "tab-file"] { if let Some(r) = s.rect(key) { seen += 1; assert_eq!(on(&s, r[0] + r[2] / 2.0, r[1] + r[3] / 2.0), Grip::No, "{key}"); } }
        assert!(seen > 0);
    }
    #[test]
    fn a_window_is_set_from_the_field() {
        let mut s = talks();
        let said = |s: &App| s.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        let sends = |s: &mut App, t: &str| { s.toast = None; s.area.set(t); s.send(); (said(s), s.area.edit.text.clone()) };
        let stays = |a: &str, t: &str| (a.to_owned(), t.to_owned());
        assert_eq!(sends(&mut s, "/context 200k"), stays("当前版本的 mi 不支持设置上下文窗口，请更新", "/context 200k"));
        s.desk.can = serde_json::json!({"window": 1});
        for t in ["/context 200 k", "/context 0", "/context 二十万"] { assert_eq!(sends(&mut s, t), stays("用法：/context 200k，或 /context default 恢复默认", t)); }
        // It's there until it has been done.
        assert_eq!(sends(&mut s, "/context 200k "), stays("", "/context 200k "));
        s.desk.news.push(News::Ran { id: "a".into(), typed: "context 200k".into(), said: Err("应为整数".into()) }); s.news();
        assert_eq!((said(&s), &*s.area.edit.text), ("应为整数".into(), "/context 200k "));
        s.desk.news.push(News::Ran { id: "a".into(), typed: "context 200k".into(), said: Ok("上下文窗口 200k".into()) }); s.news();
        assert_eq!((said(&s), &*s.area.edit.text), ("上下文窗口 200k".into(), ""));
        // Something else that's written by then isn't touched.
        s.area.set("别的"); s.desk.news.push(News::Ran { id: "a".into(), typed: "context 200k".into(), said: Ok("x".into()) }); s.news();
        assert_eq!(s.area.edit.text, "别的");
    }
    #[test]
    fn a_title_is_only_new_once_that_is_said() {
        let mut s = talks();
        let said = |s: &App| s.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        for busy in [false, true] {
            s.desk.get_mut("a").unwrap().busy = busy.then(Instant::now);
            for t in ["/rename 新的名字", "/rename -"] {
                s.toast = None; s.area.set(t); s.send();
                assert_eq!((said(&s), &*s.area.edit.text), (String::new(), t));
                // It says no: what was typed is still there. Then it's done.
                s.desk.news.push(News::Ran { id: "a".into(), typed: t[1..].into(), said: Err("上一条消息尚未处理完毕".into()) }); s.news();
                assert_eq!((said(&s), &*s.area.edit.text), ("上一条消息尚未处理完毕".into(), t));
                s.desk.news.push(News::Ran { id: "a".into(), typed: t[1..].into(), said: Ok("好了".into()) }); s.news();
                assert_eq!((said(&s), &*s.area.edit.text), ("好了".into(), ""));
            }
        }
        // Without a title it's asked for.
        s.area.set("/rename"); s.send();
        assert!(matches!(&s.dialog, Some(Dialog::Rename(id)) if id == "a") && s.area.edit.text.is_empty());
    }
    #[test]
    fn commands_while_an_answer_goes_on() {
        let said = |s: &App| s.toast.as_ref().map(|t| t.0.clone()).unwrap_or_default();
        let sends = |s: &mut App, t: &str, how: fn(&mut App)| { (s.toast, s.dialog, s.menu) = (None, None, None); s.area.set(t); how(s); (said(s), s.area.edit.text.clone()) };
        // Enter and the button, and Ctrl+Enter, which only stops what runs if something is to be said.
        for how in [App::send as fn(&mut App), App::hurry] {
            let mut s = talks();
            s.desk.says = true;
            let mut t = crate::talk::Turn::user("说了什么", vec![]);
            t.id = Some(1);
            let step = crate::talk::Step { id: "c".into(), kind: crate::talk::Kind::Command, title: "等三十秒".into(), told: true, about: String::new(), command: "sleep 30".into(), text: String::new(), pics: vec![], state: crate::talk::State::Runs, since: None, took: None, open: false, job: String::new(), back: false };
            t.parts = vec![crate::talk::Part::Steps { v: vec![step], open: None, span: (0.0, 0.0) }];
            let of = s.desk.get_mut("a").unwrap();
            (of.busy, of.turns) = (Some(Instant::now()), vec![t]);
            assert!(of.runs());
            for t in ["/undo", "/rewind", "/redo", "/edit", "/clear", "/reset", "/compact", "/compact 只留结论"] {
                let name = t.split(' ').next().unwrap();
                assert_eq!(sends(&mut s, t, how), (format!("回答进行中，不能使用 {name}，请中断或等待完成"), t.into()));
            }
            assert_eq!(sends(&mut s, "/delete", how), ("回答进行中，请先中断再删除当前会话".into(), "/delete".into()));
            assert!(s.dialog.is_none() && s.edit.is_none());
            // What only looks like one is said.
            assert_eq!(sends(&mut s, "/没有", how).1, "");
            // The others do what they do.
            for t in ["/status", "/model", "/context", "/preset", "/help", "/stop", "/jump", "/config", "/export", "/sessions"] { assert_eq!(sends(&mut s, t, how).1, "", "{t}"); s.page = Page::Talk; }
            assert_eq!(sends(&mut s, "/foo", how), ("命令不存在".into(), "/foo".into()));
            // Not one of them was said, and what runs goes on.
            let of = s.desk.get("a").unwrap();
            assert_eq!((of.handed.iter().map(|h| &*h.note.text).collect::<Vec<_>>(), of.queue.len(), of.busy.is_some()), (vec!["/没有"], 0, true));
            // From a button nobody has typed anything.
            (s.toast, s.dialog) = (None, None);
            let key = of.turns[0].key;
            s.area.set("写到一半");
            s.anew(key, Act::Undo);
            assert_eq!((said(&s), &*s.area.edit.text), ("回答进行中，请中断或等待完成".into(), "写到一半"));
            // With something only in the background all of them are there.
            let of = s.desk.get_mut("a").unwrap();
            (of.busy, of.jobs) = (None, 1);
            of.handed.clear();
            assert_eq!(sends(&mut s, "/edit", how), (String::new(), "说了什么".into()));
            s.unedit();
            sends(&mut s, "/delete", how);
            assert!(matches!(s.dialog, Some(Dialog::Delete(_))));
        }
    }
    #[test]
    fn a_loop_does_not_wait_for_the_turn() {
        let mut s = talks();
        s.desk.get_mut("a").unwrap().busy = Some(Instant::now());
        let waits = |s: &App| s.desk.get("a").unwrap().queue.len();
        s.area.set("/loop off"); s.send();
        assert_eq!((waits(&s), &*s.area.edit.text), (1, ""));
        // With one that can, it's there until mi says what came of it.
        s.desk.can = serde_json::json!({"loop": 3});
        for t in ["/loop off", "/loop 5m 看一眼"] { s.area.set(t); s.send(); assert_eq!((waits(&s), &*s.area.edit.text), (1, t)); }
    }
    #[test]
    fn a_command_that_takes_nothing_is_none_with_something_after_it() {
        let mut s = talks();
        for t in ["/help 是做什么的", "/status x", "/undo 是什么意思", "/copy 一下", "/export 到哪里", "/exit now", "/delete 这个", "/stop 是做什么的", "/clear 是什么", "/config x", "/你好", "/foo 是什么意思", "/usr/bin 里有什么", "/review", "/rewind x"] { assert!(matches!(s.command(t), Ran::Theirs), "{t}"); }
        assert!(!s.quits && s.dialog.is_none() && s.exports.is_none() && s.toast.is_none());
        assert!(matches!(s.command("/foo"), Ran::No));
        for t in ["/help", "/rename 新的名字", "/sessions 一", "/status "] { assert!(matches!(s.command(t), Ran::Yes), "{t}"); }
        // On the way to a first message too, and while one is answered.
        s.desk.get_mut("a").unwrap().busy = Some(Instant::now());
        assert!(matches!(s.command("/clear 是什么"), Ran::Theirs) && matches!(s.command("/clear"), Ran::Yes));
        s.desk.now = None;
        assert!(matches!(s.command("/undo 是什么意思"), Ran::Theirs));
    }
}
