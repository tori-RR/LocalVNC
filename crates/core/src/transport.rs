use crate::error::AppError;
use futures_util::{SinkExt, StreamExt};
use std::time::Duration;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
};
use tokio_tungstenite::{
    connect_async_tls_with_config,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
    Connector, WebSocketStream,
};
pub async fn direct(host: &str, port: u16) -> Result<TcpStream, AppError> {
    let stream = tokio::time::timeout(Duration::from_secs(15), TcpStream::connect((host, port)))
        .await
        .map_err(|_| AppError::new("tcp", "timeout", "VNC 连接超时"))?
        .map_err(|_| AppError::new("tcp", "connect", "无法连接 VNC 服务器"))?;
    configure_vnc_socket(&stream)?;
    Ok(stream)
}
fn configure_vnc_socket(socket: &TcpStream) -> Result<(), AppError> {
    let fail = || AppError::new("tcp", "socket_options", "无法设置 VNC 连接活性检测");
    socket.set_nodelay(true).map_err(|_| fail())?;
    socket2::SockRef::from(socket)
        .set_tcp_keepalive(
            &socket2::TcpKeepalive::new()
                .with_time(Duration::from_secs(15))
                .with_interval(Duration::from_secs(5))
                .with_retries(3),
        )
        .map_err(|_| fail())
}

pub async fn connect_pve(
    url: &str,
    cookie: &str,
    insecure: bool,
    trusted_ca: Option<&[u8]>,
) -> Result<WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>, AppError> {
    let fail = || {
        AppError::new(
            "websocket",
            "connect",
            "PVE 控制台连接失败，请检查网络、票据权限及证书信任",
        )
    };
    let mut request = url.into_client_request().map_err(|_| fail())?;
    request.headers_mut().insert(
        "Cookie",
        HeaderValue::from_str(&format!("PVEAuthCookie={cookie}")).map_err(|_| fail())?,
    );
    let connector = if insecure || trusted_ca.is_some() {
        let mut builder = native_tls::TlsConnector::builder();
        builder
            .danger_accept_invalid_certs(insecure)
            .danger_accept_invalid_hostnames(insecure);
        if let Some(pem) = trusted_ca {
            builder
                .add_root_certificate(native_tls::Certificate::from_pem(pem).map_err(|_| fail())?);
        }
        let tls = builder.build().map_err(|_| fail())?;
        Some(Connector::NativeTls(tls))
    } else {
        None
    };
    let (socket, _) = tokio::time::timeout(
        Duration::from_secs(15),
        connect_async_tls_with_config(request, None, true, connector),
    )
    .await
    .map_err(|_| AppError::new("websocket", "timeout", "连接 PVE 控制台超时"))?
    .map_err(|_| fail())?;
    Ok(socket)
}

// WebSocket boundaries do not coincide with RFB messages. Both bounded
// pumps are owned by the session future, including cancellation.
pub async fn console<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(
    socket: WebSocketStream<S>,
    pipe: tokio::io::DuplexStream,
) -> Result<(), AppError> {
    let (mut tx, mut rx) = socket.split();
    let (mut from, mut to) = tokio::io::split(pipe);
    let closed = || AppError::new("websocket", "transport", "PVE 控制台连接已关闭");
    let incoming = async {
        while let Some(msg) = rx.next().await {
            match msg.map_err(|_| closed())? {
                Message::Binary(b) => to.write_all(&b).await.map_err(|_| closed())?,
                Message::Ping(_) | Message::Pong(_) => continue,
                _ => break,
            }
        }
        Err(closed())
    };
    let outgoing = async {
        let mut buf = [0; 16384];
        loop {
            let n = from.read(&mut buf).await.map_err(|_| closed())?;
            if n == 0 {
                return Err(closed());
            }
            tx.send(Message::Binary(buf[..n].to_vec().into()))
                .await
                .map_err(|_| closed())?;
        }
    };
    tokio::select! {r=incoming=>r,r=outgoing=>r}
}

#[cfg(test)]
mod tests {
    use super::*;
    use localvnc_rfb::{auth::SecurityPolicy, Command, Event, Link};
    use tokio_tungstenite::tungstenite::protocol::Role;
    #[tokio::test]
    async fn pve_fragmented_messages_and_bidirectional_input() {
        let (a, b) = tokio::io::duplex(4096);
        let ws = WebSocketStream::from_raw_socket(a, Role::Client, None).await;
        let mut server = WebSocketStream::from_raw_socket(b, Role::Server, None).await;
        let (stream, pipe) = tokio::io::duplex(256);
        let (commands, rx) = tokio::sync::mpsc::channel(8);
        let (events, mut updates) = tokio::sync::mpsc::unbounded_channel();
        let client = localvnc_rfb::run(
            Link::Console(stream),
            SecurityPolicy::Plain,
            Some("ticket".into()),
            true,
            rx,
            move |e| events.send(e).unwrap(),
        );
        let fixture = async {
            // Split the banner; coalesce challenge, ServerInit and two updates.
            server
                .send(Message::Binary(b"RF".to_vec().into()))
                .await
                .unwrap();
            server.send(Message::Ping(vec![5].into())).await.unwrap();
            let mut bytes = b"B 003.008\n\x01\x02".to_vec();
            bytes.extend([7; 16]);
            bytes.extend([0; 4]);
            bytes.extend([0, 1, 0, 1]);
            bytes.extend([0; 20]);
            bytes.extend([0, 0, 0, 2]);
            bytes.extend([0; 8]);
            bytes.extend((-258i32).to_be_bytes());
            bytes.extend([0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 12, 34, 56, 0]);
            bytes.extend([0, 0, 0, 2, 0, 0, 0, 0, 0, 2, 0, 1]);
            bytes.extend((-223i32).to_be_bytes());
            bytes.extend([0, 0, 0, 0, 0, 2, 0, 1, 0, 0, 0, 7, 0x80, 7, 8, 9]);
            server.send(Message::Binary(bytes.into())).await.unwrap();
            assert!(matches!(updates.recv().await, Some(Event::Connected)));
            let Some(Event::Frame(f)) = updates.recv().await else {
                panic!()
            };
            assert_eq!(&*f.tiles[0], &[12, 34, 56, 255]);
            let Some(Event::Frame(f)) = updates.recv().await else {
                panic!()
            };
            assert_eq!((f.width, f.height), (2, 1));
            assert_eq!(&*f.tiles[0], &[7, 8, 9, 255, 7, 8, 9, 255]);
            commands
                .send(Command::Key {
                    sym: 0xff0d,
                    scan: 28,
                    down: true,
                })
                .await
                .unwrap();
            commands
                .send(Command::Pointer {
                    mask: 1,
                    x: 1,
                    y: 0,
                })
                .await
                .unwrap();
            let mut out = Vec::new();
            while !out.windows(6).any(|p| p == [5, 1, 0, 1, 0, 0]) {
                if let Message::Binary(data) = server.next().await.unwrap().unwrap() {
                    out.extend_from_slice(&data)
                }
            }
            assert_eq!(&out[..13], b"RFB 003.008\n\x02");
            assert_eq!(out[29], 1);
            assert!(out
                .windows(12)
                .any(|b| b == [255, 0, 0, 1, 0, 0, 255, 13, 0, 0, 0, 28]));
        };
        tokio::time::timeout(Duration::from_secs(5), async {
            tokio::select! {
            r=console(ws,pipe)=>panic!("{r:?}"),
            r=client=>panic!("{r:?}"),
            _=fixture=>()
            }
        })
        .await
        .unwrap()
    }
}
