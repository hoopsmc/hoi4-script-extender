//! Shared by the modules that report moments of the game: several hooks go in together, or none.

use crate::build_table::{Build, Code};
use crate::hour::stands;
use crate::memory::{self, read, read_into};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

pub type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

/// A function to hook. `length` covers whole instructions that do not depend on their address.
pub struct Hook {
    pub name: &'static str,
    pub place: Code,
    pub length: usize,
    pub detour: usize,
    pub original: &'static AtomicUsize,
}

/// What a module changed, with the bytes that stood there, to take it back.
pub struct Placed(Mutex<Vec<(usize, Vec<u8>)>>);

impl Placed {
    pub const fn new() -> Self {
        Self(Mutex::new(Vec::new()))
    }

    /// Changes all the places, or none.
    ///
    /// # Safety
    /// The game at `base` must be this build, and must not run yet.
    pub unsafe fn install(&self, base: usize, hooks: &[Hook]) -> Result<(), String> {
        check(base, hooks.iter().map(|hook| &hook.place))?;
        let mut old = Vec::new();
        for hook in hooks {
            let function = base + hook.place.rva;
            let mut bytes = vec![0u8; hook.length];
            if !read_into(function, &mut bytes) {
                return Err("a function could not be read".into());
            }
            old.push((function, bytes));
            let rest = memory::trampoline(function, hook.length).ok_or("no memory for the hook")?;
            hook.original.store(rest, Ordering::SeqCst);
        }
        let mut placed = self.0.lock().map_err(|_| "internal lock")?;
        for (hook, (function, bytes)) in hooks.iter().zip(old) {
            if !unsafe { memory::redirect(function, hook.length, hook.detour) } {
                unsafe { restore(&mut placed) };
                return Err("a function could not be hooked".into());
            }
            placed.push((function, bytes));
        }
        drop(placed);
        // A group that rolled back must not be reported as installed.
        for hook in hooks {
            crate::log::line(&format!("hook: {}", hook.name));
        }
        Ok(())
    }

    /// # Safety
    /// As [`Placed::install`].
    pub unsafe fn uninstall(&self) {
        if let Ok(mut placed) = self.0.lock() {
            unsafe { restore(&mut placed) };
        }
    }
}

impl Default for Placed {
    fn default() -> Self {
        Self::new()
    }
}

unsafe fn restore(placed: &mut Vec<(usize, Vec<u8>)>) {
    for (function, _) in placed.drain(..) {
        unsafe { memory::restore(function) };
    }
}

pub fn check<'a>(base: usize, places: impl IntoIterator<Item = &'a Code>) -> Result<(), String> {
    for place in places {
        if !stands(base, place) {
            return Err(format!("the game's code at {:#x} is not as expected", place.rva));
        }
    }
    Ok(())
}

/// The places of a module for one build.
pub fn places<T>(table: &'static [(&str, T)], sha256: &str) -> Result<&'static T, String> {
    let found = table.iter().find(|(build, _)| *build == sha256);
    found.map(|(_, places)| places).ok_or_else(|| "no places for this game version".into())
}

/// The pointers of one of the game's lists. Empty when the count makes no sense.
pub fn pointers(array: usize, count: usize) -> Vec<usize> {
    let count = read::<i32>(count).unwrap_or(0);
    let array = read::<usize>(array).unwrap_or(0);
    if !(1..=65_536).contains(&count) || array == 0 {
        return Vec::new();
    }
    let mut list = vec![0usize; count as usize];
    if read_into(array, &mut list) { list } else { Vec::new() }
}

/// A script name in one of the game's text objects, such as a focus id.
pub fn name_at(object: usize) -> Option<String> {
    crate::flags::text(object).filter(|name| is_name(name))
}

/// The script name for one of the game's numbers. `None` for anything that cannot be one, so that
/// a number read from the wrong place only loses the name.
///
/// # Safety
/// Only on the game's own thread.
pub unsafe fn token_name(base: usize, build: &Build, token: i32) -> Option<String> {
    unsafe { crate::flags::text_of(base, build, token) }.filter(|name| is_name(name))
}

fn is_name(name: &str) -> bool {
    let fits = |c: u8| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b'-');
    !name.is_empty() && name.bytes().all(fits)
}
