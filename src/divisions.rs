//! `hse_on_division_destroyed`: a division was destroyed in battle. ROOT = its country.
//! `hse_on_division_deployed`: a trained division was put on the map. ROOT = the country.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed};
use std::cell::Cell;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// destroyed(side of a battle, division)
    pub destroyed: Code,
    pub destroyed_length: usize,
    /// deploy(deployment): makes the new division and gives it to a country.
    pub deploy: Code,
    pub deploy_length: usize,
    /// add_unit(country, unit, ...)
    pub add_unit: Code,
    pub add_unit_length: usize,
    /// The end of the replaced bytes, which the first 16 do not reach.
    pub add_unit_end: Code,
    pub unit_owner: usize,
    pub country_tag: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        destroyed: code(0x14c9c40, 0xa836_02fa_d599_2410),
        destroyed_length: 14,
        deploy: code(0xd50ab0, 0xb904_072d_796e_0b42),
        deploy_length: 16,
        add_unit: code(0x71fb50, 0x0cd9_d8bd_c341_41a2),
        add_unit_length: 19,
        add_unit_end: code(0x71fb53, 0xe316_9689_b17d_144a),
        unit_owner: 0x1d8,
        country_tag: 8,
    },
)];

static PLACED: Placed = Placed::new();
static DESTROYED: AtomicUsize = AtomicUsize::new(0);
static DEPLOY: AtomicUsize = AtomicUsize::new(0);
static ADD_UNIT: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);

thread_local! {
    static DEPLOYING: Cell<u32> = const { Cell::new(0) };
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    let ours = [&places.destroyed, &places.deploy, &places.add_unit, &places.add_unit_end];
    moments::check(base, ours)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    check(base, build)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [
        Hook {
            name: "destroy division",
            place: places.destroyed,
            length: places.destroyed_length,
            detour: destroyed as Four as usize,
            original: &DESTROYED,
        },
        Hook {
            name: "deploy division",
            place: places.deploy,
            length: places.deploy_length,
            detour: deploy as Four as usize,
            original: &DEPLOY,
        },
        Hook {
            name: "add unit",
            place: places.add_unit,
            length: places.add_unit_length,
            detour: add_unit as Four as usize,
            original: &ADD_UNIT,
        },
    ];
    unsafe { PLACED.install(base, &hooks) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

fn places() -> Option<&'static Places> {
    *STATE.lock().ok()?
}

unsafe extern "system" fn destroyed(side: usize, unit: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(DESTROYED.load(Ordering::SeqCst)) };
    let tag = places().and_then(|places| read::<i32>(unit + places.unit_owner));
    let result = unsafe { original(side, unit, c, d) };
    if let Some(tag) = tag {
        events::note("hse_on_division_destroyed", &[Who::Country(tag)]);
    }
    result
}

unsafe extern "system" fn deploy(a: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(DEPLOY.load(Ordering::SeqCst)) };
    DEPLOYING.set(DEPLOYING.get() + 1);
    let result = unsafe { original(a, b, c, d) };
    DEPLOYING.set(DEPLOYING.get() - 1);
    result
}

unsafe extern "system" fn add_unit(country: usize, unit: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ADD_UNIT.load(Ordering::SeqCst)) };
    let result = unsafe { original(country, unit, c, d) };
    if DEPLOYING.get() > 0
        && let Some(places) = places()
        && let Some(tag) = read::<i32>(country + places.country_tag)
    {
        // The player deploys between the hours. A load never deploys: it reads finished divisions.
        events::note_later("hse_on_division_deployed", &[Who::Country(tag)]);
    }
    result
}
