//! State flags change a small stand-in for the game's map, and clearing them brings it back.
#![cfg(all(windows, feature = "general"))]

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winmm::build_table::{BUILDS, Build, Code, Map};
use winmm::{hour, map, memory};

const NAMES: [&str; 8] =
    ["", "hse_closed", "hse_open", "hse_terrain_marsh", "ocean", "marsh", "lakes", "hse_terrain_ocean"];
static DATABASE: AtomicUsize = AtomicUsize::new(0);
static REFRESHED: AtomicUsize = AtomicUsize::new(0);
static SUPPLIED: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn hourly(_: usize, _: usize, _: usize, _: usize) -> usize {
    0
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}
unsafe extern "system" fn token_of(out: *mut i32, text: *const (*const u8, usize)) -> *mut i32 {
    unsafe {
        let (at, length) = *text;
        let name = std::str::from_utf8(std::slice::from_raw_parts(at, length)).unwrap();
        *out = NAMES.iter().position(|known| *known == name).unwrap_or(0) as i32;
    }
    out
}
unsafe extern "system" fn text_of(token: i32) -> usize {
    let name = NAMES[token as usize];
    let start = name.as_ptr() as usize;
    if name.len() > 15 {
        return leak([start, 0, name.len(), name.len()]);
    }
    let mut inside = [0u8; 16];
    inside[..name.len()].copy_from_slice(name.as_bytes());
    let [a, b]: [usize; 2] = unsafe { std::mem::transmute(inside) };
    leak([a, b, name.len(), 15])
}
unsafe extern "system" fn database() -> usize {
    DATABASE.load(SeqCst)
}
unsafe extern "system" fn refresh(_: usize, _: usize) -> usize {
    REFRESHED.fetch_add(1, SeqCst)
}
unsafe extern "system" fn supply(_: usize, province: usize) -> usize {
    SUPPLIED.store(province, SeqCst);
    0
}

fn leak<const N: usize>(words: [usize; N]) -> usize {
    Box::leak(Box::new(words)).as_mut_ptr() as usize
}
fn put<T>(address: usize, value: T) {
    unsafe { (address as *mut T).write_unaligned(value) };
}
fn at(function: usize) -> Code {
    Code::of(function, memory::read(function).unwrap())
}
/// A terrain with its name number and its mask.
fn terrain(token: i32, mask: u32) -> usize {
    let terrain = leak([0; 24]);
    put(terrain + BUILDS[0].map.terrain_token, token);
    put(terrain + BUILDS[0].map.terrain_valid, 1u8);
    put(terrain + BUILDS[0].map.terrain_mask, mask);
    terrain
}

#[test]
fn flags_close_open_and_change_a_state_and_the_old_map_comes_back() {
    let layout = BUILDS[0].map;
    let (plains, marsh) = (terrain(99, 1), terrain(5, 4));
    let all = leak([plains, terrain(4, 2 | 8), terrain(6, 2 | 16), marsh]);
    let types = leak([0; 16]);
    put(types + 0x40, all);
    put(types + 0x4c, 4i32);
    DATABASE.store(types, SeqCst);

    let ground = leak([0; 32]);
    put(ground + layout.map_terrain, plains);
    let province = leak([0; 64]);
    put(province + layout.province_id, 6487i32);
    put(province + layout.province_map, ground);
    let definition = leak([0; 64]);
    let entries = leak([0; 12]);
    let flags = leak([0, entries, 0]);
    let state = leak([0; 400]);
    put(state + layout.state_provinces, leak([province]));
    put(state + layout.state_province_count, 1i32);
    put(state + layout.state_definition, definition);
    put(state + layout.state_flags, flags);
    let set = |tokens: &[i32]| {
        for (i, token) in tokens.iter().enumerate() {
            put(entries + i * 0x30 + 8, *token);
        }
        put(flags + 0x14, tokens.len() as i32);
    };

    let table = leak([0, 0, 0, supply as *const c_void as usize]);
    let game = leak([0; 200]);
    put(game + layout.states, leak([0, state]));
    put(game + layout.state_count, 2i32);
    put(game + layout.supply, leak([table]));

    let single = leak([0]);
    let mut screens = [0; BUILDS[0].session_slot + 1];
    screens[BUILDS[0].session_slot] = session as *const c_void as usize;
    let screens = leak(screens);
    let screen = leak([screens, leak([0, 0, 0, 0, 0, 0, 0, 0, leak([single])])]);
    let slot = leak([hourly as *const c_void as usize]);
    let build = Build {
        hourly_slot: slot,
        hourly: at(hourly as *const c_void as usize),
        in_game_screen: leak([screen]),
        in_game_screen_table: screens,
        get_session: at(session as *const () as usize),
        single_player_server_table: single,
        token_of_text: at(token_of as *const c_void as usize),
        text_of_token: at(text_of as *const c_void as usize),
        game_state: leak([game]),
        map: Map {
            definition_impassable: 0x15c,
            supply_notify_slot: 3,
            state_impassable: at(session as *const c_void as usize),
            terrain_database: at(database as *const c_void as usize),
            refresh_inlined: false,
            refresh_province: at(refresh as *const c_void as usize),
            map_drawer: leak([1]),
            ..layout
        },
        session_server: 0x40,
        flag_stride: 0x30,
        flag_value: 0x28,
        ..BUILDS[0]
    };
    unsafe { hour::install(0, &build).unwrap() };
    unsafe { map::install(0, &build).unwrap() };
    let tick = || {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { hourly(0, 0, 0, 0) };
        (
            memory::read::<u8>(definition + build.map.definition_impassable).unwrap(),
            memory::read::<usize>(ground + layout.map_terrain).unwrap(),
        )
    };

    assert_eq!(tick(), (0, plains), "no flag, no change");
    set(&[1, 3]);
    assert_eq!(tick(), (1, marsh), "closed and marsh");
    assert_eq!(memory::read::<u32>(state + layout.state_terrain_mask), Some(4));
    assert_eq!(SUPPLIED.load(SeqCst), 6487);
    assert_eq!(REFRESHED.load(SeqCst), 1);
    tick();
    assert_eq!(REFRESHED.load(SeqCst), 1, "nothing is done twice");
    set(&[7]);
    assert_eq!(tick(), (0, plains), "water is refused, the old map is back");

    // A state that the map itself closes.
    let barrier = leak([0; 64]);
    put(barrier + build.map.definition_impassable, 1u8);
    put(state + layout.state_definition, barrier);
    let closed = || memory::read::<u8>(barrier + build.map.definition_impassable).unwrap();
    set(&[2]);
    tick();
    assert_eq!(closed(), 0, "a state the map closes can be opened");
    set(&[]);
    tick();
    assert_eq!(closed(), 1, "and closes again");

    // Count calls to a valid stand-in so an accidental inline call fails safely.
    let mut inline = build;
    inline.map.refresh_inlined = true;
    inline.map.definition_impassable = 0x14c;
    inline.map.states = 0x288;
    inline.map.state_count = 0x294;
    inline.map.supply = 0x398;
    let new_game = leak([0; 200]);
    put(new_game + inline.map.states, leak([0, state]));
    put(new_game + inline.map.state_count, 2i32);
    put(new_game + inline.map.supply, leak([table]));
    inline.game_state = leak([new_game]);
    unsafe {
        map::uninstall();
        hour::uninstall();
        hour::install(0, &inline).unwrap();
        map::install(0, &inline).unwrap();
    }
    let before = REFRESHED.load(SeqCst);
    SUPPLIED.store(0, SeqCst);
    set(&[1, 3]);
    tick();
    assert_eq!(memory::read::<u8>(barrier + 0x14c), Some(1));
    assert_eq!(SUPPLIED.load(SeqCst), 6487, "terrain still notifies supply");
    set(&[]);
    tick();
    assert_eq!(memory::read::<u8>(barrier + 0x14c), Some(0));
    assert_eq!(closed(), 1, "the old offset is untouched");
    assert_eq!(REFRESHED.load(SeqCst), before, "no call to the inline site");
}
