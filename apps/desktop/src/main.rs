#![cfg_attr(windows, windows_subsystem = "windows")]
use localvnc_core::{
    address, config,
    credentials::CredentialService,
    error::AppError,
    pve, pve_trust, secrets,
    session::SessionManager,
    ssh::{EventKind, SshEvent, SshManager, SshRequest},
    transport,
    vencrypt::SecurityPolicy,
};
use localvnc_ui::ui::*;
use nsh_core::prelude::*;
use serde_json::json;
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use tokio::{runtime::Runtime, sync::mpsc};
mod d2d;
mod dialogs;
mod keys;
mod model;
mod panels;
mod session;
mod smoke;
mod surface;
mod terminal;
use model::*;
use session::*;

struct Services {
    canvas: d2d::Mailbox,
    rt: Runtime,
    ssh: SshManager,
    sessions: SessionManager,
    keys: CredentialService,
    tx: mpsc::UnboundedSender<AppEvent>,
    smoke: bool,
}
static SERVICES: OnceLock<Services> = OnceLock::new();
fn svc() -> &'static Services {
    SERVICES.get().unwrap()
}
fn emit(event: AppEvent) {
    let _ = svc().tx.send(event);
}

fn main() -> impl std::process::Termination {
    use nsh_platform_windows::*;
    set_components(d2d::register);
    let result = run_app(
        AppSource::Rust(Root::of::<Client>()),
        AppOptions {
            title: "LocalVNC".into(),
            app_id: "app.localvnc.desktop".into(),
            size: (1280, 800),
            background: std::env::args().any(|s| s == "--self-test"),
            ..Default::default()
        },
    );
    if let Some(s) = SERVICES.get() {
        s.ssh.shutdown();
        if s.smoke {
            smoke::fail("closed")
        }
    }
    if SERVICES.get().is_none() && std::env::args().any(|s| s == "--self-test") {
        smoke::fail("startup")
    }
    result
}

#[component]
pub fn Client() -> impl IntoElement {
    use nsh_core::desktop::{TitleBarOptions, TitleBarStyle, WindowAttributes};

    let mut bar = TitleBarOptions::default();
    bar.style = TitleBarStyle::Hidden;
    bar.height = Some(Points(WORKSPACE_BAR_HEIGHT));
    let mut attrs = WindowAttributes::default();
    attrs.title_bar = Some(bar);
    attrs.min_size = Some(Some(size(px(880.), px(560.))));
    nsh_core::element::desktop::window()
        .attributes(attrs)
        .id("main")
        .title("LocalVNC")
        .content(workspace)
}
#[derive(Clone, Copy, PartialEq)]
enum Modal {
    Server,
    Edit,
    Delete,
    Settings,
    Auth(bool),
    Clipboard(bool),
}
#[derive(Clone, Copy)]
struct Desk {
    servers: Signal<Vec<Server>>,
    selected: Signal<Option<usize>>,
    mode: Signal<usize>,
    stage: Signal<Stage>,
    layout: Layout,
    modal: Signal<Option<Modal>>,
    scale: Signal<bool>,
    readonly: Signal<bool>,
    shared: Signal<bool>,
    controlling: Signal<bool>,
    message: Signal<String>,
    blocked: Signal<bool>,
    conn: Connection,
    store: Signal<mpsc::UnboundedSender<Storage>>,
}
enum Storage {
    Save(Save),
    Bind(String, String),
    Forget(String),
    Put(String, String, String),
    Flush(std::sync::mpsc::Sender<()>),
}
struct Save {
    config: Config,
    forget: Option<String>,
    password: Option<(String, String)>,
}
impl Desk {
    fn current(self) -> Option<Server> {
        self.selected
            .get()
            .and_then(|i| self.servers.with(|v| v.get(i).cloned()))
    }
    fn open(self, m: Modal) {
        if self.blocked.get_untracked() || svc().smoke {
            return;
        }
        self.pause();
        self.modal.set(Some(m));
    }
    fn select(self, i: Option<usize>) {
        self.stop();
        self.selected.set(i);
        self.stage.set(if i.is_some() {
            Stage::Ready
        } else {
            Stage::Empty
        });
    }
    fn save(self, forget: Option<String>, password: Option<(String, String)>) {
        if self.blocked.get_untracked() || svc().smoke {
            return;
        }
        let config = Config {
            schema_version: 1,
            servers: self.servers.get_untracked(),
            selected_id: self.current().map(|s| s.id).unwrap_or_default(),
            layout: Panels {
                mode: if self.mode.get_untracked() == 0 {
                    "pve"
                } else {
                    "direct"
                }
                .into(),
                left_visible: self.layout.left.get_untracked(),
                right_visible: self.layout.right.get_untracked(),
            },
            settings: Settings {
                scale_to_window: self.scale.get_untracked(),
                view_only: self.readonly.get_untracked(),
                shared: self.shared.get_untracked(),
            },
        };
        self.enqueue(Storage::Save(Save {
            config,
            forget,
            password,
        }));
    }
    fn enqueue(self, job: Storage) {
        if !svc().smoke
            && !self.blocked.get_untracked()
            && self.store.get_untracked().send(job).is_err()
        {
            self.blocked.set(true);
            self.message.set("配置服务不可用，已停止保存".into());
        }
    }
    fn populate(self, c: Config) {
        let i = c.servers.iter().position(|s| s.id == c.selected_id);
        let mode = match c.layout.mode.as_str() {
            "direct" => 1,
            "pve" => 0,
            _ => i.map_or(0, |i| c.servers[i].mode()),
        };
        self.layout.left.set(c.layout.left_visible);
        self.layout.right.set(c.layout.right_visible);
        self.scale.set(c.settings.scale_to_window);
        self.readonly.set(c.settings.view_only);
        self.shared.set(c.settings.shared);
        self.mode.set(mode);
        self.servers.set(c.servers);
        self.select(i);
        self.blocked.set(false);
    }
}
fn workspace() -> impl IntoElement {
    let (tx, mut rx) = mpsc::unbounded_channel();
    let smoke = std::env::args().any(|s| s == "--self-test");
    let service = SERVICES.get_or_init(|| Services {
        canvas: d2d::Mailbox::default(),
        rt: Runtime::new().unwrap(),
        ssh: SshManager::default(),
        sessions: SessionManager::default(),
        keys: CredentialService::default(),
        tx,
        smoke,
    });
    let (store, mut queue) = mpsc::unbounded_channel::<Storage>();
    let d = Desk {
        servers: signal(vec![]),
        selected: signal(None),
        mode: signal(0),
        stage: signal(Stage::Empty),
        layout: Layout::new(),
        modal: signal(None),
        scale: signal(true),
        readonly: signal(false),
        shared: signal(true),
        controlling: signal(false),
        message: signal(String::new()),
        blocked: signal(true),
        conn: Connection::new(),
        store: signal_with(store, SignalEquals::Never),
    };
    service.rt.spawn_blocking(move || {
        if smoke {
            return smoke::start();
        }
        let result = service
            .keys
            .configuration(config::load)
            .and_then(|(v, _)| Config::decode(v));
        let mut durable = match result {
            Ok(c) => c,
            Err(e) => {
                emit(AppEvent::Loaded(Err(e)));
                return;
            }
        };
        emit(AppEvent::Loaded(Ok(durable.clone())));
        while let Some(job) = queue.blocking_recv() {
            let save = match job {
                Storage::Save(save) => save,
                Storage::Flush(tx) => {
                    let _ = tx.send(());
                    continue;
                }
                Storage::Bind(id, server) => {
                    let lease = service.keys.generation(&server);
                    emit(AppEvent::Session(id, Update::Bound(lease)));
                    continue;
                }
                Storage::Forget(id) => {
                    if let Err(e) = service.keys.forget(&id) {
                        emit(AppEvent::Notice(e))
                    }
                    continue;
                }
                Storage::Put(id, g, pass) => {
                    if let Err(e) = service.keys.put(&id, &g, &pass) {
                        emit(AppEvent::Notice(e))
                    }
                    continue;
                }
            };
            let value = serde_json::to_value(&save.config).expect("config");
            let saved = service.keys.configuration(|| {
                config::save(value.clone())?;
                Ok(value)
            });
            let Ok((_, leases)) = saved else {
                emit(AppEvent::StorageError(saved.unwrap_err(), durable));
                break;
            };
            durable = save.config;
            if let Some(old) = save.forget
                && let Err(e) = service.keys.forget(&old)
            {
                emit(AppEvent::Notice(e))
            }
            if let Some((id, pass)) = save.password
                && let Some(gen_id) = leases.get(&id)
                && let Err(e) = service.keys.put(&id, gen_id, &pass)
            {
                emit(AppEvent::Notice(e))
            }
        }
    });
    let ui = Ui::Dark;
    let (ssh, handle) = terminal::panel(ui, d);
    spawn(async move {
        while let Some(e) = rx.recv().await {
            match e {
                AppEvent::Loaded(Ok(c)) => {
                    d.populate(c);
                    if smoke {
                        d.connect()
                    }
                }
                AppEvent::StorageError(e, durable) => {
                    d.stop();
                    d.populate(durable);
                    d.blocked.set(true);
                    d.modal.set(None);
                    d.message
                        .set(format!("{e} · 已恢复上次保存的列表，请重新启动"));
                }
                AppEvent::Loaded(Err(e)) => {
                    d.stop();
                    d.blocked.set(true);
                    d.message.set(format!("{e} · 已停止保存，请重新启动"));
                }
                AppEvent::Notice(e) => d.message.set(e),
                AppEvent::Ssh(e) => handle(e),
                other => d.receive(other),
            }
        }
    });
    effect(move || {
        // A minimized NSH window may still be reported as focused.
        if nsh_core::element::desktop::window_state()
            .is_some_and(|w| !w.focused || !w.visible || w.minimized)
        {
            d.pause()
        }
    });
    let previous = signal(None::<(usize, bool, bool, bool, bool, bool)>);
    effect(move || {
        let now = (
            d.mode.get(),
            d.layout.left.get(),
            d.layout.right.get(),
            d.scale.get(),
            d.readonly.get(),
            d.shared.get(),
        );
        if d.blocked.get() {
            return;
        }
        if let Some(old) = previous.get_untracked()
            && old != now
        {
            if old.4 != now.4 || old.0 != now.0 {
                d.pause()
            }
            d.save(None, None);
        }
        previous.set(Some(now));
    });
    cleanup(move || {
        d.stop();
        service.ssh.shutdown();
        if !smoke {
            let (tx, rx) = std::sync::mpsc::channel();
            if d.store.get_untracked().send(Storage::Flush(tx)).is_ok() {
                let _ = rx.recv_timeout(Duration::from_secs(3));
            }
        }
    });
    let bar = ui
        .workspace_bar(d.layout, d.mode, move || d.open(Modal::Settings))
        .window_drag(true);
    view()
        .flex_1()
        .bg(ui.stage())
        .child(ui.workspace(
            d.layout,
            bar,
            panels::servers(ui, d),
            panels::desktop(ui, d),
            ssh,
        ))
        // Notices must never push the toolbar below the Windows caption buttons.
        .child(when(
            move || !d.message.with(String::is_empty),
            move || {
                row()
                    .px_3()
                    .child(
                        ui.note(move || d.message.get())
                            .text_color(ui.error())
                            .flex_1(),
                    )
                    .child(
                        ui.action(Variant::Secondary, "知道了", move || {
                            d.message.set(String::new())
                        })
                        .disabled(d.blocked),
                    )
            },
        ))
        .child(dialogs::layer(ui, d))
}
