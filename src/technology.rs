//! `hse_on_technology_finished` and `hse_on_technology_finished_<technology>`: ROOT = the country.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::hour;
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// set_level(status, level) of one technology of one country.
    pub set_level: Code,
    pub set_level_length: usize,
    pub status_owner: usize,
    pub owner_country: usize,
    pub country_tag: usize,
    /// The number of the technology's name, in the country's own entry for it.
    pub status_token: usize,
    pub status_level: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        set_level: code(0xf66980, 0xcd98_9c9e_3f74_a6c8),
        set_level_length: 16,
        status_owner: 0x158,
        owner_country: 0x130,
        country_tag: 8,
        status_token: 8,
        status_level: 0x174,
    },
)];

static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);
/// Country and technology number. The name is asked from the game after the hour.
static SEEN: Mutex<Vec<(i32, i32)>> = Mutex::new(Vec::new());

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    moments::check(base, [&moments::places(BUILDS, build.sha256)?.set_level])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [Hook {
        name: "technology level",
        place: places.set_level,
        length: places.set_level_length,
        detour: set_level as Four as usize,
        original: &ORIGINAL,
    }];
    unsafe { PLACED.install(base, &hooks)? };
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

unsafe extern "system" fn set_level(status: usize, level: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let places = STATE.lock().ok().and_then(|places| *places);
    let before = places.and_then(|places| read::<i32>(status + places.status_level));
    let result = unsafe { original(status, level, c, d) };
    // Only inside an hour: history and loading set technologies too.
    if let (Some(places), Some(before)) = (places, before)
        && level as i32 > 0
        && level as i32 > before
        && hour::running()
    {
        let pointer = |at: usize| read::<usize>(at).filter(|&to| to != 0);
        let tag = pointer(status + places.status_owner)
            .and_then(|owner| pointer(owner + places.owner_country))
            .and_then(|country| read::<i32>(country + places.country_tag));
        let token = read::<i32>(status + places.status_token);
        if let (Some(tag), Some(token)) = (tag, token)
            && token > 0
            && let Ok(mut seen) = SEEN.lock()
            && seen.len() < 20_000
        {
            seen.push((tag, token));
        }
    }
    result
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let seen = SEEN.lock().map(|mut seen| std::mem::take(&mut *seen)).unwrap_or_default();
    if !single_player {
        return;
    }
    for (tag, token) in seen {
        let who = [Who::Country(tag)];
        events::note_later("hse_on_technology_finished", &who);
        if let Some(name) = unsafe { moments::token_name(base, build, token) } {
            events::note_later(format!("hse_on_technology_finished_{name}"), &who);
        }
    }
}
