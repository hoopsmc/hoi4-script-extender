//! The module `battles` against a small stand-in for the game.
#![cfg(all(windows, feature = "general"))]

mod rules_common;

use rules_common::*;
use winmm::build_table::{BUILDS, Build};
use winmm::{battle_orders, hour, memory};

unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    a
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}
unsafe extern "system" fn entry() {}

/// One of the game's lists: the data at `data`, the number at `count`.
unsafe fn list(owner: usize, data: usize, count: usize, entries: &[usize]) {
    let all = block(8 * entries.len().max(1));
    unsafe {
        for (i, &entry) in entries.iter().enumerate() {
            put(all + 8 * i, entry);
        }
        put(owner + data, all);
        put(owner + count, entries.len() as i32);
    }
}

#[test]
fn flags_change_the_divisions_of_running_battles_once() {
    let at_entry = at(entry as *const () as usize);
    let mut army = [0usize; 40];
    army[39] = at_entry.rva;
    let army = leak(army);
    let mut land_battle = [0usize; 25];
    land_battle[24] = at_entry.rva;
    let land_battle = leak(land_battle);
    let places = battle_orders::Places {
        army_table: army,
        army_entry: at_entry,
        battle_table: land_battle,
        battle_entry: at_entry,
        proofs: &[],
        ..battle_orders::PLACES[0]
    };

    let stats = block(0x300);
    unsafe {
        put(stats + 0x280, 1000i64);
        put(stats + 0x288, 500i64);
    }
    let division = |tag: i32| {
        let division = block(0x500);
        unsafe {
            put(division, army);
            put(division + 0x19c, tag);
            put(division + 0x138, stats);
            put(division + 0x3e0, 200i64);
            put(division + 0x3e8, 300i64);
        }
        division
    };
    // Own: one fighting, one at rest. Enemy: one at the front and one in reserve.
    let (mine, resting, theirs, reserve) = (division(1), division(1), division(2), division(2));
    let battle = block(0x80);
    let sides = [block(0x40), block(0x40)];
    unsafe {
        put(battle, land_battle);
        put(battle + 0x28, sides[0]);
        put(battle + 0x30, sides[1]);
        list(sides[0], 0x20, 0x2c, &[theirs]);
        list(sides[1], 0x20, 0x2c, &[mine]);
        for unit in [mine, theirs, reserve] {
            list(unit, 0x180, 0x18c, &[battle]);
        }
    }
    let country = |flags: usize, units: &[usize]| {
        let country = block(0x300);
        unsafe {
            put(country + 0x230, flags);
            list(country, 0x268, 0x274, units);
        }
        country
    };
    let orders = store(&[("hse_battle_strength", 50), ("hse_battle_organisation", -10)]);
    let me = country(orders, &[mine, resting]);
    let other = country(0, &[theirs, reserve]);
    let game = block(0x400);
    unsafe { list(game, 0x2d0, 0x2dc, &[me, other]) };

    let mut table = [0usize; BUILDS[0].session_slot + 1];
    table[BUILDS[0].session_slot] = session as *const () as usize;
    let table = leak(table);
    let server_table = leak([0usize]);
    let server = leak([server_table]);
    let the_session = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    let screen = leak([table, the_session]);
    let slot = leak([hourly as *const () as usize]);
    let build = Build {
        hourly_slot: slot,
        hourly: at(hourly as *const () as usize),
        in_game_screen: leak([screen]),
        in_game_screen_table: table,
        get_session: at(session as *const () as usize),
        single_player_server_table: server_table,
        game_state: leak([game]),
        text_of_token: at(text_of_token as *const () as usize),
        flag_clear: at(flag_clear as *const () as usize),
        session_server: 0x40,
        flag_stride: 0x30,
        flag_value: 0x28,
        ..BUILDS[0]
    };
    let tick = || {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { hourly(0, 0, 0, 0) };
    };
    let value = |unit: usize, field: usize| memory::read::<i64>(unit + field).unwrap();

    unsafe { hour::install(0, &build).unwrap() };
    unsafe { battle_orders::install_at(0, &places).unwrap() };
    tick();
    assert_eq!((value(mine, 0x3e0), value(mine, 0x3e8)), (450, 200));
    assert_eq!((value(resting, 0x3e0), value(theirs, 0x3e8)), (200, 300));
    assert_eq!(CLEARED.lock().unwrap().len(), 2);
    tick();
    assert_eq!(value(mine, 0x3e0), 450, "an order is carried out once");

    unsafe { put(me + 0x230, store(&[("hse_battle_win", 1), ("hse_battle_retreat", 1)])) };
    tick();
    assert_eq!((value(mine, 0x3e8), value(theirs, 0x3e8)), (200, 300), "opposite orders cancel");
    unsafe { put(me + 0x230, store(&[("hse_battle_win", 1)])) };
    tick();
    assert_eq!((value(theirs, 0x3e8), value(reserve, 0x3e8), value(mine, 0x3e8)), (0, 0, 200));

    // Both sides have organisation again. Only the country giving the order
    // loses it, and its divisions can recover on the very next hour.
    unsafe {
        put(theirs + 0x3e8, 250i64);
        put(me + 0x230, store(&[("hse_battle_retreat", 1)]));
    }
    tick();
    assert_eq!((value(mine, 0x3e8), value(resting, 0x3e8)), (0, 300));
    assert_eq!((value(mine, 0x3e0), value(theirs, 0x3e8)), (450, 250));
    unsafe { put(mine + 0x3e8, 15i64) };
    tick();
    assert_eq!(value(mine, 0x3e8), 15, "retreat consumes the flag once");

    unsafe { battle_orders::uninstall() };
    unsafe { hour::uninstall() };
}
