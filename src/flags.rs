//! Script flags: how a mod speaks to the extender. It belongs to the core.
//!
//! A flag is ordinary script, is kept in saves and means nothing without the extender. Its value can
//! carry a number: `set_global_flag = { flag = hse_example value = 5 }`.

use crate::build_table::Build;
use crate::memory::{read, read_into};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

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
    let (stride, value_offset) = (build.flag_stride, build.flag_value);
    if !matches!((stride, value_offset), (0x18, 0x14) | (0x30, 0x28)) {
        return found;
    }
    // Two pointers and two counts, read together. A thousand stores are read each hour.
    let mut head = [0u64; 3];
    if store == 0 || !read_into(store, &mut head) {
        return found;
    }
    let count = (head[2] >> 32) as i32;
    if !(1..=100_000).contains(&count) {
        return found;
    }
    let mut entries = vec![0u8; stride * count as usize];
    if head[1] == 0 || !read_into(head[1] as usize, &mut entries) {
        return found;
    }
    let Ok(mut names) = NAMES.lock() else { return found };
    let names = names.get_or_insert_default();
    for entry in entries.chunks_exact(stride) {
        let token = i32::from_le_bytes([entry[8], entry[9], entry[10], entry[11]]);
        let name = names.entry(token).or_insert_with(|| {
            unsafe { text_of(base, build, token) }
                .filter(|name| name.starts_with("hse_"))
                .map(Arc::from)
        });
        if let Some(name) = name {
            let value = i16::from_le_bytes([entry[value_offset], entry[value_offset + 1]]);
            found.push(Flag { token, name: name.clone(), value });
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_table::BUILDS;

    #[test]
    fn adjacent_flags_use_their_own_signed_values() {
        for (stride, offset) in [(0x18, 0x14), (0x30, 0x28)] {
            let build = Build { flag_stride: stride, flag_value: offset, ..BUILDS[0] };
            let mut rows = vec![0xabu8; 3 * stride];
            let mut names: HashMap<i32, Option<Arc<str>>> = HashMap::new();
            for (i, row) in rows.chunks_exact_mut(stride).enumerate() {
                let token = 497_000 + i as i32;
                names.insert(token, Some(Arc::from(format!("hse_check_{i}"))));
                row[8..12].copy_from_slice(&token.to_le_bytes());
                row[offset..offset+2].copy_from_slice(&[-3i16, 5, 107][i].to_le_bytes());
            }
            let header = [0u64, rows.as_ptr() as u64, 3 << 32];
            NAMES.lock().unwrap().get_or_insert_default().extend(names);
            let got = ours(0, &build, header.as_ptr() as usize);
            assert_eq!(got.iter().map(|f| f.value).collect::<Vec<_>>(), [-3, 5, 107]);
            assert_eq!(got.iter().map(|f| f.name.as_ref()).collect::<Vec<_>>(),
                       ["hse_check_0", "hse_check_1", "hse_check_2"]);
            NAMES.lock().unwrap().as_mut().unwrap().retain(|k, _| !(497_000..497_003).contains(k));
        }
    }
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
