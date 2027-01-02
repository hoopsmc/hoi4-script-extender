//! Sends new on_actions to the script. It belongs to the core, so that every module sends them alike.
//!
//! A hook only notes what happened, wherever the game calls it. When the hour is over and none of the
//! game's own loops runs any more, the notes are sent in their order.

use crate::build_table::Build;
use crate::hour;
use crate::log;
use crate::memory::read;
use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// More than the largest possible hour. Only a fault could reach it.
const MOST_PER_HOUR: usize = 20_000;
/// Lines in the log for each on_action.
const MOST_LOGGED: u32 = 40;
/// ROOT, FROM, FROM.FROM and one more.
const MOST_SCOPES: usize = 4;

type ScopeNew = unsafe extern "system" fn(*mut u8, i32) -> usize;
type ScopeDrop = unsafe extern "system" fn(*mut u8);
type SetCountry = unsafe extern "system" fn(*mut u8, *const i32, bool) -> usize;
type SetState = unsafe extern "system" fn(*mut u8, i32, bool) -> usize;
type ResetScope = unsafe extern "system" fn(*mut u8);
type Find = unsafe extern "system" fn(usize, *const GameText) -> usize;
type Fire = unsafe extern "system" fn(usize, usize, *mut u8, bool) -> usize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Who {
    /// The number of a country tag.
    Country(i32),
    State(i32),
}

struct Note {
    name: String,
    /// ROOT, FROM, FROM.FROM and so on.
    chain: Vec<Who>,
    /// A load can keep the session while replacing the game or its stores.
    campaign: hour::Campaign,
}

static NOTES: Mutex<Vec<Note>> = Mutex::new(Vec::new());
static SENT: Mutex<Option<HashMap<String, u32>>> = Mutex::new(None);
static SEED: AtomicU32 = AtomicU32::new(1);

/// Notes an on_action for the end of this hour. Outside an hour, for example while a save loads,
/// nothing is noted. A chain that names nobody at its start is left out.
///
/// To tell the script which technology or building it was, note a second on_action that ends with its
/// name, such as `hse_on_technology_finished_radio`. One that no mod uses costs next to nothing.
pub fn note(name: impl Into<String>, chain: &[Who]) {
    if hour::running() {
        note_later(name, chain);
    }
}

/// As [`note`], also for what happens between the hours, such as an order the player gives in a pause.
/// Never use it in a function that the game also calls while a save loads.
pub fn note_later(name: impl Into<String>, chain: &[Who]) {
    let known = |who: &Who| matches!(who, Who::Country(id) | Who::State(id) if *id > 0);
    let chain: Vec<Who> = chain.iter().copied().take_while(known).take(MOST_SCOPES).collect();
    if chain.is_empty() {
        return;
    }
    let Some((campaign, true)) = hour::campaign() else { return };
    let Ok(mut notes) = NOTES.lock() else { return };
    if notes.last().is_some_and(|last| last.campaign != campaign) {
        notes.clear();
    }
    if notes.len() < MOST_PER_HOUR {
        notes.push(Note { name: name.into(), chain, campaign });
    }
}

/// The game's text object. Up to 15 characters stand inside it.
#[repr(C)]
struct GameText {
    inside: [u8; 16],
    length: usize,
    capacity: usize,
}

impl GameText {
    /// Valid as long as `text`, which must end with a zero byte.
    fn new(text: &str) -> Self {
        let length = text.len() - 1;
        let mut inside = [0; 16];
        if length > 15 {
            inside[..8].copy_from_slice(&(text.as_ptr() as usize).to_le_bytes());
        } else {
            inside[..length].copy_from_slice(&text.as_bytes()[..length]);
        }
        Self { inside, length, capacity: length.max(15) }
    }
}

/// A script scope. The game uses 0xb0 bytes, the rest is room.
#[repr(C, align(16))]
struct Scope([u8; 0x400]);

pub unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let notes = NOTES.lock().map(|mut notes| std::mem::take(&mut *notes)).unwrap_or_default();
    if !single_player || notes.is_empty() {
        return;
    }
    unsafe { dispatch(base, build, notes) };
}

/// A state crossing or the final handback can happen in a manual pause.
#[cfg(feature = "scene")]
pub(crate) unsafe fn scene_result(
    base: usize, build: &Build, campaign: hour::Campaign, country: i32, name: String, state: Option<i32>,
) {
    let mut chain = vec![Who::Country(country)];
    chain.extend(state.map(Who::State));
    unsafe { now(base, build, campaign, name, &chain) };
}

/// Sends one on_action at once, between two hours, also while the game is paused. The hourly queue
/// stays as it is. Returns false outside a private campaign of this `campaign`.
///
/// # Safety
/// Only on the game's own thread, at a place where no script and no window of the game is at work.
pub(crate) unsafe fn now(
    base: usize, build: &Build, campaign: hour::Campaign, name: String, chain: &[Who],
) -> bool {
    let known = |who: &Who| matches!(who, Who::Country(id) | Who::State(id) if *id > 0);
    if chain.is_empty() || !chain.iter().all(known) || chain.len() > MOST_SCOPES {
        return false;
    }
    if hour::running() || hour::paint_campaign() != Some((campaign, true)) {
        return false;
    }
    let note = Note { name, chain: chain.to_vec(), campaign };
    unsafe { dispatch(base, build, vec![note]) };
    true
}

/// Runs `act` with a script scope of a country, such as for writing a variable.
///
/// # Safety
/// As [`now`].
pub(crate) unsafe fn with_country<T>(base: usize, build: &Build, tag: i32, act: impl FnOnce(usize) -> T) -> T {
    let mut scope = Box::new(Scope([0; 0x400]));
    let at = scope.0.as_mut_ptr();
    unsafe {
        std::mem::transmute::<usize, ScopeNew>(base + build.scope_new.rva)(at, 1);
        std::mem::transmute::<usize, SetCountry>(base + build.scope_set_country.rva)(at, &tag, true);
        let result = act(at as usize);
        std::mem::transmute::<usize, ScopeDrop>(base + build.scope_drop.rva)(at);
        result
    }
}

unsafe fn dispatch(base: usize, build: &Build, notes: Vec<Note>) {
    let database = read::<usize>(base + build.on_action_database).unwrap_or(0);
    if database == 0 {
        return;
    }
    let Some((campaign, true)) = hour::campaign() else { return };
    let find = |name: &str| unsafe {
        let find = std::mem::transmute::<usize, Find>(base + build.on_action_find.rva);
        let text = format!("{name}\0");
        find(database, &GameText::new(&text))
    };
    // What the game answers for a name that no active mod uses.
    let nothing = find("hse_on_nothing_at_all");
    let mut lists = HashMap::new();
    for note in notes.into_iter().filter(|note| note.campaign == campaign) {
        let list = *lists.entry(note.name.clone()).or_insert_with(|| find(&note.name));
        if list != 0 && list != nothing {
            unsafe { send(base, build, database, list, &note) };
        }
    }
}

unsafe fn send(base: usize, build: &Build, database: usize, list: usize, note: &Note) {
    // The inline setter writes a single state ID inside the constructed scope.
    if build.scope_state_offset.is_some_and(|offset| offset > 0xb0 - size_of::<i32>()) {
        return;
    }
    unsafe {
        let new = std::mem::transmute::<usize, ScopeNew>(base + build.scope_new.rva);
        let drop = std::mem::transmute::<usize, ScopeDrop>(base + build.scope_drop.rva);
        let country = std::mem::transmute::<usize, SetCountry>(base + build.scope_set_country.rva);
        let state = base + build.scope_set_state.rva;
        let fire = std::mem::transmute::<usize, Fire>(base + build.on_action_fire.rva);
        // Any number is good here: it only starts the random choices inside the script.
        let seed = SEED.fetch_add(1, Ordering::SeqCst).wrapping_mul(0x9e37_79b1) & 0x7fff_ffff;
        let mut scopes: Vec<Box<Scope>> =
            note.chain.iter().map(|_| Box::new(Scope([0; 0x400]))).collect();
        let scopes: Vec<*mut u8> = scopes.iter_mut().map(|scope| scope.0.as_mut_ptr()).collect();
        for (i, (&scope, who)) in scopes.iter().zip(&note.chain).enumerate() {
            new(scope, seed as i32);
            match who {
                Who::Country(tag) => {
                    country(scope, tag, true);
                }
                Who::State(id) => match build.scope_state_offset {
                    Some(offset) => {
                        // This build inlines the setter. Only the reset is a function.
                        std::mem::transmute::<usize, ResetScope>(state)(scope);
                        scope.add(offset).cast::<i32>().write_unaligned(*id);
                    }
                    None => {
                        std::mem::transmute::<usize, SetState>(state)(scope, *id, true);
                    }
                },
            }
            if i > 0 {
                scopes[i - 1].add(build.scope_from).cast::<*mut u8>().write_unaligned(scope);
            }
        }
        log_note(note);
        fire(database, list, scopes[0], false);
        for &scope in scopes.iter().rev() {
            drop(scope);
        }
    }
}

fn log_note(note: &Note) {
    let Ok(mut sent) = SENT.lock() else { return };
    let count = sent.get_or_insert_default().entry(note.name.clone()).or_insert(0);
    *count += 1;
    if *count <= MOST_LOGGED {
        log::line(&format!("{}: {:?}", note.name, note.chain));
    } else if *count == MOST_LOGGED + 1 {
        log::line(&format!("{}: more follow and are not logged", note.name));
    }
}
