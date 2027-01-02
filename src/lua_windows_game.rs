//! bb4c window ABI. The input hook runs inside frame::input. The Win32
//! subclass copies key and wheel messages only. It never enters the VM.
use super::{Action, Keys, Reply, Target, Vm};
use crate::build_table::{Build, Code, code};
use crate::memory::read;
use crate::moments::{Four, Hook, Placed};
use crate::time::{GameText, Localize, SetText};
use crate::{events, frame, hour, log, lua_game, map_view, memory, moments};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Instant;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetActiveWindow, GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumThreadWindows, GetWindowThreadProcessId, SendMessageW, WM_KEYDOWN, WM_KILLFOCUS,
    WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_SYSKEYDOWN,
};

pub const TRIGGER: &str = "hse_feature_lua_windows";
use crate::gui_lookup::*;
const SHOW: Code = code(0x23010b0, 0x513daf690f1f2627);
const HIDE: Code = code(0x23012f0, 0xcfa4661346b9960b);
const DISPATCH: Code = code(0x2349fd0, 0xd979940677efa243);
const INPUT: Code = code(0x23495a0, 0xd93cca012cb9d454);
const PLACES: &[Code] = &[
    code(0x234aa98, 0xeeb915b089cc3eb5),
    code(0x234aab9, 0x2ffa429fe2869ec2),
    code(0x2349a0f, 0x949ff5e53b9e3c62),
    // CTextInputReceiver destructor, Adding null gui object, vector append.
    code(0x2345bce, 0x86e07e3ca33dc1ce),
    code(0x22fabdc, 0x82f289907084c091),
    code(0x11a950, 0xdb9938a6f5dd9c95),
    // Requested GUI element not found: description, name, child list and typed tables.
    code(0x23019c4, 0xbda1053f6aed6320),
    code(0x7d63c0, 0x501144e7cbaf3970),
    code(0x2304bd1, 0x5d47605d49d8f202),
    code(0x2304be6, 0xd092e822dada1e82),
    code(0x2304c15, 0x6882b9fbed716fcf),
    code(0x230197e, 0x16259f83d9e5f6e3),
    code(0x2301dee, 0x9d7fb90b82cf9a62),
    code(0x230201e, 0xc32b8a333b304093),
    code(0x230224e, 0x47fe8b76beed956b),
    code(0x230512e, 0xa558e9a9f3014c96),
    code(0x2311740, 0xd528693822cfc13c),
    code(0x2301bb5, 0x4bdae0ef5a4398e4),
    code(0x22fce10, 0xa6778a22653ac24d),
    // Button input, event type and mouse button, up and down.
    code(0x234960d, 0x3f919e5c07793096),
    code(0x23496ca, 0x740f9b7e4c85c514),
    code(0x23496ea, 0xb1798b9d35a70ee5),
    code(0x2348a70, 0xeda04195e98fcf0f),
    code(0x234a920, 0x60d3e0d80296fbf8),
    code(0x23499e1, 0x64e2a3d973c6860d),
    code(0x2349c8f, 0x02cc2dc85fa224dd),
    code(0x234a370, 0x920232f058cb3b14),
    code(0x234a390, 0x41409e17d266d4b3),
    code(0x23b11e0, 0x920232f058cb3b14),
    code(0x23b1210, 0x3620e7f4d221db8e),
    // Concrete CButtonStandard and CIcon. The abstract button has empty slots.
    code(0x23ddac0, 0xcf21d5c5f8199140),
    code(0x23de010, 0x7b19d71a427bbdac),
    code(0x23dcb60, 0x48fac62f13027b4a),
    code(0x23dcb8e, 0x3be4dcb02c4de986),
    code(0x23de030, 0xb7b007724803ca7c),
    code(0x23b1130, 0x083e91ce66c24324),
    code(0x23b1110, 0x4d8a69ce8e02387c),
    code(0x23b0e20, 0x1ff502feace25fcb),
    code(0x23b1670, 0x36c0c1ac5c79d14c),
    code(0x23b1681, 0x3277872ded9eca3e),
    code(0x23377d0, 0x1162a7a599db810b),
    code(0x11ba00, 0x34b513ae304f4ec2),
    code(0x23dcbb9, 0xbf0dc74cc681f08e),
    code(0x2337815, 0x67479b4cc1805240),
    code(0x2337838, 0xf125aed3ec7a4f0e),
    code(0xbc6560, 0x659c8de446880ea1),
    code(0x2283ad0, 0xc19bebee718ca244),
    code(0x2348180, 0x5237fc29aa1827b5),
    code(0x23813a0, 0xfa3685d9f8ced5c6),
    code(0x23481c2, 0x8bdef15332dc2a69),
    code(0x2347ff0, 0x70174ab4f252dfcd),
    code(0x234800a, 0x47d48f32dcdfe797),
    code(0x216740, 0x52a9fb5b348f1be4),
    code(0x22cacd0, 0x2dfa48779f1a60b1),
    code(0x23277d0, 0x508ebaea476cbd11),
    code(0x2327830, 0x0fbcd6906c753591),
];
static BASE: AtomicUsize = AtomicUsize::new(0);
static HOOKS: Placed = Placed::new();
static SHOWN: AtomicUsize = AtomicUsize::new(0);
static HIDDEN: AtomicUsize = AtomicUsize::new(0);
static CLICK: AtomicUsize = AtomicUsize::new(0);
static MOUSE: AtomicUsize = AtomicUsize::new(0);
static ADDED: AtomicUsize = AtomicUsize::new(0);
static DESTROYED: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// The image at base must match build and the game must not be running.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if build.sha256 != "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1" {
        return Err("unknown Lua windows build".into());
    }
    moments::check(base, PLACES)?;
    let hooks = [
        Hook {
            name: "gui root added",
            place: code(0x22faaf0, 0xa1ad2af8e9e1b4e3),
            length: 15,
            detour: added as Four as usize,
            original: &ADDED,
        },
        Hook {
            name: "container destroyed",
            place: code(0x2300890, 0x60d3efd802971575),
            length: 15,
            detour: destroyed as Four as usize,
            original: &DESTROYED,
        },
        Hook {
            name: "window shown",
            place: SHOW,
            length: 13,
            detour: shown as Four as usize,
            original: &SHOWN,
        },
        Hook {
            name: "window hidden",
            place: HIDE,
            length: 14,
            detour: hidden as Four as usize,
            original: &HIDDEN,
        },
        Hook {
            name: "button action",
            place: DISPATCH,
            length: 16,
            detour: clicked as Four as usize,
            original: &CLICK,
        },
        Hook {
            name: "right button",
            place: INPUT,
            length: 15,
            detour: mouse as Four as usize,
            original: &MOUSE,
        },
    ];
    unsafe { HOOKS.install(base, &hooks)? };
    let step = frame::Step {
        name: "lua_windows",
        before: Some(before),
        after: Some(after),
    };
    if let Err(e) = unsafe { frame::add(base, build, step) } {
        unsafe { HOOKS.uninstall() };
        return Err(e);
    }
    BASE.store(base, SeqCst);
    Ok(())
}
/// # Safety
/// No game callback may be in progress.
pub unsafe fn uninstall() {
    reset();
    BASE.store(0, SeqCst);
    unsafe {
        frame::remove("lua_windows");
        HOOKS.uninstall()
    };
}

impl Widget {
    fn position(self) -> Option<[i32; 2]> {
        let at = match self.class {
            BUTTON => self.p + 0x108,
            ICON => self.p + 0x11c,
            TEXT => read::<usize>(self.p + 0xc8)?.checked_add(0x200)?,
            BOX => self.p + 0x124,
            _ => return None,
        };
        read(at)
    }
    fn graphic(self) -> Option<(usize, usize)> {
        let (image, manager) = match self.class {
            BUTTON => (0xf8, 0xf0),
            ICON => (0xf0, 0x100),
            _ => return None,
        };
        let image = read::<usize>(self.p + image)?;
        let manager = read::<usize>(self.p + manager)?;
        if read::<usize>(image)? == 0 || read::<usize>(manager)? == 0 {
            return None;
        }
        Some((image, manager))
    }
    fn frame(self) -> Option<i32> {
        self.graphic()?;
        let get = if self.class == BUTTON {
            0x23de030
        } else {
            0x23b1130
        };
        Some(unsafe {
            std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> i32>(self.base + get)(
                self.p,
            )
        })
    }
    fn snapshot(self, act: &Action) -> Option<Action> {
        Some(match act {
            Action::Visible(_) => Action::Visible(read::<u8>(self.p + 0x75)? & 0x10 == 0),
            Action::Enabled(_) if matches!(self.class, BUTTON | ICON | BASE_BUTTON) => {
                Action::Enabled(read::<i32>(self.p + 0xb0)? != 3)
            }
            Action::Text(_) if self.class == TEXT => Action::Text(string_at(self.p + 0x110)?),
            Action::Frame(_) => Action::Frame(self.frame()?),
            Action::Picture(..) => Action::Picture(self.sprite()?, self.frame()?),
            Action::Place(_) | Action::Move(..) => Action::Place(self.position()?),
            Action::Resize(_) => Action::Resize(read(self.p + 8)?),
            _ => return None,
        })
    }
    fn sprite(self) -> Option<String> {
        let (image, manager) = self.graphic()?;
        if let Some(name) = sprite_at(self.p + 0x30) {
            return Some(name);
        }
        // Some controls have no sprite name of their own. The button's slot
        // 93 compares image slot 77 to the definition returned by the manager.
        // Recover the corresponding key, never the address, for restoration.
        let table = read::<usize>(image)?;
        if read::<usize>(table.checked_add(77 * 8)?)? != self.base + 0x11ba00 {
            return None;
        }
        let definition = read::<usize>(image + 0x10)?;
        if definition == 0 {
            return None;
        }
        let map = manager.checked_add(0x148)?;
        let entries = read::<usize>(map + 8)?;
        let count = read::<u32>(map + 0x14)? as usize + read::<u8>(map + 0x18)? as usize + 1;
        if count > 1_048_576 || entries == 0 {
            return None;
        }
        let mut block = [[0usize; 6]; 256];
        for start in (0..count).step_by(block.len()) {
            let take = (count - start).min(block.len());
            let at = entries.checked_add(start * 48)?;
            if !memory::read_into(at, &mut block[..take]) {
                return None;
            }
            for (i, row) in block[..take].iter().enumerate() {
                if row[0] as u8 != 0
                    && row[5] == definition
                    && let Some(name) = sprite_at(at + i * 48 + 8)
                {
                    return Some(name);
                }
            }
        }
        None
    }
    // Only called after snapshot has established the concrete type.
    fn apply(self, act: &Action, restore: bool) -> Option<()> {
        type Packed = unsafe extern "system" fn(usize, u64);
        type Coords = unsafe extern "system" fn(usize, *const [i32; 2]);
        type One = unsafe extern "system" fn(usize);
        type Sprite = unsafe extern "system" fn(usize, *const [usize; 4], bool);
        type Lookup = unsafe extern "system" fn(usize, *const [usize; 4]) -> usize;
        type SetFrame = unsafe extern "system" fn(usize, i32);
        let Self { base, p, class } = self;
        unsafe {
            match act {
                Action::Visible(show) => std::mem::transmute::<
                    usize,
                    unsafe extern "system" fn(usize, bool),
                >(base + 0x216740)(p, *show),
                Action::Enabled(on) => {
                    if class == ICON {
                        self.graphic()?;
                    }
                    let rva = match (class, *on) {
                        (ICON, true) => 0x23b11e0,
                        (ICON, false) => 0x23b1210,
                        (BUTTON | BASE_BUTTON, true) => 0x234a370,
                        (BUTTON | BASE_BUTTON, false) => 0x234a390,
                        _ => return None,
                    };
                    std::mem::transmute::<usize, One>(base + rva)(p)
                }
                Action::Text(value) if class == TEXT => {
                    if read::<usize>(p + 0xc8)? == 0 {
                        return None;
                    }
                    let mut out = GameText::empty();
                    if restore || value.is_empty() {
                        crate::words::give_text((&mut out as *mut GameText).cast(), value);
                    } else {
                        let key = std::ffi::CString::new(value.as_bytes()).ok()?;
                        std::mem::transmute::<usize, Localize>(base + 0x22cacd0)(
                            &mut out,
                            key.as_ptr().cast(),
                            [0u8; 0x68].as_ptr(),
                            0,
                        );
                    }
                    std::mem::transmute::<usize, SetText>(base + 0x2347ff0)(p, &mut out)
                }
                Action::Picture(name, n) => {
                    if *n < 1 && !restore {
                        return None;
                    }
                    let (_, manager) = self.graphic()?;
                    let key = std::ffi::CString::new(name.as_bytes()).ok()?;
                    // Borrowed MSVC string, never passed to a consuming setter.
                    let mut s = [0usize, 0, name.len(), name.len().max(15)];
                    if name.len() > 15 {
                        s[0] = key.as_ptr() as usize
                    } else {
                        std::ptr::copy_nonoverlapping(
                            name.as_ptr(),
                            s.as_mut_ptr().cast(),
                            name.len(),
                        )
                    }
                    if std::mem::transmute::<usize, Lookup>(base + 0x23377d0)(manager, &s) == 0 {
                        return None;
                    }
                    let rva = if class == BUTTON {
                        0x23dcb60
                    } else {
                        0x23b1670
                    };
                    std::mem::transmute::<usize, Sprite>(base + rva)(p, &s, true);
                    self.apply(&Action::Frame(*n), restore)?
                }
                Action::Frame(n) => {
                    if *n < 1 && !restore {
                        return None;
                    }
                    self.graphic()?;
                    let rva = if class == BUTTON {
                        0x23de010
                    } else {
                        0x23b1110
                    };
                    std::mem::transmute::<usize, SetFrame>(base + rva)(p, *n)
                }
                Action::Place(xy) if matches!(class, TEXT | BOX) => {
                    if read::<usize>(p + if class == TEXT { 0xc8 } else { 0x88 })? == 0 {
                        return None;
                    }
                    let rva = if class == TEXT { 0x2348180 } else { 0x23813a0 };
                    std::mem::transmute::<usize, Coords>(base + rva)(p, xy)
                }
                Action::Place(xy) | Action::Resize(xy) => {
                    let rva = if matches!(act, Action::Resize(_)) {
                        if !restore && xy.iter().any(|&v| v <= 0) {
                            return None;
                        }
                        0x2283ad0
                    } else {
                        self.graphic()?;
                        if class == BUTTON {
                            0x23ddac0
                        } else {
                            0x23b0e20
                        }
                    };
                    std::mem::transmute::<usize, Packed>(base + rva)(
                        p,
                        xy[0] as u32 as u64 | (xy[1] as u64) << 32,
                    )
                }
                _ => return None,
            }
        }
        Some(())
    }
}

fn string_at(at: usize) -> Option<String> {
    let [len, cap] = read::<[usize; 2]>(at + 16)?;
    if len > cap || len > 65535 || cap < 15 {
        return None;
    }
    let start = if cap == 15 { at } else { read(at)? };
    let mut bytes = vec![0; len];
    if len > 0 && !memory::read_into(start, &mut bytes) {
        return None;
    }
    String::from_utf8(bytes).ok()
}
fn sprite_at(at: usize) -> Option<String> {
    if let Some(name) = string_at(at).filter(|s| s.starts_with("GFX_")) {
        return Some(name);
    }
    let [ptr, len] = read::<[usize; 2]>(at)?;
    if !(1..=256).contains(&len) {
        return None;
    }
    let mut bytes = vec![0; len];
    if !memory::read_into(ptr, &mut bytes) {
        return None;
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|s| s.starts_with("GFX_"))
}

struct Motion {
    start: Instant,
    seconds: f64,
    from: [i32; 2],
    to: [i32; 2],
}
impl Motion {
    fn position(&self, elapsed: f64) -> ([i32; 2], bool) {
        let t = (elapsed / self.seconds).clamp(0., 1.);
        let blend = t * t * (3. - 2. * t);
        (
            [0, 1].map(|i| {
                (self.from[i] as f64 + (self.to[i] as f64 - self.from[i] as f64) * blend).round()
                    as i32
            }),
            t >= 1.,
        )
    }
}

#[derive(Default)]
struct Session {
    generation: usize,
    version: u64,
    undo: Vec<(Target, usize, Action)>,
    moving: HashMap<Target, Motion>,
    missing: HashSet<Target>,
    open: HashSet<String>,
    dirty: HashSet<String>,
    hover: HashSet<Target>,
    watched: HashSet<String>,
    pending: Vec<(Keys, i32, Option<(u32, WPARAM, LPARAM)>)>,
    replace_wheel: bool,
    replace_keys: Vec<Keys>,
    clicks: bool,
    right_clicks: bool,
}
thread_local! {
    static SESSION:RefCell<Session>=RefCell::default();
    static ACTIVE:Cell<bool>=const{Cell::new(false)};
    static IN_FRAME:Cell<bool>=const{Cell::new(false)};
}
fn missing(target: &Target) {
    if SESSION.with_borrow_mut(|s| s.missing.insert(target.clone())) {
        log::line(&format!(
            "lua: window or element not found: {} {}",
            target.window, target.name
        ));
    }
}
pub(crate) fn widget(target: &Target, act: Action) -> Reply {
    if !ACTIVE.get() || !hour::is_single_player() {
        return Reply::No;
    }
    let base = BASE.load(SeqCst);
    if base == 0 {
        return Reply::No;
    }
    if let Action::Point(_seconds) = act {
        #[cfg(feature = "scene")]
        if crate::camera::guide_pointer::point(&target.window, &target.name, _seconds) {
            return Reply::Yes;
        }
        return Reply::No;
    }
    let Some((w, shown)) = window(base, &target.window) else {
        missing(target);
        return Reply::No;
    };
    if act == Action::Open {
        return if shown { Reply::Yes } else { Reply::No };
    }
    let Some(item) = find(base, w, &target.name) else {
        missing(target);
        return Reply::No;
    };
    match act {
        Action::Exists => return Reply::Yes,
        Action::Position => return item.position().map_or(Reply::No, Reply::Pair),
        Action::Size => return read(item.p + 8).map_or(Reply::No, Reply::Pair),
        _ => {}
    }
    let Some(old) = item.snapshot(&act) else {
        return Reply::No;
    };
    let mut motion = None;
    if let (Action::Move(to, seconds), Action::Place(from)) = (&act, &old)
        && *seconds > 0.
    {
        motion = Some(Motion {
            start: Instant::now(),
            seconds: *seconds,
            from: *from,
            to: *to,
        });
    } else {
        let change = if let Action::Move(xy, _) = act {
            Action::Place(xy)
        } else {
            act
        };
        if item.apply(&change, false).is_none() {
            return Reply::No;
        }
    }
    SESSION.with_borrow_mut(|s| {
        if matches!(old, Action::Place(_)) {
            s.moving.remove(target);
            if let Some(m) = motion {
                s.moving.insert(target.clone(), m);
            }
        }
        if !s.undo.iter().any(|(t, _, a)| {
            t == target && std::mem::discriminant(a) == std::mem::discriminant(&old)
        }) {
            s.undo.push((target.clone(), item.class, old));
        }
    });
    Reply::Yes
}

fn restore(base: usize, changes: Vec<(Target, usize, Action)>) {
    for (t, class, old) in changes.into_iter().rev() {
        if let Some((w, _)) = window(base, &t.window)
            && let Some(item) = find(base, w, &t.name)
            && item.class == class
        {
            item.apply(&old, true);
        }
    }
}
pub(crate) fn reset() {
    if ACTIVE.replace(false) {
        // The player may have switched away. Detach from every window of
        // this thread without keeping a handle across frames.
        unsafe extern "system" fn detach(hwnd: HWND, _: LPARAM) -> i32 {
            unsafe { RemoveWindowSubclass(hwnd, Some(messages), SUBCLASS) };
            1
        }
        unsafe {
            EnumThreadWindows(
                windows_sys::Win32::System::Threading::GetCurrentThreadId(),
                Some(detach),
                0,
            );
        }
    }
    IN_FRAME.set(false);
    let old = SESSION.take();
    let base = BASE.load(SeqCst);
    if base != 0 {
        restore(base, old.undo)
    }
}
fn original(slot: &AtomicUsize) -> Four {
    unsafe { std::mem::transmute::<usize, Four>(slot.load(SeqCst)) }
}
unsafe extern "system" fn shown(p: usize, b: usize, c: usize, d: usize) -> usize {
    let result = unsafe { original(&SHOWN)(p, b, c, d) };
    opened(p);
    result
}
unsafe extern "system" fn added(gui: usize, p: usize, c: usize, d: usize) -> usize {
    let result = unsafe { original(&ADDED)(gui, p, c, d) };
    opened(p);
    result
}
fn opened(p: usize) {
    if ACTIVE.get()
        && visible(p)
        && let Some(name) = window_name(BASE.load(SeqCst), p.saturating_sub(0x30))
    {
        SESSION.with_borrow_mut(|s| {
            if s.watched.contains(&name) && !s.open.contains(&name) {
                s.dirty.insert(name);
            }
        });
    }
}
fn forget(name: &str) -> Vec<(Target, usize, Action)> {
    SESSION.with_borrow_mut(|s| {
        s.open.remove(name);
        s.dirty.remove(name);
        s.hover.retain(|t| t.window != name);
        s.moving.retain(|t, _| t.window != name);
        s.undo
            .extract_if(.., |(t, _, _)| t.window == name)
            .collect()
    })
}
unsafe extern "system" fn destroyed(p: usize, b: usize, c: usize, d: usize) -> usize {
    if ACTIVE.get()
        && let Some(name) = window_name(BASE.load(SeqCst), p)
    {
        forget(&name);
    }
    unsafe { original(&DESTROYED)(p, b, c, d) }
}
unsafe extern "system" fn hidden(p: usize, b: usize, c: usize, d: usize) -> usize {
    let base = BASE.load(SeqCst);
    if ACTIVE.get()
        && visible(p)
        && let Some(name) = window_name(base, p.saturating_sub(0x30))
    {
        for (t, class, old) in forget(&name).into_iter().rev() {
            if let Some(item) = find(base, p - 0x30, &t.name)
                && item.class == class
            {
                item.apply(&old, true);
            }
        }
    }
    unsafe { original(&HIDDEN)(p, b, c, d) }
}

fn targets(vm: &Vm, events: &[&str], key: Option<Keys>) -> Vec<Target> {
    let mut seen = HashSet::new();
    vm.state
        .handlers
        .borrow()
        .iter()
        .filter(|h| {
            events.contains(&h.event.as_str()) && h.keys == key && seen.insert(h.target.clone())
        })
        .map(|h| h.target.clone())
        .collect()
}
fn fire(
    vm: &Vm,
    base: usize,
    build: &Build,
    t: &Target,
    event: &str,
    keys: Keys,
    wheel: i32,
) -> bool {
    if !ACTIVE.get() || !hour::is_single_player() || vm.busy() {
        return false;
    }
    let Some(tag) = map_view::player(base, build) else {
        return false;
    };
    unsafe {
        events::with_country(base, build, tag, |scope| {
            vm.dispatch(scope, t, event, keys, wheel)
        })
    }
}
fn over(p: usize) -> bool {
    visible(p) && read::<u8>(p + 0x75).is_some_and(|v| v & 0x20 != 0)
}
fn click(button: usize, event: &str) -> bool {
    let base = BASE.load(SeqCst);
    lua_game::with_windows(|vm, _, build| {
        let mut replace = false;
        for t in targets(vm, &[event], None) {
            if let Some((w, true)) = window(base, &t.window)
                && let Some(item) = find(base, w, &t.name)
                && item.p == button
            {
                replace |= fire(vm, base, build, &t, event, modifiers(0), 0);
            }
        }
        replace
    })
    .unwrap_or(false)
}
unsafe extern "system" fn clicked(source: usize, event: usize, c: usize, d: usize) -> usize {
    if IN_FRAME.get()
        && SESSION.with_borrow(|s| s.clicks)
        && matches!(read::<i32>(event + 0x24), Some(5 | 6))
        && read::<i32>(event + 0x20) == Some(1)
        && let Some(button) = read::<usize>(event + 0x18)
        && click(button, "click")
    {
        return 1;
    }
    unsafe { original(&CLICK)(source, event, c, d) }
}
unsafe extern "system" fn mouse(button: usize, input: usize, c: usize, d: usize) -> usize {
    // The right release delivers its event inline, bypassing the left dispatch.
    if IN_FRAME.get()
        && SESSION.with_borrow(|s| s.right_clicks)
        && read::<i32>(input + 0x7c) == Some(0)
        && read::<u8>(input + 0x80) == Some(0)
        && read::<[i32; 2]>(input + 0x48) == Some([4, 2])
        && over(button)
        && read::<i32>(button + 0xb0) != Some(3)
        && click(button, "right_click")
    {
        if let Some(flags) = read::<u8>(button + 0xec)
            && flags & 4 != 0
        {
            unsafe { memory::write(button + 0xec, &[flags & !4], false) };
        }
        unsafe { memory::write(input + 0x80, &[1], false) };
        return 1;
    }
    unsafe { original(&MOUSE)(button, input, c, d) }
}

fn modifiers(key: u16) -> Keys {
    let down = |k: u16| unsafe { GetKeyState(k.into()) < 0 };
    Keys {
        key,
        ctrl: down(VK_CONTROL),
        shift: down(VK_SHIFT),
        alt: down(VK_MENU),
    }
}
fn typing(base: usize) -> bool {
    gui(base).and_then(|g| read::<usize>(g + 0x210)) != Some(0)
}
fn fresh_key(l: LPARAM, typing: bool) -> bool {
    l & (1 << 30) == 0 && !typing
}
const SUBCLASS: usize = 0x48534557;
thread_local! {
    static MOVED:Cell<bool>=const{Cell::new(false)};
    static REPLAY:Cell<bool>=const{Cell::new(false)};
}
unsafe extern "system" fn messages(
    hwnd: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    id: usize,
    _: usize,
) -> LRESULT {
    if msg == WM_NCDESTROY {
        unsafe { RemoveWindowSubclass(hwnd, Some(messages), id) };
    }
    let base = BASE.load(SeqCst);
    if ACTIVE.get() && base != 0 && !REPLAY.get() {
        let input = match msg {
            WM_MOUSEMOVE => {
                MOVED.set(true);
                None
            }
            WM_KILLFOCUS => {
                SESSION.with_borrow_mut(|s| s.pending.clear());
                None
            }
            WM_KEYDOWN | WM_SYSKEYDOWN if fresh_key(l, typing(base)) => {
                Some((modifiers(w as u16), 0))
            }
            WM_MOUSEWHEEL => Some((modifiers(0), ((w >> 16) as i16 as i32).signum())),
            _ => None,
        };
        if let Some((keys, wheel)) = input
            && SESSION.with_borrow_mut(|s| {
                if s.pending.len() >= 128 {
                    return false;
                }
                let defer = if wheel != 0 {
                    s.replace_wheel
                } else {
                    s.replace_keys.contains(&keys)
                };
                s.pending.push((keys, wheel, defer.then_some((msg, w, l))));
                defer
            })
        {
            return 0;
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, w, l) }
}
fn game_window() -> Option<HWND> {
    use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThreadId};
    unsafe {
        let hwnd = GetActiveWindow();
        let mut pid = 0;
        if !hwnd.is_null()
            && GetWindowThreadProcessId(hwnd, &mut pid) == GetCurrentThreadId()
            && pid == GetCurrentProcessId()
        {
            return Some(hwnd);
        }
    }
    None
}
fn listen() {
    if let Some(hwnd) = game_window() {
        unsafe { SetWindowSubclass(hwnd, Some(messages), SUBCLASS, 0) };
    }
}
unsafe fn before(base: usize, _: &Build, _: usize) {
    if !hour::is_single_player() || !lua_game::enabled() {
        ACTIVE.set(false);
        IN_FRAME.set(false);
        SESSION.take();
        return;
    }
    lua_game::with_windows(|vm, version, _| {
        let generation = hour::generation();
        if !ACTIVE.get()
            || SESSION.with_borrow(|s| (s.generation, s.version) != (generation, version))
        {
            let old = SESSION.take();
            if old.generation == generation {
                restore(base, old.undo)
            }
            let watched: HashSet<_> = targets(vm, &["open"], None)
                .into_iter()
                .map(|t| t.window)
                .collect();
            // Only initial registration needs a tree walk. Show and construction
            // already supplied a visible name, even for frequently rebuilt panels.
            let dirty = watched
                .iter()
                .filter(|n| matches!(window(base, n), Some((_, true))))
                .cloned()
                .collect();
            let handlers = vm.state.handlers.borrow();
            SESSION.set(Session {
                generation,
                version,
                dirty,
                watched,
                clicks: handlers.iter().any(|h| h.event == "click"),
                right_clicks: handlers.iter().any(|h| h.event == "right_click"),
                replace_wheel: handlers.iter().any(|h| h.event == "wheel" && h.replace),
                replace_keys: handlers
                    .iter()
                    .filter(|h| h.replace)
                    .filter_map(|h| h.keys)
                    .collect(),
                ..Session::default()
            });
            MOVED.set(true);
        }
        ACTIVE.set(true);
        if !vm.state.handlers.borrow().is_empty() {
            listen()
        }
        IN_FRAME.set(true);
    });
}
unsafe fn after(base: usize, _: &Build, _: usize) {
    if !IN_FRAME.replace(false) || !ACTIVE.get() {
        return;
    }
    lua_game::with_windows(|vm, _, build| {
        let (dirty, pending, moving) = SESSION.with_borrow_mut(|s| {
            (
                std::mem::take(&mut s.dirty),
                std::mem::take(&mut s.pending),
                std::mem::take(&mut s.moving),
            )
        });
        for (t, m) in moving {
            if let Some((w, true)) = window(base, &t.window)
                && let Some(item) = find(base, w, &t.name)
            {
                let (xy, done) = m.position(m.start.elapsed().as_secs_f64());
                if item.apply(&Action::Place(xy), false).is_some() && !done {
                    SESSION.with_borrow_mut(|s| s.moving.insert(t, m));
                }
            }
        }
        for name in dirty {
            if SESSION.with_borrow_mut(|s| s.open.insert(name.clone())) {
                fire(
                    vm,
                    base,
                    build,
                    &Target {
                        window: name,
                        name: String::new(),
                    },
                    "open",
                    modifiers(0),
                    0,
                );
                MOVED.set(true);
            }
        }
        if MOVED.replace(false) {
            for t in targets(vm, &["hover", "leave"], None) {
                let inside = hovered(base, &t);
                let changed = SESSION.with_borrow_mut(|s| {
                    if inside {
                        s.hover.insert(t.clone())
                    } else {
                        s.hover.remove(&t)
                    }
                });
                if changed {
                    fire(
                        vm,
                        base,
                        build,
                        &t,
                        if inside { "hover" } else { "leave" },
                        modifiers(0),
                        0,
                    );
                }
            }
        }
        for (keys, wheel, deferred) in pending {
            let mut replaced = false;
            if wheel != 0 {
                for t in targets(vm, &["wheel"], None) {
                    if hovered(base, &t) {
                        replaced |= fire(vm, base, build, &t, "wheel", keys, wheel);
                    }
                }
            } else if !typing(base) {
                for t in targets(vm, &["hotkey"], Some(keys)) {
                    if t.window.is_empty() || matches!(window(base, &t.window), Some((_, true))) {
                        replaced |= fire(vm, base, build, &t, "hotkey", keys, 0);
                    }
                }
            }
            // Let the game receive an unmatched or failed replacement exactly once.
            if !replaced
                && let Some((msg, w, l)) = deferred
                && let Some(hwnd) = game_window()
            {
                REPLAY.set(true);
                unsafe { SendMessageW(hwnd, msg, w, l) };
                REPLAY.set(false);
            }
        }
    });
}
fn hovered(base: usize, t: &Target) -> bool {
    matches!(window(base,&t.window),Some((w,true)) if find(base,w,&t.name).is_some_and(|item|over(item.p)))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn panel(name: &str, visible: bool) -> Box<[usize]> {
        let mut p = vec![0usize; 0x1900 / 8].into_boxed_slice();
        p[0] = ROOT;
        p[0x30 / 8] = WINDOW;
        p[0xa0 / 8] = if visible { 8usize << 40 } else { 16usize << 40 };
        p[0x17d0 / 8] = p.as_ptr() as usize + 0x1800;
        let mut bytes = [0; 8];
        bytes[..name.len()].copy_from_slice(name.as_bytes());
        p[0x1828 / 8] = usize::from_le_bytes(bytes);
        p[0x1838 / 8] = name.len();
        p[0x1840 / 8] = 15;
        p
    }
    #[test]
    fn visible_duplicate_nested_table_disappearance_and_rebuild() {
        let mut gui = [0usize; 32];
        let mut front = panel("panel", true);
        let back = panel("panel", false);
        let child = panel("child", true);
        let mut rebuilt = panel("panel", true);
        let w = front.as_ptr() as usize;
        let sub = child.as_ptr() as usize;
        let mut roots = [w + 0x30, back.as_ptr() as usize + 0x30];
        gui[0xe8 / 8] = roots.as_ptr() as usize;
        gui[0xf0 / 8] = 2usize << 32;
        let children = [sub];
        front[0x1508 / 8] = children.as_ptr() as usize;
        front[0x1510 / 8] = 1usize << 32;
        let mut button = [0usize; 32];
        button[0] = BUTTON;
        let p = button.as_ptr() as usize;
        let owner = Cell::new(sub);
        let lookup = |name| {
            let (root, shown) = in_tree(0, gui.as_ptr() as usize, name)?;
            assert!(shown);
            in_tables(0, root, |w, o| {
                Some(if w == owner.get() && o == 0x12a0 {
                    p
                } else {
                    0
                })
            })
            .map(|item| item.p)
        };
        assert_eq!(lookup("panel"), Some(p));
        assert_eq!(lookup("child"), Some(p));
        owner.set(0);
        assert_eq!(lookup("panel"), None);
        roots[0] = rebuilt.as_mut_ptr() as usize + 0x30;
        std::hint::black_box(&roots);
        owner.set(rebuilt.as_ptr() as usize);
        assert_eq!(lookup("panel"), Some(p));
        assert_eq!(lookup("child"), None);
    }
    #[test]
    fn focus_repeat_shared_game_and_elapsed_time() {
        assert!(!fresh_key(0, true));
        assert!(!fresh_key(1 << 30, false));
        assert!(fresh_key(0, false));
        ACTIVE.set(true);
        assert_eq!(widget(&Target::default(), Action::Visible(true)), Reply::No);
        ACTIVE.set(false);
        let m = Motion {
            start: Instant::now(),
            seconds: 2.,
            from: [10, 30],
            to: [40, 10],
        };
        assert_eq!(m.position(0.), ([10, 30], false));
        assert_eq!(m.position(1.), ([25, 20], false));
        assert_eq!(m.position(3.), ([40, 10], true));
    }
}
