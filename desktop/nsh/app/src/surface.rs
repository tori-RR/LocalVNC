use super::*;
use localvnc_rfb::{Command, Frame, TILE};
use nsh_core::element::ImageSrc;
use nsh_core::{
    AuxClickButton, AuxClickEvent, KeyCapture, KeyEvent, MouseEvent, PointerEvents, ResizeMode,
    TouchEvent, TouchPhase, WheelEvent,
};
use std::collections::BTreeMap;

type CursorImage = (ImageSrc, u16, u16, u16, u16);
type Key = (u32, u32);
#[derive(Clone, Copy)]
pub struct Surface {
    pub keyboard: Signal<bool>,
    caps: Signal<bool>,
    pub allowed: Signal<bool>,
    pub remote: Signal<String>,
    pub draft: Signal<String>,
    size: Signal<(usize, usize)>,
    direct: Signal<bool>,
    canvas_id: Signal<u64>,
    images: Signal<Vec<ImageSrc>>,
    previous: Stored<Vec<Arc<[u8]>>>,
    cursor: Signal<Option<CursorImage>>,
    cursor_data: Stored<Option<Arc<[u8]>>>,
    pointer: Signal<(u16, u16, u8)>,
    contact: Stored<Option<u32>>,
    held: Stored<BTreeMap<String, Key>>,
    sticky: Signal<Vec<&'static str>>,
    target: ElementRef,
}
impl Surface {
    pub fn new() -> Self {
        Self {
            keyboard: signal(false),
            caps: signal(false),
            allowed: signal(false),
            remote: signal(String::new()),
            draft: signal(String::new()),
            size: signal((0, 0)),
            direct: signal(d2d::enabled()),
            canvas_id: signal(0),
            images: signal(Vec::new()),
            previous: stored(Vec::new()),
            cursor: signal(None),
            cursor_data: stored(None),
            pointer: signal((0, 0, 0)),
            contact: stored(None),
            held: stored(BTreeMap::new()),
            sticky: signal(vec![]),
            target: element_ref(),
        }
    }
    pub fn clear(self) {
        self.keyboard.set(false);
        self.caps.set(false);
        self.allowed.set(false);
        self.remote.set(String::new());
        self.draft.set(String::new());
        self.size.set((0, 0));
        svc().canvas.take();
        self.direct.set(d2d::enabled());
        self.canvas_id.set(0);
        self.images.set(vec![]);
        self.previous.with(|v| v.clear());
        self.cursor.set(None);
        self.cursor_data.with(|c| *c = None);
        self.held.with(|h| h.clear());
        self.pointer.set((0, 0, 0));
        self.contact.replace(None);
        self.sticky.set(vec![]);
    }
    fn present_tiles(self, f: &Frame) {
        let (w, h) = (f.width as usize, f.height as usize);
        let cols = w.div_ceil(TILE);
        let mut images = self.images.get_untracked();
        self.previous.with(|prev| {
            for (i, data) in f.tiles.iter().enumerate() {
                if prev.get(i).is_some_and(|old| Arc::ptr_eq(old, data)) {
                    continue;
                }
                let tw = TILE.min(w - i % cols * TILE);
                let th = TILE.min(h - i / cols * TILE);
                let src = ImageSrc::rgba(tw as _, th as _, data.clone());
                if i >= images.len() {
                    images.push(src)
                } else {
                    images[i] = src
                }
            }
            images.truncate(f.tiles.len());
            prev.clone_from(&f.tiles);
        });
        self.images.set(images);
    }
    fn fallback(self) {
        if self.direct.get_untracked()
            && let Some(frame) = svc().canvas.take()
        {
            if svc().smoke {
                smoke::fell_back();
            }
            self.present_tiles(&frame);
            self.direct.set(false);
        }
    }
    pub fn present(self, mut f: Frame) {
        let (w, h) = (f.width as usize, f.height as usize);
        if self.cursor_data.with(|prev| {
            let pixels = f.cursor.as_ref().map(|c| c.pixels.clone());
            let changed = match (&*prev, &pixels) {
                (Some(old), Some(new)) => !Arc::ptr_eq(old, new),
                (None, None) => false,
                _ => true,
            };
            *prev = pixels;
            changed
        }) {
            self.cursor.set(f.cursor.take().map(|c| {
                (
                    ImageSrc::rgba(c.w as _, c.h as _, c.pixels),
                    c.x,
                    c.y,
                    c.w,
                    c.h,
                )
            }));
        }
        if self.direct.get_untracked() {
            self.canvas_id.set(svc().canvas.publish(f));
        } else {
            self.present_tiles(&f);
        }
        self.size.set((w, h));
    }
}
impl Desk {
    fn active(self) -> bool {
        self.stage.get_untracked() == Stage::Connected
            && self.modal.get_untracked().is_none()
            && !self.readonly.get_untracked()
            && self.controlling.get_untracked()
    }
    fn send_key(self, (sym, scan): Key, down: bool) {
        if sym != 0 {
            self.send(Command::Key { sym, scan, down })
        }
    }
    pub fn pause(self) {
        let s = self.conn.surface;
        s.allowed.set(false);
        s.caps.set(false);
        self.release();
    }
    fn release(self) {
        let s = self.conn.surface;
        self.controlling.set(false);
        let held = s.held.with(std::mem::take);
        for (_, k) in held {
            self.send_key(k, false)
        }
        self.release_pointer();
        s.sticky.set(vec![]);
        self.send(Command::Pause);
    }
    fn release_pointer(self) {
        let s = self.conn.surface;
        s.contact.replace(None);
        let (x, y, mask) = s.pointer.get_untracked();
        if mask != 0 {
            self.send(Command::Pointer { x, y, mask: 0 });
            s.pointer.set((x, y, 0))
        }
    }
    fn key(self, e: &KeyEvent, down: bool) {
        if !self.active() {
            return;
        }
        if down
            && e.code.as_ref() == "KeyC"
            && e.modifiers.ctrl
            && e.modifiers.alt
            && e.modifiers.shift
        {
            self.clipboard();
            return;
        }
        if e.cancelled {
            self.pause();
            return;
        }
        let code = if e.code.is_empty() {
            e.key.to_string()
        } else {
            e.code.to_string()
        };
        let k = self.conn.surface.held.with(|held| {
            if down {
                Some(
                    *held
                        .entry(code)
                        .or_insert_with(|| keys::translate(&e.key, &e.code)),
                )
            } else {
                held.remove(&code)
            }
        });
        if let Some(k) = k {
            self.send_key(k, down)
        }
    }
    fn virtual_press(self, k: &'static str) {
        let s = self.conn.surface;
        if !s.allowed.get_untracked()
            || self.readonly.get_untracked()
            || self.stage.get_untracked() != Stage::Connected
            || self.modal.get_untracked().is_some()
        {
            return;
        }
        if k == "Caps" {
            s.caps.update(|c| *c = !*c);
            return;
        }
        if matches!(k, "Ctrl" | "Alt" | "Shift" | "Win") {
            s.sticky.update(|v| {
                if v.contains(&k) {
                    v.retain(|a| *a != k)
                } else {
                    v.push(k)
                }
            });
            return;
        }
        let mut mods = s.sticky.get_untracked();
        if s.caps.get_untracked() && k.len() == 1 && k.as_bytes()[0].is_ascii_uppercase() {
            if mods.contains(&"Shift") {
                mods.retain(|m| *m != "Shift")
            } else {
                mods.push("Shift")
            }
        }
        for m in &mods {
            self.send_key(keys::virtual_key(m, false), true)
        }
        let target = keys::virtual_key(k, mods.contains(&"Shift"));
        self.send_key(target, true);
        self.send_key(target, false);
        for m in mods.iter().rev() {
            self.send_key(keys::virtual_key(m, false), false)
        }
        s.sticky.set(vec![]);
    }
    pub fn clipboard(self) {
        let can_send = self.conn.surface.allowed.get_untracked() && !self.readonly.get_untracked();
        self.open(Modal::Clipboard(can_send));
        self.send(Command::Paste)
    }
    // NSH PressUp also fires when a drag exceeds the click threshold.
    // Touch follows the original mouse/pen contact until a real up or cancel,
    // including motion outside the canvas while the window has capture.
    fn contact(self, event: &TouchEvent, scale: f32) {
        if !self.active() {
            return;
        }
        let s = self.conn.surface;
        for p in event.points.iter().filter(|p| p.changed) {
            let buttons = s.pointer.get_untracked().2;
            if let Some(mask) = s
                .contact
                .with(|id| contact_mask(id, event.phase, p.id, buttons))
            {
                self.point(p.location, scale, mask);
            }
        }
    }
    fn point(self, p: Point<Points>, scale: f32, mask: u8) {
        if !self.active() {
            return;
        }
        let s = self.conn.surface;
        let (w, h) = s.size.get_untracked();
        if w == 0 || h == 0 {
            return;
        }
        let x = coordinate(p.x.0, scale, w);
        let y = coordinate(p.y.0, scale, h);
        if s.pointer.get_untracked() != (x, y, mask) {
            s.pointer.set((x, y, mask));
            self.send(Command::Pointer { x, y, mask })
        }
    }
}
// A second finger or a late move after cancellation must not take over a drag.
fn contact_mask(held: &mut Option<u32>, phase: TouchPhase, id: u32, buttons: u8) -> Option<u8> {
    match phase {
        TouchPhase::Start if held.is_none() => {
            *held = Some(id);
            Some(buttons | 1)
        }
        TouchPhase::Move if *held == Some(id) => Some(buttons | 1),
        TouchPhase::End | TouchPhase::Cancel if *held == Some(id) => {
            *held = None;
            // A cancel ends the entire capture. No auxiliary up is guaranteed.
            Some(if phase == TouchPhase::Cancel {
                0
            } else {
                buttons & !1
            })
        }
        _ => None,
    }
}

fn coordinate(x: f32, scale: f32, extent: usize) -> u16 {
    (x / scale).clamp(0., (extent - 1) as f32) as u16
}

// NSH clears an Image when its source changes, even for raw RGBA buffers.
// Keep the displayed nodes mounted while a second layer loads changed tiles.
// A busy grid reads the latest complete snapshot only after the current swap.
#[derive(Clone, Copy)]
struct Tile {
    layers: [Signal<Option<ImageSrc>>; 2],
    front: Signal<usize>,
    requested: Stored<Option<ImageSrc>>,
    waiting: Stored<bool>,
}

#[derive(Clone, Copy)]
struct TileGrid {
    tiles: Stored<Vec<Tile>>,
    loading: Signal<bool>,
    pending: Stored<Vec<(usize, usize)>>,
    remaining: Stored<usize>,
}
impl TileGrid {
    fn new(images: Signal<Vec<ImageSrc>>, count: usize) -> Self {
        let grid = Self {
            tiles: stored(
                (0..count)
                    .map(|_| Tile {
                        layers: [signal(None), signal(None)],
                        front: signal(0),
                        requested: stored(None),
                        waiting: stored(false),
                    })
                    .collect(),
            ),
            loading: signal(false),
            pending: stored(Vec::new()),
            remaining: stored(0),
        };
        effect(move || {
            if grid.loading.get() {
                return;
            }
            images.with(|sources| {
                if sources.len() != count {
                    return;
                }
                let mut pending = Vec::new();
                grid.tiles.with(|tiles| {
                    for (i, (tile, src)) in tiles.iter().zip(sources).enumerate() {
                        let front = tile.front.get_untracked();
                        // Never spin on a failed source. Keep the old tile until a new
                        // snapshot supplies a different image for this rectangle.
                        if tile.requested.with(|last| last.as_ref() == Some(src)) {
                            continue;
                        }
                        tile.requested.replace(Some(src.clone()));
                        tile.waiting.replace(true);
                        pending.push((i, 1 - front));
                        tile.layers[1 - front].set(Some(src.clone()));
                    }
                });
                if !pending.is_empty() {
                    grid.remaining.replace(pending.len());
                    grid.pending.replace(pending);
                    grid.loading.set(true);
                }
            });
        });
        grid
    }
    fn complete(self, tile: Tile, slot: usize, ok: bool) {
        if tile.front.get_untracked() == slot || !tile.waiting.replace(false) {
            return;
        }
        if !ok {
            tile.layers[slot].set(None)
        }
        if !self.remaining.with(|n| {
            *n -= 1;
            *n == 0
        }) {
            return;
        }
        batch(|| {
            self.tiles.with(|tiles| {
                for (i, slot) in self.pending.replace(Vec::new()) {
                    let tile = tiles[i];
                    if tile.layers[slot].with_untracked(Option::is_some) {
                        tile.front.set(slot);
                        tile.layers[1 - slot].set(None);
                    }
                }
            });
            self.loading.set(false);
        });
    }
    fn tile(self, index: usize) -> View {
        let tile = self.tiles.with(|tiles| tiles[index]);
        let mut container = view();
        for slot in 0..2 {
            container = container.child(dynamic(move || {
                let Some(src) = tile.layers[slot].get() else {
                    return view().hidden().into_element();
                };
                image(src)
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w_full()
                    .h_full()
                    .object_fit(ResizeMode::Stretch)
                    .opacity(move || {
                        if tile.front.get() == slot {
                            1.0_f32
                        } else {
                            0.0_f32
                        }
                    })
                    .on_load(move |_: &Size<DevicePixels>| self.complete(tile, slot, true))
                    .on_error(move |_: &str| self.complete(tile, slot, false))
                    .into_element()
            }));
        }
        container
    }
}

fn canvas(d: Desk, w: usize, h: usize, scale: f32) -> impl IntoElement {
    let s = d.conn.surface;
    // On resize the old target can disappear before its final touch event.
    cleanup(move || {
        if s.contact.try_with(|id| id.is_some()) == Some(true) {
            d.release_pointer();
        }
    });
    let cols = w.div_ceil(TILE);
    let mut v = view()
        .w(px(w as f32 * scale))
        .h(px(h as f32 * scale))
        .flex_shrink(0.)
        .overflow_hidden()
        .cursor(move || {
            if d.controlling.get() && s.cursor.with(Option::is_some) {
                nsh_core::Cursor::None
            } else {
                nsh_core::Cursor::Default
            }
        })
        // Tile swaps, cursor overlays and renderer changes must never become
        // the owner of an in-flight pointer or keyboard focus.
        .pointer_events(PointerEvents::BoxOnly)
        .element_ref(&s.target)
        .focusable(true)
        .capture_keys(move || {
            if d.controlling.get() {
                KeyCapture::All
            } else {
                KeyCapture::None
            }
        })
        .on_key_down(move |e: &KeyEvent| d.key(e, true))
        .on_key_up(move |e: &KeyEvent| d.key(e, false))
        .on_blur(move || {
            if d.controlling.get_untracked() {
                d.release()
            }
        })
        .on_touch(move |e: &TouchEvent| d.contact(e, scale))
        .on_press(move || {
            if !d.controlling.get_untracked()
                && !d.readonly.get_untracked()
                && d.modal.get_untracked().is_none()
                && d.stage.get_untracked() == Stage::Connected
            {
                s.target.focus();
                s.allowed.set(true);
                d.controlling.set(true)
            }
        })
        .on_mouse_move(move |e: &MouseEvent| {
            if s.contact.get().is_none() {
                d.point(e.position, scale, s.pointer.get_untracked().2)
            }
        })
        .on_aux_click(move |e: &AuxClickEvent| {
            let mask = match e.button {
                AuxClickButton::Right => 4,
                AuxClickButton::Middle => 2,
                _ => return,
            };
            let buttons = s.pointer.get_untracked().2;
            d.point(e.position, scale, buttons | mask);
            d.point(e.position, scale, buttons)
        })
        .on_wheel(move |e: &WheelEvent| {
            let delta = e.delta.points(px(36.));
            let mask = if delta.y.0 < 0. {
                8
            } else if delta.y.0 > 0. {
                16
            } else if delta.x.0 < 0. {
                32
            } else {
                64
            };
            let buttons = s.pointer.get_untracked().2;
            d.point(e.position, scale, buttons | mask);
            d.point(e.position, scale, buttons)
        });
    v = v.child(dynamic(move || {
        if s.direct.get() {
            return nsh_core::element::native(d2d::NAME)
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w_full()
                .h_full()
                .pointer_events(PointerEvents::None)
                .prop("canvas", move || json!(s.canvas_id.get()))
                .on_native_event(move |e: &NativeEvent| {
                    if e.name.as_ref() == "fallback"
                        && e.data.as_u64() == Some(s.canvas_id.get_untracked())
                    {
                        s.fallback();
                    }
                })
                .into_element();
        }
        let mut v = view()
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w_full()
            .h_full()
            .pointer_events(PointerEvents::None);
        let tiles = TileGrid::new(s.images, cols * h.div_ceil(TILE));
        for i in 0..cols * h.div_ceil(TILE) {
            let (x, y) = (i % cols * TILE, i / cols * TILE);
            v = v.child(
                tiles
                    .tile(i)
                    .absolute()
                    .left(px(x as f32 * scale))
                    .top(px(y as f32 * scale))
                    .w(px((w - x).min(TILE) as f32 * scale))
                    .h(px((h - y).min(TILE) as f32 * scale))
                    .pointer_events(PointerEvents::None),
            );
        }
        v.into_element()
    }));
    v.child(dynamic(move || {
        if let Some((src, x, y, cw, ch)) = s.cursor.get()
            && d.controlling.get()
        {
            image(src)
                .absolute()
                .pointer_events(PointerEvents::None)
                .left(move || px((s.pointer.get().0 as f32 - x as f32) * scale))
                .top(move || px((s.pointer.get().1 as f32 - y as f32) * scale))
                .w(px(cw as f32 * scale))
                .h(px(ch as f32 * scale))
                .into_element()
        } else {
            view().hidden().into_element()
        }
    }))
}
pub fn view_remote(ui: Ui, d: Desk) -> impl IntoElement {
    let s = d.conn.surface;
    let extent = signal((0., 0.));
    view()
        .flex_1()
        .min_h(px(0.))
        .child(
            view()
                .flex_1()
                .min_h(px(0.))
                .overflow_hidden()
                .items_center()
                .justify_center()
                .on_layout(move |b: &Bounds<Points>| extent.set((b.size.width.0, b.size.height.0)))
                .child(dynamic(move || {
                    let (w, h) = s.size.get();
                    let (aw, ah) = extent.get();
                    if w == 0 || h == 0 || aw <= 0. || ah <= 0. {
                        return ui.note("等待远程画面…").into_element();
                    }
                    if d.scale.get() {
                        canvas(d, w, h, (aw / w as f32).min(ah / h as f32)).into_element()
                    } else {
                        scroll()
                            .w(px(aw))
                            .h(px(ah))
                            .child(
                                scroll()
                                    .horizontal()
                                    .w(px(aw))
                                    .h(px(h as f32))
                                    .child(canvas(d, w, h, 1.)),
                            )
                            .into_element()
                    }
                })),
        )
        .child(when(
            move || s.keyboard.get() && !d.readonly.get(),
            move || {
                view()
                    .child(ui.note(move || {
                        let mut mods = s.sticky.get();
                        if s.caps.get() {
                            mods.push("Caps")
                        }
                        if !s.allowed.get() {
                            "请先点击远程画面接管键鼠".into()
                        } else if mods.is_empty() {
                            "点按修饰键组合快捷键".into()
                        } else {
                            mods.join(" + ")
                        }
                    }))
                    .child(ui.keyboard(move |key| d.virtual_press(key)))
            },
        ))
}
pub fn clipboard(
    ui: Ui,
    d: Desk,
    can_send: bool,
    close: impl Fn() + Copy + 'static,
) -> impl IntoElement {
    let remote = d.conn.surface.remote;
    let draft = d.conn.surface.draft;
    let info = signal(String::new());
    ui.modal(
        "剪贴板",
        close,
        view()
            .gap_2()
            .child(ui.note("远端文本"))
            .child(
                ui.field("远端文本", "等候远端发送剪贴板内容", remote)
                    .multiline(true)
                    .readonly(true)
                    .h(px(84.)),
            )
            .child(
                row()
                    .gap_2()
                    .child(ui.action(Variant::Secondary, "重新读取", move || {
                        d.send(Command::Paste)
                    }))
                    .child(
                        ui.action(Variant::Secondary, "复制到本机", move || {
                            let text = remote.get_untracked();
                            spawn(async move {
                                let result = set_clipboard_text(text).await;
                                info.set(
                                    if matches!(result, ClipboardWrite::Written) {
                                        "已复制到本机"
                                    } else {
                                        "本机剪贴板写入失败"
                                    }
                                    .into(),
                                )
                            });
                        })
                        .disabled(move || remote.with(String::is_empty)),
                    ),
            )
            .child(ui.note(if can_send {
                "输入要发送的文本，发送后在远端粘贴。"
            } else {
                "只接收远端文本。发送前请先接管键鼠。"
            }))
            .child(
                ui.field("待发送", "粘贴或输入文本", draft)
                    .multiline(true)
                    .readonly(!can_send)
                    .h(px(84.)),
            )
            .child(ui.note(move || {
                if info.get().is_empty() {
                    d.message.get()
                } else {
                    info.get()
                }
            })),
        row()
            .gap_2()
            .child(ui.action(Variant::Secondary, "关闭", close))
            .child(
                ui.action(Variant::Primary, "发送到远端", move || {
                    let text = draft.get_untracked();
                    if text.len() > localvnc_rfb::CLIPBOARD_LIMIT || text.contains('\0') {
                        info.set("仅支持 256 KiB 以内的文本".into());
                        return;
                    }
                    if can_send && !d.readonly.get_untracked() {
                        d.send(Command::Copy(text));
                    }
                })
                .disabled(move || !can_send || draft.with(String::is_empty)),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tile_swap_waits_for_all_loads_and_coalesces_updates() {
        let runtime = nsh_core::element::Runtime::default();
        let _entered = runtime.enter();
        let src = |value| ImageSrc::rgba(1, 1, [value, 0, 0, 255]);
        let (owner, (grid, images)) = nsh_core::element::create_root(|| {
            let images = signal(vec![src(1), src(2)]);
            (TileGrid::new(images, 2), images)
        });
        let [a, b] = grid.tiles.with(|v| [v[0], v[1]]);
        grid.complete(a, 1, true);
        grid.complete(b, 1, true);
        let old = a.layers[1].get_untracked();
        images.set(vec![src(3), src(4)]);
        grid.complete(a, 0, true);
        grid.complete(a, 0, true); // duplicate notification
        assert_eq!(a.front.get_untracked(), 1);
        assert_eq!(a.layers[1].get_untracked(), old);
        images.set(vec![src(5), src(6)]);
        let latest = src(7);
        images.set(vec![latest.clone(), src(8)]);
        grid.complete(b, 0, true);
        assert_eq!(a.front.get_untracked(), 0);
        assert_eq!(b.front.get_untracked(), 0);
        assert_eq!(a.layers[1].get_untracked(), Some(latest));
        let retained = b.layers[0].get_untracked();
        grid.complete(b, 1, false);
        grid.complete(a, 1, true);
        assert_eq!(a.front.get_untracked(), 1);
        assert_eq!(b.layers[0].get_untracked(), retained);
        assert!(!grid.loading.get_untracked());
        owner.dispose();
    }
    #[test]
    fn only_the_original_contact_can_move_or_release_a_drag() {
        use TouchPhase::*;
        let mut held = None;
        assert_eq!(contact_mask(&mut held, Start, 7, 4), Some(5));
        assert_eq!(contact_mask(&mut held, Start, 8, 5), None);
        assert_eq!(contact_mask(&mut held, Move, 8, 5), None);
        assert_eq!(contact_mask(&mut held, End, 8, 5), None);
        assert_eq!(contact_mask(&mut held, Move, 7, 5), Some(5));
        assert_eq!(contact_mask(&mut held, End, 7, 5), Some(4));
        assert_eq!(contact_mask(&mut held, End, 7, 4), None);
    }
    #[test]
    fn cancelled_drag_needs_a_new_down() {
        use TouchPhase::*;
        let mut held = None;
        assert_eq!(contact_mask(&mut held, Start, 0, 0), Some(1));
        assert_eq!(contact_mask(&mut held, Cancel, 0, 1), Some(0));
        assert_eq!(contact_mask(&mut held, Move, 0, 0), None);
        assert_eq!(contact_mask(&mut held, End, 0, 0), None);
        assert_eq!(contact_mask(&mut held, Start, 0, 0), Some(1));
    }
    #[test]
    fn capture_loss_releases_the_whole_chord_only_for_its_owner() {
        use TouchPhase::*;
        let mut held = Some(7);
        assert_eq!(contact_mask(&mut held, Cancel, 8, 5), None);
        assert_eq!(contact_mask(&mut held, Move, 7, 5), Some(5));
        assert_eq!(contact_mask(&mut held, Cancel, 7, 5), Some(0));
        assert_eq!(contact_mask(&mut held, Move, 7, 1), None);
        assert_eq!(contact_mask(&mut held, End, 7, 1), None);
    }
    #[test]
    fn pointer_scaling_clamps_drag_edges() {
        assert_eq!(coordinate(-1., 0.5, 1920), 0);
        assert_eq!(coordinate(960., 0.5, 1920), 1919);
        assert_eq!(coordinate(400., 1.25, 1920), 320);
    }
}
