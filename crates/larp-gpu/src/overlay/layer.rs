//! A translucent layer over the whole picture: shapes and text with an alpha,
//! for the larp menu (`larp_hle::settings`). Beside the opaque panels of
//! [`super`], which are copied into the back buffer; this one is blended over
//! it, so the picture shows through.
//!
//! A scene has four parts: a dimming of the whole picture, a panel that
//! slides in from the left and out again, the panel's rows, which slide in
//! from a side when the page turns, and what stands still. The last three are
//! drawn into pixels on the processor when the scene
//! changes, on the thread that shows it, into canvases of [`WIDTH`] x
//! [`HEIGHT`]; the next present uploads them into textures, and each present
//! while they show draws them over the whole back buffer ([`crate::planes`]).
//!
//! Text is set in Open Sans (`fonts/OFL.txt`).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::Instant;

use super::bahnschrift::{self, Letter};

/// The canvas a scene's places are in; the picture is stretched to the
/// output.
pub const WIDTH: u32 = 1920;
pub const HEIGHT: u32 = 1080;

/// A colour and how opaque it is.
pub type Rgba = [u8; 4];

/// A shape or a line of text of a scene, drawn in the scene's order.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// A rectangle with corners of `radius` (half its side: a circle),
    /// filled, with a line of `line` pixels inside its edge.
    Box {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        fill: Rgba,
        outline: Option<(f32, Rgba)>,
    },
    /// A rectangle with corners of `radius`, filled from `top` to `foot`.
    Shade {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        top: Rgba,
        foot: Rgba,
    },
    /// A straight stroke with round ends.
    Line {
        from: [f32; 2],
        to: [f32; 2],
        width: f32,
        colour: Rgba,
    },
    /// A line of text from `x`, its capital letters centred on `y`, at an em
    /// of `size` pixels.
    Text {
        x: f32,
        y: f32,
        size: f32,
        bold: bool,
        colour: Rgba,
        text: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Scene {
    /// What is laid over the whole picture, dimming it.
    pub dim: Rgba,
    /// What slides in from the left; it lies left of [`PANEL_RIGHT`].
    pub panel: Vec<Item>,
    /// The rows within the panel, which move with it.
    pub list: Vec<Item>,
    /// What stands still.
    pub items: Vec<Item>,
    /// Which page the rows are; where it changes while the layer is open,
    /// the rows slide in from `side` (1 the right, -1 the left).
    pub page: u32,
    pub side: f32,
}

/// The panel's right edge: how far it slides.
pub const PANEL_RIGHT: f32 = 610.0;
/// The panel's slide, how long after the dimming's start it begins, and the
/// dimming's fade, in milliseconds.
const SLIDE: f32 = 300.0;
const DELAY: f32 = 17.0;
const FADE: f32 = 133.0;
const CLOSE: f32 = DELAY + SLIDE;
/// The rows' slide when the page turns: how far, and for how long.
const TURN_FROM: f32 = 40.0;
const TURN: f32 = 100.0;

/// The fontdue faces: regular, for running text and the interface (Segoe UI,
/// read from Windows' fonts folder, with Open Sans built in where it is not),
/// and Open Sans SemiBold, the bold fallback where Bahnschrift is missing.
fn face(bold: bool) -> &'static fontdue::Font {
    static FACES: OnceLock<[fontdue::Font; 2]> = OnceLock::new();
    let faces = FACES.get_or_init(|| {
        [
            load_face("segoeui.ttf", include_bytes!("fonts/OpenSans-Regular.ttf")),
            builtin(include_bytes!("fonts/OpenSans-SemiBold.ttf")),
        ]
    });
    &faces[usize::from(bold)]
}

/// Segoe MDL2 Assets: the controller buttons and the interface's symbols, at
/// the private-use code points the gamepad glyph sheet names (F093 is A, F10C
/// the left bumper, and so on). Where Windows has no such file, those code
/// points draw nothing.
fn symbol_face() -> Option<&'static fontdue::Font> {
    static SYMBOLS: OnceLock<Option<fontdue::Font>> = OnceLock::new();
    SYMBOLS.get_or_init(|| read_font("segmdl2.ttf")).as_ref()
}

fn is_symbol(c: char) -> bool {
    ('\u{E000}'..='\u{F8FF}').contains(&c)
}

/// `c` at an em of `size`, from the face that draws it: the symbols for
/// private-use code points; for bold, Bahnschrift at weight 700 where it has
/// the letter; otherwise the fontdue face.
fn letter(bold: bool, c: char, size: f32) -> Option<Letter> {
    if is_symbol(c) {
        let (glyph, cover) = symbol_face()?.rasterize(c, size);
        return Some(from_fontdue(glyph, cover));
    }
    if bold {
        if let Some(letter) = bahnschrift::bold().and_then(|bold| bold.letter(c, size)) {
            return Some(letter);
        }
    }
    let (glyph, cover) = face(bold).rasterize(c, size);
    Some(from_fontdue(glyph, cover))
}

fn from_fontdue(glyph: fontdue::Metrics, cover: Vec<u8>) -> Letter {
    Letter {
        advance: glyph.advance_width,
        xmin: glyph.xmin,
        ymin: glyph.ymin,
        width: glyph.width,
        height: glyph.height,
        cover,
    }
}

/// The advance of `c` at an em of `size`, from the same face as [`letter`].
fn advance(bold: bool, c: char, size: f32) -> Option<f32> {
    if is_symbol(c) {
        return symbol_face().map(|font| font.metrics(c, size).advance_width);
    }
    if bold {
        if let Some(advance) = bahnschrift::bold().and_then(|bold| bold.advance(c, size)) {
            return Some(advance);
        }
    }
    Some(face(bold).metrics(c, size).advance_width)
}

fn read_font(file: &str) -> Option<fontdue::Font> {
    let fonts = std::path::PathBuf::from(
        std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()),
    )
    .join("Fonts");
    std::fs::read(fonts.join(file))
        .ok()
        .and_then(|bytes| fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default()).ok())
}

fn load_face(file: &str, stand_in: &[u8]) -> fontdue::Font {
    read_font(file).unwrap_or_else(|| builtin(stand_in))
}

fn builtin(bytes: &[u8]) -> fontdue::Font {
    fontdue::Font::from_bytes(bytes, fontdue::FontSettings::default())
        .expect("a font built into the program")
}

/// The height of Open Sans's capitals, in ems.
const CAPITALS: f32 = 0.714;

/// The width of `text` at an em of `size`.
pub fn text_width(text: &str, size: f32, bold: bool) -> f32 {
    text.chars()
        .map(|c| advance(bold, c, size).unwrap_or(0.0))
        .sum()
}

/// The canvas: colours weighted by their alpha.
pub(super) struct Canvas {
    width: u32,
    height: u32,
    pub(super) pixels: Vec<[u8; 4]>,
}
impl Canvas {
    pub(super) fn new(width: u32, height: u32) -> Canvas {
        Canvas {
            width,
            height,
            pixels: vec![[0; 4]; (width * height) as usize],
        }
    }

    /// `colour`, covering `cover` of the pixel, over what is there.
    fn over(&mut self, at: usize, colour: Rgba, cover: f32) {
        let a = f32::from(colour[3]) / 255.0 * cover;
        if a <= 0.0 {
            return;
        }
        let under = self.pixels[at];
        self.pixels[at] = std::array::from_fn(|n| {
            let src = if n == 3 { 255.0 } else { f32::from(colour[n]) };
            (src * a + f32::from(under[n]) * (1.0 - a))
                .round()
                .min(255.0) as u8
        });
    }

    /// Calls `cover` for every pixel of the rectangle that lies on the canvas
    /// with its middle, and draws what it covers of `colour`.
    fn each(
        &mut self,
        [x0, y0, x1, y1]: [f32; 4],
        mut draw: impl FnMut(&mut Canvas, usize, f32, f32),
    ) {
        let (left, right) = (
            x0.floor().max(0.0) as u32,
            (x1.ceil().max(0.0) as u32).min(self.width),
        );
        let (top, bottom) = (
            y0.floor().max(0.0) as u32,
            (y1.ceil().max(0.0) as u32).min(self.height),
        );
        for y in top..bottom {
            for x in left..right {
                let at = (y * self.width + x) as usize;
                draw(self, at, x as f32 + 0.5, y as f32 + 0.5);
            }
        }
    }

    fn rectangle(
        &mut self,
        [x, y, w, h]: [f32; 4],
        radius: f32,
        [top, foot]: [Rgba; 2],
        outline: Option<(f32, Rgba)>,
    ) {
        let radius = radius.clamp(0.0, w.min(h) / 2.0);
        let (cx, cy, hw, hh) = (x + w / 2.0, y + h / 2.0, w / 2.0 - radius, h / 2.0 - radius);
        // The signed distance to the edge, negative inside.
        let distance = |px: f32, py: f32| {
            let (qx, qy) = ((px - cx).abs() - hw, (py - cy).abs() - hh);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius
        };
        // Whole rows well inside a plain fill need no distance.
        let flat = radius == 0.0 && outline.is_none();
        let fill_at = |py: f32| -> Rgba {
            if top == foot {
                return top;
            }
            let t = ((py - y) / h).clamp(0.0, 1.0);
            std::array::from_fn(|n| {
                (f32::from(top[n]) * (1.0 - t) + f32::from(foot[n]) * t).round() as u8
            })
        };
        self.each([x, y, x + w, y + h], |canvas, at, px, py| {
            if flat {
                canvas.over(at, fill_at(py), 1.0);
                return;
            }
            let d = distance(px, py);
            let inside = (0.5 - d).clamp(0.0, 1.0);
            if inside <= 0.0 {
                return;
            }
            canvas.over(at, fill_at(py), inside);
            if let Some((line, colour)) = outline {
                let ring = inside.min((d + line + 0.5).clamp(0.0, 1.0));
                canvas.over(at, colour, ring);
            }
        });
    }

    fn line(&mut self, [ax, ay]: [f32; 2], [bx, by]: [f32; 2], width: f32, colour: Rgba) {
        let half = width / 2.0;
        let (dx, dy) = (bx - ax, by - ay);
        let length = (dx * dx + dy * dy).max(1e-6);
        let bounds = [
            ax.min(bx) - half - 1.0,
            ay.min(by) - half - 1.0,
            ax.max(bx) + half + 1.0,
            ay.max(by) + half + 1.0,
        ];
        self.each(bounds, |canvas, at, px, py| {
            let t = (((px - ax) * dx + (py - ay) * dy) / length).clamp(0.0, 1.0);
            let d = (px - ax - t * dx).hypot(py - ay - t * dy) - half;
            canvas.over(at, colour, (0.5 - d).clamp(0.0, 1.0));
        });
    }

    /// The letters' coverage laid over the canvas.
    fn text(&mut self, x: f32, y: f32, size: f32, bold: bool, colour: Rgba, text: &str) {
        if size <= 0.0 {
            return;
        }
        let baseline = (y + size * CAPITALS / 2.0).round();
        let mut pen = x;
        for c in text.chars() {
            let Some(letter) = letter(bold, c, size) else {
                continue;
            };
            let left = pen.round() as i64 + i64::from(letter.xmin);
            let top = baseline as i64 - i64::from(letter.ymin) - letter.height as i64;
            for (n, &c) in letter.cover.iter().enumerate().filter(|(_, c)| **c != 0) {
                let (px, py) = (
                    left + (n % letter.width) as i64,
                    top + (n / letter.width) as i64,
                );
                if (0..i64::from(self.width)).contains(&px)
                    && (0..i64::from(self.height)).contains(&py)
                {
                    self.over(
                        (py * i64::from(self.width) + px) as usize,
                        colour,
                        f32::from(c) / 255.0,
                    );
                }
            }
            pen += letter.advance;
        }
    }

    pub(super) fn draw(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Box {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    fill,
                    outline,
                } => {
                    self.rectangle([*x, *y, *w, *h], *radius, [*fill, *fill], *outline);
                }
                Item::Shade {
                    x,
                    y,
                    w,
                    h,
                    radius,
                    top,
                    foot,
                } => self.rectangle([*x, *y, *w, *h], *radius, [*top, *foot], None),
                Item::Line {
                    from,
                    to,
                    width,
                    colour,
                } => self.line(*from, *to, *width, *colour),
                Item::Text {
                    x,
                    y,
                    size,
                    bold,
                    colour,
                    text,
                } => self.text(*x, *y, *size, *bold, *colour, text),
            }
        }
    }
}

/// `items` drawn on a clear canvas of the layer's size.
fn drawn_alone(items: &[Item]) -> Vec<[u8; 4]> {
    let mut canvas = Canvas::new(WIDTH, HEIGHT);
    canvas.draw(items);
    canvas.pixels
}

/// `scene` at rest, drawn: [`WIDTH`] x [`HEIGHT`] pixels, rows top to
/// bottom, their colours weighted by their alpha.
pub fn render(scene: &Scene) -> Vec<[u8; 4]> {
    let mut canvas = Canvas::new(WIDTH, HEIGHT);
    let [r, g, b, a] = scene.dim;
    let weigh = |c: u8| (u16::from(c) * u16::from(a) / 255) as u8;
    canvas.pixels.fill([weigh(r), weigh(g), weigh(b), a]);
    canvas.draw(&scene.panel);
    canvas.draw(&scene.list);
    canvas.draw(&scene.items);
    canvas.pixels
}

/// How the layer stands `ms` after it began to open, or to close: how much
/// of the panel's slide is still to go (0 in place, 1 off the picture), and
/// how much of the dimming shows. The opening eases out (a cube), as
/// measured; the closing runs it backwards.
fn motion(ms: f32, closing: bool) -> (f32, f32) {
    let ms = if closing { CLOSE - ms } else { ms };
    let to_go = 1.0 - ((ms - DELAY) / SLIDE).clamp(0.0, 1.0);
    (to_go * to_go * to_go, (ms / FADE).clamp(0.0, 1.0))
}

/// How far the rows still are from their place `ms` after the page turned,
/// in canvas pixels.
fn turning(ms: f32) -> f32 {
    let to_go = 1.0 - (ms / TURN).clamp(0.0, 1.0);
    TURN_FROM * to_go * to_go * to_go
}

/// The scene shown.
struct Shown {
    /// Of its pixels.
    number: u64,
    scene: Scene,
    panel: Arc<Vec<[u8; 4]>>,
    list: Arc<Vec<[u8; 4]>>,
    still: Arc<Vec<[u8; 4]>>,
    /// The page turned and no present has drawn it yet, or since the first
    /// that did.
    turned: Option<Option<Instant>>,
    /// The first present that drew it since it opened.
    opened: Option<Instant>,
    /// Position on the opening timeline from which this motion started.
    phase_ms: f32,
    /// Since when it closes.
    closing: Option<Instant>,
}

impl Shown {
    fn phase(&self, now: Instant) -> f32 {
        let elapsed = |at| now.saturating_duration_since(at).as_secs_f32() * 1000.0;
        if let Some(at) = self.closing {
            (self.phase_ms - elapsed(at)).max(0.0)
        } else {
            (self.phase_ms + self.opened.map_or(0.0, elapsed)).min(CLOSE)
        }
    }
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);
static ON: AtomicBool = AtomicBool::new(false);
static NUMBER: AtomicU64 = AtomicU64::new(0);

/// Shows `scene` from the next present on, in place of the one shown; it
/// slides in if none was open. The same scene shown again costs a
/// comparison.
pub fn show(scene: Scene) {
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let open = shown.as_ref().filter(|s| s.closing.is_none());
    if open.is_some_and(|s| s.scene == scene) {
        return;
    }
    let opened = open.and_then(|s| s.opened);
    let phase_ms = shown.as_ref().map_or(0.0, |s| {
        if s.closing.is_some() {
            s.phase(Instant::now())
        } else {
            s.phase_ms
        }
    });
    let turned = open.and_then(|s| {
        if s.scene.page == scene.page {
            s.turned
        } else {
            Some(None)
        }
    });
    let part = |items: &[Item], old: Option<(&[Item], &Arc<Vec<[u8; 4]>>)>| {
        old.filter(|(old_items, _)| *old_items == items)
            .map_or_else(
                || Arc::new(drawn_alone(items)),
                |(_, pixels)| pixels.clone(),
            )
    };
    let prior = shown.as_ref();
    let panel = part(
        &scene.panel,
        prior.map(|s| (s.scene.panel.as_slice(), &s.panel)),
    );
    let list = part(
        &scene.list,
        prior.map(|s| (s.scene.list.as_slice(), &s.list)),
    );
    let still = part(
        &scene.items,
        prior.map(|s| (s.scene.items.as_slice(), &s.still)),
    );
    let number = NUMBER.fetch_add(1, Ordering::Relaxed) + 1;
    *shown = Some(Shown {
        number,
        scene,
        panel,
        list,
        still,
        turned,
        opened,
        phase_ms,
        closing: None,
    });
    ON.store(true, Ordering::Release);
    super::changed();
}

/// Closes the layer: it slides out over the next presents.
pub fn hide() {
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    match shown.as_mut() {
        // Never drawn: nothing to slide out.
        Some(s) if s.opened.is_some() => {
            if s.closing.is_none() {
                let now = Instant::now();
                s.phase_ms = s.phase(now);
                s.closing = Some(now);
            }
        }
        _ => {
            ON.store(false, Ordering::Release);
            *shown = None;
            draw::clear();
        }
    }
    super::changed();
}

pub(super) fn shown() -> bool {
    ON.load(Ordering::Acquire)
}
pub(super) use draw::record;

/// The layer's texture and its draw (D3D12).
pub(in crate::overlay) mod draw {
    use std::sync::{Mutex, PoisonError};

    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;

    use super::{HEIGHT, ON, Ordering, PANEL_RIGHT, SHOWN, WIDTH, motion};
    use crate::host::{Host, transition};

    /// The textures of the scene numbered so: the panel's, the rows' and the
    /// still part's.
    static TEXTURES: Mutex<Option<(u64, [ID3D12Resource; 3])>> = Mutex::new(None);
    /// The dimming: one texel, of this colour.
    static DIM: Mutex<Option<([u8; 4], ID3D12Resource)>> = Mutex::new(None);

    /// Called with the scene lock held. Submitted lists have their own
    /// references, so closing does not need to wait for the GPU.
    pub(super) fn clear() {
        let _ = TEXTURES
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let _ = DIM.lock().unwrap_or_else(PoisonError::into_inner).take();
    }
    /// A texture of `width` x `height` holding `pixels`, filled by copies
    /// recorded into `list`; with it the buffer they copy from.
    pub(in crate::overlay) fn upload(
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        pixels: &[[u8; 4]],
        [width, height]: [u32; 2],
    ) -> Option<(ID3D12Resource, ID3D12Resource)> {
        let pitch =
            u64::from(width * 4).next_multiple_of(u64::from(D3D12_TEXTURE_DATA_PITCH_ALIGNMENT));
        let (buffer, data) =
            host.upload_buffer(crate::hostmem::Pool::Upload, pitch * u64::from(height))?;
        for (y, row) in pixels.chunks_exact(width as usize).enumerate() {
            // SAFETY: the new buffer, mapped, is `pitch` bytes a row for
            // `height` rows, and nothing reads it yet.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    row.as_ptr().cast::<u8>(),
                    data.add(y * pitch as usize),
                    row.len() * 4,
                )
            };
        }
        let heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_DEFAULT,
            ..Default::default()
        };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Width: u64::from(width),
            Height: height,
            DepthOrArraySize: 1,
            MipLevels: 1,
            // Viewed as the back buffer takes it.
            Format: DXGI_FORMAT_R8G8B8A8_TYPELESS,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a texture.
        unsafe {
            host.device.CreateCommittedResource(
                &heap,
                D3D12_HEAP_FLAG_NONE,
                &desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut made,
            )
        }
        .ok()?;
        let texture = made?;
        let from = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: a borrowed pointer the location never releases.
            pResource: unsafe { std::mem::transmute_copy(&buffer) },
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                    Offset: 0,
                    Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                        Format: DXGI_FORMAT_R8G8B8A8_TYPELESS,
                        Width: width,
                        Height: height,
                        Depth: 1,
                        RowPitch: pitch as u32,
                    },
                },
            },
        };
        let to = D3D12_TEXTURE_COPY_LOCATION {
            // SAFETY: as above.
            pResource: unsafe { std::mem::transmute_copy(&texture) },
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        // SAFETY: an open list; the new texture is a copy destination and the
        // size of the footprint.
        unsafe {
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.ResourceBarrier(&[transition(
                &texture,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
            )]);
        }
        Some((texture, buffer))
    }

    /// Records into `list` the layer drawn over `back` (in the
    /// copy-destination state, which it is left in; `width` x `height` of
    /// `format`). Pushes what the list names onto `keep`, which the caller
    /// keeps until the list has run.
    pub(in super::super) fn record(
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        back: &ID3D12Resource,
        format: DXGI_FORMAT,
        [width, height]: [u32; 2],
        keep: &mut Vec<ID3D12Resource>,
    ) {
        let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(s) = shown.as_mut() else { return };
        let now = std::time::Instant::now();
        let closing = s.closing.is_some();
        if !closing {
            s.opened.get_or_insert(now);
        }
        let phase = s.phase(now);
        if closing && phase == 0.0 {
            ON.store(false, Ordering::Release);
            *shown = None;
            clear();
            drop(shown);
            super::super::changed();
            return;
        }
        let (to_go, faded) = motion(phase, false);
        let turned = s.turned.as_mut().map(|at| *at.get_or_insert(now));
        let turn = turned.map_or(0.0, |at| {
            super::turning(now.duration_since(at).as_secs_f32() * 1000.0) * s.scene.side
        });
        let (number, dim) = (s.number, s.scene.dim);
        let parts = [s.panel.clone(), s.list.clone(), s.still.clone()];
        // Take the texture lock before releasing the scene lock so a close
        // cannot clear the cache and then have this scene fill it again.
        let mut textures = TEXTURES.lock().unwrap_or_else(PoisonError::into_inner);
        drop(shown);

        if textures.as_ref().is_none_or(|t| t.0 != number) {
            let size = [WIDTH, HEIGHT];
            let mut upload_part = |pixels: &[[u8; 4]]| {
                let (texture, buffer) = upload(host, list, pixels, size)?;
                // A later part may fail; this copy is already recorded.
                keep.extend([texture.clone(), buffer]);
                Some(texture)
            };
            let Some(a) = upload_part(&parts[0]) else {
                return;
            };
            let Some(b) = upload_part(&parts[1]) else {
                return;
            };
            let Some(c) = upload_part(&parts[2]) else {
                return;
            };
            // The ones before live on with the lists that draw them.
            *textures = Some((number, [a, b, c]));
        }
        let Some((_, [panel, rows, still])) = textures.as_ref() else {
            return;
        };
        // Its colours weighted by how opaque it is by now.
        let alpha = f32::from(dim[3]) * faded;
        let texel: [u8; 4] = std::array::from_fn(|n| {
            if n == 3 {
                alpha.round() as u8
            } else {
                (f32::from(dim[n]) * alpha / 255.0).round() as u8
            }
        });
        let mut shade = DIM.lock().unwrap_or_else(PoisonError::into_inner);
        if shade.as_ref().is_none_or(|t| t.0 != texel) {
            let Some((texture, buffer)) = upload(host, list, &[texel], [1, 1]) else {
                return;
            };
            keep.push(buffer);
            *shade = Some((texel, texture));
        }
        let Some((_, shade)) = shade.as_ref() else {
            return;
        };
        // The colours are display values; a float back buffer holds linear
        // ones.
        let viewed = if format == DXGI_FORMAT_R16G16B16A16_FLOAT {
            DXGI_FORMAT_R8G8B8A8_UNORM_SRGB
        } else {
            DXGI_FORMAT_R8G8B8A8_UNORM
        };
        let scale = width as f32 / WIDTH as f32;
        let shift = -to_go * PANEL_RIGHT * scale;
        // SAFETY: an open list and the back buffer in the state named.
        unsafe {
            list.ResourceBarrier(&[transition(
                back,
                D3D12_RESOURCE_STATE_COPY_DEST,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
            )])
        };
        let draw = |texture: &ID3D12Resource, shift: f32| {
            crate::planes::record_at(
                host,
                list,
                back,
                [width, height],
                format,
                texture,
                viewed,
                true,
                shift,
            );
        };
        draw(shade, 0.0);
        draw(panel, shift);
        draw(rows, shift + turn * scale);
        // The still part goes at once when the layer closes.
        if !closing {
            draw(still, 0.0);
        }
        // SAFETY: as above, back to the state it came in.
        unsafe {
            list.ResourceBarrier(&[transition(
                back,
                D3D12_RESOURCE_STATE_RENDER_TARGET,
                D3D12_RESOURCE_STATE_COPY_DEST,
            )])
        };
        keep.extend([shade.clone(), panel.clone(), rows.clone(), still.clone()]);
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    fn drawn(items: Vec<Item>) -> Canvas {
        let mut canvas = Canvas::new(64, 64);
        canvas.draw(&items);
        canvas
    }

    #[test]
    fn colours_are_weighted_by_alpha_and_laid_over() {
        let whole = |fill| Item::Box {
            x: 0.0,
            y: 0.0,
            w: 64.0,
            h: 64.0,
            radius: 0.0,
            fill,
            outline: None,
        };
        let half = drawn(vec![whole([200, 100, 0, 128])]);
        assert_eq!(half.pixels[0], [100, 50, 0, 128]);
        let over = drawn(vec![whole([0, 0, 0, 128]), whole([255, 255, 255, 255])]);
        assert_eq!(over.pixels[0], [255; 4]);
    }

    #[test]
    fn rounded_corners_are_left_clear_and_outlines_stay_inside() {
        let canvas = drawn(vec![Item::Box {
            x: 8.0,
            y: 8.0,
            w: 40.0,
            h: 40.0,
            radius: 16.0,
            fill: [0, 0, 255, 255],
            outline: Some((3.0, [0, 255, 0, 255])),
        }]);
        let at = |x: usize, y: usize| canvas.pixels[y * 64 + x];
        assert_eq!(at(8, 8), [0; 4], "the corner");
        assert_eq!(at(28, 9), [0, 255, 0, 255], "the outline");
        assert_eq!(at(28, 28), [0, 0, 255, 255], "the middle");
        assert_eq!(at(28, 6), [0; 4], "outside");
    }

    #[test]
    fn controller_glyphs_come_from_segoe_mdl2() {
        if symbol_face().is_none() {
            return;
        }
        let a = text_width("\u{F093}", 24.0, true);
        assert!(a > 0.0, "the A glyph has an advance");
        let canvas = drawn(vec![Item::Text {
            x: 8.0,
            y: 32.0,
            size: 24.0,
            bold: true,
            colour: [255; 4],
            text: "\u{F093}".into(),
        }]);
        assert!(
            canvas.pixels.iter().any(|p| p[3] != 0),
            "the A glyph draws pixels"
        );
    }

    #[test]
    fn text_and_strokes_draw_inside_the_canvas_only() {
        let canvas = drawn(vec![
            Item::Text {
                x: 40.0,
                y: 50.0,
                size: 24.0,
                bold: true,
                colour: [255; 4],
                text: "WWW".into(),
            },
            Item::Line {
                from: [-10.0, 4.0],
                to: [80.0, 4.0],
                width: 4.0,
                colour: [255; 4],
            },
        ]);
        assert_eq!(canvas.pixels[4 * 64 + 30], [255; 4]);
        assert!(canvas.pixels[40 * 64..].iter().any(|p| p[3] > 0));
        assert!(text_width("WW", 24.0, false) > text_width("ii", 24.0, false));
    }

    #[test]
    fn the_panel_slides_in_and_back_out() {
        assert_eq!(motion(0.0, false), (1.0, 0.0));
        assert_eq!(motion(400.0, false), (0.0, 1.0));
        assert_eq!(motion(0.0, true), (0.0, 1.0));
        assert_eq!(motion(CLOSE, true), (1.0, 0.0));
        assert_eq!((turning(0.0), turning(TURN)), (TURN_FROM, 0.0));
        let (half, _) = motion(DELAY + 150.0, false);
        assert!(
            (half - 0.125).abs() < 1e-6,
            "eased: most of the way at half time"
        );
    }
}
