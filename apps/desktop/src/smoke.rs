use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};
static DROP_FIRST: tokio::sync::Notify = tokio::sync::Notify::const_new();
static FIRST_FRAME: AtomicBool = AtomicBool::new(false);
static CLICKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static SSH_OK: AtomicBool = AtomicBool::new(false);
pub fn ssh_complete() {
    SSH_OK.store(true, Ordering::Release)
}
pub fn start() {
    svc().rt.spawn(serve());
    std::thread::sleep(Duration::from_secs(22));
    fail("timeout")
}
async fn serve() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let fixture = json!({
      "servers":[{"id":"abc","name":"LocalVNC · 自检","address":format!("127.0.0.1::{port}"),"securityPolicy":"plain"}],
      "selectedId":"abc"
    });
    emit(AppEvent::Loaded(Config::decode(fixture)));
    if streaming() {
        let (peer, _) = listener.accept().await.unwrap();
        let _ = serve_peer(peer).await;
        fail("rfb");
    }
    let Ok((first, _)) = listener.accept().await else {
        fail("rfb")
    };
    tokio::select! {
        _=serve_peer(first)=>fail("rfb"),
        _=DROP_FIRST.notified()=>{}
    }
    let Ok((second, _)) = listener.accept().await else {
        fail("rfb")
    };
    let _ = serve_peer(second).await;
}
pub fn fail(stage: &str) -> ! {
    std::process::exit(match stage {
        "surface" => 21,
        "timeout" => 22,
        "rfb" => 23,
        "rfb_security" => 24,
        "ssh" => 26,
        _ => 25,
    })
}
fn probe_drag() -> bool {
    std::env::args().any(|s| s == "--probe-drag")
}
pub fn streaming() -> bool {
    static STREAM: OnceLock<bool> = OnceLock::new();
    *STREAM.get_or_init(|| probe_drag() || std::env::args().any(|s| s == "--probe-tiles"))
}
static LAST_DRAWN: AtomicU64 = AtomicU64::new(0);
static DRAWS: AtomicU64 = AtomicU64::new(0);
static PRESENTED: AtomicU64 = AtomicU64::new(0);
static DRAGGING: AtomicBool = AtomicBool::new(false);
static FELL_BACK: AtomicBool = AtomicBool::new(false);

pub fn drew_desktop(serial: u64) {
    // PrintWindow and ordinary repaints can draw the same snapshot repeatedly.
    if LAST_DRAWN.swap(serial, Ordering::Relaxed) != serial {
        DRAWS.fetch_add(1, Ordering::Relaxed);
    }
}
pub fn fell_back() {
    if switch_during_drag() {
        if !DRAGGING.load(Ordering::Acquire) {
            fail("surface")
        }
        println!("fallback-during-drag");
    }
    FELL_BACK.store(true, Ordering::Release);
}
fn switch_during_drag() -> bool {
    static SWITCH: OnceLock<bool> = OnceLock::new();
    *SWITCH.get_or_init(|| std::env::args().any(|a| a == "--probe-drag-switch"))
}
pub fn force_failure() -> bool {
    static FORCE: OnceLock<bool> = OnceLock::new();
    LAST_DRAWN.load(Ordering::Relaxed) != 0
        && (*FORCE.get_or_init(|| std::env::args().any(|a| a == "--probe-d2d-failure"))
            || (switch_during_drag() && DRAGGING.load(Ordering::Acquire)))
}

fn finish() -> ! {
    let draws = DRAWS.load(Ordering::Relaxed);
    let drawn = draws != 0;
    if streaming() {
        println!(
            "frames published={} uniqueD2dDraws={draws}",
            PRESENTED.load(Ordering::Relaxed)
        );
    }
    let fallback = FELL_BACK.load(Ordering::Acquire);
    if drawn != d2d::enabled() {
        std::process::exit(28);
    }
    if fallback != (switch_during_drag() || force_failure()) {
        std::process::exit(29);
    }
    std::process::exit(0)
}

pub fn frame() {
    PRESENTED.fetch_add(1, Ordering::Relaxed);
    if streaming() {
        if !FIRST_FRAME.swap(true, Ordering::AcqRel) {
            svc().rt.spawn(async {
                let seconds = if probe_drag() { 10 } else { 8 };
                tokio::time::sleep(Duration::from_secs(seconds)).await;
                finish()
            });
        }
        return;
    }
    if !FIRST_FRAME.swap(true, Ordering::AcqRel) {
        DROP_FIRST.notify_one();
        return;
    }

    svc().rt.spawn(async {
        tokio::time::sleep(Duration::from_secs(7)).await;
        if std::env::args().any(|s| s == "--probe-ssh") && !SSH_OK.load(Ordering::Acquire) {
            fail("ssh")
        }
        if std::env::args().any(|s| s == "--probe-input") && CLICKS.load(Ordering::Acquire) != 1 {
            std::process::exit(27)
        }
        finish()
    });
}
fn damage_update(tick: u32, color: [u8; 3]) -> Vec<u8> {
    // Resize to a non-tile-aligned screen, then verify a full refresh.
    if tick == 1 {
        let mut msg = vec![0, 0, 0, 1, 0, 0, 0, 0];
        msg.extend(1023u16.to_be_bytes());
        msg.extend(1023u16.to_be_bytes());
        msg.extend((-223i32).to_be_bytes());
        return msg;
    }
    let side = if tick == 0 { 1024 } else { 1023 };
    let partial = tick > 2;
    let mut msg = vec![0, 0, 0, if partial { 2 } else { 1 }];
    let bounds: [u16; 4] = if partial {
        [96, 240, 384, 160]
    } else {
        [0, 0, side, side]
    };
    for v in bounds {
        msg.extend(v.to_be_bytes());
    }
    msg.extend([0, 0, 0, 7, 0x80]);
    msg.extend(color);
    if partial {
        // CopyRect reads the first write in the same FBU, in another tile.
        // The band between them must stay unchanged.
        for v in [96u16, 640, 384, 160] {
            msg.extend(v.to_be_bytes());
        }
        msg.extend(1i32.to_be_bytes());
        msg.extend(96u16.to_be_bytes());
        msg.extend(240u16.to_be_bytes());
    }
    msg
}

async fn desktop<S: AsyncRead + AsyncWrite + Unpin>(mut io: S) -> std::io::Result<()> {
    io.read_u8().await?; // ClientInit
    let mut init = vec![
        0, 2, 0, 2, 32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0,
    ];
    if streaming() {
        init[..4].copy_from_slice(&[4, 0, 4, 0]);
    }
    init.extend_from_slice(&4u32.to_be_bytes());
    init.extend_from_slice(b"F08!");
    io.write_all(&init).await?;
    // Respect the negotiated pixel format/encodings before its first FBU.
    loop {
        match io.read_u8().await? {
            0 => {
                io.read_exact(&mut [0; 19]).await?;
            }
            2 => {
                io.read_u8().await?;
                let count = io.read_u16().await? as usize;
                if count > 1024 {
                    return Err(std::io::ErrorKind::InvalidData.into());
                }
                io.read_exact(&mut vec![0; count * 4]).await?;
            }
            3 => {
                io.read_exact(&mut [0; 9]).await?;
                break;
            }
            _ => return Err(std::io::ErrorKind::InvalidData.into()),
        }
    }
    if streaming() {
        // A static right half and two frequently changing left tiles. Neither
        // color is dark, so a blank paint cannot come from the encoder.
        let damage = std::env::args().any(|s| s == "--probe-damage");
        let drag = probe_drag();
        let sequence = std::env::args().any(|s| s == "--probe-sequence");
        let mut left = false;
        let mut ctrl_drag = false;
        let mut shortcut = false;
        let start = Instant::now();
        for tick in 0u32.. {
            let width: u16 = if tick == 0 { 1024 } else { 512 };
            // A 30 Hz display can show only even frames from a 60 Hz stream.
            // Keep the initial and post-resize reference blue. Encode a
            // sequence in both changing rectangles with a check channel.
            let color = if sequence && tick > 2 {
                let red = 64 + (tick % 128) as u8;
                [red, 255 - red, 153]
            } else if tick % 2 == 0 {
                [51, 102, 153]
            } else {
                [210, 160, 65]
            };
            let mut msg = vec![0, 0, 0, 1, 0, 0, 0, 0];
            msg.extend(width.to_be_bytes());
            msg.extend([4, 0, 0, 0, 0, 7, 0x80]);
            msg.extend(color);
            if damage {
                msg = damage_update(tick, color);
            }
            io.write_all(&msg).await?;
            // The loopback peer sees the actual RFB packets after UI dispatch.
            loop {
                match io.read_u8().await? {
                    3 => break,
                    4 if drag => {
                        // Accept ordinary interleaved KeyEvents. Only report
                        // synthetic gestures, never raw key data.
                        let mut key = [0; 7];
                        io.read_exact(&mut key).await?;
                        if key[3..] == 0xffe3u32.to_be_bytes() {
                            if ctrl_drag && left && key[0] == 0 {
                                println!("ctrl-drag");
                            }
                            ctrl_drag = left && key[0] != 0;
                            shortcut = false;
                        } else if key[3..] == 0xffc9u32.to_be_bytes() {
                            // Ctrl+F12 must complete before Ctrl or the pointer lifts.
                            if shortcut && ctrl_drag && key[0] == 0 {
                                println!("drag-shortcut");
                            }
                            shortcut = ctrl_drag && key[0] != 0;
                        }
                    }
                    5 if drag => {
                        let mask = io.read_u8().await?;
                        left = mask & 1 != 0;
                        DRAGGING.store(left, Ordering::Release);
                        ctrl_drag &= left;
                        shortcut &= left;
                        let x = io.read_u16().await?;
                        let y = io.read_u16().await?;
                        println!("pointer {} {mask} {x} {y}", start.elapsed().as_millis());
                    }
                    _ => return Err(std::io::ErrorKind::InvalidData.into()),
                }
            }
            let mut request = [0; 9];
            io.read_exact(&mut request).await?;
            if damage && tick == 1 && request != [0, 0, 0, 0, 0, 3, 255, 3, 255] {
                fail("surface");
            }
            let interval = if damage && tick == 0 { 300 } else { 10 };
            tokio::time::sleep(Duration::from_millis(interval)).await;
        }
    }
    // One 2x2 raw rectangle, then absolutely no application output.
    let mut frame = vec![0, 0, 0, 1, 0, 0, 0, 0, 0, 2, 0, 2, 0, 0, 0, 0];
    frame.extend_from_slice(&[
        0x33, 0x66, 0x99, 0, 0x33, 0x66, 0x99, 0, 0x33, 0x66, 0x99, 0, 0x33, 0x66, 0x99, 0,
    ]);
    io.write_all(&frame).await?;
    let mut pressed = false;
    while let Ok(kind) = io.read_u8().await {
        match kind {
            3 => {
                io.read_exact(&mut [0; 9]).await?;
            }
            4 => {
                io.read_exact(&mut [0; 7]).await?;
            }
            5 => {
                let mask = io.read_u8().await?;
                let x = io.read_u16().await?;
                let y = io.read_u16().await?;
                if x >= 2 || y >= 2 {
                    fail("surface")
                }
                if pressed && mask == 0 {
                    CLICKS.fetch_add(1, Ordering::Release);
                }
                pressed = mask == 1;
            }
            _ => return Err(std::io::ErrorKind::InvalidData.into()),
        }
    }
    Ok(())
}

async fn serve_peer(mut tcp: TcpStream) -> std::io::Result<()> {
    tcp.write_all(b"RFB 003.008\n").await?;
    tcp.read_exact(&mut [0; 12]).await?;
    // Synthetic VNC challenge only. No system credential lookup.
    tcp.write_all(&[1, 2]).await?;
    if tcp.read_u8().await? != 2 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    tcp.write_all(&[7; 16]).await?;
    tcp.read_exact(&mut [0; 16]).await?;
    tcp.write_all(&0u32.to_be_bytes()).await?;
    desktop(tcp).await
}
