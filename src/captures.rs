//! `hse_on_province_captured`: a province changed its controller.
//! ROOT = the new controller, FROM = the old one, FROM.FROM = the state.
//!
//! Not for impassable states, closed ones included. The game itself hands their provinces out anew
//! each night, and troops that still stand there take them back an hour later.

use crate::build_table::Build;
use crate::events::{self, Who};
use crate::hour::{self, stands};
use crate::memory::{self, read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const NAME: &str = "hse_on_province_captured";

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

static HOOK: Mutex<Option<usize>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static CONTROLLER_FIELD: AtomicUsize = AtomicUsize::new(0);
static STATE_FIELD: AtomicUsize = AtomicUsize::new(0);
static STATE_ID_FIELD: AtomicUsize = AtomicUsize::new(0);
static STATE_DEFINITION: AtomicUsize = AtomicUsize::new(0);
static IMPASSABLE: AtomicUsize = AtomicUsize::new(0);

/// Checks only the place this module changes. Other tools, such as the HOI4 Engine Accelerator, may
/// have hooked other functions already, and calls run through their hooks as usual.
pub fn check(base: usize, build: &Build) -> Result<(), String> {
    if stands(base, &build.set_controller) {
        Ok(())
    } else {
        Err("another program already changed the game's province function".into())
    }
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    check(base, build)?;
    let function = base + build.set_controller.rva;
    let rest = memory::trampoline(function, build.set_controller_prologue)
        .ok_or("no memory for the hook")?;
    ORIGINAL.store(rest, Ordering::SeqCst);
    CONTROLLER_FIELD.store(build.province_controller, Ordering::SeqCst);
    STATE_FIELD.store(build.province_state, Ordering::SeqCst);
    STATE_ID_FIELD.store(build.state_id, Ordering::SeqCst);
    STATE_DEFINITION.store(build.map.state_definition, Ordering::SeqCst);
    IMPASSABLE.store(build.map.definition_impassable, Ordering::SeqCst);
    *HOOK.lock().map_err(|_| "internal lock")? = Some(function);
    if !unsafe {
        memory::redirect(function, build.set_controller_prologue, detour as Four as usize)
    } {
        return Err("the province change could not be hooked".into());
    }
    crate::log::line("hook: province controller");
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut hook) = HOOK.lock()
        && let Some(function) = hook.take()
    {
        unsafe { memory::restore(function) };
    }
}

unsafe extern "system" fn detour(province: usize, tag: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    if !hour::running() {
        return unsafe { original(province, tag, c, d) };
    }
    let field = province + CONTROLLER_FIELD.load(Ordering::SeqCst);
    let old = read::<i32>(field).unwrap_or(0);
    let result = unsafe { original(province, tag, c, d) };
    let new = read::<i32>(field).unwrap_or(0);
    if old > 0 && new > 0 && old != new {
        let state = read::<usize>(province + STATE_FIELD.load(Ordering::SeqCst))
            .filter(|&state| state != 0);
        let closed = state
            .and_then(|state| read::<usize>(state + STATE_DEFINITION.load(Ordering::SeqCst)))
            .filter(|&definition| definition != 0)
            .and_then(|definition| read::<u8>(definition + IMPASSABLE.load(Ordering::SeqCst)));
        if closed.is_some_and(|mark| mark != 0) {
            return result;
        }
        let state = state
            .and_then(|state| read::<i32>(state + STATE_ID_FIELD.load(Ordering::SeqCst)))
            .unwrap_or(0);
        events::note(NAME, &[Who::Country(new), Who::Country(old), Who::State(state)]);
    }
    result
}
