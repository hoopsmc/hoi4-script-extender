//! Script flags: how a mod speaks to the extender. It belongs to the core.
//!
//! A flag is ordinary script, is kept in saves and means nothing without the extender. Its value can
//! carry a number: `set_global_flag = { flag = hse_example value = 5 }`.

use crate::build_table::Build;
use crate::memory::{read, read_into};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const SIZE: usize = 0x30;

type TokenOfText = unsafe extern "system" fn(*mut i32, *const (*const u8, usize)) -> *mut i32;
type TextOfToken = unsafe extern "system" fn(i32) -> usize;
type Clear = unsafe extern "system" fn(usize, i32);

#[derive(Clone, Debug)]
pub struct Flag {
    pub token: i32,
    /// Always begins with `hse_`.
    pub name: Arc<str>,
    pub value: i16,
}

/// Names by number. The game keeps the numbers while the program runs. `None`: not for us.
static NAMES: Mutex<Option<HashMap<i32, Option<Arc<str>>>>> = Mutex::new(None);

/// The flags for the extender in one of the game's flag stores. `store` is its address or 0.
pub fn ours(base: usize, build: &Build, store: usize) -> Vec<Flag> {
    let mut found = Vec::new();
    // Two pointers and two counts, read together. A thousand stores are read each hour.
    let mut head = [0u64; 3];
    if store == 0 || !read_into(store, &mut head) {
        return found;
    }
    let count = (head[2] >> 32) as i32;
    if !(1..=100_000).contains(&count) {
        return found;
    }
    let mut entries = vec![[0u8; SIZE]; count as usize];
    if !read_into(head[1] as usize, &mut entries) {
        return found;
    }
    let Ok(mut names) = NAMES.lock() else { return found };
    let names = names.get_or_insert_default();
    for entry in entries {
        let token = i32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
        let name = names.entry(token).or_insert_with(|| {
            unsafe { text_of(base, build, token) }
                .filter(|name| name.starts_with("hse_"))
                .map(Arc::from)
        });
        if let Some(name) = name {
            let value = i16::from_le_bytes([entry[0x28], entry[0x29]]);
            found.push(Flag { token, name: name.clone(), value });
        }
    }
    found
}

/// The global flags for the extender.
pub fn global(base: usize, build: &Build) -> Vec<Flag> {
    ours(base, build, global_store(base, build))
}

pub fn global_store(base: usize, build: &Build) -> usize {
    let game = read::<usize>(base + build.game_state).filter(|&game| game != 0);
    game.and_then(|game| read::<usize>(game + build.global_flags)).unwrap_or(0)
}

/// Takes a flag away again, for orders that are carried out once.
///
/// # Safety
/// Only on the game's own thread, as in the moment after an hour.
pub unsafe fn clear(base: usize, build: &Build, store: usize, token: i32) {
    if store != 0 {
        unsafe { std::mem::transmute::<usize, Clear>(base + build.flag_clear.rva)(store, token) };
    }
}

/// The game's number for a name.
///
/// # Safety
/// As [`clear`].
pub unsafe fn token_of(base: usize, build: &Build, name: &str) -> i32 {
    let mut token = 0;
    let function =
        unsafe { std::mem::transmute::<usize, TokenOfText>(base + build.token_of_text.rva) };
    unsafe { function(&mut token, &(name.as_ptr(), name.len())) };
    token
}

/// The name for one of the game's numbers.
///
/// # Safety
/// As [`clear`].
pub unsafe fn text_of(base: usize, build: &Build, token: i32) -> Option<String> {
    let function =
        unsafe { std::mem::transmute::<usize, TextOfToken>(base + build.text_of_token.rva) };
    text(unsafe { function(token) })
}

/// The game's text object: short texts stand inside it, longer ones elsewhere.
pub fn text(object: usize) -> Option<String> {
    let length = read::<usize>(object + 16).filter(|&length| length < 256)?;
    let at = if read::<usize>(object + 24)? > 15 { read::<usize>(object)? } else { object };
    let mut bytes = vec![0u8; length];
    if length > 0 && !read_into(at, &mut bytes) {
        return None;
    }
    String::from_utf8(bytes).ok()
}
