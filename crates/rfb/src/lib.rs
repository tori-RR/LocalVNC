//! RFB client. No window, clipboard, credential-store or browser dependencies.
pub mod auth;
mod clipboard;
mod decode;
mod error;
pub mod tlsanon;
use auth::SecurityPolicy;
pub use error::AppError;
use std::sync::Arc;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream},
    net::TcpStream,
    sync::mpsc::Receiver,
};
pub enum Link {
    Direct(TcpStream),
    Console(DuplexStream),
}
trait Stream: AsyncRead + AsyncWrite + Send + Unpin {
    fn into_tcp(self: Box<Self>) -> Option<TcpStream> {
        None
    }
}
impl Stream for TcpStream {
    fn into_tcp(self: Box<Self>) -> Option<TcpStream> {
        Some(*self)
    }
}
impl Stream for DuplexStream {}
impl Stream for tokio_openssl::SslStream<TcpStream> {}
type Wire = Box<dyn Stream>;
impl From<std::io::Error> for AppError {
    fn from(e: std::io::Error) -> Self {
        if tlsanon::io_error(e) == tlsanon::TlsError::Security {
            return tlsanon::TlsError::Security.app_error();
        }
        Self::new("rfb", "transport", "远程连接已中断")
    }
}
fn invalid() -> AppError {
    AppError::new("rfb", "protocol", "远程画面格式无效或超出限制")
}
pub enum Command {
    Login(String, String),
    Key { down: bool, sym: u32, scan: u32 },
    Pointer { mask: u8, x: u16, y: u16 },
    Copy(String),
    Paste,
    Pause,
}
pub enum Event {
    Credentials(bool),
    Connected,
    Frame(Frame),
    Clipboard(String),
    Offered,
    Notice(&'static str),
}
#[derive(Clone)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub tiles: Vec<Arc<[u8]>>,
    pub cursor: Option<Cursor>,
    predecessor: u64,
    serial: u64,
    damage: Vec<Option<decode::Rect>>,
}

/// A strided RGBA8 region of an immutable tile. Destination coordinates are
/// absolute framebuffer pixels. The first byte is the top-left source pixel.
pub struct Upload<'a> {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub pixels: &'a [u8],
}

impl Frame {
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// The tiny damage bounds are valid relative to the preceding snapshot
    /// only. If the UI skipped snapshots, compare shared tile identities with
    /// the last successful upload and repair *all* differing tiles.
    pub fn uploads<'a>(&'a self, previous: Option<&'a Frame>) -> impl Iterator<Item = Upload<'a>> {
        let previous = previous.filter(|f| (f.width, f.height) == (self.width, self.height));
        let consecutive = previous.is_some_and(|f| f.serial == self.predecessor);
        let (w, h) = (self.width as usize, self.height as usize);
        let cols = w.div_ceil(TILE);
        self.tiles.iter().enumerate().filter_map(move |(i, bytes)| {
            if previous.is_some_and(|f| Arc::ptr_eq(&f.tiles[i], bytes)) {
                return None;
            }
            let x = i % cols * TILE;
            let y = i / cols * TILE;
            let tile = decode::Rect {
                x,
                y,
                w: (w - x).min(TILE),
                h: (h - y).min(TILE),
            };
            let r = if consecutive {
                self.damage[i].unwrap_or(tile)
            } else {
                tile
            };
            let pitch = tile.w * 4;
            let offset = (r.y - y) * pitch + (r.x - x) * 4;
            Some(Upload {
                x: r.x as u32,
                y: r.y as u32,
                width: r.w as u32,
                height: r.h as u32,
                pitch: pitch as u32,
                pixels: &bytes[offset..],
            })
        })
    }
}

#[derive(Clone)]
pub struct Cursor {
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
    pub pixels: Arc<[u8]>,
}
pub const TILE: usize = 512;

pub use clipboard::LIMIT as CLIPBOARD_LIMIT;
use decode::{Decoder, Screen};
use tokio::io::BufReader;
use tokio::sync::mpsc;

fn request(screen: &Screen, incremental: bool) -> Vec<u8> {
    let mut msg = vec![3, incremental as u8, 0, 0, 0, 0];
    msg.extend((screen.w as u16).to_be_bytes());
    msg.extend((screen.h as u16).to_be_bytes());
    msg
}
const EXT_CLIP: i32 = 0xc0a1e5ceu32 as i32;
async fn init(io: &mut Wire, shared: bool) -> Result<Screen, AppError> {
    io.write_u8(shared as u8).await?;
    let w = io.read_u16().await?;
    let h = io.read_u16().await?;
    io.read_exact(&mut [0; 16]).await?;
    let n = io.read_u32().await? as usize;
    if n > 1024 * 1024 {
        return Err(invalid());
    }
    decode::bytes(io, n).await?;
    let screen = Screen::new(w as usize, h as usize)?;
    // Little-endian RGBX. Tight and ZRLE compact pixels are RGB.
    let mut msg = vec![
        0, 0, 0, 0, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 0, 8, 16, 0, 0, 0,
    ];
    let enc: [i32; 16] = [
        1, 7, 16, 5, 6, 2, 0, -260, -223, -308, -224, -239, -258, EXT_CLIP, -254, -25,
    ];
    msg.extend([2, 0, 0, enc.len() as u8]);
    for kind in enc {
        msg.extend(kind.to_be_bytes())
    }
    msg.extend(request(&screen, false));
    io.write_all(&msg).await?;
    Ok(screen)
}
enum Server {
    Bytes(Vec<u8>),
    Qemu,
    Clipboard(Vec<u8>),
}
async fn receive(
    mut r: impl AsyncRead + Unpin,
    mut screen: Screen,
    tx: mpsc::Sender<Server>,
    emit: &impl Fn(Event),
) -> Result<(), AppError> {
    let mut decoder = Decoder::new();
    let send = |msg| async { tx.send(msg).await.map_err(|_| AppError::cancelled()) };
    loop {
        match r.read_u8().await? {
            0 => {
                r.read_u8().await?;
                let count = r.read_u16().await?;
                let mut resized = false;
                for _ in 0..count {
                    let b = decode::rect(&mut r).await?;
                    match r.read_i32().await? {
                        -224 => break,
                        -258 => send(Server::Qemu).await?,
                        -239 => screen.cursor(b, &mut r).await?,
                        enc @ (-223 | -308) => {
                            if enc == -308 {
                                let n = r.read_u8().await? as usize;
                                decode::bytes(&mut r, 3 + 16 * n).await?;
                                if b.x == 1 && b.y != 0 {
                                    continue;
                                }
                            }
                            if screen.w != b.w || screen.h != b.h {
                                screen = Screen::new(b.w, b.h)?;
                                resized = true
                            }
                        }
                        kind => decoder.draw(&mut screen, b, kind, &mut r).await?,
                    }
                }
                send(Server::Bytes(request(&screen, !resized))).await?;
                emit(Event::Frame(screen.snapshot()));
            }
            1 => {
                r.read_u8().await?;
                r.read_u16().await?;
                let n = r.read_u16().await?;
                decode::bytes(&mut r, n as usize * 6).await?;
            }
            2 => (),
            3 => {
                let mut header = [0; 7];
                r.read_exact(&mut header).await?;
                let n = i32::from_be_bytes(header[3..].try_into().unwrap()).unsigned_abs() as usize;
                if n > 1024 * 1024 {
                    return Err(invalid());
                }
                let mut body = header.to_vec();
                body.extend(decode::bytes(&mut r, n).await?);
                send(Server::Clipboard(body)).await?;
            }
            _ => return Err(invalid()),
        }
    }
}
fn key(down: bool, sym: u32, scan: u32, qemu: bool) -> Vec<u8> {
    let ext = qemu && scan != 0;
    let mut msg = if ext {
        vec![255, 0, 0, down as u8]
    } else {
        vec![4, down as u8, 0, 0]
    };
    msg.extend(sym.to_be_bytes());
    if ext {
        msg.extend(scan.to_be_bytes())
    }
    msg
}
pub async fn run(
    link: Link,
    policy: SecurityPolicy,
    ticket: Option<String>,
    shared: bool,
    mut rx: Receiver<Command>,
    emit: impl Fn(Event) + Sync,
) -> Result<(), AppError> {
    let mut io = auth::login(link, policy, ticket, &mut rx, &emit).await?;
    let screen = init(&mut io, shared).await?;
    emit(Event::Connected);
    let (rd, mut wr) = tokio::io::split(io);
    let (tx, mut server) = mpsc::channel(8);
    let mut qemu = false;
    let mut clip = clipboard::Clipboard::default();
    // Never cancel a partial read to send a key or mouse event.
    let input = async {
        loop {
            let packet = tokio::select! {
                // Consume already-decoded capability changes before user input.
                biased;
                Some(msg) = server.recv() => match msg {
                    Server::Qemu => { qemu=true; continue },
                    Server::Bytes(bytes) => bytes,
                    Server::Clipboard(bytes) => clip.receive(&mut bytes.as_slice(), &emit).await?,
                },
                cmd = rx.recv() => match cmd.ok_or_else(AppError::cancelled)? {
                    Command::Login(..) => continue,
                    Command::Key { down,sym,scan } => key(down,sym,scan,qemu),
                    Command::Pointer { mask,x,y } => {
                        let mut packet=vec![5,mask];
                        packet.extend(x.to_be_bytes());
                        packet.extend(y.to_be_bytes());
                        packet
                    },
                    Command::Copy(text) => {
                        let data=clip.send(text,&emit);
                        if !data.is_empty(){
                            wr.write_all(&data).await?;
                            emit(Event::Offered);
                        }
                        continue
                    },
                    Command::Paste => clip.request(),
                    Command::Pause => { clip.clear_offer(); continue }
                }
            };
            wr.write_all(&packet).await?;
        }
    };
    tokio::select! {r=receive(BufReader::with_capacity(65536,rd),screen,tx,&emit)=>r,r=input=>r}
}
