//! Land battles. `hse_on_battle_started`, `_won` and `_lost`, each once for every country of a side:
//! ROOT = the country, FROM = the first country of the other side, FROM.FROM = the state.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed, pointers};
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// add_combat(province, combat)
    pub add_combat: Code,
    pub add_combat_end: Code,
    pub add_combat_length: usize,
    /// battle_end(combat, losing side, winning side)
    pub battle_end: Code,
    pub battle_end_length: usize,
    /// Function tables of the two kinds of land battle.
    pub land_tables: [usize; 2],
    pub combat_sides: usize,
    pub combat_province: usize,
    pub province_combats: usize,
    pub province_combat_count: usize,
    pub side_units: usize,
    pub side_unit_count: usize,
    pub unit_owner: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        add_combat: code(0x124ef10, 0xe281_ae1a_4543_4dc9),
        add_combat_length: 18,
        add_combat_end: code(0x124ef12, 0x3e27_47a6_d7d1_764e),
        battle_end: code(0x23c980, 0x7dbf_ed54_3aba_e338),
        battle_end_length: 16,
        land_tables: [0x2b26a70, 0x2b221d0],
        combat_sides: 0x28,
        combat_province: 0x38,
        province_combats: 0x170,
        province_combat_count: 0x17c,
        side_units: 0x20,
        side_unit_count: 0x2c,
        unit_owner: 0x19c,
    },
)];

/// Both sides of a battle: their address and their countries.
type Sides = [(usize, Vec<i32>); 2];

static PLACED: Placed = Placed::new();
static ADD: AtomicUsize = AtomicUsize::new(0);
static END: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<(usize, &'static Places, Build)>> = Mutex::new(None);
/// The countries of each battle when it began: at its end a side may have no divisions left.
static BEGUN: Mutex<Option<HashMap<usize, Sides>>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.add_combat, &places.add_combat_end, &places.battle_end])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    check(base, build)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some((base, places, *build));
    let hooks = [
        Hook {
            name: "add combat",
            place: places.add_combat,
            length: places.add_combat_length,
            detour: add_combat as Four as usize,
            original: &ADD,
        },
        Hook {
            name: "end battle",
            place: places.battle_end,
            length: places.battle_end_length,
            detour: battle_end as Four as usize,
            original: &END,
        },
    ];
    unsafe { PLACED.install(base, &hooks) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

fn state() -> Option<(usize, &'static Places, Build)> {
    *STATE.lock().ok()?
}

fn is_land(base: usize, places: &Places, combat: usize) -> bool {
    let table = read::<usize>(combat).unwrap_or(0);
    places.land_tables.iter().any(|&rva| table == base + rva)
}

/// The countries of a side's divisions, each once.
fn countries(places: &Places, side: usize) -> Vec<i32> {
    let mut tags = Vec::new();
    for unit in pointers(side + places.side_units, side + places.side_unit_count) {
        if let Some(tag) = read::<i32>(unit + places.unit_owner)
            && (1..100_000).contains(&tag)
            && !tags.contains(&tag)
            && tags.len() < 32
        {
            tags.push(tag);
        }
    }
    tags
}

fn state_of(places: &Places, build: &Build, combat: usize) -> i32 {
    read::<usize>(combat + places.combat_province)
        .filter(|&province| province != 0)
        .and_then(|province| read::<usize>(province + build.province_state))
        .filter(|&state| state != 0)
        .and_then(|state| read::<i32>(state + build.state_id))
        .unwrap_or(0)
}

fn note(name: &str, side: &[i32], other: &[i32], state: i32) {
    let enemy = other.first().copied().unwrap_or(0);
    for &tag in side {
        events::note(name, &[Who::Country(tag), Who::Country(enemy), Who::State(state)]);
    }
}

unsafe extern "system" fn add_combat(province: usize, combat: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ADD.load(Ordering::SeqCst)) };
    let state = state();
    let new = state.is_some_and(|(base, places, _)| {
        is_land(base, places, combat)
            && !pointers(
                province + places.province_combats,
                province + places.province_combat_count,
            )
            .contains(&combat)
    });
    let result = unsafe { original(province, combat, c, d) };
    if new && let Some((_, places, build)) = state {
        let sides = [0, 8].map(|at| read::<usize>(combat + places.combat_sides + at).unwrap_or(0));
        let [a, b] = sides.map(|side| countries(places, side));
        let place = state_of(places, &build, combat);
        note("hse_on_battle_started", &a, &b, place);
        note("hse_on_battle_started", &b, &a, place);
        // Also outside the hours, such as while a save loads: the end needs it.
        if let Ok(mut begun) = BEGUN.lock() {
            let begun = begun.get_or_insert_default();
            if begun.len() > 20_000 {
                begun.clear();
            }
            begun.insert(combat, [(sides[0], a), (sides[1], b)]);
        }
    }
    result
}

unsafe extern "system" fn battle_end(
    combat: usize,
    loser: usize,
    winner: usize,
    d: usize,
) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(END.load(Ordering::SeqCst)) };
    let mut seen = None;
    if let Some((base, places, build)) = state()
        && is_land(base, places, combat)
    {
        let begun = BEGUN.lock().ok().and_then(|mut begun| begun.as_mut()?.remove(&combat));
        let [won, lost] = [winner, loser].map(|side| {
            let now = countries(places, side);
            let then = begun.iter().flatten().find(|(at, _)| *at == side);
            match then {
                Some((_, tags)) if now.is_empty() => tags.clone(),
                _ => now,
            }
        });
        seen = Some((won, lost, state_of(places, &build, combat)));
    }
    // Read first, call the game after it: that call empties both sides.
    let result = unsafe { original(combat, loser, winner, d) };
    if let Some((won, lost, place)) = seen {
        note("hse_on_battle_won", &won, &lost, place);
        note("hse_on_battle_lost", &lost, &won, place);
    }
    result
}
