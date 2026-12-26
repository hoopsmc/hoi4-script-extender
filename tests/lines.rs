//! The module `lines` against a small stand-in for the game.
#![cfg(all(windows, feature = "general"))]

mod rules_common;

mod common;

use rules_common::*;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};
use winmm::build_table::{BUILDS, Build};
use winmm::{hour, lines, memory};

unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    a
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}

#[test]
fn the_flag_lets_the_button_go_down_to_nothing() {
    if common::no_game() {
        return;
    }
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    let bytes = common::real(&lines::PLACES[0].clamp);
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), page as *mut u8, bytes.len()) };
    let places = lines::Places { clamp: at(page), ..lines::PLACES[0] };

    let game = block(0x400);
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
    let lowest = || memory::read::<u32>(page + 1).unwrap();

    unsafe { hour::install(0, &build).unwrap() };
    unsafe { lines::install_at(0, &places).unwrap() };
    tick();
    assert_eq!(lowest(), 1);
    unsafe { put(game + build.global_flags, store(&[("hse_lines_can_stop", 1)])) };
    tick();
    assert_eq!(lowest(), 0);
    unsafe { put(game + build.global_flags, 0usize) };
    unsafe { put(page, bytes[0] ^ 1) };
    tick();
    assert_eq!(lowest(), 0, "another program changed the instruction");
    unsafe { put(page, bytes[0]) };
    unsafe { lines::uninstall() };
    assert_eq!(memory::read::<[u8; 16]>(page), Some(bytes));
    unsafe { hour::uninstall() };
}
