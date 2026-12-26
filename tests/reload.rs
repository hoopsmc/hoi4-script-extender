//! In-place loads can overwrite the same stores. A fresh campaign can
//! instead build new states and provinces on the very same map.
#![cfg(all(windows, feature = "general"))]

mod world_stand;

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};
use winmm::build_table::Build;
use winmm::{border, ground, hour, map, memory, world};
use world_stand::*;

type Load = unsafe extern "system" fn(usize, usize, usize) -> u8;
type Paint = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
static HOURS: AtomicUsize = AtomicUsize::new(0);

unsafe fn count_hour(_: usize, _: &Build, _: bool) {
    HOURS.fetch_add(1, SeqCst);
}

struct Saves<'a> {
    red: Flags,
    blue: Flags,
    global: &'a Flags,
}

impl Saves<'_> {
    fn changed(&self) {
        self.red.set(&["hse_ground_glow_red", "hse_closed"]);
        self.blue.set(&["hse_ground_glow_blue", "hse_open"]);
        self.global.set(&["hse_border_closed_2_3"]);
    }
}

unsafe extern "system" fn load(saves: usize, which: usize, player: usize) -> u8 {
    if player != 6 || which == 0 {
        return 0;
    }
    let saves = unsafe { &*(saves as *const Saves<'_>) };
    if which == 1 {
        saves.red.set(&[]);
        saves.blue.set(&[]);
        saves.global.set(&[]);
    } else {
        saves.changed();
    }
    1
}

unsafe extern "system" fn paint(mask: usize, _: usize, _: usize, _: usize) -> usize {
    memory::read::<u8>(mask + 0x44).unwrap() as usize
}

// Both stand-ins have a whole 16-byte entry and use no data from the game.
fn entry(target: usize) -> usize {
    let mut code = vec![0x90; 16];
    code.extend([0x48, 0xb8]);
    code.extend(target.to_le_bytes());
    code.extend([0xff, 0xe0]);
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    assert_ne!(page, 0);
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };
    page
}

fn neighbour(other: i32) -> (usize, usize) {
    let list = leak([0; 6]);
    put(list + 8, other);
    let ground = leak([0; 32]);
    put(ground + 0x70, list);
    put(ground + 0x7c, 1i32);
    (ground, list + 0x10)
}

#[test]
fn two_loads_in_place_restore_access_borders_and_paint_before_the_next_hour() {
    let (a, east) = neighbour(3);
    let (b, west) = neighbour(2);
    let red = Flags::new();
    let blue = Flags::new();
    let world = World::new(&[(&red, &[province(2, a)]), (&blue, &[province(3, b)])]);
    let saves = Saves {
        red,
        blue,
        global: &world.global,
    };
    let mut build = world.build;
    let states = world::states(0, &build);
    let mut access = [0; 2];
    for (i, &(_, state)) in states.iter().enumerate() {
        let definition = leak([0; 64]);
        put(state + build.map.state_definition, definition);
        access[i] = definition + build.map.definition_impassable;
        put(access[i], i as u8);
    }
    let load_page = entry(load as *const () as usize);
    let paint_page = entry(paint as *const () as usize);
    let checked = at(paint as *const () as usize);
    build.map.map_drawer = leak([0]);
    build.map.refresh_inlined = false;
    build.map.refresh_province = checked;
    build.map.state_impassable = checked;
    build.map.terrain_database = checked;
    let sha256 = build.sha256;
    let border = border::Places {
        sha256,
        find: checked,
        attack: checked,
    };
    let paint_at = ground::Places {
        sha256,
        paint: at(paint_page),
        layout: checked,
    };
    unsafe {
        hour::uninstall();
        hour::install(0, &build).unwrap();
        let mut wrong = at(load_page);
        wrong.print ^= 1;
        assert!(hour::watch_load(&wrong).is_err());
        assert_eq!(memory::read::<[u8; 16]>(load_page), Some([0x90; 16]));
        hour::watch_load(&at(load_page)).unwrap();
        map::install(0, &build).unwrap();
        border::install_at(0, &build, &border).unwrap();
        ground::install_at(0, &paint_at).unwrap();
    }
    hour::subscribe(count_hour);
    let load: Load = unsafe { std::mem::transmute(load_page) };
    let paint: Paint = unsafe { std::mem::transmute(paint_page) };
    let restore = |which| unsafe { load(&saves as *const _ as usize, which, 6) };
    let colours = leak([0; 2]);
    let mask = leak([0; 12]);
    put(mask, colours);
    put(mask + 0xc, 4i32);
    put(colours + 12, 0x8012_3456u32);
    let frame = || {
        put(mask + 0x44, 0u8);
        let all = unsafe { paint(mask, 0, 0, 0) };
        let list = memory::read::<usize>(mask).unwrap();
        let pixels = memory::read::<[u32; 4]>(list).unwrap();
        let marks = [access[0], access[1], east, west].map(|p| memory::read::<u8>(p).unwrap());
        (all, marks, pixels)
    };
    saves.changed();
    world.tick();
    let changed = [0, 0, ground::GLOW_RED, ground::GLOW_BLUE];
    assert_eq!(frame(), (1, [1, 0, 4, 4], changed));
    assert_eq!(restore(0), 0);
    assert_eq!(frame(), (0, [1, 0, 4, 4], changed), "failed load");
    assert_eq!(restore(1), 1);
    let clean = [0, 0, 0, 0x8012_3456];
    assert_eq!(frame(), (1, [0, 1, 0, 0], clean), "clean save while paused");
    assert_eq!(restore(2), 1);
    assert_eq!(
        frame(),
        (1, [1, 0, 4, 4], changed),
        "changed save while paused"
    );
    // In the front end the controller returns before the campaign screen
    // exists. Keep the same addresses for the new world and the colour list.
    let screen = memory::read::<usize>(build.in_game_screen).unwrap();
    put(build.in_game_screen, 0usize);
    assert_eq!(restore(1), 1);
    assert_eq!(frame(), (0, [1, 0, 4, 4], changed), "no screen to paint yet");
    let table = world.game + build.map.states;
    let original_table = memory::read::<usize>(table).unwrap();
    put(table, 0usize);
    put(build.in_game_screen, screen);
    assert_eq!(frame(), (0, [1, 0, 4, 4], changed), "no states attached yet");
    put(table, original_table);
    assert_eq!(frame(), (1, [0, 1, 0, 0], clean), "clean from the main menu");
    assert_eq!(frame(), (0, [0, 1, 0, 0], clean), "only one restore");
    put(build.in_game_screen, 0usize);
    assert_eq!(restore(2), 1);
    put(build.in_game_screen, screen);
    assert_eq!(frame(), (1, [1, 0, 4, 4], changed), "changed from the main menu");
    assert_eq!(frame(), (0, [1, 0, 4, 4], changed));

    // New Game has no load callback. A menu gap and reappearance at the
    // same address still constitute a new campaign.
    put(build.in_game_screen, 0usize);
    frame();
    saves.red.set(&[]);
    saves.blue.set(&[]);
    saves.global.set(&[]);
    // Replace both campaign states and their provinces. The state
    // definitions and the map provinces still contain our previous writes.
    let rebuilt = leak([0; 3]);
    for (&(id, old), map) in states.iter().zip([a, b]) {
        let state = leak(memory::read::<[usize; 300]>(old).unwrap());
        let land = province(id as i32 + 1, map);
        put(land + build.province_state, state);
        put(state + build.map.state_provinces, leak([land]));
        put(rebuilt + id * size_of::<usize>(), state);
    }
    put(table, rebuilt);
    put(build.in_game_screen, screen);
    assert_eq!(
        frame(),
        (1, [0, 1, 0, 0], clean),
        "new game with rebuilt campaign provinces on the same map"
    );
    assert_eq!(frame(), (0, [0, 1, 0, 0], clean));

    // No menu frame seen, but the campaign screen itself was replaced.
    let replacement = leak(memory::read::<[usize; 2]>(screen).unwrap());
    saves.changed();
    put(build.in_game_screen, replacement);
    assert_eq!(frame(), (1, [1, 0, 4, 4], changed), "new campaign screen");
    assert_eq!(frame(), (0, [1, 0, 4, 4], changed));
    assert_eq!(restore(2), 1);
    assert_eq!(frame(), (1, [1, 0, 4, 4], changed));
    put(colours + 8, 0x4100_00ffu32);
    assert_eq!(restore(1), 1);
    assert_eq!(
        frame().2,
        [0, 0, 0x4100_00ff, 0x8012_3456],
        "preserve a new game stripe"
    );

    // With a new backing list the old stripe must never be copied over.
    assert_eq!(restore(2), 1);
    assert_eq!(frame().2, changed);
    let other = leak([0; 2]);
    put(other + 8, 0x8200_0012u32);
    put(mask, other);
    assert_eq!(restore(1), 1);
    assert_eq!(frame(), (1, [0, 1, 0, 0], [0, 0, 0x8200_0012, 0]));
    world.share();
    assert_eq!(restore(2), 1);
    assert_eq!(
        frame(),
        (0, [0, 1, 0, 0], [0, 0, 0x8200_0012, 0]),
        "shared game"
    );
    assert_eq!(HOURS.load(SeqCst), 1, "loading ran an hourly subscriber");
    unsafe {
        ground::uninstall();
        border::uninstall();
        map::uninstall();
        hour::uninstall();
    }
    assert_eq!(memory::read::<[u8; 16]>(load_page), Some([0x90; 16]));
}
