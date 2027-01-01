//! Event spotlight. Only the map callback reads script requests. The renderer
//! receives a copy of the visual settings and samples the actual pointer at
//! draw time, including on pause. Neither path writes a campaign flag.
#[path = "ground_cursor_fx.rs"]
mod fx;

use crate::build_table::{Build, Code, code};
use crate::flags::{self, Flag};
use crate::memory::{self, read};
use crate::{hour, log, moments, stubs, war_goals};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ScreenToClient;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
};

#[derive(Clone, Copy)]
struct Layout {
    // Shared map constant writer, two stores bracketing the spare slots,
    // a caller and the local-player lookup. The first 15 bytes are whole
    // stack/register instructions without branches or relative operands.
    checks: [Code; 5],
    player: usize,
}

const LAYOUTS: &[(&str, Layout)] = &[
    (
        "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
        Layout {
            checks: [
                code(0x1a18bd0, 0xfcf0_1799_3cfa_9988),
                code(0x1a18e5b, 0x09ca_83e0_726b_b785),
                code(0x1a18fa5, 0x9a0d_8779_5869_ab99),
                code(0x1a18ad2, 0x5534_609e_c6d1_3a81),
                code(0x1bc044e, 0xf9aa_7ae6_9788_53c0),
            ],
            player: 0x4b0,
        },
    ),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Lamp {
    dark: bool,
    radius: u32,
    soft: u32,
    rgb: [u32; 3],
    fade: u32,
}

fn request(list: &[Flag]) -> Option<Lamp> {
    let get = |key: &str| {
        list.iter()
            .find(|f| f.name.as_ref() == key)
            .map(|f| f.value)
    };
    let setting =
        |key: &str, default: i16, high: i16| get(key).unwrap_or(default).clamp(0, high) as u32;
    let (dark, radius) = match (get("hse_cursor_light"), get("hse_cursor_light_dark")) {
        (Some(r), _) => (false, r),
        (None, Some(r)) => (true, r),
        _ => return None,
    };
    Some(Lamp {
        dark,
        radius: if radius <= 1 {
            210
        } else {
            radius.clamp(24, 1600) as u32
        },
        soft: setting("hse_cursor_softness", 60, 100),
        rgb: [
            setting("hse_cursor_red", 255, 255),
            setting("hse_cursor_green", 218, 255),
            setting("hse_cursor_blue", 154, 255),
        ],
        fade: setting("hse_cursor_fade_ms", 350, 5000),
    })
}

#[derive(Clone, Copy)]
struct Fade {
    lamp: Lamp,
    since: Instant,
    start: f32,
    on: bool,
}

impl Fade {
    fn amount(self, now: Instant) -> f32 {
        let t = if self.lamp.fade == 0 {
            1.0
        } else {
            (now.saturating_duration_since(self.since).as_secs_f32() * 1000.0
                / self.lamp.fade as f32)
                .min(1.0)
        };
        let end = if self.on { 1.0 } else { 0.0 };
        self.start + (end - self.start) * t * t * (3.0 - 2.0 * t)
    }

    fn update(old: Option<Self>, desired: Option<Lamp>, now: Instant) -> Option<Self> {
        if let Some(mut f) = old
            && f.on == desired.is_some()
        {
            if let Some(lamp) = desired {
                f.lamp = lamp;
            }
            return (f.on || f.amount(now) > 0.0).then_some(f);
        }
        let start = old.map_or(0.0, |f| f.amount(now));
        let lamp = desired.or_else(|| old.map(|f| f.lamp))?;
        Some(Self {
            lamp,
            since: now,
            start,
            on: desired.is_some(),
        })
    }
}

struct View {
    campaign: hour::Campaign,
    generation: usize,
    screen_slot: usize,
    screen: usize,
    next: Instant,
    index: Option<usize>,
    player: i32,
    fade: Option<Fade>,
}

static VIEW: Mutex<Option<View>> = Mutex::new(None);
static ENTRY: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static INCLUDE: AtomicBool = AtomicBool::new(false);
static POST: AtomicBool = AtomicBool::new(false);
static REFUSED: AtomicBool = AtomicBool::new(false);
static LIT: AtomicBool = AtomicBool::new(false);

pub(super) fn offered() -> bool {
    ENTRY.load(SeqCst) != 0
        && INCLUDE.load(SeqCst)
        && super::active()
        && super::SOLID.load(SeqCst)
        && !REFUSED.load(SeqCst)
}

pub(super) fn include(source: Vec<u8>) -> Vec<u8> {
    if ENTRY.load(SeqCst) == 0 {
        return source;
    }
    let changed = fx::include(&source);
    INCLUDE.store(changed.is_some(), SeqCst);
    changed.unwrap_or(source)
}

type Fill = unsafe extern "system" fn(usize, usize, usize);

pub(super) unsafe fn install(base: usize, build: &Build) {
    let Ok(layout) = moments::places(LAYOUTS, build.sha256) else {
        return;
    };
    if base == 0
        || !layout
            .checks
            .iter()
            .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c))
    {
        log::line("cursor light off: unknown map constants");
        return;
    }
    let at = base + layout.checks[0].rva;
    let Some(rest) = memory::trampoline(at, 15) else {
        return;
    };
    ORIGINAL.store(rest, SeqCst);
    if !unsafe { memory::redirect(at, 15, fill as Fill as usize) } {
        return;
    }
    ENTRY.store(at, SeqCst);
    stubs::patch_with_status("\\gfx\\fx\\restorescene.shader", fx::post, |ok| {
        POST.store(ok, SeqCst);
        REFUSED.store(!ok, SeqCst);
    });
    log::line("hook: cursor light map constants");
}

pub(super) unsafe fn uninstall() {
    let at = ENTRY.swap(0, SeqCst);
    if at != 0 {
        unsafe { memory::restore(at) };
    }
    INCLUDE.store(false, SeqCst);
    POST.store(false, SeqCst);
    REFUSED.store(false, SeqCst);
    clear();
}

pub(super) fn clear() {
    LIT.store(false, SeqCst);
    if let Ok(mut view) = VIEW.lock() {
        *view = None;
    }
}

// Re-read the table head every time. Cache only the numeric index, and
// recheck its tag so a tag switch or a new campaign cannot borrow a light.
fn country(
    base: usize,
    build: &Build,
    game: usize,
    player: i32,
    index: &mut Option<usize>,
) -> Option<Lamp> {
    if player <= 0 {
        return None;
    }
    let layout = moments::places(war_goals::BUILDS, build.sha256).ok()?;
    let list = moments::pointers(
        game.checked_add(layout.country_list)?,
        game.checked_add(layout.country_count)?,
    );
    let matches = |&at: &usize| {
        at != 0 && at.checked_add(layout.country_tag).and_then(read::<i32>) == Some(player)
    };
    let cached = (*index).filter(|&i| list.get(i).is_some_and(matches));
    *index = cached.or_else(|| list.iter().position(matches));
    let at = *list.get((*index)?)?;
    let store = read::<usize>(at.checked_add(layout.country_flags)?)?;
    request(&flags::ours(base, build, store))
}

/// Only called on the existing map callback, outside an hour and a load.
/// Throttle flag lookups, never pointer sampling.
pub(super) fn poll(current: Option<(hour::Campaign, bool)>) {
    if ENTRY.load(SeqCst) == 0 {
        return;
    }
    let Some((campaign, _)) = current.filter(|_| offered()) else {
        clear();
        return;
    };
    let now = Instant::now();
    let (mut index, previous) = {
        let Ok(view) = VIEW.lock() else { return };
        match view.as_ref().filter(|v| v.campaign == campaign) {
            Some(v) if now < v.next => return,
            Some(v) => (v.index, Some((v.player, v.fade))),
            None => (None, None),
        }
    };
    let Some((base, build)) = hour::paint_source(campaign) else {
        return;
    };
    let Ok(layout) = moments::places(LAYOUTS, build.sha256) else {
        clear();
        return;
    };
    let screen_slot = base + build.in_game_screen;
    let Some(screen) = read::<usize>(screen_slot).filter(|&s| s != 0) else {
        clear();
        return;
    };
    let Some(game) = read::<usize>(base + build.game_state).filter(|&g| g != 0) else {
        clear();
        return;
    };
    let Some(player) = read::<i32>(game.saturating_add(layout.player)) else {
        clear();
        return;
    };
    let wanted = country(base, &build, game, player, &mut index)
        .or_else(|| request(&flags::global(base, &build)))
        .filter(|lamp| {
            if lamp.dark {
                super::HEIGHT_OK.load(SeqCst)
            } else {
                POST.load(SeqCst)
            }
        });
    if hour::running() || hour::loading() || hour::paint_campaign() != current {
        return;
    }
    let old = previous
        .filter(|(tag, _)| *tag == player)
        .and_then(|(_, fade)| fade);
    let fade = Fade::update(old, wanted, now);
    if let Ok(mut slot) = VIEW.lock() {
        let live = fade.is_some();
        *slot = Some(View {
            campaign,
            generation: hour::generation(),
            screen_slot,
            screen,
            next: now + Duration::from_millis(50),
            index,
            player,
            fade,
        });
        if LIT.swap(live, SeqCst) != live {
            log::line(if live {
                "cursor light: on"
            } else {
                "cursor light: off"
            });
        }
    }
}

fn encode(lamp: Lamp, amount: f32, point: [i32; 2], size: [i32; 2]) -> [u32; 3] {
    let [w, h] = size;
    let [x, y] = point;
    let axis = |v: i32, n: i32| ((v as f32 + 0.5) * 8190.0 / n as f32).round() as u32;
    let pos = if (0..w).contains(&x) && (0..h).contains(&y) {
        (axis(x, w) << 13) | axis(y, h)
    } else {
        8191 << 13
    };
    let aspect = (w as f32 / h as f32 * 128.0).round().clamp(1.0, 1023.0) as u32;
    let [r, g, b] = lamp.rgb.map(|n| (n * 127 + 127) / 255);
    let alpha = (255.0 * amount.clamp(0.0, 1.0)).round() as u32;
    [
        0x3800_0000 | pos,
        0x4000_0000 | (aspect << 19) | ((lamp.dark as u32) << 18) | (lamp.soft << 11) | lamp.radius,
        0x4000_0000 | (r << 22) | (g << 15) | (b << 8) | alpha,
    ]
}

fn sample() -> Option<[u32; 3]> {
    if !LIT.load(SeqCst) || hour::loading() || !offered() {
        return None;
    }
    let fade = {
        let slot = VIEW.lock().ok()?;
        let view = slot.as_ref()?;
        if view.generation != hour::generation()
            || read::<usize>(view.screen_slot) != Some(view.screen)
        {
            return None;
        }
        view.fade?
    };
    let amount = fade.amount(Instant::now());
    if amount <= 0.0 {
        return None;
    }
    let mut bounds = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut p = POINT { x: 0, y: 0 };
    let mut pid = 0;
    // Read only the foreground client of this process. No mouse capture,
    // input messages, window changes or desktop overlay.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut pid) == 0
            || pid != GetCurrentProcessId()
            || GetClientRect(window, &mut bounds) == 0
            || bounds.right <= 0
            || bounds.bottom <= 0
            || GetCursorPos(&mut p) == 0
            || ScreenToClient(window, &mut p) == 0
        {
            return None;
        }
    }
    Some(encode(
        fade.lamp,
        amount,
        [p.x, p.y],
        [bounds.right, bounds.bottom],
    ))
}

unsafe extern "system" fn fill(out: usize, renderer: usize, frame: usize) {
    let original = unsafe { std::mem::transmute::<usize, Fill>(ORIGINAL.load(SeqCst)) };
    unsafe { original(out, renderer, frame) };
    // These are padding in the checked map upload, never a game object.
    // Always zero stale data when the effect ends or the menu takes over.
    if out == 0 || !memory::writable(out, 0x1a0) {
        return;
    }
    let words = sample().unwrap_or_default();
    for (offset, value) in [0x15c, 0x198, 0x19c].into_iter().zip(words) {
        unsafe { ((out + offset) as *mut u32).write_unaligned(value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flag(name: &str, value: i16) -> Flag {
        Flag {
            token: 1,
            name: name.into(),
            value,
        }
    }

    #[test]
    fn a_local_request_overrides_the_world_and_expires_without_a_flag_write() {
        let global = request(&[flag("hse_cursor_light", 210)]).unwrap();
        let local = request(&[
            flag("hse_cursor_light_dark", 300),
            flag("hse_cursor_red", 0),
            flag("hse_cursor_softness", 125),
            flag("hse_cursor_fade_ms", 1000),
        ]);
        let lamp = local.or(Some(global)).unwrap();
        assert!(lamp.dark);
        assert_eq!(
            (lamp.radius, lamp.soft, lamp.rgb),
            (300, 100, [0, 218, 154])
        );
        assert!(request(&[flag("hse_cursor_fade_ms", 1000)]).is_none());
        let t = Instant::now();
        let half = t + Duration::from_millis(500);
        let start = Fade::update(None, local, t).unwrap();
        let stay = Fade::update(Some(start), local, half).unwrap();
        assert_eq!(stay.amount(half), 0.5);
        let end = Fade::update(Some(stay), None, half).unwrap();
        assert_eq!(end.amount(half), 0.5);
        assert!(Fade::update(Some(end), None, half + Duration::from_secs(1)).is_none());
        assert!(Fade::update(None, None, t).is_none());
    }

    #[test]
    fn the_shader_receives_client_coordinates_even_at_ultrawide_resolutions() {
        let lamp = request(&[flag("hse_cursor_light", 210)]).unwrap();
        let [pos, style, tint] = encode(lamp, 0.5, [1719, 539], [3440, 1080]);
        assert_eq!((pos >> 26, style >> 29, tint >> 29), (14, 2, 2));
        assert!(
            [pos, style, tint]
                .iter()
                .all(|&x| f32::from_bits(x).is_normal())
        );
        assert_eq!(((pos >> 13) & 8191, pos & 8191), (4094, 4091));
        assert_eq!(
            ((style >> 19) & 1023, (style >> 11) & 127, style & 2047),
            (408, 60, 210)
        );
        assert_eq!(tint & 255, 128);
        let outside = encode(lamp, 1.0, [-1, 150], [1920, 1080]);
        assert_eq!((outside[0] >> 13) & 8191, 8191);
    }

    #[test]
    fn stock_shaders_keep_the_same_buffer_size_and_unknown_layouts_stay_off() {
        let Some(root) = std::env::var_os("ProgramFiles(x86)") else {
            return;
        };
        let dir =
            std::path::PathBuf::from(root).join("Steam/steamapps/common/Hearts of Iron IV/gfx/FX");
        let Ok(raw) = std::fs::read(dir.join("standardfuncsgfx.fxh")) else {
            return;
        };
        let ground = super::super::solid_shader(&raw).unwrap();
        let patch = fx::include(&ground).unwrap();
        assert!(fx::include(&patch).is_none());
        let drift = String::from_utf8(ground)
            .unwrap()
            .replacen("AmbientPosZ;", "Different;", 1);
        assert!(fx::include(drift.as_bytes()).is_none());
        let post = std::fs::read(dir.join("restorescene.shader")).unwrap();
        let patched = fx::post(&post).unwrap();
        assert!(fx::post(&patched).is_none());
        assert!(fx::post(b"unrelated").is_none());
    }
}

#[cfg(test)]
#[path = "ground_overlay_tests.rs"]
mod overlay_tests;
