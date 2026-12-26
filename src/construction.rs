//! `hse_on_building_finished` and `hse_on_building_finished_<building>`, one for each finished level:
//! ROOT = the country that built it, FROM = the state.
//! `hse_on_building_destroyed` and `hse_on_building_destroyed_<building>`: damage left no working
//! level. ROOT = the country that holds the place, FROM = the state.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::hour;
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed};
use crate::world;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    /// level_done(construction, building)
    pub level_done: Code,
    pub level_done_length: usize,
    pub construction_country: usize,
    pub country_tag: usize,
    pub building_type: usize,
    pub type_token: usize,
    /// Where the building stands: a state number, or a province number when the bit is set.
    pub building_location: usize,
    pub location_is_province: usize,
    pub location_number: usize,
    /// damage(building, &done, amount, ..), six arguments.
    pub damage: Code,
    pub damage_length: usize,
    /// Whole working levels, and the health of the one that is being damaged.
    pub whole_levels: usize,
    pub level_health: usize,
    /// Who holds the place: the location's own country if set, else the province's or state's.
    pub location_country: usize,
    pub state_country: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        level_done: code(0x1443530, 0xa3dc_f9e6_4596_a89e),
        level_done_length: 13,
        construction_country: 0x2a8,
        country_tag: 8,
        building_type: 0x1e0,
        type_token: 8,
        building_location: 0x1d8,
        location_is_province: 0x68,
        location_number: 0x6c,
        // The script effect and the outer damage loop both call this per-level function.
        damage: code(0xdd74d0, 0x1dc2_5182_3045_f9db),
        damage_length: 14,
        whole_levels: 0x42,
        level_health: 0x48,
        location_country: 0x70,
        state_country: 0xcc,
    },
)];

type Six = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize;

#[derive(Clone, Copy)]
struct Seen {
    destroyed: bool,
    /// The builder, or the location's own country. 0: ask the province or state after the hour.
    tag: i32,
    token: i32,
    province: bool,
    number: i32,
}

static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static DAMAGE: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<&'static Places>> = Mutex::new(None);
static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&places.level_done, &places.damage])
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(places);
    let hooks = [
        Hook {
            name: "complete construction",
            place: places.level_done,
            length: places.level_done_length,
            detour: level_done as Four as usize,
            original: &ORIGINAL,
        },
        Hook {
            name: "damage building",
            place: places.damage,
            length: places.damage_length,
            detour: damage as Six as usize,
            original: &DAMAGE,
        },
    ];
    unsafe { PLACED.install(base, &hooks)? };
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
}

fn places() -> Option<&'static Places> {
    *STATE.lock().ok()?
}

fn seen(places: &Places, building: usize) -> Option<Seen> {
    let pointer = |at: usize| read::<usize>(at).filter(|&to| to != 0);
    let kind = pointer(building + places.building_type)?;
    let location = pointer(building + places.building_location)?;
    Some(Seen {
        destroyed: false,
        tag: read::<i32>(location + places.location_country).unwrap_or(0).max(0),
        token: read(kind + places.type_token)?,
        province: read::<u8>(location + places.location_is_province)? & 1 != 0,
        number: read(location + places.location_number)?,
    })
}

fn keep(one: Seen) {
    if let Ok(mut seen) = SEEN.lock()
        && seen.len() < 20_000
    {
        seen.push(one);
    }
}

unsafe extern "system" fn level_done(
    construction: usize,
    building: usize,
    c: usize,
    d: usize,
) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    let result = unsafe { original(construction, building, c, d) };
    if hour::running()
        && let Some(places) = places()
        && let Some(mut done) = seen(places, building)
        && let Some(country) = read::<usize>(construction + places.construction_country)
        && let Some(tag) = read::<i32>(country + places.country_tag)
    {
        done.tag = tag;
        keep(done);
    }
    result
}

/// No whole level left, and no health in the last one. The game's own loop ends on the same.
fn gone(places: &Places, building: usize) -> Option<bool> {
    let whole = read::<i16>(building + places.whole_levels)?;
    let health = read::<i64>(building + places.level_health)?;
    Some(whole <= 0 && health <= 0)
}

unsafe extern "system" fn damage(
    building: usize,
    done: usize,
    amount: usize,
    d: usize,
    e: usize,
    f: usize,
) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Six>(DAMAGE.load(Ordering::SeqCst)) };
    let places = places().filter(|_| hour::running());
    let before = places.and_then(|places| gone(places, building));
    let result = unsafe { original(building, done, amount, d, e, f) };
    if let Some(places) = places
        && before == Some(false)
        && gone(places, building) == Some(true)
        && let Some(mut one) = seen(places, building)
    {
        one.destroyed = true;
        keep(one);
    }
    result
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let seen = SEEN.lock().map(|mut seen| std::mem::take(&mut *seen)).unwrap_or_default();
    if !single_player || seen.is_empty() {
        return;
    }
    let Some(places) = places() else { return };
    let mut states = None;
    for one in seen {
        let (state, tag) = if one.province {
            let Some((owner, at)) = world::province_location(base, build, one.number) else { continue };
            let tag = if one.tag > 0 { one.tag } else { read(at + build.province_controller).unwrap_or(0) };
            (read::<i32>(owner + build.state_id).unwrap_or(0), tag)
        } else if one.tag > 0 {
            (one.number, one.tag)
        } else {
            // Only reuse these pointers within this hour, never across loads.
            let at = states.get_or_insert_with(|| world::states(base, build)).iter()
                .find(|&&(_, at)| read::<i32>(at + build.state_id) == Some(one.number));
            let Some(&(_, at)) = at else { continue };
            (one.number, read::<i32>(at + places.state_country).unwrap_or(0))
        };
        if tag <= 0 || state <= 0 {
            continue;
        }
        let name =
            if one.destroyed { "hse_on_building_destroyed" } else { "hse_on_building_finished" };
        let who = [Who::Country(tag), Who::State(state)];
        events::note_later(name, &who);
        if let Some(kind) = unsafe { moments::token_name(base, build, one.token) } {
            events::note_later(format!("{name}_{kind}"), &who);
        }
    }
}
