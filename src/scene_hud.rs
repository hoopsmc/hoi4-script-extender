//! Use the same render stage as the game's hide-interface switch. While a
//! scene owns this view, omit its two GUI passes, selection rectangle and
//! map-name batches. No persistent preference or window is ever toggled.
use super::scene_input;
#[path = "scene_titles.rs"]
mod titles;
#[path = "fault_list.rs"]
mod fault_list;
use crate::build_table::{Code, code};
use crate::memory::{self, read};
use crate::{hour, log};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use titles::{Colour, Line};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, GetCursorPos};

const GUI: Code = code(0x7ef3a0, 0xe49d_d7c8_0baf_70e7);
const NAMES: Code = code(0x1953300, 0x9612_3a5f_6de9_490a);
const CONTEXT: Code = code(0x24d9f20, 0x0289_8f15_dcbb_9582);
const LINES: Code = code(0x24db260, 0xdafa_80f8_494d_58c3);
const STROKE: Code = code(0x24d8c70, 0xcd32_a40a_183e_fbdf);
const ALT_CONTEXT: Code = code(0x129180, 0x6f71_fcaf_7db1_84d0);
const ALT_LINES: Code = code(0x24cb9b0, 0xaa94_19e6_26e8_7dae);
const LAYOUT: [Code; 10] = [
    code(0x7ef421, 0x4e6d_fb46_af0c_ea5f), // screen GUI and context slot
    code(0x7ef47f, 0x47f9_3d23_6249_e381), // default context
    code(0x194ca74, 0x73a2_74ed_5a15_7953), // first name list
    code(0x194ca94, 0xe758_6c25_c838_4985), // second name list
    code(0x24d8ca1, 0xf19a_a4a4_d4df_3246), // active device
    code(0x24d8d43, 0x532f_a764_b3a6_bd45), // viewport
    code(0x24b2806, 0x8b90_abec_9aed_74a8), // alternate context slot writer
    code(0x24b291e, 0x610e_2888_f7cc_df2f), // alternate line slot writer
    code(0x24cb9c8, 0x94fc_8ddb_aa99_b777), // alternate device
    code(0x24cba69, 0x784b_39dc_f06a_9c15), // alternate viewport
];
const CONTEXT_SLOT: usize = 0x342af90;
const LINES_SLOT: usize = 0x342ade0;
// The GUI prefix is position independent. Map names need a relocated load.
const GUI_PREFIX: usize = 15;
const NAMES_PREFIX: usize = 16;
type Gui = unsafe extern "system" fn(usize);
type Names = unsafe extern "system" fn(usize, i32, usize, usize) -> usize;
type Context = unsafe extern "system" fn(usize) -> usize;
type Lines = unsafe extern "system" fn(usize, i32, f32, *const Line, *const Colour);

static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_GUI: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL_NAMES: AtomicUsize = AtomicUsize::new(0);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Renderer {
    Default,
    Alternate,
}

impl Renderer {
    fn select(context: usize, lines: usize) -> Option<Self> {
        if (context, lines) == (CONTEXT.rva, LINES.rva) {
            Some(Self::Default)
        } else if (context, lines) == (ALT_CONTEXT.rva, ALT_LINES.rva) {
            Some(Self::Alternate)
        } else {
            None
        }
    }

    fn current(base: usize) -> Option<Self> {
        Self::select(
            read::<usize>(base.checked_add(CONTEXT_SLOT)?)?.checked_sub(base)?,
            read::<usize>(base.checked_add(LINES_SLOT)?)?.checked_sub(base)?,
        )
    }

    fn methods(self) -> (Code, Code) {
        match self {
            Self::Default => (CONTEXT, LINES),
            Self::Alternate => (ALT_CONTEXT, ALT_LINES),
        }
    }

    fn viewport(self, ctx: usize) -> Option<[i32; 2]> {
        match self {
            Self::Default => {
                let device = read::<usize>(ctx).filter(|v| *v != 0)?;
                if read::<u8>(device.checked_add(0x698)?) != Some(1) {
                    return None;
                }
                read(device.checked_add(0x56c)?)
            }
            Self::Alternate => {
                let device = read::<usize>(ctx.checked_add(0x498)?).filter(|v| *v != 0)?;
                let resources = read::<[usize; 5]>(device.checked_add(0x568)?)?;
                if resources.contains(&0) {
                    return None;
                }
                read(device.checked_add(0x4f0)?)
            }
        }
    }
}

fn checked(base: usize) -> bool {
    base != 0
        && [GUI, NAMES, CONTEXT, LINES, STROKE, ALT_CONTEXT, ALT_LINES]
            .iter()
            .chain(&LAYOUT)
            .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c))
        && Renderer::current(base).is_some()
}

/// Called only after the camera build was selected by full image hash,
/// during module installation and before any calls to the renderer.
pub(super) unsafe fn install(base: usize) -> Result<(), String> {
    if BASE.load(SeqCst) != 0 || !checked(base) {
        return Err("unexpected scene renderer".into());
    }
    let gui = base + GUI.rva;
    let names = base + NAMES.rva;
    let stock_gui = memory::trampoline(gui, GUI_PREFIX).ok_or("no GUI fallback")?;
    let stock_names = memory::map_names_fallback(names, base + super::PLACES[0].settings)
        .ok_or("no name fallback")?;
    ORIGINAL_GUI.store(stock_gui, SeqCst);
    ORIGINAL_NAMES.store(stock_names, SeqCst);
    if !unsafe { memory::redirect(gui, GUI_PREFIX, paint as Gui as usize) } {
        return Err("cannot select the scene interface".into());
    }
    if !unsafe { memory::redirect(names, NAMES_PREFIX, labels as Names as usize) } {
        unsafe { memory::restore(gui) };
        return Err("cannot select the scene names".into());
    }
    BASE.store(base, SeqCst);
    super::guide_pointer::check_renderer(base);
    log::line("hook: scene interface and map names");
    Ok(())
}

pub(super) unsafe fn uninstall() {
    let base = BASE.swap(0, SeqCst);
    if base != 0 {
        unsafe {
            memory::restore(base + NAMES.rva);
            memory::restore(base + GUI.rva);
        }
    }
}

pub(super) fn ready() -> bool {
    let base = BASE.load(SeqCst);
    base != 0 && Renderer::current(base).is_some()
}

#[derive(Clone)]
struct Frame {
    screen: usize,
    window: usize,
    id: usize,
    ms: u32,
    duration: u32,
    caption: Option<Arc<str>>,
    gui: bool,
    trace: bool,
}
static FRAME: Mutex<Option<Frame>> = Mutex::new(None);
static HIT_ID: AtomicUsize = AtomicUsize::new(0);
static HIT: AtomicU64 = AtomicU64::new(0);
static TRACED: AtomicUsize = AtomicUsize::new(0);

pub(super) fn present(
    screen: usize,
    window: usize,
    id: usize,
    ms: u32,
    duration: u32,
    caption: Option<Arc<str>>,
    gui: bool,
    trace: bool,
) -> Result<(), &'static str> {
    if !checked(BASE.load(SeqCst)) {
        return Err("scene renderer changed");
    }
    *FRAME.lock().map_err(|_| "scene interface unavailable")? = Some(Frame {
        screen,
        window,
        id,
        ms,
        duration,
        caption,
        gui,
        trace,
    });
    Ok(())
}

fn frame() -> Option<Frame> {
    if !scene_input::playing() {
        return None;
    }
    let f = FRAME.lock().ok()?.clone()?;
    scene_input::showing(f.id, f.window as HWND).then_some(f)
}

unsafe extern "system" fn labels(map: usize, mode: i32, ctx: usize, scratch: usize) -> usize {
    // The caller supplies its own freshly constructed, empty list for
    // each of the two map-name layers. Leave both lists empty and owned
    // by the renderer. Never edit the game's cached names or their mode.
    if frame().is_some()
        && scratch != 0 && read::<i32>(scratch.saturating_add(12)) == Some(0)
    {
        return scratch;
    }
    let stock = unsafe { std::mem::transmute::<usize, Names>(ORIGINAL_NAMES.load(SeqCst)) };
    unsafe { stock(map, mode, ctx, scratch) }
}

unsafe extern "system" fn paint(arg: usize) {
    let stock = unsafe { std::mem::transmute::<usize, Gui>(ORIGINAL_GUI.load(SeqCst)) };
    fault_list::clear();
    if let Some(f) = frame()
        && read::<usize>(arg) == Some(f.screen)
    {
        // A scene that keeps the interface draws it first and adds only
        // its Skip button and lines on top.
        if f.gui {
            unsafe { stock(arg) };
        }
        if let Some(canvas) = Canvas::get(f.screen)
            && draw(&f, &canvas).is_some()
        {
            return;
        }
        // On any render error hand input back and use the original draw.
        scene_input::abort(f.id);
        if f.gui {
            return;
        }
    }
    unsafe { stock(arg) };
    super::guide_pointer::painted(BASE.load(SeqCst), arg);
    fault_list::show(arg);
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Rect {
    fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }
    fn centre(self) -> (i32, i32) {
        ((self.left + self.right) / 2, (self.top + self.bottom) / 2)
    }
    fn pack(self) -> u64 {
        [self.left, self.top, self.right, self.bottom]
            .into_iter()
            .enumerate()
            .fold(0, |bits, (n, v)| {
                bits | ((v.clamp(0, 65535) as u64) << (16 * n))
            })
    }
    fn unpack(bits: u64) -> Self {
        let v = |n: u32| ((bits >> (n * 16)) & 65535) as i32;
        Self {
            left: v(0),
            top: v(1),
            right: v(2),
            bottom: v(3),
        }
    }

    fn client(self, width: i32, height: i32, w: i32, h: i32) -> Self {
        Self {
            left: self.left * w / width,
            right: self.right * w / width,
            top: self.top * h / height,
            bottom: self.bottom * h / height,
        }
    }
}

pub(super) fn button(id: usize, position: isize) -> bool {
    let x = position as i16 as i32;
    let y = (position >> 16) as i16 as i32;
    HIT_ID.load(SeqCst) == id && Rect::unpack(HIT.load(SeqCst)).contains(x, y)
}

#[derive(Debug)]
struct Layout {
    top: i32,
    side: i32,
    skip: Rect,
    full: i32,
    edge: i32,
    font: i32,
}

fn layout(w: i32, h: i32, ms: u32, duration: u32) -> Layout {
    let scale = (h as f32 / 1080.).min(w as f32 / 1500.).clamp(0.65, 4.);
    let px = |v: f32| (v * scale).round() as i32;
    let bh = px(48.);
    let bw = px(126.);
    let full = ((h as f32 - w as f32 / 2.39) * 0.5)
        .round()
        .max((bh + px(32.)) as f32) as i32;
    let pad = ((w as f32 - (h - 2 * full) as f32 * 2.39) * 0.5)
        .round()
        .max(0.) as i32;
    let ramp = 500.min(duration / 2).max(1);
    let time = ms.min(duration.saturating_sub(ms)).min(ramp) as f32 / ramp as f32;
    let visible = time * time * (3. - 2. * time);
    let top = (full as f32 * visible).round() as i32;
    let side = (pad as f32 * visible).round() as i32;
    let right = w - (w * 3 / 100).max(px(20.));
    // The bars animate behind a stationary target, including the first and last frame.
    let y = h - full + (full - bh) / 2;
    Layout {
        top,
        side,
        skip: Rect {
            left: right - bw,
            top: y,
            right,
            bottom: y + bh,
        },
        full,
        edge: px(1.).max(1),
        font: px(24.),
    }
}

struct Canvas {
    ctx: usize,
    paint: Lines,
    w: i32,
    h: i32,
}

impl Canvas {
    fn get(screen: usize) -> Option<Self> {
        let base = BASE.load(SeqCst);
        if base == 0 {
            return None;
        }
        let gui = read::<usize>(screen.checked_add(0x508)?)?;
        let default = read::<usize>(gui.checked_add(0x80)?)?;
        if default == 0 {
            return None;
        }
        let renderer = Renderer::current(base)?;
        let (context, lines) = renderer.methods();
        let get = unsafe { std::mem::transmute::<usize, Context>(base + context.rva) };
        let ctx = unsafe { get(default) };
        let [w, h] = renderer.viewport(ctx)?;
        if !(480..=16384).contains(&w) || !(320..=16384).contains(&h) {
            return None;
        }
        let paint = unsafe { std::mem::transmute::<usize, Lines>(base + lines.rva) };
        Some(Self { ctx, paint, w, h })
    }

    fn strokes(&self, segments: &[Line], thickness: f32, colour: Colour) {
        if !segments.is_empty() {
            unsafe {
                (self.paint)(
                    self.ctx,
                    segments.len() as i32,
                    thickness,
                    segments.as_ptr(),
                    &colour,
                )
            };
        }
    }

    fn fill(&self, l: i32, t: i32, r: i32, b: i32, colour: Colour) {
        // The game's 2D strokes have square caps, extended by half the
        // width. Use one thick stroke for a whole bar, even at 4K.
        if l >= r || t >= b {
            return;
        }
        let (w, h) = ((r - l) as f32, (b - t) as f32);
        let x = (r + l) as f32 * 0.5;
        let y = (b + t) as f32 * 0.5;
        let d = ((w - h).abs() * 0.5).max(0.5);
        let segment = if w >= h {
            [x - d, y, x + d, y]
        } else {
            [x, y - d, x, y + d]
        };
        self.strokes(&[segment], w.min(h), colour);
    }
}

const BLACK: Colour = [0., 0., 0., 1.];
const BRASS: Colour = [0.63, 0.51, 0.30, 1.];
const GOLD: Colour = [0.93, 0.78, 0.44, 1.];
const DARK: Colour = [0.095, 0.098, 0.09, 1.];
const LIT: Colour = [0.22, 0.185, 0.115, 1.];

fn draw(f: &Frame, c: &Canvas) -> Option<()> {
    let (w, h) = (c.w, c.h);
    let a = layout(w, h, f.ms, f.duration);
    let r = a.skip;
    let hwnd = f.window as HWND;
    let mut bounds: RECT = unsafe { std::mem::zeroed() };
    if unsafe { GetClientRect(hwnd, &mut bounds) } == 0
        || !(2..=32767).contains(&bounds.right)
        || !(2..=32767).contains(&bounds.bottom)
    {
        return None;
    }
    let hit = r.client(w, h, bounds.right, bounds.bottom);
    let mut pt = POINT { x: 0, y: 0 };
    let hover = unsafe { GetCursorPos(&mut pt) != 0 && ScreenToClient(hwnd, &mut pt) != 0 }
        && hit.contains(pt.x, pt.y);
    let skip = titles::label("Skip", a.font, r.right - r.left - 8, true)?;
    let text = f
        .caption
        .as_deref()
        .and_then(|words| titles::label(words, a.font, 2 * (r.left - w / 2) - 32, false));
    if !scene_input::showing(f.id, hwnd) {
        return None;
    }
    if !f.gui {
        c.fill(0, 0, w, a.top, BLACK);
        c.fill(0, h - a.top, w, h, BLACK);
        c.fill(0, a.top, a.side, h - a.top, BLACK);
        c.fill(w - a.side, a.top, w, h - a.top, BLACK);
    }
    if r.top < h {
        let dark = if hover { LIT } else { DARK };
        let edge = a.edge;
        c.fill(
            r.left,
            r.top,
            r.right,
            r.bottom,
            if hover { GOLD } else { BRASS },
        );
        c.fill(
            r.left + edge,
            r.top + edge,
            r.right - edge,
            r.bottom - edge,
            dark,
        );
        let (x, y) = r.centre();
        skip.draw(x, y, dark, |lines, colour| c.strokes(lines, 1., colour));
        if let Some(text) = text {
            // Without the bar behind it a line needs its own plate.
            let ground = if f.gui {
                c.fill(w - r.left + 8, r.top, r.left - 8, r.bottom, DARK);
                DARK
            } else {
                BLACK
            };
            text.draw(w / 2, y, ground, |lines, colour| {
                c.strokes(lines, 1., colour)
            });
        }
    }
    HIT.store(hit.pack(), SeqCst);
    HIT_ID.store(f.id, SeqCst);
    if f.trace && a.top == a.full && TRACED.swap(f.id, SeqCst) != f.id {
        let (x, y) = hit.centre();
        log::line(&format!(
            "scene matte {w} {h} bars {} sides {} skip {x} {y}",
            a.top, a.side
        ));
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renderer_change_requires_a_complete_pair_and_a_live_viewport() {
        assert_eq!(
            Renderer::select(CONTEXT.rva, LINES.rva),
            Some(Renderer::Default)
        );
        assert_eq!(
            Renderer::select(ALT_CONTEXT.rva, ALT_LINES.rva),
            Some(Renderer::Alternate)
        );
        assert!(Renderer::select(CONTEXT.rva, ALT_LINES.rva).is_none());
        assert!(Renderer::select(ALT_CONTEXT.rva, LINES.rva).is_none());
        let mut device = [0usize; 0x6a0 / 8];
        let mut context = [0usize; 0x4a0 / 8];
        context[0] = device.as_mut_ptr() as usize;
        context[0x498 / 8] = context[0];
        let ctx = context.as_ptr() as usize;
        device[0x568 / 8] = 1920usize << 32;
        device[0x570 / 8] = 1080;
        assert_eq!(Renderer::Default.viewport(ctx), None);
        device[0x698 / 8] = 1;
        assert_eq!(Renderer::Default.viewport(ctx), Some([1920, 1080]));
        device[0x4f0 / 8] = (1440usize << 32) | 2560;
        assert_eq!(Renderer::Alternate.viewport(ctx), None);
        device[0x568 / 8..=0x588 / 8].fill(1);
        assert_eq!(Renderer::Alternate.viewport(ctx), Some([2560, 1440]));
    }

    #[test]
    fn framing_tracks_resolution_instead_of_the_ui_scale() {
        for (w, h) in [
            (640, 480),
            (1280, 720),
            (1920, 1080),
            (2560, 1440),
            (3440, 1440),
            (5120, 1440),
            (3840, 2160),
        ] {
            let frame = layout(w, h, 550, 9000);
            let visible = (w - 2 * frame.side) as f32 / (h - 2 * frame.top) as f32;
            assert!((visible - 2.39).abs() < 0.011, "{w} {h} {frame:?}");
            let r = frame.skip;
            assert!(r.top >= h - frame.top && r.bottom < h && r.right < w && r.left > w / 2);
            assert!(frame.font >= 15);
            assert_eq!(Rect::unpack(r.pack()), r);
            let hit = r.client(w, h, w / 2, h / 2);
            let (x, y) = r.centre();
            assert!(hit.contains(x / 2, y / 2));
            assert!(!hit.contains(x / 2, hit.top - 1));
            assert!(!hit.contains(hit.right, y / 2));
            for ms in [0, 100, 19_999, 300_000, 599_999] {
                assert_eq!(layout(w, h, ms, 600_000).skip, r);
            }
            assert_eq!(layout(w, h, 0, 9000).top, 0);
            assert_eq!(layout(w, h, 250, 9000).top, layout(w, h, 8750, 9000).top);
            assert_eq!(layout(w, h, 9000, 9000).top, 0);
        }
    }
}
