//! What's at the right about the repository that's worked in: what isn't committed, with a message for it, and what was committed.

use qingqi::el::{self, Cut, col, row, text};

use crate::app::{App, Do, Focus};
use crate::git::{Commit, File, Found, How, Of, Repo};
use crate::look::{a, mix};
use crate::signs::Sign;
use crate::view::El;

/// How high a file is in a list, and a commit.
const FILE: f32 = 34.0;
const COMMIT: f32 = 54.0;
/// So many lines of the message are in sight.
pub const LINES: f32 = 3.0;

/// How long ago something was, for people.
fn ago(at: i64) -> String {
    match crate::desk::unix() - at { s if s < 60 => "刚刚".into(), s if s < 3600 => format!("{} 分钟前", s / 60), s if s < 86400 => format!("{} 小时前", s / 3600), s if s < 86400 * 30 => format!("{} 天前", s / 86400), _ => crate::view::day(at) }
}
/// The name of a file and the folder it's in.
fn apart(p: &str) -> (&str, &str) { p.rsplit_once('/').map_or((p, ""), |(d, n)| (n, d)) }

impl App {
    /// Something in the middle of the right, with a button if there's something to be done about it.
    pub fn nothing(&self, s: &str, b: Option<El>) -> El { col().w_full().py(28.0).gap(12.0).center_x().child(text(s, self.look.t3, self.tone.faint).cut(Cut::Wrap(4)).text_center()).children(b) }
    /// The repository, or what's there instead of it.
    fn repo_or(&self) -> Result<&Repo, El> {
        match &self.git.found {
            Some(Found::Repo(r)) => Ok(r),
            Some(Found::None) => Err(self.nothing("这个目录还没有用 git 管理", Some(self.plain("建立 git 仓库", None, "git-init", Do::Init)))),
            Some(Found::Bad(e)) => Err(self.nothing(e, None)),
            None => Err(self.nothing("正在读取", None)),
        }
    }
    fn count_of(&self, l: Option<(u32, u32)>) -> Vec<El> {
        let t = &self.tone;
        l.map_or(vec![], |(p, m)| vec![self.small(format!("+{p}"), if p > 0 { t.ok } else { t.faint }), self.small(format!("−{m}"), if m > 0 { t.bad } else { t.faint })])
    }
    fn letter(&self, h: How) -> El {
        let t = &self.tone;
        row().size(16.0, 20.0).center().child(text(h.letter(), self.look.t4, match h { How::New => t.ok, How::Gone | How::Torn => t.bad, _ => t.link }).mono())
    }
    /// A small button with a sign and a word.
    pub fn act_on(&self, s: Option<Sign>, word: impl Into<String>, key: &str, act: Do) -> El {
        let (l, t) = (&self.look, &self.tone);
        let word = word.into();
        row().key(key).label(&*word).h(28.0).px(9.0).gap(6.0).radius(l.r6 + 2.0).center_y().hover(t.over).press(t.press).on_press(act).children(s.map(|s| self.sign(s, 13.0, t.link))).child(self.small(word, t.link))
    }
    pub fn changes(&self, h: f32) -> Vec<El> {
        let (l, t) = (&self.look, &self.tone);
        let r = match self.repo_or() { Ok(r) => r, Err(e) => return vec![e] };
        let busy = self.git.busy;
        let mut out = vec![];
        // Where it is, and what others don't have yet.
        let name = if r.branch.is_empty() { "不在分支上".to_owned() } else { r.branch.clone() };
        let mut top = row().w_full().h(36.0).pl(10.0).pr(8.0).gap(4.0).center_y()
            .child(row().key("git-branch").label("分支").hint(format!("分支 {name}，点击切换")).h(28.0).px(8.0).gap(6.0).radius(l.r6 + 2.0).center_y().hover(t.over).on_press(Do::Branch).child(self.sign(Sign::Branch, 14.0, t.dim)).child(text(name, l.t3, t.ink).cut(Cut::Middle)).child(self.sign(Sign::Down, 12.0, t.faint)))
            .child(el::el().grow(1.0));
        if r.behind > 0 { top = top.child(self.small(format!("落后 {} 个提交", r.behind), t.dim)); }
        if let Some((n, _, new)) = r.pushes().filter(|p| p.0 > 0 || p.2) { top = top.child(self.act_on(Some(Sign::Send), if n > 0 { format!("推送 {n} 个提交") } else if new { "推送这个分支".into() } else { String::new() }, "git-push", Do::Push)); }
        out.push(top);
        // One file can be there twice: what's prepared of it, with a tick, and what isn't.
        let files: Vec<(&File, bool)> = r.staged.iter().map(|f| (f, true)).chain(r.torn.iter().chain(&r.files).map(|f| (f, false))).collect();
        if files.is_empty() { out.push(self.nothing("没有还没提交的改动", None)); return out; }
        let on = r.staged.len();
        let sum = files.iter().filter_map(|f| f.0.lines).reduce(|a, b| (a.0 + b.0, a.1 + b.1));
        let state = if on == 0 { 0 } else if on == files.len() { 2 } else { 1 };
        out.push(row().w_full().h(32.0).pl(14.0).pr(8.0).gap(8.0).center_y().child(self.tick(state, "git-all", "全部", Do::CheckAll)).child(self.small(format!("{} 个文件", files.len()), t.dim)).children(self.count_of(sum)).child(el::el().grow(1.0)).child(self.act_on(Some(Sign::Diff), "全部差异", "git-diff", Do::AllChanges)));
        // Only those in sight are there.
        let foot = self.look.t3 * 1.55 * LINES + 18.0 + 9.0 + l.h36 + 26.0;
        let room = (h - 36.0 - 32.0 - foot).max(FILE * 2.0);
        let at = self.panel.scroll.at;
        let from = ((at / FILE).floor().max(0.0) as usize).min(files.len());
        let to = (from + (room / FILE) as usize + 2).min(files.len());
        out.push(col().w_full().grow(1.0).key("shelf").px(8.0).scroll(at).child(el::el().h(from as f32 * FILE).w_full()).children(files[from..to].iter().map(|f| self.changed(f.0, f.1))).child(el::el().h((files.len() - to) as f32 * FILE + 8.0).w_full()));
        // What it's to say.
        let ready = on > 0 && !self.words.edit.text.trim().is_empty() && busy.is_none();
        let word = format!("提交 {on} 个文件");
        let go = if ready { self.main(&word, "git-commit", Do::Commit) } else { row().h(l.h36).px(14.0).radius(l.r10).center_y().key("git-commit").label(&*word).fill(t.soft).child(self.t(word.as_str(), t.faint)) };
        let used = self.focus == Focus::Words && self.dialog.is_none();
        out.push(col().w_full().px(14.0).pt(10.0).pb(14.0).gap(9.0)
            .child(col().w_full().h(self.look.t3 * 1.55 * LINES + 18.0).px(11.0).py(9.0).radius(l.r12).fill(if used { t.used } else { t.soft }).key("words").label("提交说明").on_press(Do::Words).child(el::el().key("words-text").w_full().grow(1.0)))
            .child(row().w_full().center_y().child(match busy { Some(b) => row().h(28.0).px(9.0).gap(8.0).center_y().child(self.spin(13.0)).child(self.small(b, t.dim)), None if on > 0 => self.act_on(Some(Sign::Pen), "让 AI 写", "git-words", Do::WriteWords).hint("用这个会话的模型写，会用模型额度"), None => el::el() }).child(el::el().grow(1.0)).child(go)));
        out
    }
    /// Whether something is chosen: not, some of it, or all.
    fn tick(&self, state: u8, key: &str, label: &str, act: Do) -> El {
        let t = &self.tone;
        let e = row().size(16.0, 16.0).radius(4.0).center();
        let e = match state { 0 => e.border(a(t.ink, 0.35)), 1 => e.fill(t.accent).child(el::el().size(8.0, 2.0).radius(1.0).fill(t.on)), _ => e.fill(t.accent).child(self.sign(Sign::Tick, 12.0, t.on)) };
        row().size(24.0, 28.0).center().key(key).label(label).on_press(act).child(e)
    }
    fn changed(&self, f: &File, on: bool) -> El {
        let (l, t) = (&self.look, &self.tone);
        let side = if on { "s" } else { "" };
        let (key, drop, tick) = (format!("f{side}-{}", f.path), format!("fd-{}", f.path), format!("fc{side}-{}", f.path));
        let of = Of { commit: None, staged: on, path: f.path.clone() };
        let hot = self.hot == key || self.hot == drop || self.hot == tick;
        let (n, d) = apart(&f.path);
        let end = if hot && !on && f.how != How::Torn && self.git.busy.is_none() { vec![self.button(Sign::Undo, 26.0, l.r6, 13.0, &drop, "放弃这个文件的改动", Do::Drop(f.path.clone()))] } else { self.count_of(f.lines) };
        row().key(key).label(n).w_full().h(FILE).pl(6.0).pr(6.0).gap(6.0).radius(l.r10).center_y().hover(t.over).on_press(Do::See(of.clone()))
            .child(self.tick(if on { 2 } else { 0 }, &tick, n, Do::Check(of))).child(self.letter(f.how))
            .child(row().grow(1.0).gap(7.0).center_y().child(text(n, l.t3, if on { t.ink } else { t.dim }).cut(Cut::Middle)).children((!d.is_empty()).then(|| text(d, l.t4, t.faint).cut(Cut::Path)))).children(end)
    }
    pub fn commits(&self) -> El {
        let r = match self.repo_or() { Ok(r) => r, Err(e) => return e };
        let (l, t) = (&self.look, &self.tone);
        if r.log.is_empty() { return self.nothing("还没有提交", None); }
        let head = |s: &str| row().w_full().h(28.0).px(10.0).center_y().child(self.small(s, t.faint));
        let mut e = col().w_full().grow(1.0).key("shelf").px(8.0).pb(14.0).scroll(self.panel.scroll.at);
        let mut last = None;
        for c in &r.log {
            if last != Some(c.here) && (c.here || last.is_some()) { e = e.child(head(if c.here { "还没有推送" } else { "已经推送" })); }
            last = Some(c.here);
            e = e.child(self.commit(c));
            match self.git.inside.get(&c.id) {
                Some(None) => e = e.child(row().h(FILE).pl(30.0).center_y().child(self.small("正在读取", t.faint))),
                Some(Some(v)) => {
                    if v.is_empty() { e = e.child(row().h(FILE).pl(30.0).center_y().child(self.small("没有改动文件", t.faint))); }
                    for f in v.iter().take(300) {
                        let (n, d) = apart(&f.path);
                        e = e.child(row().key(format!("cf-{}-{}", c.id, f.path)).label(n).w_full().h(FILE).pl(26.0).pr(10.0).gap(6.0).radius(l.r10).center_y().hover(t.over).on_press(Do::See(Of { commit: Some(c.id.clone()), staged: false, path: f.path.clone() }))
                            .child(self.letter(f.how)).child(row().grow(1.0).gap(7.0).center_y().child(text(n, l.t3, t.ink).cut(Cut::Middle)).children((!d.is_empty()).then(|| text(d, l.t4, t.faint).cut(Cut::Path)))).children(self.count_of(f.lines)));
                    }
                    if v.len() > 300 { e = e.child(row().h(FILE).pl(30.0).center_y().child(self.small(format!("另外 {} 个文件没有列出", v.len() - 300), t.faint))); }
                }
                None => {}
            }
        }
        e
    }
    fn commit(&self, c: &Commit) -> El {
        let (l, t) = (&self.look, &self.tone);
        let open = self.git.inside.contains_key(&c.id);
        row().key(format!("c-{}", c.id)).label(&*c.title).w_full().h(COMMIT).px(10.0).gap(8.0).radius(l.r10).center_y().hover(t.over).on_press(Do::Unfold(c.id.clone()))
            .child(col().grow(1.0).child(text(c.title.as_str(), l.t3, t.ink).cut(Cut::End))
                .child(row().pt(2.0).gap(8.0).center_y().child(text(&c.id[..c.id.len().min(7)], l.t4, mix(t.link, t.dim, 0.3)).mono()).child(self.small(ago(c.at), t.dim)).child(self.small(c.who.as_str(), t.faint))))
            .child(self.sign(if open { Sign::Below } else { Sign::Right }, 12.0, t.faint))
    }
}
