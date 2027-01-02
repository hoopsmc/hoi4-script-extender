//! Reads variables of the script and writes global ones. It belongs to the core. The game's own
//! reader makes the target from a line of script, so a name means exactly what it means to a mod.

use crate::build_table::{Build, Code, code};
use crate::memory::read;
use crate::moments;
use std::cell::RefCell;
use std::collections::HashMap;

/// The game keeps a variable as a whole number of this many parts.
pub const ONE: i64 = 100_000;

const CHILDREN: usize = 0x8;
const CHILD_COUNT: usize = 0x14;
const BITS: usize = 0x24;
const FROM_TEXT: u32 = 0x800;
/// Inside `set_variable`: the variable that it sets.
const TARGET: usize = 0x58;
/// Inside `set_variable`: the value, and whether it is a formula.
const VALUE: usize = 0x128;
const VALUE_KIND: usize = 0x1f8;
const SEGMENT: usize = 0x118;

pub struct Places {
    block_new: Code,
    block_read: Code,
    block_drop: Code,
    text_drop: Code,
    variable_place: Code,
    variable_value: Code,
    set_variable_table: usize,
}

const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        block_new: code(0x107c6d0, 0xa148_d4e8_89c8_9089),
        block_read: code(0xa47ec0, 0x70cc_faec_dd76_71c8),
        block_drop: code(0x107c940, 0x60d3_e0d8_0296_fbf8),
        text_drop: code(0x11c4d0, 0x7cb5_5df3_5426_877c),
        variable_place: code(0xa40540, 0x93e3_8572_d622_a666),
        variable_value: code(0xa3fa40, 0x2d5f_c59d_7da5_71a7),
        set_variable_table: 0x2d253b0,
    },
)];

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    let p = moments::places(BUILDS, build.sha256)?;
    let places = [&p.block_new, &p.block_read, &p.block_drop, &p.text_drop, &p.variable_place, &p.variable_value];
    moments::check(base, places)
}

#[repr(C, align(16))]
struct Room([usize; 32]);

thread_local! {
    /// Read once for each name. The game knows the address of a block, so it never moves and is
    /// kept as long as the game runs.
    static TARGETS: RefCell<HashMap<&'static str, Option<usize>>> = RefCell::default();
    static SOURCES: RefCell<HashMap<String, Option<usize>>> = RefCell::default();
}

/// The number that the value half of a `set_variable` stands for now, in parts of [`ONE`].
///
/// # Safety
/// As [`set_global`]. `set_variable` is an effect that the game read, its value not a formula.
pub unsafe fn value_of(base: usize, build: &Build, set_variable: usize, scope: usize) -> Option<i64> {
    let p = moments::places(BUILDS, build.sha256).ok()?;
    type Value = unsafe extern "system" fn(usize, *mut i64, usize, usize, u8) -> usize;
    let mut number = 0i64;
    unsafe {
        std::mem::transmute::<usize, Value>(base + p.variable_value.rva)(set_variable + VALUE, &mut number, scope, 0, 1)
    };
    Some(number)
}

/// A name that may stand in a line of script: `x` or `global.x`.
pub fn is_name(name: &str) -> bool {
    let word = name.strip_prefix("global.").unwrap_or(name);
    !word.is_empty() && word.len() <= 64 && word.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Reads the variable `name` of `scope`, or `global.name`, in parts of [`ONE`]. A variable that
/// was never set is 0. `None`: the game does not take the name.
///
/// # Safety
/// As [`set_global`].
pub unsafe fn read_variable(base: usize, build: &Build, scope: usize, name: &str) -> Option<i64> {
    let p = moments::places(BUILDS, build.sha256).ok()?;
    if !is_name(name) {
        return None;
    }
    let known = SOURCES.with_borrow(|known| known.get(name).copied());
    let block = match known {
        Some(block) => block,
        None => {
            let block = unsafe { read_line(base, p, scope, &format!("set_variable = {{ hse_read = {name} }}")) }
                .filter(|&block| read::<u8>(block + VALUE_KIND) == Some(0));
            SOURCES.with_borrow_mut(|known| known.insert(name.to_owned(), block));
            block
        }
    };
    unsafe { value_of(base, build, block?, scope) }
}

/// Sets the global variable `name` to the whole number `value`. `scope` is any script scope.
///
/// # Safety
/// Only on the game's own thread, in a campaign, and only after [`check`] said yes.
pub unsafe fn set_global(base: usize, build: &Build, scope: usize, name: &'static str, value: i64) -> bool {
    let Ok(p) = moments::places(BUILDS, build.sha256) else { return false };
    let target = TARGETS.with_borrow_mut(|known| {
        *known.entry(name).or_insert_with(|| unsafe { target(base, p, scope, name) })
    });
    let Some(target) = target else { return false };
    type Place = unsafe extern "system" fn(usize, usize, usize) -> *mut i64;
    let place = unsafe {
        std::mem::transmute::<usize, Place>(base + p.variable_place.rva)(target, scope, 0)
    };
    if place.is_null() {
        return false;
    }
    unsafe { place.write(value.saturating_mul(ONE)) };
    true
}

unsafe fn target(base: usize, p: &Places, scope: usize, name: &str) -> Option<usize> {
    let line = format!("set_variable = {{ global.{name} = 0 }}");
    unsafe { read_line(base, p, scope, &line) }.map(|child| child + TARGET)
}

/// The same reading as `meta_effect` does: a list of one piece of text without a placeholder.
/// Gives the `set_variable` that the game made of the line.
unsafe fn read_line(base: usize, p: &Places, scope: usize, text: &str) -> Option<usize> {
    let block: &'static mut Room = Box::leak(Box::new(Room([0; 32])));
    let object = block.0.as_mut_ptr() as usize;
    let mut piece = [0usize; SEGMENT / 8];
    piece[0] = text.as_ptr() as usize;
    piece[2] = text.len();
    piece[3] = text.len();
    let pieces: [usize; 4] = [0, piece.as_ptr() as usize, 1 | 1 << 32, 0];
    let nothing = [0usize; 8];
    let mut written = [0usize; 4];
    type New = unsafe extern "system" fn(usize) -> usize;
    type ReadText = unsafe extern "system" fn(usize, usize, usize, usize, usize) -> usize;
    type Drop1 = unsafe extern "system" fn(usize);
    unsafe {
        std::mem::transmute::<usize, New>(base + p.block_new.rva)(object);
        let bits = (object + BITS) as *mut u32;
        bits.write(bits.read() | FROM_TEXT);
        std::mem::transmute::<usize, ReadText>(base + p.block_read.rva)(
            pieces.as_ptr() as usize,
            written.as_mut_ptr() as usize,
            object,
            scope,
            nothing.as_ptr() as usize,
        );
        std::mem::transmute::<usize, Drop1>(base + p.text_drop.rva)(written.as_mut_ptr() as usize);
    }
    let child = read::<i32>(object + CHILD_COUNT)
        .filter(|&count| count > 0)
        .and_then(|_| read::<usize>(object + CHILDREN))
        .and_then(read::<usize>)
        .filter(|&child| read::<usize>(child) == Some(base + p.set_variable_table));
    if child.is_none() {
        crate::log::line(&format!("the game did not take the line {text}"));
        unsafe { std::mem::transmute::<usize, Drop1>(base + p.block_drop.rva)(object) };
    }
    child
}
