//! The RFB decoder publishes immutable RGBA snapshots. The platform thread
//! alone owns the D2D resources; only a stable canvas ID crosses NSH's prop API.
use super::svc;
use localvnc_rfb::Frame;
use nsh_platform_windows::{
    ComponentContext, Components, NativeComponent,
    windows::Win32::Graphics::{
        Direct2D::{
            Common::{
                D2D_RECT_F, D2D_RECT_U, D2D_SIZE_U, D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT,
            },
            D2D1_BITMAP_OPTIONS_NONE, D2D1_BITMAP_PROPERTIES1,
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, D2D1_INTERPOLATION_MODE_LINEAR,
            ID2D1Bitmap1, ID2D1Device, ID2D1DeviceContext,
        },
        Dxgi::Common::DXGI_FORMAT_R8G8B8A8_UNORM,
    },
};
use serde_json::Value;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, Mutex, OnceLock},
};

pub const NAME: &str = "localvnc/desktop";

pub fn enabled() -> bool {
    static USE_D2D: OnceLock<bool> = OnceLock::new();
    *USE_D2D.get_or_init(|| !std::env::args().any(|arg| arg == "--renderer=tiles"))
}

// The first serial identifies a canvas until disconnect or resize. A delayed
// mount can bind the latest complete snapshot, never one from another canvas.
#[derive(Default)]
pub struct Mailbox(Mutex<Option<Canvas>>);
struct Canvas {
    id: u64,
    latest: Arc<Frame>,
    target: Option<ComponentContext>,
}
impl Mailbox {
    pub fn publish(&self, frame: Frame) -> u64 {
        let mut slot = self.0.lock().unwrap();
        if let Some(canvas) = slot.as_mut()
            && (canvas.latest.width, canvas.latest.height) == (frame.width, frame.height)
        {
            canvas.latest = Arc::new(frame);
            let id = canvas.id;
            let target = canvas.target.clone();
            drop(slot);
            if let Some(target) = target {
                target.redraw();
            }
            return id;
        }
        let id = frame.serial();
        *slot = Some(Canvas {
            id,
            latest: Arc::new(frame),
            target: None,
        });
        id
    }
    pub fn take(&self) -> Option<Arc<Frame>> {
        self.0.lock().unwrap().take().map(|c| c.latest)
    }
    fn bind(&self, id: u64, context: &ComponentContext) {
        if let Some(canvas) = self.0.lock().unwrap().as_mut().filter(|c| c.id == id) {
            canvas.target = Some(context.clone());
        }
    }
    fn latest(&self, id: u64) -> Option<Arc<Frame>> {
        self.0
            .lock()
            .unwrap()
            .as_ref()
            .filter(|c| c.id == id)
            .map(|c| c.latest.clone())
    }
}

pub fn register(components: &Components) {
    components.register(
        NAME,
        Rc::new(|context| {
            Box::new(Desktop {
                context,
                canvas: 0,
                cached: RefCell::new(None),
                failed: Cell::new(false),
            })
        }),
    );
}

struct Desktop {
    context: ComponentContext,
    canvas: u64,
    cached: RefCell<Option<Bitmap>>,
    failed: Cell<bool>,
}

struct Bitmap {
    device: ID2D1Device,
    image: ID2D1Bitmap1,
    uploaded: Arc<Frame>,
}

impl Bitmap {
    fn create(dc: &ID2D1DeviceContext, device: ID2D1Device, frame: &Arc<Frame>) -> Option<Self> {
        let size = D2D_SIZE_U {
            width: frame.width.into(),
            height: frame.height.into(),
        };
        // SAFETY: NSH supplies the live context for the duration of draw.
        if size.width.max(size.height) > unsafe { dc.GetMaximumBitmapSize() } {
            return None;
        }
        // The RFB framebuffer is opaque RGBA. Cursors are separate NSH images.
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_R8G8B8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_NONE,
            colorContext: std::mem::ManuallyDrop::new(None),
        };
        // SAFETY: no initial data; all pixels are uploaded before the first draw.
        let image = unsafe { dc.CreateBitmap(size, None, 0, &props) }.ok()?;
        Self::copy(&image, frame, None)?;
        Some(Self {
            device,
            image,
            uploaded: frame.clone(),
        })
    }

    fn copy(image: &ID2D1Bitmap1, frame: &Frame, previous: Option<&Frame>) -> Option<()> {
        for part in frame.uploads(previous) {
            let rect = D2D_RECT_U {
                left: part.x,
                top: part.y,
                right: part.x + part.width,
                bottom: part.y + part.height,
            };
            let required =
                (part.height as usize - 1) * part.pitch as usize + part.width as usize * 4;
            if part.pixels.len() < required {
                return None;
            }
            // SAFETY: CopyFromMemory consumes the immutable rows synchronously.
            // The pitch is the full tile row, including any skipped columns.
            unsafe { image.CopyFromMemory(Some(&rect), part.pixels.as_ptr().cast(), part.pitch) }
                .ok()?;
        }
        Some(())
    }

    fn sync(cache: &mut Option<Self>, dc: &ID2D1DeviceContext, frame: &Arc<Frame>) -> Option<()> {
        // SAFETY: the live context belongs to the calling UI thread.
        let device = unsafe { dc.GetDevice() }.ok()?;
        if let Some(bitmap) = cache
            && bitmap.device == device
            && (bitmap.uploaded.width, bitmap.uploaded.height) == (frame.width, frame.height)
        {
            if Arc::ptr_eq(&bitmap.uploaded, frame) {
                return Some(());
            }
            if Self::copy(&bitmap.image, frame, Some(&bitmap.uploaded)).is_some() {
                bitmap.uploaded = frame.clone();
                return Some(());
            }
        }
        // Device switch, resize, or a failed partial upload. Never draw a
        // half-updated bitmap. Rebuild once from the latest complete snapshot.
        *cache = None;
        *cache = Some(Self::create(dc, device, frame)?);
        Some(())
    }
}

impl NativeComponent for Desktop {
    fn set_prop(&mut self, name: &str, value: Option<&Value>) {
        if name == "canvas" {
            self.canvas = value.and_then(Value::as_u64).unwrap_or_default();
            svc().canvas.bind(self.canvas, &self.context);
        }
    }

    fn draw(&self, dc: &ID2D1DeviceContext, size: (f32, f32)) {
        let Some(frame) = svc().canvas.latest(self.canvas) else {
            return;
        };
        if self.failed.get() || size.0 <= 0. || size.1 <= 0. {
            return;
        }
        let mut cached = self.cached.borrow_mut();
        if (svc().smoke && super::smoke::force_failure())
            || Bitmap::sync(&mut cached, dc, &frame).is_none()
        {
            self.failed.set(true);
            drop(cached);
            self.context.emit("fallback", self.canvas.into());
            return;
        }
        let bitmap = cached.as_ref().unwrap();
        let dst = D2D_RECT_F {
            left: 0.,
            top: 0.,
            right: size.0,
            bottom: size.1,
        };
        // Use the same downsampling threshold as NSH Image, in physical pixels.
        let (mut dpi_x, mut dpi_y) = (0., 0.);
        // SAFETY: both output pointers point to initialized local floats.
        unsafe { dc.GetDpi(&mut dpi_x, &mut dpi_y) };
        let filter = if frame.width as f32 > size.0 * dpi_x / 96. * 2. {
            D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC
        } else {
            D2D1_INTERPOLATION_MODE_LINEAR
        };
        // SAFETY: NSH owns BeginDraw/EndDraw and the clip. The image was
        // prepared on this device; all dirty writes precede this single draw.
        unsafe { dc.DrawBitmap(&bitmap.image, Some(&dst), 1., filter, None, None) };
        if svc().smoke {
            super::smoke::drew_desktop(frame.serial());
        }
    }
}
