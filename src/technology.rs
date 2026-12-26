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
    pub set_level_end: Code,
    pub set_level_length: usize,
    pub status_owner: usize,
    pub owner_country: usize,
    pub country_tag: usize,
    /// The number of the technology's name, in the country's own entry for it.
    pub status_token: usize,
    pub status_level: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        set_level: code(0x16a6580, 0x36f5_cc15_eb84_450c),
        set_level_length: 17,
        set_level_end: code(0x16a6581, 0xa524_a284_cb67_6eee),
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
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.set_level, &places.set_level_end])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    check(base, build)?;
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
