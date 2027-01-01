//! How the window for settings looks, and what its pages are made of: the pages at the left, or in a list where it's narrow, and beside them what can be set. What's on them is in `settings_pages`.

use qingqi::el::{self, Cut, col, field, row, text};
use qingqi::widgets;
use serde_json::Value;

use super::*;
use crate::bend::mark;
use crate::look::a;
use crate::panel::about;
use crate::settings::{Ask, At, Gone, List, Press, Settings, Sub, Topic};
use crate::signs::Sign;
use crate::words::{self, Tongue, tr, tr_as};

/// How large it is where there's room for that.
const SIZE: (f32, f32) = (912.0, 640.0);
/// Narrower than this, the pages are in a list on top.
const SLIM: f32 = 640.0;
/// So much beside it is enough to press on, to close it.
const ROOM: f32 = 32.0;
/// How much narrower a page is that has the button for that beside it.
const SHUT: f32 = 28.0;
/// From here on a list and what's chosen there are beside each other.
const BOTH: f32 = 560.0;
/// How high what's on top of it is then.
const TOP: f32 = 56.0;
/// From the edge of the window to what's looked for, and to the pages below that.
pub(super) const EDGE: f32 = 8.0;
/// The room above a page that begins at the top of the window.
const ABOVE: f32 = 14.0;
/// The room around a page, and of a row within that: what's lit is wider than what's written there.
pub(super) const OUT: f32 = 14.0;
pub(super) const IN: f32 = 10.0;
/// How wide a list is that has what's chosen beside it. What's written there begins where everything else does.
const LIST: f32 = 212.0;
/// How wide what something is called is in front of its field.
const NAME: f32 = 92.0;

/// What the pages and what's looked for are in.
pub(super) const NAV: &str = "set-nav";
/// The pages themselves, which scroll where there's no room for all of them.
pub(super) const PAGES: &str = "set-nav-pages";

/// How it's divided.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Parts { pub w: f32, pub h: f32, pub slim: bool, /** There's next to nothing around it to press on, so a button closes it. */ pub full: bool, /** The pages at the left, and what's beside them. */ pub nav: f32, pub page: f32, /** There's room for a list beside what's chosen there. */ pub split: bool }
fn parts(w: f32, h: f32, nav: f32) -> Parts {
    let all = (w, h);
    let (w, h) = (SIZE.0.min(w - 28.0), SIZE.1.min(h - 28.0));
    let slim = w < SLIM;
    let full = (all.0 - w).max(all.1 - h) < ROOM * 2.0;
    let page = if slim { w } else { w - nav - 1.0 - if full { SHUT } else { 0.0 } };
    Parts { w, h, slim, full, nav, page, split: page >= BOTH }
}

/// Something on a page: what it stands below, what it's found by, and how it looks.
pub(super) struct Line { pub group: String, pub words: String, pub el: El }

impl App {
    /// The names of the pages are longer in English.
    pub(super) fn sets_shape(&self, w: f32, h: f32) -> Parts { parts(w, h, (if words::now() == Tongue::Zh { 176.0 } else { 208.0 }) + (self.look.t3 - 14.0) * 8.0) }
    /// The window for settings, over the rest.
    pub fn settings(&self, sh: &Shape) -> El {
        let Some(set) = &self.sets else { return col() };
        let (l, t, s) = (&self.look, &self.tone, self.sets_shape(sh.w, sh.h));
        let find = set.sought();
        let page = set.page.unwrap_or(Topic::Common);
        // What's looked for is in sight on all pages: above them, or beside the list of them.
        let search = self.set_field(set, &At::All, tr("搜索设置"), Some(Sign::Find), "");
        let body = if !find.is_empty() { self.set_whole(set, self.set_found(set, find, s.page - 2.0 * OUT)) } else { self.set_page(set, page, s) };
        let close = s.full.then(|| self.button(Sign::Close, l.h32, l.r10, 14.0, "no", tr("关闭（Esc）"), Do::No));
        let mut e = if s.slim {
            let list = self.set_list(&At::Page, crate::settings::TOPICS.iter().find(|p| p.0 == page).map_or("", |p| tr_as(p.2, "page"))).w(150.0);
            col().size(s.w, s.h).child(row().key(NAV).w_full().h(TOP).pl(OUT + IN).pr(if s.full { 12.0 } else { OUT + IN }).gap(12.0).center_y().child(list).child(search.grow(1.0)).children(close)).child(body.grow(1.0))
        } else {
            let on = Some(format!("page-{page:?}")).filter(|_| find.is_empty());
            let nav = |p: &(Topic, Sign, &'static str)| {
                let (name, k) = (tr_as(p.2, "page"), format!("page-{:?}", p.0));
                let at = on.as_ref() == Some(&k);
                let e = row().key(k).label(name).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(if at { [0; 4] } else { t.over }).on_press(Do::Set(Press::Turn(p.0))).child(self.sign(p.1, 16.0, t.dim)).child(self.t(name, t.ink).grow(1.0));
                // What only this program has stands by itself.
                if p.0 == Topic::Web { col().w_full().pt(12.0).child(e) } else { e }
            };
            let pages = col().key(NAV).w(s.nav).h_full().padding(EDGE).child(search.w_full()).child(el::el().h(EDGE)).child(col().key(PAGES).w_full().grow(1.0).gap(1.0).scroll(set.nav.at).child(mark("set-pages", on.as_deref(), l.r10, t.pick)).children(set.pages().map(nav))).children(self.set_files());
            row().size(s.w, s.h).child(pages).child(el::el().size(1.0, s.h).fill(t.line)).children(close.map(|c| c.pin(None, Some(EDGE), Some(EDGE), None))).child(body.w(s.page).h_full())
        };
        e = e.key("dialog").radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing);
        if let Some(q) = &set.sure {
            let (yes, no) = (Do::Set(Press::Sure), Do::Set(Press::Unsure));
            let yes = row().h(l.h36).px(14.0).radius(l.r10).center_y().key("sure-yes").label(&*q.yes).fill(t.soft).hover(t.over).press(t.press).on_press(yes).child(self.t(&*q.yes, if q.bad { t.bad } else { t.ink }));
            let mut b = col().key("sure").w(400.0f32.min(s.w - 32.0)).padding(22.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(t.lift(40.0)).on_press(Do::Nothing).child(text(&*q.title, l.t2, t.ink).bold().cut(Cut::Wrap(4)).w_full());
            if !q.about.is_empty() { b = b.child(text(&*q.about, l.t3, t.dim).cut(Cut::Wrap(8)).line(l.t3 * 1.5).w_full().pt(8.0)); }
            b = b.child(row().w_full().pt(16.0).gap(8.0).child(el::el().grow(1.0)).child(self.plain(tr("取消"), None, "sure-no", no)).child(yes));
            e = e.child(col().key("sure-shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(l.r16).center().fill(t.shade).on_press(Do::Nothing).child(b));
        }
        self.shaded(e)
    }

    // ---------- What it's all made of ----------

    /// The files that all of it is written in.
    pub(super) fn set_files(&self) -> [El; 2] {
        let (l, t) = (&self.look, &self.tone);
        let at = |p: std::path::PathBuf| tr!("打开 {}", keep::short(&p.to_string_lossy()));
        [(tr("mi 配置文件"), "file-lite", false, at(crate::agent::home().join("config/config.toml"))), (tr("桌面版配置文件"), "file-own", true, at(keep::settings()))].map(|(label, key, own, hint)| row().hint(hint).key(key).label(label).w_full().h(28.0).px(IN).radius(l.r6 + 2.0).center_y().hover(t.over).on_press(Do::Set(Press::File(own))).child(self.small(label, t.faint)))
    }
    /// How far down a page begins: below its parts or what's on top there's room already.
    fn set_above(&self, set: &Settings) -> f32 { let parts = set.sought().is_empty() && set.page == Some(Topic::Models) && set.knows(Topic::Models); if parts || self.sets_shape(self.size().0, self.size().1).slim { 2.0 } else { ABOVE } }
    /// A page that's one piece, and scrolls.
    pub(super) fn set_whole(&self, set: &Settings, v: Vec<El>) -> El { col().key("set-page").w_full().px(OUT).pt(self.set_above(set)).pb(20.0).scroll(set.scroll.at).children(v) }
    /// One that has a list, and beside it what's chosen there.
    pub(super) fn set_both(&self, set: &Settings, list: Vec<El>, v: Vec<El>) -> El {
        row().w_full().child(col().key("set-list").w(LIST).h_full().pl(OUT).pr(8.0).pt(self.set_above(set)).pb(12.0).gap(1.0).scroll(set.side.at).children(list)).child(el::el().w(1.0).h_full().fill(self.tone.line)).child(self.set_whole(set, v).w_full().h_full().grow(1.0))
    }
    /// One in such a list, and what's wrong with it. Where there's no room beside it, it leads to a page of its own.
    pub(super) fn set_one(&self, set: &Settings, key: String, name: &str, more: Option<(&str, bool)>, sub: Sub) -> El {
        let (l, t) = (&self.look, &self.tone);
        let on = set.split && !matches!(set.sub(), Some(Sub::Vendors | Sub::Vendor(_) | Sub::AddPreset)) && set.looked().is_some_and(|p| key == format!("one-{p}"));
        let mut e = row().key(key).label(name).w_full().h(l.h32).px(IN).gap(8.0).radius(l.r10).center_y().child(text(name, l.t3, t.ink).cut(Cut::End).grow(1.0));
        if about(name, l.t3) > LIST - OUT - 8.0 - IN * 2.0 { e = e.hint(name); }
        e = if on { e.fill(t.pick) } else { e.hover(t.over) };
        e = e.children(more.map(|(s, warn)| self.small(s, if warn { t.warn } else { t.dim })));
        if set.split { e.on_press(Do::Set(Press::Show(sub))) } else { e.on_press(Do::Set(Press::Open(sub))).child(self.sign(Sign::Right, 12.0, t.faint)) }
    }
    /// What adds one more to such a list.
    pub(super) fn set_new(&self, label: &str, on: bool, act: Press) -> El {
        let (l, t) = (&self.look, &self.tone);
        let e = row().key("set-new").label(label).w_full().h(l.h32).pl(IN - 2.0).pr(IN).gap(6.0).radius(l.r10).center_y().on_press(Do::Set(act)).child(self.sign(Sign::Plus, 14.0, t.dim)).child(self.t(label, t.dim).grow(1.0));
        if on { e.fill(t.pick) } else { e.hover(t.over) }
    }
    /// What's on top of something that was opened from a page.
    pub(super) fn set_top(&self, title: impl Into<String>) -> El { row().w_full().h(self.look.h36).pl(2.0).pr(IN).gap(4.0).center_y().child(self.button(Sign::Left, 28.0, self.look.r6 + 2.0, 13.0, "back", tr("返回（Esc）"), Do::Set(Press::Back))).child(text(title, self.look.t3, self.tone.ink).cut(Cut::Middle).grow(1.0)) }

    /// Nothing on the page can be asked.
    pub(super) fn set_unknown(&self) -> Vec<El> {
        if self.desk.ready && self.desk.unmoved { return vec![self.set_note(format!("{}{}{}", tr("数据尚未迁移"), tr("："), tr(crate::view::UNMOVED)))]; }
        if self.desk.ready { return vec![self.set_note(tr("当前版本的 mi 不支持在此修改，请更新。"))]; }
        if self.desk.down.is_none() { return vec![self.set_note(tr("mi 正在启动。"))]; }
        vec![self.set_note(tr("mi 未运行，无法读取设置。")), self.set_buttons([self.main(tr("重新启动"), "set-start", Do::Restart)])]
    }
    pub(super) fn set_note(&self, s: impl Into<String>) -> El { text(s, self.look.t3, self.tone.dim).cut(Cut::Wrap(8)).line(self.look.t3 * 1.5).w_full().px(IN).py(8.0) }
    fn set_bad(&self, s: impl Into<String>, warn: bool) -> El { text(s, self.look.t4, if warn { self.tone.warn } else { self.tone.bad }).cut(Cut::Wrap(6)).line(self.look.t4 * 1.45).w_full() }
    /// The same as a line of the page.
    pub(super) fn set_wrong(&self, s: impl Into<String>, warn: bool) -> El { row().w_full().px(IN).py(4.0).child(self.set_bad(s, warn).grow(1.0)) }
    /// Something small below what it's about.
    pub(super) fn set_hint(&self, s: impl Into<String>) -> El { text(s, self.look.t4, self.tone.faint).cut(Cut::Wrap(4)).line(self.look.t4 * 1.45).w_full().px(IN).pt(4.0) }
    pub(super) fn set_head(&self, s: impl Into<String>, first: bool) -> El { row().w_full().px(IN).pt(if first { 4.0 } else { 22.0 }).pb(4.0).center_y().child(self.small(s, self.tone.faint).grow(1.0)) }
    /// Groups of lines, each with its name above, and something thin between one line and the next. They may be the first on their page.
    pub(super) fn set_groups(&self, v: Vec<Line>, first: bool) -> Vec<El> {
        let mut out: Vec<El> = vec![];
        let mut now: Option<String> = None;
        for l in v {
            if now.as_ref() != Some(&l.group) { if !l.group.is_empty() { out.push(self.set_head(&*l.group, first && out.is_empty())); } now = Some(l.group); }
            else { out.push(row().w_full().px(IN).child(el::el().h(1.0).grow(1.0).fill(self.tone.line))); }
            out.push(l.el);
        }
        out
    }
    /// The pointer is somewhere on the line of this one, or the keys are.
    fn is_near(&self, set: &Settings, at: &str) -> bool {
        let on = |k: &str| k.strip_prefix("row-").or(k.strip_prefix("un")).unwrap_or(k) == at || k.strip_prefix("seg-").and_then(|k| k.strip_prefix(at)).is_some_and(|k| k.starts_with('-'));
        on(&self.hot) || set.ring && on(&set.focus) || set.typed.as_ref().is_some_and(|t| t.key() == at)
    }
    /// What takes one back to what it is without the user, once that's near. The room for it is there before.
    fn set_undo(&self, set: &Settings, at: &At, usual: Option<String>) -> Option<El> {
        let (u, key) = (usual?, at.key());
        Some(if self.is_near(set, &key) { self.button(Sign::Undo, 28.0, self.look.r6 + 2.0, 14.0, &format!("un{key}"), &if matches!(at, At::Chat | At::Sight | At::Tier(_)) { tr("清除").into() } else if u.is_empty() { tr("恢复默认").into() } else { tr!("恢复默认：{}", u) }, Do::Set(Press::Usual(at.clone()))) } else { el::el().size(28.0, 28.0) })
    }
    /// One that can be set: its name, a line about what it's for, what went wrong with it, and at its right what sets it.
    pub(super) fn set_row(&self, set: &Settings, name: (&str, &str, &str), at: Option<&At>, usual: Option<String>, what: El, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (label, help, more) = name;
        let mut said = col().child(text(label, l.t3, t.ink).cut(Cut::Middle));
        let lost = at.is_some_and(|a| set.is_lost(a));
        if !help.is_empty() { said = said.child(text(help, l.t4, if lost { t.warn } else { t.faint }).cut(Cut::End).w_full().pt(1.0)); }
        if let Some((_, e)) = at.and_then(|a| set.came(&Ask::Put(a.clone()))) { said = said.child(self.set_bad(e, false).pt(2.0)); }
        let mut right = row().gap(4.0).center_y();
        if at.is_some_and(|a| self.sets_waits(&Ask::Put(a.clone()))) { right = right.child(self.spin(14.0)); }
        let right = right.children(at.and_then(|a| self.set_undo(set, a, usual))).child(what);
        let mut e = row().w_full().px(IN).py(if help.is_empty() { 7.0 } else { 9.0 }).gap(16.0).center_y().on_press(Do::Nothing).child(said.grow(1.0)).child(right);
        if let Some(a) = at { e = e.key(format!("row-{}", a.key())); }
        // All of it is said where there's more than the line has, or no room for that.
        let more = if more.is_empty() { help } else { more };
        if more != help || about(help, l.t4) > w * 0.62 { e = e.hint(more); }
        e
    }
    /// The same where there are only fields: the names are all as wide, and what's wrong is below.
    pub(super) fn set_form(&self, set: &Settings, label: &str, at: &At, usual: Option<String>, what: El) -> El {
        let mut e = col().w_full().px(IN).py(3.0).key(format!("row-{}", at.key())).on_press(Do::Nothing).child(row().w_full().gap(8.0).center_y().child(self.t(label, self.tone.dim).w(self.set_names())).child(what.grow(1.0)).children(self.set_undo(set, at, usual)).children(self.sets_waits(&Ask::Put(at.clone())).then(|| self.spin(14.0))));
        if let Some((_, b)) = set.came(&Ask::Put(at.clone())) { e = e.child(row().w_full().pl(self.set_names() + 8.0).pt(3.0).child(self.set_bad(b, false).grow(1.0))); }
        e
    }
    /// How wide those names are.
    pub(super) fn set_names(&self) -> f32 { (if words::now() == Tongue::Zh { NAME } else { NAME + 30.0 }) * (self.look.t3 / 14.0).max(1.0) }
    pub(super) fn switch(&self, key: &str, on: bool) -> El {
        let t = &self.tone;
        // The knob is as pale as the theme has it, or as dark.
        let knob = if on { t.on } else if self.is_dark() { [0xe6, 0xe6, 0xe6, 255] } else { [255; 4] };
        widgets::switch(on, if on { t.accent } else { a(t.ink, if self.hot == key { 0.34 } else { 0.26 }) }, knob)
    }
    pub(super) fn set_switch(&self, at: &At, label: &str, on: bool) -> El { let key = at.key(); row().label(label).radius(12.0).hover(self.tone.over).on_press(Do::Set(Press::Put(at.clone(), (!on).into()))).child(self.switch(&key, on)).key(key) }
    /// One of many that are only on or off, with others beside it. All of it can be pressed.
    pub(super) fn set_cell(&self, set: &Settings, at: &At, label: &str, note: Option<(&str, bool)>, on: bool) -> El {
        let (l, t) = (&self.look, &self.tone);
        let key = at.key();
        let mut e = row().label(label).h(l.h34).grow(1.0).px(IN).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Set(Press::Put(at.clone(), (!on).into())));
        e = e.child(text(label, l.t3, if note.is_some() { t.dim } else { t.ink }).cut(Cut::Middle).grow(1.0)).child(self.switch(&key, on));
        if let Some((n, _)) = note { e = e.hint(n); } else if about(label, l.t3) > 150.0 { e = e.hint(label); }
        if let Some((_, b)) = set.came(&Ask::Put(at.clone())) { e = e.hint(b).fill(a(t.bad, 0.12)); }
        e.key(key)
    }
    /// One of several, all in sight or in a list.
    pub(super) fn set_choice(&self, at: &At, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (v, now, key) = (self.options(at), self.option(at), at.key());
        if Self::varies(at) || !Self::beside_each(&v) || w < 440.0 { let label = now.and_then(|i| v.get(i)).map_or(tr("未设置"), |o| &o.1).to_owned(); return self.set_list(at, &label).w(200.0f32.min(w * 0.45)); }
        let seg = |i: usize| format!("seg-{key}-{i}");
        let round = (l.r10 - 2.0).max(0.0);
        row().key(&*key).padding(2.0).radius(l.r10).fill(t.soft).on_press(Do::Set(Press::Several(at.clone()))).child(mark(&key, now.map(seg).as_deref(), round, t.pick)).children(v.iter().enumerate().map(|(i, o)| row().key(seg(i)).label(&*o.1).h(l.h32 - 4.0).px(12.0).center().radius(round).hover(if now == Some(i) { [0; 4] } else { t.over }).on_press(Do::Set(Press::Put(at.clone(), o.0.clone()))).child(self.t(&*o.1, if now == Some(i) { t.ink } else { t.dim }))))
    }
    /// The button of a list, with what's chosen on it.
    pub(super) fn set_list(&self, at: &At, label: &str) -> El {
        let (l, t) = (&self.look, &self.tone);
        let key = at.key();
        let on = self.menu.as_ref().is_some_and(|m| m.from == menu::From::Button(key.clone()));
        row().key(key).label(label).h(l.h32).pl(12.0).pr(9.0).gap(7.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).hover(t.over).press(t.press).on_press(Do::Set(Press::Pick(at.clone()))).child(text(label, l.t3, t.ink).cut(Cut::Middle).grow(1.0)).child(self.sign(Sign::Down, 13.0, t.faint))
    }
    /// The same with what's chosen on it.
    pub(super) fn set_pick(&self, at: &At) -> El { let v = self.options(at); let label = self.option(at).and_then(|i| v.get(i)).map_or(tr("未设置"), |o| &o.1).to_owned(); self.set_list(at, &label) }
    /// A field, and in it what its number counts.
    pub(super) fn set_field(&self, set: &Settings, at: &At, hint: &str, sign: Option<Sign>, unit: &str) -> El {
        let (l, t) = (&self.look, &self.tone);
        let on = set.typed.as_ref() == Some(at);
        let key = at.key();
        let now = set.edits.get(at).cloned().unwrap_or_else(|| TextEdit::new(&set.now(at)).still());
        let mut f = row().h(l.h32).px(12.0).gap(8.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).hover(if on { [0; 4] } else { a(t.ink, 0.04) }).on_press(Do::Set(Press::Field(at.clone()))).label(hint).children(sign.map(|s| self.sign(s, 14.0, t.dim)));
        f = f.child(field(&now, hint, l.t3, t.ink, t.faint, t.select).key(format!("{key}-text")).grow(1.0)).key(&*key);
        if !unit.is_empty() { f = f.gap(4.0).child(self.small(unit, t.dim)); }
        if matches!(at, At::All | At::Here) && !now.text.is_empty() { f = f.pr(4.0).child(self.button(Sign::Close, 24.0, l.r6, 12.0, &format!("no{key}"), tr("清空（Esc）"), Do::Set(Press::Leave(at.clone())))); }
        f
    }
    /// The room for text of several lines, which is drawn once this is laid out.
    pub(super) fn set_text(&self, set: &Settings, at: &At) -> El {
        let on = set.typed.as_ref() == Some(at);
        col().key(at.key()).w_full().px(12.0).py(9.0).radius(self.look.r10).fill(if on { self.tone.used } else { self.tone.soft }).on_press(Do::Set(Press::Field(at.clone()))).child(match set.areas.get(at).filter(|_| set.sure.is_some()) { Some(a) => { let l = self.letters(); col().w_full().grow(1.0).scroll(a.scroll.at).child(text(a.text(), l.size, self.tone.ink).cut(Cut::Wrap(usize::MAX)).line(l.line).w_full()) } None => el::el().key(at.key() + "-area").w_full().grow(1.0) })
    }
    /// What can be taken back about a long text: that's at the end of what's said about it.
    pub(super) fn set_after(&self, set: &Settings, at: &At, about: &str, usual: Option<String>) -> El {
        let mut o = col().grow(1.0);
        if !about.is_empty() { o = o.child(text(about, self.look.t4, self.tone.faint).cut(Cut::Wrap(2)).line(self.look.t4 * 1.45).w_full()); }
        if let Some((_, b)) = set.came(&Ask::Put(at.clone())) { o = o.child(self.set_bad(b, false)); }
        row().w_full().px(IN).pt(4.0).gap(8.0).center_y().key(format!("row-{}", at.key())).on_press(Do::Nothing).child(o).children(self.set_undo(set, at, usual))
    }
    /// What's asked is on its way, or what came of it.
    pub(super) fn set_came(&self, set: &Settings, a: &Ask) -> Option<El> {
        let t = &self.tone;
        if self.sets_waits(a) { return Some(row().gap(8.0).px(IN).py(4.0).center_y().child(self.spin(14.0)).child(self.small(tr("正在等待回答"), t.dim))); }
        set.came(a).map(|(ok, s)| if ok { row().w_full().px(IN).py(4.0).child(text(s, self.look.t4, t.dim).cut(Cut::Wrap(4)).line(self.look.t4 * 1.45).grow(1.0)) } else { self.set_wrong(s, false) })
    }
    /// Why something that's read isn't there.
    pub(super) fn set_read(&self, set: &Settings, l: List) -> Vec<El> {
        let a = Ask::List(l.clone());
        match set.came(&a) {
            Some((_, e)) => vec![self.set_wrong(e, false), row().px(IN).pt(4.0).child(self.plain(tr("重试"), Some(Sign::Again), "set-again", Do::Set(Press::Again(l))))],
            None => vec![row().w_full().h(60.0).center().children(self.sets_waits(&a).then(|| self.spin(16.0)))],
        }
    }
    /// A list of which only what's in sight is there. All of it is as high as that would be.
    pub(super) fn set_long(&self, set: &Settings, n: usize, of: impl Fn(usize) -> El) -> El {
        let h = self.look.h32;
        let from = (((set.scroll.at - set.top) / h).floor() - 3.0).clamp(0.0, n as f32) as usize;
        let to = (from + (set.scroll.view.max(300.0) / h) as usize + 8).min(n);
        col().key("set-long").w_full().child(el::el().w_full().h(from as f32 * h)).children((from..to).map(of)).child(el::el().w_full().h((n - to) as f32 * h))
    }
    pub(super) fn set_buttons(&self, v: impl IntoIterator<Item = El>) -> El { row().w_full().px(IN).pt(8.0).gap(8.0).center_y().children(v) }
    /// A button of a page. Those of dialogs are higher.
    pub(super) fn set_button(&self, label: &str, key: &str, act: Press) -> El { let (l, t) = (&self.look, &self.tone); row().h(l.h32).px(12.0).radius(l.r10).center_y().key(key).label(label).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Set(act)).child(self.t(label, t.ink)) }
    pub(super) fn set_drop(&self, g: Gone) -> El { let (l, t, label) = (&self.look, &self.tone, tr("删除…")); row().h(l.h32).px(12.0).radius(l.r10).center_y().key("set-drop").label(label).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Set(Press::Remove(g))).child(self.t(label, t.bad)) }
    /// A line that leads somewhere.
    pub(super) fn set_way(&self, key: String, label: &str, more: &str, act: Press) -> El {
        let (l, t) = (&self.look, &self.tone);
        row().key(key).label(label).w_full().h(l.h32).px(IN).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Set(act)).child(text(label, l.t3, t.ink).cut(Cut::Middle).grow(1.0)).children((!more.is_empty()).then(|| self.small(more, t.dim)))
    }
}
pub(super) fn s(v: &Value) -> &str { v.as_str().unwrap_or_default() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_list_is_beside_what_is_chosen_where_there_is_room() {
        let p = parts(1500.0, 900.0, 176.0);
        assert_eq!((p.w, p.h, p.slim, p.split, p.page), (912.0, 640.0, false, true, 735.0));
        // Without room for the pages as well, they're on top, and a list has a page of its own.
        let p = parts(700.0, 500.0, 176.0);
        assert_eq!((p.slim, p.split, p.h), (false, false, 472.0));
        assert_eq!((parts(640.0, 500.0, 176.0).split, parts(560.0, 500.0, 176.0).split), (true, false));
        // A button closes it only where there's next to nothing around it that could be pressed for that, and the page is beside that.
        assert_eq!([(1300.0, 900.0), (900.0, 760.0), (1100.0, 500.0), (420.0, 760.0), (900.0, 500.0), (700.0, 500.0), (420.0, 640.0)].map(|(w, h)| parts(w, h, 176.0).full), [false, false, false, false, true, true, true]);
        assert_eq!((parts(700.0, 500.0, 176.0).page, parts(700.0, 760.0, 176.0).page), (467.0, 495.0));
    }
    fn keys(e: &El, v: &mut Vec<String>) { if e.action.is_some() && !e.key.is_empty() { v.push(e.key.clone()); } for k in &e.kids { keys(k, v); } }
    #[test]
    fn what_is_looked_for_is_above_the_pages() {
        let mut s = crate::app::app();
        s.sets = Some(Box::new(Settings::new(Value::Null)));
        for (size, first, close) in [((1300.0, 900.0), ["shade", "dialog", "at-All", "page-Common"], false), ((700.0, 500.0), ["shade", "dialog", "at-All", "page-Common"], true), ((420.0, 760.0), ["shade", "dialog", "at-Page", "at-All"], false), ((420.0, 600.0), ["shade", "dialog", "at-Page", "at-All"], true)] {
            s.size = size;
            let (shape, mut v) = (s.shape(0.0), vec![]);
            keys(&s.settings(&Shape { w: size.0, h: size.1, ..shape }), &mut v);
            assert_eq!((v[..4].iter().map(|k| k.as_str()).collect::<Vec<_>>(), v.iter().any(|k| k == "no")), (first.to_vec(), close), "{size:?}");
        }
    }
    #[test]
    fn the_browser_and_git_have_a_page_each() {
        let mut s = crate::app::app();
        (s.size, s.sets) = ((1300.0, 900.0), Some(Box::new(Settings::new(Value::Null))));
        let on = |e: El| { let mut v = vec![]; keys(&e, &mut v); v.retain(|k| k.starts_with("row-at-")); v };
        let p = s.sets_shape(1300.0, 900.0);
        let set = s.sets.as_deref().unwrap();
        assert_eq!(on(s.set_page(set, Topic::Web, p)), ["row-at-Own(\"browser\")", "row-at-Own(\"browser-ai\")", "row-at-Own(\"search\")"]);
        assert_eq!(on(s.set_page(set, Topic::Git, p)), ["row-at-Git(\"unstaged\")"]);
        // What's found says on which of them it is.
        let heads = |e: &El| e.kids.iter().flat_map(|k| &k.kids).chain(&e.kids).filter_map(|e| e.text.as_ref().map(|t| t.text.to_string())).collect::<Vec<_>>();
        let found = |find: &str| { let v = s.set_found(set, find, 700.0); heads(&col().children(v)) };
        assert!(found("搜索引擎").contains(&"浏览器".into()) && found("暂存").contains(&"Git".into()) && !found("暂存").contains(&"浏览器".into()));
    }
}
