//! Use the same flag, campaign and screen callbacks as the campaign does.
#![cfg(all(windows, feature = "camera"))]

mod callback;
mod rules_common;
use rules_common::*;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use winmm::build_table::{BUILDS, Build};
use winmm::{camera, events, flags, hour, memory};

static TARGETS: Mutex<Vec<[f32; 3]>> = Mutex::new(Vec::new());
static FINISHED: Mutex<Vec<(usize, i32)>> = Mutex::new(Vec::new());
static HOUR_DURING_MOVE: AtomicUsize = AtomicUsize::new(0);
static INPUT: AtomicUsize = AtomicUsize::new(0);
static POLLS: AtomicUsize = AtomicUsize::new(0);

fn input() -> Result<camera::Input, &'static str> {
    POLLS.fetch_add(1, Ordering::SeqCst);
    match INPUT.load(Ordering::SeqCst) {
        1 => Err("Escape"),
        2 => Err("mouse button held"),
        3 => Err("lost focus"),
        4 => Ok(camera::Input {
            stamp: 10,
            idle_ms: 20,
        }),
        5 => Ok(camera::Input {
            stamp: 11,
            idle_ms: 30,
        }),
        _ => Ok(camera::Input {
            stamp: 10,
            idle_ms: 600,
        }),
    }
}

unsafe extern "system" fn pass(a: usize, b: usize, c: usize, d: usize) -> usize {
    a ^ b ^ c ^ d
}
// The menu can repaint during the load without replacing the screen.
unsafe extern "system" fn load(frame: usize, screen: usize, success: usize) -> u8 {
    through(frame, screen);
    success as u8
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}
unsafe extern "system" fn get_camera(screen: usize) -> usize {
    memory::read(screen + 0x760).unwrap()
}
unsafe extern "system" fn paused(screen: usize) -> bool {
    memory::read::<u8>(screen + 0x6d9) == Some(1)
}
unsafe extern "system" fn toggle(screen: usize, mode: i32) {
    if mode == 0 {
        unsafe { put(screen + 0x6d9, [u8::from(!paused(screen)), 0]) };
    }
}
fn position(camera: usize, eye: [f32; 3]) {
    let [x, _, z] = eye;
    for offset in [0x680, 0x698] {
        unsafe {
            put(camera + offset, eye);
            put(camera + offset + 12, [x, 9.5, z + 30.0]);
        }
    }
}
unsafe extern "system" fn camera_method(_: usize) {}
unsafe extern "system" fn centre(camera: usize) {
    let eye = memory::read::<[f32; 3]>(camera + 0x680).unwrap();
    TARGETS.lock().unwrap().push(eye);
    let hourly = HOUR_DURING_MOVE.swap(0, Ordering::SeqCst);
    if hourly != 0 {
        through(hourly, 0);
    }
}

// The named on_action orders a second path in the same ROOT country.
unsafe extern "system" fn find(_: usize, text: *const u8) -> usize {
    match flags::text(text as usize).as_deref() {
        Some("hse_on_camera_finished") => 1,
        Some("hse_on_camera_finished_coast") => 2,
        Some("hse_on_camera_finished_port") => 3,
        #[cfg(feature = "scene")]
        Some("hse_on_scene_skipped_offmap") => 4,
        _ => 0,
    }
}
unsafe extern "system" fn new_scope(_: *mut u8, _: i32) -> usize {
    0
}
unsafe extern "system" fn drop_scope(_: *mut u8) {}
unsafe extern "system" fn set_state(_: *mut u8, _: i32, _: bool) -> usize {
    0
}
unsafe extern "system" fn set_country(scope: *mut u8, tag: *const i32, _: bool) -> usize {
    unsafe { put(scope as usize, *tag) };
    1
}
unsafe extern "system" fn fire(country_flags: usize, list: usize, root: *mut u8, _: bool) -> usize {
    let tag = memory::read(root as usize).unwrap();
    FINISHED.lock().unwrap().push((list, tag));
    if list == 2 {
        unsafe { put(country_flags, store(&[("hse_camera_play_port", 1)])) };
    }
    1
}

fn select_paths() {
    let dir = std::env::temp_dir().join(format!("camera-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let data = dir.join("hse");
    std::fs::create_dir(&data).unwrap();
    let commands = data.join("camera.txt");
    std::fs::write(
        &commands,
        "camera 1\npath coast pause\nat 3013 1284\npan 50 3030 1341\nend\n\
         path incomplete\nat 20 20\nhold 300\n\
         path port\nat 2995 1428\nhold 50\nend\n\
         path long\nat 100 200\nhold 600000\nend\n\
         path elsewhere\nat 100 2048\nhold 500\nend\n",
    )
    .unwrap();
    #[cfg(feature = "scene")]
    std::fs::write(
        data.join("scenes.txt"),
        "scenes 1\nscene offmap\nat 100 2048 1.0 4000\nreturn 1000\nend\n",
    )
    .unwrap();
    camera::select(std::slice::from_ref(&dir));
    #[cfg(feature = "scene")]
    std::fs::remove_file(data.join("scenes.txt")).unwrap();
    std::fs::remove_file(commands).unwrap();
    std::fs::remove_dir(data).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

fn through(slot: usize, a: usize) {
    type Call = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
    let call = unsafe { std::mem::transmute::<usize, Call>(memory::read(slot).unwrap()) };
    assert_eq!(unsafe { call(a, 1, 2, 4) }, a ^ 7);
}

#[test]
fn one_order_per_shot_and_no_carry_over_between_campaigns() {
    let camera = block(0x800);
    let screen = block(0x800);
    let map = block(0x80);
    let game = block(0x600);
    let settings = block(0x280);
    let country = block(0x240);
    let ai = block(0x240);
    let country_flags = country + 0x230;
    let global_flags = game + BUILDS[0].global_flags;
    let mut table = [0usize; 95];
    table[4] = pass as *const () as usize;
    table[BUILDS[0].session_slot] = session as *const () as usize;
    table[38] = get_camera as *const () as usize;
    table[39] = table[38];
    table[72] = toggle as *const () as usize;
    table[94] = paused as *const () as usize;
    let table = leak(table);
    let server_table = leak([0]);
    let server = leak([server_table]);
    let session_addr = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    let hourly = leak([pass as *const () as usize]);
    let frame = table + 8 * 4;
    unsafe {
        put(global_flags, store(&[]));
        put(game + 0x2d0, leak([ai, country]));
        put(game + 0x2dc, 2i32);
        put(game + 0x4b0, 42i32);
        put(ai + 8, 73i32);
        put(
            ai + 0x230,
            store(&[("hse_camera_play_coast", 1), ("hse_scene_play_offmap", 1)]),
        );
        put(country + 8, 42i32);
        put(screen, table);
        put(screen + 8, session_addr);
        put(screen + 0x760, camera);
        put(map + 0x40, [5632u32, 2048]);
        put(map + 0x4c, 1u8);
    }
    position(camera, [200.0, 188.0, 170.0]);
    let build = Build {
        hourly_slot: hourly,
        hourly: at(pass as *const () as usize),
        in_game_screen: leak([screen]),
        in_game_screen_table: table,
        get_session: at(session as *const () as usize),
        single_player_server_table: server_table,
        game_state: leak([game]),
        text_of_token: at(text_of_token as *const () as usize),
        flag_clear: at(flag_clear as *const () as usize),
        on_action_database: leak([country_flags]),
        on_action_find: at(find as *const () as usize),
        on_action_fire: at(fire as *const () as usize),
        scope_new: at(new_scope as *const () as usize),
        scope_drop: at(drop_scope as *const () as usize),
        scope_set_country: at(set_country as *const () as usize),
        scope_set_state: at(set_state as *const () as usize),
        scope_state_offset: None,
        session_server: 0x40,
        flag_stride: 0x30,
        flag_value: 0x28,
        ..BUILDS[0]
    };
    let places = camera::Places {
        update: build.hourly,
        get_camera: at(get_camera as *const () as usize),
        place: build.get_session,
        constrain: at(camera_method as *const () as usize),
        rebuild: at(camera_method as *const () as usize),
        project: at(camera_method as *const () as usize),
        wrap: at(centre as *const () as usize),
        toggle: at(toggle as *const () as usize),
        paused: at(paused as *const () as usize),
        checks: Box::leak(Box::new([build.get_session])),
        settings: leak([settings]),
        map: leak([map]),
        input,
        ..camera::PLACES[0]
    };
    let load_page = callback::entry(load as *const () as usize);
    unsafe {
        hour::install(0, &build).unwrap();
        hour::watch_load(&at(load_page)).unwrap();
    }
    type Load = unsafe extern "system" fn(usize, usize, usize) -> u8;
    let load = unsafe { std::mem::transmute::<usize, Load>(load_page) };
    let mut wrong = places;
    wrong.place.print ^= 1;
    assert!(unsafe { camera::install_at(0, &build, &wrong) }.is_err());
    let mut wrong = places;
    wrong.rebuild.print ^= 1;
    assert!(unsafe { camera::install_at(0, &build, &wrong) }.is_err());
    assert_eq!(memory::read::<usize>(frame), Some(places.update.rva));
    unsafe { camera::install_at(0, &build, &places).unwrap() };
    hour::subscribe(events::after_hour);
    select_paths();

    let targets = || std::mem::take(&mut *TARGETS.lock().unwrap());
    let finished = || std::mem::take(&mut *FINISHED.lock().unwrap());
    let render = || through(frame, screen);
    let tick = || through(hourly, 0);
    let pause = || memory::read::<[u8; 2]>(screen + 0x6d9).unwrap();
    let arm = || {
        unsafe { put(country_flags, store(&[("hse_camera_play_coast", 1)])) };
        tick();
    };
    let finish = || {
        std::thread::sleep(std::time::Duration::from_millis(55));
        render();
        render();
    };
    #[cfg(feature = "scene")]
    {
        // A scripted opening can put the request on the player before
        // the first hour. No ground or date callback has run either.
        unsafe {
            put(game + build.map.states, leak([0usize, block(0x800)]));
            put(game + build.map.state_count, 2i32);
            put(screen + 0x6d9, [1u8, 1]);
            put(country_flags, store(&[("hse_scene_play_offmap", 1)]));
        }
        // The invalid route must reach its skipped action once with the
        // correct ROOT, without advancing the clock or polling input.
        render();
        assert_eq!(finished(), [(4, 42)]);
        assert_eq!(pause(), [1, 1]);
        assert_eq!(std::mem::take(&mut *CLEARED.lock().unwrap()).len(), 1);
        unsafe { put(country_flags, store(&[])) };
    }
    render();
    assert!(finished().is_empty());
    assert!(targets().is_empty());
    assert_eq!(POLLS.load(Ordering::SeqCst), 0);
    // AI requests stay present throughout, even alongside the human's cue.
    // Neither an observer nor a different local country may consume them.
    for viewer in [0i32, 42] {
        unsafe { put(game + 0x4b0, viewer) };
        tick();
        render();
        assert!(CLEARED.lock().unwrap().is_empty());
        assert!(finished().is_empty() && targets().is_empty());
        assert_eq!(POLLS.load(Ordering::SeqCst), 0);
    }
    for speed in [5.0f32, 50.0, 95.0] {
        let manual = [1u8, 1];
        unsafe {
            put(settings + 0x25c, [speed, 100.0]);
            put(screen + 0x6d9, if speed == 50.0 { manual } else { [0, 0] });
        }
        arm();
        assert_eq!(pause(), if speed == 50.0 { manual } else { [1, 0] });
        assert_eq!(CLEARED.lock().unwrap().len(), 1);
        render();
        assert_eq!(targets(), [[3013.0, 188.0, 1254.0]]);
        if speed == 95.0 {
            // Player takes over the pause during the shot.
            unsafe { put(screen + 0x6d9, manual) };
        }
        finish();
        assert_eq!(targets(), [[3030.0, 188.0, 1311.0]]);
        assert_eq!(pause(), if speed == 5.0 { [0, 0] } else { manual });
        assert_eq!(
            memory::read::<[f32; 2]>(settings + 0x25c),
            Some([speed, 100.0])
        );
        assert!(finished().is_empty());
        unsafe { put(screen + 0x6d9, [0u8, 0]) };
        tick();
        assert_eq!(finished(), [(1, 42), (2, 42)]);
        render();
        assert!(targets().is_empty());
        tick();
        render();
        assert_eq!(pause(), [0, 0]);
        finish();
        assert_eq!(targets(), [[2995.0, 188.0, 1398.0]; 2]);
        tick();
        assert_eq!(finished(), [(1, 42), (3, 42)]);
        CLEARED.lock().unwrap().clear();
    }

    // Escape in a frame stops before placement and never fires the next shot.
    // A manual pause taken after the shot started belongs to the player.
    for (signal, manual) in [(1, false), (1, true), (2, false), (3, false), (5, false)] {
        arm();
        render();
        assert_eq!(targets().len(), 1);
        if manual {
            unsafe { put(screen + 0x6d9, [1u8, 1]) };
        }
        INPUT.store(signal, Ordering::SeqCst);
        render();
        INPUT.store(0, Ordering::SeqCst);
        assert_eq!(pause(), if manual { [1, 1] } else { [0, 0] });
        unsafe { put(screen + 0x6d9, [0u8, 0]) };
        tick();
        tick();
        render();
        assert!(targets().is_empty());
        assert!(finished().is_empty());
    }

    // Reject a drag or background request. Recent input is allowed to
    // settle without moving or pausing. Further typing cancels the request.
    for signal in [2, 3, 4] {
        INPUT.store(signal, Ordering::SeqCst);
        arm();
        render();
        assert_eq!(pause(), [0, 0]);
        INPUT.store(5, Ordering::SeqCst);
        render();
        INPUT.store(0, Ordering::SeqCst);
        render();
        assert_eq!(pause(), [0, 0]);
        assert!(targets().is_empty());
    }
    // An unpause before the request can settle across an hour. Release the
    // pause from the hour that actually started playback.
    INPUT.store(4, Ordering::SeqCst);
    arm();
    tick();
    INPUT.store(0, Ordering::SeqCst);
    render();
    assert_eq!(pause(), [1, 0]);
    assert_eq!(targets().len(), 1);
    INPUT.store(1, Ordering::SeqCst);
    render();
    INPUT.store(0, Ordering::SeqCst);
    assert_eq!(pause(), [0, 0]);

    // A nested game callback starts another shot during placement. The
    // interrupted frame cannot requeue itself or finish the replacement.
    arm();
    unsafe {
        put(screen + 0x6d9, [0u8, 0]);
        put(country_flags, store(&[("hse_camera_play_port", 1)]));
    }
    HOUR_DURING_MOVE.store(hourly, Ordering::SeqCst);
    render();
    assert_eq!(targets(), [[3013.0, 188.0, 1254.0]]);
    render();
    finish();
    assert_eq!(targets(), [[2995.0, 188.0, 1398.0]; 2]);
    tick();
    assert_eq!(finished(), [(1, 42), (3, 42)]);
    CLEARED.lock().unwrap().clear();

    // A very fast clock cannot chain a finished shot into another before
    // the player has had even one normal update.
    arm();
    render();
    std::thread::sleep(std::time::Duration::from_millis(55));
    render();
    assert_eq!(targets().len(), 2);
    tick();
    tick();
    assert_eq!(finished(), [(1, 42), (2, 42)]);
    render();
    render();
    assert!(targets().is_empty());

    // A replacement that would reset the budget is consumed, never queued.
    unsafe { put(country_flags, store(&[("hse_camera_play_port", 1)])) };
    tick();
    render();
    std::thread::sleep(std::time::Duration::from_millis(1));
    unsafe { put(country_flags, store(&[("hse_camera_play_long", 1)])) };
    tick();
    finish();
    assert_eq!(targets(), [[2995.0, 188.0, 1398.0]; 2]);
    tick();
    assert_eq!(finished(), [(1, 42), (3, 42)]);
    render();
    assert!(targets().is_empty());

    // Competing orders, out-of-map endpoint and a simultaneous global stop.
    for flags in [
        store(&[("hse_camera_play_coast", 1), ("hse_camera_play_port", 1)]),
        store(&[("hse_camera_play_elsewhere", 1)]),
    ] {
        unsafe { put(country_flags, flags) };
        tick();
        render();
        assert!(targets().is_empty());
        assert_eq!(pause(), [0, 0]);
    }
    let stop = store(&[("hse_camera_stop", 1)]);
    unsafe { put(global_flags, stop) };
    arm();
    render();
    assert!(targets().is_empty());
    assert_eq!(memory::read::<i32>(stop + 20), Some(0));

    // Add a stop inside the same store while paused, before another hour.
    arm();
    let entry = memory::read::<[usize; 3]>(store(&[("hse_camera_stop", 1)])).unwrap();
    unsafe { put(stop, entry) };
    render();
    assert_eq!(pause(), [0, 0]);
    assert!(targets().is_empty());
    tick();

    // With no new campaign, retain the active shot and release only its own pause.
    arm();
    assert_eq!(unsafe { load(frame, screen, 0) }, 0);
    assert_eq!(pause(), [1, 0]);
    assert!(targets().is_empty());
    render();
    finish();
    assert_eq!(targets().len(), 2);
    assert_eq!(pause(), [0, 0]);

    // Reuse every address. Neither a pending completion nor the next shot
    // should unpause or move the loaded campaign.
    assert_eq!(unsafe { load(frame, screen, 1) }, 1);
    tick();
    assert!(finished().is_empty());
    arm();
    assert_eq!(unsafe { load(frame, screen, 1) }, 1);
    render();
    assert!(targets().is_empty());
    assert_eq!(pause(), [1, 0]);
    unsafe { put(screen + 0x6d9, [0u8, 0]) };
    tick();
    assert!(finished().is_empty());

    // A replacement save, camera or server must never inherit motion or unpause.
    for (slot, replacement) in [
        (global_flags, store(&[])),
        (screen + 0x760, block(0x800)),
        (server, 0),
    ] {
        let previous = memory::read::<usize>(slot).unwrap();
        arm();
        unsafe { put(slot, replacement) };
        render();
        assert_eq!(pause(), [1, 0]);
        unsafe { put(slot, previous) };
        render();
        assert!(targets().is_empty());
        unsafe { put(screen + 0x6d9, [0u8, 0]) };
    }

    arm();
    render();
    assert_eq!(targets().len(), 1);
    unsafe { put(camera + 0x6a4, 101.0f32) };
    render();
    assert_eq!(pause(), [0, 0]);
    assert!(targets().is_empty());
    arm();
    unsafe { put(table + 8 * 38, 0usize) };
    render();
    assert!(targets().is_empty());
    tick();
    assert!(finished().is_empty());
    unsafe {
        camera::uninstall();
        hour::uninstall();
    }
    assert_eq!(memory::read::<usize>(frame), Some(places.update.rva));
}
