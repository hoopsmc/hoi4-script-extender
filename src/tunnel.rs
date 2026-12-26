//! EXPERIMENTAL: a way between two land provinces that are no neighbours, as a tunnel or a portal.
//!
//! A mod sets the global flag `hse_way_<a>_<b>`. Each of the two provinces gets the other one in its
//! list of neighbours, added with the game's own function and filled like a plain land neighbour.
//! The entry has no distance, so the flag's value means nothing. Clearing the flag closes the way as
//! an impassable border: an entry is never taken out again.
//!
//! Not known yet: whether pathfinding, supply and the AI use such a way as they use a border, how
//! long the march takes, and whether another thread of the game reads a list while it grows. Without
//! a flag nothing is touched.

use crate::border::{can_extend, neighbour, pair};
use crate::build_table::{Build, Code, code};
use crate::hour::{self, stands};
use crate::log;
use crate::memory::{self, read};
use crate::world::{self, asked};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

const PREFIX: &str = "hse_way_";
const PLAIN: u8 = 0;
const IMPASSABLE: u8 = 4;
/// A map province's own number.
const NUMBER: usize = 0xc4;

/// One neighbour, as the game fills it for two provinces that touch.
#[repr(C)]
pub struct Entry {
    first: u64,
    pub neighbour: i32,
    through: i32,
    pub kind: u8,
    flag: u8,
    padding: [u8; 6],
    line: u64,
    start: [i32; 2],
    rule: u64,
}

type Append = unsafe extern "system" fn(usize, *const Entry) -> usize;

#[derive(Clone, Copy)]
pub struct Places {
    pub sha256: &'static str,
    /// append(map province, entry): adds a neighbour unless it is there already.
    pub append: Code,
}

const PLACES: &[Places] = &[Places {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    append: code(0x1256640, 0xd968_1c1c_92bc_d474),
}];

/// The pairs that we joined. The entries live as long as the game's map.
static JOINED: Mutex<BTreeMap<(i32, i32), [usize; 2]>> = Mutex::new(BTreeMap::new());
static REFUSED: Mutex<BTreeSet<(i32, i32)>> = Mutex::new(BTreeSet::new());
static APPEND: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn places(build: &Build) -> Result<&'static Places, String> {
    PLACES.iter().find(|places| places.sha256 == build.sha256).ok_or("unknown game build".into())
}

fn fits(base: usize, places: &Places) -> Result<(), String> {
    if stands(base, &places.append) {
        Ok(())
    } else {
        Err("the game's code at \"add neighbour\" is not as expected".into())
    }
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    fits(base, places(build)?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    unsafe { install_at(base, places(build)?) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    fits(base, places)?;
    APPEND.store(base + places.append.rva, Ordering::SeqCst);
    ACTIVE.store(true, Ordering::SeqCst);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
}

/// The map province of a province, only when it carries that number itself.
fn map_province(build: &Build, province: usize, id: i32) -> Option<usize> {
    read::<usize>(province + build.map.province_map)
        .filter(|&map| map != 0 && read::<i32>(map + NUMBER) == Some(id))
}

/// Adds `to` to the neighbours of the map province `from`.
unsafe fn append(from: usize, to: i32) {
    let entry = Entry {
        first: 0,
        neighbour: to,
        through: 0,
        // A failed second allocation must never leave the first end open.
        kind: IMPASSABLE,
        flag: 0,
        padding: [0; 6],
        line: 0,
        start: [-1, -1],
        rule: 0,
    };
    let append =
        unsafe { std::mem::transmute::<usize, Append>(APPEND.load(Ordering::SeqCst)) };
    unsafe { append(from, &entry) };
}

pub(crate) unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if !ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    let flags = asked(base, build, single_player);
    let wishes: BTreeSet<_> = flags.iter()
        .filter_map(|flag| flag.name.strip_prefix(PREFIX).and_then(pair))
        .collect();
    let closed: BTreeSet<_> = flags.iter()
        .filter_map(|flag| flag.name.strip_prefix("hse_border_closed_").and_then(pair))
        .collect();
    let (Ok(mut joined), Ok(mut refused)) = (JOINED.lock(), REFUSED.lock()) else { return };
    let pairs: BTreeSet<_> = joined.keys().chain(wishes.iter()).copied().collect();
    for (a, b) in pairs {
        let open = wishes.contains(&(a, b)) && !closed.contains(&(a, b));
        let ground = |id| map_province(build, world::province(base, build, id)?, id);
        let Some((first, second)) = ground(a).zip(ground(b)) else {
            if refused.insert((a, b)) {
                log::line(&format!("tunnel: {a} and {b} are not two land provinces"));
            }
            continue;
        };
        let maps = [first, second];
        if joined.get(&(a, b)) != Some(&maps) {
            joined.remove(&(a, b));
            if !open {
                continue;
            }
            // Never adopt a native or one-sided edge. A broken list is not an empty one.
            if !can_extend(first) || !can_extend(second)
                || neighbour(first, b) != Ok(None) || neighbour(second, a) != Ok(None)
            {
                if refused.insert((a, b)) {
                    log::line(&format!("tunnel: existing border or invalid or full list for {a} and {b}"));
                }
                continue;
            }
            // An append can reallocate the array. Look up both new entries again afterwards.
            unsafe { append(first, b) };
            if !matches!(neighbour(first, b), Ok(Some(_))) {
                continue;
            }
            unsafe { append(second, a) };
            joined.insert((a, b), maps);
        }
        let marks = [neighbour(first, b), neighbour(second, a)];
        let complete = marks.iter().all(|mark| {
            matches!(mark, Ok(Some(address))
                if memory::writable(*address, 1)
                    && matches!(read::<u8>(*address), Some(PLAIN | IMPASSABLE)))
        });
        let kind = if open && complete { PLAIN } else { IMPASSABLE };
        if !complete && refused.insert((a, b)) {
            log::line(&format!("tunnel: incomplete connection between {a} and {b} left closed"));
        }
        for mark in marks.into_iter().filter_map(|entry| entry.ok().flatten()) {
            if memory::writable(mark, 1)
                && read::<u8>(mark).is_some_and(|now| matches!(now, PLAIN | IMPASSABLE) && now != kind)
            {
                unsafe { (mark as *mut u8).write(kind) };
                log::line(&format!("tunnel: the way of {a} and {b} is kind {kind}"));
            }
        }
    }
}
