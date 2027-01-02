//! Every module switches on in the installed game, side by side, and leaves no changed byte behind.
//! The file is mapped as data: none of its code runs. Without the known game the test says so and ends.
#![cfg(all(windows, feature = "general"))]

use std::os::windows::ffi::OsStrExt;
use winmm::{build_table, core_code, hour, memory, modules, sha256};
use windows_sys::Win32::System::LibraryLoader::{DONT_RESOLVE_DLL_REFERENCES, LoadLibraryExW};

#[test]
fn all_modules_fit_together_and_go_without_a_trace() {
    let path = std::env::var_os("HOI4_EXE").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\hoi4.exe".into()
    });
    let known = std::fs::read(&path).ok().and_then(|bytes| build_table::find(&sha256(&bytes)));
    let Some(build) = known else {
        println!("SKIPPED: no known game is installed here");
        return;
    };
    let wide: Vec<u16> = path.encode_wide().chain([0]).collect();
    let base = unsafe {
        LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), DONT_RESOLVE_DLL_REFERENCES) as usize
    };
    let header = base + memory::read::<u32>(base + 0x3c).unwrap() as usize;
    let size = memory::read::<u32>(header + 0x50).unwrap() as usize;
    let image = || -> Vec<u8> {
        (0..size / 4096)
            .flat_map(|page| memory::read::<[u8; 4096]>(base + page * 4096).unwrap_or([0; 4096]))
            .collect()
    };
    let before = image();
    core_code(base, build).unwrap();
    unsafe { hour::install(base, build).unwrap() };
    unsafe { hour::watch_load(&build.load_game).unwrap() };
    let results = unsafe { modules::install(modules::MODULES, base, build) };
    #[cfg(feature = "lua")]
    assert!(results.iter().any(|(m, result)| m.name == "lua_map" && result.is_ok()),
        "Lua map fingerprints must match the installed image");
    for (module, result) in &results {
        // A build without a list of known native parts leaves that module off.
        assert!(result.is_ok() || module.name == "native", "{}: {result:?}", module.name);
    }
    #[cfg(feature = "scene")]
    assert!(results.iter().any(|(m, r)| m.name == "companions" && r.is_ok()));
    #[cfg(feature = "scene")]
    assert!(winmm::camera::scene_supported(true), "scene overlay or carried model did not match");
    assert!(image() != before);
    for (module, _) in results.iter().rev() {
        unsafe { (module.uninstall)() };
    }
    unsafe { hour::uninstall() };
    let after = image();
    let left: Vec<String> = (0..before.len())
        .filter(|&i| before[i] != after[i])
        .take(20)
        .map(|i| format!("{i:#x}"))
        .collect();
    assert!(left.is_empty(), "changed bytes stayed at {left:?}");
    #[cfg(feature = "lua")]
    {
        assert!(results.iter().any(|(m, result)| m.name == "lua_windows" && result.is_ok()));
        // Only this test process's private mapping changes. Damage the sprite setter.
        let rva = 0x23dcb60;
        unsafe {
            assert!(memory::write(base + rva, &[before[rva] ^ 1], true));
            let failure = winmm::lua::windows::game::install(base, build);
            assert!(memory::write(base + rva, &[before[rva]], true));
            assert!(failure.unwrap_err().contains("0x23dcb60"));
        }
        assert!(image() == before, "a rejected window module left changes behind");
    }
    println!("CHECKED: {} modules", results.len());
}
