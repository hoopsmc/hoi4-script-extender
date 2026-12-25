//! Messages of the game left out while a global flag is set:
//!
//! - `hse_messages_hidden`: no message reaches the player: diplomatic messages, and the news the
//!   game sends about war, peace and events in other countries
//! - `hse_diplomatic_messages_hidden`: only the messages about diplomatic actions are left out
//!
//! Each of them also counts with an ending of your own, `hse_messages_hidden_mymod`, so that two mods
//! do not clear each other's flag. The flags are read when a message arrives: a flag set right before
//! an effect and cleared right after it hides only the messages of this effect.
//!
//! The windows of events, `news_event` included, are not messages and stay.
//!
//! All messages go through one function of the game. Its own code deletes a message when the message
//! handler is switched off. The hook uses that: for a hidden message it passes on a handler that is
//! switched off.

use crate::build_table::{Build, Code, code};
use crate::flags;
use crate::hour::{self, stands};
use crate::memory::{self, read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type Add = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

const ALL: u8 = 1;
const DIPLOMATIC: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub sha256: &'static str,
    /// add(handler, message)
    pub add: Code,
    /// How many whole instructions at the start of `add` the hook replaces.
    pub add_prologue: usize,
    /// Function tables of the two kinds of message, each with its first entry.
    pub message_table: usize,
    pub message_entry: Code,
    pub diplomatic_table: usize,
    pub diplomatic_entry: Code,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    add: code(0xac0950, 0xc39a_c666_71fe_cf62),
    add_prologue: 14,
    message_table: 0x2b74528,
    message_entry: code(0x15ce8e0, 0x3493_41da_aedb_8cd7),
    diplomatic_table: 0x2b74540,
    diplomatic_entry: code(0x15ce8a0, 0x528f_4a27_b15e_2e67),
}];

/// A handler that is switched off. The game's function reads only one byte of it.
static SWITCHED_OFF: [u8; 0x80] = [0; 0x80];
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static MESSAGE_TABLE: AtomicUsize = AtomicUsize::new(0);
static DIPLOMATIC_TABLE: AtomicUsize = AtomicUsize::new(0);
/// Where to read the flags. Set each hour, and only in single player.
static GAME: Mutex<Option<(usize, Build)>> = Mutex::new(None);
static HOOK: Mutex<Option<(usize, Places)>> = Mutex::new(None);

fn places(build: &Build) -> Option<&'static Places> {
    PLACES.iter().find(|places| places.sha256 == build.sha256)
}

pub fn check_at(base: usize, places: &Places) -> Result<(), String> {
    if !stands(base, &places.add) {
        return Err("another program already changed the game's message function".into());
    }
    for (table, entry) in [
        (places.message_table, &places.message_entry),
        (places.diplomatic_table, &places.diplomatic_entry),
    ] {
        if read::<usize>(base + table) != Some(base + entry.rva) || !stands(base, entry) {
            return Err("the game's messages are not as expected".into());
        }
    }
    Ok(())
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    check_at(base, places(build).ok_or("this game version is not known")?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = places(build).ok_or("this game version is not known")?;
    unsafe { install_at(base, places) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    check_at(base, places)?;
    let function = base + places.add.rva;
    let rest = memory::trampoline(function, places.add_prologue).ok_or("no memory for the hook")?;
    ORIGINAL.store(rest, Ordering::SeqCst);
    MESSAGE_TABLE.store(base + places.message_table, Ordering::SeqCst);
    DIPLOMATIC_TABLE.store(base + places.diplomatic_table, Ordering::SeqCst);
    let mut hook = HOOK.lock().map_err(|_| "internal lock")?;
    if !unsafe { memory::redirect(function, places.add_prologue, detour as Add as usize) } {
        return Err("the message function could not be hooked".into());
    }
    *hook = Some((function, *places));
    drop(hook);
    crate::log::line("hook: add message");
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut game) = GAME.lock() {
        *game = None;
    }
    if let Ok(mut hook) = HOOK.lock()
        && let Some((function, _)) = hook.take()
    {
        unsafe { memory::restore(function) };
    }
}

fn hidden(message: usize) -> bool {
    let wish = wish();
    if wish == 0 {
        return false;
    }
    let table = read::<usize>(message).unwrap_or(0);
    let diplomatic = table == DIPLOMATIC_TABLE.load(Ordering::SeqCst);
    (wish & ALL != 0 && (diplomatic || table == MESSAGE_TABLE.load(Ordering::SeqCst)))
        || (wish & DIPLOMATIC != 0 && diplomatic)
}

unsafe extern "system" fn detour(handler: usize, message: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Add>(ORIGINAL.load(Ordering::SeqCst)) };
    let handler = if hidden(message) { SWITCHED_OFF.as_ptr() as usize } else { handler };
    unsafe { original(handler, message, c, d) }
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if let Ok(mut game) = GAME.lock() {
        *game = single_player.then_some((base, *build));
    }
}

fn wish() -> u8 {
    let Some((base, build)) = GAME.lock().ok().and_then(|game| *game) else { return 0 };
    // Calls can arrive between sessions, before the next hourly callback.
    if !hour::is_single_player() {
        return 0;
    }
    let mut wish = 0;
    for flag in flags::global(base, &build) {
        let is = |name: &str| {
            flag.name.strip_prefix(name).is_some_and(|end| end.is_empty() || end.starts_with('_'))
        };
        if is("hse_messages_hidden") {
            wish |= ALL;
        } else if is("hse_diplomatic_messages_hidden") {
            wish |= DIPLOMATIC;
        }
    }
    wish
}
