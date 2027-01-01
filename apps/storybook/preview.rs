use super::*;
use nsh_base::{Terminal, TerminalApi};

#[derive(Clone, Copy, PartialEq)]
pub enum Modal {
    Server,
    Edit,
    Delete,
    Auth,
    Settings,
    Clipboard,
}

#[derive(Clone, PartialEq)]
pub struct Server {
    pub name: String,
    pub address: String,
    pub mode: usize,
}

#[derive(Clone, Copy)]
pub struct Demo {
    pub servers: Signal<Vec<Server>>,
    pub selected: Signal<Option<usize>>,
    pub mode: Signal<usize>,
    pub stage: Signal<Stage>,
    pub modal: Signal<Option<Modal>>,
    pub layout: Layout,
    pub readonly: Signal<bool>,
    pub scale: Signal<bool>,
    pub shared: Signal<bool>,
    pub keyboard: Signal<bool>,
    pub last_key: Signal<String>,
    pub controlling: Signal<bool>,
}

impl Demo {
    pub fn new(initial: Stage) -> Self {
        let list = if initial == Stage::Empty {
            vec![]
        } else {
            [
                ("开发环境", "pve.example.test", 0),
                ("Ubuntu Desktop", "192.0.2.12:1", 1),
                ("Mac mini", "192.0.2.18", 1),
                ("测试节点", "lab.example.test", 0),
            ]
            .into_iter()
            .map(|(name, address, mode)| Server {
                name: name.into(),
                address: address.into(),
                mode,
            })
            .collect()
        };
        let first = match initial {
            Stage::Empty => None,
            Stage::Retry => Some(1),
            _ => Some(0),
        };
        Self {
            servers: signal(list),
            selected: signal(first),
            mode: signal(usize::from(first == Some(1))),
            stage: signal(initial),
            modal: signal(None),
            layout: Layout::new(),
            readonly: signal(false),
            scale: signal(true),
            shared: signal(true),
            keyboard: signal(false),
            last_key: signal(String::new()),
            controlling: signal(false),
        }
    }
    pub fn current(self) -> Option<Server> {
        self.selected
            .get()
            .and_then(|i| self.servers.with(|v| v.get(i).cloned()))
    }
    pub fn select(self, id: Option<usize>) {
        self.selected.set(id);
        if let Some(server) = self.current() {
            self.mode.set(server.mode);
        }
        self.change(if id.is_some() {
            Stage::Ready
        } else {
            Stage::Empty
        });
    }
    pub fn change(self, s: Stage) {
        self.stage.set(s);
        self.controlling.set(false);
        self.last_key.set(String::new());
    }
    pub fn open(self, m: Modal) {
        self.modal.set(Some(m));
    }
    fn connect(self) {
        match self.stage.get_untracked() {
            Stage::Empty => self.open(Modal::Server),
            Stage::Ready | Stage::Error => self.open(Modal::Auth),
            _ => self.change(Stage::Ready),
        }
    }
}

fn matches_filter(s: &Server, q: &str) -> bool {
    s.name.to_lowercase().contains(q) || s.address.to_lowercase().contains(q)
}

pub fn servers(ui: Ui, d: Demo) -> View {
    ui.panel_frame()
        .child(dynamic(move || server_list(ui, d, d.mode.get())))
}

// Remount the filter on a mode switch instead of writing from an effect.
fn server_list(ui: Ui, d: Demo, mode: usize) -> View {
    let query = signal(String::new());
    view()
        .flex_1()
        .min_h(px(0.))
        .child(
            ui.panel_header()
                .border_b(px(0.))
                .child(
                    row().child(ui.heading("服务器")).child(
                        ui.note(move || {
                            d.servers.with(|v| {
                                let all = v.iter().filter(|s| s.mode == mode);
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
                .filter(|(_, s)| s.mode == mode && matches_filter(s, &q))
            {
                found = true;
                list = list.child(ui.server_row(
                    s.name,
                    s.address,
                    move || d.selected.get() == Some(i),
                    move || d.select(Some(i)),
                ));
            }
            if !found {
                list = list.child(
                    ui.note(if !q.is_empty() {
                        "没有匹配的服务器\n试试其他名称或地址"
                    } else if mode == 0 {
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

pub fn desktop(ui: Ui, d: Demo) -> View {
    let stage = d.stage;
    let connected = move || stage.get() == Stage::Connected;
    ui.panel_frame()
        .child(
            ui.panel_header()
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
                                .on_press(move || d.open(Modal::Clipboard))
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
                                d.keyboard.update(|v| *v = !*v)
                            })
                            .selected(d.keyboard),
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
                    let s = stage.get();
                    if s == Stage::Connected {
                        ui.pressable()
                            .flex_1()
                            .disabled(d.readonly)
                            .on_press(move || d.controlling.update(|v| *v = !*v))
                            .child(
                                view()
                                    .gap_3()
                                    .items_center()
                                    .child(Icon::Screen.draw(42., ui.faint()))
                                    .child(ui.heading(move || {
                                        if d.readonly.get() {
                                            "只查看"
                                        } else if d.controlling.get() {
                                            "暂停控制"
                                        } else {
                                            "点击画面接管键鼠"
                                        }
                                    }))
                                    .child(ui.note("模拟画面 · 不发送输入")),
                            )
                            .into_element()
                    } else {
                        ui.stage_placeholder(
                            s,
                            MODES[d.current().map_or(0, |v| v.mode)],
                            move || d.connect(),
                        )
                        .into_element()
                    }
                })),
        )
        .child(when(d.keyboard, move || {
            ui.keyboard(move |key| d.last_key.set(format!("预览按键  {key}")))
        }))
        .child(ui.footer("远程桌面", move || {
            if d.keyboard.get() && !d.last_key.with(String::is_empty) {
                return d.last_key.get();
            }
            if !connected() {
                "尚未连接"
            } else if d.readonly.get() {
                "只查看"
            } else if d.controlling.get() {
                "已接管键鼠"
            } else {
                "控制已暂停"
            }
            .to_owned()
        }))
}

fn terminal_sample(ui: Ui) -> impl IntoElement {
    let term = component_ref::<Terminal>();

    let written = signal(false);
    let sample = concat!(
        "Preview · 本地演示\r\n\r\n",
        "\x1b[1mroot@lab\x1b[0m:~# uname -s\r\nLinux\r\n",
        "\x1b[1mroot@lab\x1b[0m:~# "
    );
    ui.terminal_view()
        .component_ref(&term)
        .read_only(true)
        .accessibility_label("终端输出示例")
        .on_resize(move |_: &TerminalEvent| {
            if !written.get_untracked()
                && let Some(api) = term.api::<TerminalApi>()
            {
                written.set(true);
                api.write_bytes(sample.as_bytes());
            }
        })
}

pub fn ssh(ui: Ui, live: bool) -> View {
    let host = signal("lab.example.test".to_string());
    let user = signal("root".to_string());
    let port = signal("22".to_string());
    let active = signal(live);
    let error = signal(false);
    ui.panel_frame()
        .child(
            ui.panel_header()
                .gap_1()
                .child(
                    row()
                        .child(Icon::Terminal.draw(18., ui.fg()))
                        .child(ui.heading("SSH 终端")),
                )
                .child(
                    row()
                        .gap_1()
                        .child(ui.note(move || {
                            if active.get() {
                                "已连接"
                            } else {
                                "未连接"
                            }
                        }))
                        .child(
                            ui.icon_button(Icon::Power, "断开 SSH", move || active.set(false))
                                .disabled(move || !active.get()),
                        ),
                ),
        )
        .child(ui.ssh_fields(host, user, port, active, move || {
            let invalid = host.get().trim().is_empty()
                || user.get().trim().is_empty()
                || !matches!(port.get().parse::<u16>(), Ok(1..));
            error.set(invalid);
            active.set(!invalid);
        }))
        .child(when(error, move || {
            ui.note("请填写主机、用户名及有效端口")
                .text_color(ui.error())
                .p_2()
        }))
        .child(
            when(active, move || {
                view()
                    .flex_1()
                    .bg(ui.field_bg())
                    .p_2()
                    .child(terminal_sample(ui))
            })
            .otherwise(move || ui.ssh_empty()),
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
        ))
}

pub fn workspace(ui: Ui, d: Demo) -> View {
    ui.workspace(
        d.layout,
        ui.workspace_bar(d.layout, d.mode, move || d.open(Modal::Settings)),
        servers(ui, d),
        desktop(ui, d),
        ssh(ui, false),
    )
}
