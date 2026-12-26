//! A small stand-in for the game, shared by the tests of the world group: an hourly tick, a
//! single-player session, flags and states with provinces.
#![allow(dead_code)]

use std::ffi::c_void;
use std::sync::Mutex;
use winmm::build_table::{BUILDS, Build, Code};
use winmm::{hour, memory};

pub static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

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
        *out = number(name);
    }
    out
}
unsafe extern "system" fn text_of(token: i32) -> usize {
    let name = NAMES.lock().unwrap()[token as usize - 1];
    let start = name.as_ptr() as usize;
    if name.len() > 15 {
        return leak([start, 0, name.len(), name.len()]);
    }
    let mut inside = [0u8; 16];
    inside[..name.len()].copy_from_slice(name.as_bytes());
    let [a, b]: [usize; 2] = unsafe { std::mem::transmute(inside) };
    leak([a, b, name.len(), 15])
}

pub fn number(name: &str) -> i32 {
    let mut names = NAMES.lock().unwrap();
    let at = names.iter().position(|known| *known == name).unwrap_or_else(|| {
        names.push(name.to_owned().leak());
        names.len() - 1
    });
    at as i32 + 1
}
pub fn leak<const N: usize>(words: [usize; N]) -> usize {
    Box::leak(Box::new(words)).as_mut_ptr() as usize
}
pub fn put<T>(address: usize, value: T) {
    unsafe { (address as *mut T).write_unaligned(value) };
}
pub fn at(function: usize) -> Code {
    Code::of(function, memory::read(function).unwrap())
}

/// A flag store and the way to fill it.
pub struct Flags {
    pub store: usize,
    entries: usize,
}

impl Flags {
    pub fn new() -> Self {
        let entries = leak([0; 48]);
        Self { store: leak([0, entries, 0]), entries }
    }
    pub fn set(&self, names: &[&str]) {
        for (i, name) in names.iter().enumerate() {
            put(self.entries + i * 0x30 + 8, number(name));
            put(self.entries + i * 0x30 + 0x28, 1i16);
        }
        put(self.store + 0x14, names.len() as i32);
    }
}

pub struct World {
    pub build: Build,
    pub game: usize,
    pub global: Flags,
    slot: usize,
}

impl World {
    /// A single-player campaign with these states, each with its flags and provinces.
    pub fn new(states: &[(&Flags, &[usize])]) -> Self {
        let layout = BUILDS[0];
        let mut list = [0usize; 8];
        for (i, (flags, provinces)) in states.iter().enumerate() {
            let state = leak([0; 300]);
            let mut all = [0usize; 8];
            all[..provinces.len()].copy_from_slice(provinces);
            put(state + layout.map.state_provinces, leak(all));
            put(state + layout.map.state_province_count, provinces.len() as i32);
            put(state + layout.map.state_flags, flags.store);
            list[i + 1] = state;
            for &province in *provinces {
                put(province + layout.province_state, state);
            }
        }
        let global = Flags::new();
        let game = leak([0; 200]);
        put(game + layout.map.states, leak(list));
        put(game + layout.map.state_count, states.len() as i32 + 1);
        put(game + layout.global_flags, global.store);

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
            session_server: 0x40,
            flag_stride: 0x30,
            flag_value: 0x28,
            ..layout
        };
        unsafe { hour::install(0, &build).unwrap() };
        Self { build, game, global, slot }
    }

    /// From now on the session is a shared game: its server is another one.
    pub fn share(&self) {
        let screen: usize = memory::read(self.build.in_game_screen).unwrap();
        let session: usize = memory::read(screen + 8).unwrap();
        put(session + self.build.session_server, leak([leak([0])]));
    }

    pub fn tick(&self) {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(self.slot).unwrap()) };
        unsafe { hourly(0, 0, 0, 0) };
    }
}

/// A game province with its number and its map province.
pub fn province(id: i32, ground: usize) -> usize {
    let province = leak([0; 64]);
    put(province + BUILDS[0].map.province_id, id);
    put(province + BUILDS[0].map.province_map, ground);
    province
}
