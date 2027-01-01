use nsh_core::prelude::*;

/// LocalVNC appearance. Dark follows the original desktop client.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ui {
    #[default]
    Dark,
    Light,
}

macro_rules! palette {
    ($($name:ident: $dark:literal, $light:literal;)*) => {
        impl Ui {
            $(pub fn $name(self) -> AdaptiveColor {
                rgb(match self { Self::Dark => $dark, Self::Light => $light }).into()
            })*
        }
    }
}
palette! {
    stage: 0x0e0e0e, 0xf3f3f3;
    panel: 0x171717, 0xffffff;
    raised: 0x1e1e1e, 0xffffff;
    field_bg: 0x212121, 0xf7f7f7;
    line: 0x303030, 0xd9d9d9;
    subtle: 0x262626, 0xe6e6e6;
    control: 0x6f6f6f, 0x8a8a8a;
    fg: 0xededed, 0x171717;
    muted: 0xb4b4b4, 0x494949;
    faint: 0x929292, 0x626262;
    selected: 0x2a2a2a, 0xe7e7e7;
    secondary: 0x262626, 0xf3f3f3;
    edge: 0x414141, 0xc7c7c7;
    hover: 0x323232, 0xececec;
    accent: 0xf0f0f0, 0x212121;
    accent_hover: 0xdedede, 0x393939;
    on_accent: 0x141414, 0xffffff;
    danger: 0x9f3333, 0xa42c2c;
    danger_hover: 0xb13b3b, 0x8d2020;
    on_danger: 0xfffafa, 0xfffafa;
    error: 0xffb4b4, 0x9f2323;
}

pub const CONTROL_RADIUS: f32 = 8.;
pub const PANEL_RADIUS: f32 = 16.;
pub const DIALOG_RADIUS: f32 = 20.;
pub const FEEDBACK_MS: f32 = 140.;
pub fn backdrop() -> AdaptiveColor {
    rgba(0x080808bd).into()
}
pub fn clear() -> AdaptiveColor {
    rgba(0).into()
}
