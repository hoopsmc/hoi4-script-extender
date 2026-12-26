//! Division events belong to the owning country. Only report confirmed additions and removals.
//! The game also registers units during loads, transfers and cleanup of a failed creation.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::hour;
use crate::memory::read;
use crate::moments::{self, Four, Hook, Placed};
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub struct Places {
    pub remove: Code,
    pub defer: Code,
    pub defer_end: Code,
    pub add_unit: Code,
    pub add_unit_end: Code,
    pub army_table: usize,
    pub unit_type: usize,
    pub template: usize,
    pub fake_intel: usize,
    pub unit_owner: usize,
    pub handle: usize,
    pub country_tag: usize,
    // These are the call instructions, not function addresses.
    pub direct: &'static [usize],
    pub queued: &'static [usize],
    pub drain: usize,
    pub additions: &'static [usize],
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        remove: code(0x751b50, 0xd7a1_4fe6_a102_d812),
        defer: code(0x751780, 0xad16_8ede_8335_1c3d),
        defer_end: code(0x751781, 0x3a76_ee42_2709_93e1),
        add_unit: code(0x1211ef0, 0xeca1_f4fd_74d0_7022),
        add_unit_end: code(0x1211ef1, 0xff0b_1660_1690_0ab0),
        army_table: 0x2b21890,
        unit_type: 8,
        template: 0x378,
        fake_intel: 0x234,
        unit_owner: 0x19c,
        handle: 0x18,
        country_tag: 8,
        // Combat, surrender, disband, delete_unit, delete_units and destroy_unit.
        direct: &[0x2210a2, 0x1201114, 0xb86b8b, 0x10d278c, 0x10f767f, 0x115e3c7],
        // Scripted damage, overruns and the hourly strength check.
        // These paths only queue deletion. The game resolves the handle later.
        queued: &[0x10ff290, 0x197df2, 0x1a527a],
        drain: 0x74ba2e,
        // Two branches of deployment and the successful create_unit path.
        additions: &[0x1433750, 0x143379e, 0x10d12d4],
    },
)];

static PLACED: Placed = Placed::new();
static REMOVE: AtomicUsize = AtomicUsize::new(0);
static DEFER: AtomicUsize = AtomicUsize::new(0);
static ADD_UNIT: AtomicUsize = AtomicUsize::new(0);
static STATE: Mutex<Option<(usize, &'static Places)>> = Mutex::new(None);

// A handle contains both the identifier and its generation. Never retain a game pointer.
#[derive(Default)]
struct Observed {
    generation: usize,
    pending: HashSet<(u64, i32)>,
    destroyed: HashSet<u64>,
    deployed: HashSet<u64>,
}
static OBSERVED: Mutex<Option<Observed>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let p = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&p.remove, &p.defer, &p.defer_end, &p.add_unit, &p.add_unit_end])?;
    for (sites, target) in [
        (p.direct, p.remove.rva),
        (std::slice::from_ref(&p.drain), p.remove.rva),
        (p.queued, p.defer.rva),
        (p.additions, p.add_unit.rva),
    ] {
        for &site in sites {
            let offset = (target as i64 - (site + 5) as i64) as i32;
            if read::<u8>(base + site) != Some(0xe8) || read::<i32>(base + site + 1) != Some(offset) {
                return Err(format!("unexpected division call at {site:#x}"));
            }
        }
    }
    Ok(())
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let p = moments::places(BUILDS, build.sha256)?;
    check(base, build)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some((base, p));
    *OBSERVED.lock().map_err(|_| "internal lock")? = None;
    let hooks = [
        Hook {
            name: "destroy division",
            place: p.remove,
            length: 16,
            detour: remove_entry as Four as usize,
            original: &REMOVE,
        },
        Hook {
            name: "queue division removal",
            place: p.defer,
            length: 17,
            detour: defer_entry as Four as usize,
            original: &DEFER,
        },
        Hook {
            name: "add unit",
            place: p.add_unit,
            length: 17,
            detour: add_entry as Four as usize,
            original: &ADD_UNIT,
        },
    ];
    unsafe { PLACED.install(base, &hooks) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { PLACED.uninstall() };
    if let Ok(mut state) = STATE.lock() {
        *state = None;
    }
    if let Ok(mut history) = OBSERVED.lock() {
        *history = None;
    }
}

// These three Windows x64 game functions take at most four arguments. Forward all four
// registers unchanged, and give the observer the original return address as argument five.
macro_rules! entry {
    ($entry:ident, $handler:ident) => {
        #[unsafe(naked)]
        unsafe extern "system" fn $entry(_: usize, _: usize, _: usize, _: usize) -> usize {
            core::arch::naked_asm!(
                "mov rax, [rsp]",
                "sub rsp, 40",
                "mov [rsp + 32], rax",
                "call {}",
                "add rsp, 40",
                "ret",
                sym $handler,
            );
        }
    };
}
entry!(remove_entry, remove);
entry!(defer_entry, defer);
entry!(add_entry, add);

#[derive(Clone, Copy)]
enum Change {
    Queued,
    Direct,
    Drained,
    Added,
}

#[derive(Clone, Copy)]
struct Division {
    handle: u64,
    tag: i32,
    generation: usize,
}

fn context(ret: usize) -> Option<(usize, &'static Places, usize)> {
    if hour::loading() {
        return None;
    }
    let (base, p) = STATE.lock().ok()?.as_ref().copied()?;
    Some((base, p, ret.checked_sub(base + 5)?))
}

fn division(base: usize, p: &Places, unit: usize) -> Option<Division> {
    if unit == 0 || read::<usize>(unit)? != base + p.army_table || read::<i32>(unit + p.unit_type)? != 0 {
        return None;
    }
    // Intel decoys have the same army type. Reject an unknown template as well.
    let template = read::<usize>(unit.checked_add(p.template)?)?;
    if template == 0 || read::<u8>(template.checked_add(p.fake_intel)?)? != 0 {
        return None;
    }
    // The first command on a paused map can establish the campaign and advance its
    // generation. Do this before recording the handle, as the first tick already does.
    if !hour::running() && !matches!(hour::campaign(), Some((_, true))) {
        return None;
    }
    let handle = read::<u64>(unit + p.handle)?;
    let tag = read::<i32>(unit + p.unit_owner)?;
    (handle != 0 && tag > 0).then_some(Division { handle, tag, generation: hour::generation() })
}

fn record(d: Division, change: Change) {
    if hour::loading() || hour::generation() != d.generation {
        return;
    }
    let Ok(mut history) = OBSERVED.lock() else { return };
    let seen = history.get_or_insert_with(Observed::default);
    if seen.generation != d.generation {
        *seen = Observed { generation: d.generation, ..Observed::default() };
    }
    let key = (d.handle, d.tag);
    let name = match change {
        Change::Queued => {
            seen.pending.insert(key);
            return;
        }
        Change::Added => {
            if !seen.deployed.insert(d.handle) {
                return;
            }
            "hse_on_division_deployed"
        }
        Change::Direct | Change::Drained => {
            let requested = seen.pending.remove(&key);
            if (matches!(change, Change::Drained) && !requested) || !seen.destroyed.insert(d.handle) {
                return;
            }
            "hse_on_division_destroyed"
        }
    };
    drop(history);
    events::note_later(name, &[Who::Country(d.tag)]);
}

unsafe extern "system" fn defer(game: usize, unit: usize, c: usize, d: usize, ret: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(DEFER.load(Ordering::SeqCst)) };
    if let Some((base, p, site)) = context(ret)
        && p.queued.contains(&site)
        && let Some(one) = division(base, p, unit)
    {
        record(one, Change::Queued);
    }
    unsafe { original(game, unit, c, d) }
}

unsafe extern "system" fn remove(game: usize, unit: usize, c: usize, d: usize, ret: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(REMOVE.load(Ordering::SeqCst)) };
    // Capture the country and handle before the game can free the unit.
    let before = context(ret).and_then(|(base, p, site)| {
        let change = if p.direct.contains(&site) {
            Change::Direct
        } else if site == p.drain {
            Change::Drained
        } else {
            return None;
        };
        Some((division(base, p, unit)?, change))
    });
    let result = unsafe { original(game, unit, c, d) };
    if let Some((one, change)) = before {
        record(one, change);
    }
    result
}

unsafe extern "system" fn add(country: usize, unit: usize, c: usize, d: usize, ret: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ADD_UNIT.load(Ordering::SeqCst)) };
    let origin = context(ret).filter(|(_, p, site)| p.additions.contains(site));
    let result = unsafe { original(country, unit, c, d) };
    if let Some((base, p, _)) = origin
        && let Some(one) = division(base, p, unit)
        && read::<i32>(country + p.country_tag) == Some(one.tag)
    {
        record(one, Change::Added);
    }
    result
}
