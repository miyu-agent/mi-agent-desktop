//! How the window for settings looks: the pages at the left, or on top where it's narrow, and beside them what can be set.

use serde_json::{Value, json};

use qingqi::el::{self, Cut, col, field, row, text};
use qingqi::widgets;

use super::*;
use crate::bend::mark;
use crate::look::a;
use crate::settings::{Ask, At, FEW, GIT, Gone, List, OWN, Of, Press, Provider, Settings, Sub, TIERS, TOPICS, Topic, Val, has, said};
use crate::signs::Sign;
use crate::words::{self, Tongue, tr, tr_as};

/// How large it is where there's room for that, and how much of it the pages take.
const SIZE: (f32, f32) = (860.0, 620.0);
/// The names of the pages are longer in English.
fn side() -> f32 { if words::now() == Tongue::Zh { 196.0 } else { 222.0 } }
/// Narrower than this, the pages are on top.
const SLIM: f32 = 612.0;
/// The room at the sides of a page, and of what's on it.
const PAD: f32 = 20.0;
const IN: f32 = 14.0;
/// How wide a field is beside what it's for.
const FIELD_WIDE: f32 = 264.0;
/// So many models are found by what's looked for everywhere.
const FOUND: usize = 30;

/// Something on a page: what it stands below, what it's found by, and how it looks.
struct Line { group: String, words: String, el: El }
fn s(v: &Value) -> &str { v.as_str().unwrap_or_default() }

impl App {
    /// The window for settings, over the rest.
    pub fn settings(&self, sh: &Shape) -> El {
        let Some(set) = &self.sets else { return col() };
        let (l, t) = (&self.look, &self.tone);
        let (w, h) = (SIZE.0.min(sh.w - 28.0), SIZE.1.min(sh.h - 28.0));
        let slim = w < SLIM;
        let find = set.sought();
        let wide = if slim { w } else { w - side() - 1.0 };
        let page = set.page.unwrap_or(Topic::Common);
        let name = TOPICS.iter().find(|p| p.0 == page).map_or("", |p| tr_as(p.2, "page"));
        let (title, body) = if !find.is_empty() { (String::from(tr("查找设置")), self.set_found(set, find, wide)) } else if !set.knows(page) { (name.into(), self.set_unknown()) } else { match set.sub() { Some(sub) => self.set_sub(set, sub, wide), None => (name.into(), self.set_page(set, page, wide)) } };
        // A prompt has all the room there is, and scrolls by itself.
        let whole = find.is_empty() && set.sub().is_none() && page == Topic::Prompt && set.prompt.is_some();
        let back = (find.is_empty() && set.sub().is_some()).then(|| self.button(Sign::Left, l.h32, l.r10, 14.0, "back", tr("返回（Esc）"), Do::Set(Press::Back)));
        let has_back = back.is_some();
        let head = row().w_full().h(54.0).pl(if has_back { PAD - 8.0 } else { PAD }).pr(12.0).gap(6.0).center_y().children(back).child(text(title, l.t2, t.ink).bold().cut(Cut::Middle).grow(1.0));
        let close = self.button(Sign::Close, l.h32, l.r10, 14.0, "no", tr("关闭（Esc）"), Do::No);
        let inner = col().key("set-page").w_full().grow(1.0).px(PAD).pb(PAD).gap(8.0).scroll(if whole { 0.0 } else { set.scroll.at }).children(body);
        let search = |e: El| e.child(self.set_field(set, &At::All, tr("搜索设置"), Some(Sign::Find)).w_full());
        let on = Some(format!("page-{page:?}")).filter(|_| find.is_empty());
        let mut e = if slim {
            // All of them in one row, or in two where that doesn't fit.
            let n = if w >= 500.0 && self.look.t3 < 14.6 && words::now() == Tongue::Zh { TOPICS.len() } else { TOPICS.len() / 2 };
            let tab = |p: &(Topic, Sign, &'static str)| { let name = tr_as(p.2, "tab"); let k = format!("page-{:?}", p.0); let e = row().key(&*k).label(name).h(l.h32).center().radius(l.r10).hover(if on.as_ref() == Some(&k) { [0; 4] } else { t.over }).on_press(Do::Set(Press::Turn(p.0))).child(self.t(name, if on.as_ref() == Some(&k) { t.ink } else { t.dim })); if n == TOPICS.len() { e.px(8.0) } else { e.grow(1.0) } };
            let tabs = col().w_full().px(PAD - 8.0).pb(8.0).child(mark("set-pages", on.as_deref(), l.r10, t.pick)).children(TOPICS.chunks(n).map(|c| row().w_full().children(c.iter().map(tab))));
            col().size(w, h).child(row().w_full().h(54.0).pl(PAD - 8.0).pr(12.0).gap(8.0).center_y().child(search(row().grow(1.0))).child(close)).child(tabs).child(el::el().h(1.0).w_full().fill(t.line)).children((has_back || !find.is_empty()).then_some(head)).children((!has_back && find.is_empty()).then(|| el::el().h(14.0).w_full())).child(inner)
        } else {
            let nav = |p: &(Topic, Sign, &'static str)| { let name = tr_as(p.2, "page"); let k = format!("page-{:?}", p.0); let at = on.as_ref() == Some(&k); row().key(k).label(name).w_full().h(l.h34).px(10.0).gap(10.0).radius(l.r10).center_y().hover(if at { [0; 4] } else { t.over }).on_press(Do::Set(Press::Turn(p.0))).child(self.sign(p.1, 16.0, t.dim)).child(self.t(name, t.ink).grow(1.0)) };
            let pages = col().w(side()).h_full().px(10.0).pt(12.0).child(search(row().w_full().pb(8.0))).child(col().w_full().gap(1.0).child(mark("set-pages", on.as_deref(), l.r10, t.pick)).children(TOPICS.iter().map(nav)));
            row().size(w, h).child(pages).child(el::el().size(1.0, h).fill(t.line)).child(col().w(wide).h_full().child(head.child(close)).child(inner))
        };
        e = e.key("dialog").radius(l.r16).fill(t.menu).border(t.edge).shadow(40.0).on_press(Do::Nothing);
        if let Some(q) = &set.sure {
            let (yes, no) = (Do::Set(Press::Sure), Do::Set(Press::Unsure));
            let yes = row().h(l.h36).px(14.0).radius(l.r10).center_y().key("sure-yes").label(&*q.yes).fill(t.soft).hover(t.over).press(t.press).on_press(yes).child(self.t(&*q.yes, if q.bad { t.bad } else { t.ink }).bold());
            let mut b = col().key("sure").w(400.0f32.min(w - 32.0)).padding(22.0).radius(l.r16).fill(t.menu).border(t.edge).shadow(40.0).on_press(Do::Nothing).child(text(&*q.title, l.t2, t.ink).bold().cut(Cut::Wrap(4)).w_full());
            if !q.about.is_empty() { b = b.child(text(&*q.about, l.t3, t.dim).cut(Cut::Wrap(8)).line(l.t3 * 1.5).w_full().pt(8.0)); }
            b = b.child(row().w_full().pt(16.0).gap(8.0).child(el::el().grow(1.0)).child(self.plain(tr("取消"), None, "sure-no", no)).child(yes));
            e = e.child(col().key("sure-shade").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).radius(l.r16).center().fill(t.shade).on_press(Do::Nothing).child(b));
        }
        self.shaded(e)
    }

    // ---------- What it's all made of ----------

    /// Nothing on the page can be asked.
    fn set_unknown(&self) -> Vec<El> {
        if self.desk.ready { return vec![self.set_note(tr("这个版本的 LiteMiyu 不支持在这里修改。请更新 LiteMiyu，或者在终端里运行 litemiyu config。"))]; }
        if self.desk.down.is_none() { return vec![self.set_note(tr("LiteMiyu 正在启动。"))]; }
        vec![self.set_note(tr("LiteMiyu 没有在运行，现在读不到它的设置。")), self.set_buttons([self.main(tr("重新启动"), "set-start", Do::Restart)])]
    }
    fn set_note(&self, s: impl Into<String>) -> El { text(s, self.look.t3, self.tone.dim).cut(Cut::Wrap(8)).line(self.look.t3 * 1.5).w_full() }
    fn set_bad(&self, s: impl Into<String>, warn: bool) -> El { text(s, self.look.t4, if warn { self.tone.warn } else { self.tone.bad }).cut(Cut::Wrap(6)).line(self.look.t4 * 1.45).w_full() }
    fn set_head(&self, s: impl Into<String>) -> El { row().w_full().pt(8.0).pl(IN).child(self.small(s, self.tone.faint)) }
    /// Several things that belong together, with a line between them.
    fn set_card(&self, v: impl IntoIterator<Item = El>) -> El {
        let mut e = col().w_full().radius(self.look.r14).fill(a(self.tone.ink, 0.045));
        for (i, r) in v.into_iter().enumerate() { if i > 0 { e = e.child(row().w_full().px(IN).child(el::el().h(1.0).grow(1.0).fill(self.tone.line))); } e = e.child(r); }
        e
    }
    /// Groups of them, each with its name above.
    fn set_cards(&self, v: Vec<Line>) -> Vec<El> {
        let (mut out, mut of): (Vec<El>, Vec<El>) = (vec![], vec![]);
        let mut now: Option<String> = None;
        for l in v {
            if now.as_ref() != Some(&l.group) { if !of.is_empty() { out.push(self.set_card(std::mem::take(&mut of))); } if !l.group.is_empty() { out.push(self.set_head(&*l.group)); } now = Some(l.group); }
            of.push(l.el);
        }
        if !of.is_empty() { out.push(self.set_card(of)); }
        out
    }
    /// One that can be set: its name, what it's for, what went wrong with it, and at its right what sets it. Where it's narrow, that's below.
    fn set_row(&self, set: &Settings, label: &str, help: &str, at: Option<&At>, usual: Option<String>, what: El, w: f32) -> El {
        let (l, t) = (&self.look, &self.tone);
        let mut name = row().gap(6.0).center_y().child(text(label, l.t3, t.ink).cut(Cut::Wrap(2)));
        if usual.is_some() { name = name.child(el::el().size(5.0, 5.0).radius(2.5).fill(t.dim)); }
        let mut said = col().gap(2.0).child(name);
        if !help.is_empty() { said = said.child(text(help, l.t4, t.dim).cut(Cut::Wrap(4)).line(l.t4 * 1.45).w_full()); }
        if let Some((_, e)) = at.and_then(|a| set.came(&Ask::Put(a.clone()))) { said = said.child(self.set_bad(e, false)); }
        let mut right = row().gap(6.0).center_y();
        if at.is_some_and(|a| self.sets_waits(&Ask::Put(a.clone()))) { right = right.child(self.spin(14.0)); }
        if let (Some(u), Some(at)) = (usual, at) { right = right.child(self.button(Sign::Undo, 28.0, l.r6, 14.0, &format!("un{}", at.key()), &if u.is_empty() { tr("恢复默认").into() } else { tr!("恢复默认：{}", u) }, Do::Set(Press::Usual(at.clone())))); }
        let right = right.child(what);
        if w < 420.0 { col().w_full().px(IN).py(11.0).gap(8.0).child(said.w_full()).child(right) } else { row().w_full().px(IN).py(11.0).gap(16.0).center_y().child(said.grow(1.0)).child(right) }
    }
    fn set_switch(&self, at: &At, label: &str, on: bool) -> El {
        let t = &self.tone;
        let key = at.key();
        // The knob is as pale as the theme has it, or as dark.
        let knob = if on { t.on } else if self.is_dark() { [0xe6, 0xe6, 0xe6, 255] } else { [255; 4] };
        row().label(label).radius(12.0).hover(t.over).on_press(Do::Set(Press::Put(at.clone(), (!on).into()))).child(widgets::switch(on, if on { t.accent } else { a(t.ink, if self.hot == key { 0.34 } else { 0.26 }) }, knob)).key(key)
    }
    /// One of several, all in sight or in a list.
    fn set_choice(&self, at: &At) -> El {
        let (l, t) = (&self.look, &self.tone);
        let (v, now, key) = (self.options(at), self.option(at), at.key());
        if !Self::beside_each(&v) { let label = now.and_then(|i| v.get(i)).map_or(tr("未设置"), |o| &o.1).to_owned(); return self.set_list(at, &label); }
        let seg = |i: usize| format!("seg-{key}-{i}");
        let round = (l.r10 - 2.0).max(0.0);
        row().key(&*key).padding(2.0).radius(l.r10).fill(t.soft).on_press(Do::Set(Press::Several(at.clone()))).child(mark(&key, now.map(seg).as_deref(), round, t.pick)).children(v.iter().enumerate().map(|(i, o)| row().key(seg(i)).label(&*o.1).h(l.h32 - 2.0).px(11.0).center().radius(round).hover(if now == Some(i) { [0; 4] } else { t.over }).on_press(Do::Set(Press::Put(at.clone(), o.0.clone()))).child(self.t(&*o.1, if now == Some(i) { t.ink } else { t.dim }))))
    }
    /// The button of a list, with what's chosen on it.
    fn set_list(&self, at: &At, label: &str) -> El {
        let (l, t) = (&self.look, &self.tone);
        let key = at.key();
        let on = self.menu.as_ref().is_some_and(|m| m.from == menu::From::Button(key.clone()));
        row().key(key).label(label).h(l.h36).pl(12.0).pr(9.0).gap(7.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).hover(t.over).press(t.press).on_press(Do::Set(Press::Pick(at.clone()))).child(text(label, l.t3, t.ink).cut(Cut::Middle).grow(1.0)).child(self.sign(Sign::Down, 13.0, t.faint))
    }
    /// A field, and beside it what saves it once something else is written there.
    fn set_field(&self, set: &Settings, at: &At, hint: &str, sign: Option<Sign>) -> El {
        let (l, t) = (&self.look, &self.tone);
        let on = set.typed.as_ref() == Some(at);
        let key = at.key();
        let now = set.edits.get(at).cloned().unwrap_or_else(|| TextEdit::new(&set.now(at)).still());
        let mut f = row().h(l.h36).grow(1.0).px(12.0).gap(8.0).radius(l.r10).center_y().fill(if on { t.used } else { t.soft }).hover(if on { [0; 4] } else { a(t.ink, 0.04) }).on_press(Do::Set(Press::Field(at.clone()))).label(hint).children(sign.map(|s| self.sign(s, 14.0, t.dim)));
        f = f.child(field(&now, hint, l.t3, t.ink, t.faint, t.select).key(format!("{key}-text")).grow(1.0)).key(&*key);
        if matches!(at, At::All | At::Here) && !now.text.is_empty() { f = f.pr(4.0).child(self.button(Sign::Close, 26.0, l.r6, 12.0, &format!("no{key}"), tr("清空（Esc）"), Do::Set(Press::Leave(at.clone())))); }
        row().gap(6.0).center_y().child(f).children(set.differs(at).then(|| self.main(tr("保存"), &format!("save{key}"), Do::Set(Press::Save(at.clone())))))
    }
    fn field_wide(w: f32) -> f32 { if w < 420.0 { w - 2.0 * (PAD + IN) } else { FIELD_WIDE.min(w * 0.46) } }
    /// Something that leads to its own page.
    fn set_way(&self, key: String, label: &str, about: &str, more: &str, warn: Option<&str>, sub: Sub) -> El {
        let (l, t) = (&self.look, &self.tone);
        let mut o = col().grow(1.0).gap(2.0).child(self.t(label, t.ink));
        if !about.is_empty() { o = o.child(text(about, l.t4, t.dim).cut(Cut::End)); }
        if let Some(w) = warn { o = o.child(self.set_bad(w, true)); }
        row().key(key).label(label).w_full().px(IN).py(10.0).gap(10.0).radius(l.r14).center_y().hover(t.over).on_press(Do::Set(Press::Open(sub))).child(o).children((!more.is_empty()).then(|| self.small(more, t.dim))).child(self.sign(Sign::Right, 13.0, t.faint))
    }
    /// What's asked is on its way, or what came of it.
    fn set_came(&self, set: &Settings, a: &Ask) -> Option<El> {
        let t = &self.tone;
        if self.sets_waits(a) { return Some(row().gap(8.0).pl(IN).center_y().child(self.spin(14.0)).child(self.small(tr("正在等待回答"), t.dim))); }
        set.came(a).map(|(ok, s)| row().w_full().px(IN).child(if ok { text(s, self.look.t4, t.dim).cut(Cut::Wrap(4)).line(self.look.t4 * 1.45).w_full() } else { self.set_bad(s, false) }))
    }
    /// Why something that's read isn't there.
    fn set_read(&self, set: &Settings, l: List) -> Vec<El> {
        let a = Ask::List(l.clone());
        match set.came(&a) {
            Some((_, e)) => vec![self.set_bad(e, false), row().child(self.plain(tr("再试一次"), Some(Sign::Again), "set-again", Do::Set(Press::Again(l))))],
            None => vec![row().w_full().h(60.0).center().children(self.sets_waits(&a).then(|| self.spin(16.0)))],
        }
    }
    /// A list of which only what's in sight is there. All of it is as high as that would be.
    fn set_long(&self, set: &Settings, n: usize, of: impl Fn(usize) -> El) -> El {
        let h = self.look.h38;
        let from = (((set.scroll.at - set.top) / h).floor() - 3.0).clamp(0.0, n as f32) as usize;
        let to = (from + (set.scroll.view.max(300.0) / h) as usize + 8).min(n);
        col().key("set-long").w_full().radius(self.look.r14).fill(a(self.tone.ink, 0.045)).child(el::el().w_full().h(from as f32 * h)).children((from..to).map(of)).child(el::el().w_full().h((n - to) as f32 * h))
    }
    fn set_buttons(&self, v: impl IntoIterator<Item = El>) -> El { row().w_full().pt(4.0).gap(8.0).center_y().children(v) }
    fn set_drop(&self, label: &str, g: Gone) -> El { let (l, t) = (&self.look, &self.tone); row().h(l.h36).px(14.0).radius(l.r10).center_y().key("set-drop").label(label).fill(t.soft).hover(t.over).press(t.press).on_press(Do::Set(Press::Remove(g))).child(self.t(label, t.bad)) }

    // ---------- Pages ----------

    fn set_own(&self, set: &Settings, at: At, o: &crate::settings::Own, w: f32) -> Line {
        let (now, label, help) = (self.own_now(o.name), tr(o.label), tr(o.help));
        let what = if o.all.is_empty() { self.set_switch(&at, label, now == true) } else { self.set_choice(&at) };
        // Those that are only on or off, and this program's own, say what they'd be again by themselves.
        let usual = (!self.own_usual(o.name)).then(String::new);
        Line { group: String::new(), words: [label, help, o.name].join("\n"), el: self.set_row(set, label, help, Some(&at), usual, what, w) }
    }
    /// One of LiteMiyu's, by what it says of it.
    fn set_item(&self, set: &Settings, i: &Value, w: f32) -> Line {
        let at = At::Lite(said(&i["key"]));
        let (label, help) = (s(&i["label"]), s(&i["help"]));
        let name = |v: &Value| i["choices"].as_array().into_iter().flatten().find(|c| c["value"] == *v).map_or_else(|| said(v), |c| said(&c["label"]));
        let usual = (i["isDefault"] == false && i["value"] != i["default"]).then(|| name(&i["default"]));
        let kind = s(&i["kind"]);
        let range = if let (true, Some(a), Some(b)) = (kind == "int", i["min"].as_i64(), i["max"].as_i64()) { Some(self.small(tr!("{} 到 {}", a, b), self.tone.faint)) } else { None };
        let el = match kind {
            "choice" => self.set_row(set, label, help, Some(&at), usual, self.set_choice(&at), w),
            "multiline" => {
                // It takes all the room there is, and more of it is scrolled to.
                let save = set.differs(&at).then(|| self.main(tr("保存"), &format!("save{}", at.key()), Do::Set(Press::Save(at.clone()))));
                col().w_full().child(self.set_row(set, label, help, Some(&at), usual, row().children(save), w)).child(col().w_full().px(IN).pb(IN).child(self.set_text(set, &at).h(118.0)))
            }
            _ => { let hint = match (kind, s(&i["default"])) { ("duration", "") => tr("例如 90s、2h").into(), (_, d) => d.to_owned() }; let differs = set.differs(&at); let wide = match kind { "int" => 104.0 + if differs { 62.0 } else { 0.0 }, "duration" => 166.0, _ => Self::field_wide(w) }; let range = range.filter(|_| !differs); self.set_row(set, label, help, Some(&at), usual, row().gap(10.0).center_y().children(range).child(self.set_field(set, &at, &hint, None).w(wide)), w) }
        };
        Line { group: said(&i["groupLabel"]), words: [label, help, s(&i["groupLabel"]), s(&i["key"])].join("\n"), el }
    }
    /// The room for text of several lines, which is drawn once this is laid out.
    fn set_text(&self, set: &Settings, at: &At) -> El {
        let on = set.typed.as_ref() == Some(at);
        col().key(at.key()).w_full().px(12.0).py(9.0).radius(self.look.r12).fill(if on { self.tone.used } else { self.tone.soft }).on_press(Do::Set(Press::Field(at.clone()))).child(match set.areas.get(at).filter(|_| set.sure.is_some()) { Some(a) => { let l = self.letters(); col().w_full().grow(1.0).scroll(a.scroll.at).child(text(a.text(), l.size, self.tone.ink).cut(Cut::Wrap(usize::MAX)).line(l.line).w_full()) } None => el::el().key(at.key() + "-area").w_full().grow(1.0) })
    }
    /// What can be found on a page.
    fn set_lines(&self, set: &Settings, page: Topic, w: f32) -> Vec<Line> {
        match page {
            Topic::Common | Topic::Look => OWN.iter().filter(|o| o.page == page).map(|o| self.set_own(set, At::Own(o.name), o, w)).collect(),
            Topic::Git => GIT.iter().map(|o| self.set_own(set, At::Git(o.name), o, w)).collect(),
            Topic::Lite => set.lite.as_ref().and_then(|l| l["items"].as_array()).into_iter().flatten().map(|i| self.set_item(set, i, w)).collect(),
            Topic::Models => {
                let Some(all) = &set.providers else { return vec![] };
                let mut v: Vec<Line> = [(At::Chat, tr("默认对话模型"), tr("新会话使用的模型。")), (At::Sight, tr("默认多模态模型"), tr("对话模型不支持多模态时，由它提供多模态能力。"))].into_iter().map(|(at, label, help)| {
                    let now = set.now(&at);
                    let help = if TIERS.iter().any(|t| t.0 == now) { format!("{help}{}", self.set_tier(set)) } else { help.into() };
                    let usual = (at == At::Sight && !now.is_empty()).then(|| tr("未设置").to_owned());
                    Line { group: String::new(), words: format!("{label}\n{help}\n{now}"), el: self.set_row(set, label, &help, Some(&at), usual, row().w(Self::field_wide(w)).child(self.set_list(&at, &set.called(&now)).grow(1.0)), w) }
                }).collect();
                for p in all { v.push(Line { group: tr("供应商").into(), words: format!("{}\n{}\n{}", p.name, p.id, p.url), el: self.set_provider(p) }); }
                v
            }
            Topic::Presets => {
                let mut v: Vec<Line> = set.item("sessions.default").map(|i| Line { group: String::new(), ..self.set_item(set, i, w) }).into_iter().collect();
                let Some(p) = &set.presets else { return v };
                v.extend(p["presets"].as_array().into_iter().flatten().map(|i| {
                    let marks: Vec<&str> = [("builtin", "builtin"), ("default", "default")].iter().filter(|m| i[m.0] == true).map(|m| s(&p["marks"][m.1])).filter(|m| !m.is_empty()).collect();
                    let id = s(&i["id"]);
                    Line { group: tr_as("预设", "page").into(), words: s(&i["name"]).into(), el: self.set_way(format!("one-{id}"), s(&i["name"]), "", &marks.join(p["marks"]["join"].as_str().unwrap_or(" ")), None, Sub::Preset(id.into())) }
                }));
                v
            }
            Topic::Prompt => vec![],
            Topic::Skills => {
                let one = |group: &str, i: &Value, at: At| Line { group: group.into(), words: [s(&i["shown"]), s(&i["name"]), s(&i["summary"])].join("\n"), el: self.set_row(set, s(&i["shown"]), s(&i["summary"]), Some(&at), None, self.set_switch(&at, s(&i["shown"]), i["on"] == true), w) };
                let of = |v: &Option<Value>, k: &str| v.as_ref().and_then(|v| v[k].as_array().cloned()).unwrap_or_default();
                of(&set.skills, "skills").iter().map(|i| one(tr("技能"), i, At::Skill(said(&i["name"])))).chain(of(&set.tools, "tools").iter().map(|i| one(tr("工具"), i, At::Tool(said(&i["name"]))))).collect()
            }
        }
    }
    /// What goes with choosing a model where one of the tiers was chosen, as that can't be taken back here.
    fn set_tier(&self, set: &Settings) -> String { tr!("现在使用模型分级里的“{}”。在这里换成别的模型以后，要运行 litemiyu config 才能换回分级。", set.called(&set.chat)) }
    fn set_provider(&self, p: &Provider) -> El {
        let n = p.models.len();
        let mut about = vec![if n > 0 { tr!("{} 个模型", n) } else { tr("还没有模型").into() }];
        about.push(match p.key.as_str() { "secret" => tr("密钥已保存").into(), "env" => tr("密钥来自环境变量").into(), "missing" => tr("未设置密钥").into(), _ => tr("不使用密钥").into() });
        if p.shared { about.push(tr("系统共用").into()); }
        self.set_way(format!("one-{}", p.id), &p.name, &about.join(say::SEP), if p.id == p.name { "" } else { &p.id }, p.reason.as_deref().or(p.error.as_deref()), Sub::Provider(p.id.clone()))
    }
    fn set_page(&self, set: &Settings, page: Topic, w: f32) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let mut out = self.set_cards(self.set_lines(set, page, w));
        match page {
            Topic::Common => {
                let open = self.plain(tr("打开文件"), Some(Sign::Out), "set-file", Do::Set(Press::File));
                out.push(self.set_card([self.set_row(set, tr("其他设置"), tr("尺寸、行数等写在 settings.conf 里，保存以后回到这个窗口就生效。"), None, None, open, w)]));
            }
            Topic::Lite => {
                let Some(v) = &set.lite else { return self.set_read(set, List::Lite) };
                if let Some(b) = v["broken"].as_str() { out.insert(0, self.set_bad(b, false)); }
                for i in v["ignored"].as_array().into_iter().flatten() { out.push(self.set_bad(s(i), true)); }
                out.push(row().w_full().px(IN).pt(4.0).child(self.small(tr("其他设置要在终端里运行 litemiyu config 修改。"), t.faint)));
            }
            Topic::Models => {
                let Some(v) = &set.providers else { return self.set_read(set, List::Providers) };
                if let Some((_, b)) = set.came(&Ask::List(List::Providers)) { out.insert(0, self.set_bad(b, false)); }
                if v.is_empty() { out.push(self.set_note(tr("还没有供应商。添加一个和它的密钥，就可以开始对话。"))); }
                out.push(self.set_buttons([if v.is_empty() { self.main(tr("添加供应商"), "set-add", Do::Set(Press::Vendors)) } else { self.plain(tr("添加供应商"), Some(Sign::Plus), "set-add", Do::Set(Press::Vendors)) }]));
            }
            Topic::Presets => {
                let Some(p) = &set.presets else { return self.set_read(set, List::Presets) };
                if let Some(m) = p["missingDefault"].as_str() { out.insert(0, self.set_bad(tr!("默认预设 {} 不存在", m), true)); }
                out.push(self.set_buttons([self.plain(tr("新建预设"), Some(Sign::Plus), "set-add", Do::Set(Press::Open(Sub::AddPreset)))]));
            }
            Topic::Prompt => {
                let Some((_, none)) = &set.prompt else { return self.set_read(set, List::Prompt) };
                out.push(self.set_note(tr("每次对话开始时发送给 AI。修改以后，原来的会话会有一次不能使用缓存。")));
                out.push(self.set_text(set, &At::Prompt).grow(1.0));
                if let Some((_, e)) = set.came(&Ask::Put(At::Prompt)) { out.push(self.set_bad(e, false)); }
                let mut v = vec![];
                if set.differs(&At::Prompt) { v.extend([self.main(tr("保存"), "set-save", Do::Set(Press::Save(At::Prompt))), self.plain(tr("放弃修改"), None, "set-leave", Do::Set(Press::Leave(At::Prompt)))]); }
                if !none { v.push(self.plain(tr("清空提示词"), None, "set-usual", Do::Set(Press::Usual(At::Prompt)))); }
                if set.differs(&At::Prompt) { v.push(self.small(tr("Ctrl+S 保存"), t.faint)); }
                out.push(row().w_full().h(l.h36).gap(8.0).center_y().children(v));
            }
            Topic::Skills => {
                if set.skills.is_none() && set.tools.is_none() { return self.set_read(set, List::Skills); }
                if out.is_empty() { out.push(self.set_note(tr("没有可以开关的技能和工具。"))); }
                for i in set.skills.as_ref().and_then(|v| v["broken"].as_array()).into_iter().flatten() { out.push(self.set_bad(s(i), true)); }
                out.push(row().w_full().px(IN).pt(4.0).child(self.small(tr("对全部会话有效。预设里也打开时才能使用。"), t.faint)));
            }
            Topic::Look | Topic::Git => {}
        }
        out
    }
    /// What's looked for, from all pages.
    fn set_found(&self, set: &Settings, find: &str, w: f32) -> Vec<El> {
        let mut v = vec![];
        for (p, _, name) in TOPICS {
            let name = tr_as(name, "page");
            if !set.knows(p) { continue; }
            // The default preset is on two pages, and is found on one.
            v.extend(self.set_lines(set, p, w).into_iter().filter(|l| !(p == Topic::Presets && l.group.is_empty()) && has(find, &[&l.words, name, &l.group])).map(|l| Line { group: name.into(), ..l }));
            if p == Topic::Models { v.extend(set.providers.iter().flatten().flat_map(|p| p.models.iter().map(move |m| (p, m))).filter(|(p, m)| has(find, &[&m.id, &m.name, &p.name])).take(FOUND).map(|(p, m)| Line { group: name.into(), words: String::new(), el: self.set_way(format!("found-{}/{}", p.id, m.id), &m.name, &p.name, "", None, Sub::Model(p.id.clone(), m.id.to_string())) })); }
            if p == Topic::Prompt && has(find, &[name]) { v.push(Line { group: name.into(), words: String::new(), el: { let (l, t) = (&self.look, &self.tone); row().key("found-prompt").label(name).w_full().px(IN).py(10.0).radius(l.r14).center_y().hover(t.over).on_press(Do::Set(Press::Turn(p))).child(self.t(name, t.ink).grow(1.0)).child(self.sign(Sign::Right, 13.0, t.faint)) } }); }
        }
        if v.is_empty() { return vec![row().w_full().h(80.0).center().child(self.t(if set.asked.is_empty() { tr("无匹配项") } else { tr("正在查找") }, self.tone.dim))]; }
        self.set_cards(v)
    }

    // ---------- What's below a page ----------

    fn set_sub(&self, set: &Settings, sub: &Sub, w: f32) -> (String, Vec<El>) {
        let (l, t) = (&self.look, &self.tone);
        let wide = Self::field_wide(w);
        let gone = || ("".into(), vec![self.set_note(tr("已经不在了。"))]);
        let new = |o: Of, label: &str, help: &str, hint: &str| { let at = At::New(o); self.set_row(set, label, help, Some(&at), None, self.set_field(set, &at, hint, None).w(wide), w) };
        let several = |o: Of, label: &str| { let at = At::New(o); self.set_row(set, label, "", Some(&at), None, self.set_choice(&at), w) };
        let add = |out: &mut Vec<El>, label: &str| { let busy = self.sets_waits(&Ask::Add); out.push(self.set_buttons([self.main(label, "set-add", Do::Set(Press::Add))].into_iter().chain(busy.then(|| self.spin(16.0))))); if !busy { out.extend(self.set_came(set, &Ask::Add)); } };
        match sub {
            Sub::Provider(id) => {
                let Some(p) = set.provider(id) else { return gone() };
                let at = |o: Of| At::Provider(id.clone(), o);
                let line = |o: Of, label: &str, help: &str, hint: &str| { let at = at(o); self.set_row(set, label, help, Some(&at), None, self.set_field(set, &at, hint, None).w(wide), w) };
                let mut out = vec![];
                if let Some(r) = p.reason.as_ref().or(p.error.as_ref()) { out.push(row().w_full().px(IN).child(self.set_bad(r.as_str(), true))); }
                let key = match p.key.as_str() { "secret" => ("", tr("已保存，留空则不更改")), "env" => (tr("现在来自环境变量，填写以后改用新的。"), ""), _ if p.shared => ("", tr("使用系统共用配置里的密钥，填写后改用新的")), _ => ("", tr("未设置密钥")) };
                out.push(self.set_card([line(Of::Name, tr("显示名称"), "", &p.id), line(Of::Url, tr("地址"), "", tr("未填写时使用模型目录中的地址")), self.set_row(set, tr("接口"), "", Some(&at(Of::Api)), None, self.set_choice(&at(Of::Api)), w), line(Of::Key, tr("密钥"), key.0, key.1)]));
                if p.shared { out.push(row().w_full().px(IN).child(self.small(tr("来自系统共用，修改后保存到 LiteMiyu 的配置"), t.faint))); }
                let test = Ask::Test(id.clone(), None);
                let mut b = vec![self.plain(tr("测试连接"), None, "set-test", Do::Set(Press::Test(id.clone(), None))).hint(tr("只取回模型列表，不产生费用")), self.plain(tr("获取模型"), None, "set-refresh", Do::Set(Press::Refresh(id.clone()))).hint(tr("重新取回这一家的模型列表"))];
                if !p.shared { b.extend([el::el().grow(1.0), self.set_drop(tr("删除…"), Gone::Provider(id.clone()))]); }
                out.push(self.set_buttons(b));
                out.extend(self.set_came(set, &test).or_else(|| self.set_came(set, &Ask::Refresh(id.clone()))));
                // Its models.
                let find = set.edits.get(&At::Here).map_or("", |e| e.text.trim());
                let v: Vec<usize> = p.models.iter().enumerate().filter(|(_, m)| find.is_empty() || has(find, &[&m.id, &m.name])).map(|m| m.0).collect();
                out.push(row().w_full().pt(10.0).pl(IN).gap(8.0).center_y().child(self.small(if find.is_empty() { tr_as("模型", "many").into() } else { tr!("模型{}{} 个", say::SEP, v.len()) }, t.faint).grow(1.0)).child(self.plain(tr("添加模型"), Some(Sign::Plus), "set-add", Do::Set(Press::Open(Sub::AddModel(id.clone()))))));
                if p.models.len() > FEW { out.push(self.set_field(set, &At::Here, tr("搜索模型"), Some(Sign::Find)).w_full()); }
                if v.is_empty() { out.push(row().w_full().h(48.0).center().child(self.t(if p.models.is_empty() { tr("还没有模型") } else { tr("没有匹配的模型") }, t.dim))); return (p.name.clone(), out); }
                out.push(self.set_long(set, v.len(), |i| {
                    let m = &p.models[v[i]];
                    let full = format!("{id}/{}", m.id);
                    let marks: Vec<&str> = [(set.chat == full, tr("默认对话")), (set.sight == full, tr("默认多模态")), (m.custom, tr("自定义")), (!m.usable, tr("不可用"))].iter().filter(|m| m.0).map(|m| m.1).collect();
                    row().key(format!("model-{}", m.id)).label(&*m.name).w_full().h(l.h38).px(IN).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Set(Press::Open(Sub::Model(id.clone(), m.id.to_string())))).child(text(&*m.name, l.t3, t.ink).cut(Cut::Middle).grow(1.0)).children((!marks.is_empty()).then(|| self.small(marks.join(say::SEP), t.dim))).child(self.sign(Sign::Right, 13.0, t.faint))
                }));
                (p.name.clone(), out)
            }
            Sub::Model(id, m) => {
                let Some((p, m)) = set.provider(id).and_then(|p| Some((p, p.model(m)?))) else { return gone() };
                let at = |o: Of| At::Model(id.clone(), m.id.to_string(), o);
                let other = |v: &Val| if v.other.is_empty() { String::new() } else { tr!("{}（{}）", v.other, v.from) };
                let usual = |v: &Val| v.own.then(|| other(v));
                let line = |o: Of, label: &str, help: &str, v: &Val| { let hint = other(v); self.set_row(set, label, help, Some(&at(o)), usual(v), self.set_field(set, &at(o), if hint.is_empty() { tr("未知") } else { &hint }, None).w(wide), w) };
                let mut card = vec![line(Of::Window, tr("上下文窗口"), tr("多少 token，可以写成 64k"), &m.window), line(Of::Output, tr("最大输出"), tr("多少 token"), &m.output), self.set_row(set, tr("输入类型"), "", Some(&at(Of::Inputs)), usual(&m.inputs).map(|_| String::new()), self.set_choice(&at(Of::Inputs)), w)];
                if !m.efforts.is_empty() { card.push(self.set_row(set, tr("思考强度"), "", Some(&at(Of::Effort)), usual(&m.effort), self.set_choice(&at(Of::Effort)), w)); }
                if m.heats { card.push(line(Of::Heat, tr("温度"), tr("0 到 2"), &m.heat)); }
                let mut out = vec![row().w_full().px(IN).pb(2.0).child(self.small(format!("{}{}{}", p.name, say::SEP, m.id), t.dim)), self.set_card(card)];
                let full = format!("{id}/{}", m.id);
                let mut b = vec![];
                if m.usable && set.chat != full { b.push(self.plain(tr("设为默认对话模型"), None, "set-chat", Do::Set(Press::Put(At::Chat, json!(full))))); }
                if m.usable && m.images && set.sight != full { b.push(self.plain(tr("设为默认多模态模型"), None, "set-sight", Do::Set(Press::Put(At::Sight, json!(full))))); }
                if !b.is_empty() { out.push(self.set_buttons(b)); if set.chat.starts_with('@') { out.push(row().w_full().px(IN).child(text(self.set_tier(set), l.t4, t.faint).cut(Cut::Wrap(3)).line(l.t4 * 1.45).w_full())); } }
                for at in [At::Chat, At::Sight] { if let Some((_, e)) = set.came(&Ask::Put(at)) { out.push(self.set_bad(e, false)); } }
                let a = Ask::Test(id.clone(), Some(m.id.to_string()));
                let mut b = vec![self.plain(tr("测试，产生很少的费用"), None, "set-test", Do::Set(Press::Test(id.clone(), Some(m.id.to_string())))).hint(tr("用这个模型发送一句话"))];
                if m.custom { b.extend([el::el().grow(1.0), self.set_drop(tr("删除…"), Gone::Model(id.clone(), m.id.to_string()))]); }
                out.push(self.set_buttons(b));
                out.extend(self.set_came(set, &a));
                out.extend(self.set_came(set, &Ask::Remove(Gone::Model(id.clone(), m.id.to_string()))));
                (m.name.to_string(), out)
            }
            Sub::AddModel(id) => {
                let mut out = vec![self.set_card([new(Of::Id, tr("模型名称"), tr("供应商没有列出的模型，按它的文档填写。"), "")])];
                add(&mut out, tr("添加"));
                (tr!("添加模型：{}", set.provider(id).map_or(id, |p| &p.name)), out)
            }
            Sub::Vendors => {
                let title = tr("添加供应商").to_owned();
                let custom = self.set_card([self.set_way("vendor-".into(), tr("自定义…"), tr("填写地址，添加名单里没有的供应商或者本机的模型服务"), "", None, Sub::Vendor(None))]);
                let Some(c) = &set.catalog else { let mut v = vec![custom]; v.extend(self.set_read(set, List::Catalog)); return (title, v) };
                let list = |k: &str| c[k].as_array().into_iter().flatten().map(|i| (s(&i["id"]), s(&i["name"]))).collect::<Vec<_>>();
                let first = list("featured");
                let rest: Vec<_> = list("all").into_iter().filter(|a| !first.iter().any(|f| f.0 == a.0)).collect();
                let find = set.edits.get(&At::Here).map_or("", |e| e.text.trim());
                let v: Vec<(&str, &str)> = first.into_iter().chain(rest).filter(|i| find.is_empty() || has(find, &[i.0, i.1])).collect();
                let mut out = vec![custom];
                if let Some((_, e)) = set.came(&Ask::List(List::Catalog)) { out.extend([self.set_bad(e, true), row().child(self.plain(tr("再试一次"), Some(Sign::Again), "set-again", Do::Set(Press::Again(List::Catalog))))]); return (title, out); }
                out.push(self.set_field(set, &At::Here, tr("按名称或编号搜索"), Some(Sign::Find)).w_full());
                if v.is_empty() { out.push(row().w_full().h(48.0).center().child(self.t(tr("没有匹配的供应商"), t.dim))); return (title, out); }
                out.push(self.set_long(set, v.len(), |i| { let (id, name) = v[i]; row().key(format!("vendor-{id}")).label(name).w_full().h(l.h38).px(IN).gap(10.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Set(Press::Open(Sub::Vendor(Some((id.into(), name.into())))))).child(self.t(name, t.ink).grow(1.0)).children(set.provider(id).map(|_| self.small(tr("已添加"), t.dim))).child(self.sign(Sign::Right, 13.0, t.faint)) }));
                (title, out)
            }
            Sub::Vendor(of) => {
                let key = match set.auth { 0 => Some(new(Of::Key, tr("密钥"), "", "")), 1 => { let env = of.as_ref().and_then(|o| set.catalog.as_ref()?["all"].as_array()?.iter().find(|i| i["id"] == *o.0)?["env"][0].as_str()).unwrap_or(""); Some(new(Of::Env, tr("变量名"), tr("从这个环境变量里读取密钥。"), env)) } _ => None };
                let mut card = vec![];
                if of.is_none() { card.extend([new(Of::Url, tr("地址"), "", tr("例如：https://api.example.com/v1")), several(Of::Api, tr("接口")), new(Of::Name, tr("显示名称"), "", tr("未填写时显示编号")), new(Of::Id, tr("编号"), tr("可以不填。"), tr("例如：relay"))]); }
                card.push(several(Of::Auth, tr("认证")));
                card.extend(key);
                let mut out = vec![self.set_card(card)];
                add(&mut out, tr("添加"));
                (match of { Some((_, name)) => tr!("添加 {}", name), None => tr("添加自定义供应商").into() }, out)
            }
            Sub::Preset(id) => {
                let Some((_, v)) = set.tree.as_ref().filter(|t| t.0 == *id) else { return (id.clone(), self.set_read(set, List::Tree(id.clone()))) };
                let fixed = v["preset"]["builtin"] == true;
                let at = At::Preset(id.clone());
                let mut out = vec![];
                if fixed { out.push(row().w_full().px(IN).child(self.small(tr("内置的预设不能修改。"), t.dim))); }
                else {
                    out.push(self.set_card([self.set_row(set, s(&v["words"]["nameRow"]), "", Some(&at), None, self.set_field(set, &at, "", None).w(wide), w)]));
                    out.push(self.set_buttons([self.plain(s(&v["words"]["toggleAll"]), None, "set-every", Do::Set(Press::Every(id.clone()))), el::el().grow(1.0), self.set_drop(tr("删除…"), Gone::Preset(id.clone()))]));
                    out.extend(self.set_came(set, &Ask::Every(id.clone())));
                    out.extend(self.set_came(set, &Ask::May(id.clone())));
                    out.extend(self.set_came(set, &Ask::Remove(Gone::Preset(id.clone()))));
                }
                for g in v["groups"].as_array().into_iter().flatten() {
                    let of: Vec<&Value> = v["features"].as_array().into_iter().flatten().filter(|f| f["group"] == g["group"]).collect();
                    if of.is_empty() { continue; }
                    if let Some(title) = g["title"].as_str() { out.push(self.set_head(format!("{title}  {}/{}", g["on"], g["total"]))); }
                    out.push(self.set_card(of.into_iter().map(|f| {
                        let at = At::Has(id.clone(), said(&f["id"]));
                        let on = f["on"] == true;
                        let mut e = row().w_full().px(IN).py(7.0).gap(12.0).center_y().child({ let mut o = col().grow(1.0).child(self.t(s(&f["label"]), t.ink)); if let Some(n) = f["note"].as_str() { o = o.child(text(n, l.t4, if f["warn"] == true { t.warn } else { t.dim }).cut(Cut::Wrap(3)).w_full()); } if let Some((_, e)) = set.came(&Ask::Put(at.clone())) { o = o.child(self.set_bad(e, false)); } o });
                        e = if fixed { e.child(self.small(if on { tr("开启") } else { tr_as("关闭", "switch") }, if on { t.dim } else { t.faint })) } else { e.child(self.set_switch(&at, s(&f["label"]), on)) };
                        e
                    })));
                }
                (said(&v["preset"]["name"]), out)
            }
            Sub::AddPreset => {
                let mut out = vec![self.set_card([new(Of::Name, tr("名称"), "", ""), several(Of::Base, tr("一开始打开"))])];
                add(&mut out, tr("新建"));
                (tr("新建预设").into(), out)
            }
        }
    }
}
