//! The places of the modules for moments, against the installed game. The file is mapped as data:
//! none of its code runs. Without the game, or with another version of it, the test says so and ends.
#![cfg(all(windows, feature = "general"))]

use std::os::windows::ffi::OsStrExt;
use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};
use winmm::{battles, build_table, memory, modules, sha256};

const NAMES: [&str; 10] = [
    "focus_start",
    "battles",
    "technology",
    "focus",
    "construction",
    "divisions",
    "naval",
    "decisions",
    "drop",
    "trade",
];

#[test]
fn every_place_fits_the_installed_game() {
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
    // Both the outer loop and damage_building itself have to reach the same callback.
    let damage = winmm::construction::BUILDS[0].1.damage.rva;
    for call in [0x150e5d, 0x237e49, 0xdd748c, 0x114cccd, 0x15bd92b] {
        assert_eq!(memory::read::<u8>(base + call), Some(0xe8));
        let offset = memory::read::<i32>(base + call + 1).unwrap();
        assert_eq!((call + 5).wrapping_add_signed(offset as isize), damage);
    }
    let places = &battles::BUILDS[0].1;
    for table in places.land_tables {
        // "battle end" is entry 24 of both kinds of land battle.
        let entry = memory::read::<usize>(base + table + 24 * 8);
        assert_eq!(entry, Some(base + places.battle_end.rva));
    }
    for name in NAMES {
        let module = modules::MODULES.iter().find(|module| module.name == name).unwrap();
        unsafe { (module.install)(base, build) }.unwrap_or_else(|why| panic!("{name}: {why}"));
        // A second install must refuse without disconnecting the first.
        // "drop" changes nothing in the game.
        let taken = unsafe { (module.install)(base, build) }.is_err();
        assert!(taken || name == "drop", "{name} is not in place");
        if taken {
            assert!(unsafe { (module.install)(base, build) }.is_err(), "{name} was removed");
        }
        unsafe { (module.uninstall)() };
        unsafe { (module.install)(base, build) }.unwrap_or_else(|why| panic!("{name}: {why}"));
        unsafe { (module.uninstall)() };
    }
    println!("CHECKED: {}", build.name);
}
