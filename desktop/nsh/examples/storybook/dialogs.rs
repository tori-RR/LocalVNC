use super::*;

pub fn layer(ui: Ui, d: Demo) -> impl IntoElement {
    dynamic(move || {
        let m = d.modal.get();
        let close = move || d.modal.set(None);
        let cancel = || ui.action(Variant::Secondary, "取消", close);
        match m {
            None => view().hidden().into_element(),
            Some(Modal::Settings) => {
                let mut body = view().gap_2();
                for (name, note, value) in [
                    (
                        "缩放以适应窗口",
                        "调整窗口大小时，完整显示远程桌面。",
                        d.scale,
                    ),
                    (
                        "只查看，不发送键鼠",
                        "立即暂停对远程桌面的操作。",
                        d.readonly,
                    ),
                    (
                        "共享远程会话",
                        "与其他 VNC 客户端共享画面，下一次连接生效。",
                        d.shared,
                    ),
                ] {
                    body = body.child(
                        view()
                            .pb_3()
                            .border_b_1()
                            .border_color(ui.line())
                            .child(ui.check(name, value))
                            .child(ui.note(note).pl_7()),
                    );
                }
                ui.modal(
                    "远程桌面设置",
                    close,
                    body.child(
                        ui.note("PVE 证书验证在各服务器设置中单独管理，默认启用。")
                            .mt_2(),
                    ),
                    ui.action(Variant::Primary, "完成", move || {
                        if d.readonly.get() {
                            d.controlling.set(false)
                        }
                        close()
                    }),
                )
                .into_element()
            }
            Some(Modal::Delete) => ui
                .modal(
                    "删除服务器？",
                    close,
                    ui.note("只会从本次预览中移除所选服务器。"),
                    row()
                        .child(cancel())
                        .child(ui.action(Variant::Danger, "删除", move || {
                            if let Some(i) = d.selected.get() {
                                d.servers.update(|v| {
                                    v.remove(i);
                                });
                                d.select(None);
                            }
                            close()
                        })),
                )
                .into_element(),
            Some(Modal::Auth) => {
                let pass = signal(String::new());
                let remember = signal(false);
                ui.modal(
                    "身份验证",
                    close,
                    view()
                        .gap_3()
                        .child(ui.note("演示登录，请勿填写真实密码。"))
                        .child(
                            ui.labeled("密码", ui.field("密码", "输入示例密码", pass).masked(true)),
                        )
                        .child(ui.check("记住密码", remember)),
                    row().child(cancel()).child(
                        ui.action(Variant::Primary, "连接", move || {
                            d.change(Stage::Connected);
                            close()
                        })
                        .test_id("confirm-auth"),
                    ),
                )
                .into_element()
            }
            Some(Modal::Clipboard) => {
                let remote = signal("LocalVNC · 远端文字示例".to_owned());
                let draft = signal(String::new());
                let sent = signal(false);
                ui.modal(
                    "远程剪贴板",
                    close,
                    view()
                        .gap_3()
                        .child(
                            ui.labeled(
                                "远端最近复制的文字",
                                ui.field("远端文字", "尚未收到远端文字", remote)
                                    .readonly(true)
                                    .multiline(true)
                                    .h(px(84.)),
                            ),
                        )
                        .child(
                            ui.labeled(
                                "要发送的文字",
                                ui.field("要发送的文字", "在这里输入示例文字", draft)
                                    .multiline(true)
                                    .h(px(100.)),
                            ),
                        )
                        .child(ui.note(move || {
                            if d.readonly.get() || !d.controlling.get() {
                                "接管画面后才能发送。"
                            } else if sent.get() {
                                "已更新模拟剪贴板。"
                            } else {
                                "仅在该示例内传递文字。"
                            }
                        })),
                    ui.action(Variant::Primary, "发送到远端剪贴板", move || {
                        remote.set(draft.get());
                        sent.set(true)
                    })
                    .disabled(move || {
                        draft.with(String::is_empty) || d.readonly.get() || !d.controlling.get()
                    }),
                )
                .into_element()
            }
            Some(Modal::Edit | Modal::Server) => {
                editor(ui, d, m == Some(Modal::Edit)).into_element()
            }
        }
    })
}

fn editor(ui: Ui, d: Demo, edit: bool) -> impl IntoElement {
    let current = if edit { d.current() } else { None };
    let name = signal(current.as_ref().map(|s| s.name.clone()).unwrap_or_default());
    let addr = signal(
        current
            .as_ref()
            .map(|s| s.address.clone())
            .unwrap_or_default(),
    );
    let mode = signal(d.mode.get_untracked());
    let error = signal(false);
    let close = move || d.modal.set(None);
    let body = view()
        .gap_3()
        .child(ui.labeled("连接方式", ui.segment(MODES, mode, 112.)))
        .child(ui.labeled("显示名称", ui.field("显示名称", "例如 开发环境", name)))
        .child(
            when(
                move || mode.get() == 0,
                move || {
                    let node = signal("pve".to_owned());
                    let vmid = signal("100".to_owned());
                    let user = signal("root@pam".to_owned());
                    let skip = signal(false);
                    view()
                        .gap_3()
                        .child(ui.labeled(
                            "PVE 地址",
                            ui.field("PVE 地址", "https://pve.example.test:8006", addr),
                        ))
                        .child(
                            row()
                                .child(ui.labeled("节点", ui.field("节点", "pve", node)).flex_1())
                                .child(ui.labeled("VMID", ui.field("VMID", "100", vmid)).flex_1()),
                        )
                        .child(ui.labeled("用户名", ui.field("用户名", "root@pam", user)))
                        .child(ui.check("此 PVE 跳过证书验证（不安全）", skip))
                },
            )
            .otherwise(move || {
                let user = signal(String::new());
                let policy = signal(0usize);
                view()
                    .gap_3()
                    .child(ui.labeled("VNC 地址", ui.field("VNC 地址", "192.0.2.12::5900", addr)))
                    .child(ui.labeled(
                        "预设 VNC 用户名（可选）",
                        ui.field("预设 VNC 用户名", "自动检测", user),
                    ))
                    .child(ui.labeled(
                        "安全策略",
                        ui.segment(&["自动选择", "必须 TLSVnc", "不使用 TLS"], policy, 116.),
                    ))
            }),
        )
        .child(when(error, move || {
            ui.note("请填写显示名称和地址。").text_color(ui.error())
        }));
    let actions = row()
        .w_full()
        .when(edit, |r| {
            r.child(ui.action(Variant::Danger, "删除服务器", move || {
                d.open(Modal::Delete)
            }))
        })
        .child(view().flex_1())
        .child(ui.action(Variant::Secondary, "取消", close))
        .child(ui.action(Variant::Primary, "保存服务器", move || {
            let s = Server {
                name: name.get().trim().to_owned(),
                address: addr.get().trim().to_owned(),
                mode: mode.get(),
            };
            if s.name.is_empty() || s.address.is_empty() {
                error.set(true);
                return;
            }
            let id = if edit { d.selected.get() } else { None };
            let index = id.unwrap_or_else(|| d.servers.with(Vec::len));
            d.servers.update(|v| {
                if id.is_some() {
                    v[index] = s
                } else {
                    v.push(s)
                }
            });
            d.select(Some(index));
            close();
        }));
    ui.modal(
        if edit {
            "编辑服务器"
        } else {
            "添加服务器"
        },
        close,
        body,
        actions,
    )
}
