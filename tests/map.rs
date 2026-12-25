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
    put(terrain + 8, token);
    put(terrain + 0x10, 1u8);
    put(terrain + 0x8c, mask);
    terrain
}

#[test]
fn flags_close_open_and_change_a_state_and_the_old_map_comes_back() {
    let (plains, marsh) = (terrain(99, 1), terrain(5, 4));
    let all = leak([plains, terrain(4, 2 | 8), terrain(6, 2 | 16), marsh]);
    let types = leak([0; 16]);
    put(types + 0x40, all);
    put(types + 0x4c, 4i32);
    DATABASE.store(types, SeqCst);

    let ground = leak([0; 32]);
    put(ground + 0xa8, plains);
    let province = leak([0; 64]);
    put(province + 0xa4, 6487i32);
    put(province + 0xb8, ground);
    let definition = leak([0; 64]);
    let entries = leak([0; 12]);
    let flags = leak([0, entries, 0]);
    let state = leak([0; 400]);
    put(state + 0x18, leak([province]));
    put(state + 0x24, 1i32);
    put(state + 0x30, definition);
    put(state + 0x540, flags);
    let set = |tokens: &[i32]| {
        for (i, token) in tokens.iter().enumerate() {
            put(entries + i * 0x30 + 8, *token);
        }
        put(flags + 0x14, tokens.len() as i32);
    };

    let table = leak([0, 0, 0, supply as *const c_void as usize]);
    let game = leak([0; 200]);
    put(game + 0x2c8, leak([0, state]));
    put(game + 0x2d4, 2i32);
    put(game + 0x3d8, leak([table]));

    let single = leak([0]);
    let mut screens = [0; 18];
    screens[17] = session as *const c_void as usize;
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
            state_impassable: at(session as *const c_void as usize),
            terrain_database: at(database as *const c_void as usize),
            refresh_province: at(refresh as *const c_void as usize),
            map_drawer: leak([1]),
            ..BUILDS[0].map
        },
        ..BUILDS[0]
    };
    unsafe { hour::install(0, &build).unwrap() };
    unsafe { map::install(0, &build).unwrap() };
    let tick = || {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { hourly(0, 0, 0, 0) };
        (
            memory::read::<u8>(definition + 0x15c).unwrap(),
            memory::read::<usize>(ground + 0xa8).unwrap(),
        )
    };

    assert_eq!(tick(), (0, plains), "no flag, no change");
    set(&[1, 3]);
    assert_eq!(tick(), (1, marsh), "closed and marsh");
    assert_eq!(memory::read::<u32>(state + 0x860), Some(4));
    assert_eq!(SUPPLIED.load(SeqCst), 6487);
    assert_eq!(REFRESHED.load(SeqCst), 1);
    tick();
    assert_eq!(REFRESHED.load(SeqCst), 1, "nothing is done twice");
    set(&[7]);
    assert_eq!(tick(), (0, plains), "water is refused, the old map is back");

    // A state that the map itself closes.
    let barrier = leak([0; 64]);
    put(barrier + 0x15c, 1u8);
    put(state + 0x30, barrier);
    let closed = || memory::read::<u8>(barrier + 0x15c).unwrap();
    set(&[2]);
    tick();
    assert_eq!(closed(), 0, "a state the map closes can be opened");
    set(&[]);
    tick();
    assert_eq!(closed(), 1, "and closes again");
}
