use super::*;
use nsh_base::{ButtonElement, dialog};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stage {
    Empty,
    Ready,
    Connecting,
    Retry,
    Error,
    Connected,
}
impl Stage {
    pub fn status(self) -> &'static str {
        match self {
            Self::Empty | Self::Ready => "未连接",
            Self::Connecting => "正在连接",
            Self::Retry => "等待重连",
            Self::Error => "连接失败",
            Self::Connected => "已连接",
        }
    }
    fn copy(self) -> (&'static str, &'static str, &'static str, &'static str) {
        match self {
            Self::Empty => (
                "你的远程工作台",
                "从一台服务器开始",
                "添加 PVE 或 VNC 服务器，\n在同一个窗口中使用远程桌面与 SSH。",
                "添加服务器",
            ),
            Self::Ready => (
                "",
                "随时可以连接",
                "连接后，点击画面接管键鼠。",
                "打开远程桌面",
            ),
            Self::Connecting => ("正在建立会话", "即将进入远程桌面", "正在连接，请稍候。", ""),
            Self::Retry => (
                "正在恢复连接",
                "等待 VNC 服务恢复",
                "连接已中断，将在 3 秒后重试。\n可在上方取消重连。",
                "",
            ),
            Self::Error => (
                "",
                "连接未完成",
                "建立远程桌面超时，请检查服务器后重新连接。",
                "重新连接",
            ),
            Self::Connected => ("", "", "", ""),
        }
    }
}

impl Ui {
    pub fn panel_frame(self) -> View {
        view()
            .min_w(px(0.))
            .min_h(px(0.))
            .bg(self.panel())
            .border_1()
            .border_color(self.line())
            .rounded(px(PANEL_RADIUS))
            .overflow_hidden()
    }
    pub fn panel_header(self) -> View {
        row()
            .h(px(64.))
            .px_3()
            .flex_none()
            .justify_between()
            .border_b_1()
            .border_color(self.subtle())
    }
    pub fn footer(
        self,
        left: impl IntoReactive<SharedString>,
        right: impl IntoReactive<SharedString>,
    ) -> View {
        row()
            .h(px(32.))
            .px_3()
            .flex_none()
            .justify_between()
            .border_t_1()
            .border_color(self.subtle())
            .child(
                self.note(left)
                    .text_color(self.faint())
                    .number_of_lines(1)
                    .flex_1(),
            )
            .child(self.note(right).text_color(self.faint()).number_of_lines(1))
    }
    pub fn search(self, name: &'static str, value: Signal<String>) -> View {
        row()
            .gap_1()
            .pl_3()
            .pr_1()
            .focus_within(move |s| s.border_color(self.accent()))
            .bg(self.field_bg())
            .border_1()
            .border_color(self.control())
            .rounded(px(CONTROL_RADIUS))
            .child(Icon::Search.draw(15., self.faint()))
            .child(
                self.field(name, name, value)
                    .flex_1()
                    .h(px(34.))
                    .px_1()
                    .border(px(0.)),
            )
            .child(when(
                move || !value.with(String::is_empty),
                move || {
                    self.icon_button(Icon::Close, "清除筛选", move || {
                        value.set(String::new())
                    })
                    .size(px(26.))
                },
            ))
    }
    pub fn server_row(
        self,
        name: impl IntoReactive<SharedString>,
        address: impl IntoReactive<SharedString>,
        selected: impl Fn() -> bool + Copy + 'static,
        choose: impl Fn() + 'static,
    ) -> ButtonElement {
        self.pressable()
            .h(px(58.))
            .rounded(px(10.))
            .border_1()
            .border_color(clear())
            .pr_2()
            .gap_2()
            .selected(selected)
            .selected_style(move |s| s.bg(self.selected()).border_color(self.edge()))
            .on_press(choose)
            .child(
                view()
                    .w(px(3.))
                    .h(px(26.))
                    .rounded(px(3.))
                    .bg(move || if selected() { self.accent() } else { clear() }),
            )
            .child(
                view()
                    .flex_1()
                    .gap(px(2.))
                    .child(self.heading(name))
                    .child(self.note(address).number_of_lines(1)),
            )
    }
    pub fn status(self, state: Signal<Stage>) -> View {
        let tint = move || match state.get() {
            Stage::Error => self.error(),
            Stage::Connected => self.accent(),
            _ => self.muted(),
        };
        row()
            .gap(px(6.))
            .child(view().size(px(6.)).rounded_full().bg(tint))
            .child(self.note(move || state.get().status()).text_color(tint))
    }
    pub fn stage_placeholder(
        self,
        state: Stage,
        mode: &'static str,
        activate: impl Fn() + 'static,
    ) -> View {
        let (tag, title, detail, action) = state.copy();
        let short = signal(false);
        view()
            .flex_1()
            .on_layout(move |b: &Bounds<Points>| short.set(b.size.height.0 < 310.))
            .items_center()
            .justify_center()
            .bg(self.stage())
            .p_3()
            .child(
                image(nsh_core::element::ImageSrc::svg_markup(include_str!(
                    "../../../../resources/monitor.svg"
                )))
                .w(px(130.))
                .h(px(104.))
                .mb_5()
                .style_when(short, |s| s.hidden()),
            )
            .child(
                self.note(if tag.is_empty() { mode } else { tag })
                    .style_when(short, |s| s.hidden())
                    .font_weight(FontWeight::SEMIBOLD)
                    .mb_2(),
            )
            .child(
                self.label(title, 22.)
                    .style_when(short, |s| s.text_size(px(17.)))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_center(),
            )
            .child(
                self.label(detail, 13.)
                    .style_when(short, |s| s.mt_1().mb_2())
                    .text_color(if state == Stage::Error {
                        self.error()
                    } else {
                        self.muted()
                    })
                    .line_height(px(21.))
                    .text_center()
                    .mt_3()
                    .mb_5(),
            )
            .when(!action.is_empty(), |v| {
                v.child(self.action(Variant::Primary, action, activate))
            })
    }
    pub fn ssh_empty(self) -> View {
        view()
            .flex_1()
            .justify_center()
            .items_center()
            .gap_3()
            .bg(self.field_bg())
            .child(
                view()
                    .p(px(6.))
                    .border_1()
                    .border_color(self.edge())
                    .rounded(px(8.))
                    .child(Icon::Terminal.draw(18., self.muted())),
            )
            .child(self.label("桌面与命令行，一起工作", 13.))
            .child(
                self.note("填写主机信息，连接 SSH。\n收起侧栏也能保持会话。")
                    .text_center()
                    .line_height(px(19.))
                    .text_color(self.faint()),
            )
    }
    pub fn modal(
        self,
        title: &'static str,
        close: impl Fn() + Copy + 'static,
        body: impl IntoElement,
        actions: impl IntoElement,
    ) -> impl IntoElement {
        dialog()
            .on_cancel(close)
            .flex_1()
            .items_center()
            .justify_center()
            .bg(backdrop())
            .p_5()
            .child(
                view()
                    .w_full()
                    .max_w(px(480.))
                    .flex_shrink(1.)
                    .rounded(px(DIALOG_RADIUS))
                    .border_1()
                    .border_color(self.edge())
                    .bg(self.raised())
                    .p_6()
                    .gap_4()
                    .child(
                        row()
                            .justify_between()
                            .child(self.label(title, 19.).font_weight(FontWeight::SEMIBOLD))
                            .child(self.icon_button(Icon::Close, "关闭弹窗", close)),
                    )
                    .child(scroll().flex_shrink(1.).child(body))
                    .child(row().justify_end().child(actions)),
            )
    }
}
