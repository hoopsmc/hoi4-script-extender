//! Game speed, pause and the date in the top bar, set by script.
//!
//! - global flag `hse_speed`, value 1 to 5: the speed stays at this while the flag is set
//! - global flag `hse_pause`: the game pauses once after the hour, then the flag is cleared
//! - global flag `hse_date_hidden`: the top bar shows no date while the flag is set
//! - global flag `hse_date_text_<key>`: the top bar shows the localisation text `<key>` instead

use crate::build_table::{Build, Code, code};
use crate::flags;
use crate::hour::{self, stands};
use crate::memory::{self, read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[path = "event_speed.rs"]
pub mod speed_lock;
#[path = "event_pause.rs"]
pub mod no_pause;
#[cfg(feature = "camera")]
#[path = "pause_hold.rs"]
pub(crate) mod pause_hold;

const TEXT_PREFIX: &str = "hse_date_text_";

#[path = "time_speed.rs"]
mod speed;
type TogglePause = unsafe extern "system" fn(usize, i32);
type Refresh = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
pub(crate) type Localize = unsafe extern "system" fn(*mut GameText, *const u8, *const u8, i32) -> usize;
pub(crate) type SetText = unsafe extern "system" fn(usize, *mut GameText);

#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub sha256: &'static str,
    /// Direct setter on ffbb, speed command execute entry on bb4c.
    pub set_speed: Code,
    pub speed: usize,
    /// toggle_pause(in_game_screen, mode): mode 1 is the player's own pause.
    pub toggle_pause: Code,
    pub toggle_slot: usize,
    pub is_paused: Code,
    pub paused_slot: usize,
    pub paused: usize,
    /// The entry in a function table of the top bar that redraws the date, and what stands there.
    pub date_slot: usize,
    pub date_refresh: Code,
    /// From the object that function gets to the top bar.
    pub date_owner_back: usize,
    pub date_widget: usize,
    /// set_text(widget, text): takes the text over and frees it.
    pub set_text: Code,
    pub localize: Code,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    set_speed: code(0xb728f0, 0x000c_afb0_0115_0378),
    speed: 0x450,
    toggle_pause: code(0x7f69f0, 0x48fa_c62f_1302_7b4a),
    toggle_slot: 72,
    is_paused: code(0x7d5d40, 0x8d3d_58c5_1c3d_d6b9),
    paused_slot: 94,
    paused: 0x6d9,
    date_slot: 0x2e807e0,
    date_refresh: code(0x20fca90, 0x789c_9b23_2183_346b),
    date_owner_back: 0x30,
    date_widget: 0x80,
    set_text: code(0x2347ff0, 0x7017_4ab4_f252_dfcd),
    localize: code(0x22cacd0, 0x2dfa_4877_9f1a_60b1),
}];

/// The game's text object. Empty and up to 15 characters need no memory of the game.
#[repr(C)]
pub(crate) struct GameText {
    inside: [u8; 16],
    length: usize,
    capacity: usize,
}

impl GameText {
    pub(crate) fn empty() -> Self {
        Self { inside: [0; 16], length: 0, capacity: 15 }
    }

}

struct State {
    base: usize,
    build: Build,
    places: Places,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// Skip the flag scan in campaigns that use the normal date.
static DATE_REQUESTED: AtomicBool = AtomicBool::new(false);
static REFRESH: AtomicUsize = AtomicUsize::new(0);

fn places(build: &Build) -> Option<&'static Places> {
    PLACES.iter().find(|places| places.sha256 == build.sha256)
}

pub fn check_at(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    speed::check(base, build, places)?;
    for (what, code) in [
        ("set game speed", &places.set_speed),
        ("toggle pause", &places.toggle_pause),
        ("is paused", &places.is_paused),
        ("date refresh", &places.date_refresh),
        ("set text", &places.set_text),
        ("localize", &places.localize),
    ] {
        if !stands(base, code) {
            return Err(format!("the game's code at \"{what}\" is not as expected"));
        }
    }
    let table = base + build.in_game_screen_table;
    for (what, slot, code) in [
        ("pause in the screen's table", places.toggle_slot, &places.toggle_pause),
        ("paused in the screen's table", places.paused_slot, &places.is_paused),
    ] {
        if read::<usize>(table + 8 * slot) != Some(base + code.rva) {
            return Err(format!("\"{what}\" is not as expected"));
        }
    }
    if read::<usize>(base + places.date_slot) != Some(base + places.date_refresh.rva) {
        return Err("another program already changed the top bar's date".into());
    }
    Ok(())
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    check_at(base, build, places(build).ok_or("this game version is not known")?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = places(build).ok_or("this game version is not known")?;
    unsafe { install_at(base, build, places) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    check_at(base, build, places)?;
    REFRESH.store(base + places.date_refresh.rva, Ordering::SeqCst);
    let mut state = STATE.lock().map_err(|_| "internal lock")?;
    let slot = base + places.date_slot;
    let original = base + places.date_refresh.rva;
    if !unsafe { memory::replace_pointer(slot, original, date_detour as Refresh as usize) } {
        return Err("the top bar's date could not be hooked".into());
    }
    *state = Some(State { base, build: *build, places: *places });
    drop(state);
    crate::log::line("hook: date refresh");
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock()
        && let Some(state) = state.take()
    {
        let slot = state.base + state.places.date_slot;
        let original = state.base + state.places.date_refresh.rva;
        unsafe { memory::replace_pointer(slot, date_detour as Refresh as usize, original) };
    }
    DATE_REQUESTED.store(false, Ordering::SeqCst);
}

/// Runs where the game itself has just written the date. It writes over it with the game's own two
/// functions, because a later moment would let the date be seen.
unsafe extern "system" fn date_detour(a: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Refresh>(REFRESH.load(Ordering::SeqCst)) };
    let result = unsafe { original(a, b, c, d) };
    // The paint module can be absent in a partial installation.
    if !crate::ground::active() {
        hour::before_frame();
    }
    // The date text is a picture, so it shows in shared games too. Speed and pause do not.
    if !DATE_REQUESTED.load(Ordering::SeqCst) || hour::loading() || hour::current_session() == 0 {
        return result;
    }
    let Some((base, build, places)) =
        STATE.lock().ok().and_then(|state| state.as_ref().map(|s| (s.base, s.build, s.places)))
    else {
        return result;
    };
    // Another single-player save can draw its top bar before the first tick.
    // Read that world's flags instead of reusing the last world's date text.
    let found = flags::global(base, &build);
    let key = if found.iter().any(|flag| &*flag.name == "hse_date_hidden") {
        ""
    } else if let Some(key) = agreed(found.iter().filter_map(|flag| {
        flag.name.strip_prefix(TEXT_PREFIX).filter(|key| !key.is_empty())
    })) {
        key
    } else {
        return result;
    };
    let widget = a.checked_sub(places.date_owner_back)
        .and_then(|owner| owner.checked_add(places.date_widget))
        .and_then(read::<usize>);
    let Some(widget) = widget.filter(|&widget| widget != 0) else { return result };
    let mut text = GameText::empty();
    if !key.is_empty() {
        let localize =
            unsafe { std::mem::transmute::<usize, Localize>(base + places.localize.rva) };
        let key = format!("{key}\0");
        let no_arguments = [0u8; 0x68];
        unsafe { localize(&mut text, key.as_ptr(), no_arguments.as_ptr(), 0) };
    }
    unsafe { std::mem::transmute::<usize, SetText>(base + places.set_text.rva)(widget, &mut text) };
    result
}

/// Identical requests agree. Conflicting ones leave the game in control.
fn agreed<T: Copy + Eq>(mut wishes: impl Iterator<Item = T>) -> Option<T> {
    let first = wishes.next()?;
    wishes.all(|wish| wish == first).then_some(first)
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let Some(places) = STATE.lock().ok().and_then(|state| state.as_ref().map(|state| state.places))
    else {
        return;
    };
    let store = flags::global_store(base, build);
    let found = flags::ours(base, build, store);
    DATE_REQUESTED.store(found.iter().any(|flag| {
        &*flag.name == "hse_date_hidden" || flag.name.starts_with(TEXT_PREFIX)
    }), Ordering::SeqCst);
    if !single_player || crate::stubs::pictures_only() {
        return;
    }
    let speeds = found.iter()
        .filter(|flag| &*flag.name == "hse_speed" && (1..=5).contains(&flag.value))
        .map(|flag| i32::from(flag.value) - 1);
    if let Some(wanted) = agreed(speeds) {
        let game = read::<usize>(base + build.game_state).unwrap_or(0);
        unsafe { speed::apply(base, build, &places, game, wanted) };
    }
    for flag in found.iter().filter(|flag| &*flag.name == "hse_pause") {
        let screen = read::<usize>(base + build.in_game_screen).unwrap_or(0);
        let ours = screen != 0 && read::<usize>(screen) == Some(base + build.in_game_screen_table);
        if ours && read::<u8>(screen + places.paused) == Some(0) {
            let toggle = unsafe {
                std::mem::transmute::<usize, TogglePause>(base + places.toggle_pause.rva)
            };
            unsafe { toggle(screen, 1) };
        }
        unsafe { flags::clear(base, build, store, flag.token) };
    }
}
