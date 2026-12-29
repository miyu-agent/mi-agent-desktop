#![forbid(unsafe_code)]

use rune::{El, ScrollSpec, col, el, row, text, text_input};

use crate::state::{AppState, DrawerTab};
use crate::ui::theme::{Palette, typo};

pub fn format_tokens(n: u64) -> String {
    if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}k", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

pub fn render_drawer(s: &AppState, active: DrawerTab, p: Palette) -> El {
    let tab_btn = |label: &'static str, tab: DrawerTab| {
        let is_on = active == tab;
        el()
            .px(10.0)
            .py(6.0)
            .radius(6.0)
            .fill(if is_on { p.accent_soft } else { p.sidebar })
            .hover(p.surface_hover)
            .child(
                text(label)
                    .font(typo::CAPTION)
                    .color(if is_on { p.accent_text } else { p.text_muted }),
            )
            .on_press(move |st: &mut AppState| st.drawer = Some(tab))
    };

    let header = row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .gap(6.0)
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(tab_btn("明细", DrawerTab::Usage))
        .child(tab_btn("子代理", DrawerTab::Subagents))
        .child(tab_btn("任务", DrawerTab::Jobs))
        .child(el().grow(1.0))
        .child(
            el()
                .px(6.0)
                .py(2.0)
                .radius(5.0)
                .hover(p.surface_hover)
                .child(text("×").font(typo::LABEL).color(p.text_muted))
                .on_press(|st: &mut AppState| st.drawer = None),
        );

    let body = match active {
        DrawerTab::Usage => render_usage_tab(s, p),
        DrawerTab::Subagents => render_subagents_tab(s, p),
        DrawerTab::Jobs => render_jobs_tab(s, p),
    };

    col()
        .key("right-drawer")
        .w(328.0)
        .h_full()
        .fill(p.sidebar)
        .border_sides([0.0, 0.0, 0.0, 1.0], p.border)
        .child(header)
        .child(
            col()
                .w_full()
                .grow(1.0)
                .shrink()
                .padding(14.0)
                .scroll(ScrollSpec { stick_bottom: false })
                .child(body),
        )
}

fn kv_row(k: &str, v: String, p: Palette) -> El {
    row()
        .w_full()
        .py(5.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], p.border)
        .child(text(k).font(typo::CAPTION).color(p.text_muted).grow(1.0))
        .child(text(v).font(typo::CAPTION.mono()).color(p.text))
}

fn render_usage_tab(s: &AppState, p: Palette) -> El {
    let u = &s.session_usage;
    let pct = if u.context_window > 0 {
        ((u.context_used as f64 / u.context_window as f64) * 100.0).min(100.0)
    } else {
        0.0
    };
    let bar_w = (260.0 * (pct as f32 / 100.0)).clamp(2.0, 260.0);
    let cache_rate = if u.input > 0 {
        format!("{:.0}%", (u.cache_read as f64 / u.input as f64) * 100.0)
    } else {
        "—".to_owned()
    };

    let ctx_card = col()
        .w_full()
        .padding(12.0)
        .gap(8.0)
        .radius(8.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(
            row()
                .w_full()
                .child(text("上下文窗口").font(typo::LABEL).color(p.text).grow(1.0))
                .child(
                    text(format!("{pct:.1}%"))
                        .font(typo::CAPTION.mono())
                        .color(p.accent),
                ),
        )
        .child(
            el()
                .w(260.0)
                .h(6.0)
                .radius(3.0)
                .fill(p.code_bg)
                .child(el().w(bar_w).h(6.0).radius(3.0).fill(p.accent)),
        )
        .child(
            text(format!(
                "{} / {}",
                format_tokens(u.context_used),
                if u.context_window > 0 {
                    format_tokens(u.context_window)
                } else {
                    "未知".to_owned()
                }
            ))
            .font(typo::CAPTION.mono())
            .color(p.text_muted),
        );

    let metrics = col()
        .w_full()
        .padding(12.0)
        .gap(2.0)
        .radius(8.0)
        .fill(p.surface)
        .border(1.0, p.border)
        .child(text("会话累计明细").font(typo::LABEL).color(p.text).pb(6.0))
        .child(kv_row("总计 Token", format_tokens(u.total), p))
        .child(kv_row("输入 Token", format_tokens(u.input), p))
        .child(kv_row("输出 Token", format_tokens(u.output), p))
        .child(kv_row("缓存命中", format!("{} ({cache_rate})", format_tokens(u.cache_read)), p))
        .child(kv_row("缓存写入", format_tokens(u.cache_write), p))
        .child(kv_row("已压缩次数", u.compactions.to_string(), p))
        .child(kv_row("缓存中断", u.cache_breaks.to_string(), p))
        .child(kv_row(
            "累计费用",
            u.cost.clone().unwrap_or_else(|| "—".to_owned()),
            p,
        ));

    col().w_full().gap(12.0).child(ctx_card).child(metrics)
}

fn render_subagents_tab(s: &AppState, p: Palette) -> El {
    let agents = s.subagents();
    if agents.is_empty() {
        return col().w_full().py(32.0).center().child(
            text("当前会话没有子代理")
                .font(typo::CAPTION)
                .color(p.text_dim),
        );
    }

    let mut list = col().w_full().gap(8.0);
    for a in agents {
        let is_sel = s.selected_agent_job.as_deref() == Some(a.id.as_str());
        let jid = a.id.clone();
        let stop_id = a.id.clone();
        let card = el()
            .w_full()
            .padding(10.0)
            .radius(8.0)
            .fill(if is_sel { p.accent_soft } else { p.surface })
            .border(1.0, if is_sel { p.accent } else { p.border })
            .child(
                col()
                    .w_full()
                    .gap(4.0)
                    .child(
                        row()
                            .w_full()
                            .gap(6.0)
                            .center_y()
                            .child(
                                text(if a.running { "●" } else { "○" })
                                    .font(typo::CAPTION)
                                    .color(if a.running { p.success } else { p.text_dim }),
                            )
                            .child(text(a.title.clone()).font(typo::LABEL).color(p.text).grow(1.0))
                            .child(
                                el()
                                    .px(6.0)
                                    .py(2.0)
                                    .radius(4.0)
                                    .fill(p.elevated)
                                    .child(text("停止").font(typo::CAPTION).color(p.danger))
                                    .on_press(move |st: &mut AppState| {
                                        if let (Some(c), Some(sid)) =
                                            (&st.client, &st.active_session_id)
                                        {
                                            c.stop_job(sid, &stop_id);
                                        }
                                    }),
                            ),
                    )
                    .child(
                        text(if a.activity.is_empty() {
                            a.status.clone()
                        } else {
                            a.activity.clone()
                        })
                        .font(typo::CAPTION)
                        .color(p.text_muted),
                    ),
            )
            .on_press(move |st: &mut AppState| {
                st.selected_agent_job = Some(jid.clone());
                if let (Some(c), Some(sid)) = (&st.client, &st.active_session_id) {
                    c.view_agent(sid, &jid);
                }
            });
        list = list.child(card);
    }

    if let Some(sel) = &s.selected_agent_job {
        let stream = s
            .agent_streams
            .get(sel)
            .cloned()
            .unwrap_or_else(|| "等待子代理输出…".to_owned());
        let sel_id = sel.clone();
        let stream_box = col()
            .w_full()
            .padding(10.0)
            .gap(8.0)
            .radius(8.0)
            .fill(p.code_bg)
            .border(1.0, p.border)
            .child(
                text(format!("子代理实时流 ({sel})"))
                    .font(typo::CAPTION)
                    .color(p.text_dim),
            )
            .child(text(stream).font(typo::CAPTION.mono()).color(p.text).w_full())
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(
                        text_input(&s.agent_reply_input, typo::CAPTION)
                            .key("agent-reply")
                            .label("发消息给子代理")
                            .placeholder("发消息给子代理…", p.text_dim)
                            .color(p.text)
                            .grow(1.0)
                            .h(30.0)
                            .px(8.0)
                            .py(6.0)
                            .radius(6.0)
                            .fill(p.surface)
                            .border(1.0, p.border)
                            .on_edit(|st: &mut AppState| &mut st.agent_reply_input),
                    )
                    .child(
                        el()
                            .h(30.0)
                            .px(10.0)
                            .center()
                            .radius(6.0)
                            .fill(p.accent_soft)
                            .child(text("发送").font(typo::CAPTION).color(p.accent_text))
                            .on_press(move |st: &mut AppState| {
                                let msg = st.agent_reply_input.text.trim().to_owned();
                                if !msg.is_empty() {
                                    if let (Some(c), Some(sid)) =
                                        (&st.client, &st.active_session_id)
                                    {
                                        c.say_to_agent(sid, &sel_id, &msg);
                                    }
                                    st.agent_reply_input = rune::TextEdit::new("");
                                }
                            }),
                    ),
            );
        list = list.child(stream_box);
    }

    list
}

fn render_jobs_tab(s: &AppState, p: Palette) -> El {
    let mut root = col().w_full().gap(10.0);

    if let Some(lp) = &s.loop_state {
        root = root.child(
            row()
                .w_full()
                .padding(10.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .center_y()
                .gap(8.0)
                .child(
                    text(format!("循环：{}", lp.summary))
                        .font(typo::CAPTION)
                        .color(p.text)
                        .grow(1.0),
                )
                .child(
                    el()
                        .px(8.0)
                        .py(4.0)
                        .radius(5.0)
                        .fill(p.elevated)
                        .child(text("停止循环").font(typo::CAPTION).color(p.danger))
                        .on_press(|st: &mut AppState| {
                            if let (Some(c), Some(sid)) = (&st.client, &st.active_session_id) {
                                c.stop_loop(sid);
                            }
                        }),
                ),
        );
    }

    if s.jobs.is_empty() {
        return root.child(
            col().w_full().py(32.0).center().child(
                text("暂无后台任务")
                    .font(typo::CAPTION)
                    .color(p.text_dim),
            ),
        );
    }

    root = root.child(
        row()
            .w_full()
            .center_y()
            .child(
                text(format!("共 {} 项任务", s.jobs.len()))
                    .font(typo::CAPTION)
                    .color(p.text_muted)
                    .grow(1.0),
            )
            .child(
                el()
                    .px(8.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(p.surface)
                    .hover(p.surface_hover)
                    .child(text("全部停止").font(typo::CAPTION).color(p.danger))
                    .on_press(|st: &mut AppState| {
                        if let (Some(c), Some(sid)) = (&st.client, &st.active_session_id) {
                            c.stop_all(sid);
                        }
                    }),
            ),
    );

    for j in &s.jobs {
        let jid = j.id.clone();
        root = root.child(
            col()
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .center_y()
                        .child(
                            text(if j.running { "●" } else { "✓" })
                                .font(typo::CAPTION)
                                .color(if j.running { p.warning } else { p.success }),
                        )
                        .child(text(j.title.clone()).font(typo::LABEL).color(p.text).grow(1.0))
                        .child(
                            el()
                                .px(6.0)
                                .py(2.0)
                                .radius(4.0)
                                .hover(p.surface_hover)
                                .child(text("停止").font(typo::CAPTION).color(p.danger))
                                .on_press(move |st: &mut AppState| {
                                    if let (Some(c), Some(sid)) =
                                        (&st.client, &st.active_session_id)
                                    {
                                        c.stop_job(sid, &jid);
                                    }
                                }),
                        ),
                )
                .child(
                    text(if j.activity.is_empty() {
                        format!("{} · {}", j.kind, j.status)
                    } else {
                        j.activity.clone()
                    })
                    .font(typo::CAPTION)
                    .color(p.text_muted),
                ),
        );
    }

    root
}
