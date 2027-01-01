#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
fn main() -> impl std::process::Termination {
    use nsh_platform_windows::*;
    run_app(
        AppSource::Rust(Root::of::<localvnc_storybook::Storybook>()),
        AppOptions {
            title: "LocalVNC · Storybook".to_owned(),
            app_id: "app.localvnc.storybook".to_owned(),
            size: (1380, 820),
            ..Default::default()
        },
    )
}
#[cfg(not(windows))]
fn main() {
    eprintln!("Use the Windows desktop to run the Storybook.");
}
