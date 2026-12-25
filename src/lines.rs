//! Production lines that can stop.
//!
//! With the global flag `hse_lines_can_stop` a player can take the last factory away from a line, too.
//! The line stays in the list and produces nothing. The
//! game keeps lines without factories by itself, so only the button's lowest value changes.

use crate::build_table::{Build, Code, code};
use crate::flags;
use crate::hour::{self, stands};
use crate::memory::{self, read};
use std::sync::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub sha256: &'static str,
    /// The end of the button's step: the instruction that sets the lowest number of factories.
    pub clamp: Code,
    /// Where in these bytes that number stands.
    pub number: usize,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    clamp: code(0x1c020df, 0x7382_2aa9_4248_82de),
    number: 1,
}];

struct State {
    base: usize,
    places: Places,
    lowest: u32,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn places(build: &Build) -> Option<&'static Places> {
    PLACES.iter().find(|places| places.sha256 == build.sha256)
}

pub fn check_at(base: usize, places: &Places) -> Result<(), String> {
    if places.number <= 12 && stands(base, &places.clamp)
        && read::<u32>(base + places.clamp.rva + places.number) == Some(1)
    {
        Ok(())
    } else {
        Err("another program already changed the game's factory button".into())
    }
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    check_at(base, places(build).ok_or("this game version is not known")?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = places(build).ok_or("this game version is not known")?;
    unsafe { install_at(base, places) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    check_at(base, places)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(State { base, places: *places, lowest: 1 });
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock()
        && let Some(mut state) = state.take()
    {
        unsafe { set(&mut state, 1) };
    }
}

unsafe fn set(state: &mut State, lowest: u32) {
    if state.lowest == lowest {
        return;
    }
    let start = state.base + state.places.clamp.rva;
    let offset = state.places.number;
    let at = start + offset;
    // Verify the instruction again, accounting for our own immediate.
    let Some(mut bytes) = read::<[u8; 16]>(start) else { return };
    if bytes[offset..offset + 4] != state.lowest.to_le_bytes() {
        return;
    }
    bytes[offset..offset + 4].copy_from_slice(&1u32.to_le_bytes());
    if Code::of(state.places.clamp.rva, bytes).print == state.places.clamp.print
        && unsafe { memory::write(at, &lowest.to_le_bytes(), true) }
    {
        state.lowest = lowest;
    }
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let found = if single_player { flags::global(base, build) } else { Vec::new() };
    let stop = found.iter().any(|flag| &*flag.name == "hse_lines_can_stop");
    if let Ok(mut state) = STATE.lock()
        && let Some(state) = state.as_mut()
    {
        unsafe { set(state, u32::from(!stop)) };
    }
}
