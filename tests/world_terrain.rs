//! A global flag changes the land of one province in a stand-in, also beside a state's change.
#![cfg(all(windows, feature = "general"))]

mod callback;
mod world_stand;

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winmm::build_table::{BUILDS, Build, Map};
use winmm::{map, memory, province_terrain};
use world_stand::*;

static DATABASE: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn database() -> usize {
    DATABASE.load(SeqCst)
}
unsafe extern "system" fn nothing(_: usize, _: usize) -> usize {
    0
}
unsafe extern "system" fn loaded(_: usize, _: usize, _: usize) -> u8 {
    1
}

fn terrain(name: &str, mask: u32) -> usize {
    let terrain = leak([0; 24]);
    put(terrain + BUILDS[0].map.terrain_token, number(name));
    put(terrain + BUILDS[0].map.terrain_valid, 1u8);
    put(terrain + BUILDS[0].map.terrain_mask, mask);
    terrain
}

#[test]
fn one_province_changes_and_keeps_its_wish_inside_a_changed_state() {
    let (plains, marsh, hills) = (terrain("plains", 1), terrain("marsh", 4), terrain("hills", 32));
    let water = [terrain("ocean", 2 | 8), terrain("lakes", 2 | 16)];
    let types = leak([0; 16]);
    let forest = terrain("forest", 64);
    let custom = terrain("marsh_forest", 128);
    put(types + 0x40, leak([0, water[0], water[1], marsh, hills, plains, forest, custom]));
    put(types + 0x4c, 7i32);
    DATABASE.store(types, SeqCst);
    let ground = || {
        let map = leak([0; 32]);
        put(map + BUILDS[0].map.map_terrain, plains);
        map
    };
    let (first, second, third) = (ground(), ground(), ground());
    put(third + BUILDS[0].map.map_terrain, hills);
    let flags = Flags::new();
    let world = World::new(&[(&flags, &[province(5, first), province(9, second), province(12, third)])]);
    let build = Build {
        map: Map {
            terrain_database: at(database as *const c_void as usize),
            state_impassable: at(database as *const c_void as usize),
            refresh_inlined: false,
            refresh_province: at(nothing as *const c_void as usize),
            map_drawer: leak([1]),
            ..world.build.map
        },
        ..world.build
    };
    let places = province_terrain::Places {
        sha256: build.sha256,
        database: build.map.terrain_database,
    };
    unsafe { winmm::hour::uninstall() };
    unsafe { winmm::hour::install(0, &build).unwrap() };
    let page = callback::entry(loaded as *const () as usize);
    unsafe { winmm::hour::watch_load(&at(page)).unwrap() };
    let load: unsafe extern "system" fn(usize, usize, usize) -> u8 = unsafe { std::mem::transmute(page) };
    let reload = || assert_eq!(unsafe { load(0, 0, 0) }, 1);
    unsafe { map::install(0, &build).unwrap() };
    unsafe { province_terrain::install_at(0, &places).unwrap() };
    let now = || {
        let read = |ground: usize| memory::read::<usize>(ground + BUILDS[0].map.map_terrain).unwrap();
        (read(first), read(second))
    };

    world.global.set(&["hse_terrain_5_hills", "hse_terrain_9_ocean"]);
    world.tick();
    assert_eq!(now(), (hills, plains), "water is refused");
    flags.set(&["hse_terrain_marsh"]);
    world.tick();
    world.tick();
    assert_eq!(now(), (hills, marsh), "the province keeps its wish");
    world.global.set(&[]);
    world.tick();
    world.tick();
    assert_eq!(now(), (marsh, marsh), "and takes the state's land");
    flags.set(&[]);
    world.tick();
    assert_eq!(now(), (plains, plains), "both layers give the original land back");

    for pair in [
        ["hse_terrain_5_marsh", "hse_terrain_5_hills"],
        ["hse_terrain_5_hills", "hse_terrain_5_marsh"],
    ] {
        world.global.set(&pair);
        world.tick();
        assert_eq!(now(), (plains, plains), "conflicting province flags have no winner");
    }
    world.global.set(&[]);
    for pair in [
        ["hse_terrain_marsh", "hse_terrain_hills"],
        ["hse_terrain_hills", "hse_terrain_marsh"],
    ] {
        flags.set(&pair);
        world.tick();
        assert_eq!(now(), (plains, plains), "conflicting state flags have no winner");
    }
    flags.set(&[]);

    // Load a map with forest, plains and hills. Start with both layers hiding the forest.
    const FILTER: &str = "hse_terrain_marsh_forest";
    put(first + BUILDS[0].map.map_terrain, forest);
    flags.set(&["hse_terrain_hills"]);
    world.global.set(&["hse_terrain_5_plains"]);
    reload();
    assert_eq!(now(), (plains, hills));
    flags.set(&[FILTER]);
    world.tick();
    assert_eq!(now(), (plains, plains), "province overrides still win");
    world.global.set(&[]);
    world.tick();
    world.tick();
    assert_eq!(now(), (marsh, plains), "use the original forest even on the next tick");
    assert_eq!(memory::read::<usize>(third + BUILDS[0].map.map_terrain), Some(hills));
    let state = winmm::world::states(0, &build)[0].1;
    let mask = || memory::read::<u32>(state + build.map.state_terrain_mask).unwrap();
    assert_eq!(mask(), 4 | 1 | 32);
    flags.set(&[]);
    reload();
    assert_eq!(now(), (forest, plains), "a clean campaign restores the map while paused");
    assert_eq!(mask(), 64 | 1 | 32);
    for pair in [[FILTER, "hse_terrain_marsh"], ["hse_terrain_marsh", FILTER]] {
        flags.set(&pair);
        world.tick();
        assert_eq!(now(), (forest, plains), "different state requests cancel in either order");
    }
    flags.set(&[FILTER]);
    put(types + 0x4c, 8i32);
    reload();
    assert_eq!(now(), (custom, custom), "an exact land category retains its meaning");
    put(types + 0x4c, 6i32);
    reload();
    assert_eq!(now(), (forest, plains), "missing forest must never flood the state");
    put(types + 0x4c, 7i32);
    reload();
    assert_eq!(now(), (marsh, plains));
    flags.set(&[]);
    world.tick();
    assert_eq!(now(), (forest, plains));

    let before = now();
    world.global.set(&["hse_terrain_5_marsh"]);
    flags.set(&["hse_terrain_marsh"]);
    world.tick();
    world.tick();
    assert_eq!(now(), (marsh, marsh));
    world.share();
    world.tick();
    world.tick();
    assert_eq!(now(), before, "a shared game after it has the map's own land");
}
