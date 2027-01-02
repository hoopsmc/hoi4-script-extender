//! A mark on one division that the save keeps, and holding a marked division where it stands.
//!
//! The mark is a global flag of the game, `hse_div_<mark>_<type>_<id>`, where type and id are the two
//! numbers that the save writes for the division. So a save keeps it, and nothing is remembered here.
//!
//! Holding refuses the path that an order gives to a division. Combat gives its paths, retreats too,
//! through other calls, and those pass.

use crate::build_table::{Build, Code, code};
use crate::memory::read;
use crate::moments::{self, Hook, Placed};
use crate::words::{self, Client, Line, SCOPE_UNIT, Word};
use crate::{flags, hour, log};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

pub const TRIGGER: &str = "hse_feature_division_mark";
const FLAG: &str = "hse_div_";
const HOLDS: &str = "hse_mark_holds_";
/// The mark that always holds.
const HELD: &str = "held";

/// Inside a division.
const ID: usize = 0x18;
const PATH_LENGTH: usize = 0x1cc;
const PATH_MODE: usize = 0x208;
/// The two states of a division that falls back. The game's province window counts them.
const FALLING_BACK: [usize; 2] = [0x20c, 0x20d];
/// The second table of a division, at this place inside it. The game finds a division by its
/// numbers and answers with this place.
const REFERENCE: usize = 0x10;

#[derive(Clone, Copy)]
struct Places {
    /// The function that gives a division its path. It is hooked.
    set_path: Code,
    set_flag: Code,
    find: Code,
    army_table: usize,
    /// The calls of `set_path` that carry out an order: move, move on, strategic redeployment, mass
    /// move, queued move, move by sea and naval invasion.
    orders: &'static [usize],
}

const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        set_path: code(0x18121e0, 0x0b6c_7a8d_6604_5c05),
        set_flag: code(0x701550, 0x0b42_9272_c0bb_1cad),
        find: code(0x22d3b50, 0x6cf0_e1c5_9865_7a3d),
        army_table: 0x2b21890,
        orders: &[0xb8251b, 0xb8310e, 0xb84525, 0xb84b97, 0xb948e8, 0x922535, 0xab8ba3],
    },
)];

#[derive(Clone, Copy)]
struct At {
    base: usize,
    build: &'static Build,
    places: Places,
}

/// The numbers of a division: its type and its id, as the save writes them.
type Id = [u32; 2];

#[repr(C)]
struct Path {
    provinces: usize,
    room: u32,
    length: u32,
}

type SetPath = unsafe extern "system" fn(usize, *const Path, usize, usize, usize) -> usize;

static AT: Mutex<Option<At>> = Mutex::new(None);
static PLACED: Placed = Placed::new();
static SET_PATH: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static HOURS: AtomicUsize = AtomicUsize::new(0);

static CLIENT: Client = Client {
    name: "division_mark",
    words: &[
        Word { name: "hse_mark_division", effect: true, trigger: false },
        Word { name: "hse_unmark_division", effect: true, trigger: false },
        Word { name: "hse_division_marked", effect: false, trigger: true },
    ],
    prefix: "hse:",
    effect,
    trigger,
    line,
    ready,
};

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let p = moments::places(BUILDS, build.sha256)?;
    moments::check(base, [&p.set_path, &p.set_flag, &p.find])?;
    for &site in p.orders {
        let offset = (p.set_path.rva as i64 - (site + 5) as i64) as i32;
        if read::<u8>(base + site) != Some(0xe8) || read::<i32>(base + site + 1) != Some(offset) {
            return Err(format!("unexpected path call at {site:#x}"));
        }
    }
    Ok(())
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = *moments::places(BUILDS, build.sha256)?;
    let build = crate::build_table::find(build.sha256).ok_or("an unknown build")?;
    check(base, build)?;
    *AT.lock().map_err(|_| "internal lock")? = Some(At { base, build, places });
    let hook = Hook {
        name: "division path",
        place: places.set_path,
        length: 16,
        detour: path_entry as *const () as usize,
        original: &SET_PATH,
    };
    unsafe { PLACED.install(base, &[hook])? };
    if let Err(why) = unsafe { words::attach(base, build, &CLIENT) } {
        unsafe { PLACED.uninstall() };
        return Err(why);
    }
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    READY.store(false, SeqCst);
    if AT.lock().ok().and_then(|mut at| at.take()).is_some() {
        unsafe {
            words::detach(&CLIENT);
            PLACED.uninstall();
        }
    }
}

/// The stub trigger says "yes" only when the game really knows the new words.
pub fn enabled() -> bool {
    READY.load(SeqCst)
}

fn ready(known: bool) {
    READY.store(known, SeqCst);
    if known {
        log::line("division_mark: the game knows the three words");
    }
}

fn current() -> Option<At> {
    if !hour::is_single_player() {
        return None;
    }
    *AT.lock().ok()?
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ask {
    Mark,
    Unmark,
    Marked,
}

/// What a script asks: by the word, or by `log = "hse: mark <mark>"`.
fn asked(word: Option<usize>, text: &str) -> Option<(Ask, &str)> {
    const ASKS: [(&str, Ask); 3] = [("mark", Ask::Mark), ("unmark", Ask::Unmark), ("marked", Ask::Marked)];
    match word {
        Some(word) => ASKS.get(word).map(|&(_, ask)| (ask, text.trim())),
        None => {
            let (first, rest) = text.trim().split_once(' ')?;
            ASKS.iter().find(|(name, _)| *name == first).map(|&(_, ask)| (ask, rest.trim()))
        }
    }
}

pub(crate) fn sound(mark: &str) -> bool {
    let letter = |c: u8| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_';
    !mark.is_empty() && mark.len() <= 64 && mark.bytes().all(letter)
}

unsafe fn effect(word: Option<usize>, text: &str, _: usize, scope: usize) -> bool {
    let Some((ask @ (Ask::Mark | Ask::Unmark), mark)) = asked(word, text) else { return false };
    if let Some(at) = current() {
        unsafe { change(at, ask == Ask::Mark, mark, scope) };
    }
    true
}

unsafe fn trigger(word: Option<usize>, text: &str, _: usize, scope: usize) -> Option<bool> {
    let Some((Ask::Marked, mark)) = asked(word, text) else { return None };
    Some(current().is_some_and(|at| marked(at, mark, scope)))
}

/// The three words add no line to a tooltip. A mod writes its own.
unsafe fn line(_: Option<usize>, _: &str, _: usize, _: usize, _: Line) -> Option<String> {
    None
}

/// The division in a scope, when it has one that lives.
fn in_scope(at: At, scope: usize) -> Option<(usize, Id)> {
    let id = read::<Id>(scope + SCOPE_UNIT)?;
    Some((find(at, id)?, id))
}

fn find(at: At, id: Id) -> Option<usize> {
    if id == [0; 2] {
        return None;
    }
    let function = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(*const Id) -> usize>(at.base + at.places.find.rva) };
    let unit = unsafe { function(&id) }.checked_sub(REFERENCE)?;
    (read::<usize>(unit) == Some(at.base + at.places.army_table)).then_some(unit)
}

fn flag(mark: &str, [kind, id]: Id) -> String {
    format!("{FLAG}{mark}_{kind}_{id}")
}

/// The mark and the division in the name of a flag.
pub(crate) fn parts(name: &str) -> Option<(&str, Id)> {
    let mut parts = name.strip_prefix(FLAG)?.rsplitn(3, '_');
    let id = parts.next()?.parse().ok()?;
    let kind = parts.next()?.parse().ok()?;
    Some((parts.next()?, [kind, id]))
}

#[cfg(feature = "scene")]
pub(crate) fn resolver() -> Option<impl Fn(Id) -> Option<usize>> {
    let at = current()?;
    Some(move |id| {
        let unit = find(at, id)?;
        (read::<Id>(unit.checked_add(ID)?)? == id).then_some(unit)
    })
}

fn marked(at: At, mark: &str, scope: usize) -> bool {
    let Some((_, id)) = in_scope(at, scope) else { return false };
    let name = flag(mark, id);
    flags::global(at.base, at.build).iter().any(|one| *one.name == *name)
}

fn held(flags: &[flags::Flag], id: Id) -> bool {
    flags.iter().filter_map(|one| parts(&one.name)).any(|(mark, one)| {
        one == id && (mark == HELD || flags.iter().any(|rule| rule.name.strip_prefix(HOLDS) == Some(mark)))
    })
}

/// # Safety
/// Only on the game's own thread, as when it carries out an effect.
unsafe fn change(at: At, on: bool, mark: &str, scope: usize) {
    if !sound(mark) {
        log::line(&format!("division_mark: '{mark}' is no mark, use small letters, digits and _"));
        return;
    }
    let Some((unit, id)) = in_scope(at, scope) else {
        log::line(&format!("division_mark: no division in this scope for the mark {mark}"));
        return;
    };
    let store = flags::global_store(at.base, at.build);
    if store == 0 {
        return;
    }
    let name = flag(mark, id);
    let token = unsafe { flags::token_of(at.base, at.build, &name) };
    if !on {
        unsafe { flags::clear(at.base, at.build, store, token) };
    } else {
        type Set = unsafe extern "system" fn(usize, i32) -> *mut u8;
        let entry = unsafe { std::mem::transmute::<usize, Set>(at.base + at.places.set_flag.rva)(store, token) };
        if entry.is_null() {
            return;
        }
        // The value and the days left, as `set_global_flag` writes them.
        unsafe { entry.add(at.build.flag_value).cast::<[i16; 2]>().write_unaligned([1, 0]) };
        if held(&flags::global(at.base, at.build), id) {
            unsafe { stop(unit) };
        }
    }
    log::line(&format!("division_mark: {name} {}", if on { "set" } else { "cleared" }));
}

fn falls_back(unit: usize) -> bool {
    FALLING_BACK.iter().any(|&state| read::<u8>(unit + state) != Some(0))
}

/// Ends a march that has begun. A division that falls back is left alone.
///
/// # Safety
/// `unit` must be a division, and this the game's own thread.
unsafe fn stop(unit: usize) {
    let original = SET_PATH.load(SeqCst);
    if original == 0 || falls_back(unit) || read::<i32>(unit + PATH_LENGTH).is_none_or(|length| length <= 0) {
        return;
    }
    let mode = read::<u32>(unit + PATH_MODE).unwrap_or(1);
    let nowhere = Path { provinces: 0, room: 0, length: 0 };
    // An empty path that replaces the old one.
    unsafe { std::mem::transmute::<usize, SetPath>(original)(unit, &nowhere, 0, 1, mode as usize) };
}

/// Forward the four registers and the fifth argument, and add the return address as the sixth.
#[unsafe(naked)]
unsafe extern "system" fn path_entry() {
    core::arch::naked_asm!(
        "sub rsp, 56",
        "mov rax, [rsp + 96]",
        "mov [rsp + 32], rax",
        "mov rax, [rsp + 56]",
        "mov [rsp + 40], rax",
        "call {}",
        "add rsp, 56",
        "ret",
        sym path,
    );
}

unsafe extern "system" fn path(unit: usize, path: *const Path, c: usize, clear: usize, mode: usize, ret: usize) -> usize {
    if let Some(at) = current()
        && refused(at, unit, ret)
    {
        return 0;
    }
    unsafe { std::mem::transmute::<usize, SetPath>(SET_PATH.load(SeqCst))(unit, path, c, clear, mode) }
}

fn refused(at: At, unit: usize, ret: usize) -> bool {
    if read::<usize>(unit) != Some(at.base + at.places.army_table) || falls_back(unit) {
        return false;
    }
    let flags = flags::global(at.base, at.build);
    let Some(id) = read::<Id>(unit + ID).filter(|_| !flags.is_empty()) else { return false };
    if !held(&flags, id) {
        return false;
    }
    let site = ret.wrapping_sub(at.base + 5);
    let order = at.places.orders.contains(&site);
    say_once(site, order, id);
    order
}

/// One line for each caller, so the log shows what a game look met.
fn say_once(site: usize, order: bool, [kind, id]: Id) {
    static SAID: Mutex<Vec<usize>> = Mutex::new(Vec::new());
    let Ok(mut said) = SAID.lock() else { return };
    if !said.contains(&site) && said.len() < 32 {
        said.push(site);
        let what = if order { "an order was refused" } else { "a path was let through" };
        log::line(&format!("division_mark: held division {kind}_{id}: {what} (call at {site:#x})"));
    }
}

/// Once a day the marks of divisions that are gone are removed.
fn after_hour(base: usize, build: &Build, single_player: bool) {
    let at = AT.lock().ok().and_then(|at| *at);
    if single_player
        && HOURS.fetch_add(1, SeqCst) % 24 == 0
        && let Some(at) = at.filter(|at| at.base == base && at.build.sha256 == build.sha256)
    {
        unsafe { forget(at) };
    }
}

/// # Safety
/// Only on the game's own thread, between two hours.
unsafe fn forget(at: At) {
    let store = flags::global_store(at.base, at.build);
    for one in flags::global(at.base, at.build) {
        if let Some((_, id)) = parts(&one.name)
            && find(at, id).is_none()
        {
            unsafe { flags::clear(at.base, at.build, store, one.token) };
            log::line(&format!("division_mark: {} removed, the division is gone", one.name));
        }
    }
}

#[cfg(test)]
#[path = "division_mark_tests.rs"]
mod tests;
