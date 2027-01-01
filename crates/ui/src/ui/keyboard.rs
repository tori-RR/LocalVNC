use super::*;
use nsh_core::prelude::*;

const KEYS: [&str; 6] = [
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Del",
    "` 1 2 3 4 5 6 7 8 9 0 - = Back",
    "Tab Q W E R T Y U I O P [ ] \\",
    "Caps A S D F G H J K L ; ' Enter",
    "Shift Z X C V B N M , . / Shift",
    "Ctrl Win Alt 空格 ← ↓ ↑ →",
];

impl Ui {
    /// Visual keys only. The host decides how to handle each press.
    pub fn keyboard(self, press: impl Fn(&'static str) + Copy + 'static) -> View {
        let mut board = view()
            .gap_1()
            .p_2()
            .bg(self.panel())
            .border_t_1()
            .border_color(self.line());
        for keys in KEYS {
            let mut line = row().gap_1();
            for key in keys.split_whitespace() {
                let weight = match key {
                    "空格" => 6.,
                    "Shift" => 2.5,
                    "Enter" | "Back" => 2.,
                    "Ctrl" | "Alt" | "Tab" | "Caps" | "Win" | "Del" => 1.5,
                    _ => 1.,
                };
                line = line.child(
                    self.pressable()
                        .flex_1()
                        .flex_grow(weight)
                        .h(px(28.))
                        .rounded(px(6.))
                        .bg(self.secondary())
                        .border_1()
                        .border_color(self.edge())
                        .on_press(move || press(key))
                        .child(self.label(key, 11.).number_of_lines(1)),
                );
            }
            board = board.child(line);
        }
        board
    }
}
