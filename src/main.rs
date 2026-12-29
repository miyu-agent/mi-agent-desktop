#![forbid(unsafe_code)]

mod acp;
mod state;
mod ui;

use rune::{AppSpec, Key, KeyEvent, Tx};

use crate::state::{AppState, DrawerTab, ModalKind};

fn on_key(s: &mut AppState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    if ev.is_command('k') {
        s.palette_input = rune::TextEdit::new("");
        s.modal = if s.modal == Some(ModalKind::CommandPalette) {
            None
        } else {
            Some(ModalKind::CommandPalette)
        };
        return true;
    }
    if ev.is_command('b') {
        s.sidebar_open = !s.sidebar_open;
        return true;
    }
    if ev.is_command('n') {
        s.start_new_session_view();
        return true;
    }
    if matches!(ev.key, Key::Escape) {
        if s.modal.is_some() {
            s.modal = None;
            return true;
        }
        if s.picker_open.is_some() {
            s.picker_open = None;
            return true;
        }
        if s.busy {
            s.cancel_current();
            return true;
        }
    }
    false
}

fn main() {
    let mut spec = AppSpec::new(
        "LiteMiyu · 御剑",
        (1280.0, 820.0),
        AppState::default,
        ui::view,
    );
    spec.min_size = Some((720.0, 520.0));
    spec.setup = Some(|s: &mut AppState, waker| {
        if std::env::args().any(|a| a == "--snap" || a == "--scene") {
            return;
        }
        s.connect(waker);
    });
    spec.poll = Some(|s: &mut AppState, _now, _tx: &mut Tx| s.poll_acp());
    spec.on_key = Some(on_key);
    spec.scenes = &[
        ("home", |s: &mut AppState| s.apply_demo_home()),
        ("chat", |s: &mut AppState| s.apply_demo_chat(None, true)),
        ("drawer", |s: &mut AppState| {
            s.apply_demo_chat(Some(DrawerTab::Usage), true)
        }),
        ("agents", |s: &mut AppState| {
            s.apply_demo_chat(Some(DrawerTab::Subagents), true)
        }),
        ("light", |s: &mut AppState| s.apply_demo_chat(None, false)),
    ];
    rune::run(spec);
}

#[cfg(test)]
mod tests {
    use crate::acp::AcpClient;
    use crate::acp::protocol::{AcpEvent, HistoryItem};
    use crate::state::{AppState, TimelineItem};
    use std::time::{Duration, Instant};

    #[test]
    fn isolated_real_litemiyu_acp_handshake_and_session_lifecycle() {
        let tmp = std::env::temp_dir().join(format!("lm-desktop-test-{}", std::process::id()));
        let cfg = tmp.join(".config");
        let data = tmp.join(".local/share");
        let _ = std::fs::create_dir_all(&cfg);
        let _ = std::fs::create_dir_all(&data);
        let client = AcpClient::spawn_with_env(
            "litemiyu",
            None,
            &[
                ("HOME", tmp.to_str().unwrap()),
                ("XDG_CONFIG_HOME", cfg.to_str().unwrap()),
                ("XDG_DATA_HOME", data.to_str().unwrap()),
            ],
        )
        .expect("spawn litemiyu acp");
        assert!(client.pid() > 0);

        let deadline = Instant::now() + Duration::from_secs(5);
        let mut connected = false;
        while Instant::now() < deadline {
            if let Some(ev) = client.try_recv()
                && let AcpEvent::Connected { agent_name, .. } = ev {
                    assert!(!agent_name.is_empty());
                    connected = true;
                    break;
                }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(connected, "expected Connected event from litemiyu acp");

        client.list_sessions();
        let deadline2 = Instant::now() + Duration::from_secs(5);
        let mut listed = false;
        while Instant::now() < deadline2 {
            if let Some(ev) = client.try_recv()
                && matches!(ev, AcpEvent::SessionsListed(_)) {
                    listed = true;
                    break;
                }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(listed, "expected SessionsListed event from litemiyu acp");
        drop(client);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    #[test]
    fn edge_cases_empty_submit_disconnect_history_prepend_and_filter() {
        let mut st = AppState::default();
        st.apply_demo_home();

        // Empty / whitespace composer submission must be a no-op
        st.composer = rune::TextEdit::new("   \n  ");
        st.submit_composer();
        assert!(!st.busy);
        assert!(st.pending_prompt_after_new.is_none());

        // Case-insensitive session filtering by title and directory
        st.session_filter = rune::TextEdit::new("BOWU");
        assert_eq!(st.filtered_sessions().len(), 1);
        st.session_filter = rune::TextEdit::new("不存在的关键词");
        assert_eq!(st.filtered_sessions().len(), 0);

        // History pagination prepends older turns before current timeline
        st.active_session_id = Some("s-01".into());
        st.timeline.push(TimelineItem::User {
            text: "newer".into(),
        });
        st.apply_event(AcpEvent::SessionHistoryLoaded {
            session_id: "s-01".into(),
            items: vec![
                HistoryItem::User {
                    text: "older".into(),
                },
                HistoryItem::Assistant {
                    text: "older reply".into(),
                },
            ],
            next_cursor: Some("c2".into()),
            has_more: true,
        });
        assert_eq!(st.timeline.len(), 3);
        assert!(matches!(&st.timeline[0], TimelineItem::User { text } if text == "older"));
        assert!(matches!(&st.timeline[2], TimelineItem::User { text } if text == "newer"));

        // Disconnect cleanly clears busy & connected
        st.busy = true;
        st.apply_event(AcpEvent::Disconnected("eof".into()));
        assert!(!st.connected);
        assert!(!st.busy);
        assert!(st.toast.is_some());
    }
}
