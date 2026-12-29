#![allow(dead_code)]
#![forbid(unsafe_code)]

pub mod protocol;

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

pub type Waker = Arc<dyn Fn() + Send + Sync>;
use serde_json::{Value, json};

use protocol::{
    AcpEvent, HistoryItem, build_notification, build_request, parse_config_options, parse_jobs,
    parse_notification, parse_presets, parse_sessions, parse_settings,
};

#[derive(Clone, Debug)]
enum PendingKind {
    Initialize,
    ListSessions,
    OpenSession { cwd: String, requested_id: Option<String> },
    LoadHistory { session_id: String },
    Prompt { session_id: String },
    ListPresets,
    ListJobs { session_id: String },
    ListSettings,
    GetPrompt,
    SimpleNotice { ok_msg: String },
}

pub struct AcpClient {
    child: Mutex<Option<Child>>,
    #[allow(dead_code)]
    child_pid: u32,
    tx_write: mpsc::Sender<String>,
    rx_events: Mutex<mpsc::Receiver<AcpEvent>>,
    next_id: AtomicU64,
    pending: Arc<Mutex<HashMap<u64, PendingKind>>>,
}

impl AcpClient {
    pub fn spawn(binary: &str, waker: Option<Waker>) -> Result<Self, String> {
        Self::spawn_with_env(binary, waker, &[])
    }

    pub fn spawn_with_env(
        binary: &str,
        waker: Option<Waker>,
        envs: &[(&str, &str)],
    ) -> Result<Self, String> {
        let mut cmd = Command::new(binary);
        cmd.arg("acp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in envs {
            cmd.env(k, v);
        }

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("无法启动 `{binary} acp`: {e}"))?;
        let child_pid = child.id();
        let mut stdin = child
            .stdin
            .take()
            .ok_or_else(|| "无法打开 ACP 子进程 stdin".to_owned())?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| "无法打开 ACP 子进程 stdout".to_owned())?;

        let (tx_write, rx_write) = mpsc::channel::<String>();
        let (tx_events, rx_events) = mpsc::channel::<AcpEvent>();
        let pending = Arc::new(Mutex::new(HashMap::<u64, PendingKind>::new()));

        thread::Builder::new()
            .name("acp-writer".into())
            .spawn(move || {
                while let Ok(line) = rx_write.recv() {
                    if writeln!(stdin, "{line}").is_err() || stdin.flush().is_err() {
                        break;
                    }
                }
            })
            .map_err(|e| format!("启动写入线程失败: {e}"))?;

        let pending_reader = Arc::clone(&pending);
        thread::Builder::new()
            .name("acp-reader".into())
            .spawn(move || {
                let reader = BufReader::new(stdout);
                for line_res in reader.lines() {
                    let Ok(line) = line_res else { break };
                    let trimmed = line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let Ok(val) = serde_json::from_str::<Value>(trimmed) else {
                        continue;
                    };
                    if let Some(ev) = handle_incoming(&val, &pending_reader) {
                        let _ = tx_events.send(ev);
                        if let Some(w) = &waker {
                            w();
                        }
                    }
                }
                let _ = tx_events.send(AcpEvent::Disconnected(
                    "litemiyu acp 连接已断开".to_owned(),
                ));
                if let Some(w) = &waker {
                    w();
                }
            })
            .map_err(|e| format!("启动读取线程失败: {e}"))?;

        let client = Self {
            child: Mutex::new(Some(child)),
            child_pid,
            tx_write,
            rx_events: Mutex::new(rx_events),
            next_id: AtomicU64::new(1),
            pending,
        };
        client.initialize();
        Ok(client)
    }

    #[allow(dead_code)]
    pub fn pid(&self) -> u32 {
        self.child_pid
    }

    pub fn try_recv(&self) -> Option<AcpEvent> {
        self.rx_events.lock().ok().and_then(|rx| rx.try_recv().ok())
    }

    fn send_req(&self, method: &str, params: Value, kind: PendingKind) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, kind);
        }
        let line = build_request(id, method, params);
        let _ = self.tx_write.send(line);
    }

    pub fn initialize(&self) {
        self.send_req(
            "initialize",
            json!({
                "protocolVersion": 1,
                "clientInfo": {
                    "name": "litemiyu-desktop",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "clientCapabilities": {
                    "_meta": {
                        "litemiyu": {
                            "shows": ["notices", "compaction"]
                        }
                    }
                }
            }),
            PendingKind::Initialize,
        );
    }

    pub fn list_sessions(&self) {
        self.send_req("session/list", json!({}), PendingKind::ListSessions);
    }

    pub fn list_presets(&self) {
        self.send_req("_litemiyu/presets/list", json!({}), PendingKind::ListPresets);
    }

    pub fn new_session(&self, cwd: &str) {
        self.send_req(
            "session/new",
            json!({ "cwd": cwd, "mcpServers": [] }),
            PendingKind::OpenSession {
                cwd: cwd.to_owned(),
                requested_id: None,
            },
        );
    }

    pub fn load_session(&self, session_id: &str, cwd: &str, turns: u64) {
        self.send_req(
            "session/load",
            json!({
                "sessionId": session_id,
                "cwd": cwd,
                "mcpServers": [],
                "_meta": {
                    "litemiyu": {
                        "replay": { "turns": turns }
                    }
                }
            }),
            PendingKind::OpenSession {
                cwd: cwd.to_owned(),
                requested_id: Some(session_id.to_owned()),
            },
        );
    }

    pub fn load_history(&self, session_id: &str, cursor: &str, turns: u64) {
        self.send_req(
            "_litemiyu/session/history",
            json!({
                "sessionId": session_id,
                "before": cursor,
                "turns": turns,
            }),
            PendingKind::LoadHistory {
                session_id: session_id.to_owned(),
            },
        );
    }

    pub fn send_prompt(&self, session_id: &str, text: &str, images: &[(String, String)]) {
        let mut blocks = Vec::new();
        if !text.is_empty() {
            blocks.push(json!({ "type": "text", "text": text }));
        }
        for (mime, b64) in images {
            blocks.push(json!({
                "type": "image",
                "mimeType": mime,
                "data": b64,
            }));
        }
        self.send_req(
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": blocks,
            }),
            PendingKind::Prompt {
                session_id: session_id.to_owned(),
            },
        );
    }

    pub fn send_prompt_with_files(&self, session_id: &str, text: &str, files: &[String]) {
        let mut blocks = Vec::new();
        if !text.is_empty() {
            blocks.push(json!({ "type": "text", "text": text }));
        }
        for path in files {
            let p = std::path::Path::new(path);
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or(path.as_str());
            if let Some(mime) = image_mime(p)
                && let Ok(bytes) = std::fs::read(p)
                && bytes.len() <= 20 * 1024 * 1024
            {
                blocks.push(json!({
                    "type": "image",
                    "mimeType": mime,
                    "data": encode_base64(&bytes),
                }));
            } else {
                blocks.push(json!({
                    "type": "resource_link",
                    "uri": format!("file://{path}"),
                    "name": name,
                }));
            }
        }
        self.send_req(
            "session/prompt",
            json!({
                "sessionId": session_id,
                "prompt": blocks,
            }),
            PendingKind::Prompt {
                session_id: session_id.to_owned(),
            },
        );
    }

    pub fn cancel_prompt(&self, session_id: &str) {
        let line = build_notification("session/cancel", json!({ "sessionId": session_id }));
        let _ = self.tx_write.send(line);
    }

    pub fn delete_session(&self, session_id: &str) {
        self.send_req(
            "session/delete",
            json!({ "sessionId": session_id }),
            PendingKind::SimpleNotice {
                ok_msg: "已删除会话".to_owned(),
            },
        );
    }

    pub fn rename_session(&self, session_id: &str, title: &str) {
        self.send_req(
            "_litemiyu/session/rename",
            json!({ "sessionId": session_id, "title": title }),
            PendingKind::SimpleNotice {
                ok_msg: "已重命名会话".to_owned(),
            },
        );
    }

    pub fn undo_turn(&self, session_id: &str) {
        self.send_req(
            "_litemiyu/session/undo",
            json!({ "sessionId": session_id, "turn": null }),
            PendingKind::SimpleNotice {
                ok_msg: "已撤销上一轮".to_owned(),
            },
        );
    }

    pub fn set_config_option(&self, session_id: &str, config_id: &str, value: &str) {
        self.send_req(
            "session/set_config_option",
            json!({
                "sessionId": session_id,
                "configId": config_id,
                "value": value,
            }),
            PendingKind::SimpleNotice {
                ok_msg: format!("已切换 {config_id}"),
            },
        );
    }

    pub fn set_preset(&self, session_id: &str, preset_id: &str) {
        self.send_req(
            "_litemiyu/session/preset",
            json!({
                "sessionId": session_id,
                "preset": preset_id,
            }),
            PendingKind::SimpleNotice {
                ok_msg: format!("已切换预设：{preset_id}"),
            },
        );
    }

    pub fn list_jobs(&self, session_id: &str) {
        self.send_req(
            "_litemiyu/session/jobs/list",
            json!({ "sessionId": session_id }),
            PendingKind::ListJobs {
                session_id: session_id.to_owned(),
            },
        );
    }

    pub fn stop_job(&self, session_id: &str, job_id: &str) {
        self.send_req(
            "_litemiyu/session/jobs/stop",
            json!({ "sessionId": session_id, "job": job_id }),
            PendingKind::SimpleNotice {
                ok_msg: format!("已停止任务 {job_id}"),
            },
        );
    }

    pub fn stop_all(&self, session_id: &str) {
        self.send_req(
            "_litemiyu/session/stop_all",
            json!({ "sessionId": session_id }),
            PendingKind::SimpleNotice {
                ok_msg: "已停止全部任务".to_owned(),
            },
        );
    }

    pub fn view_agent(&self, session_id: &str, job_id: &str) {
        self.send_req(
            "_litemiyu/session/agents/view",
            json!({ "sessionId": session_id, "job": job_id }),
            PendingKind::SimpleNotice {
                ok_msg: format!("正在查看子代理 {job_id}"),
            },
        );
    }

    pub fn say_to_agent(&self, session_id: &str, job_id: &str, text: &str) {
        self.send_req(
            "_litemiyu/session/agents/say",
            json!({
                "sessionId": session_id,
                "job": job_id,
                "prompt": [{ "type": "text", "text": text }],
            }),
            PendingKind::SimpleNotice {
                ok_msg: "已发送消息给子代理".to_owned(),
            },
        );
    }

    pub fn stop_loop(&self, session_id: &str) {
        self.send_req(
            "_litemiyu/session/loop/stop",
            json!({ "sessionId": session_id }),
            PendingKind::SimpleNotice {
                ok_msg: "已停止循环".to_owned(),
            },
        );
    }

    pub fn list_settings(&self) {
        self.send_req("_litemiyu/settings/list", json!({}), PendingKind::ListSettings);
    }

    pub fn set_setting(&self, key: &str, value: Value) {
        self.send_req(
            "_litemiyu/settings/set",
            json!({ "key": key, "value": value }),
            PendingKind::SimpleNotice {
                ok_msg: format!("已保存设置 {key}"),
            },
        );
    }

    pub fn get_system_prompt(&self) {
        self.send_req("_litemiyu/prompt/get", json!({}), PendingKind::GetPrompt);
    }

    pub fn set_system_prompt(&self, text: &str) {
        self.send_req(
            "_litemiyu/prompt/set",
            json!({ "text": text }),
            PendingKind::SimpleNotice {
                ok_msg: "已保存系统提示词".to_owned(),
            },
        );
    }
}

impl Drop for AcpClient {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
    }
}

fn image_mime(path: &std::path::Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

fn encode_base64(input: &[u8]) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

fn handle_incoming(
    val: &Value,
    pending: &Arc<Mutex<HashMap<u64, PendingKind>>>,
) -> Option<AcpEvent> {
    if let Some(method) = val.get("method").and_then(Value::as_str) {
        let params = val.get("params").unwrap_or(&Value::Null);
        return parse_notification(method, params);
    }

    let id = val.get("id").and_then(Value::as_u64)?;
    let kind = pending.lock().ok()?.remove(&id)?;

    if let Some(err) = val.get("error") {
        let msg = err
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("ACP 请求失败")
            .to_owned();
        return Some(AcpEvent::Error(msg));
    }

    let result = val.get("result").unwrap_or(&Value::Null);
    match kind {
        PendingKind::Initialize => {
            let info = result.get("agentInfo");
            let agent_name = info
                .and_then(|i| i.get("title").or_else(|| i.get("name")))
                .and_then(Value::as_str)
                .unwrap_or("LiteMiyu")
                .to_owned();
            let agent_version = info
                .and_then(|i| i.get("version"))
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            let caps = result.get("agentCapabilities");
            let supports_history = caps
                .and_then(|c| c.get("_meta"))
                .and_then(|m| m.get("litemiyu"))
                .and_then(|l| l.get("history"))
                .is_some();
            let supports_images = caps
                .and_then(|c| c.get("promptCapabilities"))
                .and_then(|p| p.get("image"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            Some(AcpEvent::Connected {
                agent_name,
                agent_version,
                supports_history,
                supports_images,
            })
        }
        PendingKind::ListSessions => Some(AcpEvent::SessionsListed(parse_sessions(result))),
        PendingKind::OpenSession { cwd, requested_id } => {
            let session_id = result
                .get("sessionId")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned)
                .or(requested_id)
                .unwrap_or_default();
            let config_options = result
                .get("configOptions")
                .map(parse_config_options)
                .unwrap_or_default();
            let lm = result.get("_meta").and_then(|m| m.get("litemiyu"));
            let hist = lm.and_then(|l| l.get("history"));
            let history_cursor = hist
                .and_then(|h| h.get("before").or_else(|| h.get("older")))
                .or_else(|| lm.and_then(|l| l.get("older").or_else(|| l.get("before"))))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let has_more_history = hist
                .and_then(|h| h.get("more").or_else(|| h.get("hasMore")))
                .or_else(|| lm.and_then(|l| l.get("hasMore").or_else(|| l.get("more"))))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let preset_name = lm
                .and_then(|l| l.get("preset"))
                .and_then(|p| p.get("name").or_else(|| p.get("id")))
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToOwned::to_owned);
            Some(AcpEvent::SessionOpened {
                session_id,
                cwd,
                config_options,
                history_cursor,
                has_more_history,
                preset_name,
            })
        }
        PendingKind::LoadHistory { session_id } => {
            let hist = result.get("history").unwrap_or(result);
            let next_cursor = hist
                .get("before")
                .or_else(|| hist.get("older"))
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let has_more = hist
                .get("more")
                .or_else(|| hist.get("hasMore"))
                .and_then(Value::as_bool)
                .unwrap_or(false);
            let mut items = Vec::new();
            if let Some(updates) = result.get("updates").and_then(Value::as_array) {
                for u in updates {
                    let wrapped = json!({ "sessionId": session_id, "update": u });
                    if let Some(ev) = parse_notification("session/update", &wrapped) {
                        match ev {
                            AcpEvent::UserMessageChunk { text, .. } => {
                                items.push(HistoryItem::User { text })
                            }
                            AcpEvent::AgentThoughtChunk { text, .. } => {
                                items.push(HistoryItem::Thought { text })
                            }
                            AcpEvent::AgentTextChunk { text, .. } => {
                                items.push(HistoryItem::Assistant { text })
                            }
                            AcpEvent::ToolCallStarted { call, .. } => {
                                items.push(HistoryItem::ToolCall(call))
                            }
                            AcpEvent::ToolCallUpdated {
                                id,
                                status,
                                output,
                                ..
                            } => items.push(HistoryItem::ToolUpdate {
                                id,
                                status,
                                output: output.unwrap_or_default(),
                            }),
                            AcpEvent::UsageUpdated {
                                turn: Some(t), ..
                            } => items.push(HistoryItem::TurnUsage(t)),
                            _ => {}
                        }
                    }
                }
            }
            Some(AcpEvent::SessionHistoryLoaded {
                session_id,
                items,
                next_cursor,
                has_more,
            })
        }
        PendingKind::Prompt { session_id } => {
            let stop_reason = result
                .get("stopReason")
                .and_then(Value::as_str)
                .unwrap_or("end_turn")
                .to_owned();
            Some(AcpEvent::PromptFinished {
                session_id,
                stop_reason,
            })
        }
        PendingKind::ListPresets => Some(AcpEvent::PresetsListed(parse_presets(result))),
        PendingKind::ListJobs { session_id } => Some(AcpEvent::JobsUpdated {
            session_id,
            jobs: parse_jobs(result),
        }),
        PendingKind::ListSettings => Some(AcpEvent::SettingsListed(parse_settings(result))),
        PendingKind::GetPrompt => {
            let text = result
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            Some(AcpEvent::PromptTextLoaded(text))
        }
        PendingKind::SimpleNotice { ok_msg } => Some(AcpEvent::Notice(ok_msg)),
    }
}
