use super::*;
use nsh_base::{ButtonElement, Input, button, checkbox, input};
use nsh_core::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    Primary,
    Secondary,
    Quiet,
    Danger,
}

pub fn row() -> View {
    view().flex_row().items_center().gap_2()
}

impl Ui {
    pub fn label(self, value: impl IntoReactive<SharedString>, size: f32) -> Text {
        text(value).text_size(px(size)).text_color(self.fg())
    }
    pub fn note(self, value: impl IntoReactive<SharedString>) -> Text {
        self.label(value, 12.).text_color(self.muted())
    }
    pub fn heading(self, value: impl IntoReactive<SharedString>) -> Text {
        self.label(value, 14.)
            .font_weight(FontWeight::SEMIBOLD)
            .number_of_lines(1)
    }
    pub fn pressable(self) -> ButtonElement {
        button()
            .flex_row()
            .items_center()
            .justify_center()
            .gap_2()
            .rounded(px(CONTROL_RADIUS))
            .transition()
            .duration(|| {
                if nsh_core::element::reduce_motion() {
                    0.
                } else {
                    FEEDBACK_MS
                }
            })
            .hover(move |s| s.bg(self.hover()))
            .active(|s| s.opacity(0.72))
            .focus_visible(move |s| {
                s.outline(px(2.))
                    .outline_offset(px(-2.))
                    .outline_color(self.control())
            })
            .disabled_style(|s| s.opacity(0.48))
    }
    pub fn action(
        self,
        kind: Variant,
        name: impl IntoReactive<SharedString>,
        on_press: impl Fn() + 'static,
    ) -> ButtonElement {
        let (bg, fg, edge, hover) = match kind {
            Variant::Primary => (
                self.accent(),
                self.on_accent(),
                self.accent(),
                self.accent_hover(),
            ),
            Variant::Secondary => (self.secondary(), self.fg(), self.edge(), self.hover()),
            Variant::Quiet => (clear(), self.muted(), clear(), self.hover()),
            Variant::Danger => (
                self.danger(),
                self.on_danger(),
                self.danger(),
                self.danger_hover(),
            ),
        };
        self.pressable()
            .h(px(36.))
            .px(px(if kind == Variant::Quiet { 8. } else { 16. }))
            .border_1()
            .border_color(edge)
            .bg(bg)
            .hover(move |s| s.bg(hover))
            .on_press(on_press)
            .child(
                self.label(name, 13.)
                    .text_color(fg)
                    .font_weight(FontWeight::SEMIBOLD)
                    .number_of_lines(1),
            )
    }
    pub fn icon_button(
        self,
        icon: Icon,
        name: &'static str,
        on_press: impl Fn() + 'static,
    ) -> ButtonElement {
        self.pressable()
            .size(px(32.))
            .flex_none()
            .accessibility_label(name)
            .tooltip(self.note(name).p_2().bg(self.raised()).rounded(px(6.)))
            .selected_style(move |s| s.bg(self.selected()))
            .on_press(on_press)
            .child(icon.draw(18., self.muted()))
    }
    pub fn field(
        self,
        name: &'static str,
        placeholder: &'static str,
        value: Signal<String>,
    ) -> Input {
        input()
            .value(move || value.get())
            .on_change(move |v: &str| value.set(v.to_owned()))
            .label(name)
            .placeholder(placeholder)
            .placeholder_color(color(self.faint()))
            .text_color(self.fg())
            .caret_color(color(self.fg()))
            .text_size(px(13.))
            .h(px(36.))
            .px_3()
            .bg(self.field_bg())
            .rounded(px(CONTROL_RADIUS))
            .border_1()
            .border_color(self.control())
            .focus(move |s| s.border_color(self.accent()))
    }
    pub fn labeled(self, name: &'static str, field: impl IntoElement) -> View {
        view().gap_1().child(self.note(name)).child(field)
    }
    pub fn check(self, name: &'static str, checked: Signal<bool>) -> impl IntoElement {
        checkbox()
            .flex_row()
            .gap_3()
            .items_center()
            .py_2()
            .accessibility_label(name)
            .checked(checked)
            .on_change(move |v: &bool| checked.set(*v))
            .focus_visible(move |s| s.outline(px(1.)).outline_color(self.accent()))
            .indicator(
                view()
                    .size(px(16.))
                    .rounded(px(4.))
                    .items_center()
                    .justify_center()
                    .border_1()
                    .border_color(self.control())
                    .bg(move || {
                        if checked.get() {
                            self.accent()
                        } else {
                            self.field_bg()
                        }
                    })
                    .child(when(checked, move || {
                        Icon::Check.draw(14., self.on_accent())
                    })),
            )
            .child(self.label(name, 13.))
    }
    pub fn segment(
        self,
        labels: &'static [&'static str],
        index: Signal<usize>,
        width: f32,
    ) -> View {
        let mut bar = row()
            .gap_1()
            .p_1()
            .rounded(px(12.))
            .border_1()
            .border_color(self.line())
            .bg(self.panel());
        for (i, &name) in labels.iter().enumerate() {
            bar = bar.child(
                self.pressable()
                    .w(px(width))
                    .h(px(32.))
                    .border_1()
                    .border_color(clear())
                    .selected(move || index.get() == i)
                    .selected_style(move |s| s.bg(self.selected()).border_color(self.control()))
                    .on_press(move || index.set(i))
                    .child(
                        self.label(name, 13.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(move || {
                                if index.get() == i {
                                    self.fg()
                                } else {
                                    self.muted()
                                }
                            }),
                    ),
            );
        }
        bar
    }
}
