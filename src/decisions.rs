//! `hse_on_decision_taken` and `hse_on_decision_taken_<decision>`: ROOT = the country.
//! For the player, the AI and the effect that activates a decision.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed, name_at};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// take(a country's decisions, decision)
    pub take: Code,
    pub take_length: usize,
    pub decisions_country: usize,
    pub country_tag: usize,
    pub decision_name: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        take: code(0x782d10, 0x0033_b2c4_daaa_15b2),
        take_length: 15,
        decisions_country: 8,
        country_tag: 8,
        decision_name: 0x120,
    },
)];

static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    moments::check(base, [&moments::places(BUILDS, build.sha256)?.take])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [Hook {
        name: "take decision",
        place: places.take,
        length: places.take_length,
        detour: take as Four as usize,
        original: &ORIGINAL,
    }];
    unsafe { PLACED.install(base, &hooks) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

unsafe extern "system" fn take(decisions: usize, decision: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let places = STATE.lock().ok().and_then(|places| *places);
    let seen = places.and_then(|places| {
        let country = read::<usize>(decisions + places.decisions_country).filter(|&to| to != 0)?;
        let tag = read::<i32>(country + places.country_tag)?;
        Some((tag, name_at(decision + places.decision_name)?))
    });
    let result = unsafe { original(decisions, decision, c, d) };
    if let Some((tag, name)) = seen {
        // Its two callers are the order to take a decision and a script effect, never a load, and
        // the player's order comes between the hours.
        let who = [Who::Country(tag)];
        events::note_later("hse_on_decision_taken", &who);
        events::note_later(format!("hse_on_decision_taken_{name}"), &who);
    }
    result
}
