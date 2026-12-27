//! Drive hourly and paused-load callbacks on a three-state stand-in.
//! Read the installed shaders through the same file path as the game.
#![cfg(all(windows, feature = "general"))]
mod common;
mod world_stand;

use std::fs;
use std::path::PathBuf;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
};
use winmm::build_table::{Build, Map};
use winmm::{ground, hour, image, land, map, memory, stubs, world};
use world_stand::*;

unsafe extern "system" fn unused(_: usize, _: usize) -> usize {
    0
}

#[test]
fn the_same_saved_marks_control_access_and_colour_only_with_all_four_passes() {
    let source = PathBuf::from(std::env::var_os("HOI4_SHADER").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\gfx\FX\standardfuncsgfx.fxh".into()
    }));
    if common::no_game() || !source.is_file() {
        println!("SKIPPED: this integration test needs the installed game files");
        return;
    }
    let folder = std::env::temp_dir().join(format!("hse-island-{}", std::process::id()));
    fs::create_dir(&folder).unwrap();
    fs::create_dir(folder.join("hse")).unwrap();
    fs::write(
        folder.join("hse/land.txt"),
        "land 1\nisland shoal 10 10 99 90 32 40 1 2 3\nquiet 12 12 92 88\n",
    )
    .unwrap();
    let trigger = folder.join("common/scripted_triggers/hse_feature_land.txt");
    fs::create_dir_all(trigger.parent().unwrap()).unwrap();
    fs::write(&trigger, "hse_feature_land = { always = no }").unwrap();

    let flags = [Flags::new(), Flags::new(), Flags::new(), Flags::new()];
    let world = World::new(&[
        (&flags[0], &[province(1, 0)]),
        (&flags[1], &[province(2, 0)]),
        (&flags[2], &[province(3, 0)]),
        (&flags[3], &[province(4, 0)]),
    ]);
    let code = at(unused as *const () as usize);
    let build = Build {
        map: Map {
            state_impassable: code,
            refresh_inlined: false,
            refresh_province: code,
            terrain_database: code,
            map_drawer: leak([0]),
            ..world.build.map
        },
        ..world.build
    };
    let marks = world::states(0, &build)
        .into_iter()
        .map(|(_, state)| {
            let definition = leak([0; 64]);
            put(state + build.map.state_definition, definition);
            definition + build.map.definition_impassable
        })
        .collect::<Vec<_>>();
    // Same stand-in as world_ground. Only the local installation supplies the original prefix.
    let mut prefix = common::real(&ground::PLACES[0].paint)[..15].to_vec();
    prefix.extend([0x0f, 0xb6, 0x41, 0x44, 0xc3]);
    let page = unsafe { VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize };
    assert_ne!(page, 0);
    let restored = page + 128;
    let mut load = vec![0x90u8; 16];
    load.extend([0xb0, 1, 0xc3]); // Return success.
    unsafe {
        std::ptr::copy_nonoverlapping(prefix.as_ptr(), page as *mut u8, prefix.len());
        std::ptr::copy_nonoverlapping(load.as_ptr(), restored as *mut u8, load.len());
        hour::uninstall();
        hour::install(0, &build).unwrap();
        hour::watch_load(&at(restored)).unwrap();
        map::install(0, &build).unwrap();
        ground::install_at(
            0,
            &ground::Places {
                sha256: build.sha256,
                paint: at(page),
                layout: at(page),
            },
        )
        .unwrap();
        land::install(0, &build).unwrap();
    }
    let original = [0u32, 0xaa00_1010, 0xbb00_2020, 0xcc00_3030, 0xdd00_4040];
    let array = Box::leak(Box::new(original)).as_mut_ptr() as usize;
    let mask = leak([0; 12]);
    put(mask, array);
    put(mask + 0xc, 5i32);
    let frame = || {
        let paint: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(page) };
        unsafe { paint(mask, 0, 0, 0) };
        (
            marks
                .iter()
                .map(|&at| memory::read::<u8>(at).unwrap())
                .collect::<Vec<_>>(),
            memory::read::<[u32; 5]>(memory::read::<usize>(mask).unwrap()).unwrap(),
        )
    };
    let tick = || {
        world.tick();
        frame()
    };
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW").unwrap();
    assert!(fs::read_to_string(&trigger).unwrap().contains("always = no"));
    let game = source.ancestors().nth(3).unwrap();
    // The DLL reads raw files from its own imports during playset discovery.
    // Our standalone test shares imports, so install its read hook afterwards.
    land::select(game, std::slice::from_ref(&folder));
    assert!(unsafe { stubs::install(slot, vec![land::TRIGGER]) });
    assert!(fs::read_to_string(&trigger).unwrap().contains("always = yes"));
    // The prepared island is impassable even if a save says it was raised.
    put(marks[0], 1u8);
    flags[0].set(&[land::SURFACED]);
    assert_eq!(
        tick(),
        (vec![1, 0, 0, 0], original),
        "do not open before the shaders arrive"
    );
    put(marks[0], 0u8);
    for one in &flags {
        one.set(&[land::FLAG]);
    }
    for file in [
        "pdxwater.shader",
        "border.shader",
        "mapname.shader",
        "pdxmap.shader",
    ] {
        assert_eq!(tick(), (vec![0; 4], original), "no partial island before {file}");
        let patched = fs::read_to_string(source.with_file_name(file)).unwrap();
        assert!(
            patched.contains("hseWet") || patched.contains("clip((("),
            "{file}"
        );
    }
    let all = land::ALL_SUBMERGED;
    let wet = land::SUBMERGED;
    let [_, a, b, c, other] = original;
    assert_eq!(tick(), (vec![1, 1, 1, 0], [0, all, all, all, other]));
    let paused = || {
        std::thread::sleep(std::time::Duration::from_millis(120));
        frame()
    };
    flags[0].set(&[land::SURFACED, "hse_ground_glow_blue"]);
    assert_eq!(
        paused(),
        (vec![1, 1, 1, 0], [0, ground::GLOW_BLUE, wet, wet, other]),
        "expose the first shore in a paused frame without touching access"
    );
    flags[0].set(&[land::FLAG]);
    assert_eq!(paused(), (vec![1, 1, 1, 0], [0, all, all, all, other]));
    flags[0].set(&[land::SURFACED]);
    assert_eq!(tick(), (vec![0, 1, 1, 0], [0, a, wet, wet, other]));
    flags[0].set(&[land::FLAG]);
    assert_eq!(
        paused(),
        (vec![0, 1, 1, 0], [0, all, all, all, other]),
        "the coast can sink before the next game hour"
    );
    flags[0].set(&[land::SURFACED]);
    assert_eq!(paused(), (vec![0, 1, 1, 0], [0, a, wet, wet, other]));
    flags[1].set(&[land::SURFACED]);
    assert_eq!(tick(), (vec![0, 0, 1, 0], [0, a, b, wet, other]));
    flags[2].set(&[land::SURFACED]);
    assert_eq!(tick(), (vec![0; 4], [0, a, b, c, other]));
    // Load the two-stage save into the same map. The next frame is paused.
    flags[2].set(&[land::FLAG]);
    let reload: unsafe extern "system" fn(usize, usize, usize) -> u8 =
        unsafe { std::mem::transmute(restored) };
    assert_eq!(unsafe { reload(0, 0, 0) }, 1);
    assert_eq!(frame(), (vec![0, 0, 1, 0], [0, a, b, wet, other]));
    // The renderer can rebuild its colour list twice before the next hour.
    // The first list starts with a new stripe, the next is a painted copy.
    let c = 0xcc00_7070;
    let fresh = [0, a, b, c, other];
    let replacement = Box::leak(Box::new(fresh)).as_mut_ptr() as usize;
    put(mask, replacement);
    let saved = frame();
    assert_eq!(saved, (vec![0, 0, 1, 0], [0, a, b, wet, other]));
    put(mask, Box::leak(Box::new(saved.1)).as_mut_ptr() as usize);
    assert_eq!(frame(), saved);
    let original = fresh;
    flags[2].set(&[land::SURFACED]);
    flags[0].set(&[land::SURFACED, "hse_open", land::FLAG, "hse_ground_burned"]);
    assert_eq!(
        tick(),
        (vec![1, 0, 0, 0], [0, wet, b, c, other]),
        "a partial request cannot hide the entire island"
    );
    put(marks[0], 9u8);
    assert_eq!(
        tick().1,
        [0, ground::BURNED, b, c, other],
        "a bad field leaves the ground effect visible"
    );
    assert_eq!(paused().1, [0, ground::BURNED, b, c, other]);
    put(marks[0], 0u8);
    for one in &flags {
        one.set(&[land::FLAG]);
    }
    assert_eq!(tick(), (vec![1, 1, 1, 0], [0, all, all, all, other]));
    world.share();
    assert_eq!(
        tick(),
        (vec![0; 4], original),
        "a shared game loses both overrides"
    );
    unsafe {
        land::uninstall();
        ground::uninstall();
        map::uninstall();
        hour::uninstall();
        VirtualFree(page as *mut _, 0, MEM_RELEASE);
    }
    fs::remove_dir_all(folder).unwrap();
    println!("CHECKED: activation, four passes, three stages, paused reload, partial failure and shared session");
}
