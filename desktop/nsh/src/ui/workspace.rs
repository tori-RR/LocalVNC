use super::*;
use nsh_core::{element::desktop::title_bar, prelude::*};

pub const WORKSPACE_BAR_HEIGHT: f32 = 56.;

pub const MODES: &[&str] = &["PVE 控制台", "VNC 直连"];

/// Layout signals belong to the caller so previews and the client can preserve panel state.
#[derive(Clone, Copy)]
pub struct Layout {
    pub left: Signal<bool>,
    pub right: Signal<bool>,
    pub expanded: Signal<bool>,
    pub compact: Signal<bool>,
}

impl Layout {
    pub fn new() -> Self {
        Self {
            left: signal(true),
            right: signal(true),
            expanded: signal(false),
            compact: signal(false),
        }
    }
}

impl Default for Layout {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    pub fn workspace_bar(
        self,
        layout: Layout,
        mode: Signal<usize>,
        settings: impl Fn() + 'static,
    ) -> View {
        row()
            .h(move || {
                px(if layout.compact.get() {
                    48.
                } else {
                    WORKSPACE_BAR_HEIGHT
                })
            })
            .min_h(|| px(title_bar().top.0))
            .px_1()
            .flex_none()
            .child(
                row()
                    .flex_1()
                    .child(brand())
                    .child(
                        self.label("LocalVNC", 15.)
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        self.icon_button(Icon::Left, "切换服务器列表", move || {
                            layout.left.update(|v| *v = !*v)
                        })
                        .expanded(move || Some(layout.left.get())),
                    ),
            )
            .child(dynamic(move || {
                self.segment(MODES, mode, if layout.compact.get() { 96. } else { 112. })
            }))
            .child(
                row()
                    .flex_1()
                    .justify_end()
                    .child(self.icon_button(Icon::Settings, "设置", settings))
                    .child(view().w(px(1.)).h(px(16.)).bg(self.line()))
                    .child(
                        self.icon_button(Icon::Right, "切换 SSH 终端", move || {
                            layout.right.update(|v| *v = !*v)
                        })
                        .expanded(move || Some(layout.right.get())),
                    )
                    // Keep both flex columns equal so the switch stays centered.
                    // The system-framed Storybook has no caption inset.
                    .child(when(
                        || title_bar().right.0 > 0.,
                        || {
                            view()
                                .flex_none()
                                .w(|| px((title_bar().right.0 - 8.).max(0.)))
                        },
                    )),
            )
    }
    pub fn workspace(self, l: Layout, bar: View, servers: View, desktop: View, ssh: View) -> View {
        let gap = move || {
            px(if l.expanded.get() {
                0.
            } else if l.compact.get() {
                8.
            } else {
                12.
            })
        };
        view()
            .flex_1()
            .bg(self.stage())
            .px(gap)
            .pb(gap)
            .on_layout(move |bounds: &Bounds<Points>| l.compact.set(bounds.size.width.0 <= 1050.))
            .child(bar.style_when(l.expanded, |s| s.hidden()))
            .child(
                view()
                    .flex_1()
                    .flex_row()
                    .gap(gap)
                    .min_h(px(0.))
                    .child(
                        servers
                            .w(move || px(if l.compact.get() { 184. } else { 236. }))
                            .flex_none()
                            .style_when(move || l.expanded.get() || !l.left.get(), |s| s.hidden()),
                    )
                    .child(desktop.flex_1())
                    .child(
                        ssh.w(move || px(if l.compact.get() { 264. } else { 304. }))
                            .flex_none()
                            .style_when(move || l.expanded.get() || !l.right.get(), |s| s.hidden()),
                    ),
            )
    }
    pub fn ssh_fields(
        self,
        host: Signal<String>,
        user: Signal<String>,
        port: Signal<String>,
        active: Signal<bool>,
        connect: impl Fn() + 'static,
    ) -> View {
        let show = signal(true);
        view()
            .px_3()
            .border_b_1()
            .border_color(self.subtle())
            .child(
                self.pressable()
                    .h(px(44.))
                    .justify_between()
                    .expanded(move || Some(show.get()))
                    .on_press(move || show.update(|v| *v = !*v))
                    .child(self.label("连接信息", 13.).text_color(self.muted()))
                    .child(dynamic(move || {
                        if show.get() { Icon::Down } else { Icon::Next }.draw(14., self.muted())
                    })),
            )
            .child(
                view()
                    .gap_2()
                    .pb_4()
                    .style_when(move || !show.get(), |s| s.hidden())
                    .child(
                        self.labeled(
                            "主机地址",
                            self.field("主机地址", "主机名或 IP 地址", host)
                                .readonly(active),
                        ),
                    )
                    .child(
                        row()
                            .gap_3()
                            .child(
                                self.labeled(
                                    "用户名",
                                    self.field("用户名", "root", user).readonly(active),
                                )
                                .flex_1(),
                            )
                            .child(
                                self.labeled(
                                    "端口",
                                    self.field("端口", "22", port).readonly(active),
                                )
                                .w(px(72.)),
                            ),
                    )
                    .child(
                        self.pressable()
                            .mt_2()
                            .h(px(36.))
                            .border_1()
                            .border_color(self.edge())
                            .bg(self.secondary())
                            .disabled(active)
                            .on_press(connect)
                            .child(Icon::Terminal.draw(16., self.fg()))
                            .child(
                                self.label("连接 SSH", 13.)
                                    .font_weight(FontWeight::SEMIBOLD),
                            ),
                    ),
            )
    }
}

impl Ui {
    /// Native terminal presentation. The owner supplies output bytes, input and resize callbacks.
    pub fn terminal_view(self) -> nsh_base::TerminalElement {
        let mut palette = nsh_base::TerminalPalette::default();
        palette.foreground = Some(color(self.fg()));
        palette.background = Some(color(self.field_bg()));
        nsh_base::terminal()
            .palette(Some(palette))
            .scrollback(2000)
            .flex_1()
    }
}
