use super::*;
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use std::io::{Read, Write};

pub const LIMIT: usize = 256 * 1024;
const TEXT: u32 = 1;
const CAPS: u32 = 1 << 24;
const REQUEST: u32 = 1 << 25;
const PEEK: u32 = 1 << 26;
const NOTIFY: u32 = 1 << 27;
const PROVIDE: u32 = 1 << 28;

#[derive(Default)]
pub(crate) struct Clipboard {
    caps: u32,
    offer: Option<String>,
    pending: bool,
}
fn packet(data: &[u8], extended: bool) -> Vec<u8> {
    let n = data.len() as i32;
    let mut out = vec![6, 0, 0, 0];
    out.extend(if extended { -n } else { n }.to_be_bytes());
    out.extend(data);
    out
}
fn ext(flags: u32, body: &[u8]) -> Vec<u8> {
    packet(&[&flags.to_be_bytes()[..], body].concat(), true)
}
impl Clipboard {
    pub fn clear_offer(&mut self) {
        self.offer = None;
        self.pending = false;
    }
    pub fn send(&mut self, text: String, emit: &impl Fn(Event)) -> Vec<u8> {
        if text.len() > LIMIT || text.contains('\0') || text.is_empty() {
            emit(Event::Notice("剪贴板内容为空、含空字符或超过 256 KiB"));
            return vec![];
        }
        if self.caps & TEXT != 0 && self.caps & REQUEST != 0 && self.caps & NOTIFY != 0 {
            self.offer = Some(text);
            return ext(NOTIFY | TEXT, &[]);
        }
        if text.chars().any(|c| c as u32 > 255) {
            emit(Event::Notice("远端未协商 Unicode 剪贴板"));
            return vec![];
        }
        packet(&text.chars().map(|c| c as u8).collect::<Vec<_>>(), false)
    }
    pub fn request(&mut self) -> Vec<u8> {
        if self.caps & TEXT == 0 || self.caps & REQUEST == 0 {
            return vec![];
        }
        self.pending = true;
        ext(
            if self.caps & PEEK != 0 {
                PEEK
            } else {
                REQUEST | TEXT
            },
            &[],
        )
    }
    pub async fn receive(
        &mut self,
        r: &mut (impl AsyncRead + Unpin),
        emit: &impl Fn(Event),
    ) -> Result<Vec<u8>, AppError> {
        r.read_exact(&mut [0; 3]).await?;
        let n = r.read_i32().await?;
        let len = n.unsigned_abs() as usize;
        if len > 1024 * 1024 {
            return Err(invalid());
        }
        let data = decode::bytes(r, len).await?;
        if n >= 0 {
            if len > LIMIT
                || data
                    .iter()
                    .map(|b| if *b > 127 { 2 } else { 1 })
                    .sum::<usize>()
                    > LIMIT
            {
                emit(Event::Notice("远端剪贴板超过 256 KiB"))
            } else {
                emit(Event::Clipboard(data.into_iter().map(char::from).collect()))
            }
            return Ok(vec![]);
        }
        let flags = u32::from_be_bytes(data.get(..4).ok_or_else(invalid)?.try_into().unwrap());
        let text = flags & TEXT != 0;
        if flags & CAPS != 0 {
            self.caps = flags;
            return Ok(ext(
                CAPS | REQUEST | PEEK | NOTIFY | PROVIDE | TEXT,
                &0u32.to_be_bytes(),
            ));
        }
        match flags & 0xff000000 {
            PEEK => return Ok(ext(NOTIFY | u32::from(self.offer.is_some()), &[])),
            REQUEST if text => {
                if let Some(offer) = self.offer.take() {
                    let mut normalized = offer.replace("\r\n", "\n").replace('\n', "\r\n");
                    if normalized.len() > LIMIT {
                        emit(Event::Notice("转换换行符后超过 256 KiB"));
                        return Ok(ext(NOTIFY, &[]));
                    }
                    normalized.push('\0');
                    let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
                    z.write_all(&(normalized.len() as u32).to_be_bytes())?;
                    z.write_all(normalized.as_bytes())?;
                    return Ok(ext(PROVIDE | TEXT, &z.finish()?));
                }
            }
            NOTIFY => {
                self.offer = None;
                if self.pending && text {
                    return Ok(ext(REQUEST | TEXT, &[]));
                }
            }
            PROVIDE if text => {
                self.pending = false;
                let mut z = ZlibDecoder::new(&data[4..]);
                let mut header = [0; 4];
                z.read_exact(&mut header).map_err(|_| invalid())?;
                let size = u32::from_be_bytes(header) as usize;
                if size > LIMIT + 1 {
                    emit(Event::Notice("远端剪贴板超过 256 KiB"));
                    return Ok(vec![]);
                }
                let mut buf = vec![0; size];
                z.read_exact(&mut buf).map_err(|_| invalid())?;
                if buf.last() == Some(&0) {
                    buf.pop();
                }
                if let Ok(value) = String::from_utf8(buf)
                    && value.len() <= LIMIT
                    && !value.contains('\0')
                {
                    emit(Event::Clipboard(value.replace("\r\n", "\n")))
                } else {
                    emit(Event::Notice("远端剪贴板文本无效"))
                }
            }
            _ => (),
        }
        Ok(vec![])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn unicode_roundtrip_requires_an_explicit_offer() {
        let mut clip = Clipboard::default();
        let request = ext(REQUEST | TEXT, &[]);
        let ignore = |_| {};
        assert!(
            clip.receive(&mut &request[1..], &ignore)
                .await
                .unwrap()
                .is_empty()
        );
        let caps = ext(CAPS | TEXT | PROVIDE | NOTIFY | REQUEST | PEEK, &[0; 4]);
        clip.receive(&mut &caps[1..], &ignore).await.unwrap();
        assert_eq!(clip.request(), ext(PEEK, &[]));
        let note = clip.send("中文\n🦀".into(), &ignore);
        assert_eq!(note, ext(NOTIFY | TEXT, &[]));
        let packet = clip.receive(&mut &request[1..], &ignore).await.unwrap();
        let got = std::cell::RefCell::new(String::new());
        clip.receive(&mut &packet[1..], &|e| {
            if let Event::Clipboard(t) = e {
                got.replace(t);
            }
        })
        .await
        .unwrap();
        assert_eq!(&*got.borrow(), "中文\n🦀");
        assert!(
            clip.receive(&mut &request[1..], &ignore)
                .await
                .unwrap()
                .is_empty()
        )
    }
    #[test]
    fn legacy_clipboard_is_latin1_and_bounded() {
        let mut clip = Clipboard::default();
        assert_eq!(clip.send("é".into(), &|_| {}), packet(&[233], false));
        assert!(clip.send("测试".into(), &|_| {}).is_empty());
        assert!(clip.send("x".repeat(LIMIT + 1), &|_| {}).is_empty());
    }
}
