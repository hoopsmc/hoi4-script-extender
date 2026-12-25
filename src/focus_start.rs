//! `hse_on_focus_started` and `hse_on_focus_started_<focus>`: ROOT = the country that chose a focus.
//! It hooks the order to choose a focus, through its entry in the order's function table.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::{self, read};
use crate::moments::{self, name_at};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

pub struct Places {
    /// execute(order) of "set national focus".
    pub execute: Code,
    /// Where the order's function table holds it.
    pub slot: usize,
    pub order_country: usize,
    pub order_focus: usize,
    pub focus_id: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        execute: code(0x11f4900, 0xf956_8858_8fa4_04ca),
        slot: 0x2b3b578,
        order_country: 0x28,
        order_focus: 0x30,
        focus_id: 0x18,
    },
)];

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The image base and the places, while the table is changed.
static STATE: Mutex<Option<(usize, &'static Places)>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.execute])?;
    if read::<usize>(base + places.slot) != Some(base + places.execute.rva) {
        return Err("another program already took the order to choose a focus".into());
    }
    Ok(())
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    check(base, build)?;
    let places = moments::places(BUILDS, build.sha256)?;
    ORIGINAL.store(base + places.execute.rva, Ordering::SeqCst);
    let mut state = STATE.lock().map_err(|_| "internal lock")?;
    let slot = base + places.slot;
    let original = base + places.execute.rva;
    if !unsafe { memory::replace_pointer(slot, original, execute as Four as usize) } {
        return Err("the order to choose a focus could not be hooked".into());
    }
    *state = Some((base, places));
    drop(state);
    crate::log::line("hook: choose focus");
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock()
        && let Some((base, places)) = state.take()
    {
        let slot = base + places.slot;
        let original = base + places.execute.rva;
        unsafe { memory::replace_pointer(slot, execute as Four as usize, original) };
    }
}

unsafe extern "system" fn execute(order: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let state = STATE.lock().ok().and_then(|state| *state);
    let seen = state.and_then(|(_, places)| {
        let tag = read::<i32>(order + places.order_country)?;
        let focus = read::<usize>(order + places.order_focus).filter(|&to| to != 0)?;
        Some((tag, name_at(focus + places.focus_id)?))
    });
    let result = unsafe { original(order, b, c, d) };
    if let Some((tag, name)) = seen {
        // An order is never given while a save loads, and the player's comes between the hours.
        let who = [Who::Country(tag)];
        events::note_later("hse_on_focus_started", &who);
        events::note_later(format!("hse_on_focus_started_{name}"), &who);
    }
    result
}
