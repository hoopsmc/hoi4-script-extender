//! Timed speed flags also cover the three speed commands between game hours.
//! Ordinary unbounded hse_speed keeps its old hourly behaviour.
use super::{STATE, agreed, speed};
use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::{flags, hour};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

type Execute = unsafe extern "system" fn(usize);
type Commands = [(usize, Code); 3];

// The execute slot of decrease, increase and absolute speed, in that order.
fn commands(build: &Build) -> Option<Commands> {
    match build.sha256 {
        "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1" => Some([
            (0x2cd1b68, code(0xb72460, 0x3ab4_eb99_4636_d8b6)),
            (0x2cd1c30, code(0xb71fb0, 0xc10b_f7c0_39dc_d364)),
            (0x2cd1aa0, code(0xb728f0, 0x000c_afb0_0115_0378)),
        ]),
        _ => None,
    }
}

static SLOTS: Mutex<Option<[usize; 3]>> = Mutex::new(None);
static ORIGINAL: [AtomicUsize; 3] = [const { AtomicUsize::new(0) }; 3];
const FILTER: [Execute; 3] = [command::<0>, command::<1>, command::<2>];

fn enforce() -> Option<()> {
    // Re-read the current campaign on every command, including the first click
    // after a load or an event's early cleanup. No remembered player or deadline.
    if !hour::is_single_player() {
        return None;
    }
    let (base, build, places) = STATE
        .lock()
        .ok()?
        .as_ref()
        .map(|s| (s.base, s.build, s.places))?;
    let found = flags::timed(base, &build);
    let speed = agreed(
        found
            .iter()
            .filter(|f| &*f.name == "hse_speed")
            .map(|f| f.value),
    )?;
    if !(1..=5).contains(&speed) {
        return None;
    }
    let game = read::<usize>(base + build.game_state).filter(|&p| p != 0)?;
    let target = i32::from(speed) - 1;
    unsafe { speed::apply(base, &build, &places, game, target) }.then_some(())
}

unsafe extern "system" fn command<const I: usize>(this: usize) {
    if enforce().is_none() {
        let original = unsafe { std::mem::transmute::<usize, Execute>(ORIGINAL[I].load(SeqCst)) };
        unsafe { original(this) };
    }
}

/// # Safety
/// Called at startup, after the time module and before the game starts.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = commands(build).ok_or("unknown speed commands")?;
    unsafe { install_at(base, build, places) }
}

/// # Safety
/// As for install. The commands must belong to this image or the offline stand-in.
pub unsafe fn install_at(base: usize, build: &Build, places: Commands) -> Result<(), String> {
    let mut slot = SLOTS.lock().map_err(|_| "internal speed lock")?;
    if slot.is_some()
        || !STATE.lock().is_ok_and(|s| {
            s.as_ref()
                .is_some_and(|s| s.base == base && s.build.sha256 == build.sha256)
        })
    {
        return Err("speed commands need the active time module".into());
    }
    let slots = places.map(|(rva, _)| base + rva);
    for (i, (_, code)) in places.iter().enumerate() {
        if read::<usize>(slots[i]) != Some(base + code.rva) || !hour::stands(base, code) {
            return Err("unexpected speed command".into());
        }
    }
    for (i, (_, code)) in places.iter().enumerate() {
        let old = base + code.rva;
        ORIGINAL[i].store(old, SeqCst);
        if !unsafe { memory::replace_pointer(slots[i], old, FILTER[i] as usize) } {
            unsafe { restore(&slots[..i]) };
            return Err("could not attach all three speed commands".into());
        }
    }
    *slot = Some(slots);
    Ok(())
}

unsafe fn restore(slots: &[usize]) {
    for (i, &slot) in slots.iter().enumerate() {
        unsafe { memory::replace_pointer(slot, FILTER[i] as usize, ORIGINAL[i].load(SeqCst)) };
    }
}

/// # Safety
/// During startup rollback only. Preserve any subsequent third-party changes.
pub unsafe fn uninstall() {
    if let Some(slots) = SLOTS.lock().ok().and_then(|mut slot| slot.take()) {
        unsafe { restore(&slots) };
    }
}
