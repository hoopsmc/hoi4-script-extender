//! The module `time` against a small stand-in for the game.
#![cfg(all(windows, feature = "general"))]

mod rules_common;

use rules_common::*;
use std::sync::Mutex;
use winmm::build_table::{BUILDS, Build};
use winmm::{hour, memory, time};

static CALLS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn called(what: String) {
    CALLS.lock().unwrap().push(what);
}

unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    a
}
unsafe extern "system" fn set_speed(game: usize, speed: i32) {
    called(format!("speed {speed}"));
    unsafe { put(game + time::PLACES[0].speed, speed) };
}
unsafe extern "system" fn toggle(screen: usize, mode: i32) {
    called(format!("toggle {mode}"));
    let address = screen + time::PLACES[0].paused;
    unsafe { put(address, u8::from(memory::read::<u8>(address) == Some(0))) };
}
unsafe extern "system" fn is_paused() {}

type Toggle = unsafe extern "system" fn(usize, i32);

// Two ordinary calls to the same table entry. The first call represents
// the pause key. Returning after the call rather than tail-calling makes
// this stand-in independent of compiler optimisation.
#[unsafe(naked)]
unsafe extern "system" fn press_key(_: usize, _: i32, _: Toggle) {
    core::arch::naked_asm!("sub rsp, 40", "call r8", "add rsp, 40", "ret");
}
unsafe extern "system" fn speed_command(command: usize) {
    called(format!("command {command}"));
}
fn timed(flags: &[(&str, i16)], days: i16) -> usize {
    let address = store(flags);
    let entries = memory::read::<usize>(address + 8).unwrap();
    for i in 0..flags.len() {
        unsafe { put(entries + i * 0x30 + 0x2a, days) };
    }
    address
}
unsafe extern "system" fn refresh(bar: usize, _: usize, _: usize, _: usize) -> usize {
    called("date".into());
    bar
}
unsafe extern "system" fn set_text(_: usize, text: *mut [u8; 32]) {
    let text = unsafe { *text };
    let length = text[16] as usize;
    called(format!("text \"{}\"", String::from_utf8_lossy(&text[..length])));
}
unsafe extern "system" fn localize(out: *mut u8, key: *const u8, _: *const u8, _: i32) -> usize {
    let key = unsafe { std::ffi::CStr::from_ptr(key.cast()) }.to_str().unwrap();
    assert_eq!(key, "my_date");
    unsafe {
        std::ptr::copy_nonoverlapping(b"Day one".as_ptr(), out, 7);
        out.add(16).write(7);
    }
    0
}

#[test]
fn flags_set_the_speed_pause_once_and_change_the_date() {
    let flags = store(&[("hse_speed", 3), ("hse_pause", 1), ("hse_date_hidden", 1)]);
    let game = block(0x600);
    unsafe {
        put(game + BUILDS[0].global_flags, flags);
        put(game + time::PLACES[0].speed, 0i32);
    }
    let mut table = [0usize; 128];
    table[time::PLACES[0].toggle_slot] = toggle as *const () as usize;
    table[time::PLACES[0].paused_slot] = is_paused as *const () as usize;
    let table = leak(table);
    let screen = block(0x800);
    unsafe { put(screen, table) };
    let server_table = leak([0usize]);
    // The session is found as the core finds it, so that the hour counts as single player.
    unsafe extern "system" fn session(screen: usize) -> usize {
        memory::read(screen + 8).unwrap()
    }
    unsafe { put(table + 8 * BUILDS[0].session_slot, session as *const () as usize) };
    let server = leak([server_table]);
    let the_session = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    unsafe { put(screen + 8, the_session) };
    let slot = leak([hourly as *const () as usize]);
    let date_slot = leak([refresh as *const () as usize]);
    let build = Build {
        sha256: "synthetic-direct-speed-setter",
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
    let places = time::Places {
        sha256: build.sha256,
        set_speed: at(set_speed as *const () as usize),
        toggle_pause: at(toggle as *const () as usize),
        is_paused: at(is_paused as *const () as usize),
        date_slot,
        date_refresh: at(refresh as *const () as usize),
        set_text: at(set_text as *const () as usize),
        localize: at(localize as *const () as usize),
        ..time::PLACES[0]
    };
    type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
    let through = |slot: usize, a: usize| {
        let function: Four = unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { function(a, 0, 0, 0) };
    };
    let bar = block(0x100);
    unsafe { put(bar + places.date_widget, 0x77usize) };
    let calls = || std::mem::take(&mut *CALLS.lock().unwrap());

    // The screen table alone is insufficient if a different function owns the slot.
    let getter = table + 8 * build.session_slot;
    unsafe { put(getter, 1usize) };
    assert!(unsafe { hour::install(0, &build) }.is_err());
    assert_eq!(memory::read::<usize>(slot), Some(hourly as *const () as usize));
    unsafe { put(getter, session as *const () as usize) };
    let mut changed = build;
    changed.get_session.print ^= 1;
    assert!(unsafe { hour::install(0, &changed) }.is_err());
    unsafe { hour::install(0, &build).unwrap() };
    unsafe { time::install_at(0, &build, &places).unwrap() };
    through(slot, 0);
    assert_eq!(calls(), ["speed 2", "toggle 1"]);
    assert_eq!(CLEARED.lock().unwrap().len(), 1, "only the pause is carried out once");
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date", "text \"\""]);
    // Nothing to do in the next hour.
    through(slot, 0);
    assert!(calls().is_empty());

    unsafe { put(game + BUILDS[0].global_flags, store(&[("hse_date_text_my_date", 1)])) };
    through(slot, 0);
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date", "text \"Day one\""]);

    // Another session can open and draw the screen before its first hour.
    let replacement = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    unsafe {
        put(screen + 8, replacement);
        put(game + BUILDS[0].global_flags, 0usize);
    }
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date"], "a fresh campaign must not inherit the previous date");
    unsafe { put(game + BUILDS[0].global_flags, store(&[("hse_date_hidden", 1)])) };
    through(slot, 0);
    unsafe { put(server, 0usize) };
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date", "text \"\""], "the date is a picture and stays in a shared game");
    unsafe { put(server, server_table) };
    unsafe { put(getter, 1usize) };
    assert!(!hour::is_single_player());
    assert_eq!(hour::current_session(), 0);
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date"]);
    unsafe { put(getter, session as *const () as usize) };

    for reverse in [false, true] {
        let mut wishes = [
            ("hse_speed", 1), ("hse_speed", 5),
            ("hse_date_text_my_date", 1), ("hse_date_text_other", 1),
        ];
        if reverse { wishes.reverse() }
        unsafe { put(game + BUILDS[0].global_flags, store(&wishes)) };
        through(slot, 0);
        through(date_slot, bar + places.date_owner_back);
        assert_eq!(calls(), ["date"]);
        wishes[1] = ("hse_date_hidden", 1);
        let dates: Vec<_> = wishes.into_iter().filter(|(name, _)| name.starts_with("hse_date")).collect();
        unsafe { put(game + BUILDS[0].global_flags, store(&dates)) };
        through(slot, 0);
        through(date_slot, bar + places.date_owner_back);
        assert_eq!(calls(), ["date", "text \"\""]);
    }

    unsafe { put(game + BUILDS[0].global_flags, 0usize) };
    through(slot, 0);
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date"]);

    let shared = leak([0, 0, 0, 0, 0, 0, 0, 0, leak([leak([0usize])])]);
    // Both buttons and the direct speed command must respect a timed event,
    // including before the first tick of a loaded game.
    let commands = std::array::from_fn(|_| {
        let address = speed_command as *const () as usize;
        (leak([address]), at(address))
    });
    let mut broken = commands;
    broken[2].1.print ^= 1;
    assert!(unsafe { time::speed_lock::install_at(0, &build, broken) }.is_err());
    for (slot, original) in commands {
        assert_eq!(memory::read::<usize>(slot), Some(original.rva));
    }
    unsafe { time::speed_lock::install_at(0, &build, commands).unwrap() };
    let press = || {
        for (i, (slot, _)) in commands.iter().enumerate() {
            let f: unsafe extern "system" fn(usize) =
                unsafe { std::mem::transmute(memory::read::<usize>(*slot).unwrap()) };
            unsafe { f(i) };
        }
    };
    let original = ["command 0", "command 1", "command 2"];
    unsafe {
        put(screen + 8, the_session);
        put(game + build.global_flags, timed(&[("hse_speed", 5)], 7));
        put(game + places.speed, 0i32);
    }
    press();
    assert_eq!(calls(), ["speed 4"]);
    assert_eq!(memory::read::<i32>(game + places.speed), Some(4));
    unsafe { put(screen + 8, shared) };
    press();
    assert_eq!(calls(), original, "a shared session still runs every native command");
    unsafe { put(screen + 8, the_session) };
    for cleared in [0, timed(&[("hse_speed", 5)], 0), timed(&[("hse_speed", 6)], 3),
                    timed(&[("hse_speed", 2), ("hse_speed", 3)], 3)] {
        unsafe { put(game + build.global_flags, cleared) };
        press();
        assert_eq!(calls(), original);
    }
    unsafe { time::speed_lock::uninstall() };
    press();
    assert_eq!(calls(), original);

    // The verified input is the only restricted caller. The same mode from
    // a menu, focus change or console still reaches the game's method.
    let pause_slot = table + 8 * places.toggle_slot;
    let key_return = press_key as *const () as usize + 7;
    let pause = || unsafe { std::mem::transmute::<usize, Toggle>(memory::read(pause_slot).unwrap()) };
    let key = |mode| unsafe { press_key(screen, mode, pause()) };
    let paused = || memory::read::<u8>(screen + places.paused).unwrap();
    unsafe {
        put(screen + 8, the_session);
        put(screen + places.paused, 0u8);
        put(game + build.global_flags, timed(&[("hse_no_pause", 1)], 3));
        time::no_pause::install_at(0, &build, [key_return, key_return + 1]).unwrap();
    }
    key(1);
    assert_eq!(paused(), 0);
    assert!(calls().is_empty());
    key(0);
    assert_eq!(paused(), 1);
    key(1);
    assert_eq!(paused(), 0, "the player can unpause");
    unsafe { pause()(screen, 1) };
    assert_eq!(paused(), 1, "an unrelated caller still works");
    assert_eq!(calls(), ["toggle 0", "toggle 1", "toggle 1"]);
    unsafe {
        put(screen + places.paused, 0u8);
        put(screen + 8, shared);
    }
    key(1);
    assert_eq!(calls(), ["toggle 1"], "a shared game owns its own controls");
    unsafe { put(screen + 8, the_session) };
    for cleared in [0, timed(&[("hse_no_pause", 1)], 0), timed(&[("hse_no_pause", 2)], 3)] {
        unsafe {
            put(screen + places.paused, 0u8);
            put(game + build.global_flags, cleared);
        }
        key(1);
        assert_eq!(calls(), ["toggle 1"]);
    }
    unsafe { time::no_pause::uninstall() };
    assert_eq!(memory::read::<usize>(pause_slot), Some(places.toggle_pause.rva));

    // The date remains visible in a shared game with rule changes off.
    let cleared = CLEARED.lock().unwrap().len();
    unsafe {
        put(screen + 8, shared);
        put(game + BUILDS[0].global_flags, store(&[("hse_speed", 3), ("hse_pause", 1), ("hse_date_hidden", 1)]));
    }
    through(slot, 0);
    assert!(calls().is_empty());
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date", "text \"\""]);
    assert_eq!(CLEARED.lock().unwrap().len(), cleared, "a shared game keeps its flags");

    // The marker is process-wide. Opening a local save first must not consume
    // orders, toggle pause, or switch the speed before the player joins.
    winmm::stubs::only_pictures();
    unsafe {
        put(screen + 8, the_session);
        put(screen + time::PLACES[0].paused, 0u8);
        put(game + time::PLACES[0].speed, 0i32);
    }
    assert!(!hour::is_single_player());
    through(slot, 0);
    assert!(calls().is_empty());
    through(date_slot, bar + places.date_owner_back);
    assert_eq!(calls(), ["date", "text \"\""]);
    assert_eq!(CLEARED.lock().unwrap().len(), cleared);

    unsafe { time::uninstall() };
    unsafe { hour::uninstall() };
    assert_eq!(memory::read::<usize>(date_slot), Some(refresh as *const () as usize));
}
