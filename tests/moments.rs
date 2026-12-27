//! The modules for moments of the game, against stand-ins for the game's functions. Each stand-in
//! begins with the bytes of the real function, so the same places and hooks are used as in the game.
#![cfg(all(windows, feature = "general"))]

mod common;

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
};
use winmm::build_table::{BUILDS, Build, Code};
use winmm::modules::Module;
use winmm::{events, hour, memory, modules};

const SIZE: usize = 0x3a5c000;
const LOAD: usize = 0x1f00;
type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
type Six = unsafe extern "system" fn(usize, usize, usize, usize, usize, usize) -> usize;

static ONE: Mutex<()> = Mutex::new(());
static TICK: Mutex<Option<Box<dyn FnOnce() + Send>>> = Mutex::new(None);
static NAMES: Mutex<Vec<String>> = Mutex::new(Vec::new());
static SEEN: Mutex<Vec<(String, Vec<i32>)>> = Mutex::new(Vec::new());
static TEXT: AtomicUsize = AtomicUsize::new(0);

/// Plain memory that stays for the whole test.
fn words<const N: usize>(values: &[(usize, usize)]) -> usize {
    let object = Box::leak(Box::new([0usize; N])).as_mut_ptr() as usize;
    for &(at, value) in values {
        unsafe { ((object + at) as *mut usize).write_unaligned(value) };
    }
    object
}
fn object(values: &[(usize, usize)]) -> usize {
    words::<256>(values)
}
fn number(at: usize, value: i32) {
    unsafe { (at as *mut i32).write_unaligned(value) };
}
fn country(tag: i32) -> usize {
    let country = object(&[]);
    number(country + 8, tag);
    country
}
fn unit(tag: i32) -> usize {
    let unit = object(&[]);
    number(unit + 0x19c, tag);
    unit
}
/// One of the game's lists: the pointer and, elsewhere, the count.
fn list(object_at: usize, array: usize, count: usize, entries: &[usize]) {
    let values: &'static mut [usize] = Box::leak(entries.to_vec().into_boxed_slice());
    unsafe { ((object_at + array) as *mut usize).write_unaligned(values.as_ptr() as usize) };
    number(object_at + count, entries.len() as i32);
}
fn name(text: &'static str) -> usize {
    assert!(text.len() < 16);
    let at = object(&[(16, text.len()), (24, 15)]);
    unsafe { std::ptr::copy_nonoverlapping(text.as_ptr(), at as *mut u8, text.len()) };
    at
}

struct Image {
    base: usize,
}

impl Image {
    fn new() -> Self {
        let base = unsafe {
            VirtualAlloc(std::ptr::null(), SIZE, MEM_RESERVE, PAGE_EXECUTE_READWRITE) as usize
        };
        assert_ne!(base, 0);
        Self { base }
    }
    fn put(&self, rva: usize, bytes: &[u8]) {
        assert!(rva <= SIZE && bytes.len() <= SIZE - rva, "outside the stand-in image");
        let at = (self.base + rva) as *const _;
        unsafe {
            assert!(!VirtualAlloc(at, bytes.len(), MEM_COMMIT, PAGE_EXECUTE_READWRITE).is_null());
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len());
        }
    }
    /// A function that does what the real first instructions do, takes it back and goes to `target`.
    fn function(&self, rva: usize, first: &[u8], back: &[u8], target: usize) {
        let mut code = [first, back, &[0x48, 0xb8]].concat();
        code.extend(target.to_le_bytes());
        code.extend([0xff, 0xe0]);
        self.put(rva, &code);
    }
    fn code(&self, rva: usize, target: usize) -> Code {
        self.function(rva, &[], &[0x90; 16], target);
        Code::of(rva, memory::read(self.base + rva).unwrap())
    }
    unsafe fn call(&self, rva: usize) -> Four {
        unsafe { std::mem::transmute::<usize, Four>(self.base + rva) }
    }
    fn load(&self, success: bool) {
        type Load = unsafe extern "system" fn(usize, usize, usize) -> u8;
        let run = unsafe { std::mem::transmute::<usize, Load>(self.base + LOAD) };
        assert_eq!(unsafe { run(0, 0, success as usize) }, success as u8);
    }
}

unsafe extern "system" fn loading(_: usize, _: usize, success: usize) -> u8 {
    success as u8
}

unsafe extern "system" fn hourly(a: usize, _: usize, _: usize, _: usize) -> usize {
    let task = TICK.lock().unwrap().take();
    if let Some(tick) = task {
        tick();
    }
    a
}
unsafe extern "system" fn scope_new(scope: *mut u8, _: i32) -> usize {
    unsafe { scope.write_bytes(0, 0xb0) };
    0
}
unsafe extern "system" fn scope_drop(_: *mut u8) {}
unsafe extern "system" fn set_country(scope: *mut u8, tag: *const i32, _: bool) -> usize {
    unsafe { scope.add(8).cast::<i32>().write(*tag) };
    1
}
unsafe extern "system" fn set_state(scope: *mut u8, id: i32, _: bool) -> usize {
    unsafe { scope.add(0xa8).cast::<i32>().write(id) };
    2
}
unsafe extern "system" fn find(_: usize, text: *const [usize; 4]) -> usize {
    let [pointer, second, length, capacity] = unsafe { *text };
    let inside = [pointer, second];
    let at = if capacity > 15 { pointer as *const u8 } else { inside.as_ptr().cast() };
    let text =
        String::from_utf8(unsafe { std::slice::from_raw_parts(at, length) }.to_vec()).unwrap();
    if text == "hse_on_nothing_at_all" {
        return 0;
    }
    let mut names = NAMES.lock().unwrap();
    names.push(text);
    names.len()
}
unsafe extern "system" fn fire(_: usize, list: usize, root: *mut u8, _: bool) -> usize {
    let mut chain = Vec::new();
    let mut scope = root;
    while !scope.is_null() {
        unsafe {
            let country = scope.add(8).cast::<i32>().read();
            chain.push(if country > 0 { country } else { scope.add(0xa8).cast::<i32>().read() });
            scope = scope.add(0x20).cast::<*mut u8>().read();
        }
    }
    let name = NAMES.lock().unwrap()[list - 1].clone();
    SEEN.lock().unwrap().push((name, chain));
    0
}
unsafe extern "system" fn session(screen: usize) -> usize {
    memory::read(screen + 8).unwrap()
}
unsafe extern "system" fn text_of_token(token: i32) -> usize {
    // 78 is for the war goals: the extender remembers the name of a number.
    assert!(token == 77 || token == 78);
    TEXT.load(SeqCst)
}
unsafe extern "system" fn nothing(_: usize, _: usize, _: usize, _: usize) -> usize {
    5
}
unsafe extern "system" fn nothing_six(
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    e: usize,
    f: usize,
) -> usize {
    assert_eq!((e, f), (55, 66));
    5
}
/// The stand-in's damage: the amount is the health that stays.
unsafe extern "system" fn damaging(
    building: usize,
    _: usize,
    health: usize,
    _: usize,
    e: usize,
    f: usize,
) -> usize {
    assert_eq!((e, f), (55, 66));
    unsafe {
        ((building + 0x42) as *mut i16).write(0);
        ((building + 0x48) as *mut i64).write(health as i64);
    }
    5
}
unsafe extern "system" fn set_level(status: usize, level: usize, _: usize, _: usize) -> usize {
    number(status + 0x174, level as i32);
    5
}

/// A single-player session around the module `name`, one hour of the game, and what reached script.
fn hour_of(
    name: &str,
    prepare: impl FnOnce(&Image, &mut Build),
    between: impl FnOnce(&Image),
    tick: impl FnOnce(&Image) + Send + 'static,
) -> Vec<(String, Vec<i32>)> {
    let module: &Module = modules::MODULES.iter().find(|module| module.name == name).unwrap();
    let install = |base: usize, build: &Build| unsafe { (module.install)(base, build).unwrap() };
    hours_of(1, install, module.uninstall, prepare, between, tick)
}

/// As [`hour_of`], for any number of hours and a module that is switched on by `install`.
fn hours_of(
    hours: usize,
    install: impl FnOnce(usize, &Build),
    uninstall: unsafe fn(),
    prepare: impl FnOnce(&Image, &mut Build),
    between: impl FnOnce(&Image),
    tick: impl FnOnce(&Image) + Send + 'static,
) -> Vec<(String, Vec<i32>)> {
    let _one = ONE.lock().unwrap_or_else(|one| one.into_inner());
    let image = Image::new();
    let base = image.base;
    // The two function tables stand inside the image, as in the game.
    let (table_at, single_at) = (0x2100, 0x2200);
    let server = words::<1>(&[(0, base + single_at)]);
    let the_session = object(&[(BUILDS[0].session_server, server)]);
    let screen = words::<2>(&[(0, base + table_at), (8, the_session)]);
    let mut build = Build { flag_stride: 0x30, flag_value: 0x28, ..BUILDS[0] };
    build.hourly = image.code(0x1000, hourly as *const () as usize);
    build.load_game = image.code(LOAD, loading as *const () as usize);
    build.scope_new = image.code(0x1100, scope_new as *const () as usize);
    build.scope_drop = image.code(0x1200, scope_drop as *const () as usize);
    build.scope_set_country = image.code(0x1300, set_country as *const () as usize);
    build.scope_set_state = image.code(0x1400, set_state as *const () as usize);
    build.scope_state_offset = None;
    build.on_action_find = image.code(0x1500, find as *const () as usize);
    build.on_action_fire = image.code(0x1600, fire as *const () as usize);
    build.text_of_token = image.code(0x1700, text_of_token as *const () as usize);
    let data = 0x2000;
    let put = |at: usize, value: usize| image.put(data + at, &value.to_le_bytes());
    put(0, base + 0x1000);
    put(8, 0x1234);
    put(16, screen);
    put(24, object(&[]));
    build.game_state = data + 24;
    build.hourly_slot = data;
    build.on_action_database = data + 8;
    build.in_game_screen = data + 16;
    build.get_session = image.code(0x1800, session as *const () as usize);
    image.put(table_at + build.session_slot * 8, &(base + build.get_session.rva).to_le_bytes());
    build.in_game_screen_table = table_at;
    build.single_player_server_table = single_at;
    prepare(&image, &mut build);

    NAMES.lock().unwrap().clear();
    SEEN.lock().unwrap().clear();
    unsafe {
        hour::install(base, &build).unwrap();
        hour::watch_load(&build.load_game).unwrap();
    }
    install(base, &build);
    hour::subscribe(events::after_hour);
    between(&image);
    let shared = Image { base };
    *TICK.lock().unwrap() = Some(Box::new(move || tick(&shared)));
    let hook: usize = memory::read(base + build.hourly_slot).unwrap();
    for _ in 0..hours {
        unsafe { std::mem::transmute::<usize, Four>(hook)(0, 0, 0, 0) };
    }
    unsafe {
        uninstall();
        hour::uninstall();
    }
    SEEN.lock().unwrap().clone()
}

fn seen(expected: &[(&str, &[i32])]) -> Vec<(String, Vec<i32>)> {
    expected.iter().map(|(name, chain)| (name.to_string(), chain.to_vec())).collect()
}

#[test]
fn inline_state_setter_resets_before_writing_the_state_id() {
    use events::Who::{Country, State};
    static RESETS: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "system" fn reset(scope: *mut u8) {
        RESETS.fetch_add(1, SeqCst);
        unsafe { scope.add(0xa8).cast::<i32>().write(0) };
    }
    unsafe fn uninstall() {}
    let out = hours_of(
        1,
        |_, _| {},
        uninstall,
        |image, build| {
            build.scope_set_state = image.code(0x1400, reset as *const () as usize);
            build.scope_state_offset = Some(0xa8);
        },
        |_| {},
        |_| events::note("hse_test_state_scope", &[Country(7), State(271), Country(4)]),
    );
    assert_eq!(RESETS.load(SeqCst), 1);
    assert_eq!(out, seen(&[("hse_test_state_scope", &[7, 271, 4])]));
}

#[test]
fn battles_tell_each_side_at_start_and_end() {
    if common::no_game() {
        return;
    }
    let places = &winmm::battles::BUILDS[0].1;
    let side = |tags: &[i32]| {
        let side = object(&[]);
        let units: Vec<usize> = tags.iter().map(|&tag| unit(tag)).collect();
        list(side, 0x20, 0x2c, &units);
        side
    };
    let (attack, defend) = (side(&[2, 2, 3]), side(&[4]));
    let state = object(&[]);
    number(state + 0x58, 271);
    let province = object(&[(0xc0, state)]);
    let combat = object(&[(0x28, attack), (0x30, defend), (0x38, province)]);
    let out = hour_of(
        "battles",
        |image, _| {
            let table = places.land_tables[0];
            unsafe { (combat as *mut usize).write(image.base + table) };
            // What takes back the first instructions.
            let back = [0x48, 0x81, 0xc4, 0xa0, 0, 0, 0, 0x5f];
            let first = common::real_more(&places.add_combat, 18);
            image.function(places.add_combat.rva, &first, &back, nothing as *const () as usize);
            let back = [0x48, 0x83, 0xc4, 0x20, 0x5f];
            let first = &common::real(&places.battle_end);
            image.function(places.battle_end.rva, first, &back, nothing as *const () as usize);
        },
        |_| {},
        move |image| unsafe {
            let places = &winmm::battles::BUILDS[0].1;
            assert_eq!(image.call(places.add_combat.rva)(province, combat, 0, 0), 5);
            // Every defender is gone when the battle ends.
            number(defend + 0x2c, 0);
            image.call(places.battle_end.rva)(combat, defend, attack, 0);
        },
    );
    assert_eq!(
        out,
        seen(&[
            ("hse_on_battle_started", &[2, 4, 271]),
            ("hse_on_battle_started", &[3, 4, 271]),
            ("hse_on_battle_started", &[4, 2, 271]),
            ("hse_on_battle_won", &[2, 4, 271]),
            ("hse_on_battle_won", &[3, 4, 271]),
            ("hse_on_battle_lost", &[4, 2, 271]),
        ])
    );
}

#[test]
fn a_finished_technology_is_reported_with_its_name() {
    if common::no_game() {
        return;
    }
    let places = &winmm::technology::BUILDS[0].1;
    let owner = object(&[(0x130, country(6))]);
    let status = object(&[(0x158, owner)]);
    number(status + 8, 77);
    let change = move |image: &Image, level: usize| unsafe {
        image.call(winmm::technology::BUILDS[0].1.set_level.rva)(status, level, 0, 0);
    };
    let out = hour_of(
        "technology",
        |image, _| {
            TEXT.store(name("radio"), SeqCst);
            let back = [0x48, 0x83, 0xc4, 0x30, 0x5e];
            let target = set_level as *const () as usize;
            image.function(places.set_level.rva, &common::real_more(&places.set_level, 17), &back, target);
        },
        // While a save loads.
        move |image| change(image, 1),
        move |image| {
            change(image, 2);
            change(image, 2);
        },
    );
    assert_eq!(
        out,
        seen(&[("hse_on_technology_finished", &[6]), ("hse_on_technology_finished_radio", &[6]),])
    );
}

#[test]
fn a_finished_focus_is_reported_with_its_name() {
    if common::no_game() {
        return;
    }
    let places = &winmm::focus::BUILDS[0].1;
    let progress = object(&[(8, country(6))]);
    let focus = object(&[]);
    unsafe {
        std::ptr::copy_nonoverlapping(name("GER_x") as *const u8, (focus + 0x18) as *mut u8, 32)
    };
    let out = hour_of(
        "focus",
        |image, _| {
            // pop r15, r14, r13, r12, rdi, rsi, rbx, rbp
            let back = [0x41, 0x5f, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5f, 0x5e, 0x5b, 0x5d];
            let first = common::real_more(&places.complete, 17);
            image.function(places.complete.rva, &first, &back, nothing as *const () as usize);
        },
        |_| {},
        move |image| unsafe {
            image.call(winmm::focus::BUILDS[0].1.complete.rva)(progress, focus, 0, 0);
        },
    );
    assert_eq!(
        out,
        seen(&[("hse_on_focus_finished", &[6]), ("hse_on_focus_finished_GER_x", &[6])])
    );
}

#[test]
fn finished_and_destroyed_buildings_name_country_state_and_type() {
    if common::no_game() {
        return;
    }
    let places = &winmm::construction::BUILDS[0].1;
    let construction = object(&[(0x2a8, country(6))]);
    let kind = object(&[]);
    number(kind + 8, 77);
    let building = |is_province: bool, where_: i32| {
        let location = object(&[]);
        number(location + 0x68, i32::from(is_province));
        number(location + 0x6c, where_);
        object(&[(0x1d8, location), (0x1e0, kind)])
    };
    let (in_state, in_province) = (building(false, 12), building(true, 900));
    let bombed = building(true, 900);
    number(bombed + 0x42, 1);
    // One state, number 34, with province 900.
    let province = object(&[]);
    number(province + BUILDS[0].map.province_id, 900);
    number(province + 0x188, 8);
    let state = object(&[]);
    number(state + 0x58, 34);
    list(state, BUILDS[0].map.state_provinces, BUILDS[0].map.state_province_count, &[province]);
    let game = object(&[]);
    list(game, BUILDS[0].map.states, BUILDS[0].map.state_count, &[0, state]);
    let out = hours_of(
        2,
        |base, build| unsafe { winmm::construction::install(base, build).unwrap() },
        winmm::construction::uninstall,
        |image, build| {
            image.put(0x3000, &game.to_le_bytes());
            build.game_state = 0x3000;
            TEXT.store(name("dockyard"), SeqCst);
            let back = [0x48, 0x83, 0xc4, 0x40, 0x41, 0x5e, 0x5f, 0x5d];
            // Return from the trampoline to the original RIP-relative LEA.
            let first = common::real_more(&places.level_done, 20);
            image.function(places.level_done.rva, &first, &back, nothing as *const () as usize);
            // Undo the pushes through byte 16 at the per-level damage entry.
            let back = [0x41, 0x5d, 0x41, 0x5c, 0x5f, 0x5e];
            let target = damaging as *const () as usize;
            image.function(places.damage.rva, &common::real(&places.damage), &back, target);
        },
        |_| {},
        move |image| unsafe {
            let done = image.call(winmm::construction::BUILDS[0].1.level_done.rva);
            done(construction, in_state, 0, 0);
            done(construction, in_province, 0, 0);
            let places = &winmm::construction::BUILDS[0].1;
            let damage: Six = std::mem::transmute(image.base + places.damage.rva);
            // The first hit leaves the level working, only the second ends it.
            assert_eq!(damage(bombed, 0, 5, 0, 55, 66), 5);
            damage(bombed, 0, 0, 0, 55, 66);
            damage(bombed, 0, 0, 0, 55, 66);
            // A loaded game can reuse the game object and leave both old objects readable.
            *TICK.lock().unwrap() = Some(Box::new(move || {
                let new_province = object(&[]);
                number(new_province + BUILDS[0].map.province_id, 900);
                number(new_province + 0x188, 9);
                let new_state = object(&[]);
                number(new_state + 0x58, 35);
                list(new_state, BUILDS[0].map.state_provinces, BUILDS[0].map.state_province_count, &[new_province]);
                list(game, BUILDS[0].map.states, BUILDS[0].map.state_count, &[0, new_state]);
                number(bombed + 0x42, 1);
                damage(bombed, 0, 0, 0, 55, 66);
            }));
        },
    );
    assert_eq!(
        out,
        seen(&[
            ("hse_on_building_finished", &[6, 12]),
            ("hse_on_building_finished_dockyard", &[6, 12]),
            ("hse_on_building_finished", &[6, 34]),
            ("hse_on_building_finished_dockyard", &[6, 34]),
            ("hse_on_building_destroyed", &[8, 34]),
            ("hse_on_building_destroyed_dockyard", &[8, 34]),
            ("hse_on_building_destroyed", &[9, 35]),
            ("hse_on_building_destroyed_dockyard", &[9, 35]),
        ])
    );
}

#[test]
fn divisions_are_reported_when_destroyed_and_when_deployed() {
    if common::no_game() {
        return;
    }
    let p = &winmm::divisions::BUILDS[0].1;
    let army = move |image: &Image, id: usize, tag: i32| {
        object(&[
            (0, image.base + p.army_table),
            (p.handle, id),
            (p.unit_owner, tag as usize),
            (p.template, object(&[])),
        ])
    };
    let out = hour_of(
        "divisions",
        |image, _| {
            let target = nothing as *const () as usize;
            image.function(p.remove.rva, &common::real(&p.remove), &[0x5d], target);
            let back = [0x48, 0x81, 0xc4, 0x40, 0x01, 0, 0, 0x5f, 0x5e, 0x5d];
            image.function(p.defer.rva, &common::real_more(&p.defer, 17), &back, target);
            let back = [0x48, 0x83, 0xc4, 0x58, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5f, 0x5b, 0x5d];
            image.function(p.add_unit.rva, &common::real_more(&p.add_unit, 17), &back, target);
            // Give the calls their actual addresses in the stand-in image.
            for (sites, target) in [
                (p.direct, p.remove.rva),
                (std::slice::from_ref(&p.drain), p.remove.rva),
                (p.queued, p.defer.rva),
                (p.additions, p.add_unit.rva),
            ] {
                for &site in sites {
                    let mut code = vec![0x48, 0x83, 0xec, 0x28, 0xe8];
                    code.extend(((target as i64 - (site + 5) as i64) as i32).to_le_bytes());
                    code.extend([0x48, 0x83, 0xc4, 0x28, 0xc3]);
                    image.put(site - 4, &code);
                }
            }
        },
        move |image| unsafe {
            let six = country(6);
            let other = army(image, 99, 6);
            // An unrecognized transfer, non-army and unrelated drain produce no event.
            image.call(p.add_unit.rva)(six, other, 0, 0);
            image.call(p.remove.rva)(0, other, 0, 0);
            image.call(p.drain - 4)(0, other, 0, 1);
            image.call(p.direct[0] - 4)(0, unit(8), 0, 1);
            let wrong_kind = army(image, 30, 6);
            number(wrong_kind + p.unit_type, 13);
            image.call(p.additions[0] - 4)(six, wrong_kind, 1, 0);
            image.call(p.direct[0] - 4)(0, wrong_kind, 0, 1);
            // Intel decoys share the army vtable. Neither they nor an incomplete
            // army with no template should produce a deployment or a loss.
            for (id, template) in [(31, object(&[(p.fake_intel, 1)])), (32, 0)] {
                let fake = army(image, id, 6);
                ((fake + p.template) as *mut usize).write_unaligned(template);
                image.call(p.additions[2] - 4)(six, fake, 0, 0);
                image.call(p.direct[0] - 4)(0, fake, 0, 1);
                image.call(p.queued[0] - 4)(0, fake, 0, 0);
                image.call(p.drain - 4)(0, fake, 0, 1);
            }
            for (i, &site) in p.additions.iter().enumerate() {
                let one = army(image, 10 + i, 6);
                image.call(site - 4)(six, one, 1, 0);
                image.call(site - 4)(six, one, 1, 0);
            }
        },
        move |image| unsafe {
            for (i, &site) in p.direct.iter().enumerate() {
                let one = army(image, 40 + i, 8);
                image.call(site - 4)(0, one, 0, 1);
                image.call(site - 4)(0, one, 0, 1);
            }
            for (i, &site) in p.queued.iter().enumerate() {
                let one = army(image, 80 + i, 9);
                image.call(site - 4)(0, one, 0, 0);
                image.call(p.drain - 4)(0, army(image, 80 + i + (1 << 32), 9), 0, 1);
                image.call(p.drain - 4)(0, one, 0, 1);
                image.call(p.drain - 4)(0, one, 0, 1);
            }
            image.call(p.queued[0] - 4)(0, army(image, 87, 7), 0, 0);
        },
    );
    let mut expected = vec![("hse_on_division_deployed".to_owned(), vec![6]); p.additions.len()];
    expected.extend(vec![("hse_on_division_destroyed".to_owned(), vec![8]); p.direct.len()]);
    expected.extend(vec![("hse_on_division_destroyed".to_owned(), vec![9]); p.queued.len()]);
    assert_eq!(out, expected);
}

#[test]
fn sunk_ships_and_naval_battles_are_reported() {
    if common::no_game() {
        return;
    }
    let places = &winmm::naval::BUILDS[0].1;
    let ship = unit(6);
    let sinker = object(&[]);
    number(sinker, 7);
    let leader = object(&[]);
    number(leader + 0x120, 7);
    let winners = object(&[]);
    list(winners, 0x118, 0x124, &[leader]);
    // No admiral: the ships say whose side it is.
    let losers = object(&[]);
    list(losers, 0x20, 0x2c, &[unit(6)]);
    let out = hour_of(
        "naval",
        |image, _| {
            // The 16th byte is "push rbp" or "push rdi": take it back.
            let first = &common::real(&places.ship_sunk);
            image.function(places.ship_sunk.rva, first, &[0x5d], nothing_six as *const () as usize);
            let first = &common::real(&places.side_result);
            image.function(places.side_result.rva, first, &[0x5f], nothing as *const () as usize);
        },
        |_| {},
        move |image| unsafe {
            let places = &winmm::naval::BUILDS[0].1;
            let sunk: Six = std::mem::transmute(image.base + places.ship_sunk.rva);
            assert_eq!(sunk(ship, 0, 0, sinker, 55, 66), 5);
            image.call(places.side_result.rva)(winners, 1, 0, 0);
            image.call(places.side_result.rva)(losers, 0, 0, 0);
        },
    );
    assert_eq!(
        out,
        seen(&[
            ("hse_on_ship_sunk", &[6, 7]),
            ("hse_on_naval_battle_won", &[7, 6]),
            ("hse_on_naval_battle_lost", &[6, 7]),
        ])
    );
}

#[test]
fn a_taken_decision_is_reported_also_from_a_pause() {
    if common::no_game() {
        return;
    }
    let places = &winmm::decisions::BUILDS[0].1;
    let old = object(&[(8, country(5))]);
    let decisions = object(&[(8, country(6))]);
    let decision = object(&[]);
    unsafe {
        std::ptr::copy_nonoverlapping(
            name("war_bonds") as *const u8,
            (decision + 0x120) as *mut u8,
            32,
        )
    };
    let out = hour_of(
        "decisions",
        |image, build| {
            // Exercise the real load entry and undo its seven pushes.
            let first = common::real(&BUILDS[0].load_game);
            let back = [0x41, 0x5f, 0x41, 0x5e, 0x41, 0x5d, 0x41, 0x5c, 0x5f, 0x5e, 0x5d];
            image.function(LOAD, &first, &back, loading as *const () as usize);
            build.load_game = Code::of(LOAD, first);
            let back = [0x48, 0x83, 0xc4, 0x20, 0x5f, 0x5e, 0x5d];
            let first = common::real_more(&places.take, 17);
            image.function(places.take.rva, &first, &back, nothing as *const () as usize);
        },
        move |image| unsafe {
            let take = image.call(winmm::decisions::BUILDS[0].1.take.rva);
            take(old, decision, 0, 0);
            // All stores kept their addresses. A failed second load must
            // leave the new game's decision in the queue.
            image.load(true);
            image.call(winmm::decisions::BUILDS[0].1.take.rva)(decisions, decision, 0, 0);
            image.load(false);
        },
        |_| {},
    );
    assert_eq!(
        out,
        seen(&[("hse_on_decision_taken", &[6]), ("hse_on_decision_taken_war_bonds", &[6]),])
    );
}

#[test]
fn a_chosen_focus_is_reported_as_started() {
    if common::no_game() {
        return;
    }
    let places = &winmm::focus_start::BUILDS[0].1;
    let focus = object(&[]);
    unsafe {
        std::ptr::copy_nonoverlapping(name("GER_y") as *const u8, (focus + 0x18) as *mut u8, 32)
    };
    let order = object(&[(0x28, 6), (0x30, focus)]);
    let out = hour_of(
        "focus_start",
        |image, _| {
            // The first load uses an image-relative address. The tag is nonzero
            // and the optional table is absent in this synthetic campaign.
            let first = common::real_more(&places.execute, 18);
            let displacement = i32::from_le_bytes(first[14..18].try_into().unwrap());
            let table = (places.execute.rva + first.len()).checked_add_signed(displacement as isize).unwrap();
            image.put(table, &0usize.to_le_bytes());
            let target = nothing as *const () as usize;
            image.function(places.execute.rva, &first, &[], target);
            let entry = image.base + places.execute.rva;
            image.put(places.slot, &entry.to_le_bytes());
        },
        // The player chooses in a pause.
        move |image| unsafe {
            let slot = image.base + winmm::focus_start::BUILDS[0].1.slot;
            let order_execute: Four = std::mem::transmute(memory::read::<usize>(slot).unwrap());
            assert_eq!(order_execute(order, 0, 0, 0), 5);
        },
        |_| {},
    );
    assert_eq!(out, seen(&[("hse_on_focus_started", &[6]), ("hse_on_focus_started_GER_y", &[6])]));
}

static POSTED: Mutex<Vec<Vec<usize>>> = Mutex::new(Vec::new());
static ORDER: AtomicUsize = AtomicUsize::new(0);
static ARMY: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn new_order(size: usize, _: usize, _: usize, _: usize) -> usize {
    assert!(size == 0x50 || size == 0x38);
    object(&[])
}
unsafe extern "system" fn source_order(
    order: usize,
    army: usize,
    source: usize,
    number_: usize,
    list_: *const [usize; 2],
) -> usize {
    let [units, counts] = unsafe { *list_ };
    let count = counts >> 32;
    let mut made = vec![1, order, army, source as u32 as usize, number_ as u32 as usize];
    made.extend((0..count).map(|at| memory::read::<usize>(units + 8 * at).unwrap()));
    POSTED.lock().unwrap().push(made);
    order
}
unsafe extern "system" fn target_order(order: usize, army: usize, n: usize, to: usize) -> usize {
    POSTED.lock().unwrap().push(vec![2, order, army, n as u32 as usize, to as u32 as usize]);
    order
}
/// The game carries the first order out: a new order of the army, with its source.
unsafe extern "system" fn posting(poster: usize, _: usize, at_once: usize, _: usize) -> usize {
    assert_eq!((poster, at_once & 0xff), (ORDER.load(SeqCst), 0));
    let army = ARMY.load(SeqCst);
    if memory::read::<i32>(army + 0xa4) == Some(0) {
        let order = object(&[]);
        number(order + 0x90, 800);
        number(order + 0x21c, 31);
        list(army, 0x98, 0xa4, &[order]);
    }
    0
}
unsafe extern "system" fn yes(_: usize, _: usize, _: usize, _: usize) -> usize {
    1
}
unsafe extern "system" fn whole_unit(unit: usize) -> usize {
    unit
}
unsafe extern "system" fn allowed_source(province: usize, army: usize) -> u8 {
    u8::from(army == ARMY.load(SeqCst)
        && memory::read::<i32>(province + BUILDS[0].map.province_id) == Some(800))
}
unsafe extern "system" fn allowed_target(order: usize, province: usize) -> u8 {
    u8::from(memory::read::<usize>(order + 0x38) == Some(ARMY.load(SeqCst))
        && memory::read::<i32>(order + 0x90) == Some(800)
        && memory::read::<i32>(province + BUILDS[0].map.province_id) == Some(900))
}
unsafe extern "system" fn no(_: usize, _: usize, _: usize, _: usize) -> usize {
    0
}
unsafe extern "system" fn poster(_: usize, _: usize, _: usize, _: usize) -> usize {
    ORDER.load(SeqCst)
}
unsafe extern "system" fn clearing(store: usize, token: usize, _: usize, _: usize) -> usize {
    assert!(token as u32 == 77 || token as u32 == 78);
    // The store's count of flags.
    number(store + 20, 0);
    0
}

#[test]
fn a_flag_plans_a_parachute_landing_in_two_orders() {
    if common::no_game() {
        return;
    }
    plan_landing(false);
    plan_landing(true);
}

fn plan_landing(reload: bool) {
    use winmm::drop;
    let army = object(&[]);
    number(army + 0x3c, 5);
    ARMY.store(army, SeqCst);
    let template = object(&[]);
    number(template + 0x5cc, 0x100);
    let division = |tag: i32| {
        let unit = object(&[(0xc0, army), (0x138, template)]);
        number(unit + 0x19c, tag);
        unit
    };
    let units = [division(5), division(6), division(5)];
    let base_province = object(&[]);
    number(base_province + BUILDS[0].map.province_id, 800);
    list(base_province, 0x110, 0x11c, &units);
    let target = object(&[]);
    number(target + BUILDS[0].map.province_id, 900);
    let state = object(&[]);
    list(state, BUILDS[0].map.state_provinces, BUILDS[0].map.state_province_count, &[base_province, target]);
    let store = object(&[]);
    let entry = object(&[]);
    number(entry + 8, 77);
    unsafe { ((store + 8) as *mut usize).write(entry) };
    number(store + 20, 1);
    let owner = country(5);
    unsafe { ((owner + 0x230) as *mut usize).write(store) };
    let game = words::<256>(&[]);
    list(game, BUILDS[0].map.states, BUILDS[0].map.state_count, &[state]);
    list(game, 0x2d0, 0x2dc, &[owner]);
    let takes = object(&[]);
    ORDER.store(takes, SeqCst);
    POSTED.lock().unwrap().clear();
    let units_at = [units[0], units[2]];
    let install = move |base: usize, _: &Build| {
        let image = Image { base };
        let real = &drop::BUILDS[0].1;
        let at = |rva: usize, to: usize| image.code(rva, to);
        let places: &'static drop::Places = Box::leak(Box::new(drop::Places {
            new: at(0x3000, new_order as *const () as usize),
            post: at(0x3100, posting as *const () as usize),
            source: at(0x3200, source_order as *const () as usize),
            target: at(0x3300, target_order as *const () as usize),
            may_start: at(0x3400, allowed_source as *const () as usize),
            may_land: at(0x3500, allowed_target as *const () as usize),
            in_transport: at(0x3600, no as *const () as usize),
            busy_with: at(0x3700, no as *const () as usize),
            movement_check: at(0x3800, no as *const () as usize),
            army_table: 0x3900,
            app: 0x3a00,
            ..*real
        }));
        for (slot, to) in [(5, yes as *const () as usize), (8, whole_unit as *const () as usize)] {
            image.put(0x3900 + 8 * slot, &to.to_le_bytes());
        }
        let app = words::<1>(&[(0, base + 0x3b00)]);
        image.put(0x3a00, &app.to_le_bytes());
        image.put(0x3b00 + 8 * 17, &(poster as *const () as usize).to_le_bytes());
        for unit in units {
            unsafe { (unit as *mut usize).write(base + 0x3900) };
        }
        unsafe { drop::install_places(base, places).unwrap() };
    };
    hours_of(
        3,
        install,
        drop::uninstall,
        move |image, build| {
            build.flag_clear = image.code(0x1900, clearing as *const () as usize);
            image.put(0x2300, &game.to_le_bytes());
            build.game_state = 0x2300;
            TEXT.store(name("hse_drop_900"), SeqCst);
        },
        |_| {},
        move |image| {
            if reload {
                // Same flag and all the same pointers, but another load.
                let image = Image { base: image.base };
                *TICK.lock().unwrap() = Some(Box::new(move || image.load(true)));
            }
        },
    );
    let posted = POSTED.lock().unwrap().clone();
    assert_eq!(posted.len(), 2, "{posted:?}");
    let mut first = vec![1, posted[0][1], army, 800, 0];
    first.extend(units_at);
    assert_eq!(posted[0], first);
    if reload {
        assert_eq!(posted[1][0], 1, "an old source was completed in another save");
        assert_eq!(memory::read::<i32>(store + 20), Some(1));
        return;
    }
    assert_eq!(posted[1], vec![2, posted[1][1], army, 31, 900]);
    // The flag is gone, so the third hour gave no further order.
    assert_eq!(memory::read::<i32>(store + 20), Some(0));
}

#[test]
fn an_ordered_trade_is_reported_with_buyer_and_seller() {
    if common::no_game() {
        return;
    }
    let places = &winmm::trade::BUILDS[0].1;
    let order = |amount: usize| object(&[(0x28, 6 | 7 << 32), (0x38, amount)]);
    let (bought, ended) = (order(8), order(0));
    let out = hour_of(
        "trade",
        |image, _| {
            // Undo the real stack allocation and restore RDI.
            let first = common::real_more(&places.execute, 17);
            let back = [0x48, 0x83, 0xc4, 0x20, 0x5f];
            let target = nothing as *const () as usize;
            image.function(places.execute.rva, &first, &back, target);
            let entry = image.base + places.execute.rva;
            image.put(places.slot, &entry.to_le_bytes());
        },
        // The player trades in a pause.
        move |image| unsafe {
            let slot = image.base + winmm::trade::BUILDS[0].1.slot;
            let order_execute: Four = std::mem::transmute(memory::read::<usize>(slot).unwrap());
            assert_eq!(order_execute(bought, 0, 0, 0), 5);
            assert_eq!(order_execute(ended, 0, 0, 0), 5);
        },
        |_| {},
    );
    assert_eq!(out, seen(&[("hse_on_trade_made", &[6, 7])]));
}

static GOALS: [AtomicUsize; 4] = [const { AtomicUsize::new(0) }; 4];
unsafe extern "system" fn goal_of(id: usize, _: usize, _: usize, _: usize) -> usize {
    let [number, kind] = memory::read::<[i32; 2]>(id).unwrap();
    assert_eq!(kind, 4713);
    GOALS[(number - 1036) as usize].load(SeqCst)
}

#[test]
fn a_country_learns_which_states_its_war_is_about() {
    if common::no_game() {
        return;
    }
    use winmm::war_goals;
    let states = [271, 835].map(|id| {
        let state = object(&[]);
        number(state + 0x58, id);
        state
    });
    let make_goal = |enemy: i32| {
        let value = object(&[]);
        number(value + 0x1c, 78);
        number(value + 0x20, 6);
        number(value + 0x24, enemy);
        value
    };
    let [goal, other, empty, stopped] = [7, 8, 9, 10].map(make_goal);
    list(goal, 0x30, 0x3c, &states);
    list(other, 0x30, 0x3c, &[states[1]]);
    for (slot, value) in GOALS.iter().zip([goal, other, empty, stopped]) {
        slot.store(value, SeqCst);
    }
    // Two relations point to the same multi-enemy war. One other war has ended.
    let (war, ended) = (object(&[]), object(&[(0x20, 1 << 8)]));
    let key = |n: usize| n | 4713 << 32;
    list(war, 0x140, 0x14c, &[key(1036), key(1037), key(1036)]);
    list(war, 0x158, 0x164, &[key(1038)]);
    list(ended, 0x140, 0x14c, &[key(1039)]);
    let relations = object(&[(0x1c0, war), (0x2c0, ended), (0x3c0, war)]);
    let diplomacy = object(&[(0x8, relations)]);
    number(diplomacy + 0x10, 4);
    let store = object(&[]);
    let entry = object(&[]);
    number(entry + 8, 78);
    unsafe { ((store + 8) as *mut usize).write(entry) };
    number(store + 20, 1);
    let owner = words::<1024>(&[(0x230, store), (0xf68, diplomacy)]);
    number(owner + 8, 6);
    let game = object(&[]);
    list(game, 0x2d0, 0x2dc, &[owner]);
    let install = |base: usize, _: &Build| {
        let find = Image { base }.code(0x3000, goal_of as *const () as usize);
        let places = war_goals::Places { find, proofs: &[], ..war_goals::BUILDS[0].1 };
        unsafe { war_goals::install_at(base, &places).unwrap() };
    };
    let out = hours_of(
        2,
        install,
        war_goals::uninstall,
        move |image, build| {
            build.flag_clear = image.code(0x1900, clearing as *const () as usize);
            image.put(0x2300, &game.to_le_bytes());
            build.game_state = 0x2300;
            let text = "hse_read_war_goals";
            let at = text.as_ptr() as usize;
            TEXT.store(object(&[(0, at), (16, text.len()), (24, 31)]), SeqCst);
        },
        |_| {},
        |_| {},
    );
    let kind = "hse_on_war_goal_state_hse_read_war_goals";
    assert_eq!(
        out,
        seen(&[
            ("hse_on_war_goal_state", &[6, 7, 271]),
            (kind, &[6, 7, 271]),
            ("hse_on_war_goal_state", &[6, 7, 835]),
            (kind, &[6, 7, 835]),
            ("hse_on_war_goals_read", &[6, 7]),
            ("hse_on_war_goal_state", &[6, 8, 835]),
            (kind, &[6, 8, 835]),
            ("hse_on_war_goals_read", &[6, 8]),
            ("hse_on_war_goals_read", &[6, 9]),
        ])
    );
}

#[cfg(feature = "campaign-memory")]
mod rules_common;

#[cfg(feature = "campaign-memory")]
#[test]
fn a_new_process_can_recall_one_choice_without_loading_a_save() {
    use std::os::windows::process::CommandExt;
    use std::{env, fs, path::PathBuf, process::Command};

    let Some(phase) = env::var_os("HSE_TEST_STORY_STEP") else {
        let root = env::temp_dir().join(format!("test-story-{}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let data = root.join("hoi4-script-extender");
        fs::create_dir(&data).unwrap();
        for step in ["first", "second"] {
            let code = Command::new(env::current_exe().unwrap())
                .args([
                    "--exact",
                    "a_new_process_can_recall_one_choice_without_loading_a_save",
                ])
                .creation_flags(0x0800_0000) // CREATE_NO_WINDOW
                .env("LOCALAPPDATA", &root)
                .env("HSE_TEST_STORY_STEP", step)
                .status()
                .unwrap();
            assert!(code.success());
            let n = fs::read_dir(data.join("memories")).unwrap().count();
            assert_eq!(n, usize::from(step == "first"));
        }
        fs::remove_dir(data.join("memories")).unwrap();
        fs::remove_dir(data).unwrap();
        fs::remove_dir(root).unwrap();
        return;
    };
    let root = PathBuf::from(env::var_os("LOCALAPPDATA").unwrap());
    assert_eq!(root.parent(), Some(env::temp_dir().as_path()));
    assert!(root.file_name().unwrap().to_string_lossy().starts_with("test-story-"));
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("examples/memory/hse_harbour");
    winmm::campaign_memory::select(&[folder]);
    let issue = |flag, value, response| {
        let store = rules_common::store(&[(flag, value)]);
        let who = country(5);
        let game = words::<256>(&[]);
        unsafe { rules_common::put(who + 0x230, store) };
        list(game, 0x310, 0x31c, &[who]);
        let got = hour_of(
            "campaign_memory",
            |image, build| {
                image.put(build.game_state, &game.to_le_bytes());
                build.text_of_token =
                    image.code(0x1900, rules_common::text_of_token as *const () as usize);
                build.flag_clear =
                    image.code(0x1a00, rules_common::flag_clear as *const () as usize);
            },
            |_| {},
            |_| {},
        );
        assert_eq!(got, seen(&[(response, &[5])]));
        assert_eq!(memory::read::<i32>(store + 20), Some(0));
    };
    if phase == "first" {
        issue(
            "hse_recall_demo_harbour",
            1,
            "hse_on_recall_demo_harbour_empty",
        );
        issue(
            "hse_remember_demo_harbour",
            2,
            "hse_on_remember_demo_harbour",
        );
    } else {
        assert_eq!(phase, "second");
        issue("hse_recall_demo_harbour", 1, "hse_on_recall_demo_harbour_2");
        issue("hse_forget_demo_harbour", 1, "hse_on_forget_demo_harbour");
        issue(
            "hse_recall_demo_harbour",
            1,
            "hse_on_recall_demo_harbour_empty",
        );
    }
}
