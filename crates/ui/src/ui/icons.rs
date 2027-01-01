use nsh_core::{element::ImageSrc, prelude::*};

// Keep the original artwork as the single source for the app and Storybook.
const SPRITE: &str = include_str!("../../../../resources/icons.svg");
pub const BRAND: &str = include_str!("../../../../resources/macintosh.svg");

#[derive(Clone, Copy, Debug)]
pub enum Icon {
    Screen,
    Left,
    Right,
    Plus,
    Close,
    Edit,
    Expand,
    Keyboard,
    Clipboard,
    Settings,
    Terminal,
    Power,
    Search,
    Check,
    Down,
    Next,
    Menu,
    Reset,
    Sun,
    Moon,
}

impl Icon {
    fn paths(self) -> &'static str {
        let id = match self {
            Self::Check => return r#"<path d="m5 12 5 5 9-10"/>"#,
            Self::Down => return r#"<path d="m6 9 6 6 6-6"/>"#,
            Self::Next => return r#"<path d="m9 6 6 6-6 6"/>"#,
            Self::Menu => return r#"<path d="M4 6h16M4 12h16M4 18h16"/>"#,
            Self::Reset => return r#"<path d="M4 10a8 8 0 1 1 1 7M4 4v6h6"/>"#,
            Self::Sun => {
                return r#"<circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M2 12h2m16 0h2M5 5l1.5 1.5m11 11L19 19M5 19l1.5-1.5m11-11L19 5"/>"#;
            }
            Self::Moon => return r#"<path d="M20 14A9 9 0 0 1 10 3a9 9 0 1 0 10 11Z"/>"#,
            Self::Screen => "screen",
            Self::Left => "left",
            Self::Right => "right",
            Self::Plus => "plus",
            Self::Close => "close",
            Self::Edit => "edit",
            Self::Expand => "expand",
            Self::Keyboard => "keyboard",
            Self::Clipboard => "clipboard",
            Self::Settings => "settings",
            Self::Terminal => "terminal",
            Self::Power => "power",
            Self::Search => "search",
        };
        SPRITE
            .split_once(&format!("id=\"i-{id}\""))
            .and_then(|(_, s)| s.split_once('>'))
            .and_then(|(_, s)| s.split_once("</symbol>"))
            .expect("missing LocalVNC symbol")
            .0
    }
    pub fn draw(self, size: f32, tint: AdaptiveColor) -> impl IntoElement {
        let markup = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{}</svg>"#,
            self.paths()
        );
        image(ImageSrc::svg_markup(&markup))
            .size(px(size))
            .flex_none()
            .tint_color(tint)
    }
}

pub fn brand() -> impl IntoElement {
    image(ImageSrc::svg_markup(BRAND)).size(px(32.)).flex_none()
}
