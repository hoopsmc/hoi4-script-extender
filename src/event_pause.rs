//! A timed pause restriction applies only to the pause key and top-bar button.
//! Automatic pauses, focus changes and the menu share the same screen method.
use super::{STATE, TogglePause, agreed};
use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::{flags, hour};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

const CHECKS: [Code; 4] = [
    code(0x7e714f, 0xb843_b910_41fb_335e),  // keyboard
    code(0x2101c39, 0x8f6a_2f0a_883b_99b1), // top bar
    code(0x2101c3e, 0xbdb0_b499_0837_24f0), // end of button call
    code(0x7f6abc, 0x3776_6f89_0122_56b4),  // paused and manual bytes
];

#[derive(Clone, Copy)]
struct Binding {
    slot: usize,
    original: usize,
    inputs: [usize; 2],
}

static BINDING: Mutex<Option<Binding>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

fn locks(active: &[flags::Flag]) -> impl Iterator<Item = &flags::Flag> {
    active.iter().filter(|f| f.name.as_ref() == "hse_no_pause")
}

// The save may be opened without the event that would have released
// the controls. Only reconcile a successful load into a private game.
pub(crate) fn loaded(base: usize, build: &Build) {
    if !BINDING.lock().is_ok_and(|b| b.is_some()) {
        return;
    }
    let store = flags::global_store(base, build);
    for f in locks(&flags::timed(base, build)) {
        unsafe { flags::clear(base, build, store, f.token) };
    }
}

/// Windows x64 passes the screen and mode in RCX and EDX. Keep the game's
/// return address intact and supply a copy as the third argument before the
/// compiler can change the stack. No stack walk or input interception.
#[unsafe(naked)]
unsafe extern "system" fn dispatch(_: usize, _: i32) {
    core::arch::naked_asm!("mov r8, [rsp]", "jmp {}", sym toggle);
}

fn restricted(screen: usize, source: usize) -> bool {
    let Some(binding) = BINDING.lock().ok().and_then(|b| *b) else {
        return false;
    };
    if !binding.inputs.contains(&source) {
        return false;
    }
    #[cfg(feature = "camera")]
    super::pause_hold::manual(screen);
    if !hour::is_single_player() {
        return false;
    }
    let Some((base, build, places)) = STATE
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| (s.base, s.build, s.places)))
    else {
        return false;
    };
    if screen == 0
        || read::<usize>(base + build.in_game_screen) != Some(screen)
        || read::<usize>(screen) != Some(base + build.in_game_screen_table)
        || read::<u8>(screen.saturating_add(places.paused)) != Some(0)
    {
        return false;
    }
    let active = flags::timed(base, &build);
    agreed(locks(&active).map(|f| f.value)) == Some(1)
}

unsafe extern "system" fn toggle(screen: usize, mode: i32, source: usize) {
    if mode != 1 || !restricted(screen, source) {
        let original = unsafe { std::mem::transmute::<usize, TogglePause>(ORIGINAL.load(SeqCst)) };
        unsafe { original(screen, mode) };
    }
}

/// Also used by the camera. A foreign replacement can never pass as ours.
#[cfg(feature = "camera")]
pub(crate) fn matches(slot: usize, original: usize) -> bool {
    let current = read::<usize>(slot);
    current == Some(original)
        || (current == Some(dispatch as TogglePause as usize)
            && BINDING.lock().is_ok_and(|b| {
                b.is_some_and(|link| link.slot == slot && link.original == original)
            }))
}

/// # Safety
/// Run at startup after the time module and before the first game input.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if base == 0
        || build.sha256 != super::PLACES[0].sha256
        || !CHECKS
            .iter()
            .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c))
    {
        return Err("unrecognised pause controls".into());
    }
    // Only the two verified returns from the player's input paths.
    unsafe { install_at(base, build, [base + 0x7e715d, base + 0x2101c4b]) }
}

/// # Safety
/// As for install. The addresses must be the two manual call returns of the
/// selected image or of a matching offline stand-in.
pub unsafe fn install_at(base: usize, build: &Build, inputs: [usize; 2]) -> Result<(), String> {
    let mut binding = BINDING.lock().map_err(|_| "internal pause lock")?;
    let places = STATE
        .lock()
        .map_err(|_| "internal time lock")?
        .as_ref()
        .filter(|s| s.base == base && s.build.sha256 == build.sha256)
        .map(|s| s.places)
        .ok_or("pause control needs the active time module")?;
    let slot = base + build.in_game_screen_table + 8 * places.toggle_slot;
    let original = base + places.toggle_pause.rva;
    if binding.is_some()
        || inputs.contains(&0)
        || inputs[0] == inputs[1]
        || read::<usize>(slot) != Some(original)
        || !hour::stands(base, &places.toggle_pause)
        || !hour::stands(base, &places.is_paused)
    {
        return Err("unexpected pause switch".into());
    }
    ORIGINAL.store(original, SeqCst);
    if !unsafe { memory::replace_pointer(slot, original, dispatch as TogglePause as usize) } {
        return Err("cannot select manual pause inputs".into());
    }
    *binding = Some(Binding {
        slot,
        original,
        inputs,
    });
    Ok(())
}

/// # Safety
/// During startup rollback only. Leave later third-party replacements alone.
pub unsafe fn uninstall() {
    if let Some(b) = BINDING.lock().ok().and_then(|mut b| b.take()) {
        unsafe { memory::replace_pointer(b.slot, dispatch as TogglePause as usize, b.original) };
    }
}

#[test]
fn a_loaded_pause_lock_releases_only_the_manual_restriction() {
    let active = ["hse_speed", "hse_no_pause", "hse_pause_hold", "hse_pause"]
        .map(|name| flags::Flag { name: name.into(), token: 1, value: 1 });
    let names = locks(&active).map(|f| f.name.as_ref()).collect::<Vec<_>>();
    assert_eq!(names, ["hse_no_pause"]);
}
