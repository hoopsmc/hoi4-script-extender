//! The places of the world group against the installed game. The file is mapped as data: none of its
//! code runs. Without the game, or with another version of it, the test says so and ends.
#![cfg(all(windows, feature = "general"))]

use std::os::windows::ffi::OsStrExt;
use winmm::{border, build_table, ground, province_terrain, sha256, tunnel};
use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

#[test]
fn the_places_of_the_world_group_fit_the_installed_game() {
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
    border::check(base, build).unwrap();
    ground::check(base, build).unwrap();
    province_terrain::check(base, build).unwrap();
    tunnel::check(base, build).unwrap();
    println!("CHECKED: {}", build.name);
}
