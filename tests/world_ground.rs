//! A state flag puts a colour into a stand-in for the game's stripe list, through the real hook.
#![cfg(all(windows, feature = "general"))]

mod common;
mod world_stand;

use winmm::build_table::Code;
use winmm::ground::{self, Places};
use winmm::memory;
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};
use world_stand::*;

#[test]
fn a_flag_colours_a_state_and_the_games_colours_come_back() {
    if common::no_game() {
        return;
    }
    // The real first instructions of the paint, then: return the byte "paint every province".
    let real = &common::real(&ground::PLACES[0].paint)[..15];
    let mut code = real.to_vec();
    code.extend([0x0f, 0xb6, 0x41, 0x44, 0xc3]);
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };

    let flags = Flags::new();
    let world = World::new(&[(&flags, &[province(2, 0), province(3, 0)])]);
    // Four provinces, the game's own stripes on province 3.
    let colours = Box::leak(Box::new([0u32, 0, 0, 0x8012_3456])).as_mut_ptr() as usize;
    let mask = leak([0; 12]);
    put(mask, colours);
    put(mask + 0xc, 4i32);
    let places = Places {
        sha256: world.build.sha256,
        paint: Code::of(page, memory::read(page).unwrap()),
        layout: at(page),
    };
    unsafe { ground::install_at(0, &places).unwrap() };
    let paint = || {
        let paint: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(page) };
        put(mask + 0x44, 0u8);
        let all = unsafe { paint(mask, 0, 0, 0) } & 0xff;
        let current = memory::read::<usize>(mask).unwrap();
        (all, memory::read::<[u32; 4]>(current).unwrap())
    };
    let old = [0, 0, 0, 0x8012_3456];

    world.tick();
    assert_eq!(paint(), (0, old), "no flag, no change");
    flags.set(&["hse_ground_dark", "hse_ground_burned"]);
    world.tick();
    let burned = [0, 0, ground::BURNED, ground::BURNED];
    assert_eq!(paint(), (1, burned), "burned wins and everything is painted anew");
    assert_eq!(paint(), (0, burned), "once");
    put(colours + 12, 0x4000_00ffu32);
    assert_eq!(paint(), (0, burned), "our colour stays over a new one of the game");
    flags.set(&[]);
    world.tick();
    assert_eq!(paint(), (1, [0, 0, 0, 0x4000_00ff]), "the game's last colour is back");

    flags.set(&["hse_ground_glow_gold", "hse_ground_burned"]);
    world.tick();
    assert_eq!(paint().1, [0, 0, ground::GLOW_GOLD, ground::GLOW_GOLD]);
    flags.set(&["hse_ground_glow_gold", "hse_ground_glow_blue"]);
    world.tick();
    assert_eq!(paint().1[2], ground::GLOW_GOLD);
    flags.set(&["hse_ground_glow_green", "hse_ground_glow_gold"]);
    world.tick();
    assert_eq!(paint().1, [0, 0, ground::GLOW_GREEN, ground::GLOW_GREEN],
        "green's fallback is not the snow-only marker, even over an existing stripe");
    flags.set(&["hse_ground_glow_green", "hse_ground_glow_red"]);
    world.tick();
    assert_eq!(paint().1[2], ground::GLOW_RED);
    flags.set(&["hse_ground_glow_red", "hse_ground_pulse_blue"]);
    world.tick();
    assert_eq!(paint().1[2], ground::GLOW_BLUE);
    flags.set(&[]);
    world.tick();
    assert_eq!(paint().1, [0, 0, 0, 0x4000_00ff]);

    // A load can paint while paused, before our first hourly callback in the new campaign.
    flags.set(&["hse_ground_glow_red"]);
    world.tick();
    assert_eq!(paint().1[2], ground::GLOW_RED);
    flags.set(&[]);
    let replacement = leak([0; 2]);
    put(replacement, old);
    put(mask, replacement);
    put(world.game + world.build.global_flags, Flags::new().store);
    assert_eq!(paint().1, old, "do not burn the last campaign into a new paint list");

    flags.set(&["hse_ground_glow_blue"]);
    world.tick();
    assert_eq!(paint().1[3], ground::GLOW_BLUE);
    let screen = memory::read::<usize>(world.build.in_game_screen).unwrap();
    put(screen + 8, leak([0, 0, 0, 0, 0, 0, 0, 0, leak([world.build.single_player_server_table])]));
    put(replacement, old);
    flags.set(&[]);
    assert_eq!(paint().1, old, "a new session can reuse the same paint list");

    flags.set(&["hse_ground_dark"]);
    world.tick();
    assert_eq!(paint().1[2], ground::DARK);
    flags.set(&[]);
    put(mask, colours);
    put(colours, old);
    assert_eq!(paint().1, old, "a replaced list waits for the next hour");

    world.share();
    winmm::stubs::only_pictures();
    for (flag, colour) in [
        ("hse_ground_burned", ground::BURNED),
        ("hse_ground_glow_green", ground::GLOW_GREEN),
        ("hse_ground_frost", ground::FROST),
        ("hse_ground_dark", ground::DARK),
        ("hse_ground_glow_gold", ground::GLOW_GOLD),
    ] {
        flags.set(&[flag]);
        let entries = memory::read::<usize>(flags.store + 8).unwrap();
        let before = memory::read::<[u8; 48]>(entries).unwrap();
        world.tick();
        assert_eq!(paint().1, [0, 0, colour, colour], "{flag} in a shared campaign");
        assert_eq!(memory::read::<[u8; 48]>(entries), Some(before), "unchanged request");
    }
    flags.set(&[]);
    world.tick();
    assert_eq!(paint().1, old, "the native stripes return in a shared campaign");

    unsafe { ground::uninstall() };
    assert_eq!(memory::read::<[u8; 15]>(page).unwrap(), real);
}
