//! The guide in the window: it covers all of it, and shows one step after the other. What the steps are and what's asked of mi is in `crate::guide`.

use qingqi::el::{self, Cut, col, field, row, text};
use serde_json::Value;

use super::settings::fade_in;
use super::*;
use crate::bend::mark;
use crate::guide::{Ask, At, Guide, Out, Pick, Press, STEPS, Step, Vendor, View, load};
use crate::look::a;
use crate::settings::APIS;
use crate::signs::Sign;
use crate::words::known;

/// How wide it is, where there's room for that, and how much there is beside it at least. What's lit is so much wider than what's written there.
const WIDE: f32 = 480.0;
const OUT: f32 = 18.0;
const IN: f32 = 10.0;
/// By this name it's known that something has its own room for that.
const LISTED: &str = "wide";
/// How high the list of models is at most.
const LIST: f32 = 264.0;
/// How mi is installed.
const INSTALL: &str = "yay -S mi-agent";
const UPDATE: &str = "yay -Syu mi-agent";
/// The same for any system, and it updates too.
const SCRIPT: &str = "curl -fsSL https://shorin.xyz/misetup | sh";
const FIND: &str = zh!("按名称或编号搜索");
/// Why a test went wrong, and what's said of the chosen model.
const WHY: &str = "guide-why";
const FACTS: &str = "guide-facts";
/// Which model this is among those in sight.
const MODEL: &str = "gm-";

impl App {
    pub(super) fn in_guide(&self) -> bool { matches!(self.dialog, Some(Dialog::Guide)) && self.guide.is_some() }
    pub(super) fn guide_line(&mut self) -> Option<&mut TextEdit> { let g = self.guide.as_mut()?; if g.is_testing() || g.ends { return None; } g.edits.get_mut(&g.typed?) }
    /// Text of several lines that's written in, wherever that is.
    pub(super) fn long(&mut self) -> Option<&mut Area> { if self.in_guide() { let g = self.guide.as_mut().filter(|g| !g.works())?; let at = g.typed?; g.areas.get_mut(&at) } else { self.sets_area() } }
    /// Text of several lines was written there.
    pub(super) fn guide_wrote(&mut self) { if self.in_guide() && let Some(g) = &mut self.guide { g.wrote(); } }
    /// Why it has to be there: there's no mi, or an old one, or no model. What mi couldn't read has to be put right first.
    fn guide_why(&self) -> Option<Step> {
        if self.desk.missing || self.desk.old { return Some(Step::Install); }
        (self.desk.ready && !self.desk.unmoved && self.is_bare() && Guide::can(&self.desk.can) && self.desk.knows && self.desk.broken.is_none()).then_some(Step::Model)
    }
    /// There's no model that could be used. If only none was chosen yet, that's done where a message is written.
    pub fn is_bare(&self) -> bool { self.desk.bare }
    /// There are models, and the guide was broken off before one was chosen: then it goes on where it was.
    fn is_half_way(&mut self) -> bool {
        if self.desk.bare || !self.desk.unset || !self.desk.ready || !Guide::can(&self.desk.can) { return false; }
        let saves = self.saves;
        *self.guide_left.get_or_insert_with(|| saves && load().is_some_and(|v| Guide::goes_on(&v)))
    }
    /// Somebody else may have chosen one while nobody looked.
    pub(super) fn guide_again(&mut self) { if self.guide.is_none() && self.sets.is_none() && self.desk.ready && self.is_bare() && self.is_home() && !self.desk.is_looking() { self.desk.look_again(); let (d, p) = self.at_home(); self.desk.begin(&d, &p); } }
    /// What's shown instead of a conversation has a button that leads here.
    pub fn is_guided(&self) -> bool { self.guide_why().is_some() }

    // ---------- It comes and goes ----------

    /// What has to be there before it's laid out. It opens by itself once it's needed, but only if it wasn't closed.
    pub(super) fn guide_ready(&mut self) {
        let why = self.guide_why();
        if let Some(g) = &self.guide {
            if self.dialog.is_none() { self.dialog = Some(Dialog::Guide); }
            if g.step == Step::Install {
                // mi is there by now, and maybe there's nothing more to do.
                if why == Some(Step::Model) { self.guide = None; self.guide_open(); } else if why.is_none() && (self.desk.down.is_some() || self.desk.unmoved || self.desk.fresh.is_some()) { self.guide_hide(); }
            } else if self.desk.unmoved || self.desk.down.is_some() { self.guide_hide(); }
        } else if !self.guide_off && !self.desk.is_looking() && self.dialog.is_none() && self.sets.is_none() && self.is_home() && self.page == Page::Talk && (why.is_some() || self.is_half_way()) { self.guide_open(); }
        let on = self.focused && self.in_guide() && self.menu.is_none();
        let Some(g) = &mut self.guide else { return };
        if std::mem::take(&mut g.moved) { self.guide_turn.put(g.way); self.guide_turn.go(0.0); g.way = 0.0; self.guide_first(); }
        let Some(g) = &mut self.guide else { return };
        let still = g.works();
        if g.step == Step::User { g.areas.entry(At::About).or_default(); }
        for (at, e) in &mut g.edits { e.focused = on && !still && g.typed == Some(*at); }
        for (at, e) in &mut g.areas { e.edit.focused = on && !still && g.typed == Some(*at); }
    }
    fn guide_open(&mut self) {
        let none = self.desk.missing || self.desk.old;
        let bare = self.is_bare() || none;
        let mut left = None;
        if let Some(mut v) = load().filter(|_| self.saves) {
            left = Guide::left(&v, bare);
            // It isn't closed any more.
            if left.is_some() && v["shut"] == true { v["shut"] = false.into(); let _ = crate::guide::save(&v); }
        }
        let on_disk = left.is_some();
        let mut g = left.unwrap_or_else(|| Guide::new(!bare));
        g.on_disk = on_disk;
        if none { (g.step, g.view) = (Step::Install, View::List); } else { g.read(); }
        (self.menu, self.picker, self.over_side, self.panel.over, self.peek, self.peek_at) = (None, None, false, false, false, None);
        (self.guide, self.dialog, self.guide_off) = (Some(Box::new(g)), Some(Dialog::Guide), false);
        self.guide_ask();
    }
    /// What was written is there again the next time.
    pub(super) fn guide_keep(&mut self) {
        let Some(g) = self.guide.as_ref().filter(|g| self.saves && g.step != Step::Install && !g.done) else { return };
        // Where nothing was changed there's nothing to go on with. Another window may have left something.
        let (what, was) = (g.is_touched().then(|| g.draft()), g.on_disk);
        if let Some(g) = &mut self.guide { (g.touched, g.on_disk) = (None, what.is_some()); }
        match what { Some(v) => if let Err(e) = crate::guide::save(&v) { self.tell(tr!("无法保存：{}", e)); }, None => if was { crate::guide::forget(); } }
    }
    fn guide_hide(&mut self) {
        self.guide_stop();
        self.guide_keep();
        (self.guide, self.dialog, self.menu, self.focus, self.guide_left) = (None, None, None, Focus::Say, None);
    }
    fn guide_stop(&mut self) { if let Some(g) = &mut self.guide { for n in g.stop() { self.desk.never_mind(n); } } }
    /// All is written. What's said next is said in a new session that goes by it.
    fn guide_end(&mut self) {
        if self.saves { crate::guide::forget(); }
        (self.guide, self.dialog, self.menu) = (None, None, None);
        self.desk.relearn();
        self.desk.renew();
        (self.desk.bare, self.desk.unset, self.preset) = (false, false, String::new());
        self.go_home(None);
    }
    /// Asks mi what's wanted.
    fn guide_ask(&mut self) {
        let Some(g) = &mut self.guide else { return };
        while !g.wants.is_empty() { for (a, m, v) in std::mem::take(&mut g.wants) { match self.desk.config(m, v) { Some(n) => { g.asked.insert(n, (a, Instant::now())); } None => g.unasked(a) } } }
        if g.done { self.guide_end(); }
    }
    /// Whether that was for the guide.
    pub(super) fn guide_came(&mut self, n: u64, r: &mut Option<Result<Value, crate::acp::Fault>>) {
        let Some(g) = &mut self.guide else { return };
        if !g.asked.contains_key(&n) { return; }
        let (was, drops, Some(r)) = (g.step, g.drops(), r.take()) else { return };
        g.take(n, r);
        // The button for it is gone with it.
        let gone = drops && !g.drops();
        let keeps = g.step != was || g.moved;
        // What's first may be another one now.
        if gone { self.guide_first(); self.guide_keep(); }
        else if !g.ring && g.typed.is_none() && g.view == View::List && !keeps { self.guide_first(); }
        self.guide_ask();
        if keeps { self.guide_keep(); }
    }

    // ---------- Presses ----------

    pub(super) fn guide_act(&mut self, a: Press, w: &mut Window) {
        if a == Press::Open {
            if self.in_sets() { self.sets_close(); if self.in_sets() { return; } }
            // By now there may be a model. If there's still none, it opens once that's known.
            if self.desk.ready && self.is_bare() { self.guide_off = false; self.desk.look_again(); return self.go_home(None); }
            return self.guide_open();
        }
        if a == Press::File { return self.mi_file(); }
        let Some(g) = &mut self.guide else { return };
        let was = (g.step, g.view);
        match a {
            Press::Open | Press::File => {}
            Press::Shut if g.told => g.done = true,
            Press::Shut => {
                g.shut = true;
                self.guide_off = true; self.guide_hide();
                // One that was tried may be used by now.
                return self.guide_again();
            }
            Press::Go(s) => if g.reaches(s) { g.go(s); },
            Press::Back => if !g.works() { g.back(); },
            Press::Next if g.step == Step::Install => return self.launch(),
            Press::Next => g.next(),
            Press::Field(at) => g.begin(at),
            Press::Clear(at) => { g.put(at, ""); g.begin(at); g.wrote(); }
            Press::Vendor(id) => if let Some(v) = (if g.view == View::More { g.catalogued() } else { g.listed() }).into_iter().find(|v| v.id == id) { g.choose(v); },
            Press::More => { g.turn(View::More, 1.0); g.read_catalog(false); }
            Press::Own => g.own(),
            Press::Apis if g.works() => {}
            Press::Apis => {
                let (rows, key) = (APIS.iter().enumerate().map(|(i, a)| Row::Do(menu::Entry { label: tr_api(a.1).into(), sign: None, key: String::new(), tick: Some(i == g.api), bad: false, off: false, cmd: Cmd::Guide(Press::Api(i)) })).collect(), "guide-api");
                let wide = self.rect(key).map_or(0.0, |r| r[2]);
                self.drop(key, Side::Below, rows);
                if let Some(m) = &mut self.menu { m.least = wide; }
                return;
            }
            Press::Api(n) => g.set_api(n),
            Press::Eye => { g.eye = !g.eye; g.begin(At::Key); }
            Press::Test => g.test(true),
            Press::Keep => g.test(false),
            Press::Stop => { self.guide_stop(); if let Some(g) = &mut self.guide { g.moved = true; } }
            Press::Drop(id) => g.take_away(&id),
            Press::Model(m) => (g.chosen, g.shows) = (Some(m), true),
            Press::Preset(p) => g.pick = p,
            Press::Features(p) => { g.looks = p; g.turn(View::Features, 1.0); }
            Press::Has(f) => if !g.off.remove(&f) { g.off.insert(f); },
            Press::Catalog => g.read_catalog(true),
            Press::Copy(any) => { w.copy_text(if any { SCRIPT } else if self.desk.old { UPDATE } else { INSTALL }); self.tell(tr("已复制")); }
        }
        self.guide_ask();
        if self.guide.as_ref().is_some_and(|g| (g.step, g.view) != was) { self.guide_keep(); }
    }
    /// A press on something there. True if nothing else is to be made of it.
    pub(super) fn guide_down(&mut self, key: &str, a: Option<&Do>, (x, y): (f32, f32), clicks: u32, extend: bool) -> bool {
        let Some(g) = &mut self.guide else { return false };
        g.ring = false;
        let Some(Do::Guide(Press::Field(at))) = a else {
            if !matches!(a, None | Some(Do::Nothing)) { g.focus = key.into(); }
            // What's chosen in the list goes with what's looked for there.
            if g.typed != Some(At::Seek) || !key.starts_with(MODEL) { g.typed = None; }
            return false;
        };
        if g.works() { return true; }
        let at = *at;
        if g.typed != Some(at) { g.begin(at); }
        if g.areas.contains_key(&at) { self.held = Some(Held::SetArea); self.queue.push(In::Down { x, y, clicks, extend }); return true; }
        let Some(e) = g.edits.get_mut(&at) else { return true };
        if let Some(b) = self.over.find(&|e| e.key == at.key() + "-text").map(|f| f.byte_at(e, x)) { if clicks > 1 { e.set_selection(0, usize::MAX); } else { e.go(b, extend); } }
        self.held = Some(Held::Set);
        true
    }
    pub(super) fn guide_drag(&mut self, x: f32) {
        let Some(g) = &mut self.guide else { return };
        let Some(at) = g.typed else { return };
        if let Some(e) = g.edits.get_mut(&at) && let Some(b) = self.over.find(&|e| e.key == at.key() + "-text").map(|f| f.byte_at(e, x)) { e.go(b, true); }
    }
    pub(super) fn guide_wheel(&mut self, (x, y): (f32, f32), dy: f32, wheel: bool, end: bool) {
        let Some(g) = &mut self.guide else { return };
        let on = |k: &str| self.over.find(&|e| e.key == k).is_some_and(|e| { let r = e.rect; x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3] });
        if let Some((_, a)) = g.areas.iter_mut().find(|(at, a)| a.scroll.most() > 0.0 && on(&(at.key() + "-area"))) { return a.scroll.wheel(dy, wheel, end); }
        if g.list.most() > 0.0 && on("guide-models") { g.list.wheel(dy, wheel, end); } else { g.scroll.wheel(dy, wheel, end); }
    }

    // ---------- Keys ----------

    /// All that can be pressed there, from the first to the last. The list of models is one.
    fn guide_stops(&self) -> Vec<(String, Do)> {
        fn into(e: &El, v: &mut Vec<(String, Do)>) { if let Some(a) = e.action.as_ref().filter(|a| matches!(a, Do::Guide(_)) && !e.key.starts_with("clear-")) { v.push((e.key.clone(), a.clone())); } for k in &e.kids { into(k, v); } }
        let mut v = vec![];
        if let Some(e) = self.over.find(&|e| e.key == "dialog") { into(e, &mut v); }
        // One goes on more often than back.
        if let Some(i) = v.iter().position(|o| o.0 == "guide-prev") && v.get(i + 1).is_some_and(|o| o.0 == "guide-next") { v.swap(i, i + 1); }
        let on = self.guide.as_ref().and_then(|g| g.chosen.as_ref()).map(|c| format!("{MODEL}{c}"));
        let first = v.iter().position(|o| o.0.starts_with(MODEL));
        let mut i = 0;
        v.retain(|o| { i += 1; !o.0.starts_with(MODEL) || if on.is_some() { on.as_ref() == Some(&o.0) } else { first == Some(i - 1) } });
        v
    }
    fn guide_step(&mut self, by: isize, tab: bool) {
        let mut v = self.guide_stops();
        // What's at the end of a line is passed over with the arrows.
        if !tab { v.retain(|o| !matches!(o.0.as_str(), "guide-eye" | "guide-features" | "guide-features-usual")); }
        let Some(g) = &mut self.guide else { return };
        // Where one is can't be seen yet, so it's shown first.
        if !g.ring && g.focus.starts_with("gv-") && v.iter().any(|o| o.0 == g.focus) { (g.ring, g.seek) = (true, true); return; }
        if v.is_empty() { return; }
        let n = v.len() as isize;
        let Some(i) = v.iter().position(|o| o.0 == g.focus) else { g.ring = true; return self.guide_first() };
        let (k, a) = &v[(i as isize + by).rem_euclid(n) as usize];
        g.typed = None;
        if let Do::Guide(Press::Field(at)) = a { g.begin(*at); }
        (g.focus, g.ring, g.seek) = (k.clone(), true, true);
    }
    /// What the keys do as one comes to a page: what's to be done there first.
    fn guide_first(&mut self) {
        let Some(g) = &mut self.guide else { return };
        if g.wrong.is_some() && g.typed.is_some() { return; }
        g.typed = None;
        let model = |g: &Guide| g.chosen.as_ref().map(|c| format!("{MODEL}{c}"));
        let to = match (g.step, g.view) {
            (Step::Model, View::List) => match &g.vendor { Some(v) if v.own => "gv-own".into(), Some(v) if g.listed().iter().any(|l| l.id == v.id) => format!("gv-{}", v.id), Some(_) => "gv-more".into(), None => g.listed().first().map_or(String::new(), |v| format!("gv-{}", v.id)) },
            (_, View::More) => return g.begin(At::Find),
            (_, View::Form) if g.lists() => if g.is_long() { return g.begin(At::Seek) } else { model(g).unwrap_or("guide-test".into()) },
            (_, View::Form) => return g.begin(if g.has_api() && g.vendor.as_ref().is_some_and(|v| v.own) && g.text(At::Id).is_empty() { At::Id } else if g.is_placed() && g.text(At::Url).is_empty() { At::Url } else if g.names { At::Model } else { At::Key }),
            (_, View::Features) => "guide-back".into(),
            (_, View::New) => return g.begin(At::Called),
            (Step::Prompt, _) => return g.begin(At::Prompt),
            (Step::User, _) => return g.begin(At::User),
            (Step::Preset, _) => pick_key(g.pick).into(),
            (Step::Install | Step::Done, _) => "guide-next".into(),
        };
        g.focus = to;
    }
    pub(super) fn guide_key(&mut self, k: Key, m: Mods, p: &mut Painter, w: &mut Window) {
        let Some(g) = &mut self.guide else { return };
        if g.ends { return; }
        if g.is_testing() { if k == Key::Escape { self.guide_act(Press::Stop, w); } return; }
        let back = |g: &Guide| if g.has_back() && g.step != Step::Install { Press::Back } else { Press::Shut };
        match (&k, m.ctrl) {
            (Key::Tab, _) => return self.guide_step(if m.shift { -1 } else { 1 }, true),
            (Key::Enter, true) | (Key::Command('s'), _) => { g.ring = true; return self.guide_act(Press::Next, w); }
            (Key::PageUp | Key::PageDown, _) if g.typed.is_none_or(|t| !g.areas.contains_key(&t)) => { let s = if g.lists() && g.is_long() { &mut g.list } else { &mut g.scroll }; let at = s.at + s.view * if k == Key::PageUp { -0.85 } else { 0.85 }; return s.to(at); }
            _ => {}
        }
        let lists = g.typed == Some(At::Seek) || g.focus.starts_with(MODEL);
        if lists && matches!(k, Key::Up | Key::Down) {
            let down = k == Key::Down;
            if g.next_model(if down { 1 } else { -1 }) { if g.typed.is_none() { g.focus = format!("{MODEL}{}", g.chosen.as_deref().unwrap_or_default()); } g.ring = true; return self.guide_see(); }
            return if g.typed.is_some() && !down { self.guide_step(-1, false) } else { if g.typed.take().is_some() && let Some(c) = &g.chosen { g.focus = format!("{MODEL}{c}"); } self.guide_step(if down { 1 } else { -1 }, false) };
        }
        if g.typed == Some(At::Seek) && k == Key::Enter && g.found().is_empty() { return; }
        if lists && k == Key::Enter && g.is_ready() { g.ring = true; return self.guide_act(Press::Next, w); }
        if let Some(at) = g.typed {
            let area = g.areas.contains_key(&at);
            match k {
                Key::Enter if area => { if let Some(a) = g.areas.get_mut(&at) { a.typed("\n"); } g.wrote(); return; }
                Key::Enter => {
                    g.ring = true;
                    return match at {
                        At::Find => if let Some(v) = g.catalogued().first() { let id = v.id.clone(); self.guide_act(Press::Vendor(id), w); },
                        At::Key | At::Model => self.guide_act(Press::Test, w),
                        _ => self.guide_step(1, false),
                    };
                }
                Key::Escape if area => { (g.typed, g.ring) = (None, true); return; }
                Key::Escape if matches!(at, At::Find | At::Seek) && !g.text(at).is_empty() => return self.guide_act(Press::Clear(at), w),
                Key::Escape => { let b = back(g); return self.guide_act(b, w); }
                Key::Up | Key::Down if !area => return self.guide_step(if k == Key::Up { -1 } else { 1 }, false),
                Key::Text(t) => return self.write(&t, true),
                _ => {}
            }
            let did = if let Some(a) = g.areas.get_mut(&at) { a.press(p, &k, m) } else if let Some(e) = g.edits.get_mut(&at) { e.press(&k, m) } else { return };
            match did { Did::Copy(t) => w.copy_text(&t), Did::Cut(t) => { w.copy_text(&t); g.wrote(); } Did::Paste => self.paste(w), Did::Typed => g.wrote(), _ => {} }
            return;
        }
        let card = g.focus.starts_with("gp-");
        match k {
            Key::Escape => { let b = back(g); self.guide_act(b, w); }
            Key::Up => self.guide_step(-1, false),
            Key::Down => self.guide_step(1, false),
            // The first is where one begins, and the last closes it all.
            Key::Home | Key::End => { let v = self.guide_stops(); let to = if k == Key::Home { 0 } else { v.len().saturating_sub(2) }; if let (Some(g), Some(o)) = (&mut self.guide, v.get(to)) { (g.focus, g.ring, g.seek) = (o.0.clone(), true, true); } }
            Key::Text(t) if t == " " && g.focus == pick_key(Pick::Full) => self.guide_act(Press::Features(Pick::Full), w),
            Key::Text(t) if t == " " && g.focus == pick_key(Pick::Usual) && g.usual_tree.is_some() => self.guide_act(Press::Features(Pick::Usual), w),
            Key::Enter | Key::Text(_) if k == Key::Enter || k == Key::Text(" ".into()) => {
                let on = self.guide_stops().into_iter().find(|o| self.guide.as_ref().is_some_and(|g| g.focus == o.0));
                if let Some(g) = &mut self.guide { g.ring = true; }
                // What was chosen with this key is meant.
                if let Some((_, a)) = on { self.act(a, w); if card && k == Key::Enter { self.guide_act(Press::Next, w); } }
            }
            Key::Text(t) if lists && g.is_long() => { g.begin(At::Seek); self.write(&t, true); }
            _ => {}
        }
    }
    /// Has the chosen model where it can be seen.
    fn guide_see(&mut self) { let h = self.look.h32; if let Some(g) = &mut self.guide && let Some(i) = g.found().iter().position(|m| Some(&*m.id) == g.chosen.as_deref()) { g.list.show(i as f32 * h, h, h); } }

    // ---------- How it looks ----------

    pub fn guide_view(&self, sh: &Shape) -> El {
        let Some(g) = &self.guide else { return col() };
        let (l, t) = (&self.look, &self.tone);
        let w = WIDE.min(sh.w - 2.0 * OUT);
        let out = if sh.w > w + 2.0 * (OUT + 8.0) { OUT + 8.0 } else { OUT };
        // It comes from the side.
        let aside = (out - IN) * self.guide_turn.now();
        let steps = STEPS.iter().filter(|s| s.0 != Step::Install || g.step == Step::Install).map(|(s, name)| {
            let (on, past) = (*s == g.step, *s < g.step);
            let e = col().key(format!("gs-{s:?}")).label(tr(name)).grow(1.0).w(0.0).px(2.0).pt(8.0).pb(6.0).gap(7.0).radius(l.r6).child(el::el().w_full().h(4.0).radius(2.0).fill(if on { t.accent } else if past { a(t.ink, 0.5) } else { t.used })).child(self.small(tr(name), if on { t.ink } else { t.faint }).w_full());
            if !on && g.reaches(*s) { e.hover(t.over).on_press(Do::Guide(Press::Go(*s))) } else { e }
        });
        let body = match (g.step, g.view) {
            (Step::Install, _) => self.guide_install(),
            (_, View::More) => self.guide_more(g),
            (Step::Model, View::Form) => self.guide_form(g, w),
            (Step::Model, _) => self.guide_vendors(g),
            (Step::Prompt, _) => vec![self.guide_title(tr("AI 提示词"), tr("提示词是每次对话开头交给 AI 的一段话，AI 会按照其中的要求工作。你可以写下希望 AI 遵守的规则，也可以跳过这一步。")), self.guide_area(g, At::Prompt, 190.0)],
            (Step::User, _) => vec![
                self.guide_title(tr("用户身份"), tr("AI 会参考这些信息回答。你可以只填写其中几项，也可以跳过。")),
                col().w_full().gap(8.0).child(self.guide_row(g, tr("用户名称"), At::User, tr("例如：小林"))).child(self.guide_row(g, tr("期望回复语言"), At::Reply, tr("不设"))).child(row().w_full().gap(8.0).child(row().h(l.h32).w(self.set_names()).center_y().child(self.t(tr("具体描述"), t.dim))).child(self.guide_area(g, At::About, 110.0).grow(1.0))),
            ],
            (Step::Preset, View::Features) => self.guide_features(g),
            (Step::Preset, View::New) => self.guide_new(g),
            (Step::Preset, _) => self.guide_presets(g),
            (Step::Done, _) => {
                let mut v = vec![self.guide_title(tr("完成"), &format!("{}  {} · {}  {}", tr("模型"), shown(&g.default()), tr("预设"), g.picked())), self.guide_note(tr("对话时输入 / 打开命令列表，/help 查看全部按键"))];
                v.extend(g.told.then(|| self.guide_note(&tr!("已在别处修改，未覆盖：{}", g.kept.iter().map(|k| tr(k)).collect::<Vec<_>>().join(tr("、"))))));
                let unused = g.unused();
                if !unused.is_empty() {
                    let mut e = col().w_full().gap(6.0);
                    for id in &unused {
                        let b = if g.is_dropping(id) { row().h(l.h32).px(12.0).gap(7.0).radius(l.r10).center_y().fill(t.soft).child(self.spin(14.0)).child(self.t(tr("正在删除"), t.dim)) } else { self.guide_button(tr("删除"), &format!("gd-{id}"), false, Press::Drop(id.clone())) };
                        e = e.child(row().w_full().gap(8.0).center_y().child(text(tr!("未设为默认的供应商：{}", id), l.t3, t.ink).cut(Cut::Wrap(2)).grow(1.0)).child(b));
                    }
                    v.push(e.child(self.guide_note(tr("删除供应商时，已保存的密钥会一起删除，无法恢复。"))));
                }
                v.extend(g.bad.get("drop").map(|e| self.guide_bad(e.as_str())));
                // mi says that itself of a file.
                v.extend(g.stuck.as_ref().map(|e| self.guide_bad(not_saved(e))));
                v
            }
        };
        // mi goes on without these lines, and they may be why something's missing here.
        let ignored = (g.step != Step::Install && !self.desk.ignored.is_empty()).then(|| self.guide_bad(self.desk.ignored.iter().map(|f| known(f)).collect::<Vec<_>>().join("\n")));
        let lists = g.bad.get("lists").filter(|_| g.step != Step::Install && g.view != View::More).map(|e| self.guide_bad(e.as_str()));
        let page = col().key("guide-page").w_full().grow(1.0).pl(out - IN + aside).pr(out - IN - aside).pt(22.0).pb(12.0).gap(14.0).scroll(g.scroll.at).children(ignored.into_iter().chain(body).chain(lists).map(|e| if e.key == LISTED { e } else { self.guide_in(e) }));
        let all = col().w(w + 2.0 * out).h(sh.h).pt(44.0).pb(22.0).child(row().w_full().px(out).gap(8.0).children(steps)).child(page).child(self.guide_foot(g, out));
        col().key("dialog").size(sh.w, sh.h).center_x().fill(t.view).on_press(Do::Nothing).child(all).child(row().pin(None, Some(12.0), Some(12.0), None).child(self.button(Sign::Close, l.h32, l.r10, 14.0, "guide-shut", if g.has_back() && g.step != Step::Install { tr("稍后继续") } else { tr("稍后继续（Esc）") }, Do::Guide(Press::Shut))))
    }
    fn guide_foot(&self, g: &Guide, out: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let busy = |s: &str| -> El { row().h(l.h36).px(14.0).gap(7.0).radius(l.r10).center_y().fill(t.soft).child(self.spin(14.0)).child(self.t(s, t.dim)) };
        let filled = [At::User, At::Reply, At::About].iter().any(|a| !g.text(*a).is_empty());
        let only = |e: El| row().w_full().px(out).pt(12.0).child(el::el().grow(1.0)).child(e);
        let next = match (g.step, g.view) {
            (Step::Install, _) if self.desk.down.is_none() => return only(busy(tr("正在查找"))),
            (Step::Install, _) => Some(tr("重试")),
            (_, View::Features | View::More) | (Step::Model, View::List) => None,
            (Step::Prompt, _) if g.text(At::Prompt).is_empty() => Some(tr("跳过")),
            (Step::User, _) if !filled => Some(tr("跳过")),
            (Step::Done, _) if g.ends => return only(busy(tr("正在保存"))),
            (Step::Done, _) => Some(tr("开始对话")),
            _ => Some(tr("下一步")),
        }.map(|s| if g.may_go() { self.main(s, "guide-next", Do::Guide(Press::Next)) } else { row().h(l.h36).px(14.0).radius(l.r10).center_y().label(s).fill(t.soft).child(self.t(s, t.faint)) });
        let back = (g.has_back() && g.step != Step::Install && !g.works()).then(|| self.plain(tr("上一步"), None, "guide-prev", Do::Guide(Press::Back)));
        row().w_full().px(out).pt(12.0).children(back).child(el::el().grow(1.0).h(l.h36)).children(next)
    }
    fn guide_title(&self, title: &str, about: &str) -> El { let (l, t) = (&self.look, &self.tone); col().w_full().gap(4.0).child(text(title, l.t1, t.ink).bold().cut(Cut::Wrap(3)).w_full()).child(text(close(about), l.t3, t.dim).cut(Cut::Wrap(8)).line(l.t3 * 1.55).w_full()) }
    /// What's on top of something that was opened from a list, and what's to be done there.
    fn guide_top(&self, title: &str, hint: &str, about: &str) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = col().w_full().gap(4.0).child(row().w_full().gap(4.0).center_y().child(row().w(20.0).child(el::el().pin(Some(-8.0), Some(-14.0), None, None).size(28.0, 28.0).child(self.button(Sign::Left, 28.0, l.r6 + 2.0, 13.0, "guide-back", hint, Do::Guide(Press::Back))))).child(text(title, l.t2, t.ink).bold().cut(Cut::End).grow(1.0)));
        if about.is_empty() { e } else { e.child(text(close(about), l.t3, t.dim).cut(Cut::Wrap(8)).line(l.t3 * 1.55).w_full()) }
    }
    fn guide_note(&self, s: &str) -> El { text(close(s), self.look.t4, self.tone.dim).cut(Cut::Wrap(6)).line(self.look.t4 * 1.5).w_full() }
    fn guide_bad(&self, s: impl Into<String>) -> El { text(s, self.look.t4, self.tone.bad).cut(Cut::Wrap(8)).line(self.look.t4 * 1.5).w_full() }
    fn guide_install(&self) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let old = self.desk.old;
        let mut v = vec![if old { self.guide_title(tr("mi 版本过旧"), tr("桌面版需要较新的 mi。请更新后重试。")) } else { self.guide_title(tr("未找到 mi"), tr("桌面版通过 mi 与模型对话。请安装后重试。")) }];
        // There may be something else with its name.
        v.extend(self.desk.down.as_deref().filter(|d| !old && *d != tr!("未找到程序 {}", "mi")).map(|d| self.guide_bad(known(d))));
        let way = |about: &str, how: &'static str, any: bool| col().w_full().gap(6.0).child(self.guide_note(about)).child(row().w_full().h(44.0).pl(14.0).pr(8.0).gap(8.0).radius(l.r10).center_y().fill(t.code).child(text(how, l.t3, t.ink).mono().cut(Cut::End).grow(1.0)).child(self.button(Sign::Copy, 28.0, l.r6 + 2.0, 15.0, if any { "guide-copy-any" } else { "guide-copy" }, tr("复制命令"), Do::Guide(Press::Copy(any)))));
        v.push(way(if old { tr("Arch Linux：更新 AUR 包 mi-agent") } else { tr("Arch Linux：从 AUR 安装 mi-agent") }, if old { UPDATE } else { INSTALL }, false));
        v.push(way(if old { tr("其他发行版：用安装脚本更新") } else { tr("其他发行版：用安装脚本安装") }, SCRIPT, true));
        if !old { v.push(self.guide_note(tr("已安装在其他位置时，在桌面版配置文件中用 agent 指定路径。"))); }
        v
    }
    /// A line that leads to what can be written about one.
    fn guide_way(&self, g: &Guide, key: String, name: &str, v: Option<&Vendor>, act: Press) -> El {
        let (l, t) = (&self.look, &self.tone);
        row().key(key).label(name).w_full().h(l.h32).px(IN).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Guide(act)).child(self.t(name, t.ink).grow(1.0)).children(v.filter(|v| g.has_key(v)).map(|_| self.small(tr("已找到密钥"), t.dim))).child(self.sign(Sign::Right, 12.0, t.faint))
    }
    fn guide_in(&self, e: El) -> El { col().w_full().px(IN).child(e) }
    fn guide_list(&self, v: Vec<El>) -> El { col().key(LISTED).w_full().children(v) }
    fn guide_vendors(&self, g: &Guide) -> Vec<El> {
        let mut v: Vec<El> = g.listed().iter().map(|v| self.guide_way(g, format!("gv-{}", v.id), known(&v.name), Some(v), Press::Vendor(v.id.clone()))).collect();
        v.push(row().w_full().px(IN).py(5.0).child(el::el().h(1.0).grow(1.0).fill(self.tone.line)));
        v.push(self.guide_way(g, "gv-more".into(), tr("更多供应商…"), None, Press::More));
        v.push(self.guide_way(g, "gv-own".into(), tr("自定义…"), None, Press::Own));
        vec![self.guide_title(tr("选择模型供应商"), tr("模型供应商提供 AI 使用的模型。选择一家供应商并填写密钥。")), self.guide_list(v)]
    }
    fn guide_more(&self, g: &Guide) -> Vec<El> {
        let t = &self.tone;
        let mut v = vec![self.guide_top(tr("更多供应商"), tr("返回供应商列表（Esc）"), "")];
        if g.since(&Ask::Catalog).is_some() { v.push(row().gap(8.0).center_y().child(self.spin(14.0)).child(self.small(tr("正在下载供应商名单"), t.dim))); return v; }
        let all = g.catalogued();
        if all.is_empty() && g.text(At::Find).is_empty() { v.push(self.guide_bad(tr!("无法下载供应商名单：{}", g.bad.get("catalog").map_or("", |s| s)))); v.push(row().child(self.guide_button(tr("重试"), "guide-catalog", false, Press::Catalog))); return v; }
        v.push(self.guide_field(g, At::Find, tr(FIND), Some(Sign::Find)));
        v.push(if all.is_empty() { self.guide_note(tr("没有匹配的供应商")) } else { self.guide_list(all.iter().map(|o| self.guide_way(g, format!("gv-{}", o.id), known(&o.name), Some(o), Press::Vendor(o.id.clone()))).collect()) });
        v
    }
    fn guide_field(&self, g: &Guide, at: At, hint: &str, sign: Option<Sign>) -> El {
        let (l, t, key) = (&self.look, &self.tone, at.key());
        let on = g.typed == Some(at);
        let now = g.edits.get(&at).cloned().unwrap_or_default();
        let mut f = row().w_full().h(l.h32).px(12.0).gap(8.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).hover(if on { [0; 4] } else { a(t.ink, 0.04) }).on_press(Do::Guide(Press::Field(at))).label(hint).children(sign.map(|s| self.sign(s, 14.0, t.dim)));
        f = f.child(field(&now, hint, l.t3, t.ink, t.faint, t.select).key(format!("{key}-text")).grow(1.0)).key(&*key);
        if matches!(at, At::Find | At::Seek) && !now.text.is_empty() { f = f.pr(4.0).child(self.button(Sign::Close, 24.0, l.r6, 12.0, &format!("clear-{key}"), tr("清空（Esc）"), Do::Guide(Press::Clear(at)))); }
        if at == At::Key && !now.text.is_empty() { f = f.pr(4.0).child(self.button(Sign::Eye, 24.0, l.r6, 14.0, "guide-eye", if g.eye { tr("隐藏密钥") } else { tr("显示密钥") }, Do::Guide(Press::Eye))); }
        f
    }
    /// A field with its name before it, and what's wrong with it below.
    fn guide_row(&self, g: &Guide, label: &str, at: At, hint: &str) -> El { let e = self.guide_line_of(label, self.guide_field(g, at, hint, None)); match g.wrong.as_ref().filter(|w| w.0 == at) { Some((_, b)) => col().w_full().gap(3.0).child(e).child(self.guide_under(self.guide_bad(b.as_str()))), None => e } }
    fn guide_line_of(&self, label: &str, what: El) -> El { row().w_full().gap(8.0).center_y().child(self.t(label, self.tone.dim).w(self.set_names())).child(row().grow(1.0).child(what)) }
    fn guide_under(&self, e: El) -> El { row().w_full().child(el::el().w(self.set_names() + 8.0)).child(row().grow(1.0).child(e)) }
    /// The room for text of several lines, which is drawn once this is laid out.
    fn guide_area(&self, g: &Guide, at: At, h: f32) -> El { let key = at.key(); col().w_full().h(h).px(12.0).py(9.0).radius(self.look.r10).fill(if g.typed == Some(at) { self.tone.used } else { self.tone.soft }).on_press(Do::Guide(Press::Field(at))).child(el::el().key(format!("{key}-area")).w_full().grow(1.0)).key(key) }
    fn guide_button(&self, label: &str, key: &str, main: bool, act: Press) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = row().h(l.h32).px(12.0).radius(l.r10).center_y().key(key).label(label).on_press(Do::Guide(act));
        if main { e.fill(t.accent).hover(a(t.on, 0.08)).press(a(t.on, 0.15)).child(self.t(label, t.on)) } else { e.fill(t.soft).hover(t.over).press(t.press).child(self.t(label, t.ink)) }
    }
    fn guide_form(&self, g: &Guide, w: f32) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let Some(v) = &g.vendor else { return vec![] };
        let (now, env, failed) = (g.saved_one(), g.found_key(v), matches!(g.out, Out::Failed(_)));
        let about = if g.names { tr("请填写模型名称。测试会发送一条消息，产生少量费用。") } else if failed { tr("测试未通过，请修改后重新测试，或者直接保存。") } else if v.own { tr("填写供应商的编号、地址和接口。如果不需要密钥，可以留空。") } else if g.is_placed() { if g.places { &tr!("填写地址和密钥后测试连接。地址中的 {} 需要换成实际的值。", "${…}") } else { tr("填写密钥后测试连接。也可填写 $变量名，从环境变量中读取。") } } else if env.is_some() { tr("已在环境变量中找到密钥。") } else { tr("填写密钥后测试连接。也可填写 $变量名，从环境变量中读取。") };
        let title = if v.own { tr("自定义供应商") } else { known(&v.name) };
        let mut form = col().w_full().gap(8.0);
        if v.own { form = form.child(self.guide_row(g, tr("编号"), At::Id, tr("例如：relay"))); }
        if g.is_placed() { form = form.child(self.guide_row(g, tr("地址"), At::Url, tr("例如：https://api.example.com/v1"))); }
        if g.has_api() {
            let on = self.menu.as_ref().is_some_and(|m| m.from == menu::From::Button("guide-api".into()));
            let name = tr_api(APIS[g.api.min(APIS.len() - 1)].1);
            let e = row().key("guide-api").label(name).w_full().h(l.h32).pl(12.0).pr(9.0).gap(7.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).child(self.t(name, t.ink).grow(1.0)).child(self.sign(Sign::Down, 13.0, t.faint));
            form = form.child(self.guide_line_of(tr("接口"), if g.is_testing() { e } else { e.hover(t.over).press(t.press).on_press(Do::Guide(Press::Apis)) }));
        }
        let hint = match now.map(|p| p.key.as_str()) {
            _ if g.needs_key() => tr("地址已更改，请重新填写密钥").into(),
            Some("secret") if now.is_some_and(|p| p.shared) => tr("使用系统共用配置里的密钥，填写后改用新的").into(),
            Some("secret") => tr("已保存，留空则不更改").into(),
            Some("env") => tr("来自环境变量，填写后改用新的").into(),
            _ => match &env { Some(k) => tr!("已找到密钥，来自 {}", k), None if v.own => tr("不需要密钥时留空").into(), None => tr("填写密钥").into() },
        };
        form = form.child(self.guide_row(g, tr("密钥"), At::Key, &hint));
        if g.lost && now.is_none_or(|p| !matches!(p.key.as_str(), "secret" | "env")) { form = form.child(self.guide_under(self.guide_note(tr("上次填写的密钥未保存，请重新填写。")))); }
        if g.names { form = form.child(self.guide_row(g, tr("模型名称"), At::Model, tr("例如：model-name"))); }
        let notice = g.notice();
        let narrow = w < 440.0;
        let gone = || self.small(notice.map_or("", |n| n.1), t.ink).cut(Cut::Wrap(6));
        let mut b = row().w_full().gap(8.0).pt(2.0).center_y();
        if g.is_testing() {
            b = b.child(row().h(l.h32).px(12.0).gap(7.0).radius(l.r10).center_y().fill(t.soft).child(self.spin(14.0)).child(self.t(tr("正在测试"), t.dim))).child(self.guide_button(tr("停止"), "guide-stop", false, Press::Stop));
        } else {
            b = b.child(self.guide_button(if let Some((name, _)) = notice { name } else if g.out == Out::No { tr("测试连接") } else { tr("重新测试") }, "guide-test", matches!(g.out, Out::No | Out::Failed(_)), Press::Test));
            b = b.child(if failed || g.names && !matches!(g.out, Out::Good(_)) { self.guide_button(tr("仍然保存"), "guide-keep", false, Press::Keep) } else if notice.is_some() { if narrow { el::el() } else { gone().grow(1.0) } } else { self.small(if g.names && !g.text(At::Model).is_empty() { tr("发送一条消息，产生少量费用") } else { tr("获取模型列表，不产生费用") }, t.dim).cut(Cut::Wrap(4)).grow(1.0) });
        }
        form = form.child(self.guide_under(b));
        // Beside them there's only room for what's said where there's one button, and where it's wide.
        if notice.is_some() && (failed || narrow) && !g.is_testing() { form = form.child(self.guide_under(gone().w_full())); }
        match &g.out {
            Out::Failed(why) if !why.is_empty() => form = form.child(self.guide_under(self.guide_bad(why.as_str())).key(WHY)),
            Out::Failed(_) => form = form.child(self.guide_under(self.guide_bad(tr("未获取到模型列表"))).key(WHY)),
            Out::Good(n) if !g.names => form = form.child(self.guide_under(row().w_full().gap(6.0).center_y().child(self.sign(Sign::Tick, 14.0, t.dim)).child(self.small(tr!("连接成功，找到 {} 个模型", n), t.dim).grow(1.0)))),
            Out::Good(_) => form = form.child(self.guide_under(row().w_full().gap(6.0).center_y().child(self.sign(Sign::Tick, 14.0, t.dim)).child(self.small(tr("模型可用"), t.dim).grow(1.0)))),
            _ => {}
        }
        let mut out = vec![self.guide_top(title, tr("返回供应商列表（Esc）"), about), form];
        if g.lists() && !g.is_testing() { out.push(self.guide_models(g)); }
        out
    }
    fn guide_models(&self, g: &Guide) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (v, h) = (g.found(), l.h32);
        let mut e = col().key(LISTED).w_full().gap(6.0).child(self.guide_in(self.guide_note(tr("选择 AI 默认使用的模型。以后可以用 /model 更换。"))));
        if g.is_long() { e = e.child(self.guide_in(self.guide_field(g, At::Seek, tr("搜索模型"), Some(Sign::Find)))); }
        if v.is_empty() { return e.child(self.guide_in(self.guide_note(tr("没有匹配的模型")))); }
        if g.stays() { e = e.child(self.guide_in(self.guide_note(&tr!("现在的默认模型是 {}，不选择则不更改。", shown(&g.chat))))); }
        let from = ((g.list.at / h) as usize).min(v.len());
        let to = (from + (LIST / h) as usize + 2).min(v.len());
        let rows = v[from..to].iter().map(|m| {
            let on = g.chosen.as_deref() == Some(&*m.id);
            let e = row().key(format!("{MODEL}{}", m.id)).label(&*m.name).w_full().h(h).px(IN).gap(8.0).radius(l.r10).center_y().child(text(&*m.name, l.t3, if m.usable { t.ink } else { t.faint }).cut(Cut::Middle).grow(1.0));
            if on { e.child(self.small(tr("默认"), t.dim)).on_press(Do::Guide(Press::Model(m.id.to_string()))) } else if m.usable { e.hover(t.over).on_press(Do::Guide(Press::Model(m.id.to_string()))) } else { e.child(self.small(tr("不可用"), t.faint)) }
        });
        let on = g.chosen.as_ref().map(|c| format!("{MODEL}{c}"));
        e = e.child(col().key("guide-models").w_full().h(LIST.min(v.len() as f32 * h).min(g.tall)).scroll(g.list.at).child(mark("guide-models", on.as_deref(), l.r10, t.pick)).child(el::el().w_full().h(from as f32 * h)).children(rows).child(el::el().w_full().h((v.len() - to) as f32 * h)));
        let about = facts(g);
        if !about.is_empty() { e = e.child(self.guide_in(self.guide_note(&about)).key(FACTS)); }
        // What can't be used can't for the same reason all over.
        if g.models().iter().any(|m| !m.usable) && let Some(why) = g.now().and_then(|p| p.reason.as_deref()).filter(|r| !r.is_empty()) { e = e.child(self.guide_in(self.guide_bad(tr!("不可用：{}", known(why))))); }
        e
    }
    fn guide_presets(&self, g: &Guide) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let card = |p: Pick, name: &str, tag: &str, about: &str, more: Option<El>| {
            let on = g.pick == p;
            let dot = el::el().size(16.0, 16.0).radius(8.0);
            let dot = if on { dot.ring(t.accent, 5.0) } else { dot.ring(t.faint, 1.5) };
            let e = row().key(pick_key(p)).label(name).w_full().px(14.0).py(11.0).gap(12.0).radius(l.r12).center_y().on_press(Do::Guide(Press::Preset(p))).child(dot);
            let e = e.child(col().grow(1.0).gap(2.0).child(row().w_full().gap(8.0).center_y().child(self.t(name, t.ink)).children((!tag.is_empty()).then(|| self.small(tag, t.dim)))).child(text(about, l.t4, t.dim).cut(Cut::Wrap(3)).line(l.t4 * 1.5).w_full())).children(more);
            if on { e.fill(t.pick) } else { e.fill(t.soft).hover(t.over) }
        };
        let usual = g.usual();
        let new = g.text(At::Called);
        let mut v = vec![];
                let look = |p: Pick, key: &str| row().h(28.0).px(10.0).radius(l.r6 + 2.0).center_y().key(key).label(tr("查看功能")).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Guide(Press::Features(p))).child(self.small(tr("查看功能"), t.ink));
        if usual.0 != "full" { v.push(card(Pick::Usual, tr("保留现在的默认预设"), "", usual.1, g.usual_tree.is_some().then(|| look(Pick::Usual, "guide-features-usual")))); }
        v.push(card(Pick::Full, tr("使用默认预设"), tr("推荐"), tr("可使用工具、技能和记忆，能执行命令和修改文件"), g.tree.is_some().then(|| look(Pick::Full, "guide-features"))));
        v.push(card(Pick::New, tr("新建自定义预设"), "", if new.is_empty() { tr("填写名称并选择功能，建好以后设为默认预设") } else { new }, None));
        vec![self.guide_title(tr("选择预设"), tr("预设决定 AI 可以使用的功能，默认预设开启了全部功能。可以新建或编辑预设以专门应对不同的需求。")), col().w_full().gap(8.0).children(v)]
    }
    fn guide_features(&self, g: &Guide) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let name = tr!("{} 的功能", g.usual().1);
        let mut v = vec![self.guide_top(if g.looks == Pick::Usual { &name } else { tr("默认预设的功能") }, tr("返回（Esc）"), "")];
        v.extend(g.features(g.looks).into_iter().map(|(name, all)| col().w_full().gap(4.0).child(self.small(name, t.faint)).child(text(all.iter().map(|f| f.1.as_str()).collect::<Vec<_>>().join(say::SEP), l.t3, t.ink).cut(Cut::Wrap(12)).line(l.t3 * 1.6).w_full())));
        v
    }
    fn guide_new(&self, g: &Guide) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let mut v = vec![self.guide_top(tr("新建自定义预设"), tr("返回（Esc）"), tr("填写名称并选择功能，建好以后设为默认预设")), self.guide_row(g, tr("名称"), At::Called, "")];
        for (name, all) in g.features(Pick::New) {
            let cell = |f: &(String, String)| { let (key, on) = (format!("gf-{}", f.0), !g.off.contains(&f.0)); row().label(&*f.1).hint(&*f.1).w(0.0).grow(1.0).h(l.h34).px(IN).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Guide(Press::Has(f.0.clone()))).child(text(&*f.1, l.t3, t.ink).cut(Cut::Middle).grow(1.0)).child(self.switch(&key, on)).key(key) };
            let rows = all.chunks(2).map(|c| row().w_full().gap(8.0).children(c.iter().map(cell)).children((c.len() < 2).then(|| el::el().w(0.0).grow(1.0))));
            v.push(col().w_full().gap(2.0).child(self.small(name, t.faint)).children(rows));
        }
        v
    }

    // ---------- Drawing ----------

    /// What isn't a box, over what was drawn from `from` on. Says where the caret is, and when it has to be drawn again.
    pub(super) fn guide_drawn(&mut self, p: &mut Painter, from: usize) -> (Option<[f32; 4]>, Option<Duration>) {
        // Should the program be ended from outside, little of what was written is gone.
        if self.guide.as_ref().and_then(|g| g.touched).is_some_and(|t| t.elapsed() >= REST) { self.guide_keep(); }
        let (k, l, letters) = (self.k, self.look, self.letters());
        let (ink, ring) = (Ink { text: self.tone.ink, hint: self.tone.faint, select: self.tone.select }, self.tone.link);
        let Some(g) = self.guide.as_mut().filter(|_| matches!(self.dialog, Some(Dialog::Guide))) else { return (None, None) };
        let (mut caret, mut again) = (None, self.guide_turn.moving().then_some(Duration::ZERO));
        let Some(page) = self.over.find(&|e| e.key == "guide-page") else { return (None, None) };
        let (w, clip) = (page.rect, p.clip);
        // Where it's all laid out, which is by where the page was then.
        let laid = g.scroll.at;
        g.scroll.fit(w[3], page.content);
        if g.scroll.glide() { again = Some(Duration::ZERO); }
        let cut = |r: [f32; 4]| [clip[0].max(r[0] * k), clip[1].max(r[1] * k), clip[2].min((r[0] + r[2]) * k), clip[3].min((r[1] + r[3]) * k)];
        if let Some(e) = self.over.find(&|e| e.key == "guide-models") {
            g.list.fit(e.rect[3], e.content);
            let tall = (e.rect[3] + w[3] - page.content).round().clamp(self.look.h32 * 3.0, LIST.min(e.content).max(self.look.h32 * 3.0));
            if (tall - g.tall.min(LIST.min(e.content))).abs() > 1.0 { g.tall = tall; again = Some(Duration::ZERO); }
            if g.list.glide() { again = Some(Duration::ZERO); }
            fade_in(&mut p.quads[from..], e.rect.map(|v| v * k), &g.list, k);
        }
        for (at, a) in &mut g.areas {
            let Some(r) = self.over.find(&|e| e.key == at.key() + "-area").map(|e| e.rect) else { continue };
            a.fit(p, k, r[2], letters);
            p.clip = cut(w);
            let c = a.paint(p, r, &ink, if *at == At::Prompt { tr("未填写") } else { tr("例如你的职业、希望 AI 怎样和你交流") });
            p.clip = clip;
            if a.edit.focused { caret = Some(c); }
            if a.scroll.glide() { again = Some(Duration::ZERO); }
        }
        fade_in(&mut p.quads[from..], w.map(|v| v * k), &g.scroll, k);
        if g.ring && g.typed.is_none() && self.menu.is_none() && !g.works() && let Some(r) = self.over.find(&|e| e.key == g.focus).map(|e| e.rect) {
            if page.find(&|e| e.key == g.focus).is_some() { p.clip = cut(w); }
            p.outline([r[0] * k, r[1] * k, r[2] * k, r[3] * k].map(f32::round), l.r10.min(r[3] / 2.0) * k, (1.6 * k).round().max(1.0), ring);
            p.clip = clip;
        }
        if std::mem::take(&mut g.seek) && let Some(r) = page.find(&|e| e.key == g.focus).map(|e| e.rect) { let was = g.scroll.at; g.scroll.show(r[1] - w[1] + laid, r[3], 28.0); if g.scroll.at != was { again = Some(Duration::ZERO); } }
        // The reason something went wrong is to be seen, and so is the chosen model with what's said of it, however low the window is.
        if g.shows {
            if g.lists() && again.is_some() { /* The list isn't as high as it will be. */ } else {
                g.shows = false;
                let (i, h) = (g.found().iter().position(|m| Some(&*m.id) == g.chosen.as_deref()), self.look.h32);
                if let Some(i) = i { g.list.show(i as f32 * h, h, h); }
                let at = |k: &str| page.find(&|e| e.key == k).map(|e| e.rect);
                let (top, end) = if g.lists() { (at("guide-models").map(|r| r[1] + i.map_or(0.0, |i| i as f32 * h - g.list.at).clamp(0.0, r[3] - h)), at(FACTS).or(at("guide-models"))) } else { (at(WHY).map(|r| r[1]), at(WHY)) };
                if let (Some(top), Some(r)) = (top, end) {
                    let tall = r[1] + r[3] - top;
                    g.scroll.show(top - w[1] + laid, if tall > w[3] - 32.0 { h } else { tall }, 12.0);
                }
                if g.scroll.glide() | g.list.glide() { again = Some(Duration::ZERO); }
            }
        }
        if let Some(t) = g.touched { let rest = REST.saturating_sub(t.elapsed()); again = Some(again.map_or(rest, |a| a.min(rest))); }
        (caret, again)
    }
}
/// Written down when nothing more came for that long.
const REST: Duration = Duration::from_secs(1);
fn pick_key(p: Pick) -> &'static str { match p { Pick::Usual => "gp-usual", Pick::Full => "gp-full", Pick::New => "gp-new" } }
/// A tier is called what it's called where a model is chosen.
fn shown(m: &str) -> String { crate::settings::TIERS.iter().find(|t| t.0 == m).map_or_else(|| m.into(), |t| format!("@{}", tr(t.1))) }
fn tr_api(s: &'static str) -> &'static str { tr(s) }
/// Lines rather end at a space. In Chinese there are few, around words of another script only, so a line would be left half empty: those don't count.
fn close(s: &str) -> String {
    let wide = |c: Option<char>| c.is_some_and(qingqi::area::wide);
    let v: Vec<char> = s.chars().collect();
    v.iter().enumerate().map(|(i, c)| if *c == ' ' && (i > 0 && wide(v.get(i - 1).copied()) || wide(v.get(i + 1).copied())) { '\u{a0}' } else { *c }).collect()
}
/// Of a file, mi says itself that it can't be written.
fn not_saved(e: &str) -> String { let all = tr!("无法保存：{}", e); if e.starts_with(all[..all.len() - e.len()].trim_end_matches([':', ' ', '：'])) { e.into() } else { all } }
/// What there is to know about the chosen model. What mi doesn't know isn't said.
fn facts(g: &Guide) -> String {
    let Some(m) = g.chosen() else { return String::new() };
    let mut v = vec![];
    if let Ok(n) = m.window.now.parse::<u64>() && n > 0 { v.push(tr!("上下文 {}", say::count(n))); }
    if !m.inputs.now.is_empty() { v.push(if m.images { tr("支持图片") } else { tr("不支持图片") }.into()); }
    let mut each = m.efforts.iter().filter(|e| &***e != "off");
    if let (Some(low), Some(high)) = (each.next(), each.next_back()) { v.push(tr!("强度 {} 到 {}", low, high)); }
    v.join(say::SEP)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn bare() -> App { let mut s = crate::app::app(); s.desk.can = json!({"models": 2, "presets": 3, "settings": 1}); (s.desk.ready, s.desk.bare, s.desk.unset, s.desk.knows) = (true, true, true, true); s }
    fn opens(mut s: App) -> Option<Step> { s.guide_ready(); s.guide.as_ref().map(|g| g.step) }
    #[test]
    fn it_opens_if_there_is_no_model_or_no_mi() {
        assert_eq!(opens(bare()), Some(Step::Model));
        assert_eq!(opens(crate::app::app()), None);
        // These have pages of their own.
        for f in [|s: &mut App| s.desk.unmoved = true, |s: &mut App| (s.desk.ready, s.desk.down) = (false, Some("x".into())), |s: &mut App| s.desk.can = json!({"models": 1})] as [fn(&mut App); 3] { let mut s = bare(); f(&mut s); assert_eq!(opens(s), None); }
        let mut s = crate::app::app();
        s.desk.lacks("x".into());
        assert_eq!(opens(s), Some(Step::Install));
        // There are models, but none was chosen. It only goes on if it was closed half way.
        for left in [false, true] { let mut s = bare(); (s.desk.bare, s.guide_left) = (false, Some(left)); assert_eq!(opens(s), left.then_some(Step::Model)); }
        let mut s = crate::app::app();
        (s.desk.down, s.desk.old) = (Some("x".into()), true);
        assert_eq!(opens(s), Some(Step::Install));
    }
    #[test]
    fn once_closed_it_opens_only_if_asked_for() {
        let mut s = bare();
        s.guide_ready();
        assert!(s.in_guide());
        s.guide_hide(); s.guide_off = true;
        s.guide_ready();
        assert!(!s.in_guide() && s.is_guided());
        s.guide_open();
        assert!(s.in_guide());
    }
    #[test]
    fn what_mi_could_not_read_comes_first() {
        let mut s = bare();
        s.desk.broken = Some("无法读取 config.toml：权限不足".into());
        s.guide_ready();
        assert!(s.guide.is_none() && !s.is_guided() && matches!(s.shows(), crate::view::Shows::Wrong));
        // It isn't known yet.
        let mut s = bare();
        s.desk.knows = false;
        s.guide_ready();
        assert!(s.guide.is_none() && matches!(s.shows(), crate::view::Shows::Waits));
    }
    #[test]
    fn text_of_several_lines_is_kept_as_well() {
        let mut s = bare();
        s.guide_ready();
        let g = s.guide.as_mut().unwrap();
        g.go(Step::Prompt); g.begin(At::Prompt); g.touched = None;
        s.write("x", true);
        assert!(s.guide.as_ref().unwrap().touched.is_some());
    }
    #[test]
    fn it_is_said_once_that_something_was_not_saved() {
        assert_eq!(["权限不足", "无法保存：权限不足", "无法保存 config.toml：权限不足"].map(not_saved), ["无法保存：权限不足", "无法保存：权限不足", "无法保存 config.toml：权限不足"].map(str::to_owned));
    }
    /// A new session is there or not, and mi says what it couldn't read.
    fn begun(new: Result<Value, crate::acp::Fault>, list: Value) -> App {
        let mut s = bare();
        (s.desk.bare, s.desk.unset, s.desk.knows) = (false, false, false);
        s.desk.begin("/", "");
        s.desk.reply("session/new", new);
        s.guide_ready();
        // Not before that's known as well.
        assert!(s.guide.is_none());
        s.desk.reply("_litemiyu/settings/list", Ok(list));
        s.guide_ready();
        s
    }
    #[test]
    fn it_opens_without_a_provider_and_without_a_model() {
        let none = || Err(crate::acp::Fault { code: -32603, text: "未设置模型".into(), data: Value::Null });
        let unset = |more: Value| { let mut all = vec![json!({"value": "", "name": "未设置模型"})]; if !more.is_null() { all.push(more); } Ok(json!({"sessionId": "n", "configOptions": [{"id": "model", "category": "model", "type": "select", "currentValue": "", "options": all}]})) };
        let clean = || json!({"items": [], "broken": null, "ignored": []});
        for new in [none(), unset(Value::Null)] { assert!(begun(new, clean()).in_guide()); }
        // A line that's wrong is said, and all of it only if none can be read.
        assert!(begun(unset(Value::Null), json!({"broken": null, "ignored": ["已忽略 config.toml 第 1 行"]})).in_guide());
        let s = begun(unset(Value::Null), json!({"broken": "无法读取 config.toml（权限不足）", "ignored": []}));
        assert!(s.guide.is_none() && matches!(s.shows(), crate::view::Shows::Wrong));
        // With a model that can be used, it can be chosen where it's written.
        let s = begun(unset(json!({"value": "own/a", "name": "a"})), clean());
        assert!(s.guide.is_none() && !s.is_guided() && matches!(s.shows(), crate::view::Shows::Home));
        assert_eq!([shown("@lite"), shown("own/a")], ["@轻量", "own/a"]);
    }
    #[test]
    fn once_closed_it_is_seen_whether_there_is_a_model_by_now() {
        let mut s = bare();
        s.guide_ready();
        s.guide_off = true; s.guide_hide(); s.guide_again();
        assert!(s.desk.is_looking());
        s.desk.reply("session/new", Ok(json!({"sessionId": "n", "configOptions": [{"id": "model", "category": "model", "type": "select", "currentValue": "", "options": [{"value": "", "name": "-"}, {"value": "own/a", "name": "a"}]}]})));
        s.desk.reply("_litemiyu/settings/list", Ok(json!({"broken": null, "ignored": []})));
        s.guide_ready();
        assert!(s.guide.is_none() && matches!(s.shows(), crate::view::Shows::Home));
    }
    #[test]
    fn a_model_from_elsewhere_ends_it() {
        let mut s = bare();
        s.guide_off = true;
        s.guide_again();
        assert!(s.desk.is_looking() && s.is_bare());
        s.desk.reply("session/new", Ok(json!({"sessionId": "n", "configOptions": [{"id": "model", "category": "model", "type": "select", "currentValue": "own/a", "options": [{"value": "own/a", "name": "a"}]}]})));
        assert!(!s.is_bare() && matches!(s.shows(), crate::view::Shows::Home));
    }
    #[test]
    fn lines_of_chinese_are_filled() {
        assert_eq!(close("交给 AI 的一段话，use the key"), "交给\u{a0}AI\u{a0}的一段话，use the key");
    }
}
