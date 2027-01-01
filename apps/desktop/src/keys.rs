//! DOM physical codes from NSH Windows -> XT set 1 (QEMU extended form).
const ROWS: &[(u32, &str)] = &[
    (
        1,
        "Escape Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal Backspace",
    ),
    (
        15,
        "Tab KeyQ KeyW KeyE KeyR KeyT KeyY KeyU KeyI KeyO KeyP BracketLeft BracketRight Enter ControlLeft",
    ),
    (
        30,
        "KeyA KeyS KeyD KeyF KeyG KeyH KeyJ KeyK KeyL Semicolon Quote Backquote ShiftLeft Backslash",
    ),
    (
        44,
        "KeyZ KeyX KeyC KeyV KeyB KeyN KeyM Comma Period Slash ShiftRight NumpadMultiply AltLeft Space CapsLock",
    ),
    (
        59,
        "F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 NumLock ScrollLock Numpad7 Numpad8 Numpad9 NumpadSubtract Numpad4 Numpad5 Numpad6 NumpadAdd Numpad1 Numpad2 Numpad3 Numpad0 NumpadDecimal",
    ),
    (86, "IntlBackslash F11 F12"),
    (0x9c, "NumpadEnter ControlRight"),
    (0xb5, "NumpadDivide"),
    (0xb7, "PrintScreen AltRight"),
    (0xc7, "Home ArrowUp PageUp"),
    (0xcb, "ArrowLeft"),
    (0xcd, "ArrowRight"),
    (0xcf, "End ArrowDown PageDown Insert Delete"),
    (0xdb, "MetaLeft MetaRight ContextMenu"),
];
pub fn translate(key: &str, code: &str) -> (u32, u32) {
    let scan = ROWS
        .iter()
        .find_map(|(start, row)| {
            row.split_whitespace()
                .position(|c| c == code)
                .map(|i| start + i as u32)
        })
        .unwrap_or(0);
    let sym = match code {
        "ControlRight" => 0xffe4,
        "ShiftRight" => 0xffe2,
        "AltRight" if key == "AltGraph" => 0xfe03,
        "AltRight" => 0xffea,
        "MetaRight" => 0xffec,
        "NumpadEnter" => 0xff8d,
        _ => match key {
            "Control" => 0xffe3,
            "Shift" => 0xffe1,
            "Alt" => 0xffe9,
            "Meta" | "OS" => 0xffeb,
            "Escape" => 0xff1b,
            "Backspace" => 0xff08,
            "Tab" => 0xff09,
            "Enter" => 0xff0d,
            "Insert" => 0xff63,
            "Delete" => 0xffff,
            "Home" => 0xff50,
            "End" => 0xff57,
            "PageUp" => 0xff55,
            "PageDown" => 0xff56,
            "ArrowLeft" => 0xff51,
            "ArrowUp" => 0xff52,
            "ArrowRight" => 0xff53,
            "ArrowDown" => 0xff54,
            "CapsLock" => 0xffe5,
            "NumLock" => 0xff7f,
            "ScrollLock" => 0xff14,
            "PrintScreen" => 0xff61,
            "Pause" => 0xff13,
            "ContextMenu" => 0xff67,
            k if k.starts_with('F') && k.len() > 1 => k[1..]
                .parse::<u32>()
                .ok()
                .filter(|n| (1..=24).contains(n))
                .map_or(0, |n| 0xffbd + n),
            k if k.chars().count() == 1 => {
                let c = k.chars().next().unwrap() as u32;
                if c > 255 { 0x1000000 | c } else { c }
            }
            _ => 0,
        },
    };
    (sym, scan)
}
pub fn virtual_key(label: &str, shift: bool) -> (u32, u32) {
    let (key, code) = match label {
        "Ctrl" => ("Control", "ControlLeft"),
        "Alt" => ("Alt", "AltLeft"),
        "Win" => ("Meta", "MetaLeft"),
        "Shift" => ("Shift", "ShiftLeft"),
        "Esc" => ("Escape", "Escape"),
        "Back" => ("Backspace", "Backspace"),
        "Del" => ("Delete", "Delete"),
        "Caps" => ("CapsLock", "CapsLock"),
        "空格" => (" ", "Space"),
        "←" => ("ArrowLeft", "ArrowLeft"),
        "↑" => ("ArrowUp", "ArrowUp"),
        "↓" => ("ArrowDown", "ArrowDown"),
        "→" => ("ArrowRight", "ArrowRight"),
        s if s.len() == 1 && s.as_bytes()[0].is_ascii_uppercase() => {
            return translate(
                &if shift {
                    s.to_string()
                } else {
                    s.to_ascii_lowercase()
                },
                &format!("Key{s}"),
            );
        }
        s if s.len() == 1 => {
            let plain = r#"`1234567890-=[]\;',./"#;
            let shifted = "~!@#$%^&*()_+{}|:\"<>?";
            let codes = "Backquote Digit1 Digit2 Digit3 Digit4 Digit5 Digit6 Digit7 Digit8 Digit9 Digit0 Minus Equal BracketLeft BracketRight Backslash Semicolon Quote Comma Period Slash";
            if let Some(i) = plain.find(s) {
                return translate(
                    if shift { &shifted[i..i + 1] } else { s },
                    codes.split_whitespace().nth(i).unwrap(),
                );
            }
            (s, s)
        }
        s => (s, s),
    };
    translate(key, code)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn virtual_chords_have_physical_codes() {
        for (label, sym, scan) in [
            ("Ctrl", 0xffe3, 29),
            ("Del", 0xffff, 0xd3),
            ("F12", 0xffc9, 88),
            ("←", 0xff51, 0xcb),
            ("A", 97, 30),
        ] {
            assert_eq!(virtual_key(label, false), (sym, scan), "{label}")
        }
        assert_eq!(virtual_key("2", true), (64, 3));
        assert_eq!(translate("z", "KeyY"), (122, 21));
        assert_eq!(translate("中", ""), (0x1004e2d, 0));
    }
}
