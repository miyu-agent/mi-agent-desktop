#![forbid(unsafe_code)]

use rune::{El, ScrollSpec, col, el, row, text, text_input};

use crate::acp::protocol::{ToolStatus, TurnUsage};
use crate::state::{AppState, TimelineItem};
use crate::ui::drawer::format_tokens;
use crate::ui::markdown::render_markdown;
use crate::ui::sidebar::short_dir;
use crate::ui::theme::{Palette, typo};

pub fn render_main_area(s: &AppState, p: Palette) -> El {
    if s.active_session_id.is_none() {
        render_home(s, p)
    } else {
        render_chat(s, p)
    }
}

fn render_home(s: &AppState, p: Palette) -> El {
    let eyebrow = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(text("御剑").font(typo::HERO).color(p.text))
        .child(
            text(short_dir(&s.cwd))
                .font(typo::CAPTION.mono())
                .color(p.text_dim),
        )
        .child(el().grow(1.0))
        .child(
            text(if s.connected {
                "ACP 已就绪"
            } else {
                "未连接后端"
            })
            .font(typo::CAPTION)
            .color(if s.connected { p.success } else { p.text_dim }),
        );

    let mut recent_col = col().w_full().gap(6.0);
    if !s.sessions.is_empty() {
        recent_col = recent_col.child(
            row()
                .w_full()
                .pt(8.0)
                .pb(2.0)
                .child(
                    text("最近会话")
                        .font(typo::CAPTION)
                        .color(p.text_dim)
                        .grow(1.0),
                )
                .child(
                    text("点击直接续聊")
                        .font(typo::CAPTION)
                        .color(p.text_dim),
                ),
        );
        for sess in s.sessions.iter().take(5) {
            let sid = sess.session_id.clone();
            let cwd = sess.cwd.clone();
            let title = sess.title.clone();
            let dot = if sess.running { "●" } else { "○" };
            let dot_c = if sess.running { p.success } else { p.text_dim };

            let mut line = row()
                .w_full()
                .px(12.0)
                .py(9.0)
                .gap(10.0)
                .center_y()
                .radius(8.0)
                .fill(p.surface)
                .hover(p.surface_hover)
                .border(1.0, p.border)
                .child(text(dot).font(typo::CAPTION).color(dot_c))
                .child(
                    text(sess.title.clone())
                        .font(typo::BODY)
                        .color(p.text)
                        .grow(1.0),
                );
            if sess.subagents > 0 {
                line = line.child(
                    text(format!("+{} 子代理", sess.subagents))
                        .font(typo::CAPTION)
                        .color(p.accent),
                );
            }
            if !sess.updated_at.is_empty() {
                line = line.child(
                    text(sess.updated_at.clone())
                        .font(typo::CAPTION)
                        .color(p.text_dim),
                );
            }
            recent_col = recent_col.child(line.on_press(move |st: &mut AppState| {
                st.open_session(sid.clone(), cwd.clone(), title.clone());
            }));
        }
    }

    let center_box = col()
        .w_full()
        .max_w(720.0)
        .grow(1.0)
        .shrink()
        .gap(14.0)
        .child(eyebrow)
        .child(render_composer(s, p, true))
        .child(recent_col);

    col()
        .key("home-view")
        .grow(1.0)
        .h_full()
        .fill(p.bg)
        .px(28.0)
        .pt(76.0)
        .pb(32.0)
        .child(
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(center_box)
                .child(el().grow(1.0)),
        )
}

fn render_chat(s: &AppState, p: Palette) -> El {
    let mut feed = col()
        .w_full()
        .max_w(820.0)
        .grow(1.0)
        .shrink()
        .gap(14.0)
        .py(20.0);

    if s.has_more_history {
        feed = feed.child(
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(
                    el()
                    .px(14.0)
                    .py(6.0)
                    .radius(14.0)
                    .fill(p.surface)
                    .hover(p.surface_hover)
                    .border(1.0, p.border)
                    .child(
                        text(if s.loading_history {
                            "正在加载更早对话…"
                        } else {
                            "加载更早对话"
                        })
                        .font(typo::CAPTION)
                        .color(p.text_muted),
                    )
                    .on_press(|st: &mut AppState| st.load_older_history()),
                )
                .child(el().grow(1.0)),
        );
    }

    if s.timeline.is_empty() {
        feed = feed.child(
            col().w_full().py(60.0).center().child(
                text(if s.loading_history {
                    "正在载入会话记录…"
                } else {
                    "在下方输入消息开始对话"
                })
                .font(typo::BODY)
                .color(p.text_dim),
            ),
        );
    } else {
        for (idx, item) in s.timeline.iter().enumerate() {
            feed = feed.child(render_timeline_item(idx, item, p));
        }
    }

    if s.busy {
        feed = feed.child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(text("●").font(typo::CAPTION).color(p.accent))
                .child(text("御剑正在思考与执行…").font(typo::CAPTION).color(p.text_muted)),
        );
    }

    let scroll_area = col()
        .key("timeline-scroll")
        .w_full()
        .grow(1.0)
        .shrink()
        .px(24.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(feed)
                .child(el().grow(1.0)),
        );

    let bottom_composer = col()
        .w_full()
        .px(24.0)
        .pt(8.0)
        .pb(16.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], p.border)
        .child(
            row()
                .w_full()
                .child(el().grow(1.0))
                .child(
                    col()
                        .w_full()
                        .max_w(820.0)
                        .grow(1.0)
                        .shrink()
                        .child(render_composer(s, p, false)),
                )
                .child(el().grow(1.0)),
        );

    col()
        .key("chat-view")
        .grow(1.0)
        .shrink()
        .h_full()
        .fill(p.bg)
        .child(scroll_area)
        .child(bottom_composer)
}

fn render_timeline_item(idx: usize, item: &TimelineItem, p: Palette) -> El {
    match item {
        TimelineItem::User { text: body } => row()
            .w_full()
            .child(el().grow(1.0))
            .child(
                col()
                    .max_w(640.0)
                    .px(14.0)
                    .py(10.0)
                    .radius(10.0)
                    .fill(p.user_bubble)
                    .border(1.0, p.border)
                    .child(text(body.clone()).font(typo::BODY).color(p.text)),
            ),
        TimelineItem::Thought { text: body, expanded } => {
            let mut card = col()
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(6.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(text("思考过程").font(typo::CAPTION).color(p.text_muted))
                        .child(el().grow(1.0))
                        .child(
                            text(if *expanded { "收起 ▴" } else { "展开 ▾" })
                                .font(typo::CAPTION)
                                .color(p.text_dim),
                        ),
                );
            if *expanded {
                card = card.child(
                    text(body.clone())
                        .font(typo::CAPTION)
                        .color(p.text_muted)
                        .w_full(),
                );
            }
            card.on_press(move |st: &mut AppState| {
                if let Some(TimelineItem::Thought { expanded, .. }) = st.timeline.get_mut(idx) {
                    *expanded = !*expanded;
                }
            })
        }
        TimelineItem::Assistant { text: body } => {
            col().w_full().py(2.0).child(render_markdown(body, p))
        }
        TimelineItem::Tool(call) => {
            let (icon, icon_color) = match call.status {
                ToolStatus::InProgress => ("●", p.warning),
                ToolStatus::Completed => ("✓", p.success),
                ToolStatus::Failed => ("✕", p.danger),
            };
            let mut card = col()
                .w_full()
                .px(12.0)
                .py(8.0)
                .gap(6.0)
                .radius(8.0)
                .fill(p.surface)
                .border(1.0, p.border)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(text(icon).font(typo::CAPTION).color(icon_color))
                        .child(
                            text(call.title.clone())
                                .font(typo::LABEL)
                                .color(p.text)
                                .grow(1.0),
                        )
                        .child(
                            text(if call.expanded { "收起 ▴" } else { "详情 ▾" })
                                .font(typo::CAPTION)
                                .color(p.text_dim),
                        ),
                );
            if call.expanded {
                if !call.raw_input.is_empty() {
                    card = card.child(
                        col()
                            .w_full()
                            .padding(8.0)
                            .radius(6.0)
                            .fill(p.code_bg)
                            .child(text("参数").font(typo::CAPTION).color(p.text_dim))
                            .child(
                                text(call.raw_input.clone())
                                    .font(typo::CAPTION.mono())
                                    .color(p.text_muted)
                                    .w_full(),
                            ),
                    );
                }
                if !call.output.is_empty() {
                    card = card.child(
                        col()
                            .w_full()
                            .padding(8.0)
                            .radius(6.0)
                            .fill(p.code_bg)
                            .child(text("输出").font(typo::CAPTION).color(p.text_dim))
                            .child(
                                text(call.output.clone())
                                    .font(typo::CAPTION.mono())
                                    .color(p.text)
                                    .w_full(),
                            ),
                    );
                }
            }
            card.on_press(move |st: &mut AppState| {
                if let Some(TimelineItem::Tool(c)) = st.timeline.get_mut(idx) {
                    c.expanded = !c.expanded;
                }
            })
        }
        TimelineItem::TurnDetail { usage, expanded } => {
            render_turn_detail(idx, usage, *expanded, p)
        }
    }
}

fn render_turn_detail(idx: usize, u: &TurnUsage, expanded: bool, p: Palette) -> El {
    let summary = if !u.parts.is_empty() {
        u.parts.join("  ·  ")
    } else {
        format!(
            "{}  ·  {:.1}s  ·  ↑{} ↓{}",
            if u.model.is_empty() { "本轮明细" } else { &u.model },
            u.seconds,
            format_tokens(u.input),
            format_tokens(u.output),
        )
    };

    let mut box_el = col()
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(6.0)
        .radius(7.0)
        .fill(if expanded { p.surface } else { p.bg })
        .border(1.0, if expanded { p.border } else { p.bg })
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(summary)
                        .font(typo::CAPTION.mono())
                        .color(p.text_dim)
                        .grow(1.0),
                )
                .child(
                    text(if expanded { "收起明细 ▴" } else { "明细 ▾" })
                        .font(typo::CAPTION)
                        .color(p.accent),
                ),
        );

    if expanded {
        let cache_pct = if u.input > 0 {
            format!("{:.0}%", (u.cache_read as f64 / u.input as f64) * 100.0)
        } else {
            "—".to_owned()
        };
        let metric_pill = |k: &str, v: String| {
            row()
                .px(8.0)
                .py(4.0)
                .gap(6.0)
                .radius(5.0)
                .fill(p.code_bg)
                .child(text(k).font(typo::CAPTION).color(p.text_dim))
                .child(text(v).font(typo::CAPTION.mono()).color(p.text))
        };
        box_el = box_el
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(metric_pill("输入", format_tokens(u.input)))
                    .child(metric_pill("输出", format_tokens(u.output)))
                    .child(metric_pill("缓存读", format!("{} ({cache_pct})", format_tokens(u.cache_read))))
                    .child(metric_pill("缓存写", format_tokens(u.cache_write))),
            )
            .child(
                row()
                    .w_full()
                    .gap(6.0)
                    .child(metric_pill(
                        "模型",
                        if u.model.is_empty() { "—".into() } else { u.model.clone() },
                    ))
                    .child(metric_pill("耗时", format!("{:.2}s", u.seconds)))
                    .child(metric_pill(
                        "速率",
                        if u.tokens_per_second > 0 {
                            format!("{} tok/s", u.tokens_per_second)
                        } else {
                            "—".into()
                        },
                    ))
                    .child(metric_pill(
                        "时间",
                        if u.started_at.is_empty() { "—".into() } else { u.started_at.clone() },
                    )),
            );
        if let Some(err) = &u.error {
            box_el = box_el.child(text(format!("错误：{err}")).font(typo::CAPTION).color(p.danger));
        }
    }

    box_el.on_press(move |st: &mut AppState| {
        if let Some(TimelineItem::TurnDetail { expanded, .. }) = st.timeline.get_mut(idx) {
            *expanded = !*expanded;
        }
    })
}

fn render_composer(s: &AppState, p: Palette, is_home: bool) -> El {
    let mut picker_popup: Option<El> = None;
    if let Some(open_id) = &s.picker_open {
        let mut items_col = col().w_full().gap(4.0);
        if open_id == "preset" {
            for pr in &s.presets {
                let pid = pr.id.clone();
                let pname = pr.name.clone();
                items_col = items_col.child(
                    el()
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(p.surface)
                        .hover(p.surface_hover)
                        .child(text(pr.name.clone()).font(typo::CAPTION).color(p.text))
                        .on_press(move |st: &mut AppState| {
                            st.active_preset = pname.clone();
                            if let (Some(c), Some(sid)) = (&st.client, &st.active_session_id) {
                                c.set_preset(sid, &pid);
                            }
                            st.picker_open = None;
                        }),
                );
            }
        } else if let Some(opt) = s.config_options.iter().find(|o| &o.id == open_id) {
            for ch in &opt.options {
                let cid = opt.id.clone();
                let val = ch.value.clone();
                let is_cur = opt.current_value == ch.value;
                items_col = items_col.child(
                    el()
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(if is_cur { p.accent_soft } else { p.surface })
                        .hover(p.surface_hover)
                        .child(
                            text(ch.name.clone())
                                .font(typo::CAPTION)
                                .color(if is_cur { p.accent_text } else { p.text }),
                        )
                        .on_press(move |st: &mut AppState| {
                            for o in &mut st.config_options {
                                if o.id == cid {
                                    o.current_value = val.clone();
                                }
                            }
                            if let (Some(c), Some(sid)) = (&st.client, &st.active_session_id) {
                                c.set_config_option(sid, &cid, &val);
                            }
                            st.picker_open = None;
                        }),
                );
            }
        }
        picker_popup = Some(
            col()
                .w_full()
                .padding(8.0)
                .radius(8.0)
                .fill(p.elevated)
                .border(1.0, p.border_strong)
                .child(items_col),
        );
    }

    let mut controls = row().w_full().gap(6.0).center_y();

    // Preset pill
    controls = controls.child(
        el()
            .px(9.0)
            .py(4.0)
            .radius(6.0)
            .fill(p.surface)
            .hover(p.surface_hover)
            .border(1.0, p.border)
            .child(
                text(format!("@{} ▾", s.active_preset))
                    .font(typo::CAPTION)
                    .color(p.accent_text),
            )
            .on_press(|st: &mut AppState| {
                st.picker_open = if st.picker_open.as_deref() == Some("preset") {
                    None
                } else {
                    Some("preset".to_owned())
                };
            }),
    );

    // Config options (model, thought_level, ...)
    for opt in &s.config_options {
        let cid = opt.id.clone();
        let cur_label = opt
            .options
            .iter()
            .find(|c| c.value == opt.current_value)
            .map(|c| c.name.as_str())
            .unwrap_or(&opt.current_value);
        controls = controls.child(
            el()
                .px(9.0)
                .py(4.0)
                .radius(6.0)
                .fill(p.surface)
                .hover(p.surface_hover)
                .border(1.0, p.border)
                .child(
                    text(format!("{} ▾", cur_label))
                        .font(typo::CAPTION)
                        .color(p.text_muted),
                )
                .on_press(move |st: &mut AppState| {
                    st.picker_open = if st.picker_open.as_deref() == Some(cid.as_str()) {
                        None
                    } else {
                        Some(cid.clone())
                    };
                }),
        );
    }

    controls = controls.child(el().grow(1.0));

    if !is_home {
        controls = controls
            .child(
                el()
                    .px(8.0)
                    .py(4.0)
                    .radius(6.0)
                    .hover(p.surface_hover)
                    .child(text("压缩").font(typo::CAPTION).color(p.text_dim))
                    .on_press(|st: &mut AppState| st.trigger_compact()),
            )
            .child(
                el()
                    .px(8.0)
                    .py(4.0)
                    .radius(6.0)
                    .hover(p.surface_hover)
                    .child(text("清空").font(typo::CAPTION).color(p.text_dim))
                    .on_press(|st: &mut AppState| st.trigger_clear()),
            )
            .child(
                el()
                    .px(8.0)
                    .py(4.0)
                    .radius(6.0)
                    .hover(p.surface_hover)
                    .child(text("撤销").font(typo::CAPTION).color(p.text_dim))
                    .on_press(|st: &mut AppState| st.trigger_undo()),
            );
    }

    let send_btn = if s.busy {
        el()
            .key("stop-btn")
            .px(14.0)
            .py(6.0)
            .radius(7.0)
            .fill(p.danger)
            .child(text("停止").font(typo::CAPTION).color(p.bg))
            .on_press(|st: &mut AppState| st.cancel_current())
    } else {
        el()
            .key("send-btn")
            .px(14.0)
            .py(6.0)
            .radius(7.0)
            .fill(p.accent)
            .child(text("发送").font(typo::CAPTION).color(p.bg))
            .on_press(|st: &mut AppState| st.submit_composer())
    };
    controls = controls.child(send_btn);

    let input = text_input(&s.composer, typo::BODY)
        .key("composer-input")
        .label("消息输入框")
        .placeholder(
            if is_home {
                "输入消息直接开始新会话…（Ctrl+K 打开命令面板）"
            } else {
                "继续对话…（支持 /compact、/clear）"
            },
            p.text_dim,
        )
        .color(p.text)
        .w_full()
        .h(if is_home { 84.0 } else { 68.0 })
        .on_edit(|st: &mut AppState| &mut st.composer)
        .on_submit(|st: &mut AppState, _| st.submit_composer());

    let mut wrapper = col().w_full().gap(6.0);
    if let Some(pop) = picker_popup {
        wrapper = wrapper.child(pop);
    }
    if !s.pending_images.is_empty() {
        let mut img_row = row().w_full().gap(6.0);
        for (idx, img) in s.pending_images.iter().enumerate() {
            img_row = img_row.child(
                row()
                    .px(8.0)
                    .py(4.0)
                    .gap(6.0)
                    .radius(6.0)
                    .fill(p.surface)
                    .border(1.0, p.border)
                    .center_y()
                    .child(text(img.label.clone()).font(typo::CAPTION).color(p.text_muted))
                    .child(
                        el()
                            .px(4.0)
                            .child(text("×").font(typo::CAPTION).color(p.text_dim))
                            .on_press(move |st: &mut AppState| {
                                if idx < st.pending_images.len() {
                                    st.pending_images.remove(idx);
                                }
                            }),
                    ),
            );
        }
        wrapper = wrapper.child(img_row);
    }
    wrapper.child(
        col()
            .w_full()
            .padding(12.0)
            .gap(8.0)
            .radius(12.0)
            .fill(p.surface)
            .border(1.0, p.border_strong)
            .child(input)
            .child(controls),
    )
}
