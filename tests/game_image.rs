//! Every address against the installed game. The file is mapped as data: none of its code runs.
//! Without the game, or with another version of it, the test says so and ends.
#![cfg(all(windows, feature = "general"))]

mod common;

use std::os::windows::ffi::OsStrExt;
use winmm::{build_table, captures, core_code, hour, image, map, memory, sha256, switch_on};
use windows_sys::Win32::System::LibraryLoader::{
    DONT_RESOLVE_DLL_REFERENCES, GetModuleHandleW, LoadLibraryExW,
};

#[test]
fn every_address_fits_the_installed_game() {
    if common::no_game() {
        return;
    }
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
    captures::check(base, build).unwrap();
    core_code(base, build).unwrap();
    map::check(base, build).unwrap();
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW").unwrap();
    // The test maps an executable only as data. Simulate the import resolution Windows
    // would normally perform and verify the refusal path before changing anything.
    let unresolved = memory::read::<usize>(slot).unwrap();
    let host = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let host_slot = image::import_slot(host, "KERNEL32.dll", "CreateFileW").unwrap();
    let original = memory::read::<usize>(host_slot).unwrap();
    assert_ne!(unresolved, original);
    assert!(unsafe { switch_on(base, build) }.is_err());
    assert_eq!(memory::read::<usize>(slot), Some(unresolved));
    assert_eq!(memory::read::<usize>(base + build.hourly_slot), Some(base + build.hourly.rva));
    captures::check(base, build).unwrap();
    assert!(unsafe { memory::write(slot, &original.to_le_bytes(), false) });
    unsafe { switch_on(base, build).unwrap() };
    assert_ne!(memory::read::<usize>(slot), Some(original));
    let load = base + build.load_game.rva;
    let before = common::real(&build.load_game);
    assert_ne!(memory::read(load), Some(before));
    let place = base + build.set_controller.rva;
    assert_ne!(memory::read(place), Some(common::real(&build.set_controller)), "the hook is not in place");
    unsafe { captures::uninstall() };
    unsafe { hour::uninstall() };
    assert_eq!(memory::read(load), Some(before));
    captures::check(base, build).unwrap();
    println!("CHECKED: {}", build.name);
}
