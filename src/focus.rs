//! `hse_on_focus_finished` and `hse_on_focus_finished_<focus>`: ROOT = the country.
//! It comes after the focus's own reward. Focuses completed by script between the hours, such as by
//! an option picked in a pause, are not reported.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed, name_at};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// complete(progress, focus, &tag, info)
    pub complete: Code,
    pub complete_length: usize,
    pub progress_country: usize,
    pub country_tag: usize,
    pub focus_id: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        complete: code(0x13a6d80, 0xc3ac_fddf_6122_00c0),
        complete_length: 15,
        progress_country: 8,
        country_tag: 8,
        focus_id: 0x18,
    },
)];

static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    moments::check(base, [&moments::places(BUILDS, build.sha256)?.complete])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [Hook {
        name: "complete focus",
        place: places.complete,
        length: places.complete_length,
        detour: complete as Four as usize,
        original: &ORIGINAL,
    }];
    unsafe { PLACED.install(base, &hooks) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

unsafe extern "system" fn complete(
    progress: usize,
    focus: usize,
    tag: usize,
    info: usize,
) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let places = STATE.lock().ok().and_then(|places| *places);
    let seen = places.and_then(|places| {
        let country = read::<usize>(progress + places.progress_country).filter(|&to| to != 0)?;
        let tag = read::<i32>(country + places.country_tag)?;
        Some((tag, name_at(focus + places.focus_id)?))
    });
    let result = unsafe { original(progress, focus, tag, info) };
    if let Some((tag, name)) = seen {
        let who = [Who::Country(tag)];
        events::note("hse_on_focus_finished", &who);
        events::note(format!("hse_on_focus_finished_{name}"), &who);
    }
    result
}
