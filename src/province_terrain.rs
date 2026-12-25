//! A province's global terrain flag overrides its state's flag. Both layers
//! use one original value in map so clearing either one cannot leave a stale layer.

use crate::build_table::{Build, Code, code};
use crate::hour::{self, stands};
use crate::map::{self, Choice};
use crate::memory::read;
use crate::world;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

const PREFIX: &str = "hse_terrain_";

#[derive(Clone, Copy)]
pub struct Places {
    pub sha256: &'static str,
    pub database: Code,
}

const PLACES: &[Places] = &[Places {
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    database: code(0x2475b0, 0x87b5_6590_d1b5_f9e4),
}];

static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

fn places(build: &Build) -> Result<&'static Places, String> {
    PLACES.iter().find(|places| places.sha256 == build.sha256).ok_or("unknown game build".into())
}

fn fits(base: usize, places: &Places) -> Result<(), String> {
    if stands(base, &places.database) {
        Ok(())
    } else {
        Err("the game's code at \"terrain database\" is not as expected".into())
    }
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    fits(base, places(build)?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if !stands(base, &build.map.terrain_database) {
        return Err("the terrain database does not match".into());
    }
    unsafe { install_at(base, places(build)?) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    fits(base, places)?;
    ACTIVE.store(true, Ordering::SeqCst);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
}

/// Group by state to avoid walking every province every hour.
pub(crate) fn wishes(base: usize, build: &Build, single: bool) -> HashMap<usize, HashMap<i32, Choice>> {
    let mut result = HashMap::<usize, HashMap<i32, Choice>>::new();
    if active() && single {
        for flag in crate::flags::global(base, build) {
            if let Some((id, name)) = flag.name.strip_prefix(PREFIX).and_then(|s| s.split_once('_'))
                && let Ok(id @ 1..) = id.parse::<i32>()
                && !name.is_empty()
                && let Some(province) = world::province(base, build, id)
                && let Some(state) = read::<usize>(province + build.province_state).filter(|&p| p != 0)
            {
                result.entry(state).or_default().entry(id).or_default().add(name);
            }
        }
    }
    result
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if active() && !map::active() {
        unsafe { map::reconcile(base, build, single_player) };
    }
}
