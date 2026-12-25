//! `hse_on_ship_sunk`: ROOT = the ship's country, FROM = the country that sank it.
//! `hse_on_naval_battle_won` and `_lost`, for each country of a side: FROM = the other side's first.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed, pointers};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type Six = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize;

pub struct Places {
    /// ship_sunk(ship, _, _, &sinker tag, _, _)
    pub ship_sunk: Code,
    pub ship_sunk_length: usize,
    /// side_result(side, won): the winners first, then the losers.
    pub side_result: Code,
    pub side_result_length: usize,
    pub ship_owner: usize,
    /// Used instead of the owner when it is set.
    pub ship_other_owner: usize,
    pub side_leaders: usize,
    pub side_leader_count: usize,
    pub leader_country: usize,
    pub side_units: usize,
    pub side_unit_count: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        ship_sunk: code(0xde5cf0, 0xdc9e_ccb9_22ea_7a7b),
        ship_sunk_length: 15,
        side_result: code(0x1706c40, 0x60d3_efd8_0297_1575),
        side_result_length: 15,
        ship_owner: 0x1d8,
        ship_other_owner: 0x1dc,
        side_leaders: 0x118,
        side_leader_count: 0x124,
        leader_country: 0x120,
        side_units: 0x20,
        side_unit_count: 0x2c,
    },
)];

static PLACED: Placed = Placed::new();
static SUNK: AtomicUsize = AtomicUsize::new(0);
static RESULT: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);
/// The winners, until the losers of the same battle come.
static WINNERS: Mutex<Vec<i32>> = Mutex::new(Vec::new());

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.ship_sunk, &places.side_result])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [
        Hook {
            name: "sink ship",
            place: places.ship_sunk,
            length: places.ship_sunk_length,
            detour: ship_sunk as Six as usize,
            original: &SUNK,
        },
        Hook {
            name: "naval result",
            place: places.side_result,
            length: places.side_result_length,
            detour: side_result as Four as usize,
            original: &RESULT,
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

unsafe extern "system" fn ship_sunk(
    ship: usize,
    b: usize,
    c: usize,
    sinker: usize,
    e: usize,
    f: usize,
) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Six>(SUNK.load(Ordering::SeqCst)) };
    // Read first, because the game removes the ship in its own call.
    let seen = places().and_then(|places| {
        let other = read::<i32>(ship + places.ship_other_owner).filter(|&tag| tag > 0);
        let owner = other.or_else(|| read::<i32>(ship + places.ship_owner))?;
        Some((owner, read::<i32>(sinker).unwrap_or(0)))
    });
    let result = unsafe { original(ship, b, c, sinker, e, f) };
    if let Some((owner, sinker)) = seen {
        events::note("hse_on_ship_sunk", &[Who::Country(owner), Who::Country(sinker)]);
    }
    result
}

/// The countries of a side's admirals, or of its ships when it has no admiral.
fn countries(places: &Places, side: usize) -> Vec<i32> {
    let mut tags = Vec::new();
    let mut add = |tag: Option<i32>| {
        if let Some(tag) = tag
            && (1..100_000).contains(&tag)
            && !tags.contains(&tag)
            && tags.len() < 32
        {
            tags.push(tag);
        }
    };
    let leaders = pointers(side + places.side_leaders, side + places.side_leader_count);
    if leaders.is_empty() {
        for unit in pointers(side + places.side_units, side + places.side_unit_count) {
            add(read(unit + places.ship_owner));
        }
    }
    for leader in leaders {
        add(read(leader + places.leader_country));
    }
    tags
}

unsafe extern "system" fn side_result(side: usize, won: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(RESULT.load(Ordering::SeqCst)) };
    let tags = places().map(|places| countries(places, side)).unwrap_or_default();
    let result = unsafe { original(side, won, c, d) };
    let Ok(mut winners) = WINNERS.lock() else { return result };
    if won & 0xff != 0 {
        *winners = tags;
        return result;
    }
    let winners = std::mem::take(&mut *winners);
    for (name, side, other) in [
        ("hse_on_naval_battle_won", &winners, &tags),
        ("hse_on_naval_battle_lost", &tags, &winners),
    ] {
        let enemy = other.first().copied().unwrap_or(0);
        for &tag in side {
            events::note(name, &[Who::Country(tag), Who::Country(enemy)]);
        }
    }
    result
}
