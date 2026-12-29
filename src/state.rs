#![forbid(unsafe_code)]

use std::collections::HashMap;

use rune::{TextEdit, Waker};
use serde_json::Value;

use crate::acp::AcpClient;
use crate::acp::protocol::{
    AcpEvent, ConfigChoice, ConfigOption, HistoryItem, JobItem, LoopState, PresetItem,
    SessionSummary, SessionUsage, SettingItem, ToolCallState, ToolStatus, TurnUsage,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawerTab {
    Subagents,
    Jobs,
    Usage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModalKind {
    Settings,
    CommandPalette,
    RenameSession,
}

#[derive(Clone, Debug)]
pub enum TimelineItem {
    User { text: String },
    Thought { text: String, expanded: bool },
    Assistant { text: String },
    Tool(ToolCallState),
    TurnDetail { usage: TurnUsage, expanded: bool },
}

#[derive(Clone, Debug)]
pub struct AttachedImage {
    pub label: String,
    pub mime_type: String,
    pub base64_data: String,
}

pub struct AppState {
    pub client: Option<AcpClient>,
    pub waker: Option<Waker>,
    pub binary_path: String,
    pub connected: bool,
    pub agent_label: String,
    pub cwd: String,
    pub supports_history: bool,
    pub supports_images: bool,

    pub dark: bool,
    pub sidebar_open: bool,
    pub drawer: Option<DrawerTab>,
    pub modal: Option<ModalKind>,
    pub picker_open: Option<String>, // config option id or "preset"

    pub sessions: Vec<SessionSummary>,
    pub session_filter: TextEdit,
    pub active_session_id: Option<String>,
    pub active_session_title: String,

    pub timeline: Vec<TimelineItem>,
    pub has_more_history: bool,
    pub history_cursor: Option<String>,
    pub loading_history: bool,
    pub busy: bool,

    pub session_usage: SessionUsage,
    pub config_options: Vec<ConfigOption>,
    pub presets: Vec<PresetItem>,
    pub active_preset: String,

    pub jobs: Vec<JobItem>,
    pub selected_agent_job: Option<String>,
    pub agent_streams: HashMap<String, String>,
    pub agent_reply_input: TextEdit,
    pub loop_state: Option<LoopState>,

    pub settings: Vec<SettingItem>,
    pub system_prompt: TextEdit,

    pub composer: TextEdit,
    pub rename_input: TextEdit,
    pub palette_input: TextEdit,
    pub pending_images: Vec<AttachedImage>,
    pub toast: Option<String>,
    pub pending_prompt_after_new: Option<(String, Vec<(String, String)>)>,
}

impl Default for AppState {
    fn default() -> Self {
        let cwd = std::env::current_dir()
            .ok()
            .and_then(|p| p.to_str().map(ToOwned::to_owned))
            .unwrap_or_else(|| "~".to_owned());
        let binary_path =
            std::env::var("LITEMIYU_BIN").unwrap_or_else(|_| "litemiyu".to_owned());
        let mut composer = TextEdit::new("");
        composer.set_single_line(false);
        let mut system_prompt = TextEdit::new("");
        system_prompt.set_single_line(false);
        Self {
            client: None,
            waker: None,
            binary_path,
            connected: false,
            agent_label: "LiteMiyu".to_owned(),
            cwd,
            supports_history: false,
            supports_images: false,
            dark: true,
            sidebar_open: true,
            drawer: None,
            modal: None,
            picker_open: None,
            sessions: Vec::new(),
            session_filter: TextEdit::new(""),
            active_session_id: None,
            active_session_title: String::new(),
            timeline: Vec::new(),
            has_more_history: false,
            history_cursor: None,
            loading_history: false,
            busy: false,
            session_usage: SessionUsage::default(),
            config_options: Vec::new(),
            presets: Vec::new(),
            active_preset: "普通".to_owned(),
            jobs: Vec::new(),
            selected_agent_job: None,
            agent_streams: HashMap::new(),
            agent_reply_input: TextEdit::new(""),
            loop_state: None,
            settings: Vec::new(),
            system_prompt,
            composer,
            rename_input: TextEdit::new(""),
            palette_input: TextEdit::new(""),
            pending_images: Vec::new(),
            toast: None,
            pending_prompt_after_new: None,
        }
    }
}

impl AppState {
    pub fn connect(&mut self, waker: Waker) {
        self.waker = Some(waker.clone());
        match AcpClient::spawn(&self.binary_path, Some(waker)) {
            Ok(client) => {
                self.client = Some(client);
                self.toast = None;
            }
            Err(err) => {
                self.connected = false;
                self.toast = Some(err);
            }
        }
    }

    pub fn reconnect(&mut self) {
        self.client = None;
        self.connected = false;
        if let Some(w) = self.waker.clone() {
            self.connect(w);
        }
    }

    pub fn poll_acp(&mut self) -> bool {
        let mut events = Vec::new();
        if let Some(client) = &self.client {
            while let Some(ev) = client.try_recv() {
                events.push(ev);
            }
        }
        if events.is_empty() {
            return false;
        }
        for ev in events {
            self.apply_event(ev);
        }
        true
    }

    pub fn apply_event(&mut self, ev: AcpEvent) {
        match ev {
            AcpEvent::Connected {
                agent_name,
                agent_version,
                supports_history,
                supports_images,
            } => {
                self.connected = true;
                self.agent_label = if agent_version.is_empty() {
                    agent_name
                } else {
                    format!("{agent_name} {agent_version}")
                };
                self.supports_history = supports_history;
                self.supports_images = supports_images;
                if let Some(c) = &self.client {
                    c.list_sessions();
                    c.list_presets();
                }
            }
            AcpEvent::SessionsListed(list) => {
                self.sessions = list;
                if let Some(active) = &self.active_session_id
                    && let Some(found) = self.sessions.iter().find(|s| &s.session_id == active) {
                        self.active_session_title = found.title.clone();
                    }
            }
            AcpEvent::SessionOpened {
                session_id,
                cwd,
                config_options,
                history_cursor,
                has_more_history,
            } => {
                if !session_id.is_empty() {
                    self.active_session_id = Some(session_id.clone());
                }
                if !cwd.is_empty() {
                    self.cwd = cwd;
                }
                if !config_options.is_empty() {
                    self.config_options = config_options;
                }
                self.history_cursor = history_cursor;
                self.has_more_history = has_more_history;
                self.loading_history = false;
                if let Some(found) = self
                    .sessions
                    .iter()
                    .find(|s| Some(&s.session_id) == self.active_session_id.as_ref())
                {
                    self.active_session_title = found.title.clone();
                } else if self.active_session_title.is_empty() {
                    self.active_session_title = "新会话".to_owned();
                }
                if let Some(c) = &self.client
                    && let Some(sid) = &self.active_session_id {
                        c.list_jobs(sid);
                    }
                if let Some((text, imgs)) = self.pending_prompt_after_new.take() {
                    self.send_prompt_now(text, imgs);
                }
            }
            AcpEvent::SessionHistoryLoaded {
                session_id,
                items,
                next_cursor,
                has_more,
            } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                self.loading_history = false;
                self.history_cursor = next_cursor;
                self.has_more_history = has_more;
                let mut prepended = Vec::new();
                for item in items {
                    append_history_item(&mut prepended, item);
                }
                prepended.extend(std::mem::take(&mut self.timeline));
                self.timeline = prepended;
            }
            AcpEvent::UserMessageChunk { session_id, text } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                append_user_text(&mut self.timeline, &text);
            }
            AcpEvent::AgentThoughtChunk { session_id, text } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                append_thought_text(&mut self.timeline, &text);
            }
            AcpEvent::AgentTextChunk { session_id, text } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                append_assistant_text(&mut self.timeline, &text);
            }
            AcpEvent::ToolCallStarted { session_id, call } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                self.timeline.push(TimelineItem::Tool(call));
            }
            AcpEvent::ToolCallUpdated {
                session_id,
                id,
                status,
                title,
                output,
                raw_input,
            } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                for item in self.timeline.iter_mut().rev() {
                    if let TimelineItem::Tool(call) = item
                        && call.id == id {
                            call.status = status;
                            if let Some(t) = title {
                                call.title = t;
                            }
                            if let Some(o) = output {
                                call.output = o;
                            }
                            if let Some(r) = raw_input {
                                call.raw_input = r;
                            }
                            break;
                        }
                }
            }
            AcpEvent::UsageUpdated {
                session_id,
                session,
                turn,
            } => {
                if self.active_session_id.as_deref() != Some(session_id.as_str()) {
                    return;
                }
                self.session_usage = session;
                if let Some(t) = turn {
                    self.timeline.push(TimelineItem::TurnDetail {
                        usage: t,
                        expanded: false,
                    });
                }
            }
            AcpEvent::PromptFinished {
                session_id,
                stop_reason,
            } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str()) {
                    self.busy = false;
                    if stop_reason == "cancelled" {
                        self.toast = Some("已中断当前生成".to_owned());
                    }
                }
                if let Some(c) = &self.client {
                    c.list_sessions();
                }
            }
            AcpEvent::ConfigOptionsUpdated {
                session_id,
                options,
            } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str()) {
                    self.config_options = options;
                }
            }
            AcpEvent::PresetsListed(list) => {
                self.presets = list;
            }
            AcpEvent::SessionPresetChanged {
                session_id,
                preset_name,
                ..
            } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str())
                    && !preset_name.is_empty()
                {
                    self.active_preset = preset_name;
                }
            }
            AcpEvent::JobsUpdated { session_id, jobs } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str()) {
                    self.jobs = jobs;
                }
            }
            AcpEvent::AgentViewChunk {
                session_id,
                job_id,
                text,
            } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str()) {
                    self.agent_streams.entry(job_id).or_default().push_str(&text);
                }
            }
            AcpEvent::LoopUpdated {
                session_id,
                loop_state,
            } => {
                if self.active_session_id.as_deref() == Some(session_id.as_str()) {
                    self.loop_state = loop_state;
                }
            }
            AcpEvent::SettingsListed(items) => {
                self.settings = items;
            }
            AcpEvent::PromptTextLoaded(txt) => {
                self.system_prompt = TextEdit::new(&txt);
                self.system_prompt.set_single_line(false);
            }
            AcpEvent::Notice(msg) => {
                self.toast = Some(msg);
                if let Some(c) = &self.client {
                    c.list_sessions();
                }
            }
            AcpEvent::Error(err) => {
                self.busy = false;
                self.loading_history = false;
                self.toast = Some(format!("错误：{err}"));
            }
            AcpEvent::Disconnected(msg) => {
                self.connected = false;
                self.busy = false;
                self.toast = Some(msg);
            }
        }
    }

    pub fn start_new_session_view(&mut self) {
        self.active_session_id = None;
        self.active_session_title.clear();
        self.timeline.clear();
        self.session_usage = SessionUsage::default();
        self.jobs.clear();
        self.agent_streams.clear();
        self.selected_agent_job = None;
        self.loop_state = None;
        self.has_more_history = false;
        self.history_cursor = None;
        self.busy = false;
        self.picker_open = None;
    }

    pub fn open_session(&mut self, session_id: String, cwd: String, title: String) {
        self.active_session_id = Some(session_id.clone());
        self.active_session_title = title;
        self.timeline.clear();
        self.session_usage = SessionUsage::default();
        self.jobs.clear();
        self.agent_streams.clear();
        self.selected_agent_job = None;
        self.busy = false;
        self.loading_history = true;
        self.picker_open = None;
        if let Some(c) = &self.client {
            c.load_session(&session_id, &cwd, 20);
        }
    }

    pub fn submit_composer(&mut self) {
        if self.busy {
            return;
        }
        let text = self.composer.text.trim().to_owned();
        if text.is_empty() && self.pending_images.is_empty() {
            return;
        }
        let imgs: Vec<(String, String)> = self
            .pending_images
            .drain(..)
            .map(|i| (i.mime_type, i.base64_data))
            .collect();
        self.composer = TextEdit::new("");
        self.composer.set_single_line(false);
        self.picker_open = None;

        if self.active_session_id.is_none() {
            self.pending_prompt_after_new = Some((text, imgs));
            if let Some(c) = &self.client {
                c.new_session(&self.cwd);
            }
            return;
        }
        self.send_prompt_now(text, imgs);
    }

    fn send_prompt_now(&mut self, text: String, imgs: Vec<(String, String)>) {
        let Some(sid) = self.active_session_id.clone() else {
            return;
        };
        if !text.is_empty() && text != "/compact" && text != "/clear" {
            self.timeline.push(TimelineItem::User { text: text.clone() });
        }
        self.busy = true;
        if let Some(c) = &self.client {
            c.send_prompt(&sid, &text, &imgs);
        }
    }

    pub fn cancel_current(&mut self) {
        if let (Some(c), Some(sid)) = (&self.client, &self.active_session_id) {
            c.cancel_prompt(sid);
        }
    }

    pub fn trigger_compact(&mut self) {
        if self.busy || self.active_session_id.is_none() {
            return;
        }
        self.send_prompt_now("/compact".to_owned(), Vec::new());
    }

    pub fn trigger_clear(&mut self) {
        if self.busy || self.active_session_id.is_none() {
            return;
        }
        self.send_prompt_now("/clear".to_owned(), Vec::new());
    }

    pub fn trigger_undo(&mut self) {
        if self.busy {
            return;
        }
        if let (Some(c), Some(sid)) = (&self.client, &self.active_session_id) {
            c.undo_turn(sid);
        }
    }

    pub fn load_older_history(&mut self) {
        if self.loading_history {
            return;
        }
        if let (Some(c), Some(sid), Some(cur)) =
            (&self.client, &self.active_session_id, &self.history_cursor)
        {
            self.loading_history = true;
            c.load_history(sid, cur, 20);
        }
    }

    pub fn delete_session(&mut self, session_id: &str) {
        if let Some(c) = &self.client {
            c.delete_session(session_id);
        }
        self.sessions.retain(|s| s.session_id != session_id);
        if self.active_session_id.as_deref() == Some(session_id) {
            self.start_new_session_view();
        }
    }

    pub fn open_settings_modal(&mut self) {
        self.modal = Some(ModalKind::Settings);
        if let Some(c) = &self.client {
            c.list_settings();
            c.get_system_prompt();
        }
    }

    pub fn save_setting_choice(&mut self, key: &str, value: &str) {
        for item in &mut self.settings {
            if item.key == key {
                item.value = value.to_owned();
                item.is_default = false;
            }
        }
        if let Some(c) = &self.client {
            c.set_setting(key, Value::String(value.to_owned()));
        }
    }

    pub fn save_system_prompt(&mut self) {
        if let Some(c) = &self.client {
            c.set_system_prompt(&self.system_prompt.text);
        }
    }

    pub fn filtered_sessions(&self) -> Vec<&SessionSummary> {
        let q = self.session_filter.text.trim().to_lowercase();
        self.sessions
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.title.to_lowercase().contains(&q)
                    || s.cwd.to_lowercase().contains(&q)
            })
            .collect()
    }

    pub fn running_jobs_count(&self) -> usize {
        self.jobs.iter().filter(|j| j.running).count()
    }

    pub fn subagents(&self) -> Vec<&JobItem> {
        self.jobs
            .iter()
            .filter(|j| j.kind == "agent" || j.kind == "subagent")
            .collect()
    }

    pub fn toggle_drawer(&mut self, tab: DrawerTab) {
        if self.drawer == Some(tab) {
            self.drawer = None;
        } else {
            self.drawer = Some(tab);
            if let (Some(c), Some(sid)) = (&self.client, &self.active_session_id) {
                c.list_jobs(sid);
            }
        }
    }

    pub fn apply_demo_home(&mut self) {
        self.connected = true;
        self.agent_label = "LiteMiyu 0.1.0".to_owned();
        self.cwd = "/home/shorin/Projects/litemiyu-desktop".to_owned();
        self.active_session_id = None;
        self.sessions = sample_sessions();
        self.presets = sample_presets();
        self.config_options = sample_config_options();
    }

    pub fn apply_demo_chat(&mut self, open_drawer: Option<DrawerTab>, dark: bool) {
        self.apply_demo_home();
        self.dark = dark;
        self.drawer = open_drawer;
        self.active_session_id = Some("s-01".to_owned());
        self.active_session_title = "重构 ACP 客户端与轮次明细视图".to_owned();
        self.has_more_history = true;
        self.session_usage = SessionUsage {
            parts: vec![
                "累计 38.4k".into(),
                "缓存 91%".into(),
                "$0.0342".into(),
            ],
            context_used: 38_420,
            context_window: 200_000,
            compaction_line: Some(80),
            context_state: None,
            total: 38_420,
            input: 32_100,
            output: 6_320,
            cache_read: 29_200,
            cache_write: 2_900,
            compactions: 1,
            cache_breaks: 0,
            cost: Some("$0.0342".into()),
        };
        self.timeline = vec![
            TimelineItem::User {
                text: "帮我检查一下 `litemiyu acp` 的用量明细协议，并实现客户端解析。".into(),
            },
            TimelineItem::Thought {
                text: "先读取 src/head/acp/phone/usage.rs，确认 _meta.litemiyu.session 与 turn 的字段名，然后设计强类型结构体并补充单测。".into(),
                expanded: false,
            },
            TimelineItem::Tool(ToolCallState {
                id: "tc-1".into(),
                name: "view".into(),
                title: "查看 src/head/acp/phone/usage.rs".into(),
                kind: "read".into(),
                status: ToolStatus::Completed,
                raw_input: "{\"path\": \"src/head/acp/phone/usage.rs\"}".into(),
                output: "已读取 135 行：session 含 context/total/input/output/cacheRead/cost；turn 含 parts/startedAt/model/seconds/tokensPerSecond。".into(),
                expanded: false,
            }),
            TimelineItem::Assistant {
                text: "已经核对完 `usage_update` 协议并写好解析器：\n\n- **单轮明细 (`_meta.litemiyu.turn`)**：包含开始时间、模型、耗时、输入/输出/缓存读写和生成速率。\n- **会话累计 (`_meta.litemiyu.session`)**：包含上下文窗口占比、自动压缩触发线、累计费用与压缩次数。\n\n```rust\npub fn parse_session_usage(update: &Value) -> (SessionUsage, Option<TurnUsage>) {\n    // 优先读取 _meta.litemiyu 扩展明细，缺省回退标准 ACP 字段\n    let lm = update.get(\"_meta\").and_then(|m| m.get(\"litemiyu\"));\n    (usage, turn)\n}\n```".into(),
            },
            TimelineItem::TurnDetail {
                usage: TurnUsage {
                    parts: vec![
                        "13:22".into(),
                        "deepseek-v4.1".into(),
                        "2.6s".into(),
                        "↑4.2k ↓680".into(),
                        "缓存 92%".into(),
                    ],
                    started_at: "13:22:10".into(),
                    model: "deepseek-v4.1".into(),
                    seconds: 2.6,
                    input: 4200,
                    output: 680,
                    cache_read: 3860,
                    cache_write: 340,
                    tokens_per_second: 162,
                    error: None,
                },
                expanded: true,
            },
        ];
        self.jobs = vec![
            JobItem {
                id: "ag-1".into(),
                kind: "agent".into(),
                title: "审查 ACP 边缘断连与重试逻辑".into(),
                status: "running".into(),
                running: true,
                activity: "正在检查 src/acp/mod.rs 的 EOF 处理…".into(),
            },
            JobItem {
                id: "jb-2".into(),
                kind: "command".into(),
                title: "cargo test --all-targets".into(),
                status: "completed".into(),
                running: false,
                activity: "14 passed; 0 failed (0.18s)".into(),
            },
        ];
        self.selected_agent_job = Some("ag-1".into());
        self.agent_streams.insert(
            "ag-1".into(),
            "已确认读线程在 EOF 时会发送 Disconnected 并唤醒 UI 线程；正在核对 Drop 退出时的子进程回收。".into(),
        );
    }
}

fn append_user_text(timeline: &mut Vec<TimelineItem>, text: &str) {
    if let Some(TimelineItem::User { text: existing }) = timeline.last_mut() {
        existing.push_str(text);
    } else {
        timeline.push(TimelineItem::User {
            text: text.to_owned(),
        });
    }
}

fn append_thought_text(timeline: &mut Vec<TimelineItem>, text: &str) {
    if let Some(TimelineItem::Thought { text: existing, .. }) = timeline.last_mut() {
        existing.push_str(text);
    } else {
        timeline.push(TimelineItem::Thought {
            text: text.to_owned(),
            expanded: false,
        });
    }
}

fn append_assistant_text(timeline: &mut Vec<TimelineItem>, text: &str) {
    if let Some(TimelineItem::Assistant { text: existing }) = timeline.last_mut() {
        existing.push_str(text);
    } else {
        timeline.push(TimelineItem::Assistant {
            text: text.to_owned(),
        });
    }
}

fn append_history_item(out: &mut Vec<TimelineItem>, item: HistoryItem) {
    match item {
        HistoryItem::User { text } => append_user_text(out, &text),
        HistoryItem::Thought { text } => append_thought_text(out, &text),
        HistoryItem::Assistant { text } => append_assistant_text(out, &text),
        HistoryItem::ToolCall(call) => out.push(TimelineItem::Tool(call)),
        HistoryItem::ToolUpdate { id, status, output } => {
            for existing in out.iter_mut().rev() {
                if let TimelineItem::Tool(c) = existing
                    && c.id == id {
                        c.status = status;
                        if !output.is_empty() {
                            c.output = output;
                        }
                        break;
                    }
            }
        }
        HistoryItem::TurnUsage(usage) => out.push(TimelineItem::TurnDetail {
            usage,
            expanded: false,
        }),
    }
}

fn sample_sessions() -> Vec<SessionSummary> {
    vec![
        SessionSummary {
            session_id: "s-01".into(),
            cwd: "/home/shorin/Projects/litemiyu-desktop".into(),
            title: "重构 ACP 客户端与轮次明细视图".into(),
            updated_at: "刚刚".into(),
            running: true,
            subagents: 1,
        },
        SessionSummary {
            session_id: "s-02".into(),
            cwd: "/home/shorin/Projects/yujian-proto".into(),
            title: "优化 litemiyu TUI 首页极简会话流".into(),
            updated_at: "14m".into(),
            running: false,
            subagents: 0,
        },
        SessionSummary {
            session_id: "s-03".into(),
            cwd: "/home/shorin/Projects/bowu".into(),
            title: "排查 Wayland 图标主题缩放模糊".into(),
            updated_at: "2h".into(),
            running: false,
            subagents: 0,
        },
        SessionSummary {
            session_id: "s-04".into(),
            cwd: "/home/shorin/Documents/github/liuyue-shell".into(),
            title: "流月 Dock 展开动画阻尼微调".into(),
            updated_at: "昨天".into(),
            running: false,
            subagents: 0,
        },
    ]
}

fn sample_presets() -> Vec<PresetItem> {
    vec![
        PresetItem {
            id: "full".into(),
            name: "普通".into(),
            state: "ok".into(),
        },
        PresetItem {
            id: "bare".into(),
            name: "纯对话".into(),
            state: "ok".into(),
        },
    ]
}

fn sample_config_options() -> Vec<ConfigOption> {
    vec![
        ConfigOption {
            id: "model".into(),
            name: "模型".into(),
            current_value: "deepseek-v4.1".into(),
            options: vec![
                ConfigChoice {
                    value: "deepseek-v4.1".into(),
                    name: "DeepSeek V4.1".into(),
                },
                ConfigChoice {
                    value: "claude-opus-5.6".into(),
                    name: "Claude Opus 5.6".into(),
                },
            ],
        },
        ConfigOption {
            id: "thought_level".into(),
            name: "思考".into(),
            current_value: "medium".into(),
            options: vec![
                ConfigChoice {
                    value: "low".into(),
                    name: "低".into(),
                },
                ConfigChoice {
                    value: "medium".into(),
                    name: "中".into(),
                },
                ConfigChoice {
                    value: "high".into(),
                    name: "高".into(),
                },
            ],
        },
    ]
}
