use super::*;
use flate2::{Decompress, FlushDecompress};

const MAX_PIXELS: usize = 16_777_216;
#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub x: usize,
    pub y: usize,
    pub w: usize,
    pub h: usize,
}
impl Rect {
    fn size(self) -> usize {
        self.w * self.h
    }
    fn check(self, w: usize, h: usize) -> Result<(), AppError> {
        if self.w == 0 || self.h == 0 || self.x + self.w > w || self.y + self.h > h {
            return Err(invalid());
        }
        Ok(())
    }
    fn tiles(self, size: usize) -> impl Iterator<Item = Rect> {
        (0..self.h).step_by(size).flat_map(move |y| {
            (0..self.w).step_by(size).map(move |x| Rect {
                x: self.x + x,
                y: self.y + y,
                w: size.min(self.w - x),
                h: size.min(self.h - y),
            })
        })
    }
}
pub(crate) async fn rect(r: &mut (impl AsyncRead + Unpin)) -> Result<Rect, AppError> {
    Ok(Rect {
        x: r.read_u16().await? as _,
        y: r.read_u16().await? as _,
        w: r.read_u16().await? as _,
        h: r.read_u16().await? as _,
    })
}
pub(crate) struct Screen {
    pub w: usize,
    pub h: usize,
    pixels: Vec<u8>,
    tiles: Vec<Arc<[u8]>>,
    last_serial: u64,
    dirty: Vec<Option<Rect>>,
    cursor: Option<Cursor>,
}
impl Screen {
    pub fn new(w: usize, h: usize) -> Result<Self, AppError> {
        if w == 0 || h == 0 || w * h > MAX_PIXELS {
            return Err(invalid());
        }
        let n = w.div_ceil(TILE) * h.div_ceil(TILE);
        let mut pixels = vec![0; w * h * 4];
        pixels[3..].iter_mut().step_by(4).for_each(|v| *v = 255);
        Ok(Self {
            w,
            h,
            pixels,
            tiles: vec![Arc::default(); n],
            last_serial: 0,
            dirty: vec![None; n],
            cursor: None,
        })
    }
    fn mark(&mut self, b: Rect) {
        let cols = self.w.div_ceil(TILE);
        for row in b.y / TILE..=(b.y + b.h - 1) / TILE {
            for col in b.x / TILE..=(b.x + b.w - 1) / TILE {
                let (x, y) = (col * TILE, row * TILE);
                let mut left = b.x.max(x);
                let mut top = b.y.max(y);
                let mut right = (b.x + b.w).min(x + TILE);
                let mut bottom = (b.y + b.h).min(y + TILE);
                let damage = &mut self.dirty[row * cols + col];
                if let Some(old) = damage {
                    left = left.min(old.x);
                    top = top.min(old.y);
                    right = right.max(old.x + old.w);
                    bottom = bottom.max(old.y + old.h);
                }
                *damage = Some(Rect {
                    x: left,
                    y: top,
                    w: right - left,
                    h: bottom - top,
                });
            }
        }
    }
    fn row(&self, b: Rect, y: usize) -> std::ops::Range<usize> {
        let start = ((b.y + y) * self.w + b.x) * 4;
        start..start + b.w * 4
    }
    fn put(&mut self, b: Rect, src: &[u8], stride: usize) {
        for (y, line) in src.chunks_exact(b.w * stride).enumerate() {
            let range = self.row(b, y);
            for (d, s) in self.pixels[range]
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(line.chunks_exact(stride))
            {
                d[..3].copy_from_slice(&s[..3])
            }
        }
    }
    fn fill(&mut self, b: Rect, p: [u8; 3]) {
        for y in 0..b.h {
            let range = self.row(b, y);
            for d in self.pixels[range].as_chunks_mut::<4>().0.iter_mut() {
                d[..3].copy_from_slice(&p)
            }
        }
    }
    fn copy(&mut self, b: Rect, src: Rect) -> Result<(), AppError> {
        src.check(self.w, self.h)?;
        for i in 0..b.h {
            let y = if b.y > src.y { b.h - 1 - i } else { i };
            let from = self.row(src, y);
            let to = self.row(b, y).start;
            self.pixels.copy_within(from, to);
        }
        Ok(())
    }
    pub fn snapshot(&mut self) -> Frame {
        let all = Rect {
            x: 0,
            y: 0,
            w: self.w,
            h: self.h,
        };
        // A fresh screen needs every tile even when the first update is partial.
        if self.tiles[0].is_empty() {
            self.mark(all);
        }
        let count = self.dirty.len();
        let damage = std::mem::replace(&mut self.dirty, vec![None; count]);
        for (i, t) in all.tiles(TILE).enumerate() {
            if damage[i].is_none() {
                continue;
            }
            let mut bytes = Vec::with_capacity(t.size() * 4);
            for y in 0..t.h {
                bytes.extend_from_slice(&self.pixels[self.row(t, y)])
            }
            self.tiles[i] = bytes.into();
        }
        // IDs also distinguish reconnects and resize cycles at identical dimensions.
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let serial = NEXT.fetch_add(1, Ordering::Relaxed);
        Frame {
            predecessor: std::mem::replace(&mut self.last_serial, serial),
            serial,
            damage,
            width: self.w as _,
            height: self.h as _,
            tiles: self.tiles.clone(),
            cursor: self.cursor.clone(),
        }
    }
    pub async fn cursor(
        &mut self,
        b: Rect,
        r: &mut (impl AsyncRead + Unpin),
    ) -> Result<(), AppError> {
        if b.w > 512 || b.h > 512 {
            return Err(invalid());
        }
        if b.size() == 0 {
            self.cursor = None;
            return Ok(());
        }
        let mut pixels = bytes(r, b.size() * 4).await?;
        let stride = b.w.div_ceil(8);
        let mask = bytes(r, b.h * stride).await?;
        for (i, p) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = i % b.w;
            p[3] = if mask[i / b.w * stride + x / 8] & (128 >> (x % 8)) != 0 {
                255
            } else {
                0
            };
        }
        self.cursor = Some(Cursor {
            x: b.x as _,
            y: b.y as _,
            w: b.w as _,
            h: b.h as _,
            pixels: pixels.into(),
        });
        Ok(())
    }
}
pub(crate) async fn bytes(
    r: &mut (impl AsyncRead + Unpin),
    len: usize,
) -> Result<Vec<u8>, AppError> {
    if len > MAX_PIXELS * 4 {
        return Err(invalid());
    }
    let mut out = vec![0; len];
    r.read_exact(&mut out).await?;
    Ok(out)
}
async fn pixel(r: &mut (impl AsyncRead + Unpin), size: usize) -> Result<[u8; 3], AppError> {
    let mut p = [0; 4];
    r.read_exact(&mut p[..size]).await?;
    Ok([p[0], p[1], p[2]])
}
fn inflate(z: &mut Decompress, input: &[u8], max: usize) -> Result<Vec<u8>, AppError> {
    let mut result = Vec::new();
    let mut buf = [0; 16384];
    let mut pos = 0;
    loop {
        let (i, o) = (z.total_in(), z.total_out());
        let status = z
            .decompress(&input[pos..], &mut buf, FlushDecompress::Sync)
            .map_err(|_| invalid())?;
        let n = (z.total_out() - o) as usize;
        pos += (z.total_in() - i) as usize;
        if result.len() + n > max {
            return Err(invalid());
        }
        result.extend_from_slice(&buf[..n]);
        if status == flate2::Status::StreamEnd {
            z.reset(true);
            if pos != input.len() {
                return Err(invalid());
            }
            break;
        }
        if pos == input.len() && n < buf.len() {
            break;
        }
        if n == 0 && i == z.total_in() {
            return Err(invalid());
        }
    }
    Ok(result)
}
pub(crate) struct Decoder {
    tight: [Decompress; 4],
    zrle: Decompress,
    zlib: Decompress,
}
impl Decoder {
    pub fn new() -> Self {
        Self {
            tight: std::array::from_fn(|_| Decompress::new(true)),
            zrle: Decompress::new(true),
            zlib: Decompress::new(true),
        }
    }
    pub async fn draw(
        &mut self,
        s: &mut Screen,
        b: Rect,
        kind: i32,
        r: &mut (impl AsyncRead + Unpin),
    ) -> Result<(), AppError> {
        b.check(s.w, s.h)?;
        s.mark(b);
        match kind {
            0 => {
                for y in 0..b.h {
                    let line = s.row(b, y);
                    let row = &mut s.pixels[line];
                    r.read_exact(row).await?;
                    row[3..].iter_mut().step_by(4).for_each(|x| *x = 255)
                }
            }
            1 => {
                let src = Rect {
                    x: r.read_u16().await? as _,
                    y: r.read_u16().await? as _,
                    ..b
                };
                s.copy(b, src)?
            }
            2 => {
                let n = r.read_u32().await? as usize;
                if n > b.size() {
                    return Err(invalid());
                }
                s.fill(b, pixel(r, 4).await?);
                for _ in 0..n {
                    let c = pixel(r, 4).await?;
                    let mut t = rect(r).await?;
                    t.check(b.w, b.h)?;
                    t.x += b.x;
                    t.y += b.y;
                    s.fill(t, c)
                }
            }
            5 => hextile(s, b, r).await?,
            6 | 16 => {
                let n = r.read_u32().await? as usize;
                let input = bytes(r, n).await?;
                if kind == 6 {
                    let raw = inflate(&mut self.zlib, &input, b.size() * 4)?;
                    if raw.len() != b.size() * 4 {
                        return Err(invalid());
                    }
                    s.put(b, &raw, 4)
                } else {
                    let raw = inflate(&mut self.zrle, &input, b.size() * 5 + 4096)?;
                    zrle(s, b, &raw)?;
                }
            }
            7 | -260 => self.tight(s, b, r).await?,
            _ => return Err(invalid()),
        }
        Ok(())
    }
    async fn tight(
        &mut self,
        s: &mut Screen,
        b: Rect,
        r: &mut (impl AsyncRead + Unpin),
    ) -> Result<(), AppError> {
        let ctl = r.read_u8().await?;
        for (i, z) in self.tight.iter_mut().enumerate() {
            if ctl & (1 << i) != 0 {
                z.reset(true)
            }
        }
        let mode = ctl >> 4;
        match mode {
            8 => s.fill(b, pixel(r, 3).await?),
            9 | 10 => {
                let n = compact(r).await?;
                let data = bytes(r, n).await?;
                let fmt = if mode == 9 {
                    image::ImageFormat::Jpeg
                } else {
                    image::ImageFormat::Png
                };
                let mut reader = image::ImageReader::with_format(std::io::Cursor::new(data), fmt);
                let mut lim = image::Limits::default();
                lim.max_image_width = Some(b.w as _);
                lim.max_image_height = Some(b.h as _);
                lim.max_alloc = Some(160 * 1024 * 1024);
                reader.limits(lim);
                let img = reader.decode().map_err(|_| invalid())?;
                if img.width() != b.w as u32 || img.height() != b.h as u32 {
                    return Err(invalid());
                }
                s.put(b, &img.into_rgb8(), 3);
            }
            0..=7 => {
                let filter = if mode & 4 != 0 { r.read_u8().await? } else { 0 };
                let mut palette = Vec::new();
                let len = match filter {
                    0 | 2 => b.size() * 3,
                    1 => {
                        let count = r.read_u8().await? as usize + 1;
                        for _ in 0..count {
                            palette.push(pixel(r, 3).await?)
                        }
                        if count == 2 {
                            b.w.div_ceil(8) * b.h
                        } else {
                            b.size()
                        }
                    }
                    _ => return Err(invalid()),
                };
                let mut raw = if len < 12 {
                    bytes(r, len).await?
                } else {
                    let n = compact(r).await?;
                    let input = bytes(r, n).await?;
                    inflate(&mut self.tight[(mode & 3) as usize], &input, len)?
                };
                if raw.len() != len {
                    return Err(invalid());
                }
                if filter == 1 {
                    let mut data = &raw[..];
                    packed(
                        s,
                        b,
                        &mut data,
                        &palette,
                        if palette.len() == 2 { 1 } else { 8 },
                    )?;
                } else {
                    if filter == 2 {
                        gradient(&mut raw, b.w)
                    }
                    s.put(b, &raw, 3);
                }
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }
}
fn gradient(buf: &mut [u8], w: usize) {
    for i in 0..buf.len() {
        let up = if i >= w * 3 { buf[i - w * 3] as i16 } else { 0 };
        let left = if i % (w * 3) >= 3 {
            buf[i - 3] as i16
        } else {
            0
        };
        let diag = if i >= w * 3 && i % (w * 3) >= 3 {
            buf[i - w * 3 - 3] as i16
        } else {
            0
        };
        buf[i] = buf[i].wrapping_add((up + left - diag).clamp(0, 255) as u8)
    }
}
async fn compact(r: &mut (impl AsyncRead + Unpin)) -> Result<usize, AppError> {
    let a = r.read_u8().await? as usize;
    if a < 128 {
        return Ok(a);
    }
    let b = r.read_u8().await? as usize;
    let c = if b < 128 {
        0
    } else {
        r.read_u8().await? as usize
    };
    Ok((a & 127) | ((b & 127) << 7) | (c << 14))
}
async fn hextile(
    s: &mut Screen,
    b: Rect,
    r: &mut (impl AsyncRead + Unpin),
) -> Result<(), AppError> {
    let mut bg = [0; 3];
    let mut fg = bg;
    for t in b.tiles(16) {
        let flags = r.read_u8().await?;
        if flags & 1 != 0 {
            s.put(t, &bytes(r, t.size() * 4).await?, 4);
            continue;
        }
        if flags & 2 != 0 {
            bg = pixel(r, 4).await?
        }
        if flags & 4 != 0 {
            fg = pixel(r, 4).await?
        }
        s.fill(t, bg);
        if flags & 8 == 0 {
            continue;
        }
        for _ in 0..r.read_u8().await? {
            if flags & 16 != 0 {
                fg = pixel(r, 4).await?
            }
            let xy = r.read_u8().await? as usize;
            let wh = r.read_u8().await? as usize;
            let mut part = Rect {
                x: xy >> 4,
                y: xy & 15,
                w: 1 + (wh >> 4),
                h: 1 + (wh & 15),
            };
            part.check(t.w, t.h)?;
            part.x += t.x;
            part.y += t.y;
            s.fill(part, fg);
        }
    }
    Ok(())
}
fn take<'a>(buf: &mut &'a [u8], n: usize) -> Result<&'a [u8], AppError> {
    let (value, tail) = buf.split_at_checked(n).ok_or_else(invalid)?;
    *buf = tail;
    Ok(value)
}
fn packed(
    s: &mut Screen,
    b: Rect,
    buf: &mut &[u8],
    pal: &[[u8; 3]],
    bits: usize,
) -> Result<(), AppError> {
    for y in 0..b.h {
        let line = take(buf, (b.w * bits).div_ceil(8))?;
        for x in 0..b.w {
            let bit = x * bits;
            let index = (line[bit / 8] >> (8 - bits - bit % 8)) as usize & ((1 << bits) - 1);
            let pos = ((b.y + y) * s.w + b.x + x) * 4;
            s.pixels[pos..pos + 3].copy_from_slice(pal.get(index).ok_or_else(invalid)?)
        }
    }
    Ok(())
}
fn zrle(s: &mut Screen, b: Rect, mut buf: &[u8]) -> Result<(), AppError> {
    for t in b.tiles(64) {
        let mode = take(&mut buf, 1)?[0];
        if mode == 0 {
            s.put(t, take(&mut buf, t.size() * 3)?, 3);
            continue;
        }
        if matches!(mode, 17..=127 | 129) {
            return Err(invalid());
        }
        let mut pal = Vec::<[u8; 3]>::new();
        for _ in 0..mode & 127 {
            pal.push(take(&mut buf, 3)?.try_into().unwrap())
        }
        if mode == 1 {
            s.fill(t, pal[0]);
            continue;
        }
        if mode < 128 {
            packed(
                s,
                t,
                &mut buf,
                &pal,
                match mode {
                    2 => 1,
                    3 | 4 => 2,
                    _ => 4,
                },
            )?;
            continue;
        }
        let mut pos = 0;
        while pos < t.size() {
            let (color, run) = if mode == 128 {
                (<[u8; 3]>::try_from(take(&mut buf, 3)?).unwrap(), true)
            } else {
                let code = take(&mut buf, 1)?[0];
                (
                    *pal.get((code & 127) as usize).ok_or_else(invalid)?,
                    code > 127,
                )
            };
            let mut count = 1;
            if run {
                loop {
                    let n = take(&mut buf, 1)?[0] as usize;
                    count += n;
                    if count > t.size() {
                        return Err(invalid());
                    }
                    if n < 255 {
                        break;
                    }
                }
            }
            if pos + count > t.size() {
                return Err(invalid());
            }
            for i in pos..pos + count {
                let start = ((t.y + i / t.w) * s.w + t.x + i % t.w) * 4;
                s.pixels[start..start + 3].copy_from_slice(&color)
            }
            pos += count;
        }
    }
    if !buf.is_empty() {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn area(w: usize, h: usize) -> Rect {
        Rect { x: 0, y: 0, w, h }
    }

    // Model CopyFromMemory on an opaque RGBA buffer, including strided,
    // non-origin rectangles. The result must equal the decoder's full screen.
    fn paint(dst: &mut [u8], frame: &Frame, prev: Option<&Frame>) -> usize {
        let mut count = 0;
        for p in frame.uploads(prev) {
            let row = p.width as usize * 4;
            for y in 0..p.height as usize {
                let start = ((y + p.y as usize) * frame.width as usize + p.x as usize) * 4;
                let off = y * p.pitch as usize;
                dst[start..start + row].copy_from_slice(&p.pixels[off..off + row]);
                count += row;
            }
        }
        count
    }

    #[test]
    fn uploads_clip_at_tile_seams_and_preserve_row_pitch() {
        let mut s = Screen::new(515, 519).unwrap();
        let mut dst = vec![0; s.w * s.h * 4];
        let a = s.snapshot();
        assert_eq!(paint(&mut dst, &a, None), s.w * s.h * 4);
        let r = Rect {
            x: 509,
            y: 510,
            w: 6,
            h: 9,
        };
        s.fill(r, [90, 42, 1]);
        s.mark(r);
        let b = s.snapshot();
        assert_eq!(b.uploads(Some(&a)).count(), 4);
        assert_eq!(paint(&mut dst, &b, Some(&a)), r.size() * 4);
        assert_eq!(dst, s.pixels);
        let unchanged = s.snapshot();
        assert_eq!(paint(&mut dst, &unchanged, Some(&b)), 0);
        assert_eq!(paint(&mut dst, &unchanged, None), s.w * s.h * 4);
    }

    #[test]
    fn uploads_merge_damage_and_recover_skipped_deltas() {
        let mut s = Screen::new(1025, 512).unwrap();
        let mut dst = s.pixels.clone();
        let initial = s.snapshot();
        for x in [4, 12, 1024] {
            let r = Rect {
                x,
                y: 5,
                w: 1,
                h: 2,
            };
            s.fill(r, [10, 20, 30]);
            s.mark(r);
        }
        let a = s.snapshot();
        let mut immediate = dst.clone();
        // The two marks in the first tile cover nine columns. The last
        // column belongs to a separate one-pixel-wide edge tile.
        assert_eq!(paint(&mut immediate, &a, Some(&initial)), (9 + 1) * 2 * 4);
        assert_eq!(immediate, s.pixels);
        let r = Rect {
            x: 61,
            y: 101,
            w: 128,
            h: 128,
        };
        s.mark(r);
        s.fill(r, [25, 75, 112]);
        let b = s.snapshot();
        assert_eq!(paint(&mut immediate, &b, Some(&a)), 65536);
        assert_eq!(immediate, s.pixels);
        // Skip a. Partial damage from b alone would lose all three marks.
        assert_eq!(paint(&mut dst, &b, Some(&initial)), (512 + 1) * 512 * 4);
        assert_eq!(dst, s.pixels);
    }

    #[test]
    fn resize_and_session_change_invalidate_old_uploads() {
        let mut s = Screen::new(517, 18).unwrap();
        let a = s.snapshot();
        let mut other = Screen::new(517, 18).unwrap();
        let _first = other.snapshot();
        let r = area(1, 1);
        other.fill(r, [60, 70, 80]);
        other.mark(r);
        let b = other.snapshot();
        let mut dst = vec![1; other.pixels.len()];
        assert_eq!(paint(&mut dst, &b, Some(&a)), other.pixels.len());
        assert_eq!(dst, other.pixels);
        let mut resized = Screen::new(9, 513).unwrap();
        let c = resized.snapshot();
        dst.resize(resized.pixels.len(), 3);
        assert_eq!(paint(&mut dst, &c, Some(&b)), resized.pixels.len());
        assert_eq!(dst, resized.pixels);
    }

    #[tokio::test]
    async fn updates_share_only_unchanged_tiles() {
        let mut s = Screen::new(514, 2).unwrap();
        let mut d = Decoder::new();
        let a = s.snapshot();
        d.draw(&mut s, area(2, 1), 0, &mut &[1, 2, 3, 0, 4, 5, 6, 0][..])
            .await
            .unwrap();
        let b = s.snapshot();
        assert_eq!(&b.tiles[0][..8], &[1, 2, 3, 255, 4, 5, 6, 255]);
        assert!(!Arc::ptr_eq(&a.tiles[0], &b.tiles[0]));
        assert!(Arc::ptr_eq(&a.tiles[1], &b.tiles[1]));
        d.draw(
            &mut s,
            Rect {
                x: 511,
                ..area(2, 1)
            },
            1,
            &mut &[0, 0, 0, 0][..],
        )
        .await
        .unwrap();
        let c = s.snapshot();
        assert_eq!(&c.tiles[1][..4], &[4, 5, 6, 255]);
        assert_eq!(&b.tiles[1][..4], &[0, 0, 0, 255]);
    }
    #[tokio::test]
    async fn jpeg_and_png_require_exact_dimensions() {
        for (ctl, fmt) in [
            (0x90, image::ImageFormat::Jpeg),
            (0xa0, image::ImageFormat::Png),
        ] {
            let img = image::RgbImage::from_pixel(2, 1, image::Rgb([50, 100, 150]));
            let mut buf = std::io::Cursor::new(Vec::new());
            img.write_to(&mut buf, fmt).unwrap();
            let data = buf.into_inner();
            let mut packet = vec![ctl];
            if data.len() < 128 {
                packet.push(data.len() as u8)
            } else {
                packet.extend([data.len() as u8 | 128, (data.len() >> 7) as u8])
            }
            packet.extend(data);
            let mut d = Decoder::new();
            let mut screen = Screen::new(2, 1).unwrap();
            d.draw(&mut screen, area(2, 1), 7, &mut packet.as_slice())
                .await
                .unwrap();
            assert!(screen.pixels[0].abs_diff(50) < 5);
            assert!(
                d.draw(&mut screen, area(1, 1), 7, &mut packet.as_slice())
                    .await
                    .is_err()
            );
        }
    }
    #[test]
    fn sparse_4k_updates_replace_only_dirty_tiles() {
        let mut s = Screen::new(3840, 2160).unwrap();
        let a = s.snapshot();
        let update = Rect {
            x: 500,
            y: 510,
            w: 16,
            h: 4,
        };
        s.fill(update, [20, 90, 140]);
        s.mark(update);
        let b = s.snapshot();
        assert_eq!(a.tiles.len(), 40);
        assert_eq!(
            a.tiles
                .iter()
                .zip(&b.tiles)
                .filter(|(x, y)| !Arc::ptr_eq(x, y))
                .count(),
            4
        );
    }
    #[test]
    fn overlap_is_memmove() {
        let mut s = Screen::new(1, 3).unwrap();
        s.put(area(1, 3), &[1, 0, 0, 2, 0, 0, 3, 0, 0], 3);
        s.copy(Rect { y: 1, ..area(1, 2) }, area(1, 2)).unwrap();
        assert_eq!(s.pixels[8], 2)
    }
    #[tokio::test]
    async fn palette_tiles_and_cursor_mask() {
        let mut s = Screen::new(3, 1).unwrap();
        let mut d = Decoder::new();
        d.draw(
            &mut s,
            area(3, 1),
            7,
            &mut &[0x40, 1, 1, 1, 2, 3, 4, 5, 6, 0xa0][..],
        )
        .await
        .unwrap();
        assert_eq!(s.pixels, [4, 5, 6, 255, 1, 2, 3, 255, 4, 5, 6, 255]);
        d.draw(
            &mut s,
            area(3, 1),
            5,
            &mut &[14, 7, 8, 9, 0, 1, 2, 3, 0, 1, 16, 0][..],
        )
        .await
        .unwrap();
        assert_eq!(s.pixels, [7, 8, 9, 255, 1, 2, 3, 255, 7, 8, 9, 255]);
        s.cursor(area(2, 1), &mut &[1, 2, 3, 0, 4, 5, 6, 0, 128][..])
            .await
            .unwrap();
        assert_eq!(&*s.cursor.unwrap().pixels, &[1, 2, 3, 255, 4, 5, 6, 0])
    }
    #[test]
    fn zrle_plain_and_palette_runs() {
        let mut s = Screen::new(3, 1).unwrap();
        zrle(&mut s, area(3, 1), &[128, 8, 2, 3, 2]).unwrap();
        assert_eq!(s.pixels[8], 8);
        zrle(&mut s, area(3, 1), &[130, 1, 2, 3, 4, 5, 6, 129, 1, 0]).unwrap();
        assert_eq!(s.pixels, [4, 5, 6, 255, 4, 5, 6, 255, 1, 2, 3, 255]);
        assert!(zrle(&mut s, area(3, 1), &[128, 1, 2, 3, 3]).is_err())
    }
    #[tokio::test]
    async fn tight_consecutive_sync_flush_then_reset() {
        use flate2::{Compress, Compression, FlushCompress};
        let mut d = Decoder::new();
        let mut s = Screen::new(32, 1).unwrap();
        let mut encoder = Compress::new(Compression::fast(), true);
        for i in 0..3 {
            if i == 2 {
                encoder.reset()
            }
            let mut buf = Vec::with_capacity(512);
            encoder
                .compress_vec(&[i; 96], &mut buf, FlushCompress::Sync)
                .unwrap();
            let data = [&[u8::from(i == 2), buf.len() as u8][..], &buf].concat();
            d.draw(&mut s, area(32, 1), 7, &mut data.as_slice())
                .await
                .unwrap();
            assert_eq!(s.pixels[124], i);
        }
    }
    #[tokio::test]
    async fn malformed_bounds_fail_before_blit() {
        assert!(Screen::new(65535, 65535).is_err());
        let mut d = Decoder::new();
        let mut s = Screen::new(1, 2).unwrap();
        for (b, kind, data) in [
            (area(2, 1), 0, &[][..]),
            (area(1, 1), 1, &[0, 1, 0, 1]),
            (area(1, 1), 5, &[14, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 0]),
            (area(1, 1), 7, &[0x40, 1, 0, 1, 2, 3, 99]),
        ] {
            assert!(d.draw(&mut s, b, kind, &mut &data[..]).await.is_err())
        }
    }
}
