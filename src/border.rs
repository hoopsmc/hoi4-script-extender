//! The border between two neighbouring land provinces closes and opens.
//!
//! A mod sets a global flag: `hse_border_closed_<a>_<b>` makes the border impassable, as the
//! mountains of the game's own map, and `hse_border_open_<a>_<b>` makes an impassable border a plain
//! one. Closed wins. Clearing the flags brings the map's border back.
//!
//! The method is that of HoI4Mod-Loader: each province's list of neighbours keeps one kind of border.

use crate::build_table::{Build, Code, code};
use crate::hour::{self, stands};
use crate::log;
use crate::memory::{self, read};
use crate::world::{self, asked};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

const CLOSED: &str = "hse_border_closed_";
const OPEN: &str = "hse_border_open_";
/// The kinds of border the module writes.
const PLAIN: u8 = 0;
const IMPASSABLE: u8 = 4;
/// A map province's neighbours, as the two places below show them.
const LIST: usize = 0x70;
const COUNT: usize = 0x7c;
const MOST_NEIGHBOURS: i32 = 4096;
const ENTRY: usize = 0x30;
const NEIGHBOUR: usize = 8;
const KIND: usize = 0x10;

type Two = unsafe extern "system" fn(usize, usize) -> usize;

#[derive(Clone, Copy)]
pub struct Places {
    pub sha256: &'static str,
    /// find(map province, neighbour id): its code names the layout of the list.
    pub find: Code,
    /// The attack check: its code compares the kind with "impassable".
    pub attack: Code,
}

const PLACES: &[Places] = &[Places {
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    find: code(0x14f3110, 0x86a4_b6ef_623f_93a1),
    attack: code(0x1ae5559, 0x9b59_b29b_8a84_5d12),
}];

/// What the map said before the first change, for each pair and each of its two directions.
struct Original {
    // The map provinces own these borders. Campaign provinces are rebuilt
    // on entry and a new tunnel can move the neighbour lists themselves.
    maps: [usize; 2],
    before: [u8; 2],
    last: [u8; 2],
}
static MEMORY: Mutex<BTreeMap<(i32, i32), Original>> = Mutex::new(BTreeMap::new());
/// Pairs that are no neighbours, logged once.
static REFUSED: Mutex<BTreeSet<(i32, i32)>> = Mutex::new(BTreeSet::new());
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn places(build: &Build) -> Result<&'static Places, String> {
    PLACES.iter().find(|places| places.sha256 == build.sha256).ok_or("unknown game build".into())
}

fn fits(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    for (what, code) in [
        ("neighbour finder", &places.find),
        ("attack check", &places.attack),
        ("refresh province", &build.map.refresh_province),
    ] {
        if !stands(base, code) {
            return Err(format!("the game's code at \"{what}\" is not as expected"));
        }
    }
    Ok(())
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    fits(base, build, places(build)?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    unsafe { install_at(base, build, places(build)?) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    fits(base, build, places)?;
    ACTIVE.store(true, Ordering::SeqCst);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
}

/// The pair a flag means, the smaller number first.
pub(crate) fn pair(text: &str) -> Option<(i32, i32)> {
    let (a, b) = text.split_once('_')?;
    let (a, b) = (a.parse::<i32>().ok()?, b.parse::<i32>().ok()?);
    (a > 0 && b > 0 && a != b).then(|| (a.min(b), a.max(b)))
}

fn neighbour_count(map: usize) -> Option<i32> {
    read::<i32>(map.checked_add(COUNT)?).filter(|&n| (0..=MOST_NEIGHBOURS).contains(&n))
}

/// We must still be able to inspect both entries after a tunnel is added.
pub(crate) fn can_extend(map: usize) -> bool {
    neighbour_count(map).is_some_and(|count| count < MOST_NEIGHBOURS)
}

/// Distinguish a missing neighbour from a list we cannot safely inspect.
pub(crate) fn neighbour(map: usize, to: i32) -> Result<Option<usize>, ()> {
    let count = neighbour_count(map).ok_or(())?;
    if count == 0 {
        return Ok(None);
    }
    let list = read::<usize>(map + LIST).filter(|&list| list != 0).ok_or(())?;
    list.checked_add(count as usize * ENTRY).ok_or(())?;
    for i in 0..count as usize {
        let entry = list + i * ENTRY;
        if read::<i32>(entry + NEIGHBOUR).ok_or(())? == to {
            return Ok(Some(entry + KIND));
        }
    }
    Ok(None)
}

pub(crate) unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if !ACTIVE.load(Ordering::SeqCst) {
        return;
    }
    let mut wishes = BTreeMap::new();
    for flag in asked(base, build, single_player) {
        if let Some(pair) = flag.name.strip_prefix(CLOSED).and_then(pair) {
            wishes.insert(pair, IMPASSABLE);
        } else if let Some(pair) = flag.name.strip_prefix(OPEN).and_then(pair) {
            wishes.entry(pair).or_insert(PLAIN);
        }
    }
    let (Ok(mut memory), Ok(mut refused)) = (MEMORY.lock(), REFUSED.lock()) else { return };
    let pairs: BTreeSet<(i32, i32)> = wishes.keys().chain(memory.keys()).copied().collect();
    // Re-resolve the live campaign province for refresh and the live kind
    // for writing. Remember neither address across a change of campaign.
    let side = |from, to| {
        let province = world::province(base, build, from)?;
        let map = read::<usize>(province + build.map.province_map).filter(|&at| at != 0)?;
        Some((province, map, neighbour(map, to).ok()??))
    };
    for (a, b) in pairs {
        let Some((forward, reverse)) = side(a, b).zip(side(b, a)) else {
            if refused.insert((a, b)) {
                log::line(&format!("border: {a} and {b} are no neighbouring land provinces"));
            }
            continue;
        };
        let sides = [forward, reverse];
        let maps = sides.map(|(_, map, _)| map);
        let [Some(first), Some(second)] =
            sides.map(|(_, _, mark)| read::<u8>(mark).filter(|_| memory::writable(mark, 1)))
        else { continue };
        let now = [first, second];
        let known = memory.get(&(a, b));
        let original = [0, 1].map(|i| {
            known
                .filter(|saved| saved.maps[i] == maps[i] && saved.last[i] == now[i])
                .map_or(now[i], |saved| saved.before[i])
        });
        let wish = wishes.get(&(a, b)).copied();
        let target = original.map(|was| match wish {
            Some(IMPASSABLE) => IMPASSABLE,
            // Only an impassable border is opened. A strait keeps its own kind.
            Some(_) if was == IMPASSABLE => PLAIN,
            _ => was,
        });
        if original != target {
            memory.insert((a, b), Original { maps, before: original, last: target });
        } else {
            memory.remove(&(a, b));
        }
        if now == target {
            continue;
        }
        for ((_, _, mark), kind) in sides.into_iter().zip(target) {
            unsafe { (mark as *mut u8).write(kind) };
        }
        let drawer = read::<usize>(base + build.map.map_drawer).unwrap_or(0);
        let refresh =
            unsafe { std::mem::transmute::<usize, Two>(base + build.map.refresh_province.rva) };
        for (province, _, _) in sides.into_iter().filter(|_| drawer != 0) {
            unsafe { refresh(drawer, province) };
        }
        let word = if target.contains(&IMPASSABLE) { "closed" } else { "open" };
        log::line(&format!("border: {a} and {b} are {word}"));
    }
}
