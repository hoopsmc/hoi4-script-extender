//! Script flags: how a mod speaks to the extender. It belongs to the core.
//!
//! A flag is ordinary script, is kept in saves and means nothing without the extender. Its value can
//! carry a number: `set_global_flag = { flag = hse_example value = 5 }`.

use crate::build_table::Build;
use crate::memory::{read, read_into};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

const WIDE: usize = 0x30;
const COMPACT: usize = 0x18;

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
    collect(base, build, store, false)
}

/// Only orders with an end date. The game saves the signed days remaining,
/// decrements them and removes the entry at zero. Never invent our own clock.
pub fn timed(base: usize, build: &Build) -> Vec<Flag> {
    collect(base, build, global_store(base, build), true)
}

fn collect(base: usize, build: &Build, store: usize, timed_only: bool) -> Vec<Flag> {
    let mut found = Vec::new();
    let entries = Store::new(build, store).entries();
    if entries.len() == 0 { return found; }
    let Ok(mut names) = NAMES.lock() else { return found };
    let names = names.get_or_insert_default();
    for entry in entries {
        if timed_only && entry.days <= 0 {
            continue;
        }
        let token = entry.token;
        let name = names.entry(token).or_insert_with(|| {
            unsafe { text_of(base, build, token) }
                .filter(|name| name.starts_with("hse_"))
                .map(Arc::from)
        });
        if let Some(name) = name {
            found.push(Flag { token, name: name.clone(), value: entry.value });
        }
    }
    found
}

/// The vector header is unchanged. bb4c has shorter records and moves
/// the timestamp, value and remaining days. All readers share this layout.
#[derive(Clone, Copy)]
pub(crate) struct Store {
    address: usize,
    stride: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub token: i32,
    pub stamp: i32,
    pub value: i16,
    pub days: i16,
}

impl Store {
    pub(crate) fn new(build: &Build, address: usize) -> Self {
        let stride = match (build.flag_stride, build.flag_value) {
            (WIDE, 0x28) => WIDE,
            (COMPACT, 0x14) => COMPACT,
            _ => 0,
        };
        Self { address, stride }
    }

    #[cfg(test)]
    pub(crate) fn wide(address: usize) -> Self {
        Self { address, stride: WIDE }
    }

    fn snapshot(self) -> Option<Vec<u8>> {
        let mut head = [0u64; 3];
        if self.address == 0 || self.stride == 0 || !read_into(self.address, &mut head) {
            return None;
        }
        let count = (head[2] >> 32) as i32;
        if !(1..=100_000).contains(&count) || head[1] == 0 {
            return None;
        }
        let mut bytes = vec![0u8; count as usize * self.stride];
        read_into(head[1] as usize, &mut bytes).then_some(bytes)
    }

    pub(crate) fn entries(self) -> impl ExactSizeIterator<Item = Entry> {
        let bytes = self.snapshot().unwrap_or_default();
        let stride = self.stride;
        let (stamp, value) = if stride == COMPACT { (0x10, 0x14) } else { (0x18, 0x28) };
        let count = bytes.len().checked_div(stride).unwrap_or(0);
        (0..count).map(move |i| {
            let row = &bytes[i * stride..][..stride];
            Entry {
                token: i32::from_le_bytes(row[8..12].try_into().unwrap()),
                stamp: i32::from_le_bytes(row[stamp..stamp + 4].try_into().unwrap()),
                value: i16::from_le_bytes([row[value], row[value + 1]]),
                days: i16::from_le_bytes([row[value + 2], row[value + 3]]),
            }
        })
    }
}

/// A scene can select an ordinary mod flag or sort its stops by flag value.
#[cfg(feature = "scene")]
pub(crate) fn tokens(build: &Build, store: usize) -> impl Iterator<Item=(i32,i16)> {
    Store::new(build, store).entries().map(|e| (e.token, e.value))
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build_table::BUILDS;

    #[test]
    fn both_flag_layouts_keep_adjacent_records_distinct() {
        for (size, stamp, value) in [(48, 24, 40), (24, 16, 20)] {
            let build = Build { flag_stride: size, flag_value: value, ..BUILDS[0] };
            let mut rows = vec![0xabu8; 3 * size];
            for (i, row) in rows.chunks_mut(size).enumerate() {
                row[8..12].copy_from_slice(&(7 + i as i32).to_le_bytes());
                row[stamp..stamp + 4].copy_from_slice(&(45000000 + i as i32).to_le_bytes());
                row[value..value + 2].copy_from_slice(&[-3i16, 5, 107][i].to_le_bytes());
                row[value + 2..value + 4].copy_from_slice(&[0i16, 9, 2][i].to_le_bytes());
            }
            let header = [0u64, rows.as_ptr() as u64, 3 << 32];
            let address = header.as_ptr() as usize;
            let entries = Store::new(&build, address).entries().collect::<Vec<_>>();
            assert_eq!(entries, [
                Entry { token: 7, stamp: 45000000, value: -3, days: 0 },
                Entry { token: 8, stamp: 45000001, value: 5, days: 9 },
                Entry { token: 9, stamp: 45000002, value: 107, days: 2 },
            ]);
            #[cfg(feature = "scene")]
            assert_eq!(tokens(&build, address).collect::<Vec<_>>(), [(7, -3), (8, 5), (9, 107)]);
            let unknown = Build { flag_stride: 0, ..build };
            assert_eq!(Store::new(&unknown, address).entries().len(), 0);
        }
    }
}
