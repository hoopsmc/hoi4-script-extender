//! Both hooks run for real, against a small stand-in for the game's engine.
#![cfg(all(windows, feature = "general"))]

mod common;

use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use winmm::build_table::{BUILDS, Build, Code};
use winmm::{captures, core_code, events, hour, memory};
use windows_sys::Win32::System::Memory::{MEM_COMMIT, PAGE_EXECUTE_READWRITE, VirtualAlloc};

const DATABASE: usize = 0x1234;
const LIST: usize = 0x5678;
static SETTER: AtomicUsize = AtomicUsize::new(0);
static PROVINCES: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static SEEN: Mutex<Vec<[i32; 3]>> = Mutex::new(Vec::new());
static IN_TICK: AtomicUsize = AtomicUsize::new(0);

type Setter = unsafe extern "system" fn(usize, *const i32, usize, usize) -> usize;

fn change(province: usize, tag: i32) {
    let setter: Setter = unsafe { std::mem::transmute(SETTER.load(SeqCst)) };
    unsafe { setter(province, &tag, 1, 0) };
}

/// The game's hour: province 0 falls to country 7, province 1 "changes" to its own controller.
unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    IN_TICK.store(1, SeqCst);
    let provinces = PROVINCES.lock().unwrap().clone();
    change(provinces[0], 7);
    change(provinces[1], 5);
    IN_TICK.store(0, SeqCst);
    a + 1
}
unsafe extern "system" fn scope_new(scope: *mut u8, seed: i32) -> usize {
    assert!(seed >= 0);
    unsafe { scope.write_bytes(0, 0xb0) };
    0
}
unsafe extern "system" fn scope_drop(scope: *mut u8) {
    unsafe { scope.write_bytes(0xdd, 0xb0) };
}
unsafe extern "system" fn set_country(scope: *mut u8, tag: *const i32, _: bool) -> usize {
    unsafe { scope.add(8).cast::<i32>().write(*tag) };
    1
}
unsafe extern "system" fn set_state(scope: *mut u8, id: i32, _: bool) -> usize {
    unsafe { scope.add(0xa8).cast::<i32>().write(id) };
    2
}
unsafe extern "system" fn find(database: usize, name: *const [usize; 4]) -> usize {
    assert_eq!(database, DATABASE);
    let [pointer, _, length, capacity] = unsafe { *name };
    assert!(capacity > 15);
    let name = unsafe { std::slice::from_raw_parts(pointer as *const u8, length) };
    if name == captures::NAME.as_bytes() { LIST } else { 0x9999 }
}
unsafe extern "system" fn fire(_: usize, list: usize, root: *mut u8, _: bool) -> usize {
    assert_eq!(list, LIST);
    assert_eq!(IN_TICK.load(SeqCst), 0, "fired inside the game's own loop");
    unsafe {
        let from = root.add(0x20).cast::<*mut u8>().read();
        let place = from.add(0x20).cast::<*mut u8>().read();
        SEEN.lock().unwrap().push([
            root.add(8).cast::<i32>().read(),
            from.add(8).cast::<i32>().read(),
            place.add(0xa8).cast::<i32>().read(),
        ]);
    }
    // A mod may change provinces from inside the event. That must not start a chain.
    change(PROVINCES.lock().unwrap()[1], 9);
    0
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}

fn at(function: usize) -> Code {
    Code::of(function, memory::read(function).unwrap())
}
fn leak<const N: usize>(words: [usize; N]) -> usize {
    Box::leak(Box::new(words)).as_ptr() as usize
}

#[test]
fn a_captured_province_reaches_the_script_after_the_hour_and_only_in_single_player() {
    if common::no_game() {
        return;
    }
    // The real first instructions of the game's function, then: controller = *tag, return.
    let mut code = common::real(&BUILDS[0].set_controller)[..15].to_vec();
    code.extend([0x8b, 0x02, 0x89, 0x81, 0x88, 0x01, 0, 0, 0xc3]);
    let page = unsafe {
        VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize
    };
    unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page as *mut u8, code.len()) };
    SETTER.store(page, SeqCst);

    let state = leak([0usize; 32]);
    unsafe { ((state + BUILDS[0].state_id) as *mut i32).write(271) };
    let province = |controller: i32| {
        let province = leak([0usize; 64]);
        unsafe {
            ((province + 0x188) as *mut i32).write(controller);
            ((province + BUILDS[0].province_state) as *mut usize).write(state);
        }
        province
    };
    *PROVINCES.lock().unwrap() = vec![province(3), province(5)];

    let single = leak([0usize; 2]);
    let server = leak([single]);
    let the_session = leak([0, 0, 0, 0, 0, 0, 0, 0, server]);
    let mut table = [0usize; BUILDS[0].session_slot + 1];
    table[BUILDS[0].session_slot] = session as *const c_void as usize;
    let table = leak(table);
    let screen = leak([table, the_session]);
    let slot = leak([hourly as *const c_void as usize]);

    let build = Build {
        token_of_text: at(scope_drop as *const c_void as usize),
        text_of_token: at(scope_drop as *const c_void as usize),
        flag_clear: at(scope_drop as *const c_void as usize),
        hourly_slot: slot,
        hourly: at(hourly as *const c_void as usize),
        load_game: at(hourly as *const c_void as usize),
        set_controller: at(page),
        scope_new: at(scope_new as *const c_void as usize),
        scope_drop: at(scope_drop as *const c_void as usize),
        scope_set_country: at(set_country as *const c_void as usize),
        scope_set_state: at(set_state as *const c_void as usize),
        scope_state_offset: None,
        on_action_find: at(find as *const c_void as usize),
        on_action_fire: at(fire as *const c_void as usize),
        on_action_database: leak([DATABASE]),
        game_state: leak([leak([0usize; 0x300 / 8])]),
        in_game_screen: leak([screen]),
        in_game_screen_table: table,
        get_session: at(session as *const () as usize),
        single_player_server_table: single,
        session_server: 0x40,
        ..BUILDS[0]
    };
    let tick = || {
        let hourly: unsafe extern "system" fn(usize, usize, usize, usize) -> usize =
            unsafe { std::mem::transmute(memory::read::<usize>(slot).unwrap()) };
        unsafe { hourly(41, 0, 0, 0) }
    };

    unsafe { hour::install(0, &build).unwrap() };
    core_code(0, &build).unwrap();
    unsafe { captures::install(0, &build).unwrap() };
    hour::subscribe(events::after_hour);
    // Outside an hour, for example while a save loads, nothing is sent.
    change(PROVINCES.lock().unwrap()[0], 4);
    assert_eq!(tick(), 42);
    assert_eq!(*SEEN.lock().unwrap(), [[7, 4, 271]]);
    assert_eq!(memory::read::<i32>(PROVINCES.lock().unwrap()[0] + 0x188), Some(7));

    // In a closed state the game itself changes the provinces each night. That is no capture.
    let definition = leak([0usize; 64]);
    unsafe { ((definition + build.map.definition_impassable) as *mut u8).write(1) };
    unsafe { ((state + build.map.state_definition) as *mut usize).write(definition) };
    change(PROVINCES.lock().unwrap()[0], 4);
    tick();
    assert_eq!(SEEN.lock().unwrap().len(), 1);
    unsafe { ((state + build.map.state_definition) as *mut usize).write(0) };

    // The same in multiplayer: the province changes, no event.
    change(PROVINCES.lock().unwrap()[0], 4);
    change(PROVINCES.lock().unwrap()[1], 5);
    unsafe { (server as *mut usize).write(slot) };
    tick();
    assert_eq!(SEEN.lock().unwrap().len(), 1);

    // Our own hook does not disturb a check. A second one at the same place is refused.
    captures::check(0, &build).unwrap();
    assert!(!unsafe { memory::redirect(page + 4, 14, page) });
    unsafe { captures::uninstall() };
    // Somebody else was there first: the extender stays out.
    unsafe { memory::write(page, &[0x90], true) };
    assert!(captures::check(0, &build).is_err());
    unsafe { memory::write(page, &common::real(&BUILDS[0].set_controller)[..1], true) };
    unsafe { hour::uninstall() };
    captures::check(0, &build).unwrap();
}
