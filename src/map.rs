//! States that open, close and change their land while the game runs.
//!
//! A mod sets an ordinary state flag, and the flag is the whole interface:
//!
//! - `hse_closed`: no troops may enter, as in the game's own impassable states
//! - `hse_open`: troops may enter, also where the map says no
//! - `hse_terrain_<category>`: every province of the state becomes this terrain, for example
//!   `hse_terrain_marsh`
//! - `hse_terrain_marsh_forest`: only original forest becomes marsh, unless the
//!   map defines its own land category called `marsh_forest`
//!
//! The map follows the flags after each hour and when a save finishes loading.
//! The game saves flags itself. Clearing a flag restores the underlying state.

use crate::build_table::{Build, Map};
use crate::flags;
use crate::hour::{self, stands};
use crate::log;
use crate::memory::{self, read};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const TERRAIN_PREFIX: &str = "hse_terrain_";
const MARSH_FOREST: &str = "marsh_forest";

type Database = unsafe extern "system" fn() -> usize;
type Two = unsafe extern "system" fn(usize, usize) -> usize;

/// A single writer owns both terrain layers. Remember only live overrides, never an
/// intermediate terrain written by the other layer.
#[derive(Clone, Copy)]
struct Override<T> {
    place: usize,
    original: T,
    last: T,
}

impl<T: Copy + Eq> Override<T> {
    fn underneath(known: Option<&Self>, place: usize, now: T) -> T {
        known.filter(|old| old.place == place && old.last == now).map_or(now, |old| old.original)
    }
}

/// A pair of different names cancels the request at this scope, even if a third flag follows.
#[derive(Default)]
pub(crate) enum Choice {
    #[default]
    Empty,
    Named(String),
    Conflict,
}

impl Choice {
    pub(crate) fn add(&mut self, terrain: &str) {
        match self {
            Self::Empty => *self = Self::Named(terrain.to_owned()),
            Self::Named(name) if name != terrain => *self = Self::Conflict,
            _ => {}
        }
    }

    fn name(&self) -> Option<&str> {
        if let Self::Named(name) = self { Some(name) } else { None }
    }
}

#[derive(Default)]
struct Memory {
    passable: HashMap<usize, Override<u8>>,
    terrain: HashMap<usize, Override<usize>>,
    changed: HashSet<usize>,
    names: HashMap<String, Option<usize>>,
    timed: bool,
}

static MEMORY: Mutex<Option<Memory>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Read back the live value before hiding a stage. A failed access change
/// must not leave a traversable province invisible.
pub(crate) fn closed(build: &Build, state: usize) -> bool {
    access_mark(build, state) == Some(1)
}

pub(crate) fn access_mark(build: &Build, state: usize) -> Option<u8> {
    let m = &build.map;
    state.checked_add(m.state_definition)
        .and_then(read::<usize>)
        .filter(|&p| p != 0)
        .and_then(|p| p.checked_add(m.definition_impassable))
        .and_then(read::<u8>)
        .filter(|&value| value <= 1)
}

/// Ask the map drawer to redraw changed borders where a standalone entry exists.
/// An inlined refresh is only a layout fingerprint. On those builds the border
/// picture waits for the game's own redraw. Access and supply updates are independent.
pub(crate) unsafe fn refresh_provinces(base: usize, map: &Map, provinces: &[usize]) {
    if map.refresh_inlined {
        static SAID: AtomicBool = AtomicBool::new(false);
        if !SAID.swap(true, Ordering::Relaxed) {
            log::line("map: border lines wait for the game's own redraw");
        }
        return;
    }
    let Some(drawer) = base.checked_add(map.map_drawer).and_then(read::<usize>).filter(|&p| p != 0)
    else { return };
    let Some(address) = base.checked_add(map.refresh_province.rva)
        .filter(|&at| memory::in_image_code(base, at))
    else { return };
    let refresh = unsafe { std::mem::transmute::<usize, Two>(address) };
    for &province in provinces {
        unsafe { refresh(drawer, province) };
    }
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let map = &build.map;
    for (what, code) in [
        ("state is impassable", &map.state_impassable),
        ("terrain database", &map.terrain_database),
        ("refresh province", &map.refresh_province),
    ] {
        if !stands(base, code) {
            return Err(format!("the game's code at \"{what}\" is not as expected"));
        }
    }
    Ok(())
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    check(base, build)?;
    *MEMORY.lock().map_err(|_| "internal lock")? = Some(Memory::default());
    ACTIVE.store(true, Ordering::SeqCst);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
}

/// A list of the game: address of the first entry and the number of entries.
fn list(owner: usize, data: usize, count: usize, most: i32) -> Option<(usize, usize)> {
    let count = read::<i32>(owner + count).filter(|&count| (0..=most).contains(&count))?;
    let data = read::<usize>(owner + data).filter(|&data| data != 0 || count == 0)?;
    Some((data, count as usize))
}

/// `count` values that lie side by side, read in one go. A thousand states are read each hour.
fn read_all<T: Copy + Default>(address: usize, count: usize) -> Vec<T> {
    let mut values = vec![T::default(); count];
    if count > 0 && !memory::read_into(address, &mut values) {
        values.clear();
    }
    values
}

fn pointers(data: usize, count: usize) -> Vec<usize> {
    read_all(data, count)
}

/// The game's terrain object of this name. Water and unknown names give `None`.
unsafe fn terrain(base: usize, build: &Build, name: &str) -> Option<usize> {
    let map = &build.map;
    let database =
        unsafe { std::mem::transmute::<usize, Database>(base + map.terrain_database.rva)() };
    let token = |name| unsafe { flags::token_of(base, build, name) };
    let (data, count) = list(database, 0x40, 0x4c, 4096)?;
    let all = pointers(data, count);
    let mask = |terrain: usize| read::<u32>(terrain + map.terrain_mask).filter(|&value| value != 0);
    let named = |token: i32| {
        all.iter().skip(1).copied().find(|&terrain| {
            terrain != 0
                && read::<i32>(terrain + map.terrain_token) == Some(token)
                && read::<u8>(terrain + map.terrain_valid).is_some_and(|valid| valid != 0)
        })
    };
    let ocean = named(token("ocean"))?;
    let lakes = named(token("lakes"));
    let water = mask(ocean)? & lakes.map_or(Some(u32::MAX), mask)?;
    let target = named(token(name))?;
    (water != 0 && target != ocean && Some(target) != lakes && mask(target)? & water == 0)
        .then_some(target)
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if active() {
        unsafe { reconcile(base, build, single_player) };
    }
}

pub(crate) unsafe fn after_load(base: usize, build: &Build, single_player: bool) {
    if active() || crate::province_terrain::active() {
        // Resolve names again. Keep the originals for map definitions that
        // still hold our last write, even if the whole map was reused.
        if let Ok(mut known) = MEMORY.lock()
            && let Some(memory) = known.as_mut()
        {
            memory.names.clear();
        }
        unsafe { reconcile(base, build, single_player) };
    }
}

/// One pass for both layers, including when only the province module could be installed.
pub(crate) unsafe fn reconcile(base: usize, build: &Build, single_player: bool) {
    let Ok(mut memory) = MEMORY.lock() else { return };
    let memory = memory.get_or_insert_default();
    if !single_player && memory.passable.is_empty() && memory.changed.is_empty() {
        return;
    }
    let start = std::time::Instant::now();
    let map = &build.map;
    let Some(game) = read::<usize>(base + build.game_state).filter(|&game| game != 0) else { return };
    let Some((data, count)) = list(game, map.states, map.state_count, 20_000) else { return };
    let wishes = crate::province_terrain::wishes(base, build, single_player);
    let states = pointers(data, count);
    for (id, &state) in states.iter().enumerate().skip(1) {
        if state != 0 {
            unsafe { one_state(base, build, memory, game, id, state, single_player, wishes.get(&state)) };
        }
    }
    if !std::mem::replace(&mut memory.timed, true) {
        let time = start.elapsed().as_micros();
        log::line(&format!("map: {} states read in {time} microseconds", states.len().saturating_sub(1)));
    }
}

unsafe fn one_state(
    base: usize,
    build: &Build,
    memory: &mut Memory,
    game: usize,
    id: usize,
    state: usize,
    single_player: bool,
    overrides: Option<&HashMap<i32, Choice>>,
) {
    let map = &build.map;
    let (mut closed, mut wanted) = (None, Choice::Empty);
    if active() && single_player {
        let store = read::<usize>(state + map.state_flags).unwrap_or(0);
        for flag in flags::ours(base, build, store) {
            match &*flag.name {
                "hse_closed" => closed = Some(1u8),
                crate::land::FLAG if crate::land::claims(id) => closed = Some(1u8),
                crate::land::SURFACED if crate::land::claims(id) => closed = closed.or(Some(0)),
                "hse_open" => closed = closed.or(Some(0)),
                name => {
                    if let Some(name) = name.strip_prefix(TERRAIN_PREFIX).filter(|name| !name.is_empty()) {
                        wanted.add(name);
                    }
                }
            }
        }
    }
    let known = memory.passable.contains_key(&id);
    let paint = wanted.name().is_some() || overrides.is_some() || memory.changed.contains(&id);
    if closed.is_none() && !known && !paint {
        return;
    }
    let Some((data, count)) = list(state, map.state_provinces, map.state_province_count, 10_000) else { return };
    let provinces = pointers(data, count);
    if provinces.len() != count || provinces.contains(&0) {
        return;
    }
    if (known || closed.is_some())
        && let Some(definition) = read::<usize>(state + map.state_definition).filter(|&at| at != 0)
        && let Some(mark) = definition.checked_add(map.definition_impassable)
        && let Some(now @ 0..=1) = read::<u8>(mark)
        && memory::writable(mark, 1)
    {
        let original = Override::underneath(memory.passable.get(&id), mark, now);
        let target = closed.unwrap_or(original);
        if original != target {
            memory.passable.insert(id, Override { place: mark, original, last: target });
        } else {
            memory.passable.remove(&id);
        }
        if now != target {
            unsafe { (mark as *mut u8).write(target) };
            unsafe { refresh_provinces(base, map, &provinces) };
            let word = if target == 0 { "open" } else { "closed" };
            log::line(&format!("map: state {id} is {word}"));
        }
    }

    if !paint || !memory::writable(state + map.state_terrain_mask, size_of::<u32>()) {
        return;
    }
    let mut lookup = |name: &str| {
        *memory.names.entry(name.to_owned()).or_insert_with(|| {
            let found = unsafe { terrain(base, build, name) };
            if found.is_none() && name != MARSH_FOREST {
                log::line(&format!("map: \"{name}\" in state {id} is no land terrain"));
            }
            found
        })
    };
    let general = wanted.name().and_then(&mut lookup);
    // Resolve the complete category first so modded terrain names keep their meaning.
    // This is still one state request, subject to the same conflicts as any other.
    let filtered = if general.is_none() && wanted.name() == Some(MARSH_FOREST) {
        lookup("forest").zip(lookup("marsh"))
    } else {
        None
    };
    let mut mask = 0;
    let mut changes = Vec::new();
    let mut remains = false;
    // Preflight every province before altering anything. An incomplete list must
    // never produce a partial state mask.
    for &province in &provinces {
        let Some(at) = read::<usize>(province + map.province_map).filter(|&at| at != 0) else { return };
        let Some(place) = at.checked_add(map.map_terrain) else { return };
        let Some(now) = read::<usize>(place).filter(|&now| now != 0) else { return };
        let original = Override::underneath(memory.terrain.get(&place), place, now);
        let number = crate::world::province_id(build, province);
        let special = overrides.and_then(|table| table.get(&number))
            .and_then(Choice::name).and_then(&mut lookup);
        let matched = filtered.filter(|&(source, _)| source == original).map(|(_, dest)| dest);
        let target = special.or(general).or(matched).unwrap_or(original);
        let Some(bits) = target.checked_add(map.terrain_mask).and_then(read::<u32>) else { return };
        if bits == 0 || !memory::writable(place, size_of::<usize>()) {
            return;
        }
        mask |= bits;
        remains |= original != target;
        changes.push((province, place, now, original, target));
    }
    let mut changed = Vec::new();
    for (province, place, now, original, target) in changes {
        if original != target {
            memory.terrain.insert(place, Override { place, original, last: target });
        } else {
            memory.terrain.remove(&place);
        }
        if now != target {
            unsafe { (place as *mut usize).write_unaligned(target) };
            changed.push(province);
        }
    }
    if remains {
        memory.changed.insert(id);
    } else {
        memory.changed.remove(&id);
    }
    if !changed.is_empty() {
        unsafe { ((state + map.state_terrain_mask) as *mut u32).write_unaligned(mask) };
        for &province in &changed {
            unsafe { tell_supply(base, map, game, province) };
        }
        let count = changed.len();
        if overrides.is_some() || filtered.is_some() {
            log::line(&format!("terrain: {count} provinces in state {id} changed"));
        } else {
            let word = wanted.name().filter(|_| general.is_some()).unwrap_or("its old terrain");
            log::line(&format!("map: {count} provinces of state {id} are {word} now"));
        }
    }
}

unsafe fn tell_supply(base: usize, map: &Map, game: usize, province: usize) {
    let supply = read::<usize>(game + map.supply).unwrap_or(0);
    let notify = read::<usize>(supply)
        .and_then(|table| table.checked_add(8 * map.supply_notify_slot))
        .and_then(read::<usize>)
        .filter(|&function| memory::in_image_code(base, function));
    let id = read::<i32>(province + map.province_id).unwrap_or(0);
    if let Some(notify) = notify && id > 0 {
        unsafe { std::mem::transmute::<usize, Two>(notify)(supply, id as usize) };
    }
}
