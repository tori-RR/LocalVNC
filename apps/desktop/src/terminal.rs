use super::*;
use nsh_base::{Terminal, TerminalApi, TerminalEvent};
pub fn panel(ui: Ui, d: Desk) -> (View, impl Fn(SshEvent)) {
    let term = component_ref::<Terminal>();
    let host = signal(String::new());
    let user = signal("root".to_owned());
    let port = signal("22".to_owned());
    let active = signal(false);
    let key = signal(String::new());
    let size = signal((80u16, 24u16));
    let bound = signal(String::new());
    let (write, mut queue) = mpsc::channel::<(String, Vec<u8>)>(64);
    svc().rt.spawn(async move {
        while let Some((id, bytes)) = queue.recv().await {
            for part in bytes.chunks(16384) {
                if let Err(e) = svc().ssh.write(&id, part.to_vec()).await {
                    error(id, e.safe_message);
                    break;
                }
            }
        }
    });
    let stop = move || {
        svc().ssh.disconnect(&key.get_untracked());
        key.set(String::new());
        active.set(false);
        if let Some(api) = term.api::<TerminalApi>() {
            api.reset()
        }
    };
    effect(move || {
        let current = d.current();
        if active.get() {
            return;
        }
        let id = current.as_ref().map(|s| s.id.clone()).unwrap_or_default();
        if bound.get_untracked() == id {
            return;
        }
        bound.set(id);
        let profile = current
            .map(|s| {
                s.ssh.clone().unwrap_or_else(|| Profile {
                    host: if s.mode() == 1 {
                        address::parse(&s.address)
                            .map(|ep| ep.host)
                            .unwrap_or_default()
                    } else {
                        pve::host(&s.origin).unwrap_or_default()
                    },
                    username: "root".into(),
                    port: 22,
                })
            })
            .unwrap_or(Profile {
                host: String::new(),
                username: "root".into(),
                port: 22,
            });
        host.set(profile.host);
        user.set(profile.username);
        port.set(profile.port.to_string())
    });
    let probe = svc().smoke && std::env::args().any(|s| s == "--probe-ssh");
    if probe {
        let id = uuid();
        key.set(id.clone());
        active.set(true);
        svc().rt.spawn_blocking(move || {
            if svc()
                .ssh
                .probe(
                    id,
                    Arc::new(|e| svc().tx.send(AppEvent::Ssh(e)).map_err(|_| ())),
                )
                .is_err()
            {
                smoke::fail("ssh")
            }
        });
    }
    let handle = move |e: SshEvent| {
        if key.get_untracked() != e.session_id {
            return;
        }
        if matches!(e.kind, EventKind::Data)
            && let Some(data) = e.data
            && let Some(api) = term.api::<TerminalApi>()
        {
            api.write_bytes(&data);
            if svc().ssh.acknowledge(&e.session_id, data.len()).is_ok() {
                return;
            }
        }
        if probe {
            if matches!(e.kind, EventKind::Exit)
                && term
                    .api::<TerminalApi>()
                    .is_some_and(|api| api.text().contains("OpenSSH"))
            {
                smoke::ssh_complete();
                return;
            }
            smoke::fail("ssh")
        }
        stop();
        if let Some(msg) = e.message {
            d.message.set(msg)
        }
    };
    let start = move || {
        if svc().smoke || active.get_untracked() || d.blocked.get_untracked() {
            return;
        }
        let id = uuid();
        let (cols, rows) = size.get_untracked();
        let req = SshRequest {
            session_id: id.clone(),
            host: host.get().trim().into(),
            username: user.get().trim().into(),
            port: port.get().parse().unwrap_or(0),
            cols,
            rows,
        };
        if let Err(e) = req.validate() {
            d.message.set(e.safe_message);
            return;
        }
        if let Some(i) = d.selected.get_untracked() {
            d.servers.update(|v| {
                v[i].ssh = Some(Profile {
                    host: req.host.clone(),
                    username: req.username.clone(),
                    port: req.port,
                })
            });
            d.save(None, None)
        }
        key.set(id.clone());
        active.set(true);
        if let Some(api) = term.api::<TerminalApi>() {
            api.focus()
        }
        let task = svc().ssh.start(
            req,
            Arc::new(|e| svc().tx.send(AppEvent::Ssh(e)).map_err(|_| ())),
        );
        svc().rt.spawn(async move {
            if let Err(e) = task.await {
                error(id, e.safe_message)
            }
        });
    };
    let panel = ui
        .panel_frame()
        .child(
            ui.panel_header()
                .child(
                    row()
                        .child(Icon::Terminal.draw(18., ui.fg()))
                        .child(ui.heading("SSH 终端")),
                )
                .child(
                    row()
                        .child(ui.note(move || {
                            if active.get() {
                                "运行中"
                            } else {
                                "未连接"
                            }
                        }))
                        .child(
                            ui.icon_button(Icon::Power, "断开 SSH", stop)
                                .disabled(move || !active.get()),
                        ),
                ),
        )
        .child(ui.ssh_fields(host, user, port, active, start))
        .child(when(move || !active.get(), move || ui.ssh_empty()))
        .child(
            view()
                .flex_1()
                .p_2()
                .bg(ui.field_bg())
                .style_when(move || !active.get(), |s| s.hidden())
                .child(
                    ui.terminal_view()
                        .component_ref(&term)
                        .accessibility_label("SSH 终端")
                        .on_data(move |data: &SharedString| {
                            if active.get_untracked()
                                && (data.len() > 1024 * 1024
                                    || write
                                        .try_send((key.get_untracked(), data.as_bytes().to_vec()))
                                        .is_err())
                            {
                                stop();
                                d.message.set("SSH 输入过多，已断开以避免命令截断".into());
                            }
                        })
                        .on_resize(move |e: &TerminalEvent| {
                            if let TerminalEvent::Resize(cols, rows) = e
                                && *cols > 0
                                && *rows > 0
                            {
                                let dims = ((*cols).min(1000) as u16, (*rows).min(500) as u16);
                                size.set(dims);
                                if active.get_untracked() {
                                    let _ = svc().ssh.resize(&key.get_untracked(), dims.0, dims.1);
                                }
                            }
                        }),
                ),
        )
        .child(ui.footer(
            move || {
                if active.get() {
                    format!("{}@{}", user.get(), host.get())
                } else {
                    "尚未连接主机".into()
                }
            },
            "SSH",
        ));
    (panel, handle)
}
fn error(id: String, message: String) {
    emit(AppEvent::Ssh(SshEvent {
        session_id: id,
        kind: EventKind::Error,
        data: None,
        message: Some(message),
    }))
}
