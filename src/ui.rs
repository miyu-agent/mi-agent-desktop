use std::process::Command;

use crate::acp::AcpClient;
use crate::acp::protocol::{
    AcpEvent, ConfigOption, HistoryItem, JobItem, LoopState, PresetItem, SessionSummary,
    SessionUsage, ToolCallState, ToolStatus, TurnUsage,
};
use crate::font::{FontCache, FontFace};
use crate::markdown;
use crate::render::{Rect, Scene};
use crate::theme::{Palette, ThemeMode, oklab_mix};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerTab {
    Context,
    Subagents,
    Jobs,
}

#[derive(Clone, Debug)]
pub enum TimelineItem {
    User { text: String },
    Thought { text: String, expanded: bool },
    Assistant { text: String },
    ToolCall(ToolCallState),
    TurnUsage { usage: TurnUsage, expanded: bool },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitAction {
    ToggleSidebar,
    ToggleDrawer,
    ToggleTheme,
    NewSession,
    OpenSession(String),
    DeleteSession(String),
    LoadOlderHistory,
    SelectDrawerTab(DrawerTab),
    ToggleItem(usize),
    CopyCode(String),
    FocusComposer,
    SendOrCancel,
    CompactNow,
    CycleModel,
    CyclePreset,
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
    pub drawer_open: bool,
    pub drawer_tab: DrawerTab,
    pub connected: bool,
    pub agent_label: String,
    pub status_banner: Option<String>,
    pub cwd: String,
    pub backend_label: String,

    pub sessions: Vec<SessionSummary>,
    pub active_session_id: Option<String>,
    pub active_session_title: String,
    pub history_cursor: Option<String>,
    pub has_more_history: bool,
    pub items: Vec<TimelineItem>,
    pub turn_usages: Vec<TurnUsage>,
    pub config_options: Vec<ConfigOption>,
    pub presets: Vec<PresetItem>,
    pub active_preset: String,
    pub session_usage: SessionUsage,
    pub jobs: Vec<JobItem>,
    pub loop_state: Option<LoopState>,
    pub streaming: bool,

    pub input: String,
    pub cursor: usize, // byte index (always char boundary)
    pub preedit: String,
    pub composer_focused: bool,
    pub scroll_y: f32,
    pub max_scroll_y: f32,
    pub drawer_scroll_y: f32,
    pub pointer_x: f32,
    pub pointer_y: f32,
    pub hits: Vec<HitRegion>,
    pub timeline_rect: Rect,
    pub composer_rect: Rect,
    pub drawer_rect: Rect,
    pub toast: Option<String>,
}

impl UiState {
    pub fn new(cwd: String) -> Self {
        let palette = Palette::load_with_fallback(None);
        Self {
            palette,
            theme_override: None,
            sidebar_open: true,
            drawer_open: true,
            drawer_tab: DrawerTab::Context,
            connected: false,
            agent_label: "连接中…".to_owned(),
            status_banner: None,
            cwd,
            backend_label: "Vulkan".to_owned(),
            sessions: Vec::new(),
            active_session_id: None,
            active_session_title: "御剑 LiteMiyu".to_owned(),
            history_cursor: None,
            has_more_history: false,
            items: Vec::new(),
            turn_usages: Vec::new(),
            config_options: Vec::new(),
            presets: Vec::new(),
            active_preset: "default".to_owned(),
            session_usage: SessionUsage::default(),
            jobs: Vec::new(),
            loop_state: None,
            streaming: false,
            input: String::new(),
            cursor: 0,
            preedit: String::new(),
            composer_focused: true,
            scroll_y: 0.0,
            max_scroll_y: 0.0,
            drawer_scroll_y: 0.0,
            pointer_x: -1.0,
            pointer_y: -1.0,
            hits: Vec::with_capacity(96),
            timeline_rect: Rect::default(),
            composer_rect: Rect::default(),
            drawer_rect: Rect::default(),
            toast: None,
        }
    }

    pub fn load_demo_scene(&mut self, scene: &str) {
        self.connected = true;
        self.agent_label = "litemiyu yujian".to_owned();
        self.active_preset = "coding".to_owned();
        self.sessions = vec![
            SessionSummary {
                session_id: "demo-1".to_owned(),
                cwd: self.cwd.clone(),
                title: "CPU+GPU 架构重构与流月设计规范".to_owned(),
                updated_at: "刚刚".to_owned(),
                running: true,
                subagents: 1,
            },
            SessionSummary {
                session_id: "demo-2".to_owned(),
                cwd: self.cwd.clone(),
                title: "上下文压缩与清单保留策略核查".to_owned(),
                updated_at: "12 分钟前".to_owned(),
                running: false,
                subagents: 0,
            },
            SessionSummary {
                session_id: "demo-3".to_owned(),
                cwd: self.cwd.clone(),
                title: "Wayland 分数缩放与 IME 跟随".to_owned(),
                updated_at: "昨天".to_owned(),
                running: false,
                subagents: 0,
            },
        ];
        self.session_usage = SessionUsage {
            parts: vec!["Σ64.2k(C88%)".to_owned()],
            context_used: 48_620,
            context_window: 200_000,
            compaction_line: Some(80),
            context_state: None,
            total: 64_210,
            input: 52_400,
            output: 11_810,
            cache_read: 46_112,
            cache_write: 3_200,
            compactions: 1,
            cache_breaks: 0,
            cost: Some("$0.086".to_owned()),
        };
        self.turn_usages = vec![
            TurnUsage {
                parts: vec!["18:42".to_owned(), "claude-sonnet-4".to_owned(), "2.1s".to_owned(), "86/s".to_owned()],
                started_at: "18:42:11".to_owned(),
                model: "claude-sonnet-4".to_owned(),
                seconds: 2.1,
                input: 18_400,
                output: 1_240,
                cache_read: 16_200,
                cache_write: 800,
                tokens_per_second: 86,
                error: None,
            },
            TurnUsage {
                parts: vec!["18:44".to_owned(), "claude-sonnet-4".to_owned(), "3.4s".to_owned(), "92/s".to_owned()],
                started_at: "18:44:03".to_owned(),
                model: "claude-sonnet-4".to_owned(),
                seconds: 3.4,
                input: 34_000,
                output: 2_610,
                cache_read: 29_912,
                cache_write: 2_400,
                tokens_per_second: 92,
                error: None,
            },
        ];
        self.jobs = vec![
            JobItem {
                id: "sub-1".to_owned(),
                kind: "subagent".to_owned(),
                title: "shader-verifier".to_owned(),
                status: "running".to_owned(),
                running: true,
                activity: "验证 R8 字形图集与 SDF 圆角".to_owned(),
            },
            JobItem {
                id: "job-2".to_owned(),
                kind: "shell".to_owned(),
                title: "cargo build --release".to_owned(),
                status: "completed".to_owned(),
                running: false,
                activity: "exit 0 (12.4s)".to_owned(),
            },
        ];

        match scene {
            "home" => {
                self.drawer_open = false;
                self.active_session_id = None;
                self.items.clear();
            }
            "light" => {
                self.theme_override = Some(ThemeMode::Light);
                self.palette = Palette::load_with_fallback(self.theme_override);
                self.drawer_open = true;
                self.populate_demo_chat();
            }
            _ => {
                self.drawer_open = true;
                self.populate_demo_chat();
            }
        }
    }

    fn populate_demo_chat(&mut self) {
        self.active_session_id = Some("demo-1".to_owned());
        self.active_session_title = "CPU+GPU 架构重构与流月设计规范".to_owned();
        self.has_more_history = true;
        self.items = vec![
            TimelineItem::User {
                text: "用纯 Rust + Vulkan CPU+GPU 架构做一版，配色联动流月，右侧带 opencode 风格的上下文详情。".to_owned(),
            },
            TimelineItem::Thought {
                text: "使用 ash 直连 Vulkan + 预编译 SPIR-V 统一 instanced quad 着色器（SDF 圆角、阴影、菱形光、新月、R8 字形图集），CPU 侧用 Adwaita Sans + Noto Sans CJK 只读 mmap 懒光栅化。".to_owned(),
                expanded: false,
            },
            TimelineItem::ToolCall(ToolCallState {
                id: "tc-1".to_owned(),
                name: "glslc".to_owned(),
                title: "编译 ui.vert / ui.frag -> SPIR-V".to_owned(),
                kind: "execute".to_owned(),
                status: ToolStatus::Completed,
                raw_input: "glslc -O shaders/ui.vert -o shaders/ui.vert.spv".to_owned(),
                output: "ui.vert.spv 2.3 KiB, ui.frag.spv 4.5 KiB".to_owned(),
                expanded: false,
            }),
            TimelineItem::Assistant {
                text: "## CPU+GPU 架构已就绪\n\n- **零硬边框**：五级 `Oklab` 混色表面层级，直接联动 `liuyue` 壁纸取色\n- **月 / 水 / 流**：新月徽标、菱形选中指示、柔和阴影\n- **流式 Markdown**：支持标题、列表、引用、表格和带语法着色的代码块\n\n| 层级 | 职责 | 耗时特征 |\n| :--- | :--- | :--- |\n| CPU | 布局 / `ab_glyph` 字形缓存 | 仅在脏帧触发 |\n| GPU | SDF 圆角 / R8 图集合成 | 单次 Instanced Draw |\n\n```rust\n// 零轮询主循环，空闲 CPU 0.0%\npoll(&mut [wl_fd, wake_fd], None)?;\n```".to_owned(),
            },
            TimelineItem::TurnUsage {
                usage: self.turn_usages[1].clone(),
                expanded: false,
            },
        ];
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

    pub fn apply_event(&mut self, event: AcpEvent, acp: Option<&AcpClient>) {
        match event {
            AcpEvent::Connected { agent_name, agent_version, .. } => {
                self.connected = true;
                self.agent_label = format!("{agent_name} {agent_version}");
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
            } => {
                self.active_session_id = Some(session_id.clone());
                self.cwd = cwd;
                self.config_options = config_options;
                self.history_cursor = history_cursor;
                self.has_more_history = has_more_history;
                if let Some(s) = self.sessions.iter().find(|s| s.session_id == session_id) {
                    self.active_session_title = if s.title.is_empty() {
                        session_id.clone()
                    } else {
                        s.title.clone()
                    };
                } else {
                    self.active_session_title = "新会话".to_owned();
                }
                self.items.clear();
                self.turn_usages.clear();
                self.scroll_y = 0.0;
                if let Some(c) = acp {
                    c.list_jobs(&session_id);
                }
            }
            AcpEvent::SessionHistoryLoaded { items, next_cursor, has_more, .. } => {
                self.history_cursor = next_cursor;
                self.has_more_history = has_more;
                let mut prepended = Vec::with_capacity(items.len());
                for item in items {
                    match item {
                        HistoryItem::User { text } => prepended.push(TimelineItem::User { text }),
                        HistoryItem::Thought { text } => prepended.push(TimelineItem::Thought { text, expanded: false }),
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
                            self.turn_usages.insert(0, u.clone());
                            prepended.push(TimelineItem::TurnUsage { usage: u, expanded: false });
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
                self.session_usage = session;
                if let Some(t) = turn {
                    self.turn_usages.push(t.clone());
                    if self.turn_usages.len() > 60 {
                        self.turn_usages.remove(0);
                    }
                    self.items.push(TimelineItem::TurnUsage { usage: t, expanded: false });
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
            AcpEvent::JobsUpdated { jobs, .. } => {
                self.jobs = jobs;
            }
            AcpEvent::LoopUpdated { loop_state, .. } => {
                self.loop_state = loop_state;
            }
            AcpEvent::Error(e) | AcpEvent::Disconnected(e) => {
                self.streaming = false;
                self.status_banner = Some(e);
            }
            _ => {}
        }
    }

    pub fn toggle_theme(&mut self) {
        let next = if self.palette.is_dark {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        };
        self.theme_override = Some(next);
        self.palette = Palette::load_with_fallback(self.theme_override);
    }

    pub fn handle_action(&mut self, action: HitAction, acp: Option<&AcpClient>) {
        match action {
            HitAction::ToggleSidebar => self.sidebar_open = !self.sidebar_open,
            HitAction::ToggleDrawer => self.drawer_open = !self.drawer_open,
            HitAction::ToggleTheme => self.toggle_theme(),
            HitAction::NewSession => {
                self.active_session_id = None;
                self.active_session_title = "御剑 LiteMiyu".to_owned();
                self.items.clear();
                self.turn_usages.clear();
                self.history_cursor = None;
                self.has_more_history = false;
                self.scroll_y = 0.0;
                self.composer_focused = true;
            }
            HitAction::OpenSession(id) => {
                if let Some(c) = acp {
                    c.load_session(&id, &self.cwd, 30);
                } else {
                    self.active_session_id = Some(id.clone());
                    if let Some(s) = self.sessions.iter().find(|s| s.session_id == id) {
                        self.active_session_title = s.title.clone();
                    }
                    self.populate_demo_chat();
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
            HitAction::SelectDrawerTab(tab) => {
                self.drawer_tab = tab;
                self.drawer_scroll_y = 0.0;
            }
            HitAction::ToggleItem(idx) => {
                if let Some(item) = self.items.get_mut(idx) {
                    match item {
                        TimelineItem::Thought { expanded, .. } => *expanded = !*expanded,
                        TimelineItem::ToolCall(tc) => tc.expanded = !tc.expanded,
                        TimelineItem::TurnUsage { expanded, .. } => *expanded = !*expanded,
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
                    self.toast = Some("已复制代码块".to_owned());
                }
            }
            HitAction::FocusComposer => self.composer_focused = true,
            HitAction::SendOrCancel => self.submit_or_cancel(acp),
            HitAction::CompactNow => {
                if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                    c.send_prompt(sid, "/compact", &[]);
                    self.toast = Some("已触发 /compact".to_owned());
                }
            }
            HitAction::CycleModel => {
                if let Some(opt) = self.config_options.iter().find(|o| o.id == "model")
                    && !opt.options.is_empty()
                {
                    let cur = opt.options.iter().position(|c| c.value == opt.current_value).unwrap_or(0);
                    let next = &opt.options[(cur + 1) % opt.options.len()];
                    if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                        c.set_config_option(sid, "model", &next.value);
                    }
                }
            }
            HitAction::CyclePreset => {
                if !self.presets.is_empty() {
                    let cur = self.presets.iter().position(|p| p.name == self.active_preset).unwrap_or(0);
                    let next = &self.presets[(cur + 1) % self.presets.len()];
                    if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                        c.set_preset(sid, &next.id);
                    } else {
                        self.active_preset = next.name.clone();
                    }
                }
            }
        }
    }

    pub fn submit_or_cancel(&mut self, acp: Option<&AcpClient>) {
        if self.streaming {
            if let (Some(c), Some(sid)) = (acp, &self.active_session_id) {
                c.cancel_prompt(sid);
            }
            self.streaming = false;
            return;
        }
        let text = self.input.trim().to_owned();
        if text.is_empty() {
            return;
        }
        self.input.clear();
        self.cursor = 0;
        self.preedit.clear();
        self.items.push(TimelineItem::User { text: text.clone() });
        self.scroll_y = f32::MAX / 4.0;
        if let Some(c) = acp {
            if let Some(sid) = &self.active_session_id {
                self.streaming = true;
                c.send_prompt(sid, &text, &[]);
            } else {
                c.new_session(&self.cwd);
                self.status_banner = Some("正在创建新会话…".to_owned());
            }
        }
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<HitAction> {
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action.clone())
    }

    pub fn scroll_at(&mut self, delta: f32) {
        if self.drawer_open && self.drawer_rect.contains(self.pointer_x, self.pointer_y) {
            self.drawer_scroll_y = (self.drawer_scroll_y + delta).max(0.0);
        } else {
            self.scroll_y = (self.scroll_y + delta).clamp(0.0, self.max_scroll_y);
        }
    }

    fn is_hovered(&self, r: Rect) -> bool {
        r.contains(self.pointer_x, self.pointer_y)
    }

    pub fn build_scene(&mut self, fonts: &mut FontCache, width: f32, height: f32, scale: f32) -> Scene {
        self.hits.clear();
        let p = self.palette;
        let mut scene = Scene::new(p.bg, scale);

        let sidebar_w = if self.sidebar_open && width >= 680.0 { 256.0 } else { 0.0 };
        let drawer_w = if self.drawer_open && width >= 900.0 { 316.0 } else { 0.0 };
        let pad = 10.0;

        if sidebar_w > 0.0 {
            let r = Rect::new(pad, pad, sidebar_w - pad, height - pad * 2.0);
            self.render_sidebar(&mut scene, fonts, r, &p);
        }
        if drawer_w > 0.0 {
            let r = Rect::new(width - drawer_w, pad, drawer_w - pad, height - pad * 2.0);
            self.drawer_rect = r;
            self.render_drawer(&mut scene, fonts, r, &p);
        } else {
            self.drawer_rect = Rect::default();
        }

        let main_x = sidebar_w;
        let main_w = (width - sidebar_w - drawer_w).max(300.0);
        self.render_main(&mut scene, fonts, Rect::new(main_x, 0.0, main_w, height), &p);

        if let Some(toast) = self.toast.clone() {
            let tw = scene.measure_logical(fonts, &toast, 12.5, FontFace::Sans) + 28.0;
            let tr = Rect::new(main_x + (main_w - tw) * 0.5, height - 118.0, tw, 30.0);
            scene.shadow(tr, 15.0, 10.0, p.shadow, 0.25);
            scene.fill_rounded(tr, 15.0, p.lit, 1.0);
            scene.text(fonts, tr.x + 14.0, tr.y + 7.5, &toast, 12.5, p.text, FontFace::Sans);
        }

        scene
    }

    fn render_sidebar(&mut self, scene: &mut Scene, fonts: &mut FontCache, area: Rect, p: &Palette) {
        // Floating concentric liuyue panel (zero border!)
        scene.shadow(area, 22.0, 14.0, p.shadow, if p.is_dark { 0.28 } else { 0.08 });
        scene.fill_rounded(area, 22.0, p.panel, 1.0);

        // Brand row with crescent moon
        scene.moon(Rect::new(area.x + 16.0, area.y + 15.0, 18.0, 18.0), p.primary, 1.0);
        scene.text(fonts, area.x + 41.0, area.y + 15.5, "御剑", 15.5, p.text, FontFace::Sans);

        let status_col = if self.connected { p.success } else { p.warning };
        scene.circle(area.x + 84.0, area.y + 24.0, 3.5, status_col);

        let col_btn = Rect::new(area.right() - 40.0, area.y + 10.0, 30.0, 30.0);
        if self.is_hovered(col_btn) {
            scene.fill_rounded(col_btn, 10.0, p.card_hover, 1.0);
        }
        scene.text(fonts, col_btn.x + 10.0, col_btn.y + 6.5, "«", 15.0, p.text_muted, FontFace::Sans);
        self.hits.push(HitRegion { rect: col_btn, action: HitAction::ToggleSidebar });

        // New session pill button
        let new_btn = Rect::new(area.x + 12.0, area.y + 52.0, area.w - 24.0, 38.0);
        let new_bg = if self.is_hovered(new_btn) { p.button_hover } else { p.button };
        scene.fill_rounded(new_btn, 14.0, new_bg, 1.0);
        scene.text(fonts, new_btn.x + 14.0, new_btn.y + 10.5, "+   新建会话", 13.5, p.text, FontFace::Sans);
        self.hits.push(HitRegion { rect: new_btn, action: HitAction::NewSession });

        scene.text(fonts, area.x + 16.0, area.y + 106.0, "最近会话", 11.5, p.text_muted, FontFace::Sans);

        let list_top = area.y + 128.0;
        let list_bot = area.bottom() - 56.0;
        let clip = Rect::new(area.x + 4.0, list_top, area.w - 8.0, (list_bot - list_top).max(0.0));
        scene.push_clip(clip);

        let mut y = list_top;
        for sess in self.sessions.clone() {
            if y > list_bot {
                break;
            }
            let row = Rect::new(area.x + 10.0, y, area.w - 20.0, 48.0);
            let is_active = self.active_session_id.as_deref() == Some(sess.session_id.as_str());
            let hovered = self.is_hovered(row);
            if is_active {
                scene.fill_rounded(row, 14.0, p.lit, 1.0);
                // Liuyue active diamond gem
                scene.diamond(Rect::new(row.x + 9.0, row.y + 19.0, 9.0, 9.0), p.primary, 1.0);
            } else if hovered {
                scene.fill_rounded(row, 14.0, p.card, 1.0);
            }
            let text_x = if is_active { row.x + 25.0 } else { row.x + 12.0 };
            let title = if sess.title.is_empty() { sess.session_id.as_str() } else { sess.title.as_str() };
            scene.text_ellipsis(fonts, text_x, row.y + 8.0, row.right() - text_x - 28.0, title, 13.0, p.text, FontFace::Sans);
            let meta = if sess.running {
                format!("运行中 · {}", sess.updated_at)
            } else {
                sess.updated_at.clone()
            };
            scene.text_ellipsis(fonts, text_x, row.y + 27.0, row.right() - text_x - 24.0, &meta, 11.0, p.text_muted, FontFace::Sans);

            if hovered {
                let del_r = Rect::new(row.right() - 28.0, row.y + 12.0, 22.0, 22.0);
                scene.fill_rounded(del_r, 8.0, p.button, 1.0);
                scene.text(fonts, del_r.x + 7.0, del_r.y + 4.0, "×", 13.0, p.text_muted, FontFace::Sans);
                self.hits.push(HitRegion {
                    rect: del_r.intersect(clip),
                    action: HitAction::DeleteSession(sess.session_id.clone()),
                });
            }
            self.hits.push(HitRegion {
                rect: row.intersect(clip),
                action: HitAction::OpenSession(sess.session_id),
            });
            y += 52.0;
        }
        scene.pop_clip();

        // Bottom controls
        let fy = area.bottom() - 46.0;
        let half = (area.w - 30.0) * 0.5;
        let t_btn = Rect::new(area.x + 12.0, fy, half, 34.0);
        scene.fill_rounded(t_btn, 12.0, if self.is_hovered(t_btn) { p.button_hover } else { p.card }, 1.0);
        let t_lbl = if p.is_dark { "深色 · 切换" } else { "浅色 · 切换" };
        let tw = scene.measure_logical(fonts, t_lbl, 11.5, FontFace::Sans);
        scene.text(fonts, t_btn.x + (t_btn.w - tw) * 0.5, t_btn.y + 9.5, t_lbl, 11.5, p.text, FontFace::Sans);
        self.hits.push(HitRegion { rect: t_btn, action: HitAction::ToggleTheme });

        let b_btn = Rect::new(t_btn.right() + 6.0, fy, half, 34.0);
        scene.fill_rounded(b_btn, 12.0, p.card, 1.0);
        let bl = &self.backend_label;
        let bw = scene.measure_logical(fonts, bl, 11.5, FontFace::Mono);
        scene.text(fonts, b_btn.x + (b_btn.w - bw) * 0.5, b_btn.y + 9.5, bl, 11.5, p.primary, FontFace::Mono);
    }

    fn render_main(&mut self, scene: &mut Scene, fonts: &mut FontCache, area: Rect, p: &Palette) {
        // Minimal floating top bar
        let top_h = 54.0;
        let mut lx = area.x + 20.0;
        if !self.sidebar_open {
            let ob = Rect::new(lx, area.y + 12.0, 32.0, 32.0);
            scene.fill_rounded(ob, 11.0, if self.is_hovered(ob) { p.button_hover } else { p.button }, 1.0);
            scene.text(fonts, ob.x + 9.0, ob.y + 7.5, "☰", 14.0, p.text, FontFace::Sans);
            self.hits.push(HitRegion { rect: ob, action: HitAction::ToggleSidebar });
            lx += 42.0;
        }

        // Right-side pills
        let mut rx = area.right() - 18.0;
        let dr_btn = Rect::new(rx - 74.0, area.y + 13.0, 74.0, 30.0);
        let dr_bg = if self.drawer_open { p.lit } else if self.is_hovered(dr_btn) { p.button_hover } else { p.card };
        scene.fill_rounded(dr_btn, 15.0, dr_bg, 1.0);
        scene.text(fonts, dr_btn.x + 14.0, dr_btn.y + 7.5, "上下文", 12.0, p.text, FontFace::Sans);
        self.hits.push(HitRegion { rect: dr_btn, action: HitAction::ToggleDrawer });
        rx = dr_btn.x - 8.0;

        let preset_lbl = format!("预设 · {}", self.active_preset);
        let pw = (scene.measure_logical(fonts, &preset_lbl, 11.5, FontFace::Sans) + 24.0).clamp(76.0, 150.0);
        let pr = Rect::new(rx - pw, area.y + 13.0, pw, 30.0);
        scene.fill_rounded(pr, 15.0, if self.is_hovered(pr) { p.button_hover } else { p.card }, 1.0);
        scene.text_ellipsis(fonts, pr.x + 12.0, pr.y + 7.5, pr.w - 20.0, &preset_lbl, 11.5, p.text_muted, FontFace::Sans);
        self.hits.push(HitRegion { rect: pr, action: HitAction::CyclePreset });
        rx = pr.x - 8.0;

        let model_lbl = self
            .config_options
            .iter()
            .find(|o| o.id == "model")
            .map(|o| o.current_value.clone())
            .unwrap_or_else(|| self.agent_label.clone());
        let mw = (scene.measure_logical(fonts, &model_lbl, 11.5, FontFace::Mono) + 24.0).clamp(88.0, 190.0);
        let mr = Rect::new(rx - mw, area.y + 13.0, mw, 30.0);
        scene.fill_rounded(mr, 15.0, if self.is_hovered(mr) { p.button_hover } else { p.card }, 1.0);
        scene.text_ellipsis(fonts, mr.x + 12.0, mr.y + 8.0, mr.w - 20.0, &model_lbl, 11.5, p.text_muted, FontFace::Mono);
        self.hits.push(HitRegion { rect: mr, action: HitAction::CycleModel });
        rx = mr.x - 16.0;

        scene.text_ellipsis(
            fonts,
            lx,
            area.y + 18.0,
            (rx - lx).max(60.0),
            &self.active_session_title,
            15.0,
            p.text,
            FontFace::Sans,
        );

        let body = Rect::new(area.x, area.y + top_h, area.w, (area.h - top_h).max(120.0));
        if self.active_session_id.is_none() && self.items.is_empty() {
            self.render_homepage(scene, fonts, body, p);
        } else {
            self.render_chat(scene, fonts, body, p);
        }
    }

    fn render_homepage(&mut self, scene: &mut Scene, fonts: &mut FontCache, area: Rect, p: &Palette) {
        let col_w = (area.w - 64.0).clamp(360.0, 680.0);
        let col_x = area.x + (area.w - col_w) * 0.5;
        let top_y = area.y + (area.h * 0.16).clamp(34.0, 120.0);

        // Centered crescent moon emblem
        scene.moon(Rect::new(col_x + col_w * 0.5 - 22.0, top_y, 44.0, 44.0), p.primary, 1.0);

        let title = "御剑 LiteMiyu";
        let tw = scene.measure_logical(fonts, title, 28.0, FontFace::Sans);
        scene.text(fonts, col_x + (col_w - tw) * 0.5, top_y + 58.0, title, 28.0, p.text, FontFace::Sans);

        let src_hint = if p.from_liuyue {
            "CPU+GPU · 已联动流月配色 · 直连 litemiyu acp"
        } else {
            "CPU+GPU · Oklab 默认配色 · 直连 litemiyu acp"
        };
        let sw = scene.measure_logical(fonts, src_hint, 12.5, FontFace::Sans);
        scene.text(fonts, col_x + (col_w - sw) * 0.5, top_y + 98.0, src_hint, 12.5, p.text_muted, FontFace::Sans);

        let comp = Rect::new(col_x, top_y + 136.0, col_w, 96.0);
        self.render_composer(scene, fonts, comp, p);

        if let Some(banner) = &self.status_banner {
            scene.text_ellipsis(fonts, col_x + 6.0, comp.bottom() + 10.0, col_w - 12.0, banner, 12.0, p.warning, FontFace::Sans);
        }

        let rec_y = comp.bottom() + 36.0;
        if rec_y + 60.0 < area.bottom() {
            scene.text(fonts, col_x + 6.0, rec_y, "最近会话", 12.0, p.text_muted, FontFace::Sans);
            let mut y = rec_y + 24.0;
            for sess in self.sessions.clone().into_iter().take(5) {
                if y + 50.0 > area.bottom() - 18.0 {
                    break;
                }
                let card = Rect::new(col_x, y, col_w, 46.0);
                scene.fill_rounded(card, 14.0, if self.is_hovered(card) { p.card_hover } else { p.card }, 1.0);
                let title = if sess.title.is_empty() { sess.session_id.as_str() } else { sess.title.as_str() };
                scene.text_ellipsis(fonts, card.x + 16.0, card.y + 14.0, card.w - 120.0, title, 13.5, p.text, FontFace::Sans);
                let time_w = scene.measure_logical(fonts, &sess.updated_at, 11.5, FontFace::Sans);
                scene.text(fonts, card.right() - time_w - 16.0, card.y + 15.0, &sess.updated_at, 11.5, p.text_muted, FontFace::Sans);
                self.hits.push(HitRegion { rect: card, action: HitAction::OpenSession(sess.session_id) });
                y += 52.0;
            }
        }
    }

    fn render_chat(&mut self, scene: &mut Scene, fonts: &mut FontCache, area: Rect, p: &Palette) {
        let comp_h = 88.0;
        let pad_bot = 16.0;
        let col_w = (area.w - 56.0).clamp(340.0, 780.0);
        let col_x = area.x + (area.w - col_w) * 0.5;
        let tl = Rect::new(area.x, area.y, area.w, (area.h - comp_h - pad_bot - 12.0).max(100.0));
        self.timeline_rect = tl;

        scene.push_clip(tl);
        let mut cy = tl.y + 14.0 - self.scroll_y;
        let start_y = cy;

        if self.has_more_history {
            let btn = Rect::new(col_x + (col_w - 140.0) * 0.5, cy, 140.0, 30.0);
            if btn.bottom() >= tl.y && btn.y <= tl.bottom() {
                scene.fill_rounded(btn, 15.0, if self.is_hovered(btn) { p.button_hover } else { p.card }, 1.0);
                let lbl = "加载更早对话";
                let lw = scene.measure_logical(fonts, lbl, 12.0, FontFace::Sans);
                scene.text(fonts, btn.x + (btn.w - lw) * 0.5, btn.y + 7.5, lbl, 12.0, p.text_muted, FontFace::Sans);
                self.hits.push(HitRegion { rect: btn.intersect(tl), action: HitAction::LoadOlderHistory });
            }
            cy += 44.0;
        }

        let items = self.items.clone();
        for (idx, item) in items.iter().enumerate() {
            match item {
                TimelineItem::User { text } => {
                    let max_bw = col_w * 0.78;
                    let lines = scene.wrap_logical(fonts, text, max_bw - 32.0, 14.0, FontFace::Sans);
                    let tw = lines.iter().map(|l| scene.measure_logical(fonts, l, 14.0, FontFace::Sans)).fold(60.0_f32, f32::max);
                    let bw = (tw + 32.0).clamp(80.0, max_bw);
                    let bh = lines.len() as f32 * 21.5 + 20.0;
                    let bubble = Rect::new(col_x + col_w - bw, cy, bw, bh);
                    if bubble.bottom() >= tl.y && bubble.y <= tl.bottom() {
                        scene.fill_rounded(bubble, 18.0, p.lit, 1.0);
                        let mut ly = bubble.y + 11.0;
                        for line in &lines {
                            scene.text(fonts, bubble.x + 16.0, ly, line, 14.0, p.text, FontFace::Sans);
                            ly += 21.5;
                        }
                    }
                    cy += bh + 16.0;
                }
                TimelineItem::Thought { text, expanded } => {
                    let hdr_h = 34.0;
                    let body_lines = if *expanded {
                        scene.wrap_logical(fonts, text, col_w - 32.0, 12.5, FontFace::Sans)
                    } else {
                        Vec::new()
                    };
                    let total_h = if *expanded { hdr_h + body_lines.len() as f32 * 19.0 + 12.0 } else { hdr_h };
                    let card = Rect::new(col_x, cy, col_w, total_h);
                    if card.bottom() >= tl.y && card.y <= tl.bottom() {
                        scene.fill_rounded(card, 14.0, p.card, 1.0);
                        let caret = if *expanded { "▾" } else { "▸" };
                        let title = format!("{caret}  思考过程 · {} 字", text.chars().count());
                        scene.text(fonts, card.x + 14.0, card.y + 9.5, &title, 12.0, p.text_muted, FontFace::Sans);
                        if *expanded {
                            let mut ly = card.y + hdr_h + 2.0;
                            for line in &body_lines {
                                scene.text(fonts, card.x + 16.0, ly, line, 12.5, p.text_muted, FontFace::Sans);
                                ly += 19.0;
                            }
                        }
                        self.hits.push(HitRegion {
                            rect: Rect::new(card.x, card.y, card.w, hdr_h).intersect(tl),
                            action: HitAction::ToggleItem(idx),
                        });
                    }
                    cy += total_h + 10.0;
                }
                TimelineItem::ToolCall(tc) => {
                    let hdr_h = 38.0;
                    let detail_lines = if tc.expanded {
                        let combined = if tc.output.is_empty() {
                            tc.raw_input.clone()
                        } else {
                            format!("$ {}\n{}", tc.raw_input, tc.output)
                        };
                        scene.wrap_logical(fonts, &combined, col_w - 32.0, 12.0, FontFace::Mono)
                    } else {
                        Vec::new()
                    };
                    let total_h = if tc.expanded { hdr_h + detail_lines.len() as f32 * 18.0 + 12.0 } else { hdr_h };
                    let card = Rect::new(col_x, cy, col_w, total_h);
                    if card.bottom() >= tl.y && card.y <= tl.bottom() {
                        scene.fill_rounded(card, 14.0, p.card, 1.0);
                        let (dot_col, badge) = match tc.status {
                            ToolStatus::Completed => (p.success, "完成"),
                            ToolStatus::Failed => (p.danger, "失败"),
                            ToolStatus::InProgress => (p.warning, "运行中"),
                        };
                        scene.circle(card.x + 16.0, card.y + 19.0, 4.0, dot_col);
                        let caret = if tc.expanded { "▾" } else { "▸" };
                        let label = format!("{caret} {} · {}", tc.name, tc.title);
                        scene.text_ellipsis(fonts, card.x + 28.0, card.y + 11.5, card.w - 92.0, &label, 12.0, p.text, FontFace::Mono);
                        scene.text(fonts, card.right() - 48.0, card.y + 11.5, badge, 11.5, dot_col, FontFace::Sans);
                        if tc.expanded {
                            let mut ly = card.y + hdr_h + 2.0;
                            for line in &detail_lines {
                                scene.text(fonts, card.x + 16.0, ly, line, 12.0, p.text_muted, FontFace::Mono);
                                ly += 18.0;
                            }
                        }
                        self.hits.push(HitRegion {
                            rect: Rect::new(card.x, card.y, card.w, hdr_h).intersect(tl),
                            action: HitAction::ToggleItem(idx),
                        });
                    }
                    cy += total_h + 10.0;
                }
                TimelineItem::Assistant { text } => {
                    let mut copy_hits = Vec::new();
                    cy = markdown::render_blocks(scene, fonts, col_x, cy, col_w, text, tl, p, &mut copy_hits);
                    for ch in copy_hits {
                        self.hits.push(HitRegion { rect: ch.rect, action: HitAction::CopyCode(ch.code) });
                    }
                    cy += 10.0;
                }
                TimelineItem::TurnUsage { usage, expanded } => {
                    let hit_pct = if usage.input > 0 {
                        (usage.cache_read as f32 / usage.input as f32 * 100.0).clamp(0.0, 100.0)
                    } else {
                        0.0
                    };
                    let summary = format!(
                        "{} · {} · {:.1}s · in {} / out {} · C{:.0}%",
                        usage.started_at, usage.model, usage.seconds, usage.input, usage.output, hit_pct
                    );
                    let row_h = if *expanded { 52.0 } else { 24.0 };
                    let row = Rect::new(col_x, cy, col_w, row_h);
                    if row.bottom() >= tl.y && row.y <= tl.bottom() {
                        let caret = if *expanded { "▾" } else { "▸" };
                        let line = format!("{caret}  {summary}");
                        scene.text_ellipsis(fonts, row.x + 4.0, row.y + 4.0, row.w - 8.0, &line, 11.0, p.text_muted, FontFace::Mono);
                        if *expanded {
                            let detail = format!(
                                "cache_read={}  cache_write={}  speed={} tok/s",
                                usage.cache_read, usage.cache_write, usage.tokens_per_second
                            );
                            scene.text_ellipsis(fonts, row.x + 18.0, row.y + 26.0, row.w - 22.0, &detail, 11.0, p.text_muted, FontFace::Mono);
                        }
                        self.hits.push(HitRegion { rect: row.intersect(tl), action: HitAction::ToggleItem(idx) });
                    }
                    cy += row_h + 14.0;
                }
            }
        }
        scene.pop_clip();

        let content_h = cy - start_y + 28.0;
        self.max_scroll_y = (content_h - tl.h).max(0.0);
        if self.scroll_y > self.max_scroll_y {
            self.scroll_y = self.max_scroll_y;
        }

        let comp = Rect::new(col_x, area.bottom() - comp_h - pad_bot, col_w, comp_h);
        self.render_composer(scene, fonts, comp, p);
    }

    fn render_composer(&mut self, scene: &mut Scene, fonts: &mut FontCache, rect: Rect, p: &Palette) {
        self.composer_rect = rect;
        scene.shadow(rect, 20.0, 14.0, p.shadow, if p.is_dark { 0.30 } else { 0.08 });
        scene.fill_rounded(rect, 20.0, p.panel, 1.0);
        if self.composer_focused {
            scene.stroke_rounded(rect, 20.0, 1.25, p.primary, 0.38);
        }
        self.hits.push(HitRegion { rect, action: HitAction::FocusComposer });

        let btn = Rect::new(rect.right() - 86.0, rect.bottom() - 46.0, 72.0, 34.0);
        let btn_col = if self.streaming { p.danger } else { p.primary };
        scene.fill_rounded(btn, 12.0, btn_col, 1.0);
        let lbl = if self.streaming { "停止" } else { "发送" };
        let lw = scene.measure_logical(fonts, lbl, 13.0, FontFace::Sans);
        scene.text(fonts, btn.x + (btn.w - lw) * 0.5, btn.y + 8.5, lbl, 13.0, p.on_primary, FontFace::Sans);
        self.hits.push(HitRegion { rect: btn, action: HitAction::SendOrCancel });

        let text_w = (rect.w - 114.0).max(100.0);
        if self.input.is_empty() && self.preedit.is_empty() {
            scene.text(fonts, rect.x + 18.0, rect.y + 18.0, "发消息给御剑，Enter 发送，/compact 压缩上下文…", 13.5, p.text_muted, FontFace::Sans);
        } else {
            let before = &self.input[..self.cursor];
            let after = &self.input[self.cursor..];
            let display = format!("{before}{}{after}", self.preedit);
            let lines = scene.wrap_logical(fonts, &display, text_w, 14.0, FontFace::Sans);
            let start = lines.len().saturating_sub(3);
            let mut ty = rect.y + 14.0;
            for (li, line) in lines[start..].iter().enumerate() {
                scene.text(fonts, rect.x + 18.0, ty, line, 14.0, p.text, FontFace::Sans);
                if self.composer_focused && start + li == lines.len() - 1 {
                    let prefix_w = scene.measure_logical(fonts, line, 14.0, FontFace::Sans);
                    scene.fill_rounded(Rect::new(rect.x + 19.0 + prefix_w, ty + 1.0, 2.0, 17.0), 1.0, p.primary, 1.0);
                }
                ty += 21.0;
            }
        }
    }

    fn render_drawer(&mut self, scene: &mut Scene, fonts: &mut FontCache, area: Rect, p: &Palette) {
        scene.shadow(area, 22.0, 14.0, p.shadow, if p.is_dark { 0.28 } else { 0.08 });
        scene.fill_rounded(area, 22.0, p.panel, 1.0);

        // Tab pills
        let tabs = [
            (DrawerTab::Context, "上下文"),
            (DrawerTab::Subagents, "子代理"),
            (DrawerTab::Jobs, "任务"),
        ];
        let tab_w = (area.w - 28.0) / 3.0;
        for (i, (tab, label)) in tabs.iter().enumerate() {
            let r = Rect::new(area.x + 12.0 + i as f32 * (tab_w + 2.0), area.y + 12.0, tab_w - 2.0, 32.0);
            let active = self.drawer_tab == *tab;
            if active {
                scene.fill_rounded(r, 12.0, p.lit, 1.0);
            } else if self.is_hovered(r) {
                scene.fill_rounded(r, 12.0, p.card, 1.0);
            }
            let lw = scene.measure_logical(fonts, label, 12.5, FontFace::Sans);
            scene.text(fonts, r.x + (r.w - lw) * 0.5, r.y + 8.0, label, 12.5, if active { p.text } else { p.text_muted }, FontFace::Sans);
            self.hits.push(HitRegion { rect: r, action: HitAction::SelectDrawerTab(*tab) });
        }

        let body = Rect::new(area.x, area.y + 54.0, area.w, area.h - 62.0);
        scene.push_clip(body);
        let mut y = body.y + 4.0 - self.drawer_scroll_y;

        match self.drawer_tab {
            DrawerTab::Context => {
                let u = self.session_usage.clone();
                // opencode-desktop style Context Overview Card
                let ov = Rect::new(area.x + 12.0, y, area.w - 24.0, 114.0);
                scene.fill_rounded(ov, 16.0, p.card, 1.0);

                let pct = if u.context_window > 0 {
                    (u.context_used as f32 / u.context_window as f32).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (state_lbl, state_col) = match u.context_state.as_deref() {
                    Some("compacting") => ("压缩中", p.warning),
                    Some("failed") => ("压缩失败", p.danger),
                    Some("over") => ("超限", p.danger),
                    _ => ("正常", p.success),
                };
                scene.text(fonts, ov.x + 14.0, ov.y + 12.0, "上下文窗口", 12.0, p.text_muted, FontFace::Sans);
                let badge = Rect::new(ov.right() - 64.0, ov.y + 10.0, 52.0, 20.0);
                scene.fill_rounded(badge, 10.0, oklab_mix(p.card, state_col, 0.22), 1.0);
                let bw = scene.measure_logical(fonts, state_lbl, 10.5, FontFace::Sans);
                scene.text(fonts, badge.x + (badge.w - bw) * 0.5, badge.y + 3.5, state_lbl, 10.5, state_col, FontFace::Sans);

                let pct_text = format!("{:.1}%", pct * 100.0);
                scene.text(fonts, ov.x + 14.0, ov.y + 36.0, &pct_text, 24.0, p.text, FontFace::Sans);
                let raw_ctx = format!("{} / {}", fmt_tok(u.context_used), fmt_tok(u.context_window));
                let rw = scene.measure_logical(fonts, &raw_ctx, 11.5, FontFace::Mono);
                scene.text(fonts, ov.right() - rw - 14.0, ov.y + 46.0, &raw_ctx, 11.5, p.text_muted, FontFace::Mono);

                // Progress bar with compaction line tick!
                let bar = Rect::new(ov.x + 14.0, ov.y + 72.0, ov.w - 28.0, 10.0);
                scene.fill_rounded(bar, 5.0, p.panel, 1.0);
                let fill_w = (bar.w * pct).max(if pct > 0.0 { 6.0 } else { 0.0 });
                let fill_col = if pct > 0.85 { p.warning } else { p.primary };
                scene.fill_rounded(Rect::new(bar.x, bar.y, fill_w, bar.h), 5.0, fill_col, 1.0);
                if let Some(line_pct) = u.compaction_line {
                    let tx = bar.x + bar.w * (line_pct as f32 / 100.0).clamp(0.0, 1.0);
                    scene.fill_rounded(Rect::new(tx - 1.0, bar.y - 3.0, 2.0, bar.h + 6.0), 1.0, p.text_muted, 0.85);
                }

                // Compact now pill button
                let cmp_btn = Rect::new(ov.x + 14.0, ov.y + 88.0, 88.0, 20.0);
                scene.fill_rounded(cmp_btn, 10.0, if self.is_hovered(cmp_btn) { p.button_hover } else { p.button }, 1.0);
                scene.text(fonts, cmp_btn.x + 10.0, cmp_btn.y + 3.0, "立即压缩", 10.5, p.text, FontFace::Sans);
                self.hits.push(HitRegion { rect: cmp_btn.intersect(body), action: HitAction::CompactNow });

                if let Some(line_pct) = u.compaction_line {
                    let hint = format!("自动线 {line_pct}%");
                    let hw = scene.measure_logical(fonts, &hint, 10.5, FontFace::Sans);
                    scene.text(fonts, ov.right() - hw - 14.0, ov.y + 91.0, &hint, 10.5, p.text_muted, FontFace::Sans);
                }
                y += 126.0;

                // 2x2 Token Breakdown Grid
                let gw = (area.w - 30.0) * 0.5;
                let cells = [
                    ("输入", fmt_tok(u.input), p.primary),
                    ("输出", fmt_tok(u.output), p.tertiary),
                    ("缓存命中", fmt_tok(u.cache_read), p.success),
                    ("缓存写入", fmt_tok(u.cache_write), p.warning),
                ];
                for (i, (label, val, col)) in cells.iter().enumerate() {
                    let cx = area.x + 12.0 + (i % 2) as f32 * (gw + 6.0);
                    let cy_c = y + (i / 2) as f32 * 56.0;
                    let cr = Rect::new(cx, cy_c, gw, 50.0);
                    scene.fill_rounded(cr, 14.0, p.card, 1.0);
                    scene.circle(cr.x + 14.0, cr.y + 16.0, 3.0, *col);
                    scene.text(fonts, cr.x + 22.0, cr.y + 9.0, label, 11.0, p.text_muted, FontFace::Sans);
                    scene.text(fonts, cr.x + 14.0, cr.y + 27.0, val, 15.0, p.text, FontFace::Mono);
                }
                y += 120.0;

                // Summary stats rows
                let cache_rate = if u.input > 0 {
                    format!("{:.1}%", u.cache_read as f32 / u.input as f32 * 100.0)
                } else {
                    "—".to_owned()
                };
                let stats = [
                    ("累计 Token", fmt_tok(u.total)),
                    ("缓存命中率", cache_rate),
                    ("压缩次数", u.compactions.to_string()),
                    ("缓存断开", u.cache_breaks.to_string()),
                    ("费用估算", u.cost.unwrap_or_else(|| "—".to_owned())),
                ];
                for (k, v) in stats {
                    let row = Rect::new(area.x + 12.0, y, area.w - 24.0, 30.0);
                    scene.fill_rounded(row, 10.0, p.card, 1.0);
                    scene.text(fonts, row.x + 12.0, row.y + 7.5, k, 11.5, p.text_muted, FontFace::Sans);
                    let vw = scene.measure_logical(fonts, &v, 11.5, FontFace::Mono);
                    scene.text(fonts, row.right() - vw - 12.0, row.y + 8.0, &v, 11.5, p.text, FontFace::Mono);
                    y += 34.0;
                }

                // Per-turn details section
                y += 8.0;
                scene.text(fonts, area.x + 16.0, y, "每轮明细", 12.0, p.text_muted, FontFace::Sans);
                y += 22.0;
                for tu in self.turn_usages.iter().rev().take(12) {
                    let card = Rect::new(area.x + 12.0, y, area.w - 24.0, 52.0);
                    scene.fill_rounded(card, 12.0, p.card, 1.0);
                    scene.text_ellipsis(fonts, card.x + 12.0, card.y + 8.0, card.w - 72.0, &tu.model, 11.5, p.text, FontFace::Mono);
                    let dt = format!("{:.1}s", tu.seconds);
                    let dw = scene.measure_logical(fonts, &dt, 11.0, FontFace::Mono);
                    scene.text(fonts, card.right() - dw - 12.0, card.y + 8.0, &dt, 11.0, p.text_muted, FontFace::Mono);
                    let line2 = format!("{} ↑  {} ↓  {}/s", fmt_tok(tu.input), fmt_tok(tu.output), tu.tokens_per_second);
                    scene.text_ellipsis(fonts, card.x + 12.0, card.y + 29.0, card.w - 24.0, &line2, 11.0, p.text_muted, FontFace::Mono);
                    y += 58.0;
                }
            }
            DrawerTab::Subagents => {
                let subs: Vec<&JobItem> = self.jobs.iter().filter(|j| j.kind == "subagent").collect();
                if subs.is_empty() {
                    scene.text(fonts, area.x + 18.0, y + 12.0, "当前无活跃子代理", 12.5, p.text_muted, FontFace::Sans);
                } else {
                    for job in subs {
                        let card = Rect::new(area.x + 12.0, y, area.w - 24.0, 58.0);
                        scene.fill_rounded(card, 14.0, p.card, 1.0);
                        scene.circle(card.x + 14.0, card.y + 18.0, 4.0, if job.running { p.success } else { p.text_muted });
                        scene.text_ellipsis(fonts, card.x + 26.0, card.y + 10.0, card.w - 36.0, &job.title, 12.5, p.text, FontFace::Sans);
                        scene.text_ellipsis(fonts, card.x + 14.0, card.y + 32.0, card.w - 26.0, &job.activity, 11.5, p.text_muted, FontFace::Sans);
                        y += 64.0;
                    }
                }
            }
            DrawerTab::Jobs => {
                if let Some(lp) = &self.loop_state {
                    let card = Rect::new(area.x + 12.0, y, area.w - 24.0, 46.0);
                    scene.fill_rounded(card, 14.0, p.card, 1.0);
                    scene.text_ellipsis(fonts, card.x + 14.0, card.y + 14.0, card.w - 24.0, &lp.summary, 12.0, p.text, FontFace::Sans);
                    y += 54.0;
                }
                if self.jobs.is_empty() {
                    scene.text(fonts, area.x + 18.0, y + 12.0, "当前无后台任务", 12.5, p.text_muted, FontFace::Sans);
                } else {
                    for job in &self.jobs {
                        let card = Rect::new(area.x + 12.0, y, area.w - 24.0, 58.0);
                        scene.fill_rounded(card, 14.0, p.card, 1.0);
                        scene.circle(card.x + 14.0, card.y + 18.0, 4.0, if job.running { p.warning } else { p.success });
                        scene.text_ellipsis(fonts, card.x + 26.0, card.y + 10.0, card.w - 36.0, &job.title, 12.0, p.text, FontFace::Mono);
                        scene.text_ellipsis(fonts, card.x + 14.0, card.y + 32.0, card.w - 26.0, &job.activity, 11.5, p.text_muted, FontFace::Sans);
                        y += 64.0;
                    }
                }
            }
        }
        scene.pop_clip();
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
