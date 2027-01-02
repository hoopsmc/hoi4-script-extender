//! A stand-in game: a flag store in the game's layout, divisions found by their numbers and a path
//! function that empties or fills the path.

use super::*;
use crate::build_table::BUILDS as GAME;

const COMPACT: usize = 0x18;

#[repr(C)]
struct Store {
    table: usize,
    rows: *mut u8,
    count: u64,
}

struct World {
    // As an address, so that the world may stand in a static.
    names: Vec<String>,
    units: Vec<(Id, usize)>,
    store: usize,
    paths: Vec<(usize, u32, usize)>,
}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn world<T>(act: impl FnOnce(&mut World) -> T) -> T {
    act(WORLD.lock().unwrap().as_mut().unwrap())
}

unsafe extern "system" fn token_of(out: *mut i32, text: *const (*const u8, usize)) -> *mut i32 {
    let (start, length) = unsafe { *text };
    let name = unsafe { String::from_utf8_lossy(std::slice::from_raw_parts(start, length)).into_owned() };
    let token = world(|w| match w.names.iter().position(|n| *n == name) {
        Some(known) => known,
        None => {
            w.names.push(name);
            w.names.len() - 1
        }
    });
    unsafe { out.write(9000 + token as i32) };
    out
}

unsafe extern "system" fn text_of(token: i32) -> usize {
    let name = world(|w| w.names[token as usize - 9000].clone());
    let bytes: &'static [u8] = Box::leak(name.into_bytes().into_boxed_slice());
    Box::leak(Box::new([bytes.as_ptr() as usize, 0, bytes.len(), bytes.len().max(16)])) as *const _ as usize
}

fn rows(store: *mut Store) -> Vec<(i32, [u8; COMPACT])> {
    let count = unsafe { ((*store).count >> 32) as usize };
    (0..count)
        .map(|i| {
            let row = unsafe { *(*store).rows.add(i * COMPACT).cast::<[u8; COMPACT]>() };
            (i32::from_le_bytes(row[8..12].try_into().unwrap()), row)
        })
        .collect()
}

fn write(store: *mut Store, rows: &[(i32, [u8; COMPACT])]) {
    for (i, (token, row)) in rows.iter().enumerate() {
        let mut row = *row;
        row[8..12].copy_from_slice(&token.to_le_bytes());
        unsafe { (*store).rows.add(i * COMPACT).cast::<[u8; COMPACT]>().write(row) };
    }
    unsafe { (*store).count = (rows.len() as u64) << 32 };
}

unsafe extern "system" fn set_flag(store: *mut Store, token: i32) -> *mut u8 {
    let mut all = rows(store);
    let place = all.iter().position(|row| row.0 == token).unwrap_or(all.len());
    if place == all.len() {
        all.push((token, [0; COMPACT]));
        write(store, &all);
    }
    unsafe { (*store).rows.add(place * COMPACT) }
}

unsafe extern "system" fn clear(store: *mut Store, token: i32) {
    let mut all = rows(store);
    all.retain(|row| row.0 != token);
    write(store, &all);
}

unsafe extern "system" fn find_unit(id: *const Id) -> usize {
    let id = unsafe { *id };
    world(|w| w.units.iter().find(|unit| unit.0 == id).map_or(0, |unit| unit.1 + REFERENCE))
}

unsafe extern "system" fn set_path(unit: usize, path: *const Path, _: usize, clear: usize, _: usize) -> usize {
    let length = unsafe { (*path).length };
    world(|w| w.paths.push((unit, length, clear)));
    unsafe { ((unit + PATH_LENGTH) as *mut i32).write(length as i32) };
    0
}

const ARMY: usize = 0x2b21890;
const ORDER: usize = 0x100;

fn division(id: Id) -> usize {
    let unit = Box::leak(Box::new([0u64; 0x60])).as_mut_ptr() as usize;
    unsafe {
        (unit as *mut usize).write(ARMY);
        ((unit + ID) as *mut Id).write(id);
    }
    world(|w| w.units.push((id, unit)));
    unit
}

fn scope(id: Id) -> usize {
    let scope = Box::leak(Box::new([0u64; 0x20])).as_mut_ptr() as usize;
    unsafe { ((scope + SCOPE_UNIT) as *mut Id).write(id) };
    scope
}

/// Addresses are absolute: the stand-in game starts at 0.
fn game() -> At {
    let rows = Box::leak(vec![0u8; 64 * COMPACT].into_boxed_slice()).as_mut_ptr();
    let store = Box::into_raw(Box::new(Store { table: 0, rows, count: 0 }));
    let state = Box::leak(Box::new([0usize; 80]));
    state[0x218 / 8] = store as usize;
    let pointer = Box::leak(Box::new(state.as_ptr() as usize));
    let at = |function: *const ()| code(function as usize, 0);
    let build = Box::leak(Box::new(Build {
        game_state: pointer as *const usize as usize,
        global_flags: 0x218,
        token_of_text: at(token_of as *const ()),
        text_of_token: at(text_of as *const ()),
        flag_clear: at(clear as *const ()),
        flag_stride: COMPACT,
        flag_value: 0x14,
        ..GAME[0]
    }));
    *WORLD.lock().unwrap() = Some(World { names: Vec::new(), units: Vec::new(), store: store as usize, paths: Vec::new() });
    SET_PATH.store(set_path as *const () as usize, SeqCst);
    let places = Places {
        set_path: at(set_path as *const ()),
        set_flag: at(set_flag as *const ()),
        find: at(find_unit as *const ()),
        army_table: ARMY,
        orders: &[ORDER],
    };
    At { base: 0, build, places }
}

#[test]
fn one_division_is_marked_held_and_forgotten_when_gone() {
    let at = game();
    let (first, second) = ([41, 7], [41, 8]);
    let one = division(first);
    let two = division(second);
    unsafe { ((one + PATH_LENGTH) as *mut i32).write(2) };

    unsafe { change(at, true, "chained", scope(first)) };
    assert!(marked(at, "chained", scope(first)));
    assert!(!marked(at, "chained", scope(second)), "only the marked one");
    assert!(!marked(at, "other", scope(first)));
    assert_eq!(flags::global(at.base, at.build)[0].value, 1);
    // `chained` does not hold by itself.
    assert!(!refused(at, one, ORDER + 5));
    assert!(world(|w| w.paths.is_empty()));

    // Switched on by the mod's flag: orders are refused, other calls and a retreat pass.
    let token = unsafe { flags::token_of(at.base, at.build, "hse_mark_holds_chained") };
    unsafe { set_flag(world(|w| w.store as *mut Store), token) };
    assert!(refused(at, one, ORDER + 5));
    assert!(!refused(at, two, ORDER + 5));
    assert!(!refused(at, one, 0x999), "combat gives its paths through other calls");
    unsafe { ((one + FALLING_BACK[0]) as *mut u8).write(1) };
    assert!(!refused(at, one, ORDER + 5), "a retreat is left alone");
    unsafe { change(at, true, "chained", scope(first)) };
    assert!(world(|w| w.paths.is_empty()), "a retreat is not stopped");
    unsafe { ((one + FALLING_BACK[0]) as *mut u8).write(0) };

    // Marking a division on the march ends the march.
    unsafe { change(at, true, "held", scope(first)) };
    assert_eq!(world(|w| w.paths.clone()), [(one, 0, 1)]);

    unsafe { change(at, false, "chained", scope(first)) };
    unsafe { change(at, false, "held", scope(first)) };
    assert!(!marked(at, "chained", scope(first)));
    assert!(!refused(at, one, ORDER + 5));

    // A mark of a division that is gone goes, the others stay.
    unsafe { change(at, true, "held", scope(first)) };
    unsafe { change(at, true, "held", scope(second)) };
    world(|w| w.units.retain(|unit| unit.0 != first));
    unsafe { forget(at) };
    let left: Vec<_> = flags::global(at.base, at.build).iter().map(|f| f.name.to_string()).collect();
    assert_eq!(left, ["hse_mark_holds_chained", "hse_div_held_41_8"]);
    assert!(!marked(at, "held", scope(first)), "no division in the scope");
}

#[test]
fn script_forms_and_marks_are_read() {
    assert_eq!(asked(Some(0), "chained"), Some((Ask::Mark, "chained")));
    assert_eq!(asked(Some(2), "chained"), Some((Ask::Marked, "chained")));
    assert_eq!(asked(None, "unmark chained"), Some((Ask::Unmark, "chained")));
    assert_eq!(asked(None, "marked a_b"), Some((Ask::Marked, "a_b")));
    assert_eq!(asked(None, "something else"), None);
    assert!(sound("iron_2") && !sound("") && !sound("Iron chain"));
    assert_eq!(parts(&flag("iron_chain", [41, 7])), Some(("iron_chain", [41, 7])));
}
