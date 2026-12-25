//! A small stand-in for the game's flag stores and text, shared by the tests of the rules modules.
#![allow(dead_code)]

use std::sync::Mutex;
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use winmm::build_table::Code;
use winmm::memory;

/// Names by token, as the game keeps them: one text object each.
static TEXTS: Mutex<Vec<(i32, usize)>> = Mutex::new(Vec::new());
static NEXT: AtomicI32 = AtomicI32::new(1000);
pub static CLEARED: Mutex<Vec<(usize, i32)>> = Mutex::new(Vec::new());

pub unsafe extern "system" fn text_of_token(token: i32) -> usize {
    TEXTS.lock().unwrap().iter().find(|(known, _)| *known == token).map_or(0, |(_, text)| *text)
}

pub unsafe extern "system" fn flag_clear(store: usize, token: i32) {
    CLEARED.lock().unwrap().push((store, token));
    let data = memory::read::<usize>(store + 8).unwrap();
    let count = memory::read::<i32>(store + 20).unwrap() as usize;
    let entry = |i: usize| (data + 0x30 * i) as *mut [u8; 0x30];
    for i in 0..count {
        if memory::read::<i32>(data + 0x30 * i + 8) == Some(token) {
            unsafe {
                entry(i).write(entry(count - 1).read());
                ((store + 20) as *mut i32).write(count as i32 - 1);
            }
            return;
        }
    }
}

pub fn at(function: usize) -> Code {
    Code::of(function, memory::read(function).unwrap())
}

pub fn leak<const N: usize>(words: [usize; N]) -> usize {
    Box::leak(Box::new(words)).as_ptr() as usize
}

pub fn block(size: usize) -> usize {
    Box::leak(vec![0u64; size / 8].into_boxed_slice()).as_mut_ptr() as usize
}

pub unsafe fn put<T>(address: usize, value: T) {
    unsafe { (address as *mut T).write_unaligned(value) };
}

/// A flag store of the game with these flags and values.
pub fn store(flags: &[(&str, i16)]) -> usize {
    let data = block(0x30 * flags.len().max(1));
    for (i, (name, value)) in flags.iter().enumerate() {
        let token = NEXT.fetch_add(1, SeqCst);
        let bytes: &'static [u8] = Box::leak(name.as_bytes().to_vec().into_boxed_slice());
        let text = block(32);
        unsafe {
            if bytes.len() > 15 {
                put(text, bytes.as_ptr() as usize);
                put(text + 24, bytes.len());
            } else {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), text as *mut u8, bytes.len());
                put(text + 24, 15usize);
            }
            put(text + 16, bytes.len());
            put(data + 0x30 * i + 8, token);
            put(data + 0x30 * i + 0x28, *value);
        }
        TEXTS.lock().unwrap().push((token, text));
    }
    let store = block(24);
    unsafe {
        put(store + 8, data);
        put(store + 20, flags.len() as i32);
    }
    store
}
