use super::*;
pub fn layer(ui: Ui, d: Desk) -> impl IntoElement {
    dynamic(move || {
        let m = d.modal.get();
        let close = move || {
            if matches!(m, Some(Modal::Auth(_))) {
                d.stop()
            }
            d.modal.set(None)
        };
        let cancel = || ui.action(Variant::Secondary, "取消", close);
        match m {
            None => view().hidden().into_element(),
            Some(Modal::Server | Modal::Edit) => {
                editor(ui, d, m == Some(Modal::Edit)).into_element()
            }
            Some(Modal::Delete) => ui
                .modal(
                    "删除服务器？",
                    close,
                    ui.note("将移除本机配置及其保存的凭据。"),
                    row()
                        .child(cancel())
                        .child(ui.action(Variant::Danger, "删除", move || {
                            if let Some(i) = d.selected.get() {
                                let id = d.servers.get_untracked()[i].id.clone();
                                d.select(None);
                                d.servers.update(|v| {
                                    v.remove(i);
                                });
                                d.save(Some(id), None)
                            }
                            close()
                        })),
                )
                .into_element(),
            Some(Modal::Clipboard(can_send)) => {
                surface::clipboard(ui, d, can_send, close).into_element()
            }
            Some(Modal::Settings) => ui
                .modal(
                    "远程桌面设置",
                    close,
                    view()
                        .gap_3()
                        .child(ui.check("缩放以适应窗口", d.scale))
                        .child(ui.check("只查看，不发送键鼠", d.readonly))
                        .child(ui.check("共享远程会话（下次连接生效）", d.shared))
                        .child(ui.note("PVE 证书验证在各服务器设置中单独管理，默认启用。")),
                    ui.action(Variant::Primary, "完成", close),
                )
                .into_element(),
            Some(Modal::Auth(need)) => {
                let Some(server) = d.current() else {
                    return view().hidden().into_element();
                };
                let user = signal(if need || server.mode() == 0 {
                    server.username.clone()
                } else {
                    String::new()
                });
                let pass = signal(String::new());
                let remember = signal(false);
                let invalid = signal(false);
                let caption = if server.mode() == 0 && server.insecure {
                    "此 PVE 未验证证书，凭据可能被截获。"
                } else if server.mode() == 0 {
                    "使用 PVE 账户登录"
                } else if need {
                    "使用远程电脑账户登录"
                } else {
                    "请输入 VNC 密码"
                };
                ui.modal(
                    "身份验证",
                    close,
                    view()
                        .gap_3()
                        .child(ui.heading(server.name.clone()))
                        .child(ui.note(caption))
                        .when(need, |v| {
                            v.child(ui.labeled("用户名", ui.field("用户名", "账户名称", user)))
                        })
                        .child(
                            ui.labeled("密码", ui.field("密码", "请输入密码", pass).masked(true)),
                        )
                        .when(
                            server.mode() == 0 || need || server.username.is_empty(),
                            |v| v.child(ui.check("验证成功后记住密码", remember)),
                        )
                        .child(when(invalid, move || {
                            ui.note("请填写凭据，账户认证每项最多 63 个 UTF-8 字节。")
                                .text_color(ui.error())
                        })),
                    row()
                        .child(cancel())
                        .child(ui.action(Variant::Primary, "连接", move || {
                            let username = user.get().trim().to_owned();
                            if server.mode() == 0 && pass.with(String::is_empty)
                                || need && (!account(&username) || !account(&pass.get()))
                            {
                                invalid.set(true);
                                return;
                            }
                            d.submit(username, pass.get(), remember.get());
                        })),
                )
                .into_element()
            }
        }
    })
}
fn editor(ui: Ui, d: Desk, edit: bool) -> impl IntoElement {
    let current = if edit { d.current() } else { None };
    let draft = current.clone().unwrap_or_else(|| Server {
        node: "pve".into(),
        vmid: 100,
        ..Default::default()
    });
    let name = signal(draft.name.clone());
    let addr = signal(draft.address.clone());
    let origin = signal(draft.origin.clone());
    let node = signal(draft.node.clone());
    let vmid = signal(draft.vmid.to_string());
    let user = signal(if draft.mode() == 0 {
        draft.username.clone()
    } else {
        "root@pam".to_owned()
    });
    let account_name = signal(if draft.mode() == 1 {
        draft.username.clone()
    } else {
        String::new()
    });
    let policy = signal(match draft.security_policy {
        SecurityPolicy::PreferTls => 0usize,
        SecurityPolicy::RequireTls => 1,
        SecurityPolicy::Plain => 2,
    });
    let skip = signal(draft.insecure);
    let mode = signal(if edit {
        draft.mode()
    } else {
        d.mode.get_untracked()
    });
    let error = signal(String::new());
    let close = move || d.modal.set(None);
    let body = view()
        .gap_3()
        .child(ui.labeled("连接方式", ui.segment(MODES, mode, 112.)))
        .child(ui.labeled("显示名称", ui.field("显示名称", "例如 开发环境", name)))
        .child(
            when(
                move || mode.get() == 0,
                move || {
                    view()
                        .gap_3()
                        .child(ui.labeled(
                            "PVE 地址",
                            ui.field("PVE 地址", "https://pve.example.test:8006", origin),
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
                view()
                    .gap_3()
                    .child(ui.labeled("VNC 地址", ui.field("VNC 地址", "192.0.2.12::5900", addr)))
                    .child(ui.labeled(
                        "预设 VNC 用户名（可选）",
                        ui.field("预设 VNC 用户名", "自动检测", account_name),
                    ))
                    .child(ui.labeled(
                        "安全策略",
                        ui.segment(&["自动选择", "必须 TLSVnc", "不使用 TLS"], policy, 116.),
                    ))
            }),
        )
        .child(when(
            move || !error.with(String::is_empty),
            move || ui.note(move || error.get()).text_color(ui.error()),
        ))
        .when(edit, |v| {
            v.child(ui.action(
                Variant::Secondary,
                "清除此服务器保存的密码",
                move || {
                    if let Some(s) = d.current()
                        && !svc().smoke
                    {
                        d.conn.remember.set(None);
                        d.conn.lease.set(None);
                        d.enqueue(Storage::Forget(s.id));
                        close()
                    }
                },
            ))
        });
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
            let mut s = Server {
                id: uuid(),
                name: name.get().trim().into(),
                ..Default::default()
            };
            if mode.get() == 0 {
                s.kind = "pve".into();
                s.origin = origin.get().trim().into();
                s.username = user.get().trim().into();
                s.node = node.get().trim().into();
                s.vmid = vmid.get().parse().unwrap_or(0);
                s.insecure = skip.get();
            } else {
                s.address = addr.get().trim().into();
                s.username = account_name.get().trim().into();
                s.security_policy = [
                    SecurityPolicy::PreferTls,
                    SecurityPolicy::RequireTls,
                    SecurityPolicy::Plain,
                ][policy.get()];
            }
            if let Err(e) = s.validate() {
                error.set(e);
                return;
            }
            let mut forget = None;
            let index = if let Some(old) = &current {
                let Some(i) = d.servers.with(|v| v.iter().position(|x| x.id == old.id)) else {
                    return;
                };
                if old.same_target(&s) {
                    s.id = old.id.clone();
                    s.ssh = old.ssh.clone()
                } else {
                    forget = Some(old.id.clone())
                }
                i
            } else {
                d.servers.with(Vec::len)
            };
            let keep = current.as_ref().is_some_and(|old| {
                old.same_target(&s)
                    && old.security_policy == s.security_policy
                    && old.insecure == s.insecure
            });
            d.mode.set(s.mode());
            d.servers
                .update(|v| if edit { v[index] = s } else { v.push(s) });
            if !keep {
                d.select(Some(index));
            }
            d.save(forget, None);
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
