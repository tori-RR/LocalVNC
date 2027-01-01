use super::*;
fn matches_filter(s: &Server, q: &str) -> bool {
    s.name.to_lowercase().contains(q) || s.subtitle().to_lowercase().contains(q)
}

pub fn servers(ui: Ui, d: Desk) -> View {
    let query = signal(String::new());
    effect(move || {
        let _ = d.mode.get();
        query.set(String::new())
    });
    ui.panel_frame()
        .child(
            ui.panel_header()
                .border_b(px(0.))
                .child(
                    row().child(ui.heading("服务器")).child(
                        ui.note(move || {
                            d.servers.with(|v| {
                                let all = v.iter().filter(|s| s.mode() == d.mode.get());
                                let count = all.clone().count();
                                let q = query.get().trim().to_lowercase();
                                if q.is_empty() {
                                    count.to_string()
                                } else {
                                    format!(
                                        "{} / {count}",
                                        all.filter(|s| matches_filter(s, &q)).count()
                                    )
                                }
                            })
                        })
                        .bg(ui.field_bg())
                        .rounded(px(6.))
                        .px_1(),
                    ),
                )
                .child(ui.icon_button(Icon::Plus, "添加服务器", move || d.open(Modal::Server))),
        )
        .child(view().px_3().pb_3().child(ui.search("筛选服务器", query)))
        .child(scroll().flex_1().child(dynamic(move || {
            let q = query.get().trim().to_lowercase();
            let mut list = view().px_2().gap_1();
            let mut found = false;
            for (i, s) in d
                .servers
                .get()
                .into_iter()
                .enumerate()
                .filter(|(_, s)| s.mode() == d.mode.get() && matches_filter(s, &q))
            {
                found = true;
                list = list.child(ui.server_row(
                    s.name.clone(),
                    s.subtitle(),
                    move || d.selected.get() == Some(i),
                    move || {
                        if d.selected.get_untracked() != Some(i) {
                            d.select(Some(i));
                            d.save(None, None)
                        }
                    },
                ));
            }
            if !found {
                list = list.child(
                    ui.note(if !q.is_empty() {
                        "没有匹配的服务器\n试试其他名称或地址"
                    } else if d.mode.get() == 0 {
                        "还没有 PVE 服务器\n点击 + 添加控制台"
                    } else {
                        "还没有 VNC 服务器\n点击 + 添加直连地址"
                    })
                    .p_3()
                    .text_center(),
                );
            }
            list
        })))
        .child(
            view()
                .p_3()
                .gap_2()
                .border_t_1()
                .border_color(ui.subtle())
                .child(
                    ui.pressable()
                        .h(px(32.))
                        .justify_start()
                        .px_2()
                        .disabled(move || d.selected.get().is_none())
                        .on_press(move || d.open(Modal::Edit))
                        .child(Icon::Edit.draw(15., ui.muted()))
                        .child(ui.note("编辑服务器")),
                )
                .child(
                    row()
                        .pl_2()
                        .child(view().size(px(5.)).rounded_full().bg(ui.faint()))
                        .child(ui.note("配置保存在本机").text_color(ui.faint())),
                ),
        )
}

pub fn desktop(ui: Ui, d: Desk) -> View {
    let stage = d.stage;
    let connected = move || stage.get() == Stage::Connected;
    ui.panel_frame()
        .child(
            ui.panel_header()
                .window_drag(d.layout.expanded)
                .pr(move || {
                    let inset = if d.layout.expanded.get() {
                        nsh_core::element::desktop::title_bar().right.0
                    } else {
                        0.
                    };
                    px(12. + inset)
                })
                .gap_1()
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.))
                        .gap_1()
                        .child(ui.heading(move || {
                            d.current()
                                .map(|s| s.name)
                                .unwrap_or_else(|| "未选择服务器".into())
                        }))
                        .child(ui.status(stage)),
                )
                .child(
                    row()
                        .gap_1()
                        .child(
                            ui.pressable()
                                .h(px(32.))
                                .px_1()
                                .gap_1()
                                .disabled(move || !connected())
                                .accessibility_label("剪贴板")
                                .on_press(move || d.clipboard())
                                .child(Icon::Clipboard.draw(15., ui.muted()))
                                .child(when(
                                    move || !d.layout.compact.get(),
                                    move || ui.note("剪贴板"),
                                )),
                        )
                        .child(dynamic(move || {
                            let (kind, label) = match stage.get() {
                                Stage::Connected => (Variant::Secondary, "断开"),
                                Stage::Retry => (Variant::Secondary, "取消重连"),
                                Stage::Connecting => (Variant::Secondary, "取消"),
                                _ => (Variant::Primary, "连接"),
                            };
                            ui.action(kind, label, move || d.connect())
                                .disabled(move || stage.get() == Stage::Empty)
                                .h(px(32.))
                                .px_3()
                        }))
                        .child(
                            ui.icon_button(Icon::Keyboard, "虚拟键盘", move || {
                                d.conn.surface.keyboard.update(|v| *v = !*v)
                            })
                            .disabled(move || !connected()),
                        )
                        .child(
                            ui.icon_button(Icon::Expand, "展开远程桌面", move || {
                                d.layout.expanded.update(|v| *v = !*v)
                            })
                            .selected(d.layout.expanded),
                        ),
                ),
        )
        .child(
            view()
                .flex_1()
                .min_h(px(0.))
                .overflow_hidden()
                .bg(ui.stage())
                .child(dynamic(move || {
                    let id = d.conn.mounted.get();
                    if id.is_empty() {
                        return ui
                            .stage_placeholder(stage.get(), MODES[d.mode.get()], move || {
                                d.connect()
                            })
                            .into_element();
                    }
                    surface::view_remote(ui, d).into_element()
                })),
        )
        .child(ui.footer("远程桌面", move || {
            if !connected() {
                "尚未连接"
            } else if d.readonly.get() {
                "只查看"
            } else if d.controlling.get() {
                "已接管键鼠"
            } else {
                "点击画面接管"
            }
        }))
}
