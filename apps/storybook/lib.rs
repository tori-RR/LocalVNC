use localvnc_ui::ui::*;
use nsh_base::TerminalEvent;
use nsh_core::prelude::*;
mod book;
mod dialogs;
mod preview;
use preview::*;

#[component]
pub fn Storybook() -> impl IntoElement {
    nsh_core::element::desktop::window()
        .id("main")
        .title("LocalVNC · Storybook")
        .content(book::book)
}

#[native_module("localvnc/storybook")]
fn native(registry: &mut Registry) {
    registry.register::<Storybook>();
}
