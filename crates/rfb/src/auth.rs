use crate::*;
use openssl::{
    bn::{BigNum, BigNumContext},
    dh::Dh,
    error::ErrorStack,
    symm::{Cipher, Crypter, Mode},
};
use serde::Deserialize;
use zeroize::Zeroizing;
const VNC_AUTH: u8 = 2;
const NONE: u8 = 1;
const VENCRYPT: u8 = 19;
const ARD: u8 = 30;
const TLS_VNC: u32 = 258;

#[derive(Clone, Copy, Debug, Deserialize, serde::Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum SecurityPolicy {
    PreferTls,
    RequireTls,
    Plain,
}

fn protocol_error(message: impl Into<String>) -> AppError {
    AppError::new("rfb_security", "protocol", message)
}
fn unsupported(message: &str) -> AppError {
    AppError::new("rfb_security", "unsupported_security", message)
}

fn version(banner: &[u8; 12]) -> Result<u8, AppError> {
    if &banner[..8] != b"RFB 003."
        || banner[11] != b'\n'
        || !banner[8..11].iter().all(u8::is_ascii_digit)
    {
        return Err(protocol_error("VNC 协议版本不受支持"));
    }
    let minor = (banner[8] - b'0') as u16 * 100
        + (banner[9] - b'0') as u16 * 10
        + (banner[10] - b'0') as u16;
    match minor {
        7 => Ok(7),
        8 | 889 => Ok(8), // Apple's RFB 003.889 uses the 3.8 handshake.
        3.. => Ok(3),
        _ => Err(protocol_error("VNC 协议版本过旧")),
    }
}

fn choose_security(types: &[u8], policy: SecurityPolicy) -> Result<u8, AppError> {
    if policy != SecurityPolicy::Plain && types.contains(&VENCRYPT) {
        return Ok(VENCRYPT);
    }
    if policy == SecurityPolicy::RequireTls {
        return Err(unsupported("服务器没有提供 TLSVnc 加密认证"));
    }
    // As in TigerVNC, the server's order decides between supported non-TLS
    // schemes. Preserve the existing explicit TLS preference/requirement above.
    if let Some(selected) = types
        .iter()
        .find(|kind| matches!(**kind, VNC_AUTH | NONE | ARD))
    {
        return Ok(*selected);
    }
    Err(unsupported("服务器没有提供当前策略支持的认证方式"))
}

fn ard_key_length(header: &[u8; 4]) -> Result<usize, AppError> {
    let length = u16::from_be_bytes([header[2], header[3]]) as usize;
    if !(128..=1024).contains(&length) {
        return Err(protocol_error("macOS 认证密钥长度不受支持"));
    }
    Ok(length)
}

fn check_auth_result(status: u32) -> Result<(), AppError> {
    match status {
        0 => Ok(()),
        1 => Err(AppError::new("rfb_auth", "unauthorized", "VNC 认证失败")),
        2 => Err(AppError::new(
            "rfb_auth",
            "limited",
            "服务器已限制认证重试，请稍后再连接。",
        )),
        _ => Err(AppError::new(
            "rfb_auth",
            "protocol",
            "服务器返回未知认证结果。",
        )),
    }
}

fn crypto(_: ErrorStack) -> AppError {
    protocol_error("认证加密失败")
}
fn blocks(cipher: Cipher, key: &[u8], data: &[u8]) -> Result<Vec<u8>, ErrorStack> {
    let mut enc = Crypter::new(cipher, Mode::Encrypt, key, None)?;
    enc.pad(false);
    let mut out = vec![0; data.len() + cipher.block_size()];
    let n = enc.update(data, &mut out)?;
    let size = n + enc.finalize(&mut out[n..])?;
    out.truncate(size);
    Ok(out)
}
// VNCAuth uses the first eight password bytes, least significant bit first.
// EDE with identical keys is DES, supported by OpenSSL 3's default provider.
fn vnc(password: &str, challenge: &[u8]) -> Result<Vec<u8>, AppError> {
    let mut key = Zeroizing::new([0u8; 24]);
    for (i, ch) in password.chars().take(8).enumerate() {
        let byte = (ch as u32 as u8).reverse_bits();
        for start in [0, 8, 16] {
            key[start + i] = byte
        }
    }
    blocks(Cipher::des_ede3_ecb(), &key[..], challenge).map_err(crypto)
}
fn apple(g: u16, p: &[u8], peer: &[u8], user: &str, pass: &str) -> Result<Vec<u8>, AppError> {
    if [user, pass]
        .iter()
        .any(|x| x.is_empty() || x.len() > 63 || x.contains('\0'))
    {
        return Err(protocol_error("macOS 用户名和密码必须为 1–63 字节"));
    }
    let width = p.len();
    let prime = BigNum::from_slice(p).map_err(crypto)?;
    let remote = BigNum::from_slice(peer).map_err(crypto)?;
    let generator = BigNum::from_u32(g.into()).map_err(crypto)?;
    let mut ctx = BigNumContext::new_secure().map_err(crypto)?;
    let mut upper = prime.to_owned().map_err(crypto)?;
    upper.sub_word(1).map_err(crypto)?;
    if prime.num_bits() < 1024
        || !prime.is_odd()
        || g < 2
        || remote.num_bits() < 2
        || remote >= upper
        || !prime.is_prime(32, &mut ctx).map_err(crypto)?
    {
        return Err(protocol_error("macOS 认证参数无效"));
    }
    let dh = Dh::from_pqg(prime, None, generator)
        .and_then(|x| x.generate_key())
        .map_err(crypto)?;
    let mut shared = BigNum::new_secure().map_err(crypto)?;
    let mut exponent = dh.private_key().to_owned().map_err(crypto)?;
    exponent.set_const_time();
    shared
        .mod_exp(&remote, &exponent, dh.prime_p(), &mut ctx)
        .map_err(crypto)?;
    exponent.clear();
    if shared.num_bits() < 2 || shared >= upper {
        return Err(protocol_error("macOS 密钥协商失败"));
    }
    let fixed = Zeroizing::new(shared.to_vec_padded(width as i32).map_err(crypto)?);
    shared.clear();
    let key = openssl::hash::hash(openssl::hash::MessageDigest::md5(), &fixed).map_err(crypto)?;
    let mut payload = Zeroizing::new([0u8; 128]);
    openssl::rand::rand_bytes(&mut payload[..]).map_err(crypto)?;
    for (offset, text) in [(0, user), (64, pass)] {
        payload[offset..offset + text.len()].copy_from_slice(text.as_bytes());
        payload[offset + text.len()] = 0;
    }
    let mut reply = blocks(Cipher::aes_128_ecb(), &key, &payload[..]).map_err(crypto)?;
    reply.extend(
        dh.public_key()
            .to_vec_padded(width as i32)
            .map_err(crypto)?,
    );
    Ok(reply)
}

pub(crate) async fn login(
    link: Link,
    policy: SecurityPolicy,
    mut ticket: Option<String>,
    rx: &mut Receiver<Command>,
    emit: &impl Fn(Event),
) -> Result<Wire, AppError> {
    let mut wire: Wire = match link {
        Link::Direct(s) => Box::new(s),
        Link::Console(s) => Box::new(s),
    };
    let mut banner = [0; 12];
    wire.read_exact(&mut banner).await?;
    let v = version(&banner)?;
    wire.write_all(format!("RFB 003.00{v}\n").as_bytes())
        .await?;
    let mut method = if v == 3 {
        let t = wire.read_u32().await?;
        if !matches!(t, 1 | 2) || policy == SecurityPolicy::RequireTls {
            return Err(unsupported("RFB 3.3 不支持所选认证策略"));
        }
        t as u8
    } else {
        let count = wire.read_u8().await?;
        let mut list = vec![0; count as usize];
        wire.read_exact(&mut list).await?;
        let choice = choose_security(&list, policy)?;
        wire.write_u8(choice).await?;
        choice
    };
    if method == VENCRYPT {
        if wire.read_u16().await? != 2 {
            return Err(unsupported("不支持的 VeNCrypt 版本"));
        }
        wire.write_u16(2).await?;
        if wire.read_u8().await? != 0 {
            return Err(protocol_error("VeNCrypt 协商失败"));
        }
        let n = wire.read_u8().await?;
        let mut found = false;
        for _ in 0..n {
            found |= wire.read_u32().await? == TLS_VNC;
        }
        if !found {
            return Err(unsupported("服务器未提供 TLSVnc，不会自动降级"));
        }
        wire.write_u32(TLS_VNC).await?;
        if wire.read_u8().await? != 1 {
            return Err(protocol_error("服务器没有启动 TLS"));
        }
        let tcp = wire
            .into_tcp()
            .ok_or_else(|| unsupported("控制台不支持嵌套 TLS"))?;
        wire = Box::new(
            tlsanon::AnonTls::connect(tcp)
                .await
                .map_err(|e| e.app_error())?
                .0,
        );
        method = VNC_AUTH;
    }
    if method != NONE {
        let mut hdr = [0; 4];
        let len = if method == ARD {
            wire.read_exact(&mut hdr).await?;
            ard_key_length(&hdr)? * 2
        } else {
            16
        };
        let mut data = vec![0; len];
        wire.read_exact(&mut data).await?;
        let (user, pass) = if let Some(pass) = ticket.take() {
            if method == ARD {
                return Err(unsupported("PVE 控制台认证不匹配"));
            }
            (String::new(), pass)
        } else {
            emit(Event::Credentials(method == ARD));
            loop {
                match rx.recv().await {
                    Some(Command::Login(u, p)) => break (u, p),
                    None => return Err(AppError::cancelled()),
                    _ => continue,
                }
            }
        };
        let pass = Zeroizing::new(pass);
        let reply = if method == ARD {
            let g = u16::from_be_bytes([hdr[0], hdr[1]]);
            tokio::task::spawn_blocking(move || {
                apple(g, &data[..len / 2], &data[len / 2..], &user, &pass)
            })
            .await
            .map_err(|_| protocol_error("认证任务失败"))??
        } else {
            vnc(&pass, &data)?
        };
        wire.write_all(&reply).await?;
    }
    if method != NONE || v >= 8 {
        check_auth_result(wire.read_u32().await?)?
    }
    Ok(wire)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn none_security_uses_the_correct_result_boundary() {
        for minor in [3, 7, 8] {
            let (client, mut server) = tokio::io::duplex(128);
            let banner = format!("RFB 003.00{minor}\n");
            server.write_all(banner.as_bytes()).await.unwrap();
            if minor == 3 {
                server.write_u32(1).await.unwrap()
            } else {
                server.write_all(&[1, 1]).await.unwrap()
            }
            if minor == 8 {
                server.write_u32(0).await.unwrap()
            }
            server.write_u16(1920).await.unwrap();
            let (_tx, mut rx) = mpsc::channel(1);
            let mut wire = login(
                Link::Console(client),
                SecurityPolicy::Plain,
                None,
                &mut rx,
                &|_| panic!(),
            )
            .await
            .unwrap();
            assert_eq!(wire.read_u16().await.unwrap(), 1920);
            let mut echoed = [0; 12];
            server.read_exact(&mut echoed).await.unwrap();
            assert_eq!(echoed, banner.as_bytes());
            if minor != 3 {
                assert_eq!(server.read_u8().await.unwrap(), 1)
            }
        }
    }
    #[test]
    fn security_policy_and_versions() {
        assert_eq!(version(b"RFB 003.889\n").unwrap(), 8);
        assert_eq!(version(b"RFB 003.007\n").unwrap(), 7);
        assert!(version(b"RFB 003.xxx\n").is_err());
        assert!(choose_security(&[2], SecurityPolicy::RequireTls).is_err());
        assert_eq!(
            choose_security(&[2, 19], SecurityPolicy::PreferTls).unwrap(),
            19
        );
        assert_eq!(
            choose_security(&[19, 30, 2], SecurityPolicy::Plain).unwrap(),
            30
        );
        assert!(ard_key_length(&[0, 2, 0, 5]).is_err());
        assert_eq!(check_auth_result(2).unwrap_err().code, "limited")
    }
    #[test]
    fn vnc_known_answer() {
        assert_eq!(
            vnc("", &[0; 16]).unwrap(),
            [0x8c, 0xa6, 0x4d, 0xe9, 0xc1, 0xb1, 0x23, 0xa7].repeat(2)
        );
        assert_eq!(
            vnc("123456789", &[9; 16]).unwrap(),
            vnc("12345678", &[9; 16]).unwrap()
        );
    }
    #[test]
    fn ard_synthetic_server_verifies_both_fields() {
        let server = Dh::get_2048_256().unwrap().generate_key().unwrap();
        let p = server.prime_p().to_vec();
        let g = 2;
        let mut peer = BigNum::new().unwrap();
        let mut ctx = BigNumContext::new().unwrap();
        peer.mod_exp(
            &BigNum::from_u32(g).unwrap(),
            server.private_key(),
            server.prime_p(),
            &mut ctx,
        )
        .unwrap();
        let reply = apple(g as u16, &p, &peer.to_vec(), "测试", "fixture").unwrap();
        let mut secret = BigNum::new().unwrap();
        secret
            .mod_exp(
                &BigNum::from_slice(&reply[128..]).unwrap(),
                server.private_key(),
                server.prime_p(),
                &mut ctx,
            )
            .unwrap();
        let key = openssl::hash::hash(
            openssl::hash::MessageDigest::md5(),
            &secret.to_vec_padded(p.len() as i32).unwrap(),
        )
        .unwrap();
        let mut c = Crypter::new(Cipher::aes_128_ecb(), Mode::Decrypt, &key, None).unwrap();
        c.pad(false);
        let mut out = [0; 144];
        assert_eq!(c.update(&reply[..128], &mut out).unwrap(), 128);
        assert_eq!(&out[..7], "测试\0".as_bytes());
        assert_eq!(&out[64..72], b"fixture\0");
        assert!(apple(2, &p, &[1], "u", "p").is_err());
        assert!(apple(2, &p, &peer.to_vec(), &"你".repeat(22), "p").is_err());
    }
    #[tokio::test]
    async fn tls_login_uses_one_handshake_and_defers_prompt() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let server = async {
            peer.write_all(b"RFB 003.008\n").await.unwrap();
            peer.read_exact(&mut [0; 12]).await.unwrap();
            peer.write_all(&[2, 2, 19]).await.unwrap();
            assert_eq!(peer.read_u8().await.unwrap(), 19);
            peer.write_u16(2).await.unwrap();
            assert_eq!(peer.read_u16().await.unwrap(), 2);
            peer.write_all(&[0, 1, 0, 0, 1, 2]).await.unwrap();
            assert_eq!(peer.read_u32().await.unwrap(), 258);
            peer.write_u8(1).await.unwrap();
            let mut tls = tlsanon::test_accept(peer).await;
            tls.write_all(&[8; 16]).await.unwrap();
            let mut reply = [0; 16];
            tls.read_exact(&mut reply).await.unwrap();
            assert_eq!(&reply[..], vnc("fixture", &[8; 16]).unwrap());
            tls.write_u32(0).await.unwrap();
        };
        let (tx, mut rx) = mpsc::channel(2);
        let emit = |e| {
            assert!(matches!(e, Event::Credentials(false)));
            tx.try_send(Command::Login(String::new(), "fixture".into()))
                .unwrap()
        };
        let client = login(
            Link::Direct(tcp),
            SecurityPolicy::RequireTls,
            None,
            &mut rx,
            &emit,
        );
        let (_, result) = tokio::join!(server, client);
        result.unwrap();
    }
}
