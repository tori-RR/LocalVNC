use super::*;
use localvnc_rfb::{self as rfb, Command, Event};
type Latest = Arc<std::sync::Mutex<Option<rfb::Frame>>>;

pub enum AppEvent {
    Loaded(Result<Config, String>),
    StorageError(String, Config),
    Notice(String),
    Ssh(SshEvent),
    Session(String, Update),
}
pub enum Update {
    Bound(Result<String, String>),
    Expired,
    Native(Event),
    Frame(Latest),
    Password(bool, Option<String>),
    Error(AppError),
    Timeout(u32),
    Retry,
    Stable,
}
fn dispatch(id: String, u: Update) {
    emit(AppEvent::Session(id, u))
}
fn later(id: String, seconds: u64, u: Update) {
    svc().rt.spawn(async move {
        tokio::time::sleep(Duration::from_secs(seconds)).await;
        dispatch(id, u)
    });
}
#[derive(Clone, Copy)]
pub struct Connection {
    id: Signal<String>,
    pub mounted: Signal<String>,
    pub surface: surface::Surface,
    sender: Signal<Option<mpsc::Sender<Command>>>,
    deadline: Signal<u32>,
    waiting: Signal<bool>,
    rejected: Signal<std::collections::HashSet<String>>,
    pub(crate) lease: Signal<Option<String>>,
    pub(crate) remember: Signal<Option<(String, String, String)>>,
    recovery: Signal<Option<(Instant, usize)>>,
}
impl Connection {
    pub fn new() -> Self {
        Self {
            id: signal(String::new()),
            mounted: signal(String::new()),
            surface: surface::Surface::new(),
            sender: signal_with(None, SignalEquals::Never),
            deadline: signal(0),
            waiting: signal(false),
            rejected: signal(std::collections::HashSet::new()),
            lease: signal(None),
            remember: signal(None),
            recovery: signal(None),
        }
    }
    fn arm(self) {
        self.deadline.update(|n| *n = n.wrapping_add(1));
        self.waiting.set(false);
        later(
            self.id.get_untracked(),
            60,
            Update::Timeout(self.deadline.get_untracked()),
        );
    }
    fn clear(self) {
        svc().sessions.stop(&self.id.get_untracked());
        self.id.set(String::new());
        self.mounted.set(String::new());
        self.sender.set(None);
        self.surface.clear();
        self.remember.set(None);
        self.lease.set(None);
        self.waiting.set(false);
    }
}
fn matching_auth(s: &Server, account_required: bool) -> bool {
    s.mode() == 0 || account_required != s.username.is_empty()
}
fn transient(e: &AppError) -> bool {
    matches!(
        (e.stage, e.code),
        ("rfb" | "tls", "transport")
            | ("tcp", "connect" | "timeout")
            | ("rfb_init" | "rfb_security", "timeout")
    )
}
fn delay(attempt: usize, elapsed: Duration) -> Option<u64> {
    let wait = [1, 2, 3, 5, 8][attempt.min(4)];
    (elapsed + Duration::from_secs(wait) < Duration::from_secs(60)).then_some(wait)
}
async fn run(
    id: &str,
    s: Server,
    pass: String,
    shared: bool,
    rx: mpsc::Receiver<Command>,
) -> Result<(), AppError> {
    let latest: Latest = Arc::default();
    let emit = move |event| {
        let update = match event {
            Event::Frame(f) => {
                // The slot holds a complete snapshot with shared immutable tiles. Never
                // queue stale frames, and never skip a wire delta in the decoder.
                if latest.lock().unwrap().replace(f).is_some() {
                    return;
                }
                Update::Frame(latest.clone())
            }
            e => Update::Native(e),
        };
        dispatch(id.to_owned(), update)
    };
    if s.mode() == 0 {
        let ca = pve_trust::load(&s.origin)?;
        let ticket = pve::open_console(
            &s.origin,
            &s.node,
            s.vmid,
            &s.username,
            &pass,
            s.insecure,
            ca.as_deref(),
        )
        .await?;
        let ws = transport::connect_pve(
            &ticket.websocket_url,
            &ticket.cookie,
            s.insecure,
            ca.as_deref(),
        )
        .await?;
        let (client, pipe) = tokio::io::duplex(256 * 1024);
        tokio::select! {
        r=transport::console(ws,pipe)=>r,
        r=rfb::run(rfb::Link::Console(client),SecurityPolicy::Plain,Some(ticket.vnc_password),shared,rx,emit)=>r,
        }
    } else {
        let ep = address::parse(&s.address)
            .map_err(|e| AppError::new("address", "invalid_address", e))?;
        let tcp = transport::direct(&ep.host, ep.port).await?;
        rfb::run(
            rfb::Link::Direct(tcp),
            s.security_policy,
            None,
            shared,
            rx,
            emit,
        )
        .await
    }
}
impl Desk {
    pub fn send(self, m: Command) {
        if let Some(tx) = self.conn.sender.get_untracked()
            && let Err(mpsc::error::TrySendError::Full(_)) = tx.try_send(m)
        {
            self.fail(AppError::new(
                "rfb",
                "transport",
                "远程输入队列已满，连接已中止",
            ));
        }
    }
    pub fn stop(self) {
        self.conn.clear();
        self.conn.recovery.set(None);
        self.controlling.set(false);
        if matches!(
            self.modal.get_untracked(),
            Some(Modal::Auth(_) | Modal::Clipboard(_))
        ) {
            self.modal.set(None)
        }
        self.stage.set(if self.selected.get_untracked().is_some() {
            Stage::Ready
        } else {
            Stage::Empty
        });
    }
    pub fn connect(self) {
        if self.blocked.get_untracked() {
            return;
        }
        match self.stage.get_untracked() {
            Stage::Empty => self.open(Modal::Server),
            Stage::Ready | Stage::Error => {
                self.message.set(String::new());
                self.start()
            }
            _ => self.stop(),
        }
    }
    fn start(self) {
        let Some(s) = self.current() else { return };
        self.stage.set(Stage::Connecting);
        self.conn.id.set(svc().sessions.begin());
        self.conn.arm();
        let id = self.conn.id.get_untracked();
        if let Some((since, _)) = self.conn.recovery.get_untracked() {
            let remaining = Duration::from_secs(60).saturating_sub(since.elapsed());
            svc().rt.spawn(async move {
                tokio::time::sleep(remaining).await;
                dispatch(id, Update::Expired)
            });
        }
        if svc().smoke {
            if s.id != "abc" || !s.address.starts_with("127.0.0.1::") || s.mode() != 1 {
                smoke::fail("target")
            }
            self.prepare(s, String::new())
        } else {
            self.enqueue(Storage::Bind(self.conn.id.get_untracked(), s.id));
        }
    }
    fn bound(self, s: Server) {
        if s.mode() == 0 {
            self.credentials(false)
        } else {
            self.prepare(s, String::new())
        }
    }
    fn prepare(self, s: Server, password: String) {
        let id = self.conn.id.get_untracked();
        let (tx, rx) = mpsc::channel(512);
        self.conn.sender.set(Some(tx));
        let shared = self.shared.get_untracked();
        svc().rt.spawn(async move {
            if let Err(e) = svc()
                .sessions
                .run(&id, run(&id, s, password, shared, rx))
                .await
            {
                dispatch(id, Update::Error(e))
            }
        });
    }
    fn credentials(self, account_required: bool) {
        let Some(s) = self.current() else { return };
        if self.conn.waiting.get_untracked() {
            return;
        }
        self.conn.waiting.set(true);
        let id = self.conn.id.get_untracked();
        let eligible = !svc().smoke
            && !self.conn.rejected.with(|ids| ids.contains(&s.id))
            && matching_auth(&s, account_required);
        svc().rt.spawn_blocking(move || {
            let pass = if eligible && secrets::saved(&s.id).unwrap_or(false) {
                secrets::read(&s.id).ok()
            } else {
                None
            };
            dispatch(id, Update::Password(account_required, pass))
        });
    }
    pub fn submit(self, username: String, password: String, remember: bool) {
        let Some(s) = self.current() else { return };
        self.modal.set(None);
        self.conn.arm();
        if remember && !svc().smoke {
            match self.conn.lease.get_untracked() {
                Some(g) => self
                    .conn
                    .remember
                    .set(Some((username.clone(), password.clone(), g))),
                None => self.message.set("凭据绑定失效，请重新连接".into()),
            }
        }
        if s.mode() == 0 {
            self.prepare(s, password)
        } else {
            self.send(Command::Login(username, password))
        }
    }
    fn authenticated(self) {
        self.stage.set(Stage::Connected);
        if let Some(s) = self.current() {
            self.conn.rejected.update(|ids| {
                ids.remove(&s.id);
            });
        }
        later(self.conn.id.get_untracked(), 10, Update::Stable);
        let Some((user, pass, lease)) = self.conn.remember.get_untracked() else {
            return;
        };
        self.conn.remember.set(None);
        let Some(s) = self.current() else { return };
        if s.mode() == 1 && user != s.username {
            let new = uuid();
            self.servers.update(|v| {
                if let Some(item) = v.iter_mut().find(|x| x.id == s.id) {
                    item.username = user;
                    item.id = new.clone()
                }
            });
            self.save(Some(s.id), Some((new, pass)));
        } else {
            self.enqueue(Storage::Put(s.id, lease, pass));
        }
    }
    fn fail(self, e: AppError) {
        let c = self.conn;
        if let Some(s) = self.current() {
            if matches!(e.code, "unauthorized" | "limited") {
                c.rejected.update(|ids| {
                    ids.insert(s.id.clone());
                })
            }
            if s.mode() == 1
                && transient(&e)
                && (self.stage.get_untracked() == Stage::Connected
                    || c.recovery.get_untracked().is_some())
            {
                let (since, n) = c.recovery.get_untracked().unwrap_or((Instant::now(), 0));
                if let Some(wait) = delay(n, since.elapsed()) {
                    c.clear();
                    self.controlling.set(false);
                    self.modal.set(None);
                    c.recovery.set(Some((since, n + 1)));
                    self.stage.set(Stage::Retry);
                    let token = uuid();
                    c.id.set(token.clone());
                    later(token, wait, Update::Retry);
                    return;
                }
            }
        }
        if svc().smoke {
            smoke::fail(e.stage)
        }
        self.stop();
        self.stage.set(Stage::Error);
        self.message.set(e.safe_message)
    }
    pub fn receive(self, event: AppEvent) {
        let AppEvent::Session(id, u) = event else {
            return;
        };
        let c = self.conn;
        if id != c.id.get_untracked() || id.is_empty() {
            return;
        }
        match u {
            Update::Bound(Ok(lease)) => {
                c.lease.set(Some(lease));
                if let Some(s) = self.current() {
                    self.bound(s)
                }
            }
            Update::Bound(Err(e)) => self.fail(AppError::new("credentials", "unbound", e)),
            Update::Expired
                if c.recovery.get_untracked().is_some()
                    && self.stage.get_untracked() != Stage::Connected =>
            {
                self.fail(AppError::new(
                    "recovery",
                    "expired",
                    "自动重连已超时，请手动重试",
                ))
            }
            Update::Native(Event::Credentials(account)) => self.credentials(account),
            Update::Native(Event::Connected) => {
                self.authenticated();
                c.mounted.set(id)
            }
            Update::Native(Event::Offered) => {
                if self.modal.get_untracked() == Some(Modal::Clipboard(true)) {
                    self.modal.set(None);
                    c.surface.draft.set(String::new());
                }
            }
            Update::Native(Event::Clipboard(text)) => c.surface.remote.set(text),
            Update::Native(Event::Notice(text)) => self.message.set(text.into()),
            Update::Frame(slot) => {
                let pending = slot.lock().unwrap().take();
                if let Some(f) = pending {
                    if svc().smoke
                        && !smoke::streaming()
                        && (self.controlling.get_untracked()
                            || f.width != 2
                            || f.height != 2
                            || f.tiles[0][..] != [0x33, 0x66, 0x99, 255].repeat(4))
                    {
                        smoke::fail("surface")
                    }
                    c.surface.present(f);
                    if svc().smoke {
                        smoke::frame()
                    }
                }
            }
            Update::Native(Event::Frame(_)) => unreachable!(),
            Update::Password(true, Some(pass)) if !account(&pass) => {
                c.recovery.set(None);
                self.open(Modal::Auth(true))
            }
            Update::Password(need, Some(pass)) => {
                if let Some(s) = self.current() {
                    self.submit(
                        if need || s.mode() == 0 {
                            s.username
                        } else {
                            String::new()
                        },
                        pass,
                        false,
                    )
                }
            }
            Update::Password(false, None) if svc().smoke => {
                self.submit(String::new(), "fixture".into(), false)
            }
            Update::Password(need, None) => {
                c.recovery.set(None);
                self.open(Modal::Auth(need))
            }
            Update::Error(e) => self.fail(e),
            Update::Timeout(n)
                if self.stage.get_untracked() == Stage::Connecting
                    && !c.waiting.get_untracked()
                    && n == c.deadline.get_untracked() =>
            {
                self.fail(AppError::new("rfb_init", "timeout", "建立远程桌面超时"))
            }
            Update::Stable => c.recovery.set(None),
            Update::Retry => self.start(),
            _ => (),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_password_never_crosses_schemes() {
        let mut s = Server::default();
        assert!(matching_auth(&s, false));
        assert!(!matching_auth(&s, true));
        s.username = "user".into();
        assert!(matching_auth(&s, true));
        assert!(!matching_auth(&s, false));
    }
    #[test]
    fn recovery_limits() {
        assert_eq!(
            (0..6)
                .map(|i| delay(i, Duration::ZERO).unwrap())
                .collect::<Vec<_>>(),
            [1, 2, 3, 5, 8, 8]
        );
        assert_eq!(delay(5, Duration::from_secs(52)), None);
        assert!(!transient(&AppError::new("rfb_auth", "unauthorized", "")));
        assert!(transient(&AppError::new("tcp", "timeout", "")));
    }
}
