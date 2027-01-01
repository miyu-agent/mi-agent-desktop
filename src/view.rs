//! How the window looks around the conversation: the sidebar, the line at the top, the field at the bottom, pages, dialogs and what lies over it all.

use qingqi::area::Set as Letters;
use qingqi::el::{self, Color, Cut, col, field, picture, row, text};
use qingqi::paint::Painter;

use crate::app::{App, Dialog, Do, Focus, Page, Shape};
use crate::bend::mark;
use crate::desk::{Session, Stage, unix};
use crate::flow::{behind, turning};
use crate::git::Op;
use crate::head::Head;
use crate::keep::{name, short};
use crate::look::{a, mix, over};
use crate::past::Picker;
use crate::pics::{Seen, Shot};
use crate::say::{SEP, context};
use crate::settings::{Press, Topic};
use crate::signs::Sign;
use crate::words::{known, tr, tr_as, zh};

pub type El = el::El<Do>;

pub const HEAD: f32 = 54.0;
/// How far the button for the sidebar is from the edge of the window.
const FOLD: f32 = 8.0;
/// The room around what's written, in the field.
pub const FIELD: [f32; 4] = [14.0, 12.0, 14.0, 6.0];
/// How high something in the list of all sessions is.
pub const ROW: f32 = 48.0;

/// The conversation is at least this wide where something is beside it. While the user pulls at the edge it may get narrower, down to the other.
pub const BESIDE: (f32, f32) = (640.0, 480.0);
/// How much of the room the folder and the branch get, by how much they want.
fn share(room: f32, dir: f32, on: f32) -> (f32, f32) {
    /// Less of one says nothing.
    const LEAST: f32 = 96.0;
    if on == 0.0 { return (dir.min(room), 0.0); }
    if dir + on <= room { return (dir, on); }
    let least = dir.min(136.0);
    if room >= least + on { return (room - on, on); }
    if room >= least + LEAST { return (least, room - least); }
    // There isn't room for both. Where it is can be seen elsewhere as well, but not which branch.
    (0.0, on.min(room))
}

impl App {
    pub fn t(&self, s: impl Into<String>, c: Color) -> El { text(s, self.look.t3, c).cut(Cut::End) }
    pub fn small(&self, s: impl Into<String>, c: Color) -> El { text(s, self.look.t4, c).cut(Cut::End) }
    pub fn sign(&self, s: Sign, size: f32, c: Color) -> El { picture(Some(self.signs.get(s, (size * self.k).round() as u32)), size, c) }
    pub fn spin(&self, size: f32) -> El { self.turns.set(true); picture(Some(self.signs.spin(turning(self.born).0, (size * self.k).round() as u32)), size, self.tone.dim) }
    /// A button that's only a sign.
    pub fn button(&self, s: Sign, size: f32, round: f32, sign: f32, key: &str, hint: &str, act: Do) -> El {
        let on = self.hot == key || self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button(key.into()));
        row().size(size, size).radius(round).center().key(key).label(hint).hint(hint).hover(self.tone.over).press(self.tone.press).fill(if on && self.hot != key { self.tone.over } else { [0; 4] }).on_press(act).child(self.sign(s, sign, if on { self.tone.ink } else { self.tone.dim }))
    }
    pub fn plain(&self, label: &str, sign: Option<Sign>, key: &str, act: Do) -> El {
        let l = &self.look;
        row().h(l.h36).px(14.0).gap(7.0).radius(l.r10).center_y().key(key).label(label).fill(self.tone.soft).hover(self.tone.over).press(self.tone.press).on_press(act).children(sign.map(|s| self.sign(s, 15.0, self.tone.ink))).child(self.t(label, self.tone.ink))
    }
    pub fn main(&self, label: &str, key: &str, act: Do) -> El { let l = &self.look; row().h(l.h36).px(14.0).radius(l.r10).center_y().key(key).label(label).fill(self.tone.accent).hover(a(self.tone.on, 0.08)).press(a(self.tone.on, 0.15)).on_press(act).child(self.t(label, self.tone.on)) }

    // ---------- The sidebar ----------

    /// What goes on in a session, or waits to be looked at: its sign, and how that's said.
    fn mark(&self, s: &Session) -> Option<(El, String, Color)> {
        let t = &self.tone;
        Some(if s.busy.is_some() { (self.spin(15.0), tr("运行中").into(), t.dim) }
        else if s.jobs > 0 { (self.spin(15.0), tr!("{} 个后台任务", s.at_work()), t.dim) }
        else if s.mark { (self.sign(Sign::Bad, 15.0, t.bad), tr("出错").into(), t.bad) }
        else if self.keep.unread.contains(&s.id) { (el::el().size(7.0, 7.0).radius(3.5).fill(t.ink), tr("未读").into(), t.dim) }
        else if let Some(n) = &s.timer { (self.sign(Sign::Clock, 14.0, t.dim), format!("{}{}", if n.once { tr("定时触发") } else { tr("循环") }, n.next.map_or(String::new(), |n| format!(" {}", moment(n, false)))), t.dim) }
        else { return None })
    }
    /// One in the sidebar, which is `inside` something by so much. What goes on in it is at its end, where its button is under the pointer. Without either, its title has all of the room.
    fn session(&self, s: &Session, inside: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (key, more) = (format!("s-{}", s.id), format!("m-{}", s.id));
        let on = self.page == Page::Talk && self.desk.now.as_ref() == Some(&s.id);
        let open = self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button(more.clone()));
        let hot = self.hot == key || self.hot == more || open;
        let picked = self.picked.contains(&s.id);
        let title = self.titled(s);
        let end = if hot { Some(self.button(Sign::More, 26.0, l.r6, 15.0, &more, tr("更多"), Do::More(s.id.clone()))) } else { self.mark(s).map(|m| row().size(26.0, 26.0).center().child(m.0)) };
        let e = row().key(&*key).label(&*title).w_full().h(l.h34).pl(10.0 + inside).pr(if end.is_some() { 4.0 } else { 10.0 }).gap(6.0).radius(l.r10).center_y().fill(if picked && !on { t.picked } else if hot && !on && self.hot != key { t.over } else { [0; 4] }).hover(if on { [0; 4] } else { t.over }).on_press(Do::Open(s.id.clone())).child(self.t(title, t.ink).grow(1.0)).children(end);
        col().w_full().pb(1.0).child(e)
    }
    /// What it's called. mi takes the beginning of what was said first, and doesn't say that there was more.
    pub fn titled(&self, s: &Session) -> String { let mut t = named(&s.title); if crate::search::is_cut(&s.id, &s.title, s.busy.is_some()) { t.push('…'); } t }
    /// The sessions in the sidebar, from top to bottom: those that are pinned, those of each project, and all others with when they were used.
    fn shelves(&self) -> (Vec<&Session>, Vec<(&String, Vec<&Session>)>, Vec<(usize, &Session)>) {
        let k = &self.keep;
        let day = midnight();
        (k.pins.iter().filter_map(|p| self.desk.listed().find(|s| s.id == *p)).collect(),
            k.projects.iter().map(|d| (d, self.desk.listed().filter(|s| s.dir == *d && !k.pins.contains(&s.id)).take(MOST).collect())).collect(),
            self.desk.listed().filter(|s| !k.projects.contains(&s.dir) && !k.pins.contains(&s.id)).take(MOST).map(|s| (if s.at >= day { 0 } else if s.at >= day - 6 * 86400 { 1 } else { 2 }, s)).collect())
    }
    /// Those that can be seen in the sidebar, or on the page of all, in their order.
    pub fn order(&self, page: bool) -> Vec<String> {
        if page { return self.found().iter().map(|s| s.id.clone()).collect(); }
        let (pins, projects, rest) = self.shelves();
        pins.into_iter().chain(projects.into_iter().filter(|p| self.keep.open.contains(p.0)).flat_map(|p| p.1)).chain(rest.into_iter().map(|r| r.1)).map(|s| s.id.clone()).collect()
    }
    /// Those on the page of all that are looked for.
    fn found(&self) -> Vec<&Session> {
        let f = self.find.text.trim();
        self.desk.listed().filter(|s| match self.filter { 1 => s.busy.is_some() || s.jobs > 0, 2 => self.keep.unread.contains(&s.id) || s.mark, 3 => s.timer.is_some(), _ => true } && (f.is_empty() || crate::app::names(s, f) || self.hunt.hit(&s.id).is_some())).collect()
    }
    /// What can be done with several at once.
    fn several(&self) -> El {
        let (l, t) = (&self.look, &self.tone);
        let pins = self.picked.iter().all(|p| self.keep.pins.contains(p));
        row().key("several").on_press(Do::Nothing).w_full().h(l.h38).pl(12.0).pr(3.0).gap(2.0).center_y().radius(l.r12).fill(t.soft)
            .child(self.t(tr!("已选 {} 个", self.picked.len()), t.ink).grow(1.0))
            .child(self.button(Sign::Pin, l.h32, l.r10, 15.0, "pin-all", if pins { tr("取消置顶") } else { tr("置顶") }, Do::PinAll))
            .child(self.button(Sign::Bin, l.h32, l.r10, 15.0, "delete-all", tr("删除…（Delete）"), Do::DeleteAll))
            .child(self.button(Sign::Close, l.h32, l.r10, 14.0, "pick-none", tr("取消选择（Esc）"), Do::PickNone))
    }
    fn group(&self, s: &str) -> El { row().w_full().h(38.0).pt(8.0).pl(10.0).center_y().child(self.small(s, self.tone.faint)) }
    /// `at` is where its corner is in the window: the button for it is always in the same place there, and the rows are as far down as ever.
    fn side(&self, w: f32, h: f32, at: (f32, f32)) -> El {
        let (l, t, k) = (&self.look, &self.tone, &self.keep);
        let nav = |s: Sign, label: &str, keys: &str, key: &str, on: bool, act: Do| row().key(key).label(label).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(if on { [0; 4] } else { t.over }).on_press(act).child(self.sign(s, 17.0, t.dim)).child(self.t(label, t.ink).grow(1.0)).children((self.hot == key && !keys.is_empty()).then(|| self.small(keys, t.faint)));
        let (pins, projects, rest) = self.shelves();
        let mut v: Vec<El> = vec![];
        if !pins.is_empty() { v.push(self.group(tr_as("置顶", "group"))); v.extend(pins.iter().map(|s| self.session(s, 0.0))); }
        if !projects.is_empty() { v.push(self.group(tr("项目"))); }
        for (d, all) in projects {
            let (key, new, open) = (format!("p-{d}"), format!("pn-{d}"), k.open.contains(d));
            let hot = self.hot == key || self.hot == new;
            v.push(col().w_full().pb(1.0).child(row().key(&*key).label(name(d)).w_full().h(l.h34).pl(10.0).pr(4.0).gap(10.0).radius(l.r10).center_y().fill(if hot && self.hot != key { t.over } else { [0; 4] }).hover(t.over).on_press(Do::Project(d.clone())).child(self.sign(if open { Sign::Dirs } else { Sign::Dir }, 16.0, t.dim)).child(self.t(name(d), t.ink).grow(1.0)).children(hot.then(|| self.button(Sign::Plus, 26.0, l.r6, 14.0, &new, tr("在此项目中新建会话"), Do::New(Some(d.clone())))))));
            // They come out from below it.
            let f = self.opens.get(d).map_or(open as u8 as f32, |b| b.now());
            if f <= 0.0 { continue; }
            let high = if all.is_empty() { 28.0 } else { all.len() as f32 * (l.h34 + 1.0) };
            let c: Vec<El> = if all.is_empty() { vec![row().w_full().h(28.0).pl(10.0 + INSIDE).center_y().child(self.small(tr("暂无会话"), t.faint))] } else { all.iter().map(|s| self.session(s, INSIDE)).collect() };
            if f >= 1.0 { v.extend(c); } else { v.push(col().w_full().h((high * f).round()).scroll(0.0).children(c).shown(f)); }
        }
        let mut of = None;
        for (g, s) in rest {
            if of != Some(g) { of = Some(g); v.push(self.group([tr("今天"), tr("近 7 天"), tr("更早")][g])); }
            v.push(self.session(s, 0.0));
        }
        if v.is_empty() && self.desk.listed { v.push(row().w_full().h(60.0).pl(10.0).center_y().child(self.t(tr("暂无会话"), t.faint))); }
        let dark = self.is_dark();
        let on = match self.page { Page::Talk if self.is_home() => Some("nav-new".into()), Page::Talk => self.desk.now.as_ref().map(|n| format!("s-{n}")), Page::All => Some("nav-all".into()), Page::Projects => Some("nav-projects".into()) };
        col().w(w).h(h).key("side").on_press(Do::Nothing).child(mark("side", on.as_deref(), l.r10, t.pick))
            // The name is gone by the time it gets to the button, which stays where it is.
            .child(row().w_full().h(HEAD - 2.0 * at.1).pl(FOLD - at.0 + l.h38 + 8.0).pr(8.0).center_y().child(text(crate::own::SHOWN, l.t2, t.ink).bold().shown(if at.1 > 0.0 { 1.0 } else { (1.0 - (1.0 - self.slid()) * w / 20.0).clamp(0.0, 1.0) })))
            .child(col().w_full().px(8.0).pt(2.0 + at.1).pb(8.0)
                .child(nav(Sign::Plus, tr("新建会话"), "Ctrl+N", "nav-new", self.page == Page::Talk && self.is_home(), Do::New(None)))
                .child(nav(Sign::Find, tr("搜索"), "Ctrl+K", "nav-hunt", false, Do::Hunt))
                .child(nav(Sign::Chats, tr("全部会话"), "", "nav-all", self.page == Page::All, Do::Page(Page::All)))
                .child(nav(Sign::Dir, tr("项目"), "", "nav-projects", self.page == Page::Projects, Do::Page(Page::Projects))))
            .child(col().w_full().grow(1.0).key("list").px(8.0).pb(14.0).scroll(self.list.at).children(v))
            .children((!self.picked.is_empty() && self.page != Page::All).then(|| row().w_full().px(8.0).child(self.several())))
            // As near to each other as the tabs of the panel are.
            .child(row().w_full().h(l.h38 + 16.0).px(12.0).center_y().child(el::el().grow(1.0)).child(self.button(Sign::Gear, 30.0, l.r10 - 2.0, 17.0, "settings", tr("设置（Ctrl+,）"), Do::Set(Press::Begin(Topic::Common)))).child(self.button(if dark { Sign::Sun } else { Sign::Moon }, 30.0, l.r10 - 2.0, 17.0, "look", if dark { tr("切换到浅色") } else { tr("切换到深色") }, Do::Look)))
    }

    // ---------- The line at the top ----------

    fn head(&self, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        // The button for the sidebar is there as long as that's away.
        let mut e = row().w_full().h(HEAD).pl((FOLD + l.h38 + 4.0 - s.side).max(8.0)).pr(8.0).gap(4.0).center_y();
        if self.page == Page::Talk && let Some(n) = self.desk.current().filter(|n| !n.fresh) {
            if let Some(r) = self.desk.root().filter(|r| r.id != n.id) {
                // A subagent, and what sent it.
                e = e.child(row().key("back").label(tr("主会话")).hint(tr("返回主会话")).h(l.h38).px(10.0).gap(7.0).radius(l.r12).center_y().hover(t.over).on_press(Do::Into(String::new())).child(self.sign(Sign::Left, 13.0, t.dim)).child(text(self.titled(r), l.t3, t.dim).cut(Cut::Middle)))
                    .child(self.t("/", t.faint)).child(row().h(l.h38).px(8.0).center_y().child(self.t(named(&n.title), t.ink)));
                return self.aside(e);
            }
            let project = self.keep.projects.contains(&n.dir) && !s.slim;
            let mut b = row().key("title").label(tr("会话")).h(l.h38).px(10.0).gap(7.0).radius(l.r12).center_y().hover(t.over).on_press(Do::More(n.id.clone()));
            if project { b = b.child(self.sign(Sign::Dir, 15.0, t.dim)).child(self.t(format!("{} /", name(&n.dir)), t.dim)); }
            e = e.child(b.child(self.t(self.titled(n), t.ink)));
        }
        self.aside(e)
    }
    /// With the button for what's at the right.
    fn aside(&self, e: El) -> El {
        if !self.has_panel() || self.has_out() && self.fits() { return e; }
        e.child(el::el().grow(1.0)).child(self.button(Sign::Aside, self.look.h38, self.look.r12, 17.0, "panel-out", tr("展开右栏（Ctrl+Shift+B）"), Do::Panel))
    }

    // ---------- The field at the bottom ----------

    pub fn letters(&self) -> Letters { Letters { size: self.look.t3, line: self.look.t3 * 1.55 } }
    fn chip(&self, f: &crate::talk::File, i: usize) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (key, name, pic) = (format!("file-{i}"), f.said(), f.picture);
        if let Some(s) = f.src.as_ref().and_then(|p| self.pics.of(p)) {
            let (w, h) = s.fit(72.0 * self.k, 40.0 * self.k);
            return row().h(48.0).pl(4.0).pr(4.0).gap(8.0).radius(l.r10).center_y().fill(t.soft).child(self.shot(&s, w, h, l.r6).key(format!("shot-{i}")).label(tr("查看大图")).hint(tr("查看大图")).on_press(Do::Show(s.file.clone()))).child(text(name, l.t3, t.ink).cut(Cut::Middle)).child(self.button(Sign::Close, 24.0, l.r6, 12.0, &key, tr("移除"), Do::Unfile(i)));
        }
        row().h(32.0).pl(10.0).pr(4.0).gap(6.0).radius(l.r6).center_y().fill(t.soft).child(if pic { self.sign(Sign::Pic, 15.0, t.dim) } else { self.logo(name, 15.0) }).child(text(name, l.t3, t.ink).cut(Cut::Middle)).child(self.button(Sign::Close, 24.0, l.r6, 12.0, &key, tr("移除"), Do::Unfile(i)))
    }
    /// A picture in so many pixels.
    pub fn shot(&self, s: &Shot, w: f32, h: f32, round: f32) -> El {
        let t = &self.tone;
        let e = el::el().size(w / self.k, h / self.k).radius(round);
        let of = |i, f: f32| picture(Some(i), 1.0, [255, 255, 255, (f * 255.0) as u8]).size(w / self.k, h / self.k).pin(Some(0.0), Some(0.0), None, None);
        // What's drawn here is made for its own ground.
        let own = crate::figs::is_one(&s.file).then(|| over(t.view, t.code));
        match self.pics.see(s, w, h, round * self.k) {
            Seen::Here(i, f, clear) => { if f < 1.0 { self.comes.set(true); } if f < 1.0 || clear.is_some() { e.fill(own.unwrap_or_else(|| behind(clear, t))) } else { e }.child(of(i, f)) }
            Seen::Waits(i) => e.fill(own.unwrap_or(t.code)).children(i.map(|i| of(i, 1.0))),
            Seen::Bad => e.fill(t.code).center().child(self.sign(Sign::Pic, 16.0, t.faint)),
        }
    }
    /// One picture over all the rest, as large as there's room for.
    fn large(&self, p: &std::path::Path, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        const TOP: f32 = 56.0;
        let name = if crate::figs::is_one(p) { "mermaid".into() } else { p.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned()) };
        let about = self.pics.of(p);
        let size = about.as_ref().map(|s| if s.any { String::new() } else { format!("{} × {}", s.w, s.h) }).unwrap_or_default();
        let e = col().key("shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(t.shade).on_press(Do::No)
            .child(row().w_full().h(TOP).pl(16.0).pr(9.0).gap(4.0).center_y().fill(mix(t.view, t.ink, 0.04)).key("picture-bar").on_press(Do::Nothing).child(self.sign(Sign::Pic, 16.0, t.dim)).child(row().grow(1.0).pl(6.0).gap(10.0).center_y().child(text(name, l.t3, t.ink).cut(Cut::Middle)).child(self.small(size, t.dim))).child(self.plain(tr("用其他程序打开"), None, "outside", Do::Outside(p.into()))).child(self.button(Sign::Close, l.h38, l.r12, 16.0, "no", tr("关闭（Esc）"), Do::No)));
        let room = col().w_full().grow(1.0).center();
        e.child(match about {
            Some(o) => { let (w, h) = o.fit((s.w - 32.0).max(40.0) * self.k, (s.h - TOP - 32.0).max(40.0) * self.k); room.child(self.shot(&o, w, h, l.r10).key("picture").on_press(Do::Nothing)) }
            None => room.child(self.t(tr("文件不存在"), t.dim)),
        })
    }
    fn dock(&self, p: &mut Painter, w: f32, high: f32, home: bool) -> El {
        let (l, t) = (&self.look, &self.tone);
        let s = self.desk.current();
        let busy = s.is_some_and(|s| s.busy.is_some());
        let empty = self.area.edit.text.trim().is_empty() && self.files.is_empty();
        let mut e = col().w(w).key("dock").on_press(Do::Say);
        if home {
            let of = self.at_home();
            let name = self.desk.presets.iter().find(|p| p.id == of.1 || of.1.is_empty() && p.id == self.desk.usual).map_or(tr("预设"), |p| &p.name);
            let b = |s: Sign, label: String, key: &str, hint: &str, act: Do| row().key(key).label(hint).hint(hint).h(l.h36).px(12.0).gap(7.0).radius(l.r10).center_y().fill(t.soft).hover(t.over).on_press(act).child(self.sign(s, 14.0, t.dim)).child(text(label, l.t3, t.ink).cut(Cut::Path));
            let set = (self.desk.presets.len() > 1).then(|| b(Sign::Set, name.into(), "preset", tr("预设"), Do::Preset));
            let place = |cut: bool| b(Sign::Dir, short(&of.0), "where", if cut { &of.0 } else { tr("工作目录") }, Do::Where);
            let on = self.head.1.as_ref().filter(|_| self.head.0 == of.0).map(|h| self.branch(h, true));
            let room = w - 4.0 - set.as_ref().map_or(0.0, |e| e.wide(p, self.k, w) + 7.0) - if on.is_some() { 7.0 } else { 0.0 };
            let wants = place(false).wide(p, self.k, 1e5);
            let (dir_w, on_w) = match share(room.max(0.0), wants, on.as_ref().map_or(0.0, |e| e.wide(p, self.k, 1e5))) { (0.0, _) => (wants.min(room + 7.0).max(0.0), 0.0), v => v };
            e = e.child(row().w_full().px(2.0).pb(9.0).gap(7.0).children(set).child(place(dir_w + 0.5 < wants).w(dir_w.ceil())).children(on.filter(|_| on_w > 0.0).map(|e| e.w(on_w.ceil()))));
        }
        if let Some(s) = s.filter(|_| !home) {
            let (last, none) = (s.waits().count(), s.waits().next().is_none());
            // What it says is written by hand, as light runs along it.
            if s.busy.is_some() || s.timer.is_some() {
                let mut o = row().key("pulse").w_full().h(self.look.t3 * 1.5 + if none { 12.0 } else { 6.0 }).pb(if none { 8.0 } else { 2.0 }).center_y().child(el::el().grow(1.0));
                // When something is done next, as in the terminal: nothing counts down, so nothing has to be drawn for it.
                if let Some(n) = &s.timer {
                    let on = self.hot == "timer" || self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button("timer".into()));
                    let c = if on { t.ink } else { t.dim };
                    let said = if n.once { tr("定时触发") } else { tr("循环") };
                    o = o.child(row().key("timer").label(said).hint(said).h(24.0).px(8.0).gap(6.0).radius(l.r6).center_y().fill(if on && self.hot != "timer" { t.over } else { [0; 4] }).hover(t.over).on_press(Do::Timer).child(self.sign(Sign::Clock, 14.0, c)).children(n.next.map(|n| self.small(moment(n, false), c))));
                }
                e = e.child(o);
            }
            // One row for each that waits, under what's said while it works.
            for (i, n) in s.waits().enumerate() {
                let key = format!("q-{i}");
                let label = n.text.split_whitespace().collect::<Vec<_>>().join(" ");
                let pics = n.files.iter().filter_map(|f| self.pics.of(f.file.src.as_ref()?)).take(4).map(|s| { let (w, h) = s.fit(28.0 * self.k, 18.0 * self.k); self.shot(&s, w, h, 3.0) }).collect::<Vec<_>>();
                let names = n.files.iter().filter(|f| f.file.src.as_ref().is_none_or(|p| self.pics.of(p).is_none())).map(|f| format!("[{}]", f.file.said())).collect::<Vec<_>>().join(" ");
                let label = [names, label].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                let on = self.hot == key;
                e = e.child(row().key(&*key).label(tr("点击撤回")).w_full().h(self.look.t3 * 1.5 + 4.0).px(14.0).gap(8.0).radius(l.r6).center_y().hover(t.over).on_press(Do::Unsay(i)).child(self.sign(Sign::Then, 14.0, t.faint)).children(pics).child(self.t(label, if on { t.ink } else { t.dim }).grow(1.0)).children(if on { Some(self.small(tr("点击撤回"), t.dim)) } else { (i == 0).then(|| self.small(if !self.desk.says { tr("这一轮结束后发送") } else if s.runs() { tr("命令结束后发送") } else { "" }, t.faint)) }));
                if i + 1 == last { e = e.child(el::el().h(8.0)); }
            }
        }
        if let Some(d) = self.edit.as_ref().filter(|_| !home) {
            let later = s.map_or(0, |s| s.turns.iter().rev().take_while(|t| t.key != d.key).count());
                e = e.child(row().w_full().h(34.0).pl(12.0).pr(4.0).pb(4.0).gap(8.0).center_y().child(self.sign(Sign::Pen, 14.0, t.dim)).child(self.small(tr("正在编辑"), t.ink)).child(self.small(if later > 0 { tr!("发送后重新回答，后面的 {} 轮会移除", later) } else { tr("发送后重新回答").into() }, t.dim).grow(1.0)).child(self.button(Sign::Close, 26.0, l.r6, 13.0, "unedit", tr("取消编辑（Esc）"), Do::Unedit)));
        }
        let used = self.focus == Focus::Say && self.dialog.is_none();
        let mut b = col().w_full().key("box").radius(l.r12).fill(if self.dropping { t.pick } else if used { t.used } else { t.soft }).on_press(Do::Say);
        if !self.files.is_empty() {
            // As many in a row as there's room for.
            let mut rows: Vec<El> = vec![];
            for (i, c) in self.files.chunks(((w / 190.0) as usize).max(1)).enumerate() { rows.push(row().w_full().px(8.0).pt(8.0).gap(6.0).children(c.iter().enumerate().map(|(j, f)| self.chip(&f.file, i * ((w / 190.0) as usize).max(1) + j)))); }
            b = b.children(rows);
        }
        let model = s.or(self.desk.fresh.as_deref().and_then(|f| self.desk.get(f))).map(|s| (&s.model, &s.effort)).filter(|m| m.0.all.iter().any(|o| !o.0.is_empty()) || !m.0.now.is_empty());
        // A subagent only takes words, and keeps its model.
        let own = s.is_none_or(|s| s.agent.is_none());
        let mut tools = row().w_full().h(l.h32 + 8.0).px(8.0).pb(8.0).gap(2.0).center_y().children(own.then(|| self.button(Sign::Plus, l.h32, l.r6, 17.0, "attach", tr("添加附件，导出会话"), Do::Attach)));
        if let Some((m, e)) = model.filter(|_| own) {
            let name = if m.now.is_empty() { tr("未设置模型") } else { m.all.iter().find(|o| o.0 == m.now).map_or(m.now.as_str(), |o| &o.1) };
            let on = self.hot == "model" || self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button("model".into()));
            let c = if on { t.ink } else { t.dim };
            tools = tools.child(row().key("model").label(tr("模型和思考强度")).hint(tr("模型和思考强度")).h(l.h32).px(10.0).gap(7.0).radius(l.r6).center_y().fill(if on && self.hot != "model" { t.over } else { [0; 4] }).hover(t.over).on_press(Do::Model).child(text(name, l.t3, c).cut(Cut::Middle)).children(e.all.iter().find(|o| o.0 == e.now && o.0 != "default").filter(|_| w > 420.0).map(|o| self.t(o.1.as_str(), t.faint))).child(self.sign(Sign::Down, 13.0, t.faint)));
        }
        tools = tools.child(el::el().grow(1.0));
        // It's one button. What it does and shows depends on whether there's something to send, and whether something can be stopped.
        let (d, stops) = (l.h32 - 4.0, busy && empty);
        let (f, g) = (self.stops.now(), self.sends_now.now());
        let mut o = row().size(d, d).radius(d / 2.0).fill(mix(mix(t.soft, t.accent, g), a(t.bad, 0.2), f));
        if stops { o = o.key("send").label(tr("中断")).hint(tr("中断（按两次 Esc）")).hover(a(t.bad, 0.1)).press(a(t.bad, 0.18)).on_press(Do::Stop); }
        else if !empty { o = o.key("send").label(tr("发送")).hint(match (busy, s.is_some_and(|s| s.runs())) { (false, _) => tr("发送（Enter）"), (_, true) if self.desk.says => tr("命令结束后发送（Ctrl+Enter 立即发送）"), (_, true) => tr("这一轮结束后发送（Ctrl+Enter 立即发送）"), _ if self.desk.says => tr("立即发送（Enter）"), _ => tr("这一轮结束后发送") }).hover(a(t.on, 0.1)).press(a(t.on, 0.18)).on_press(Do::Send); }
        let (i, q) = ((d - 16.0) / 2.0, 10.0 * (0.5 + 0.5 * f));
        if f < 1.0 { o = o.child(self.sign(Sign::Send, 16.0, mix(t.faint, t.on, g)).pin(Some(i), Some(i), None, None).shown(1.0 - f)); }
        if f > 0.0 { o = o.child(el::el().size(q, q).radius(q * 0.28).fill(t.bad).pin(Some((d - q) / 2.0), Some((d - q) / 2.0), None, None).shown(f)); }
        tools = tools.child(o);
        b = b.child(col().w_full().h(high + FIELD[1] + FIELD[3]).pl(FIELD[0]).pt(FIELD[1]).pr(FIELD[2]).pb(FIELD[3]).key("say").on_press(Do::Say).child(el::el().key("text").w_full().h(high))).child(tools);
        e = e.child(b);
        e.child(self.under(p, s.filter(|_| !home), w))
    }
    /// The branch that a folder is on, as a button.
    fn branch(&self, h: &Head, home: bool) -> El {
        let (l, t) = (&self.look, &self.tone);
        let open = self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button("branch".into()));
        let (size, ink) = if home { (l.t3, t.ink) } else { (l.t4, t.dim) };
        let e = row().key("branch").label(tr("分支")).hint(tr!("{}，点击切换", h.about())).on_press(Do::Branch).radius(l.r10).center_y().hover(t.over).child(self.sign(Sign::Branch, 14.0, t.dim)).child(text(h.text(), size, if h.doing.is_some() { t.warn } else { ink }).cut(Cut::Middle));
        // Among those for a new session it looks as they do.
        if home { e.h(l.h36).px(12.0).gap(7.0).fill(t.soft) } else { e.h(28.0).px(10.0).gap(6.0).fill(if open { t.over } else { [0; 4] }) }
    }
    fn under(&self, p: &mut Painter, s: Option<&Session>, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = row().w_full().h(36.0).px(4.0).pt(4.0).gap(2.0).center_y();
        let Some(s) = s else { return e };
        let b = |key: &str, hint: &str, act: Do| { let on = self.menu.as_ref().is_some_and(|m| m.from == crate::menu::From::Button(key.into())); row().key(key).label(hint).hint(hint).h(28.0).px(10.0).gap(6.0).radius(l.r10).center_y().fill(if on { t.over } else { [0; 4] }).hover(t.over).on_press(act) };
        let mut e = e;
        if self.desk.presets.len() > 1 && !s.preset.1.is_empty() { e = e.child(b("preset", tr("预设"), Do::Preset).child(self.sign(Sign::Set, 13.0, t.dim)).child(self.small(s.preset.1.as_str(), t.dim))); }
        let mut end: Vec<El> = vec![];
        if s.jobs > 0 && !(self.has_out() && self.panel.tab == crate::panel::Tab::Tasks) { end.push(b("jobs", tr("后台命令和子代理"), Do::Tasks).child(self.spin(14.0)).child(self.small(tr!("{} 个后台任务", s.at_work()), t.dim))); }
        let u = &s.usage;
        if u.used > 0 {
            let near = u.size > 0 && u.used * 800 >= u.size * u.line.unwrap_or(80) * 7;
            // Both as they are in the terminal.
            let more = if u.parts.is_empty() || w < 560.0 { String::new() } else { format!("{SEP}{}", u.parts.join(SEP)) };
            let o = b("usage", tr("上下文和用量"), Do::Usage).child(row().child(self.small(context(u.used, u.size), if near || u.bad { t.warn } else { t.dim })).child(self.small(more, t.dim)));
            end.push(o);
        }
        // The folder gets shorter first when there's no room for everything, and then the branch. What it costs always stays.
        let place = |hint: String| b("where", tr("工作目录"), Do::Where).hint(hint).child(self.sign(Sign::Dir, 14.0, t.dim)).child(text(short(&s.dir), l.t4, t.dim).cut(Cut::Path));
        let head = self.head.1.as_ref().filter(|_| self.head.0 == s.dir);
        // Where even that doesn't have room, the preset goes.
        if e.kids.iter().chain(&end).map(|e| e.wide(p, self.k, 1e5) + 2.0).sum::<f32>() + 40.0 > w { e.kids.clear(); }
        let used: f32 = e.kids.iter().chain(&end).map(|e| e.wide(p, self.k, w) + 2.0).sum();
        let room = (w - 8.0 - used - 2.0).max(0.0);
        let (dir, on) = (place(String::new()).wide(p, self.k, 1e5), head.map_or(0.0, |h| self.branch(h, false).wide(p, self.k, 1e5)));
        let (dir_w, on_w) = share(room, dir, on);
        let cut = dir_w + 0.5 < dir;
        let mut mid = row().grow(1.0).center_y().gap(2.0);
        if dir_w > 0.0 { mid = mid.child(place(if cut { short(&s.dir) } else { tr("工作目录").into() }).w(dir_w.ceil())); }
        if let Some(h) = head.filter(|_| on_w > 0.0) { mid = mid.child(self.branch(h, false).w(on_w.ceil())); }
        e.child(mid).children(end)
    }
    // ---------- Pages ----------

    /// Something short in the middle.
    fn middle(&self, w: f32, title: &str, about: &str, buttons: Vec<El>) -> El {
        let (l, t) = (&self.look, &self.tone);
        let w = (w - 48.0).clamp(60.0, 392.0);
        col().w_full().grow(1.0).center().child(col().w(w).center_x().gap(6.0).child(text(title, l.t2, t.ink).bold().cut(Cut::Wrap(3)).text_center()).child(text(about, l.t3, t.dim).cut(Cut::Wrap(8)).text_center().line(l.t3 * 1.5).w_full()).child(row().pt(10.0).gap(8.0).children(buttons)))
    }
    fn all(&self, w: f32, h: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let w = w.min(740.0);
        let v = self.found();
        let seg = |i: u8, s: &str| row().key(format!("filter-{i}")).label(s).h(l.h32).px(12.0).center_y().radius((l.r10 - 2.0).max(0.0)).hover(t.over).on_press(Do::Filter(i)).child(self.t(s, if self.filter == i { t.ink } else { t.dim }));
        let used = self.focus == Focus::Find && self.dialog.is_none();
        let top = l.t1 * 1.5 + 18.0 + l.h38 + 12.0 + l.h32 + 4.0 + 12.0;
        let e = col().w(w).px(24.0)
            .child(col().w_full().h(top).child(row().h(l.t1 * 1.5 + 18.0).pb(14.0).pt(8.0).pl(12.0).center_y().child(text(tr("全部会话"), l.t1, t.ink).bold()))
                .child(row().w_full().h(l.h38).px(12.0).radius(l.r12).center_y().fill(if used { t.used } else { t.soft }).key("find").on_press(Do::Find).child(field(&self.find, tr("搜索会话"), l.t3, t.ink, t.faint, t.select).key("find-text").w_full()))
                .child(row().h(l.h32 + 28.0).pt(12.0).pb(12.0).child(row().h(l.h32 + 4.0).padding(2.0).radius(l.r10).fill(t.soft).child(mark("filter", Some(&format!("filter-{}", self.filter)), (l.r10 - 2.0).max(0.0), t.pick)).child(seg(0, tr("全部"))).child(seg(1, tr("运行中"))).child(seg(2, tr("未读"))).child(seg(3, tr("定时"))))));
        if v.is_empty() { return col().w_full().grow(1.0).key("page").center_x().child(e.child(row().w_full().h(80.0).center().child(self.small(if !self.desk.listed { tr("正在读取") } else if self.find.text.trim().is_empty() && self.desk.sessions.iter().all(|s| s.fresh) { tr("暂无会话") } else { tr("无匹配项") }, t.faint)))); }
        // Only those in sight are there.
        let from = (((self.pages.at - top) / ROW).floor().max(0.0) as usize).min(v.len());
        let to = (from + (h / ROW) as usize + 2).min(v.len());
        let (day, year) = (midnight(), unix() - 300 * 86400);
        let rows = v[from..to].iter().map(|s| {
            let mark = self.mark(s).map(|(e, said, c)| row().gap(6.0).center_y().child(row().size(16.0, 16.0).center().child(e)).child(self.small(said, c)));
            let title = self.titled(s);
            row().key(format!("a-{}", s.id)).label(&*title).w_full().h(ROW).px(12.0).gap(12.0).radius(l.r10).center_y().fill(if self.picked.contains(&s.id) { t.picked } else if self.at_row.as_ref() == Some(&s.id) { t.pick } else { [0; 4] }).hover(t.over).on_press(Do::Open(s.id.clone())).child(col().grow(1.0).child(self.t(title, t.ink)).child(match self.hunt.hit(&s.id).filter(|_| !self.find.text.trim().is_empty()) { Some(h) => self.hunt_line(h), None => row().w_full().child(text(if self.keep.projects.contains(&s.dir) { name(&s.dir) } else { short(&s.dir) }, l.t4, t.dim).cut(Cut::Path)) })).children(mark).child(row().w(l.t4 * 6.2).child(el::el().grow(1.0)).child(self.small(when(s.at, day, year), t.dim)))
        });
        col().w_full().grow(1.0).key("page").center_x().scroll(self.pages.at).child(e.child(el::el().h(from as f32 * ROW).w_full()).children(rows).child(el::el().h((v.len() - to) as f32 * ROW + 32.0).w_full()))
    }
    /// How far down the page of all a session is, and how high what's above them.
    pub fn row_at(&self, i: usize) -> (f32, f32) { let l = &self.look; (l.t1 * 1.5 + 18.0 + l.h38 + 12.0 + l.h32 + 4.0 + 12.0 + i as f32 * ROW, ROW) }
    /// The same for a project.
    pub fn card_at(&self, i: usize, n: usize) -> (f32, f32) { let l = &self.look; let h = l.t3 * 1.5 + l.t4 * 3.0 + 60.0; (l.t1 * 1.5 + 8.0 + 12.0 + (i / n) as f32 * (h + 12.0), h) }
    fn projects(&self, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let w = w.min(740.0);
        let n = across(w);
        let one = (w - 48.0 - 12.0 * (n - 1) as f32) / n as f32;
        let mut e = col().w(w).px(24.0).gap(12.0).pb(32.0).child(row().w_full().h(l.t1 * 1.5 + 8.0).pt(4.0).pl(12.0).center_y().child(text(tr("项目"), l.t1, t.ink).bold().grow(1.0)).child(self.plain(tr("添加项目…"), Some(Sign::Plus), "add-project", Do::AddProject)));
        if self.keep.projects.is_empty() { e = e.child(text(tr("添加常用目录后，左栏按项目显示会话。"), l.t3, t.dim).cut(Cut::Wrap(4)).line(l.t3 * 1.6).w_full()); }
        for c in self.keep.projects.chunks(n) {
            e = e.child(row().w_full().gap(12.0).children(c.iter().map(|d| {
                let v = self.desk.listed().filter(|s| s.dir == *d).count();
                col().key(format!("p-{d}")).label(name(d)).w(one).h(l.t3 * 1.5 + l.t4 * 3.0 + 60.0).px(16.0).py(14.0).gap(4.0).radius(l.r14).fill(if self.at_row.as_ref() == Some(d) { t.pick } else { t.code }).hover(t.over).on_press(Do::Project(d.clone())).child(col().pb(4.0).child(self.sign(Sign::Dir, 19.0, t.dim))).child(self.t(name(d), t.ink)).child(text(short(d), l.t4, t.dim).cut(Cut::Path)).child(self.small(tr!("{} 个会话", v), t.dim))
            })));
        }
        col().w_full().grow(1.0).key("page").center_x().scroll(self.pages.at).child(e)
    }

    // ---------- All of it ----------

    /// The window without what lies over it. Where the conversation goes is left empty.
    pub fn base(&self, p: &mut Painter, s: &Shape) -> El {
        let _ = p;
        let t = &self.tone;
        let mut e = row().size(s.w, s.h).fill(t.view);
        if s.side > 0.0 {
            // On its way it's as wide as ever, and part of it is outside.
            let all = self.wide();
            e = e.child(if s.side < all { row().size(s.side, s.h).child(if self.pins.moving() { el::el().size(all, s.h) } else { self.side(all, s.h, (0.0, 0.0)) }.fill(t.chrome).pin(Some(s.side - all), Some(0.0), None, None)) } else if self.pins.moving() { el::el().size(all, s.h).fill(t.chrome) } else { self.side(all, s.h, (0.0, 0.0)).fill(t.chrome) });
        }
        let w = s.stage;
        let mut o = col().w(w).h(s.h).child(self.head(s));
        o = match self.page {
            Page::All => o.child(self.all(w, s.h - HEAD)).children((!self.picked.is_empty()).then(|| row().w_full().center_x().px(24.0).pt(6.0).pb(14.0).child(row().w((w - 48.0).min(360.0)).child(self.several())))),
            Page::Projects => o.child(self.projects(w)),
            Page::Talk => match self.shows() {
                Shows::Down(_) if self.desk.old => o.child(self.middle(w, tr("mi 版本过旧"), tr("安装或更新 mi 后即可开始对话。"), vec![self.main(tr("继续引导"), "guide", Do::Guide(crate::guide::Press::Open))])),
                Shows::Down(_) if self.desk.missing => o.child(self.middle(w, tr("未找到 mi"), tr("安装或更新 mi 后即可开始对话。"), vec![self.main(tr("继续引导"), "guide", Do::Guide(crate::guide::Press::Open))])),
                Shows::Down(why) => o.child(self.middle(w, tr("mi 未运行"), known(why), vec![self.main(tr("重新启动"), "restart", Do::Restart)])),
                Shows::Unmoved => o.child(self.middle(w, tr("数据尚未迁移"), tr(UNMOVED), vec![self.main(tr("重试"), "retry", Do::Restart)])),
                Shows::Wrong => o.child(self.middle(w, tr("无法读取 mi 配置文件"), known(self.desk.broken.as_deref().unwrap_or_default()), vec![self.main(tr("打开配置文件"), "file-lite", Do::Guide(crate::guide::Press::File)), self.plain(tr("重试"), None, "retry", Do::New(None))])),
                Shows::Bare if self.is_guided() => o.child(self.middle(w, tr("暂无可用模型"), tr("添加供应商和密钥后即可开始对话。"), vec![self.main(tr("继续引导"), "guide", Do::Guide(crate::guide::Press::Open)), self.plain(tr("重试"), None, "retry", Do::New(None))])),
                Shows::Bare => o.child(self.middle(w, tr("暂无可用模型"), tr("添加供应商和密钥后即可开始对话。"), vec![self.main(tr("添加供应商"), "vendors", Do::Set(Press::Begin(Topic::Models))), self.plain(tr("重试"), None, "retry", Do::New(None))])),
                Shows::Locked => o.child(self.middle(w, tr("会话已在其他窗口打开"), tr("一个会话只能在一处打开。请在终端或编辑器中关闭后重试。"), vec![self.main(tr("重试"), "retry", Do::Again)])),
                Shows::Bad(why) => o.child(self.middle(w, tr("无法打开会话"), why, vec![self.main(tr("重试"), "retry", Do::Again)])),
                Shows::Waits => o.child(col().w_full().grow(1.0).center().children(self.late().then(|| self.spin(18.0)))),
                Shows::Home => o.child(col().w_full().grow(1.0).center().pb(HEAD * 0.6).child(self.dock(p, s.dock, s.field, true))),
                Shows::Talk => o.child(el::el().key("talk").w_full().grow(1.0)).child(row().w_full().center_x().pb(8.0).child(self.dock(p, s.dock, s.field, false))),
            },
        };
        e = e.child(o);
        if s.panel > 0.0 { let all = self.panel_wide(); e = e.child(row().size(s.panel, s.h).child(self.panel(all, s.h, 0.0).fill(t.chrome).pin(Some(0.0), Some(0.0), None, None).w(all)).child(el::el().pin(Some(0.0), Some(0.0), None, Some(0.0)).w(1.0).fill(t.line))); }
        // The line beside the sidebar lies on its edge.
        if s.side > 0.0 { e = e.child(el::el().pin(Some(s.side - 1.0), Some(0.0), None, Some(0.0)).w(1.0).fill(t.line)); }
        e.child(self.fold((FOLD, (HEAD - self.look.h38) / 2.0)))
    }
    fn slid(&self) -> f32 { self.shape(0.0).side / self.wide().max(1.0) }
    /// The button for the sidebar, at a place in the window.
    fn fold(&self, (x, y): (f32, f32)) -> El {
        let l = &self.look;
        self.button(Sign::Side, l.h38, l.r12, 17.0, "fold", if self.keep.side && !self.is_slim() || self.over_side { tr("收起左栏（Ctrl+B）") } else if self.peek { tr("固定左栏（Ctrl+B）") } else { tr("展开左栏（Ctrl+B）") }, Do::Side).pin(Some(x), Some(y), None, None)
    }
    /// An edge that can be taken, with a line on it while it is.
    fn grip(&self, x: f32, y: f32, h: f32, right: bool) -> El {
        let key = if right { "grip-panel" } else { "grip-side" };
        let on = self.hot == key || self.grips_on(right);
        row().key(key).pin(Some(x - 5.0), Some(y), None, None).size(10.0, h).center_x().on_press(Do::Grip(right)).children(on.then(|| el::el().size(2.0, h).fill(a(self.tone.ink, 0.28))))
    }
    /// What's at the right, where it has to lie over the conversation.
    pub fn mid(&self, s: &Shape) -> El {
        let (l, t, f) = (&self.look, &self.tone, self.panel.drawer.now());
        let mut e: El = el::el().size(s.w, s.h);
        let w = self.panel_wide();
        if s.side == self.wide() && !s.slim { e = e.child(self.grip(s.side, 0.0, s.h, false)); }
        if s.panel == w { e = e.child(self.grip(s.w - w, 0.0, s.h, true)); }
        if f <= 0.0 || self.fits() { return e; }
        e.child(el::el().key("veil").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(t.shade).shown(f).on_press(Do::Veil)).child(self.panel(w, s.h - 16.0, 8.0).pin(Some((s.w - 8.0 - w + (w + 40.0) * (1.0 - f)).round()), Some(8.0), None, None).radius(l.r16).fill(t.float).border(t.edge).shadow(t.lift(28.0))).children((f >= 1.0).then(|| self.grip(s.w - 8.0 - w, 24.0, s.h - 48.0, true)))
    }
    /// What lies over it.
    pub fn over(&self, s: &Shape, talk: Option<[f32; 4]>) -> El {
        let (l, t) = (&self.look, &self.tone);
        let mut e: El = el::el().size(s.w, s.h);
        if let Some(r) = talk {
            if self.flow.away() > 80.0 && !self.flow.follows() && self.menu.is_none() || self.hot == "bottom" && self.flow.away() > 40.0 {
                e = e.child(row().key("bottom").label(tr("跳转到底部")).hint(tr("跳转到底部（Ctrl+End）")).pin(Some(r[0] + r[2] / 2.0 - 19.0), Some(r[1] + r[3] - 48.0), None, None).size(38.0, 38.0).radius(19.0).center().fill(t.menu).border(t.edge).shadow(t.lift(14.0)).hover(t.over).on_press(Do::Bottom).child(self.sign(Sign::End, 16.0, if self.flow.fresh || self.hot == "bottom" { t.link } else { t.dim })));
            }
            if let Some(o) = self.rail(r) { e = e.child(o); }
        }
        e = e.children(self.web_over()).children(self.tabs_over());
        if let Some(p) = &self.picker && p.area[2] > 0.0 { e = e.child(el::el().key("picker-veil").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).on_press(Do::Unpick)).child(self.picker(p)); }
        let f = self.drawer.now();
        if self.pins.moving() {
            // From where it lay it goes to where it belongs.
            let (g, w) = (self.pins.now(), self.wide());
            let o = 8.0 * (1.0 - g);
            e = e.child(self.side(w, s.h - 2.0 * o, (o, o)).pin(Some(o), Some(o), None, None).radius(l.r16 * (1.0 - g)).fill(mix(t.float, t.chrome, g)).border(a(t.edge, t.edge[3] as f32 / 255.0 * (1.0 - g))).shadow(t.lift(28.0) * (1.0 - g)));
        } else if f > 0.0 {
            let w = if s.slim { self.wide().max(280.0).min(s.w - 56.0) } else { self.wide() };
            if self.over_side { e = e.child(el::el().key("veil").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).fill(t.shade).shown(f).on_press(Do::Veil)); }
            e = e.child(self.side(w, s.h - 16.0, (8.0, 8.0)).pin(Some((8.0 - (w + 40.0) * (1.0 - f)).round()), Some(8.0), None, None).radius(l.r16).fill(t.float).border(t.edge).shadow(t.lift(28.0)));
            // It's the same button in the same place.
            e = e.child(self.fold((FOLD, (HEAD - l.h38) / 2.0)));
            if f >= 1.0 && !s.slim { e = e.child(self.grip(8.0 + w, 24.0, s.h - 48.0, false)); }
        }
        // The window for settings comes as a whole, once all of it is drawn.
        if let Some(d) = &self.dialog { e = e.child(self.dialog(d, s).shown(if matches!(d, Dialog::Settings) { 1.0 } else { self.dialog_in.now() })); }
        // What's left of that has the same place.
        if self.dialog.is_none() && self.sets_go() { e = e.child(el::el().key("sets-left")); }
        if let Some((m, _)) = &self.toast {
            // Above the field, so that it covers neither what's written nor what's below. Where there's room under that, it's at the bottom.
            let dock = self.rect("dock").filter(|r| r[1] + r[3] + 80.0 > s.h);
            let (left, right, low) = dock.map_or((12.0, 12.0, 22.0), |r| (r[0], s.w - r[0] - r[2], s.h - r[1] + 10.0));
            e = e.child(row().pin(Some(left), None, Some(right), Some(low)).center_x().child(row().px(16.0).py(10.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(20.0)).child(text(m.as_str(), l.t3, t.ink).cut(Cut::Wrap(4)))));
        }
        e
    }
    /// What was typed before, or said in this session, above the field.
    fn picker(&self, p: &Picker) -> El {
        let (l, t) = (&self.look, &self.tone);
        let ([x, y, w, h], high) = (p.area, l.h32);
        let from = ((p.scroll.at / high) as usize).min(p.rows.len());
        let to = (from + (p.list / high) as usize + 2).min(p.rows.len());
        let (day, year) = (midnight(), unix() - 300 * 86400);
        let rows = (from..to).filter_map(|i| {
            let s = p.row(i)?;
            let more = s.text.trim().lines().count().saturating_sub(1);
            Some(row().key(format!("said-{i}")).label(s.text.as_str()).w_full().h(high).px(10.0).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Said(i)).child(row().w(l.t4 * 6.4).child(self.small(when(s.at, day, year), t.faint))).child(self.t(s.text.trim().lines().next().unwrap_or_default(), if i == p.at { t.ink } else { t.dim }).grow(1.0)).children((more > 0).then(|| self.small(tr!("+{} 行", more), t.faint))))
        });
        let on = (from..to).contains(&p.at).then(|| format!("said-{}", p.at));
        let list = col().key("said").h(p.list).grow(1.0).scroll(p.scroll.at).child(mark(&format!("picker{}", p.turn), on.as_deref(), l.r10, t.pick)).child(el::el().h(from as f32 * high).w_full()).children(rows).child(el::el().h((p.rows.len() - to) as f32 * high).w_full());
        let list = if p.rows.is_empty() { col().h(p.list).grow(1.0).center().child(self.t(tr("无匹配项"), t.dim)) } else { list };
        let whole = |h: f32| { let line = l.t3 * 1.5; let n = ((h - 12.0) / line).max(1.0) as usize; col().h(h).px(12.0).py(6.0).children(p.now().map(|s| text(s.text.trim(), l.t3, t.ink).cut(Cut::Wrap(n)).line(line).w_full())) };
        let mut e = col().key("picker").pin(Some(x), Some(y), None, None).size(w, h).padding(6.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(28.0)).on_press(Do::Nothing);
        e = if p.is_wide(w) { e.child(row().w_full().h(p.list).child(list).child(el::el().size(1.0, p.list).fill(t.line)).child(whole(p.list).w((w - 12.0) * 0.4))) } else { e.child(row().w_full().h(p.list).child(list)).child(el::el().h(1.0).w_full().fill(t.line)).child(whole(crate::past::BELOW - 1.0).w_full()) };
        e.child(row().w_full().h(l.h38 + 6.0).pt(6.0).child(row().w_full().h(l.h38).px(12.0).gap(8.0).radius(l.r10).center_y().fill(t.used).key("said-field").on_press(Do::Find).child(self.sign(Sign::Find, 14.0, t.dim)).child(field(&p.find, if p.jump { tr("筛选你发过的消息…") } else { tr("筛选历史…") }, l.t3, t.ink, t.faint, t.select).key("said-find").w_full())))
    }
    /// All commands and keys, in the words of the terminal.
    fn help(&self, s: &Shape) -> El {
        let (l, t) = (&self.look, &self.tone);
        let w = 720.0f32.min(s.w - 28.0);
        let wide = w >= 600.0;
        let one = |a: &str, b: &str, room: f32| row().w_full().py(4.0).gap(12.0).child(row().w(room).child(text(a, l.t3, t.ink).cut(Cut::End))).child(text(b, l.t3, t.dim).cut(Cut::Wrap(3)).line(l.t3 * 1.4).grow(1.0));
        let part = |name: &str, v: Vec<El>| { let c = col().child(row().pb(4.0).child(self.small(name, t.faint))).children(v); if wide { c.w((w - 44.0 - 24.0) / 2.0) } else { c.w_full().pb(12.0) } };
        let commands = part(tr("命令"), crate::menu::OWN.iter().map(|c| one(&format!("/{}", c.name), tr(c.about), 86.0)).collect());
        let keys = part(tr("按键"), KEYS.iter().map(|(a, b)| one(a, tr(b), 128.0)).collect());
        let both = if wide { row().w_full().gap(24.0).child(commands).child(keys) } else { col().w_full().child(commands).child(keys) };
        let high = if wide { KEYS.len().max(crate::menu::OWN.len()) as f32 * (l.t3 * 1.4 + 8.0) + 60.0 } else { f32::MAX };
        let e = col().key("dialog").w(w).padding(22.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing)
            .child(row().w_full().pb(10.0).center_y().child(text(tr("命令和按键"), l.t2, t.ink).bold().grow(1.0)).child(self.button(Sign::Close, l.h32, l.r6, 14.0, "no", tr("关闭（Esc）"), Do::No)))
            .child(col().key("help").w_full().h(high.min(s.h - 140.0).max(120.0)).scroll(self.help.at).child(both));
        self.shaded(e)
    }
    /// The user's messages at the right, to go to.
    fn rail(&self, r: [f32; 4]) -> Option<El> {
        let (l, t) = (&self.look, &self.tone);
        if r[2] < 880.0 { return None; }
        let s = self.desk.current()?;
        let all: Vec<(u32, &str)> = s.turns.iter().filter_map(|t| if let crate::talk::From::User { text, .. } = &t.from { Some((t.key, text.trim().lines().next().unwrap_or_default())) } else { None }).filter(|v| !v.1.is_empty()).collect();
        if all.len() < 3 { return None; }
        let wide = self.hot.starts_with("rail");
        let high = if wide { l.h32 } else { 11.0 };
        let most = (((r[3] * 0.7 - 16.0) / l.h32) as usize).clamp(3, 24);
        let now = self.flow.now(&s.turns);
        // The newest, or those around the one that's read.
        let last = all.len().saturating_sub(most);
        let from = all.iter().position(|v| now == Some(v.0)).map_or(last, |i| if i < last { i.saturating_sub(most / 2) } else { last });
        let v = &all[from..(from + most).min(all.len())];
        let h = v.len() as f32 * high + if wide { 12.0 } else { 16.0 };
        let of = |k: &str| v.iter().map(|v| v.0).find(|n| k == format!("rail-{n}"));
        let mut e = col().key("rail").on_press(Do::Nothing).pin(None, Some(r[1] + ((r[3] - h) / 2.0).max(0.0)), Some(self.size().0 - r[0] - r[2] + 12.0), None);
        e = if wide { e.padding(6.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(28.0)).shown(self.rail_in.now()).child(mark("rail", of(&self.hot).map(|k| format!("rail-{k}")).as_deref(), l.r10, t.over)) } else { e.px(4.0).py(8.0).child(mark("line", now.map(|k| format!("line-{k}")).as_deref(), 1.0, a(t.ink, 0.9))) };
        Some(e.children(v.iter().map(|(k, s)| {
            let on = now == Some(*k);
            let b = row().key(format!("rail-{k}")).label(*s).h(high).on_press(Do::Jump(*k)).center_y();
            if wide { b.w(250.0).px(10.0).radius(l.r10).child(self.t(named(s), if on || self.hot == format!("rail-{k}") { t.ink } else { t.dim }).grow(1.0)) }
            else { let w = if on { 20.0 } else { 12.0 }; b.w(26.0).pl(26.0 - w).child(el::el().key(format!("line-{k}")).size(w, 2.0).radius(1.0).fill(a(t.ink, if on { 0.0 } else { 0.28 }))) }
        })))
    }
    fn dialog(&self, d: &Dialog, s: &Shape) -> El {
        if let Dialog::Picture(p) = d { return self.large(p, s); }
        let (l, t) = (&self.look, &self.tone);
        let w = 420.0f32.min(s.w - 28.0);
        let (title, about, yes, bad): (String, String, &str, bool) = match d {
            Dialog::Undo { turns, .. } => (tr("撤回这条消息？").into(), if *turns > 1 { tr!("此消息及之后的 {} 轮将从对话中移除，消息退回输入框。AI 已修改的文件不会恢复。", turns - 1) } else { tr("此轮将从对话中移除，消息退回输入框。AI 已修改的文件不会恢复。").into() }, tr("撤回"), false),
            Dialog::Redo { turns, .. } => (tr("重新运行这条消息？").into(), tr!("之后的 {} 轮将从对话中移除，然后重新回答。AI 已修改的文件不会恢复。", turns - 1), tr("重新运行"), false),
            Dialog::Delete(i) => (tr!("删除“{}”？", named(self.desk.get(i).map_or("", |s| &s.title)).chars().take(40).collect::<String>()), tr("会话及其子代理的会话将从硬盘中删除，无法恢复。项目文件不受影响。").into(), tr("删除"), true),
            Dialog::DeleteAll(v) => (tr!("删除这 {} 个会话？", v.len()), tr("这些会话及其子代理的会话将从硬盘中删除，无法恢复。项目文件不受影响。").into(), tr("删除"), true),
            Dialog::Rename(_) => (tr("重命名").into(), String::new(), tr("重命名"), false),
            Dialog::Costs { text, .. } => (tr("切换预设").into(), text.clone(), tr("切换"), false),
            Dialog::Picture(_) | Dialog::Help | Dialog::Raw | Dialog::Settings | Dialog::Guide | Dialog::Hunt => Default::default(),
            Dialog::Switch(op, n, _) => (if matches!(op, Op::Branch(_) | Op::BranchAt(..)) { tr("新建并切换分支？") } else { tr("切换分支？") }.into(), tr!("{} 个会话正在此仓库中工作，切换后使用的文件会随之改变。", n), tr("切换"), false),
            Dialog::BranchAt(id, _) => (tr("新建分支").into(), tr!("从提交 {} 新建，完成后切换到新分支。", &id[..id.len().min(7)]), tr("新建"), false),
            Dialog::Stash(n, more, _) => (tr("贮藏全部更改").into(), [Some(tr!("{} 个文件的更改将移入贮藏，包括新文件，工作目录恢复为上次提交的内容。", n)), more.clone()].into_iter().flatten().collect::<Vec<_>>().join("\n"), tr("贮藏"), more.is_some()),
            Dialog::Git { title, about, yes, bad, .. } => (title.clone(), about.clone(), yes, *bad),
            Dialog::Said(s) => (tr("Git 操作未完成").into(), s.clone(), tr("确定"), false),
            Dialog::Quit(n) => {
                let mut v = vec![];
                if *n > 0 { v.push(tr!("{} 个会话正在工作，退出后将停止。已完成的内容不会丢失。", n)); }
                if let Some(b) = self.git.busy.filter(|_| self.git.mends) { v.push(tr!("Git {}，现在退出可能导致操作中断，建议等待完成。", b)); }
                if v.is_empty() { v.push(tr("Git 操作已完成，可以退出。").into()); }
                (tr("确认退出？").into(), v.join("\n"), tr("退出"), true)
            }
        };
        if let Dialog::Help = d { return self.help(s); }
        if let Dialog::Raw = d { return self.raw(s); }
        if let Dialog::Settings = d { return self.settings(s); }
        if let Dialog::Guide = d { return self.guide_view(s); }
        if let Dialog::Hunt = d { return self.hunt_view(s); }
        let mut e = col().key("dialog").w(w).padding(22.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing).child(text(title, l.t2, t.ink).bold().cut(Cut::Wrap(3)).w_full());
        if !about.is_empty() { e = e.child(text(about, l.t3, t.dim).cut(Cut::Wrap(12)).line(l.t3 * 1.5).w_full().pt(8.0)); }
        if let Dialog::Rename(_) | Dialog::BranchAt(..) | Dialog::Stash(..) = d { let hint = match d { Dialog::Rename(_) => tr("标题"), Dialog::Stash(..) => tr("说明（可选）"), _ => tr("分支名称") }; e = e.child(col().w_full().pt(12.0).child(row().w_full().h(l.h38).px(12.0).radius(l.r10).center_y().fill(t.used).key("name").on_press(Do::Name).child(field(&self.name, hint, l.t3, t.ink, t.faint, t.select).key("name-text").w_full()))); }
        let go = if bad { row().h(l.h36).px(14.0).radius(l.r10).center_y().key("yes").label(yes).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Yes).child(self.t(yes, t.bad)) } else { self.main(yes, "yes", Do::Yes) };
        e = e.child(row().w_full().pt(16.0).gap(8.0).child(el::el().grow(1.0)).children((!matches!(d, Dialog::Said(_))).then(|| self.plain(tr("取消"), None, "no", Do::No))).children(matches!(d, Dialog::Git { always: true, .. }).then(|| self.plain(tr("始终如此"), None, "always", Do::Git(crate::changes::Go::Always)))).child(go));
        self.shaded(e)
    }
}
const KEYS: &[(&str, &str)] = &[
    ("Enter", zh!("发送；列表打开时执行选中项")), ("Shift+Enter Ctrl+J", zh!("换行")), ("Ctrl+Enter", zh!("命令运行时中断命令并立即发送")), ("Ctrl+S", zh!("暂存输入框内容，再按一次取回")), ("Tab", zh!("补全命令")), ("↑ ↓", zh!("在首行、末行时浏览输入历史")), ("Ctrl+R", zh!("输入历史列表")), ("Esc Esc", zh!("回答时中断，等待的消息退回输入框")),
    ("Ctrl+N", zh!("新建会话")), ("Ctrl+K", zh!("搜索会话")), ("Ctrl+,", zh!("设置")), ("Ctrl+B", zh!("收起、展开左栏")), ("Ctrl+V", zh!("粘贴；剪贴板中的图片作为附件")), ("Ctrl+Z Ctrl+Y", zh!("撤销、恢复输入")), ("Ctrl+A Ctrl+C", zh!("全选、复制；未选中时 Ctrl+C 清空输入框")), ("Ctrl+W", zh!("删除一个词；输入框为空时关闭右栏的标签页或文件")), ("Alt+↑ Alt+↓", zh!("上一个、下一个会话")), ("Alt+← Alt+→", zh!("在右栏“查看”中后退、前进")), ("Ctrl+Shift+B", zh!("收起、展开右栏")),
    ("PgUp PgDn", zh!("滚动正文")), ("Ctrl+Home", zh!("跳转到开头")), ("Ctrl+End", zh!("跳转到底部")), (zh!("Ctrl+点击"), zh!("在左栏和全部会话中多选")), (zh!("Shift+点击"), zh!("连续选择")), ("Ctrl+Q", zh!("退出")),
];
/// So far to the right is what's in a project.
const INSIDE: f32 = 14.0;
/// So many sessions of a kind are in the sidebar. All of them have a page.
const MOST: usize = 60;

pub const UNMOVED: &str = zh!("会话和配置仍在 ~/.litemiyu，请先迁移到 ~/.mi-agent。");
pub enum Shows<'a> { Down(&'a str), /** What the user has isn't where mi looks for it. */ Unmoved, Bare, /** There's no model, and mi couldn't read what's written. */ Wrong, Locked, Bad(&'a str), Waits, Home, Talk }
impl App {
    pub fn shows(&self) -> Shows<'_> {
        if let Some(d) = self.desk.down.as_deref().filter(|_| self.desk.current().is_none_or(|s| s.turns.is_empty())) { return Shows::Down(d); }
        if self.desk.unmoved && self.desk.current().is_none_or(|s| s.fresh) { return Shows::Unmoved; }
        match self.desk.current() {
            None => if !self.is_bare() { Shows::Home } else if !self.desk.knows { Shows::Waits } else if self.desk.broken.is_some() { Shows::Wrong } else { Shows::Bare },
            Some(s) => match &s.stage { Stage::Locked => Shows::Locked, Stage::Bad(e) => Shows::Bad(e), Stage::Opens => Shows::Waits, Stage::Shut if s.turns.is_empty() => Shows::Waits, _ if s.fresh => Shows::Home, _ => Shows::Talk },
        }
    }
}

fn parts(s: i64) -> libc::tm { let t = s as libc::time_t; unsafe { let mut m = std::mem::zeroed(); libc::localtime_r(&t, &mut m); m } }
/// So many projects are beside each other on a page this wide.
pub fn across(w: f32) -> usize { (((w.min(740.0) - 48.0 + 12.0) / 222.0) as usize).max(1) }
/// When today began.
pub fn midnight() -> i64 { let mut m = parts(unix()); (m.tm_hour, m.tm_min, m.tm_sec, m.tm_isdst) = (0, 0, 0, -1); unsafe { libc::mktime(&mut m) as i64 } }
/// When something is done next: at what time, and on which day unless that's today.
pub fn moment(ms: i64, long: bool) -> String {
    let (m, day) = (parts(ms / 1000), midnight());
    let time = format!("{:02}:{:02}", m.tm_hour, m.tm_min);
    if (day..day + 86400).contains(&(ms / 1000)) { if long { tr!("今天 {}", time) } else { time } } else { format!("{:02}-{:02} {time}", m.tm_mon + 1, m.tm_mday) }
}
/// The day of something that's long ago.
pub fn day(at: i64) -> String { let m = parts(at); format!("{}-{:02}-{:02}", m.tm_year + 1900, m.tm_mon + 1, m.tm_mday) }
/// The day and the time of something.
pub fn exact(at: i64) -> String { let m = parts(at); format!("{} {:02}:{:02}", day(at), m.tm_hour, m.tm_min) }
const MONTHS: [&str; 12] = [zh!("1 月"), zh!("2 月"), zh!("3 月"), zh!("4 月"), zh!("5 月"), zh!("6 月"), zh!("7 月"), zh!("8 月"), zh!("9 月"), zh!("10 月"), zh!("11 月"), zh!("12 月")];
/// When something was, as it's said in a list.
pub fn when(at: i64, day: i64, year: i64) -> String {
    let m = parts(at);
    let time = format!("{:02}:{:02}", m.tm_hour, m.tm_min);
    if at <= 0 { String::new() } else if at >= day { time } else if at >= day - 86400 { tr!("昨天 {}", time) } else if at >= day - 6 * 86400 { format!("{} {time}", [tr("周日"), tr("周一"), tr("周二"), tr("周三"), tr("周四"), tr("周五"), tr("周六")][m.tm_wday.rem_euclid(7) as usize]) } else if at > year { tr!("{} {} 日", tr(MONTHS[m.tm_mon.rem_euclid(12) as usize]), m.tm_mday) } else { format!("{}-{:02}-{:02}", m.tm_year + 1900, m.tm_mon + 1, m.tm_mday) }
}
/// How mi writes that there's a picture, in both of its languages.
const PICTURE: [&str; 2] = ["[图片", "[image"];
/// What a session is called in a list: its title without the marks of Markdown before it and what stands for a picture.
pub fn named(title: &str) -> String {
    let mut t = title.trim();
    let mut out = String::new();
    let mark = if title.contains(PICTURE[0]) { PICTURE[0] } else { PICTURE[1] };
    while let Some(i) = t.find(mark) {
        let Some(n) = t[i..].find(']').filter(|n| t[i + mark.len()..i + n].chars().all(|c| c == ' ' || c.is_ascii_digit())) else { break };
        out += &t[..i];
        t = &t[i + n + 1..];
    }
    out += t;
    let s = out.split_whitespace().collect::<Vec<_>>().join(" ");
    // Only a title begins like that. `#12` is a number.
    let hashes = s.len() - s.trim_start_matches('#').len();
    let s = if s[hashes..].starts_with(' ') { s[hashes..].trim_start() } else { &s };
    if !s.is_empty() { s.into() } else if title.contains(mark) { tr("图片").into() } else { tr("新会话").into() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn titles_are_what_is_said() {
        assert_eq!(["", "# 看看 目录", "[图片 1] 这是什么", "[图片 1]", "#12 的问题", "说明 [图片 a] 二", "## ", "  a\n b "].map(named), ["新会话", "看看 目录", "这是什么", "图片", "#12 的问题", "说明 [图片 a] 二", "##", "a b"]);
    }
    #[test]
    fn times_say_as_much_as_is_needed() {
        let day = midnight();
        assert_eq!((when(day + 60, day, 0), when(day - 60, day, 0)), ("00:01".into(), "昨天 23:59".into()));
        assert!(when(day - 3 * 86400, day, 0).starts_with('周') && when(0, day, 0).is_empty());
        assert_eq!((moment((day + 3600) * 1000, false), moment((day + 3600) * 1000, true)), ("01:00".into(), "今天 01:00".into()));
        assert!(moment((day + 90000) * 1000, true).ends_with(" 01:00") && moment((day + 90000) * 1000, true).contains('-'));
    }
    #[test]
    fn the_folder_gets_shorter_before_the_branch() {
        assert_eq!(share(500.0, 200.0, 100.0), (200.0, 100.0));
        assert_eq!(share(500.0, 900.0, 0.0), (500.0, 0.0));
        assert_eq!(share(500.0, 900.0, 100.0), (400.0, 100.0));
        assert_eq!(share(250.0, 900.0, 300.0), (136.0, 114.0));
        assert_eq!(share(150.0, 900.0, 300.0), (0.0, 150.0));
        assert_eq!(share(50.0, 900.0, 300.0), (0.0, 50.0));
        for w in 0..900 { for (d, b) in [(200.0, 100.0), (900.0, 300.0), (40.0, 30.0), (60.0, 0.0)] { let (x, y) = share(w as f32, d, b); assert!(x + y <= w as f32 + 0.01 && x <= d && y <= b && x >= 0.0 && y >= 0.0, "{w} {d} {b}"); } }
    }
}
