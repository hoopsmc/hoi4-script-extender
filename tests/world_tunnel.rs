//! A global flag joins two provinces of a stand-in that are no neighbours.
#![cfg(all(windows, feature = "general"))]

mod world_stand;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winmm::{memory, tunnel};
use world_stand::*;

static ADDED: AtomicUsize = AtomicUsize::new(0);

/// As the game's function, for a list with room for two entries.
unsafe extern "system" fn append(map: usize, entry: *const [u64; 6]) -> usize {
    let list = memory::read::<usize>(map + 0x70).unwrap();
    let count = memory::read::<i32>(map + 0x7c).unwrap();
    let entry = unsafe { *entry };
    assert_eq!(entry[0], 0);
    assert_eq!(entry[1] >> 32, 0, "through");
    assert_eq!(entry[4], u64::MAX);
    put(list + count as usize * 0x30, entry);
    put(map + 0x7c, count + 1);
    ADDED.fetch_add(1, SeqCst)
}

/// A map province with its number and one neighbour.
fn ground(number: i32, neighbour: i32) -> usize {
    let list = leak([0; 12]);
    put(list + 8, neighbour);
    let map = leak([0; 32]);
    put(map + 0x70, list);
    put(map + 0x7c, 1i32);
    put(map + 0xc4, number);
    map
}

#[test]
fn two_far_provinces_are_joined_and_the_way_closes_again() {
    let (first, second) = (ground(5, 7), ground(9, 8));
    let flags = Flags::new();
    let away = province(9, second);
    let world = World::new(&[(&flags, &[province(5, first), away])]);
    let places = tunnel::Places {
        sha256: world.build.sha256,
        append: at(append as *const c_void as usize),
    };
    unsafe { tunnel::install_at(0, &places).unwrap() };
    let way = |map: usize| {
        let list = memory::read::<usize>(map + 0x70).unwrap();
        let count = memory::read::<i32>(map + 0x7c).unwrap();
        let neighbour = memory::read::<i32>(list + 0x30 + 8).unwrap();
        (count, neighbour, memory::read::<u8>(list + 0x30 + 0x10).unwrap())
    };

    world.tick();
    assert_eq!(ADDED.load(SeqCst), 0, "no flag, nothing is touched");
    world.global.set(&["hse_way_9_5"]);
    put(first + 0x7c, -1i32);
    world.tick();
    assert_eq!(ADDED.load(SeqCst), 0, "a damaged list is never extended");
    put(first + 0x7c, 1i32);
    // Reaching the read limit on either side must refuse both appends.
    let second_list = memory::read::<usize>(second + 0x70).unwrap();
    let full = Box::leak(vec![0u64; 4097 * 6].into_boxed_slice()).as_mut_ptr() as usize;
    put(second + 0x70, full);
    put(second + 0x7c, 4096i32);
    world.tick();
    assert_eq!(ADDED.load(SeqCst), 0, "a full list cannot leave one end open");
    put(second + 0x70, second_list);
    put(second + 0x7c, 1i32);
    let old = memory::read::<usize>(first + 0x70).unwrap();
    put(old + 8, 9i32);
    world.tick();
    assert_eq!(ADDED.load(SeqCst), 0, "no change to a one-sided border");
    put(old + 8, 7i32);
    world.global.set(&["hse_border_closed_5_9", "hse_way_9_5"]);
    world.tick();
    assert_eq!(ADDED.load(SeqCst), 0, "closed wins even on the first request");
    world.global.set(&["hse_way_9_5"]);
    world.tick();
    world.tick();
    assert_eq!((way(first), way(second), ADDED.load(SeqCst)), ((2, 9, 0), (2, 5, 0), 2));
    world.global.set(&["hse_way_9_5", "hse_border_closed_9_5"]);
    world.tick();
    assert_eq!((way(first), way(second)), ((2, 9, 4), (2, 5, 4)), "closed wins");
    world.global.set(&[]);
    world.tick();
    assert_eq!((way(first), way(second)), ((2, 9, 4), (2, 5, 4)), "closed, not taken out");
    world.global.set(&["hse_way_5_9"]);
    world.tick();
    assert_eq!((way(first), ADDED.load(SeqCst)), ((2, 9, 0), 2), "open again");
    world.share();
    world.tick();
    assert_eq!((way(first), way(second)), ((2, 9, 4), (2, 5, 4)), "closed in a shared game after it");
    let replaced = ground(9, 5);
    put(away + 0xb8, replaced);
    world.tick();
    let native = memory::read::<usize>(replaced + 0x70).unwrap();
    assert_eq!(memory::read::<u8>(native + 0x10), Some(0), "a new map owns its own borders");
}
