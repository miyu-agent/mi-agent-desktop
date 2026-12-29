#![forbid(unsafe_code)]

use serde_json::{Value, json};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionSummary {
    pub session_id: String,
    pub cwd: String,
    pub title: String,
    pub updated_at: String,
    pub running: bool,
    pub subagents: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigChoice {
    pub value: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigOption {
    pub id: String,
    pub name: String,
    pub current_value: String,
    pub options: Vec<ConfigChoice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PresetItem {
    pub id: String,
    pub name: String,
    pub state: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TurnUsage {
    pub parts: Vec<String>,
    pub started_at: String,
    pub model: String,
    pub seconds: f64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub tokens_per_second: u64,
    pub error: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SessionUsage {
    pub parts: Vec<String>,
    pub context_used: u64,
    pub context_window: u64,
    pub compaction_line: Option<u64>,
    pub context_state: Option<String>,
    pub total: u64,
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub compactions: u64,
    pub cache_breaks: u64,
    pub cost: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolStatus {
    InProgress,
    Completed,
    Failed,
}

impl ToolStatus {
    pub fn from_str(s: &str) -> Self {
        match s {
            "completed" => Self::Completed,
            "failed" => Self::Failed,
            _ => Self::InProgress,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCallState {
    pub id: String,
    pub name: String,
    pub title: String,
    pub kind: String,
    pub status: ToolStatus,
    pub raw_input: String,
    pub output: String,
    pub expanded: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JobItem {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub status: String,
    pub running: bool,
    pub activity: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoopState {
    pub summary: String,
    pub running: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingChoice {
    pub value: String,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingItem {
    pub key: String,
    pub group: String,
    pub group_label: String,
    pub label: String,
    pub help: String,
    pub kind: String,
    pub value: String,
    pub is_default: bool,
    pub choices: Vec<SettingChoice>,
}

#[derive(Clone, Debug)]
pub enum HistoryItem {
    User { text: String },
    Thought { text: String },
    Assistant { text: String },
    ToolCall(ToolCallState),
    ToolUpdate { id: String, status: ToolStatus, output: String },
    TurnUsage(TurnUsage),
}

#[derive(Clone, Debug)]
pub enum AcpEvent {
    Connected {
        agent_name: String,
        agent_version: String,
        supports_history: bool,
        supports_images: bool,
    },
    SessionsListed(Vec<SessionSummary>),
    SessionOpened {
        session_id: String,
        cwd: String,
        config_options: Vec<ConfigOption>,
        history_cursor: Option<String>,
        has_more_history: bool,
        preset_name: Option<String>,
    },
    SessionHistoryLoaded {
        session_id: String,
        items: Vec<HistoryItem>,
        next_cursor: Option<String>,
        has_more: bool,
    },
    UserMessageChunk {
        session_id: String,
        text: String,
    },
    AgentThoughtChunk {
        session_id: String,
        text: String,
    },
    AgentTextChunk {
        session_id: String,
        text: String,
    },
    ToolCallStarted {
        session_id: String,
        call: ToolCallState,
    },
    ToolCallUpdated {
        session_id: String,
        id: String,
        status: ToolStatus,
        title: Option<String>,
        output: Option<String>,
        raw_input: Option<String>,
    },
    UsageUpdated {
        session_id: String,
        session: SessionUsage,
        turn: Option<TurnUsage>,
    },
    PromptFinished {
        session_id: String,
        stop_reason: String,
    },
    ConfigOptionsUpdated {
        session_id: String,
        options: Vec<ConfigOption>,
    },
    PresetsListed(Vec<PresetItem>),
    SessionPresetChanged {
        session_id: String,
        #[allow(dead_code)]
        preset_id: String,
        preset_name: String,
        #[allow(dead_code)]
        state: String,
    },
    JobsUpdated {
        session_id: String,
        jobs: Vec<JobItem>,
    },
    AgentViewChunk {
        session_id: String,
        job_id: String,
        text: String,
    },
    LoopUpdated {
        session_id: String,
        loop_state: Option<LoopState>,
    },
    SettingsListed(Vec<SettingItem>),
    PromptTextLoaded(String),
    Notice(String),
    Error(String),
    Disconnected(String),
}

pub fn build_request(id: u64, method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "method": method,
        "params": params,
    })
    .to_string()
}

pub fn build_notification(method: &str, params: Value) -> String {
    json!({
        "jsonrpc": "2.0",
        "method": method,
        "params": params,
    })
    .to_string()
}

pub fn parse_sessions(result: &Value) -> Vec<SessionSummary> {
    let Some(arr) = result.get("sessions").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let session_id = item.get("sessionId")?.as_str()?.to_owned();
            let cwd = item.get("cwd").and_then(Value::as_str).unwrap_or("").to_owned();
            let title = item
                .get("title")
                .and_then(Value::as_str)
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("未命名会话")
                .to_owned();
            let updated_at = item
                .get("updatedAt")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let meta = item.get("_meta").and_then(|m| m.get("litemiyu"));
            let running = meta
                .and_then(|m| m.get("running").and_then(Value::as_bool))
                .or_else(|| {
                    meta.and_then(|m| m.get("status").and_then(Value::as_str))
                        .map(|s| s == "running" || s == "busy")
                })
                .unwrap_or(false);
            let subagents = meta
                .and_then(|m| m.get("agents").or_else(|| m.get("subagents")))
                .and_then(Value::as_u64)
                .unwrap_or(0) as u32;
            Some(SessionSummary {
                session_id,
                cwd,
                title,
                updated_at,
                running,
                subagents,
            })
        })
        .collect()
}

pub fn parse_config_options(val: &Value) -> Vec<ConfigOption> {
    let Some(arr) = val.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|opt| {
            let id = opt.get("id")?.as_str()?.to_owned();
            let name = opt.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            let current_value = opt
                .get("currentValue")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let mut choices = Vec::new();
            if let Some(opts) = opt.get("options").and_then(Value::as_array) {
                for entry in opts {
                    if let Some(group_opts) = entry.get("options").and_then(Value::as_array) {
                        for item in group_opts {
                            if let Some(v) = item.get("value").and_then(Value::as_str) {
                                let label = item.get("name").and_then(Value::as_str).unwrap_or(v);
                                choices.push(ConfigChoice {
                                    value: v.to_owned(),
                                    name: label.to_owned(),
                                });
                            }
                        }
                    } else if let Some(v) = entry.get("value").and_then(Value::as_str) {
                        let label = entry.get("name").and_then(Value::as_str).unwrap_or(v);
                        choices.push(ConfigChoice {
                            value: v.to_owned(),
                            name: label.to_owned(),
                        });
                    }
                }
            }
            Some(ConfigOption {
                id,
                name,
                current_value,
                options: choices,
            })
        })
        .collect()
}

pub fn parse_turn_usage(v: &Value) -> TurnUsage {
    let parts = v
        .get("parts")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let started_at = v
        .get("startedAt")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let model = v
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let seconds = v.get("seconds").and_then(Value::as_f64).unwrap_or(0.0);
    let input = v.get("input").and_then(Value::as_u64).unwrap_or(0);
    let output = v.get("output").and_then(Value::as_u64).unwrap_or(0);
    let cache_read = v.get("cacheRead").and_then(Value::as_u64).unwrap_or(0);
    let cache_write = v.get("cacheWrite").and_then(Value::as_u64).unwrap_or(0);
    let tokens_per_second = v
        .get("tokensPerSecond")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let error = v
        .get("error")
        .and_then(|e| {
            e.as_str()
                .map(ToOwned::to_owned)
                .or_else(|| e.get("message").and_then(Value::as_str).map(ToOwned::to_owned))
        });
    TurnUsage {
        parts,
        started_at,
        model,
        seconds,
        input,
        output,
        cache_read,
        cache_write,
        tokens_per_second,
        error,
    }
}

pub fn parse_session_usage(update: &Value) -> (SessionUsage, Option<TurnUsage>) {
    let used_top = update.get("used").and_then(Value::as_u64).unwrap_or(0);
    let size_top = update.get("size").and_then(Value::as_u64).unwrap_or(0);
    let cost_top = update.get("cost").and_then(|c| {
        let amt = c.get("amount").and_then(Value::as_f64)?;
        let cur = c.get("currency").and_then(Value::as_str).unwrap_or("USD");
        Some(format!("{amt:.4} {cur}"))
    });

    let lm = update.get("_meta").and_then(|m| m.get("litemiyu"));
    let sess = lm.and_then(|m| m.get("session"));
    // In paginated history, `turn` can be an integer turn index instead of an object.
    let turn = lm
        .and_then(|m| m.get("turn"))
        .filter(|v| v.is_object())
        .map(parse_turn_usage);

    let mut usage = SessionUsage {
        context_used: used_top,
        context_window: size_top,
        cost: cost_top,
        ..SessionUsage::default()
    };

    if let Some(s) = sess {
        usage.parts = s
            .get("parts")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(Value::as_str)
                    .map(ToOwned::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        if let Some(ctx) = s.get("context") {
            if let Some(u) = ctx.get("used").and_then(Value::as_u64) {
                usage.context_used = u;
            }
            if let Some(w) = ctx.get("window").and_then(Value::as_u64) {
                usage.context_window = w;
            }
            usage.compaction_line = ctx.get("compactionLine").and_then(Value::as_u64);
            usage.context_state = ctx.get("state").and_then(Value::as_str).map(ToOwned::to_owned);
        }
        usage.total = s.get("total").and_then(Value::as_u64).unwrap_or(0);
        usage.input = s.get("input").and_then(Value::as_u64).unwrap_or(0);
        usage.output = s.get("output").and_then(Value::as_u64).unwrap_or(0);
        usage.cache_read = s.get("cacheRead").and_then(Value::as_u64).unwrap_or(0);
        usage.cache_write = s.get("cacheWrite").and_then(Value::as_u64).unwrap_or(0);
        usage.compactions = s.get("compactions").and_then(Value::as_u64).unwrap_or(0);
        usage.cache_breaks = s.get("cacheBreaks").and_then(Value::as_u64).unwrap_or(0);
        if let Some(c) = s.get("cost").and_then(Value::as_str)
            && !c.is_empty() {
                usage.cost = Some(c.to_owned());
            }
    }

    (usage, turn)
}

pub fn extract_tool_output(update: &Value) -> Option<String> {
    if let Some(content) = update.get("content").and_then(Value::as_array) {
        let mut buf = String::new();
        for item in content {
            if let Some(t) = item
                .get("content")
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
                .or_else(|| item.get("text").and_then(Value::as_str))
            {
                if !buf.is_empty() {
                    buf.push('\n');
                }
                buf.push_str(t);
            }
        }
        if !buf.is_empty() {
            return Some(buf);
        }
    }
    if let Some(raw) = update.get("rawOutput") {
        if let Some(s) = raw.as_str() {
            return Some(s.to_owned());
        }
        if !raw.is_null() {
            return Some(raw.to_string());
        }
    }
    None
}

pub fn parse_jobs(val: &Value) -> Vec<JobItem> {
    let Some(arr) = val
        .get("jobs")
        .or_else(|| val.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|j| {
            let id = j
                .get("job")
                .or_else(|| j.get("id"))
                .and_then(Value::as_str)?
                .to_owned();
            let kind = j
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("job")
                .to_owned();
            let title = j
                .get("title")
                .or_else(|| j.get("command"))
                .and_then(Value::as_str)
                .unwrap_or(&id)
                .to_owned();
            let status = j
                .get("status")
                .or_else(|| j.get("state"))
                .and_then(Value::as_str)
                .unwrap_or("running")
                .to_owned();
            let running = status == "running" || status == "in_progress" || status == "active";
            let activity = j
                .get("activity")
                .and_then(Value::as_str)
                .or_else(|| j.get("summary").and_then(Value::as_str))
                .unwrap_or("")
                .to_owned();
            Some(JobItem {
                id,
                kind,
                title,
                status,
                running,
                activity,
            })
        })
        .collect()
}

pub fn parse_presets(val: &Value) -> Vec<PresetItem> {
    let Some(arr) = val.get("presets").and_then(Value::as_array) else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|p| {
            let id = p.get("id")?.as_str()?.to_owned();
            let name = p.get("name").and_then(Value::as_str).unwrap_or(&id).to_owned();
            let state = p
                .get("state")
                .and_then(Value::as_str)
                .unwrap_or("ok")
                .to_owned();
            Some(PresetItem { id, name, state })
        })
        .collect()
}

pub fn parse_settings(val: &Value) -> Vec<SettingItem> {
    let Some(arr) = val
        .get("settings")
        .or_else(|| val.get("items"))
        .and_then(Value::as_array)
    else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|s| {
            let key = s.get("key")?.as_str()?.to_owned();
            let group = s.get("group").and_then(Value::as_str).unwrap_or("").to_owned();
            let group_label = s
                .get("groupLabel")
                .and_then(Value::as_str)
                .unwrap_or(&group)
                .to_owned();
            let label = s.get("label").and_then(Value::as_str).unwrap_or(&key).to_owned();
            let help = s.get("help").and_then(Value::as_str).unwrap_or("").to_owned();
            let kind = s.get("kind").and_then(Value::as_str).unwrap_or("text").to_owned();
            let value = match s.get("value") {
                Some(Value::String(st)) => st.clone(),
                Some(Value::Number(n)) => n.to_string(),
                Some(Value::Bool(b)) => b.to_string(),
                _ => String::new(),
            };
            let is_default = s.get("isDefault").and_then(Value::as_bool).unwrap_or(true);
            let choices = s
                .get("choices")
                .and_then(Value::as_array)
                .map(|cs| {
                    cs.iter()
                        .filter_map(|c| {
                            let v = c.get("value")?.as_str()?.to_owned();
                            let l = c.get("label").and_then(Value::as_str).unwrap_or(&v).to_owned();
                            Some(SettingChoice { value: v, label: l })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Some(SettingItem {
                key,
                group,
                group_label,
                label,
                help,
                kind,
                value,
                is_default,
                choices,
            })
        })
        .collect()
}

pub fn parse_notification(method: &str, params: &Value) -> Option<AcpEvent> {
    let session_id = params
        .get("sessionId")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();

    match method {
        "session/update" => {
            let update = params.get("update")?;
            let kind = update.get("sessionUpdate")?.as_str()?;
            match kind {
                "user_message_chunk" => {
                    let text = update
                        .get("content")
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)?
                        .to_owned();
                    Some(AcpEvent::UserMessageChunk { session_id, text })
                }
                "agent_thought_chunk" => {
                    let text = update
                        .get("content")
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)?
                        .to_owned();
                    Some(AcpEvent::AgentThoughtChunk { session_id, text })
                }
                "agent_message_chunk" => {
                    let text = update
                        .get("content")
                        .and_then(|c| c.get("text"))
                        .and_then(Value::as_str)?
                        .to_owned();
                    Some(AcpEvent::AgentTextChunk { session_id, text })
                }
                "tool_call" => {
                    let id = update.get("toolCallId")?.as_str()?.to_owned();
                    let name = update
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or("tool")
                        .to_owned();
                    let title = update
                        .get("title")
                        .and_then(Value::as_str)
                        .unwrap_or(&name)
                        .to_owned();
                    let tool_kind = update
                        .get("kind")
                        .and_then(Value::as_str)
                        .unwrap_or("other")
                        .to_owned();
                    let status = update
                        .get("status")
                        .and_then(Value::as_str)
                        .map(ToolStatus::from_str)
                        .unwrap_or(ToolStatus::InProgress);
                    let raw_input = update
                        .get("rawInput")
                        .map(|v| {
                            if let Some(s) = v.as_str() {
                                s.to_owned()
                            } else {
                                serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
                            }
                        })
                        .unwrap_or_default();
                    let output = extract_tool_output(update).unwrap_or_default();
                    Some(AcpEvent::ToolCallStarted {
                        session_id,
                        call: ToolCallState {
                            id,
                            name,
                            title,
                            kind: tool_kind,
                            status,
                            raw_input,
                            output,
                            expanded: false,
                        },
                    })
                }
                "tool_call_update" => {
                    let id = update.get("toolCallId")?.as_str()?.to_owned();
                    let status = update
                        .get("status")
                        .and_then(Value::as_str)
                        .map(ToolStatus::from_str)
                        .unwrap_or(ToolStatus::Completed);
                    let title = update
                        .get("title")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned);
                    let output = extract_tool_output(update);
                    let raw_input = update.get("rawInput").map(|v| {
                        serde_json::to_string_pretty(v).unwrap_or_else(|_| v.to_string())
                    });
                    Some(AcpEvent::ToolCallUpdated {
                        session_id,
                        id,
                        status,
                        title,
                        output,
                        raw_input,
                    })
                }
                "usage_update" => {
                    let (session, turn) = parse_session_usage(update);
                    Some(AcpEvent::UsageUpdated {
                        session_id,
                        session,
                        turn,
                    })
                }
                "config_option_update" => {
                    let options = update
                        .get("configOptions")
                        .map(parse_config_options)
                        .unwrap_or_default();
                    Some(AcpEvent::ConfigOptionsUpdated {
                        session_id,
                        options,
                    })
                }
                _ => None,
            }
        }
        "_litemiyu/session/jobs" => Some(AcpEvent::JobsUpdated {
            session_id,
            jobs: parse_jobs(params),
        }),
        "_litemiyu/session/loop" => {
            let lp = params.get("loop").filter(|v| !v.is_null()).map(|v| {
                let summary = v
                    .get("words")
                    .or_else(|| v.get("summary"))
                    .and_then(Value::as_str)
                    .unwrap_or("循环运行中")
                    .to_owned();
                LoopState {
                    summary,
                    running: true,
                }
            });
            Some(AcpEvent::LoopUpdated {
                session_id,
                loop_state: lp,
            })
        }
        "_litemiyu/session/preset" | "_litemiyu/session/preset/state" => {
            let p = params.get("preset")?;
            Some(AcpEvent::SessionPresetChanged {
                session_id,
                preset_id: p.get("id").and_then(Value::as_str).unwrap_or("").to_owned(),
                preset_name: p
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                state: p
                    .get("state")
                    .and_then(Value::as_str)
                    .unwrap_or("ok")
                    .to_owned(),
            })
        }
        m if m.starts_with("_litemiyu/session/agents/") => {
            let job_id = params
                .get("job")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let text = params
                .get("update")
                .and_then(|u| u.get("content"))
                .and_then(|c| c.get("text"))
                .and_then(Value::as_str)
                .or_else(|| params.get("text").and_then(Value::as_str))
                .unwrap_or("")
                .to_owned();
            if text.is_empty() {
                None
            } else {
                Some(AcpEvent::AgentViewChunk {
                    session_id,
                    job_id,
                    text,
                })
            }
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usage_update_with_turn_and_session_details() {
        let raw = json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "usage_update",
                "used": 12400,
                "size": 200000,
                "cost": {"amount": 0.0125, "currency": "USD"},
                "_meta": {
                    "litemiyu": {
                        "session": {
                            "parts": ["累计 12.4k", "缓存 88%", "$0.0125"],
                            "context": {"used": 12400, "window": 200000, "compactionLine": 80, "state": null},
                            "total": 12400,
                            "input": 10000,
                            "output": 2400,
                            "cacheRead": 8800,
                            "cacheWrite": 1200,
                            "compactions": 1,
                            "cacheBreaks": 0,
                            "cost": "$0.0125"
                        },
                        "turn": {
                            "parts": ["13:20", "deepseek-v4.1", "2.4s", "↑1.2k ↓420"],
                            "startedAt": "13:20:05",
                            "model": "deepseek-v4.1",
                            "seconds": 2.4,
                            "input": 1200,
                            "output": 420,
                            "cacheRead": 900,
                            "cacheWrite": 0,
                            "tokensPerSecond": 175
                        }
                    }
                }
            }
        });

        let ev = parse_notification("session/update", &raw).expect("usage event");
        match ev {
            AcpEvent::UsageUpdated {
                session_id,
                session,
                turn,
            } => {
                assert_eq!(session_id, "s1");
                assert_eq!(session.context_used, 12400);
                assert_eq!(session.context_window, 200000);
                assert_eq!(session.compaction_line, Some(80));
                assert_eq!(session.cost.as_deref(), Some("$0.0125"));
                let t = turn.expect("turn usage");
                assert_eq!(t.model, "deepseek-v4.1");
                assert_eq!(t.tokens_per_second, 175);
                assert_eq!(t.parts.len(), 4);
            }
            other => panic!("unexpected event: {other:?}"),
        }
    }

    #[test]
    fn parses_tool_call_and_update() {
        let start = json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "tool_call",
                "toolCallId": "tc1",
                "name": "shell",
                "title": "运行 cargo test",
                "kind": "execute",
                "status": "in_progress",
                "rawInput": {"command": "cargo test"}
            }
        });
        let ev = parse_notification("session/update", &start).unwrap();
        match ev {
            AcpEvent::ToolCallStarted { call, .. } => {
                assert_eq!(call.id, "tc1");
                assert_eq!(call.status, ToolStatus::InProgress);
                assert!(call.raw_input.contains("cargo test"));
            }
            _ => panic!("expected ToolCallStarted"),
        }

        let done = json!({
            "sessionId": "s1",
            "update": {
                "sessionUpdate": "tool_call_update",
                "toolCallId": "tc1",
                "status": "completed",
                "content": [{"type": "content", "content": {"type": "text", "text": "ok 12 passed"}}]
            }
        });
        let ev2 = parse_notification("session/update", &done).unwrap();
        match ev2 {
            AcpEvent::ToolCallUpdated { id, status, output, .. } => {
                assert_eq!(id, "tc1");
                assert_eq!(status, ToolStatus::Completed);
                assert_eq!(output.as_deref(), Some("ok 12 passed"));
            }
            _ => panic!("expected ToolCallUpdated"),
        }
    }
}
