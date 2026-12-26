//! Global flags close and open a border in a stand-in for the game's lists of neighbours.
#![cfg(all(windows, feature = "general"))]

mod world_stand;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winmm::build_table::{Build, Map};
use winmm::{border, memory};
use world_stand::*;

static REFRESHED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn refresh(_: usize, _: usize) -> usize {
    REFRESHED.fetch_add(1, SeqCst)
}

/// A map province with one neighbour and the kind of the border to it.
fn ground(neighbour: i32, kind: u8) -> (usize, usize) {
    let list = leak([0; 6]);
    put(list + 8, neighbour);
    put(list + 0x10, kind);
    let map = leak([0; 32]);
    put(map + 0x70, list);
    put(map + 0x7c, 1i32);
    (map, list + 0x10)
}

#[test]
fn a_border_closes_and_opens_in_both_directions_and_comes_back() {
    let (first, to_second) = ground(9, 0);
    let (second, to_first) = ground(5, 0);
    let flags = Flags::new();
    let world = World::new(&[(&flags, &[province(5, first), province(9, second)])]);
    let build = Build {
        map: Map {
            refresh_inlined: false,
            refresh_province: at(refresh as *const c_void as usize),
            map_drawer: leak([1]),
            ..world.build.map
        },
        ..world.build
    };
    let places = border::Places {
        sha256: build.sha256,
        find: at(refresh as *const c_void as usize),
        attack: at(refresh as *const c_void as usize),
    };
    // The tick runs with the first build, so the border module must see the stand-in's refresh.
    unsafe { winmm::hour::uninstall() };
    unsafe { winmm::hour::install(0, &build).unwrap() };
    unsafe { border::install_at(0, &build, &places).unwrap() };
    let kinds = || (memory::read::<u8>(to_second).unwrap(), memory::read::<u8>(to_first).unwrap());

    world.tick();
    assert_eq!((kinds(), REFRESHED.load(SeqCst)), ((0, 0), 0));
    world.global.set(&["hse_border_closed_9_5", "hse_border_open_5_9", "hse_border_closed_5_77"]);
    world.tick();
    assert_eq!((kinds(), REFRESHED.load(SeqCst)), ((4, 4), 2), "closed wins");
    world.tick();
    assert_eq!(REFRESHED.load(SeqCst), 2, "nothing is done twice");
    world.global.set(&[]);
    world.tick();
    assert_eq!((kinds(), REFRESHED.load(SeqCst)), ((0, 0), 4), "the map's border is back");

    // A border that the map itself closes.
    put(to_second, 4u8);
    put(to_first, 4u8);
    world.global.set(&["hse_border_open_5_9"]);
    world.tick();
    assert_eq!(kinds(), (0, 0));
    world.global.set(&[]);
    world.tick();
    assert_eq!(kinds(), (4, 4));

    world.global.set(&["hse_border_open_5_9"]);
    world.tick();
    assert_eq!(kinds(), (0, 0));
    // A tunnel can move one list. A game change at the other end must
    // stand without erasing the original kind for this end.
    let relocated = leak(memory::read::<[usize; 6]>(to_second - 0x10).unwrap());
    put(first + 0x70, relocated);
    put(to_first, 1u8);
    world.global.set(&[]);
    world.tick();
    assert_eq!(memory::read::<u8>(relocated + 0x10), Some(4));
    assert_eq!(kinds(), (0, 1), "old list and changed reverse kind left alone");
    // Inline builds still change both directions and restore them on sharing.
    let mut inline = build;
    inline.map.refresh_inlined = true;
    let before = REFRESHED.load(SeqCst);
    unsafe {
        border::uninstall();
        winmm::hour::uninstall();
        winmm::hour::install(0, &inline).unwrap();
        border::install_at(0, &inline, &places).unwrap();
    }
    put(first + 0x70, to_second - 0x10);
    put(to_second, 4u8);
    put(to_first, 4u8);
    world.global.set(&["hse_border_open_5_9"]);
    world.tick();
    assert_eq!(kinds(), (0, 0));
    world.share();
    world.tick();
    assert_eq!(kinds(), (4, 4), "a shared game after it has the map's own border");
    put(to_second, 1u8);
    put(to_first, 1u8);
    world.tick();
    assert_eq!(kinds(), (1, 1), "the game's later changes stand");
    assert_eq!(REFRESHED.load(SeqCst), before, "no call to the inline site");
}
