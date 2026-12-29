use std::env;
use std::process::Command;

use crate::acp::AcpClient;
use crate::acp::protocol::{
    AcpEvent, ConfigOption, HistoryItem, PresetItem, SessionSummary, SessionUsage, ToolCallState,
    ToolStatus, TurnUsage,
};
use crate::canvas::{Canvas, Rect, text_y_centered};
use crate::font::{FontCache, FontFace};
use crate::markdown;
use crate::theme::{Palette, ThemeMode};

#[derive(Clone, Debug)]
pub enum TimelineItem {
    User { text: String },
    Thought { text: String, expanded: bool },
    Assistant { text: String },
    ToolCall(ToolCallState),
    TurnUsage { usage: TurnUsage },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitAction {
    ToggleSidebar,
    ToggleTheme,
    NewSession,
    OpenSession(String),
    DeleteSession(String),
    LoadOlderHistory,
    ToggleItem(usize),
    CopyCode(String),
    FocusComposer,
    TogglePlusMenu,
    PickAttachment,
    PickWorkdir,
    RemoveAttachment(usize),
    SendOrCancel,
    CompactNow,
    CycleModel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PickerRequest {
    Attachment,
    Workdir(String),
}

#[derive(Clone, Debug)]
pub struct HitRegion {
    pub rect: Rect,
    pub action: HitAction,
}

pub struct UiState {
    pub palette: Palette,
    pub theme_override: Option<ThemeMode>,
    pub sidebar_open: bool,
    pub connected: bool,
    pub agent_label: String,
    pub status_banner: Option<String>,
    pub cwd: String,

    pub sessions: Vec<SessionSummary>,
    pub active_session_id: Option<String>,
    pub active_session_title: String,
    pub history_cursor: Option<String>,
    pub has_more_history: bool,
    pub items: Vec<TimelineItem>,
    pub config_options: Vec<ConfigOption>,
    pub presets: Vec<PresetItem>,
    pub active_preset: String,
    pub session_usage: SessionUsage,
    pub streaming: bool,
    pub pending_prompt: Option<String>,
    pub pending_prompt_files: Vec<String>,
    pub attachments: Vec<String>,
    pub plus_menu_open: bool,
    pub plus_btn_rect: Rect,
    pub pending_picker: Option<PickerRequest>,

    pub input: String,
    pub cursor: usize,
    pub preedit: String,
    pub composer_focused: bool,

    pub sidebar_scroll_y: f32,
    pub max_sidebar_scroll_y: f32,
    pub sidebar_rect: Rect,
    pub scroll_y: f32,
    pub max_scroll_y: f32,
    pub timeline_rect: Rect,
    pub composer_rect: Rect,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub hits: Vec<HitRegion>,
    pub toast: Option<String>,
}

impl UiState {
    pub fn new(cwd: String) -> Self {
        Self {
            palette: Palette::load(None),
            theme_override: None,
            sidebar_open: true,
            connected: false,
            agent_label: "litemiyu".to_owned(),
            status_banner: None,
            cwd,
            sessions: Vec::new(),
            active_session_id: None,
            active_session_title: String::new(),
            history_cursor: None,
            has_more_history: false,
            items: Vec::new(),
            config_options: Vec::new(),
            presets: Vec::new(),
            active_preset: String::new(),
            session_usage: SessionUsage::default(),
            streaming: false,
            pending_prompt: None,
            pending_prompt_files: Vec::new(),
            attachments: Vec::new(),
            plus_menu_open: false,
            plus_btn_rect: Rect::default(),
            pending_picker: None,
            input: String::new(),
            cursor: 0,
            preedit: String::new(),
            composer_focused: true,
            sidebar_scroll_y: 0.0,
            max_sidebar_scroll_y: 0.0,
            sidebar_rect: Rect::default(),
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            timeline_rect: Rect::default(),
            composer_rect: Rect::default(),
            pointer_x: -1.0,
            pointer_y: -1.0,
            hits: Vec::with_capacity(96),
            toast: None,
        }
    }

    pub fn insert_text(&mut self, s: &str) {
        self.input.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    pub fn backspace(&mut self) {
        if self.cursor == 0 {
            return;
        }
        let prev = self.input[..self.cursor]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0);
        self.input.drain(prev..self.cursor);
        self.cursor = prev;
    }

    pub fn delete_forward(&mut self) {
        if self.cursor >= self.input.len() {
            return;
        }
        let next = self.input[self.cursor..]
            .chars()
            .next()
            .map(|c| self.cursor + c.len_utf8())
            .unwrap_or(self.input.len());
        self.input.drain(self.cursor..next);
    }

    pub fn move_left(&mut self) {
        if self.cursor > 0 {
            self.cursor = self.input[..self.cursor]
                .char_indices()
                .next_back()
                .map(|(i, _)| i)
                .unwrap_or(0);
        }
    }

    pub fn move_right(&mut self) {
        if self.cursor < self.input.len() {
            self.cursor = self.input[self.cursor..]
                .chars()
                .next()
                .map(|c| self.cursor + c.len_utf8())
                .unwrap_or(self.input.len());
        }
    }

    pub fn clear_to_start(&mut self) {
        self.input.drain(..self.cursor);
        self.cursor = 0;
    }

    pub fn paste_from_clipboard(&mut self) {
        if let Ok(out) = Command::new("wl-paste").arg("--no-newline").output()
            && out.status.success()
            && let Ok(text) = String::from_utf8(out.stdout)
        {
            self.insert_text(&text);
            self.toast = None;
        }
    }

    pub fn toggle_theme(&mut self) {
        let next = if self.palette.is_dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.theme_override = Some(next);
        self.palette = Palette::load(self.theme_override);
    }

    pub fn apply_event(&mut self, event: AcpEvent, acp: Option<&AcpClient>) {
        match event {
            AcpEvent::Connected { agent_name, agent_version, .. } => {
                self.connected = true;
                self.agent_label = if agent_version.is_empty() {
                    agent_name
                } else {
                    format!("{agent_name} {agent_version}")
                };
                self.status_banner = None;
                if let Some(c) = acp {
                    c.list_sessions();
                    c.list_presets();
                }
            }
            AcpEvent::SessionsListed(list) => {
                self.sessions = list;
            }
            AcpEvent::SessionOpened {
                session_id,
                cwd,
                config_options,
                history_cursor,
                has_more_history,
                preset_name,
            } => {
                self.active_session_id = Some(session_id.clone());
                self.cwd = cwd;
                self.config_options = config_options;
                self.history_cursor = history_cursor;
                self.has_more_history = has_more_history;
                if let Some(pn) = preset_name {
                    self.active_preset = pn;
                }
                self.status_banner = None;
                if !self.items.is_empty() {
                    self.scroll_y = f32::MAX / 4.0;
                }
                if let Some(s) = self.sessions.iter().find(|s| s.session_id == session_id) {
                    self.active_session_title = if s.title.is_empty() {
                        session_id.clone()
                    } else {
                        s.title.clone()
                    };
                }
                if let Some(c) = acp
                    && let Some(prompt) = self.pending_prompt.take()
                {
                    let files = std::mem::take(&mut self.pending_prompt_files);
                    self.streaming = true;
                    c.send_prompt_with_files(&session_id, &prompt, &files);
                    c.list_sessions();
                }
            }
            AcpEvent::SessionHistoryLoaded { items, next_cursor, has_more, .. } => {
                self.history_cursor = next_cursor;
                self.has_more_history = has_more;
                let mut prepended = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        HistoryItem::User { text } => prepended.push(TimelineItem::User { text }),
                        HistoryItem::Thought { text } => {
                            prepended.push(TimelineItem::Thought { text, expanded: false })
                        }
                        HistoryItem::Assistant { text } => prepended.push(TimelineItem::Assistant { text }),
                        HistoryItem::ToolCall(tc) => prepended.push(TimelineItem::ToolCall(tc)),
                        HistoryItem::ToolUpdate { id, status, output } => {
                            if let Some(TimelineItem::ToolCall(tc)) = prepended
                                .iter_mut()
                                .rev()
                                .find(|it| matches!(it, TimelineItem::ToolCall(t) if t.id == id))
                            {
                                tc.status = status;
                                if !output.is_empty() {
                                    tc.output = output;
                                }
                            }
                        }
                        HistoryItem::TurnUsage(u) => {
                            prepended.push(TimelineItem::TurnUsage { usage: u });
                        }
                    }
                }
                prepended.extend(std::mem::take(&mut self.items));
                self.items = prepended;
            }
            AcpEvent::UserMessageChunk { text, .. } => {
                if let Some(TimelineItem::User { text: existing }) = self.items.last_mut() {
                    existing.push_str(&text);
                } else {
                    self.items.push(TimelineItem::User { text });
                }
                self.scroll_y = f32::MAX / 4.0;
            }
            AcpEvent::AgentThoughtChunk { text, .. } => {
                if let Some(TimelineItem::Thought { text: existing, .. }) = self.items.last_mut() {
                    existing.push_str(&text);
                } else {
                    self.items.push(TimelineItem::Thought { text, expanded: false });
                }
                self.scroll_y = f32::MAX / 4.0;
            }
            AcpEvent::AgentTextChunk { text, .. } => {
                if let Some(TimelineItem::Assistant { text: existing }) = self.items.last_mut() {
                    existing.push_str(&text);
                } else {
                    self.items.push(TimelineItem::Assistant { text });
                }
                self.scroll_y = f32::MAX / 4.0;
            }
            AcpEvent::ToolCallStarted { call, .. } => {
                self.items.push(TimelineItem::ToolCall(call));
                self.scroll_y = f32::MAX / 4.0;
            }
            AcpEvent::ToolCallUpdated { id, status, title, output, raw_input, .. } => {
                if let Some(TimelineItem::ToolCall(tc)) = self
                    .items
                    .iter_mut()
                    .rev()
                    .find(|it| matches!(it, TimelineItem::ToolCall(t) if t.id == id))
                {
                    tc.status = status;
                    if let Some(t) = title {
                        tc.title = t;
                    }
                    if let Some(o) = output {
                        tc.output = o;
                    }
                    if let Some(ri) = raw_input {
                        tc.raw_input = ri;
                    }
                }
            }
            AcpEvent::UsageUpdated { session, turn, .. } => {
                if session.context_used > 0 {
                    self.session_usage.context_used = session.context_used;
                }
                if session.context_window > 0 {
                    self.session_usage.context_window = session.context_window;
                }
                if session.compaction_line.is_some() {
                    self.session_usage.compaction_line = session.compaction_line;
                }
                if session.context_state.is_some() {
                    self.session_usage.context_state = session.context_state;
                }
                if session.cost.is_some() {
                    self.session_usage.cost = session.cost;
                }
                if session.total > 0 || session.input > 0 || session.output > 0 {
                    self.session_usage.total = session.total;
                    self.session_usage.input = session.input;
                    self.session_usage.output = session.output;
                    self.session_usage.cache_read = session.cache_read;
                    self.session_usage.cache_write = session.cache_write;
                    self.session_usage.compactions = session.compactions;
                    self.session_usage.cache_breaks = session.cache_breaks;
                } else if let Some(ref t) = turn {
                    self.session_usage.input += t.input;
                    self.session_usage.output += t.output;
                    self.session_usage.cache_read += t.cache_read;
                    self.session_usage.cache_write += t.cache_write;
                    self.session_usage.total = self.session_usage.input + self.session_usage.output;
                }
                if let Some(t) = turn {
                    self.items.push(TimelineItem::TurnUsage { usage: t });
                }
            }
            AcpEvent::PromptFinished { .. } => {
                self.streaming = false;
                if let Some(c) = acp {
                    c.list_sessions();
                }
            }
            AcpEvent::ConfigOptionsUpdated { options, .. } => {
                self.config_options = options;
            }
            AcpEvent::PresetsListed(p) => {
                self.presets = p;
            }
            AcpEvent::SessionPresetChanged { preset_name, .. } => {
                self.active_preset = preset_name;
            }
            AcpEvent::Error(e) | AcpEvent::Disconnected(e) => {
                self.streaming = false;
                self.status_banner = Some(e);
            }
            _ => {}
        }
    }

    pub fn handle_action(&mut self, action: HitAction, acp: Option<&AcpClient>) {
        if !matches!(action, HitAction::TogglePlusMenu) {
            self.plus_menu_open = false;
        }
        match action {
            HitAction::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            HitAction::ToggleTheme => self.toggle_theme(),
            HitAction::NewSession => {
                self.active_session_id = None;
                self.active_session_title.clear();
                self.items.clear();
                self.session_usage = SessionUsage::default();
                self.history_cursor = None;
                self.has_more_history = false;
                self.pending_prompt = None;
                self.pending_prompt_files.clear();
                self.attachments.clear();
                self.streaming = false;
                self.scroll_y = 0.0;
                self.composer_focused = true;
            }
            HitAction::OpenSession(id) => {
                let sess_cwd = self
                    .sessions
                    .iter()
                    .find(|s| s.session_id == id)
                    .map(|s| s.cwd.clone())
                    .filter(|c| !c.is_empty())
                    .unwrap_or_else(|| self.cwd.clone());
                self.active_session_id = Some(id.clone());
                if let Some(s) = self.sessions.iter().find(|s| s.session_id == id) {
                    self.active_session_title = if s.title.is_empty() {
                        id.clone()
                    } else {
                        s.title.clone()
                    };
                }
                self.items.clear();
                self.session_usage = SessionUsage::default();
                self.history_cursor = None;
                self.has_more_history = false;
                self.pending_prompt = None;
                self.streaming = false;
                self.scroll_y = 0.0;
                if let Some(c) = acp {
                    c.load_session(&id, &sess_cwd, 30);
                }
            }
            HitAction::DeleteSession(id) => {
                if let Some(c) = acp {
                    c.delete_session(&id);
                    c.list_sessions();
                }
                self.sessions.retain(|s| s.session_id != id);
                if self.active_session_id.as_deref() == Some(id.as_str()) {
                    self.active_session_id = None;
                    self.active_session_title.clear();
                    self.items.clear();
                }
            }
            HitAction::LoadOlderHistory => {
                if let (Some(c), Some(sid), Some(cur)) =
                    (acp, &self.active_session_id, &self.history_cursor)
                {
                    c.load_history(sid, cur, 20);
                }
            }
            HitAction::ToggleItem(idx) => {
                if let Some(item) = self.items.get_mut(idx) {
                    match item {
                        TimelineItem::Thought { expanded, .. } => *expanded = !*expanded,
                        TimelineItem::ToolCall(tc) => tc.expanded = !tc.expanded,
                        _ => {}
                    }
                }
            }
            HitAction::CopyCode(code) => {
                if let Ok(mut child) = Command::new("wl-copy")
                    .stdin(std::process::Stdio::piped())
                    .spawn()
                    && let Some(mut stdin) = child.stdin.take()
                {
                    use std::io::Write;
                    let _ = stdin.write_all(code.as_bytes());
                    self.toast = Some("已复制代码".to_owned());
                }
            }
            HitAction::FocusComposer => self.composer_focused = true,
            HitAction::TogglePlusMenu => {
                self.plus_menu_open = !self.plus_menu_open;
                self.composer_focused = true;
            }
            HitAction::PickAttachment => {
                self.pending_picker = Some(PickerRequest::Attachment);
            }
            HitAction::PickWorkdir => {
                self.pending_picker = Some(PickerRequest::Workdir(self.cwd.clone()));
            }
            HitAction::RemoveAttachment(idx) => {
                if idx < self.attachments.len() {
                    self.attachments.remove(idx);
                }
            }
            HitAction::SendOrCancel => self.submit_or_cancel(acp),
            HitAction::CompactNow => {
                if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                    c.send_prompt(sid, "/compact", &[]);
                    self.toast = Some("已发送 /compact".to_owned());
                }
            }
            HitAction::CycleModel => {
                if let Some(opt) = self.config_options.iter().find(|o| o.id == "model")
                    && !opt.options.is_empty()
                {
                    let cur = opt
                        .options
                        .iter()
                        .position(|c| c.value == opt.current_value)
                        .unwrap_or(0);
                    let next = &opt.options[(cur + 1) % opt.options.len()];
                    if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                        c.set_config_option(sid, "model", &next.value);
                    }
                }
            }
        }
    }

    pub fn submit_or_cancel(&mut self, acp: Option<&AcpClient>) {
        self.plus_menu_open = false;
        if self.streaming {
            if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                c.cancel_prompt(sid);
            }
            self.streaming = false;
            return;
        }
        let text = self.input.trim().to_owned();
        if text.is_empty() && self.attachments.is_empty() {
            return;
        }
        self.input.clear();
        self.cursor = 0;
        self.preedit.clear();
        self.toast = None;
        let files = std::mem::take(&mut self.attachments);
        let display_text = if files.is_empty() {
            text.clone()
        } else {
            let names: Vec<&str> = files
                .iter()
                .map(|p| std::path::Path::new(p).file_name().and_then(|s| s.to_str()).unwrap_or(p.as_str()))
                .collect();
            if text.is_empty() {
                format!("[附件: {}]", names.join(", "))
            } else {
                format!("{text}\n[附件: {}]", names.join(", "))
            }
        };
        self.items.push(TimelineItem::User { text: display_text });
        self.scroll_y = f32::MAX / 4.0;

        if let Some(c) = acp {
            if let Some(sid) = &self.active_session_id {
                self.streaming = true;
                c.send_prompt_with_files(sid, &text, &files);
            } else {
                self.pending_prompt = Some(text);
                self.pending_prompt_files = files;
                c.new_session(&self.cwd);
                self.status_banner = Some("正在创建会话…".to_owned());
            }
        }
    }

    pub fn add_attachments(&mut self, paths: Vec<String>) {
        let mut added = 0usize;
        for p in paths {
            let trimmed = p.trim();
            if !trimmed.is_empty() && !self.attachments.iter().any(|x| x == trimmed) {
                self.attachments.push(trimmed.to_owned());
                added += 1;
            }
        }
        if added > 0 {
            self.toast = Some(format!("已添加 {added} 个附件"));
            self.composer_focused = true;
        }
    }

    pub fn set_workdir(&mut self, dir: String) {
        let trimmed = dir.trim();
        if !trimmed.is_empty() {
            self.cwd = trimmed.to_owned();
            self.toast = Some(format!("工作目录: {}", shorten_home(&self.cwd)));
            self.composer_focused = true;
        }
    }

    fn composer_height(&self, base: f32) -> f32 {
        if self.attachments.is_empty() {
            base
        } else {
            base + 30.0
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitAction> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(x, y))
            .map(|h| h.action.clone())
    }

    pub fn scroll_at(&mut self, delta: f32) {
        if self.sidebar_open && self.sidebar_rect.contains(self.pointer_x, self.pointer_y) {
            self.sidebar_scroll_y = (self.sidebar_scroll_y + delta).clamp(0.0, self.max_sidebar_scroll_y);
        } else {
            self.scroll_y = (self.scroll_y + delta).clamp(0.0, self.max_scroll_y);
        }
    }

    fn is_hovered(&self, r: Rect) -> bool {
        r.contains(self.pointer_x, self.pointer_y)
    }

    pub fn render(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, width: f32, height: f32) {
        self.hits.clear();
        let p = self.palette;

        let sidebar_w = if self.sidebar_open && width >= 640.0 { 248.0 } else { 0.0 };
        if sidebar_w > 0.0 {
            let sr = Rect::new(0.0, 0.0, sidebar_w, height);
            self.sidebar_rect = sr;
            self.render_sidebar(canvas, fonts, sr, &p);
            canvas.fill_rect(Rect::new(sidebar_w, 0.0, 1.0, height), p.border);
        } else {
            self.sidebar_rect = Rect::default();
        }

        let main_x = if sidebar_w > 0.0 { sidebar_w + 1.0 } else { 0.0 };
        let main_w = (width - main_x).max(240.0);
        let main_rect = Rect::new(main_x, 0.0, main_w, height);
        let sidebar_hits = self.hits.len();
        let prev_scroll = self.scroll_y;
        self.render_main(canvas, fonts, main_rect, &p);
        if (self.scroll_y - prev_scroll).abs() > 0.5 {
            self.hits.truncate(sidebar_hits);
            canvas.fill_rect(main_rect, p.bg);
            self.render_main(canvas, fonts, main_rect, &p);
        }

        if self.plus_menu_open {
            self.render_plus_menu(canvas, fonts, &p);
        }

        if let Some(toast) = self.toast.clone() {
            let tw = canvas.measure(fonts, &toast, 12.0, FontFace::Sans) + 24.0;
            let tr = Rect::new(main_x + (main_w - tw) * 0.5, height - 116.0, tw, 28.0);
            canvas.fill_rounded(tr, 8.0, p.surface_hover);
            canvas.stroke_rounded(tr, 8.0, 1.0, p.border);
            canvas.text(fonts, tr.x + 12.0, text_y_centered(tr, 12.0), &toast, 12.0, p.text, FontFace::Sans);
        }
    }

    fn render_sidebar(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, area: Rect, p: &Palette) {
        canvas.fill_rect(area, p.sidebar_bg);

        // Header
        let hdr = Rect::new(area.x, area.y, area.w, 46.0);
        let dot_col = if self.connected { p.success } else { p.warning };
        canvas.circle(hdr.x + 18.0, hdr.y + 23.0, 3.5, dot_col);
        canvas.text(fonts, hdr.x + 30.0, text_y_centered(hdr, 14.5), "御剑", 14.5, p.text, FontFace::Sans);

        let new_btn = Rect::new(hdr.right() - 88.0, hdr.y + 10.0, 52.0, 26.0);
        canvas.fill_rounded(new_btn, 6.0, if self.is_hovered(new_btn) { p.surface_hover } else { p.surface });
        canvas.stroke_rounded(new_btn, 6.0, 1.0, p.border);
        let nw = canvas.measure(fonts, "+ 新建", 12.0, FontFace::Sans);
        canvas.text(fonts, new_btn.x + (new_btn.w - nw) * 0.5, text_y_centered(new_btn, 12.0), "+ 新建", 12.0, p.text, FontFace::Sans);
        self.hits.push(HitRegion { rect: new_btn, action: HitAction::NewSession });

        let col_btn = Rect::new(hdr.right() - 32.0, hdr.y + 10.0, 24.0, 26.0);
        if self.is_hovered(col_btn) {
            canvas.fill_rounded(col_btn, 6.0, p.surface_hover);
        }
        canvas.text(fonts, col_btn.x + 7.0, text_y_centered(col_btn, 14.0), "«", 14.0, p.text_dim, FontFace::Sans);
        self.hits.push(HitRegion { rect: col_btn, action: HitAction::ToggleSidebar });

        canvas.fill_rect(Rect::new(area.x + 12.0, hdr.bottom(), area.w - 24.0, 1.0), p.border);

        // Scrollable session list (TUI style: ❱ active, ● running)
        let list_top = hdr.bottom() + 8.0;
        let list_bot = area.bottom() - 44.0;
        let clip = Rect::new(area.x, list_top, area.w, (list_bot - list_top).max(0.0));
        let row_h = 44.0;
        let content_h = self.sessions.len() as f32 * (row_h + 2.0);
        self.max_sidebar_scroll_y = (content_h - clip.h).max(0.0);
        self.sidebar_scroll_y = self.sidebar_scroll_y.clamp(0.0, self.max_sidebar_scroll_y);

        canvas.push_clip(clip);
        let mut y = list_top - self.sidebar_scroll_y;
        for sess in self.sessions.clone() {
            let row = Rect::new(area.x + 8.0, y, area.w - 16.0, row_h);
            if row.bottom() < list_top {
                y += row_h + 2.0;
                continue;
            }
            if row.y > list_bot {
                break;
            }
            let is_active = self.active_session_id.as_deref() == Some(sess.session_id.as_str());
            let hovered = self.is_hovered(row);
            if is_active {
                canvas.fill_rounded(row, 8.0, p.surface_active);
            } else if hovered {
                canvas.fill_rounded(row, 8.0, p.surface_hover);
            }

            let mark = if sess.running {
                ("●", p.success)
            } else if is_active {
                ("❱", p.accent)
            } else {
                ("", p.text_faint)
            };
            if !mark.0.is_empty() {
                canvas.text(fonts, row.x + 8.0, row.y + 7.0, mark.0, 12.5, mark.1, FontFace::Sans);
            }

            let tx = row.x + 22.0;
            let title = if sess.title.is_empty() { sess.session_id.as_str() } else { sess.title.as_str() };
            canvas.text_ellipsis(fonts, tx, row.y + 6.0, row.right() - tx - 26.0, title, 13.0, if is_active { p.text } else { p.text_dim }, FontFace::Sans);
            let time_s = fmt_short_time(&sess.updated_at);
            canvas.text_ellipsis(fonts, tx, row.y + 24.0, row.right() - tx - 26.0, &time_s, 11.0, p.text_faint, FontFace::Mono);

            if hovered {
                let del = Rect::new(row.right() - 24.0, row.y + 11.0, 20.0, 20.0);
                canvas.fill_rounded(del, 5.0, p.surface);
                canvas.text(fonts, del.x + 6.0, text_y_centered(del, 12.5), "×", 12.5, p.text_dim, FontFace::Sans);
                self.hits.push(HitRegion {
                    rect: del.intersect(clip),
                    action: HitAction::DeleteSession(sess.session_id.clone()),
                });
            }
            self.hits.push(HitRegion {
                rect: row.intersect(clip),
                action: HitAction::OpenSession(sess.session_id),
            });
            y += row_h + 2.0;
        }
        canvas.pop_clip();

        // Footer
        let fy = area.bottom() - 38.0;
        canvas.fill_rect(Rect::new(area.x + 12.0, fy - 4.0, area.w - 24.0, 1.0), p.border);
        let t_btn = Rect::new(area.x + 10.0, fy + 2.0, 72.0, 28.0);
        canvas.fill_rounded(t_btn, 6.0, if self.is_hovered(t_btn) { p.surface_hover } else { p.surface });
        let t_lbl = if p.is_dark { "深色" } else { "浅色" };
        let tw = canvas.measure(fonts, t_lbl, 11.5, FontFace::Sans);
        canvas.text(fonts, t_btn.x + (t_btn.w - tw) * 0.5, text_y_centered(t_btn, 11.5), t_lbl, 11.5, p.text_dim, FontFace::Sans);
        self.hits.push(HitRegion { rect: t_btn, action: HitAction::ToggleTheme });

        let cnt = format!("{} 会话", self.sessions.len());
        let cw = canvas.measure(fonts, &cnt, 11.0, FontFace::Mono);
        canvas.text(fonts, area.right() - cw - 12.0, text_y_centered(t_btn, 11.0), &cnt, 11.0, p.text_faint, FontFace::Mono);
    }

    fn render_main(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, area: Rect, p: &Palette) {
        if !self.sidebar_open {
            let ob = Rect::new(area.x + 12.0, area.y + 10.0, 28.0, 28.0);
            canvas.fill_rounded(ob, 6.0, if self.is_hovered(ob) { p.surface_hover } else { p.surface });
            canvas.stroke_rounded(ob, 6.0, 1.0, p.border);
            canvas.text(fonts, ob.x + 7.5, text_y_centered(ob, 13.5), "☰", 13.5, p.text, FontFace::Sans);
            self.hits.push(HitRegion { rect: ob, action: HitAction::ToggleSidebar });
        }

        if self.active_session_id.is_none() && self.items.is_empty() {
            self.render_home(canvas, fonts, area, p);
        } else {
            self.render_chat(canvas, fonts, area, p);
        }
    }

    /// TUI-inspired clean home: just a centered input box + subtle model/cwd status line below.
    fn render_home(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, area: Rect, p: &Palette) {
        let col_w = (area.w - 64.0).clamp(320.0, 680.0);
        let col_x = area.x + (area.w - col_w) * 0.5;
        let comp_h = self.composer_height(96.0);
        let comp_y = area.y + ((area.h - comp_h - 36.0) * 0.45).max(40.0);

        let comp = Rect::new(col_x, comp_y, col_w, comp_h);
        self.render_composer(canvas, fonts, comp, p);

        // Status line directly beneath input (matching yujian TUI)
        let status_y = comp.bottom() + 10.0;
        let model_lbl = self.current_model_label();
        let cwd_short = shorten_home(&self.cwd);
        canvas.text(fonts, col_x + 8.0, status_y, &model_lbl, 12.0, p.text_dim, FontFace::Mono);
        let cw = canvas.measure(fonts, &cwd_short, 12.0, FontFace::Mono);
        canvas.text(fonts, col_x + col_w - cw - 8.0, status_y, &cwd_short, 12.0, p.text_faint, FontFace::Mono);

        if let Some(banner) = &self.status_banner {
            canvas.text_ellipsis(fonts, col_x + 8.0, status_y + 22.0, col_w - 16.0, banner, 12.0, p.warning, FontFace::Sans);
        }
    }

    /// TUI-inspired conversation view: timeline + bottom composer + bottom status line.
    fn render_chat(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, area: Rect, p: &Palette) {
        let status_h = 26.0;
        let comp_h = self.composer_height(88.0);
        let pad_bot = 8.0;
        let col_w = (area.w - 56.0).clamp(320.0, 780.0);
        let col_x = area.x + (area.w - col_w) * 0.5;

        let tl = Rect::new(area.x, area.y + 8.0, area.w, (area.h - comp_h - status_h - pad_bot - 16.0).max(80.0));
        self.timeline_rect = tl;

        canvas.push_clip(tl);
        let mut cy = tl.y + 12.0 - self.scroll_y;
        let start_y = cy;

        if self.has_more_history {
            let btn = Rect::new(col_x + (col_w - 132.0) * 0.5, cy, 132.0, 26.0);
            if btn.bottom() >= tl.y && btn.y <= tl.bottom() {
                canvas.fill_rounded(btn, 6.0, if self.is_hovered(btn) { p.surface_hover } else { p.surface });
                canvas.stroke_rounded(btn, 6.0, 1.0, p.border);
                let lw = canvas.measure(fonts, "加载更早对话", 12.0, FontFace::Sans);
                canvas.text(fonts, btn.x + (btn.w - lw) * 0.5, text_y_centered(btn, 12.0), "加载更早对话", 12.0, p.text_dim, FontFace::Sans);
                self.hits.push(HitRegion { rect: btn.intersect(tl), action: HitAction::LoadOlderHistory });
            }
            cy += 38.0;
        }

        let items = self.items.clone();
        let ptr = (self.pointer_x, self.pointer_y);
        for (idx, item) in items.iter().enumerate() {
            match item {
                TimelineItem::User { text } => {
                    // TUI style: left vertical bar ┃ + clean text
                    let lines = canvas.wrap(fonts, text, col_w - 18.0, 14.0, FontFace::Sans);
                    let h = (lines.len() as f32 * 22.0).max(22.0);
                    let rect = Rect::new(col_x, cy, col_w, h);
                    if rect.bottom() >= tl.y && rect.y <= tl.bottom() {
                        canvas.fill_rounded(Rect::new(col_x, cy + 2.0, 3.0, (h - 4.0).max(14.0)), 1.5, p.user_bar);
                        let mut ly = cy;
                        for ln in &lines {
                            canvas.text(fonts, col_x + 14.0, ly, ln, 14.0, p.text, FontFace::Sans);
                            ly += 22.0;
                        }
                    }
                    cy += h + 14.0;
                }
                TimelineItem::Thought { text, expanded } => {
                    let hdr_h = 26.0;
                    let body_lines = if *expanded {
                        canvas.wrap(fonts, text, col_w - 22.0, 12.5, FontFace::Sans)
                    } else {
                        Vec::new()
                    };
                    let total_h = if *expanded { hdr_h + body_lines.len() as f32 * 19.0 + 8.0 } else { hdr_h };
                    let rect = Rect::new(col_x, cy, col_w, total_h);
                    if rect.bottom() >= tl.y && rect.y <= tl.bottom() {
                        if *expanded {
                            canvas.fill_rounded(rect, 6.0, p.surface);
                        }
                        let caret = if *expanded { "▾" } else { "▸" };
                        let title = format!("{caret} 已思考 · {} 字", text.chars().count());
                        let hdr = Rect::new(col_x, cy, col_w, hdr_h);
                        canvas.text(fonts, col_x + 8.0, text_y_centered(hdr, 12.0), &title, 12.0, p.text_faint, FontFace::Sans);
                        if *expanded {
                            let mut ly = cy + hdr_h + 2.0;
                            for ln in &body_lines {
                                canvas.text(fonts, col_x + 14.0, ly, ln, 12.5, p.text_dim, FontFace::Sans);
                                ly += 19.0;
                            }
                        }
                        self.hits.push(HitRegion { rect: rect.intersect(tl), action: HitAction::ToggleItem(idx) });
                    }
                    cy += total_h + 6.0;
                }
                TimelineItem::ToolCall(tc) => {
                    let hdr_h = 26.0;
                    let detail = if tc.expanded {
                        let mut d = String::new();
                        if !tc.raw_input.is_empty() {
                            d.push_str(&tc.raw_input);
                        }
                        if !tc.output.is_empty() {
                            if !d.is_empty() {
                                d.push('\n');
                            }
                            d.push_str(&tc.output);
                        }
                        if d.is_empty() {
                            Vec::new()
                        } else {
                            canvas.wrap(fonts, &d, col_w - 24.0, 12.0, FontFace::Mono)
                        }
                    } else {
                        Vec::new()
                    };
                    let vis_lines = detail.len().min(36);
                    let total_h = if tc.expanded && vis_lines > 0 {
                        hdr_h + vis_lines as f32 * 18.0 + 10.0
                    } else {
                        hdr_h
                    };
                    let rect = Rect::new(col_x, cy, col_w, total_h);
                    if rect.bottom() >= tl.y && rect.y <= tl.bottom() {
                        if tc.expanded {
                            canvas.fill_rounded(rect, 6.0, p.code_bg);
                            canvas.stroke_rounded(rect, 6.0, 1.0, p.border);
                        }
                        let st_col = match tc.status {
                            ToolStatus::Completed => p.success,
                            ToolStatus::Failed => p.danger,
                            ToolStatus::InProgress => p.warning,
                        };
                        let caret = if tc.expanded { "▾" } else { "▸" };
                        let prefix = if tc.kind == "execute" { "$" } else { "◇" };
                        let hdr = Rect::new(col_x, cy, col_w, hdr_h);
                        let lbl = format!("{caret} {prefix} {}", tc.title);
                        canvas.circle(col_x + 8.0, cy + hdr_h * 0.5, 2.8, st_col);
                        canvas.text_ellipsis(fonts, col_x + 18.0, text_y_centered(hdr, 12.5), col_w - 24.0, &lbl, 12.5, p.text_dim, FontFace::Mono);
                        if tc.expanded && vis_lines > 0 {
                            let mut ly = cy + hdr_h + 4.0;
                            for ln in &detail[..vis_lines] {
                                canvas.text_ellipsis(fonts, col_x + 14.0, ly, col_w - 24.0, ln, 12.0, p.text_dim, FontFace::Mono);
                                ly += 18.0;
                            }
                        }
                        self.hits.push(HitRegion { rect: rect.intersect(tl), action: HitAction::ToggleItem(idx) });
                    }
                    cy += total_h + 6.0;
                }
                TimelineItem::Assistant { text } => {
                    let (h, copies) = markdown::render_markdown(canvas, fonts, col_x, cy, col_w, text, p, tl, ptr);
                    for c in copies {
                        self.hits.push(HitRegion { rect: c.rect, action: HitAction::CopyCode(c.code) });
                    }
                    cy += h + 10.0;
                }
                TimelineItem::TurnUsage { usage } => {
                    // TUI end-of-turn line: ▣ 19:11 · model · 6.2s · 3.7k(C85%) · 171 tok/s
                    let summary = if !usage.parts.is_empty() {
                        format!("▣ {}", usage.parts.join(" · "))
                    } else {
                        let m = usage.model.rsplit('/').next().unwrap_or(&usage.model);
                        format!("▣ {m} · {:.1}s · ↑{} ↓{}", usage.seconds, fmt_tok(usage.input), fmt_tok(usage.output))
                    };
                    if cy + 20.0 >= tl.y && cy <= tl.bottom() {
                        canvas.text_ellipsis(fonts, col_x, cy, col_w, &summary, 11.5, p.text_faint, FontFace::Mono);
                    }
                    cy += 24.0;
                }
            }
        }

        if self.streaming {
            if cy + 20.0 >= tl.y && cy <= tl.bottom() {
                canvas.text(fonts, col_x, cy, "● 正在回复…", 12.0, p.accent, FontFace::Sans);
            }
            cy += 24.0;
        }

        let total_h = (cy - start_y) + 20.0;
        self.max_scroll_y = (total_h - tl.h).max(0.0);
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll_y);
        canvas.pop_clip();

        // Bottom composer
        let comp_y = area.bottom() - status_h - comp_h - pad_bot;
        let comp = Rect::new(col_x, comp_y, col_w, comp_h);
        self.render_composer(canvas, fonts, comp, p);

        // Bottom TUI status line
        let st = Rect::new(col_x, comp.bottom() + 4.0, col_w, status_h);
        self.render_status_line(canvas, fonts, st, p);
    }

    fn render_composer(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, rect: Rect, p: &Palette) {
        self.composer_rect = rect;
        canvas.fill_rounded(rect, 10.0, p.surface);
        let bcol = if self.composer_focused { p.border_focus } else { p.border };
        canvas.stroke_rounded(rect, 10.0, 1.0, bcol);
        self.hits.push(HitRegion { rect, action: HitAction::FocusComposer });

        // TUI prompt chevron ❯
        canvas.text(fonts, rect.x + 14.0, rect.y + 13.0, "❯", 14.0, p.accent, FontFace::Mono);

        // Bottom-left "+" menu button
        let plus_btn = Rect::new(rect.x + 12.0, rect.bottom() - 34.0, 26.0, 26.0);
        self.plus_btn_rect = plus_btn;
        let plus_active = self.plus_menu_open || self.is_hovered(plus_btn);
        canvas.fill_rounded(plus_btn, 6.0, if plus_active { p.surface_hover } else { p.bg });
        canvas.stroke_rounded(plus_btn, 6.0, 1.0, if self.plus_menu_open { p.accent } else { p.border });
        let pw = canvas.measure(fonts, "+", 15.0, FontFace::Mono);
        canvas.text(
            fonts,
            plus_btn.x + (plus_btn.w - pw) * 0.5,
            text_y_centered(plus_btn, 15.0),
            "+",
            15.0,
            if self.plus_menu_open { p.accent } else { p.text },
            FontFace::Mono,
        );
        self.hits.push(HitRegion { rect: plus_btn, action: HitAction::TogglePlusMenu });

        // Send / Stop button (bottom-right)
        let btn = Rect::new(rect.right() - 72.0, rect.bottom() - 34.0, 60.0, 26.0);
        let (btn_bg, btn_fg, btn_lbl) = if self.streaming {
            (p.danger, p.bg, "停止")
        } else if self.input.trim().is_empty() && self.attachments.is_empty() {
            (p.surface_hover, p.text_faint, "发送")
        } else {
            (p.accent, p.bg, "发送")
        };
        canvas.fill_rounded(btn, 6.0, btn_bg);
        let bw = canvas.measure(fonts, btn_lbl, 12.0, FontFace::Sans);
        canvas.text(fonts, btn.x + (btn.w - bw) * 0.5, text_y_centered(btn, 12.0), btn_lbl, 12.0, btn_fg, FontFace::Sans);
        self.hits.push(HitRegion { rect: btn, action: HitAction::SendOrCancel });

        // Optional attachment chips row above bottom bar
        if !self.attachments.is_empty() {
            let mut cx = rect.x + 12.0;
            let cy = rect.bottom() - 62.0;
            let max_x = rect.right() - 12.0;
            let files = self.attachments.clone();
            for (idx, path) in files.iter().enumerate() {
                let name = std::path::Path::new(path)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or(path.as_str());
                let lbl = format!("◇ {name}");
                let lw = canvas.measure(fonts, &lbl, 11.5, FontFace::Sans).min(150.0);
                let chip_w = lw + 28.0;
                if cx + chip_w > max_x {
                    let more = format!("+{}", files.len() - idx);
                    canvas.text(fonts, cx + 2.0, cy + 4.0, &more, 11.5, p.text_dim, FontFace::Mono);
                    break;
                }
                let chip = Rect::new(cx, cy, chip_w, 22.0);
                canvas.fill_rounded(chip, 5.0, p.bg);
                canvas.stroke_rounded(chip, 5.0, 1.0, p.border);
                canvas.text_ellipsis(fonts, chip.x + 7.0, text_y_centered(chip, 11.5), lw, &lbl, 11.5, p.text_dim, FontFace::Sans);
                let rm = Rect::new(chip.right() - 18.0, chip.y + 1.0, 16.0, 20.0);
                let rm_col = if self.is_hovered(rm) { p.danger } else { p.text_faint };
                canvas.text(fonts, rm.x + 4.0, text_y_centered(rm, 12.0), "×", 12.0, rm_col, FontFace::Sans);
                self.hits.push(HitRegion { rect: rm, action: HitAction::RemoveAttachment(idx) });
                cx += chip_w + 6.0;
            }
        }

        let text_x = rect.x + 32.0;
        let text_w = (rect.w - 48.0).max(80.0);
        if self.input.is_empty() && self.preedit.is_empty() {
            canvas.text(fonts, text_x, rect.y + 13.0, "发消息，Enter 发送，Shift+Enter 换行…", 13.5, p.text_faint, FontFace::Sans);
            if self.composer_focused {
                canvas.fill_rounded(Rect::new(text_x, rect.y + 13.0, 1.8, 17.0), 0.9, p.accent);
            }
        } else {
            let before = &self.input[..self.cursor];
            let after = &self.input[self.cursor..];
            let display = format!("{before}{}{after}", self.preedit);
            let lines = canvas.wrap(fonts, &display, text_w, 14.0, FontFace::Sans);
            let start = lines.len().saturating_sub(2);
            let mut ty = rect.y + 12.0;
            for (li, line) in lines[start..].iter().enumerate() {
                canvas.text(fonts, text_x, ty, line, 14.0, p.text, FontFace::Sans);
                if self.composer_focused && start + li == lines.len() - 1 {
                    let pw = canvas.measure(fonts, line, 14.0, FontFace::Sans);
                    canvas.fill_rounded(Rect::new(text_x + pw + 1.0, ty + 1.0, 1.8, 17.0), 0.9, p.accent);
                }
                ty += 20.0;
            }
        }
    }

    fn render_plus_menu(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, p: &Palette) {
        let menu_w = 160.0;
        let row_h = 32.0;
        let pad = 4.0;
        let menu_h = row_h * 2.0 + pad * 2.0;
        let menu_x = self.plus_btn_rect.x;
        let menu_y = (self.plus_btn_rect.y - menu_h - 6.0).max(8.0);
        let menu = Rect::new(menu_x, menu_y, menu_w, menu_h);

        canvas.fill_rounded(menu, 8.0, p.surface);
        canvas.stroke_rounded(menu, 8.0, 1.0, p.border_focus);

        let items = [
            ("◇", "附件", HitAction::PickAttachment),
            ("›", "工作目录", HitAction::PickWorkdir),
        ];
        for (i, (icon, label, action)) in items.into_iter().enumerate() {
            let row = Rect::new(menu.x + pad, menu.y + pad + i as f32 * row_h, menu.w - pad * 2.0, row_h);
            if self.is_hovered(row) {
                canvas.fill_rounded(row, 6.0, p.surface_hover);
            }
            canvas.text(fonts, row.x + 12.0, text_y_centered(row, 13.0), icon, 13.0, p.accent, FontFace::Mono);
            canvas.text(fonts, row.x + 32.0, text_y_centered(row, 13.0), label, 13.0, p.text, FontFace::Sans);
            self.hits.push(HitRegion { rect: row, action });
        }
    }

    fn render_status_line(&mut self, canvas: &mut Canvas<'_>, fonts: &mut FontCache, area: Rect, p: &Palette) {
        let model_lbl = self.current_model_label();
        let left = if self.active_preset.is_empty() {
            model_lbl
        } else {
            format!("{model_lbl}  ·  {}", self.active_preset)
        };
        let lw = canvas.measure(fonts, &left, 11.5, FontFace::Mono);
        let m_rect = Rect::new(area.x + 4.0, area.y, lw.min(area.w * 0.5), area.h);
        canvas.text_ellipsis(fonts, m_rect.x, text_y_centered(area, 11.5), m_rect.w, &left, 11.5, p.text_dim, FontFace::Mono);
        self.hits.push(HitRegion { rect: m_rect, action: HitAction::CycleModel });

        let u = &self.session_usage;
        let mut right_parts = Vec::new();
        if u.context_window > 0 {
            let pct = (u.context_used as f32 / u.context_window as f32 * 100.0).clamp(0.0, 100.0);
            right_parts.push(format!("{}/{} ({pct:.1}%)", fmt_tok(u.context_used), fmt_tok(u.context_window)));
        }
        if u.total > 0 {
            let cache_pct = (u.cache_read * 100).checked_div(u.input).unwrap_or(0);
            right_parts.push(format!("Σ{}(C{cache_pct}%)", fmt_tok(u.total)));
        }
        if let Some(cost) = &u.cost {
            right_parts.push(cost.clone());
        }
        let right = if right_parts.is_empty() {
            shorten_home(&self.cwd)
        } else {
            right_parts.join("  ")
        };
        let rw = canvas.measure(fonts, &right, 11.5, FontFace::Mono);
        let col = if matches!(u.context_state.as_deref(), Some("over") | Some("failed")) {
            p.danger
        } else {
            p.text_faint
        };
        let r_rect = Rect::new(area.right() - rw - 4.0, area.y, rw + 4.0, area.h);
        canvas.text(fonts, r_rect.x, text_y_centered(area, 11.5), &right, 11.5, col, FontFace::Mono);
        if matches!(u.context_state.as_deref(), Some("over") | Some("failed")) {
            self.hits.push(HitRegion { rect: r_rect, action: HitAction::CompactNow });
        }
    }

    fn current_model_label(&self) -> String {
        if let Some(opt) = self.config_options.iter().find(|o| o.id == "model") {
            if let Some(ch) = opt.options.iter().find(|c| c.value == opt.current_value) {
                return ch.name.clone();
            }
            return opt.current_value.clone();
        }
        self.agent_label.clone()
    }
}

fn fmt_tok(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.1}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

fn fmt_short_time(iso: &str) -> String {
    if iso.len() >= 16 && iso.as_bytes().get(4) == Some(&b'-') && iso.as_bytes().get(10) == Some(&b'T') {
        return format!("{} {}", &iso[5..10], &iso[11..16]);
    }
    iso.to_owned()
}

fn shorten_home(path: &str) -> String {
    if let Ok(home) = env::var("HOME")
        && let Some(rest) = path.strip_prefix(&home)
    {
        return if rest.is_empty() { "~".to_owned() } else { format!("~{rest}") };
    }
    path.to_owned()
}
