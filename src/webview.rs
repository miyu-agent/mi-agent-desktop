//! How the browser page looks at the right, and what the pointer and the keys do there. All that the rest of the window needs of it is in `impl App` here.

use qingqi::el::{self, col, field, row, text, Cut};
use qingqi::keys::{Key, Mods};
use qingqi::paint::Painter;
use qingqi::window::{Button, Cursor, Event, Side, Window};
use serde_json::{Value, json};

use crate::app::{App, Do, Focus, Held, Page};
use crate::look::a;
use crate::menu::{self, Cmd, Entry, Row};
use crate::panel::Tab;
use crate::signs::Sign;
use crate::view::El;
use crate::web::{At, News};
use crate::words::tr;

/// What a press does there.
#[derive(Clone, PartialEq, Debug)]
pub enum Act { Page, Address, Reply, Step(&'static str), More, Tab(u32), Close(u32), New, /** The AI is to stop, or may go on. */ Halt(bool), Answer(bool), Zoom(i8), Outside, Shut, Copy(String), /** In a tab of its own. */ Open(String), Edit(&'static str), Paste, Pick(i64, i64), /** What was pressed is told to the AI in the next message. */ Point(String), Again }

/// What the clipboard is asked for on behalf of the page, and whether the pointer is on that.
#[derive(Default)]
pub struct Hands { reads: Vec<(u64, &'static str)>, got: serde_json::Map<String, Value>, inside: bool, /** What's held down there. */ button: Option<Button>, /** Nothing is composed any more, unless something is said right after that. */ over: bool }

fn bits(m: Mods) -> u32 { m.alt as u32 | (m.ctrl as u32) << 1 | (m.logo as u32) << 2 | (m.shift as u32) << 3 }
/// What a page calls that shape.
fn shape(s: &str) -> Cursor {
    match s {
        "pointer" => Cursor::Pointer, "text" => Cursor::Text, "vertical-text" => Cursor::VerticalText, "wait" => Cursor::Wait, "progress" => Cursor::Progress, "help" => Cursor::Help, "crosshair" => Cursor::Crosshair, "cell" => Cursor::Cell,
        "context-menu" => Cursor::ContextMenu, "alias" => Cursor::Alias, "copy" => Cursor::Copy, "move" => Cursor::Move, "no-drop" => Cursor::NoDrop, "not-allowed" => Cursor::NotAllowed, "grab" => Cursor::Grab, "grabbing" => Cursor::Grabbing, "all-scroll" => Cursor::AllScroll,
        "e-resize" => Cursor::EResize, "n-resize" => Cursor::NResize, "ne-resize" => Cursor::NeResize, "nw-resize" => Cursor::NwResize, "s-resize" => Cursor::SResize, "se-resize" => Cursor::SeResize, "sw-resize" => Cursor::SwResize, "w-resize" => Cursor::WResize,
        "ew-resize" => Cursor::EwResize, "ns-resize" => Cursor::NsResize, "nesw-resize" => Cursor::NeswResize, "nwse-resize" => Cursor::NwseResize, "col-resize" => Cursor::ColResize, "row-resize" => Cursor::RowResize, "zoom-in" => Cursor::ZoomIn, "zoom-out" => Cursor::ZoomOut,
        _ => Cursor::Default,
    }
}
fn entry(label: impl Into<String>, sign: Sign, key: &str, off: bool, act: Act) -> Row { Row::Do(Entry { label: label.into(), sign: Some(sign), key: key.into(), tick: None, bad: false, off, cmd: Cmd::Web(act) }) }
/// The part of an address that says whose it is.
fn host(u: &str) -> &str { let r = u.split_once("://").map_or(u, |r| r.1); let r = r.split(['/', '?', '#']).next().unwrap_or(r); r.strip_prefix("www.").unwrap_or(r) }
/// This computer, or one in the same house.
fn is_near(host: &str) -> bool {
    let h = if host.starts_with('[') { host.split_inclusive(']').next().unwrap_or(host) } else { host.split(':').next().unwrap_or(host) };
    h == "localhost" || h.ends_with(".localhost") || h == "[::1]" || h.parse::<std::net::Ipv4Addr>().is_ok_and(|a| a.is_loopback() || a.is_private() || a.is_unspecified())
}
/// What's sent there can be read and changed by others on the way.
fn is_open(u: &str) -> bool { u.starts_with("http://") && !is_near(host(u).rsplit('@').next().unwrap_or_default()) }
/// A page may have it opened: something on the web, or a file from a file.
fn may_open(from: &str, u: &str) -> bool { ["https://", "http://", "blob:"].iter().any(|p| u.starts_with(p)) || u.starts_with("file://") && from.starts_with("file://") }
/// It's shown there and not by another program.
pub fn is_page(p: &std::path::Path) -> bool { crate::paths::among(p, " html htm xhtml ") }

impl App {
    // ---------- How it looks ----------

    pub fn web_page(&self, w: f32) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.web);
        let tab = b.tab();
        let loading = tab.is_some_and(|t| t.loading);
        let tool = |s: Sign, key: &str, hint: &str, on: bool, act: Act| { let e = self.button(s, l.h32, (l.r10 - 2.0).max(0.0), 16.0, key, hint, Do::Web(act)); if on { e } else { e.shown(0.35) } };
        let used = self.in_web() && b.at == At::Address;
        let unsafe_ = tab.is_some_and(|t| is_open(&t.url)) && !used;
        // All of it only while it's written: otherwise what matters is whose it is.
        let shown = if used { b.address.clone() } else { let e = qingqi::edit::TextEdit::new(["https://", "http://", "file://"].iter().find_map(|p| b.address.text.strip_prefix(p)).unwrap_or(&b.address.text)); let mut e = e.still(); e.sel = (0, 0); e };
        let mut shown = shown; shown.focused = used && self.focused;
        let bar = row().w_full().h(46.0).px(8.0).gap(2.0).center_y()
            .child(tool(Sign::Left, "web-back", tr("后退（Alt+←）"), b.back, Act::Step("back"))).child(tool(Sign::Right, "web-fwd", tr("前进（Alt+→）"), b.fwd, Act::Step("fwd")))
            .child(if loading { tool(Sign::Close, "web-stop", tr("停止"), true, Act::Step("stop")) } else { tool(Sign::Again, "web-again", tr("刷新（Ctrl+R）"), b.on != 0, Act::Step("reload")) })
            .child(row().grow(1.0).h(l.h32).px(10.0).gap(6.0).radius(l.r10).center_y().fill(if used { t.used } else { t.soft }).key("web-address").on_press(Do::Web(Act::Address))
                .children(unsafe_.then(|| self.small(tr("不安全"), t.warn))).child(field(&shown, tr("网址，或者要搜索的内容"), l.t3, t.ink, t.faint, t.select).key("web-address-text").w_full()))
            .child(tool(Sign::More, "web-more", tr("更多"), true, Act::More));
        let mut e = col().w_full().grow(1.0);
        if b.tabs.len() > 1 { e = e.child(self.web_tabs(w)); }
        e = e.child(bar);
        // Otherwise it says so over the page, which needn't be laid out anew for that.
        if b.halted {
            e = e.child(row().w_full().h(34.0).pl(14.0).pr(8.0).gap(8.0).center_y().fill(t.soft)
                .child(self.sign(Sign::No, 14.0, t.dim)).child(self.small(tr("已停下，AI 不能再操作浏览器"), t.ink).grow(1.0)).child(self.web_halt(tr("让它继续"), "web-go-on", false)));
        }
        let mut page = col().key("web").w_full().grow(1.0).center().px(24.0).gap(12.0).on_press(Do::Web(Act::Page));
        // Where there's no page it looks as the other pages do when they're empty.
        if b.runs() && tab.is_some_and(|t| t.url != "about:blank") { page = page.fill(if b.frame.is_some() { t.view } else { t.soft }); }
        // The frame lies over this once there's one.
        if let Some(f) = &b.failed {
            let why = match f.as_str() { "busy" => tr("另一个 LiteMiyu 窗口正在使用浏览器页，关掉那边的以后再打开").to_owned(), "libturbojpeg" => tr("缺少 libjpeg-turbo，无法显示画面").into(), "" => tr("浏览器退出了").into(), f => tr!("浏览器退出了：{}", f.trim_start_matches("ended").trim()) };
            page = page.child(text(why, l.t3, t.dim).cut(Cut::Wrap(6)).text_center().w_full()).child(self.plain(tr("重新打开"), Some(Sign::Again), "web-retry", Do::Web(Act::Again)));
        } else if !b.runs() || tab.is_none_or(|t| t.url == "about:blank") {
            page = page.child(self.small(tr("还没有打开网页"), t.faint));
        } else if tab.is_some_and(|t| t.crashed) {
            page = page.child(self.t(tr("这个网页崩溃了"), t.dim)).child(self.plain(tr("重新加载"), Some(Sign::Again), "web-reload", Do::Web(Act::Step("reload"))));
        } else if b.frame.is_none() { page = page.child(self.spin(20.0)); }
        // The corners of what lies over the rest are round, and a frame's aren't.
        if self.fits() { e.child(page) } else { e.child(col().w_full().grow(1.0).px(8.0).pb(8.0).child(page)) }
    }
    fn web_halt(&self, name: &str, key: &str, on: bool) -> El { let (l, t) = (&self.look, &self.tone); row().h(26.0).px(10.0).radius((l.r10 - 3.0).max(0.0)).center_y().key(key).label(name).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Web(Act::Halt(on))).child(self.small(name, t.ink)) }
    fn web_tabs(&self, w: f32) -> El {
        let (l, t, b) = (&self.look, &self.tone, &self.web);
        let room = w - 16.0 - l.h32;
        // As many as can be told apart, and always the one that's shown.
        let n = ((room / 72.0) as usize).clamp(1, b.tabs.len());
        let on = b.tabs.iter().position(|x| x.id == b.on).unwrap_or(0);
        let from = on.saturating_sub(n / 2).min(b.tabs.len() - n);
        let wide = (room / n as f32 - 2.0).min(180.0);
        row().w_full().h(36.0).px(8.0).gap(2.0).center_y().children(b.tabs[from..from + n].iter().map(|x| {
            let (key, shut) = (format!("web-t-{}", x.id), format!("web-x-{}", x.id));
            let name = if x.url == "about:blank" { tr("新标签页") } else if x.title.is_empty() { host(&x.url) } else { &x.title };
            let sel = x.id == b.on;
            row().size(wide, l.h32 - 2.0).pl(10.0).pr(4.0).gap(4.0).radius((l.r10 - 2.0).max(0.0)).center_y().key(&*key).label(name).hint(name).fill(if sel { t.pick } else { [0; 4] }).hover(if sel { [0; 4] } else { t.over }).on_press(Do::Web(Act::Tab(x.id)))
                .children(x.loading.then(|| self.spin(12.0))).child(self.small(name, if sel { t.ink } else { t.dim }).grow(1.0))
                .children((sel || self.hot == key || self.hot == shut).then(|| row().size(20.0, 20.0).radius(6.0).center().key(&*shut).label(tr("关闭标签页")).hover(t.over).on_press(Do::Web(Act::Close(x.id))).child(self.sign(Sign::Close, 12.0, t.dim))))
        })).child(el::el().grow(1.0)).child(self.button(Sign::Plus, l.h32 - 2.0, (l.r10 - 2.0).max(0.0), 15.0, "web-new", tr("新标签页（Ctrl+T）"), Do::Web(Act::New)))
    }
    /// What lies over the page: what it asks, and where a link leads.
    pub fn web_over(&self) -> Vec<El> {
        let Some(r) = self.rect("web").filter(|_| self.dialog.is_none()) else { return vec![] };
        let (l, t, b) = (&self.look, &self.tone, &self.web);
        let mut v = vec![];
        if let Some(q) = &b.asks {
            let ask = q.kind != "alert";
            let leave = q.kind == "beforeunload";
            let from = b.tab().map(|t| host(&t.url).to_owned()).unwrap_or_default();
            let title = if leave { tr("离开这个网页？").into() } else { tr!("{} 说", if from.is_empty() { tr("这个网页") } else { &from }) };
            let words = if leave { tr("刚才填写的内容可能不会保存。") } else { &q.text };
            let mut reply = b.reply.clone();
            reply.focused = self.in_web() && b.at == At::Reply && self.focused;
            let card = col().w((r[2] - 32.0).clamp(160.0, 380.0)).padding(18.0).gap(12.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(18.0)).key("web-ask").on_press(Do::Nothing)
                .child(self.t(title, t.ink).bold()).children((!words.is_empty()).then(|| text(words, l.t3, t.ink).cut(Cut::Wrap(10)).w_full()))
                .children((q.kind == "prompt").then(|| row().w_full().h(l.h36).px(12.0).radius(l.r10).center_y().fill(t.used).key("web-reply").on_press(Do::Web(Act::Reply)).child(field(&reply, "", l.t3, t.ink, t.faint, t.select).key("web-reply-text").w_full())))
                .child(row().w_full().gap(8.0).child(el::el().grow(1.0)).children(ask.then(|| self.plain(if leave { tr("留下") } else { tr("取消") }, None, "web-no", Do::Web(Act::Answer(false))))).child(self.main(if leave { tr("离开") } else { tr("确定") }, "web-yes", Do::Web(Act::Answer(true)))));
            v.push(col().pin(Some(r[0]), Some(r[1]), None, None).size(r[2], r[3]).fill(t.shade).center_x().pt(24.0).key("web-veil").on_press(Do::Nothing).child(card));
        } else if let Some((what, _)) = b.ai.as_ref().filter(|_| !b.halted) {
            let (w, name) = ((r[2] - 24.0).max(0.0), tr!("AI：{}", what));
            v.push(row().pin(Some(r[0] + 12.0), Some(r[1] + r[3] - 50.0), None, None).w(w).center_x().child(row().h(38.0).pl(14.0).pr(6.0).gap(8.0).radius(l.r12).center_y().fill(t.menu).border(t.edge).shadow(t.lift(14.0)).key("web-ai").on_press(Do::Nothing)
                .child(self.spin(14.0)).child(self.small(name, t.ink)).child(self.web_halt(tr("停下"), "web-halt", true))));
        } else if !b.over.is_empty() && self.hands.inside {
            v.push(row().pin(Some(r[0] + 6.0), Some(r[1] + r[3] - 30.0), None, None).h(24.0).px(9.0).radius(8.0).center_y().fill(t.menu).border(t.edge).child(self.link_words(&b.over, r[2] - 40.0)));
        }
        v
    }
    fn link_words(&self, u: &str, w: f32) -> El {
        // Whose it is comes first, and the end may be cut.
        let s: String = u.chars().take((w / (self.look.t4 * 0.55)).max(8.0) as usize).collect();
        self.small(if s.len() < u.len() { s + "…" } else { s }, self.tone.dim)
    }
    /// Draws the frame, and says where text is written.
    pub fn web_draw(&mut self, p: &mut Painter) -> Option<[f32; 4]> {
        if std::mem::take(&mut self.hands.over) { self.web.tell("compose", json!({ "text": "" })); }
        // What was only begun there is forgotten once something else is written in.
        if self.web.at == At::Address && !self.in_web() { self.web.at = At::Page; self.web.restore(); }
        let r = self.rect("web");
        self.web.see(r.is_some());
        self.web.shade(self.is_dark());
        let k = self.k;
        // The AI may be the first to open something there.
        if r.is_none() && !self.web.runs() { self.web.expect(self.panel_end(), self.size().1 - crate::view::HEAD - 46.0, k); }
        let Some(r) = r else { self.web.unfit(); return None };
        let moves = self.panel.kind.moving() || self.panel.slide.moving() || self.sides_move();
        self.web.fit(r[2], r[3], k, moves);
        let old = p.clip;
        let px = |v: f32| (v * k).round();
        let (x, y) = (px(r[0]), px(r[1]));
        p.clip = [old[0].max(x), old[1].max(y), old[2].min(px(r[0] + r[2])), old[3].min(px(r[1] + r[3]))];
        if let Some(f) = self.web.frame.clone().filter(|_| self.web.tab().is_some_and(|t| !t.crashed && t.url != "about:blank")) {
            // One of another density is made as large as it's meant to be. All others are shown just as they are.
            let by = (k as f64 * self.web.zoom / self.web.dense.max(0.01)) as f32;
            let by = if (by - 1.0).abs() < 0.02 { 1.0 } else { by };
            p.rect([x, y, px(r[2]) + 1.0, px(r[3]) + 1.0], 0.0, if self.is_dark() { [24, 24, 24, 255] } else { [255; 4] });
            p.picture(&f, [x, y, f.w as f32 * by, f.h as f32 * by], [255; 4]);
        }
        self.web.shown();
        if let Some((_, Some([ax, ay]))) = &self.web.ai {
            let (c, s) = (self.tone.accent, 22.0 * k);
            let (cx, cy) = (x + ax * k, y + ay * k);
            p.rect([cx - s / 2.0, cy - s / 2.0, s, s], s / 2.0, a(c, 0.3));
            p.outline([cx - s / 2.0, cy - s / 2.0, s, s], s / 2.0, 2.0 * k, c);
        }
        p.clip = old;
        if !self.in_web() || !self.focused { return None; }
        match self.web.at {
            // An input method has no business with a secret.
            At::Page => self.web.write.filter(|w| !w.1).map(|(c, _)| [r[0] + c[0].clamp(0.0, r[2]), r[1] + c[1].clamp(0.0, r[3]), c[2].max(1.0), c[3].max(1.0)]),
            At::Address => self.seen("web-address-text").and_then(|e| e.field.as_ref()).map(|f| f.caret),
            // It's drawn after this.
            At::Reply => None,
        }
    }

    pub fn web_caret(&self) -> Option<[f32; 4]> { self.seen("web-reply-text").and_then(|e| e.field.as_ref()).filter(|f| f.focused).map(|f| f.caret) }

    // ---------- What's done there ----------

    /// Keys go to it.
    pub fn in_web(&self) -> bool { self.focus == Focus::Web && self.page == Page::Talk && self.dialog.is_none() && self.picker.is_none() && self.panel.tab == Tab::Web && self.has_out() }
    /// The page itself is under this point.
    pub fn on_web(&self, x: f32, y: f32) -> bool { self.web.on != 0 && self.picker.is_none() && self.web.tab().is_some_and(|t| !t.crashed && t.url != "about:blank") && self.hit(x, y).is_some_and(|e| e.key == "web") }
    pub fn web_cursor(&self) -> Cursor { shape(&self.web.cursor) }
    fn web_at(&self, x: f32, y: f32) -> (f32, f32) { let r = self.rect("web").unwrap_or_default(); (x - r[0], y - r[1]) }
    /// Opens something there, and brings that into sight.
    pub fn web_go(&mut self, to: &str, new: bool) { self.web_front(); self.web.at = At::Page; self.focus = Focus::Web; self.web.go(to, new); }
    pub fn web_front(&mut self) { self.panel.tab = Tab::Web; self.bring_out(); }
    /// Files are opened there by their whole path.
    pub fn web_file(&mut self, p: &std::path::Path) { self.web_go(&p.to_string_lossy(), true); }

    /// Whether this was something for the page.
    pub fn web_event(&mut self, e: &Event, w: &mut Window) -> bool {
        let free = self.menu.is_none();
        match *e {
            Event::Wake => { if self.web.take() { self.web_news(w); w.redraw(); } return false; }
            Event::Motion(x, y) => {
                let on = self.held == Some(Held::Web) || free && self.held.is_none() && self.on_web(x, y);
                if on { let (x, y) = self.web_at(x, y); self.web.tell("move", json!({ "x": x, "y": y, "mods": bits(w.mods()) })); }
                if on != self.hands.inside { self.hands.inside = on; if !on { self.web.tell("leave", json!({})); } w.redraw_briefly(); }
                return false;
            }
            Event::Leave => { if std::mem::take(&mut self.hands.inside) { self.web.tell("leave", json!({})); } return false; }
            Event::Down { button, x, y, clicks } if free => {
                if self.on_web(x, y) {
                    self.mouse = Some((x, y));
                    let way = match button { Button::Back => Some("back"), Button::Forward => Some("fwd"), _ => None };
                    if let Some(to) = way { self.web.tell("step", json!({ "to": to })); return true; }
                    (self.focus, self.web.at) = (Focus::Web, At::Page);
                    self.hint.enough();
                    self.toast = None;
                    self.web_leave();
                    let (x, y) = self.web_at(x, y);
                    (self.held, self.hands.button) = (Some(Held::Web), Some(button));
                    self.web.tell("down", json!({ "x": x, "y": y, "button": name(button), "clicks": clicks, "mods": bits(w.mods()) }));
                    w.redraw_briefly();
                    return true;
                }
                // Where the caret goes in one of its two fields.
                let of = match self.hit(x, y).map(|e| e.key.as_str()) { Some("web-address") => At::Address, Some("web-reply") => At::Reply, _ => return false };
                if button != Button::Left { return false; }
                self.mouse = Some((x, y));
                let fresh = !(self.in_web() && self.web.at == of);
                (self.focus, self.web.at) = (Focus::Web, of);
                self.web_leave();
                let key = if of == At::Address { "web-address-text" } else { "web-reply-text" };
                let e = if of == At::Address { &self.web.address } else { &self.web.reply };
                let at = self.seen(key).map(|f| f.byte_at(e, x));
                let extend = w.mods().shift;
                if let Some(e) = self.web.line() { if fresh || clicks > 1 { e.set_selection(0, usize::MAX); } else if let Some(b) = at { e.go(b, extend); } }
                w.redraw_briefly();
                return true;
            }
            Event::Up { button, x, y } if self.held == Some(Held::Web) => {
                self.mouse = Some((x, y));
                self.held = None;
                let (x, y) = self.web_at(x, y);
                self.web.tell("up", json!({ "x": x, "y": y, "button": name(button), "clicks": w.clicks(), "mods": bits(w.mods()) }));
                return true;
            }
            Event::Scroll { dx, dy, wheel, .. } if free => if let Some((x, y)) = self.mouse && self.on_web(x, y) {
                let (x, y) = self.web_at(x, y);
                // With Ctrl it's the size that changes.
                if w.mods().ctrl { if wheel && dy != 0.0 { self.web.tell("zoom", json!({ "by": if dy < 0.0 { 1 } else { -1 } })); } return true; }
                // As far as everything else here goes with one notch.
                let by = if wheel { 6.0 } else { 1.0 };
                self.web.tell("wheel", json!({ "x": x, "y": y, "dx": dx * by, "dy": dy * by, "wheel": wheel, "mods": bits(w.mods()) }));
                return true;
            },
            Event::Key(ref k) if free && self.in_web() => return self.web_key(k, w.key_mods(), w.key_repeats(), w),
            Event::Released if self.in_web() && self.web.at == At::Page => { self.web.tell("released", json!({})); return true; }
            Event::Mods(m) if self.in_web() && self.web.at == At::Page => { self.web.tell("mods", json!({ "mods": bits(m) })); return true; }
            Event::Focus(false) => { self.web.tell("mods", json!({ "mods": 0 })); self.web.tell("released", json!({})); return false; }
            Event::Preedit(ref t) if free && self.in_web() && self.web.at == At::Page => { self.hands.over = t.is_empty(); if !t.is_empty() { self.web.tell("compose", json!({ "text": t })); } w.redraw_briefly(); return true; }
            Event::Commit(ref t) if free && self.in_web() && self.web.at == At::Page => { self.hands.over = false; self.web.tell("text", json!({ "text": t })); return true; }
            Event::Data(n, ref d) => {
                let Some(i) = self.hands.reads.iter().position(|r| r.0 == n) else { return false };
                let (_, what) = self.hands.reads.swap_remove(i);
                if let Some(d) = d { self.hands.got.insert(what.into(), if what == "picture" { base(d) } else { String::from_utf8_lossy(d).into_owned() }.into()); }
                if self.hands.reads.is_empty() { let v = std::mem::take(&mut self.hands.got); if !v.is_empty() { self.web.tell("paste", Value::Object(v)); } }
                return true;
            }
            Event::Dropped { ref uris, x, y, .. } if self.on_web(x, y) => {
                let v: Vec<std::path::PathBuf> = uris.lines().filter_map(|l| qingqi::from_uri(l.trim())).collect();
                let (x, y) = self.web_at(x, y);
                self.dropping = false;
                if !v.is_empty() { self.web.tell("drop", json!({ "x": x, "y": y, "paths": v })); }
                w.redraw_briefly();
                return true;
            }
            _ => return false,
        }
        false
    }
    fn web_key(&mut self, k: &Key, m: Mods, again: bool, w: &mut Window) -> bool {
        self.hint.enough();
        let step = |s: &mut Self, to: &str| s.web.tell("step", json!({ "to": to }));
        // Those of every browser, wherever the caret is.
        match (k, m.ctrl, m.alt) {
            (Key::Command('l'), ..) => { self.web.at = At::Address; if let Some(e) = self.web.line() { e.set_selection(0, usize::MAX); } }
            (Key::Command('t'), ..) => self.web_act(Act::New, w),
            (Key::Command('w'), ..) => { let on = self.web.on; self.web_act(Act::Close(on), w); }
            (Key::Command('r'), ..) => step(self, if m.shift { "fresh" } else { "reload" }),
            (Key::Function(5), c, _) => step(self, if c { "fresh" } else { "reload" }),
            (Key::Left, false, true) | (Key::Back, ..) => step(self, "back"),
            (Key::Right, false, true) | (Key::Forward, ..) => step(self, "fwd"),
            (Key::Command('+' | '='), ..) => self.web.tell("zoom", json!({ "by": 1 })),
            (Key::Command('-'), ..) => self.web.tell("zoom", json!({ "by": -1 })),
            (Key::Command('0'), ..) => self.web.tell("zoom", json!({ "by": 0 })),
            (Key::Tab, true, _) | (Key::PageUp | Key::PageDown, true, _) => { let n = self.web.tabs.len(); if n > 1 { let i = self.web.tabs.iter().position(|t| t.id == self.web.on).unwrap_or(0); let to = if m.shift || *k == Key::PageUp { i + n - 1 } else { i + 1 } % n; let id = self.web.tabs[to].id; self.web.tell("tab", json!({ "id": id })); } }
            // The window's own.
            (Key::Command('q' | 'n'), ..) => return false,
            (Key::Command('b'), ..) if m.shift => return false,
            _ => match self.web.at {
                At::Address => match k {
                    Key::Enter => { let to = self.web.address.text.clone(); if !to.trim().is_empty() { self.web.at = At::Page; self.web.go(&to, m.alt); } }
                    Key::Escape => { self.web.restore(); if self.web.on != 0 { self.web.at = At::Page; } else { self.focus = Focus::Say; } }
                    Key::Tab => self.web.at = At::Page,
                    _ => return false,
                },
                At::Reply => match k { Key::Enter => self.web_act(Act::Answer(true), w), Key::Escape => self.web_act(Act::Answer(false), w), _ => return false },
                At::Page if self.web.asks.is_some() => match k { Key::Enter => self.web_act(Act::Answer(true), w), Key::Escape => self.web_act(Act::Answer(false), w), _ => {} },
                At::Page => {
                    if *k == Key::Command('v') { self.web_paste(w); return true; }
                    let (s, named) = match k { Key::Text(t) => (t.clone(), false), Key::Command(c) => (c.to_string(), false), Key::Function(n) => (format!("F{n}"), true), k => (format!("{k:?}"), true) };
                    self.web.tell("key", json!({ "key": s, "named": named, "mods": bits(m), "again": again }));
                    return true;
                }
            },
        }
        w.redraw_briefly();
        true
    }
    /// A menu takes the pointer, so the page won't hear of it when the button comes up.
    fn web_lift(&mut self) {
        if self.held != Some(Held::Web) { return; }
        self.held = None;
        if let (Some((x, y)), Some(b)) = (self.mouse, self.hands.button.take()) { let (x, y) = self.web_at(x, y); self.web.tell("up", json!({ "x": x, "y": y, "button": name(b), "clicks": 1, "mods": 0 })); }
    }
    fn web_paste(&mut self, w: &mut Window) {
        let f = w.formats();
        let has = |v: &[&str]| v.iter().find(|m| f.iter().any(|f| f == *m)).map(|m| m.to_string());
        self.hands.reads.clear();
        self.hands.got.clear();
        let text = has(&["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]);
        // A picture only by itself: programs that copy text add one of how it looks.
        for (what, m) in [("text", text.clone()), ("html", has(&["text/html"])), ("picture", has(&["image/png"]).filter(|_| text.is_none()))] { if let Some(m) = m { let n = w.read(&m); self.hands.reads.push((n, what)); } }
    }
    pub fn web_act(&mut self, a: Act, w: &mut Window) {
        match a {
            Act::Page => if self.web.on == 0 || self.web.tab().is_some_and(|t| t.url == "about:blank") { (self.focus, self.web.at) = (Focus::Web, At::Address); },
            Act::Address => (self.focus, self.web.at) = (Focus::Web, At::Address),
            Act::Reply => (self.focus, self.web.at) = (Focus::Web, At::Reply),
            Act::Step(to) => self.web.tell("step", json!({ "to": to })),
            Act::Tab(id) => self.web.tell("tab", json!({ "id": id })),
            Act::Close(id) => self.web.tell("close", json!({ "id": id })),
            Act::New => { self.focus = Focus::Web; self.web.at = At::Address; if self.web.runs() { self.web.tell("new", json!({})); } }
            Act::Halt(on) => { self.web.halted = on; self.web.tell("halt", json!({ "on": on })); }
            Act::Answer(yes) => { let t = self.web.asks.as_ref().filter(|q| yes && q.kind == "prompt").map(|_| self.web.reply.text.clone()); self.web.asks = None; self.web.at = At::Page; self.web.tell("answer", json!({ "yes": yes, "text": t })); }
            Act::Zoom(by) => self.web.tell("zoom", json!({ "by": by })),
            Act::Outside => if let Some(u) = self.web.tab().map(|t| t.url.clone()) { if crate::paths::open(&self.set.own.opener, std::ffi::OsStr::new(&u)).is_err() { self.tell(tr("没有能打开网页的程序")); } },
            Act::Shut => { self.web.end(); self.focus = Focus::Say; }
            Act::Again => { self.web.failed = None; self.web.go("about:blank", false); (self.focus, self.web.at) = (Focus::Web, At::Address); }
            Act::Copy(s) => { w.copy_text(&s); self.tell(tr!("已复制 {} 个字符", s.chars().count())); }
            Act::Open(u) => self.web.go(&u, true),
            Act::Edit(what) => self.web.tell("edit", json!({ "what": what })),
            Act::Paste => self.web_paste(w),
            Act::Pick(n, i) => self.web.tell("pick", json!({ "n": n, "i": i })),
            Act::Point(s) => { self.focus = Focus::Say; self.write(&s, false); }
            Act::More => {
                let (z, on) = (self.web.zoom, self.web.on != 0);
                let v = vec![entry(tr("新标签页"), Sign::Plus, "Ctrl+T", false, Act::New), entry(tr("在默认浏览器中打开"), Sign::Out, "", !on, Act::Outside), Row::Line,
                    entry(tr("放大"), Sign::Find, "Ctrl++", !on || z >= 3.0, Act::Zoom(1)), entry(tr("缩小"), Sign::Find, "Ctrl+-", !on || z <= 0.25, Act::Zoom(-1)), entry(tr!("原始大小（现在 {}%）", (z * 100.0).round()), Sign::Find, "Ctrl+0", !on || z == 1.0, Act::Zoom(0)), Row::Line,
                    if self.web.halted { entry(tr("让 AI 操作浏览器"), Sign::Tick, "", false, Act::Halt(false)) } else { entry(tr("不让 AI 操作浏览器"), Sign::No, "", false, Act::Halt(true)) }, Row::Line,
                    entry(tr("关闭浏览器"), Sign::Close, "", !self.web.runs(), Act::Shut)];
                self.drop("web-more", Side::Below, v);
            }
        }
        w.redraw_briefly();
    }
    fn web_news(&mut self, w: &mut Window) {
        for n in std::mem::take(&mut self.web.news) {
            let s = |v: &Value| v.as_str().unwrap_or_default().to_owned();
            let r = self.rect("web").unwrap_or_default();
            let place = |v: &Value| { let n = |i: usize| v[i].as_f64().unwrap_or(0.0) as f32; [r[0] + n(0).clamp(0.0, r[2]), r[1] + n(1).clamp(0.0, r[3]), n(2).clamp(1.0, r[2].max(1.0)), n(3).max(1.0)] };
            match n {
                News::Copy { text, html } => { let mut f: qingqi::window::Formats = ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING"].map(|m| (m.into(), text.as_bytes().to_vec())).into(); if let Some(h) = html { f.push(("text/html".into(), h.into_bytes())); } w.copy(f); }
                News::Say(s) => self.tell(s),
                News::Saved(n) => self.tell(tr!("已下载 {}", n)),
                News::Front => self.web_front(),
                News::Over => self.focus = Focus::Say,
                News::Failed => if self.focus == Focus::Web { self.focus = Focus::Say; },
                News::Files(v) => self.web_files(v),
                News::Choose(v) => {
                    let mut rows = vec![];
                    let mut of = String::new();
                    for (i, o) in v["v"].as_array().into_iter().flatten().enumerate().filter(|(_, o)| o["no"] != true) {
                        let g = s(&o["g"]);
                        if g != of { if !g.is_empty() { rows.push(Row::Head(g.clone())); } of = g; }
                        rows.push(Row::Do(Entry { label: s(&o["t"]), sign: None, key: String::new(), tick: Some(o["on"] == true), bad: false, off: o["off"] == true, cmd: Cmd::Web(Act::Pick(v["n"].as_i64().unwrap_or(0), i as i64)) }));
                    }
                    let at = place(&v["at"]);
                    self.web_lift();
                    self.pop(menu::From::Place, at, Side::Below, rows);
                    if let Some(m) = &mut self.menu { m.least = at[2]; m.most = self.look.h32 * 9.5; }
                }
                News::Menu(v) => {
                    let (link, pic, text) = (s(&v["link"]), s(&v["picture"]), s(&v["text"]));
                    let mut rows = vec![];
                    let from = self.web.tab().map(|t| t.url.clone()).unwrap_or_default();
                    if !link.is_empty() { if may_open(&from, &link) { rows.push(entry(tr("在新标签页中打开链接"), Sign::Web, "", false, Act::Open(link.clone()))); } rows.extend([entry(tr("复制链接"), Sign::Copy, "", false, Act::Copy(link)), Row::Line]); }
                    if !pic.is_empty() { if may_open(&from, &pic) { rows.extend([entry(tr("在新标签页中打开图片"), Sign::Pic, "", false, Act::Open(pic.clone())), entry(tr("复制图片地址"), Sign::Copy, "", false, Act::Copy(pic))]); } rows.push(Row::Line); }
                    let writes = v["writes"] == true;
                    if writes { rows.push(entry(tr("剪切"), Sign::Diff, "Ctrl+X", text.is_empty(), Act::Edit("cut"))); }
                    if writes || !text.is_empty() { rows.push(entry(tr("复制"), Sign::Copy, "Ctrl+C", text.is_empty(), Act::Edit("copy"))); }
                    if writes { rows.push(entry(tr("粘贴"), Sign::File, "Ctrl+V", false, Act::Paste)); }
                    if writes || !text.is_empty() { rows.extend([entry(tr("全选"), Sign::Chats, "Ctrl+A", false, Act::Edit("all")), Row::Line]); }
                    if rows.is_empty() { rows.extend([entry(tr("后退"), Sign::Left, "Alt+←", !self.web.back, Act::Step("back")), entry(tr("前进"), Sign::Right, "Alt+→", !self.web.fwd, Act::Step("fwd")), entry(tr("刷新"), Sign::Again, "Ctrl+R", false, Act::Step("reload")), Row::Line]); }
                    let (path, words) = (s(&v["is"]["path"]), s(&v["is"]["text"]));
                    let url = self.web.tab().map(|t| t.url.clone()).unwrap_or_default();
                    rows.push(entry(tr("在消息里引用这里"), Sign::Chats, "", path.is_empty(), Act::Point(if words.is_empty() { tr!("（网页 {} 里的 `{}`）", url, path) } else { tr!("（网页 {} 里的 `{}`，内容是“{}”）", url, path, words) })));
                    let at = place(&v["at"]);
                    self.web_lift();
                    self.pop(menu::From::Place, [at[0], at[1], 1.0, 1.0], Side::Below, rows);
                }
            }
        }
    }
}
fn name(b: Button) -> &'static str { match b { Button::Right => "right", Button::Middle => "middle", _ => "left" } }
fn base(b: &[u8]) -> String {
    let t = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { s.push(if i <= c.len() { t[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); } }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn whose_it_is() {
        assert_eq!([host("https://www.example.com/a?b"), host("http://localhost:3000"), host("file:///a")], ["example.com", "localhost:3000", ""]);
        assert!(is_open("http://example.com/") && !is_open("https://example.com/") && !is_open("http://localhost:3000/") && is_open("http://10.evil.com/") && is_open("http://localhost.evil.com") && is_open("http://localhost@evil.com/") && !is_open("http://192.168.1.4:80/") && !is_open("http://[::1]:3/") && !is_open("http://a.localhost:1/") && !is_open("file:///a"));
        assert!(may_open("https://a/", "https://b/") && !may_open("https://a/", "file:///etc/passwd") && may_open("file:///a", "file:///b") && !may_open("https://a/", "chrome://settings") && !may_open("https://a/", "mailto:a@b"));
        assert_eq!([base(b"a"), base(b"abc")], ["YQ==", "YWJj"]);
        assert_eq!(bits(Mods { ctrl: true, shift: true, ..Mods::default() }), 10);
    }
}
