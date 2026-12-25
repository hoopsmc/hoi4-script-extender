//! The places of the rules modules against the installed game. The file is mapped as data: none of
//! its code runs. Without the game, or with another version of it, the test says so and ends.
#![cfg(all(windows, feature = "general"))]

use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};
use winmm::{battle_orders, build_table, hour, lines, messages, sha256, time};

#[test]
fn every_place_of_the_rules_modules_fits_the_installed_game() {
    let path = std::env::var_os("HOI4_EXE").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\hoi4.exe".into()
    });
    let Ok(bytes) = std::fs::read(&path) else {
        println!("SKIPPED: the game is not installed here");
        return;
    };
    let Some(build) = build_table::find(&sha256(&bytes)) else {
        println!("SKIPPED: the installed game is not a known version");
        return;
    };
    let wide: Vec<u16> = path.encode_wide().chain([0]).collect();
    let base = unsafe {
        LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES) as usize
    };
    assert_ne!(base, 0);
    unsafe { hour::install(base, build).unwrap() };
    time::check(base, build).unwrap();
    unsafe { time::install(base, build).unwrap() };
    assert!(time::check(base, build).is_err(), "the hook is not in place");
    unsafe { time::uninstall() };
    time::check(base, build).unwrap();
    unsafe { hour::uninstall() };
    battle_orders::check(base, build).unwrap();
    unsafe { messages::install(base, build).unwrap() };
    unsafe { messages::uninstall() };
    messages::check(base, build).unwrap();
    lines::check(base, build).unwrap();
    println!("CHECKED: {}", build.name);
}
