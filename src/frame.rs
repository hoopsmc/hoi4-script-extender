//! The game's input processing, once in every picture of a campaign, also while the game is paused.
//! It belongs to the core: modules that need the game's main thread between two hours share this hook.

use crate::build_table::{Build, code};
use crate::moments::{self, Hook, Placed};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

/// input(screen, left button is up)
type Input = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

const BUILDS: &[(&str, crate::build_table::Code)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    code(0x7e6140, 0x48fa_c62f_1302_7b4a),
)];
const LENGTH: usize = 16;

/// What a module does before and after the game handles the input of one picture. Both get the
/// image base, the build and the campaign screen.
#[derive(Clone, Copy)]
pub struct Step {
    pub name: &'static str,
    pub before: Option<unsafe fn(usize, &Build, usize)>,
    pub after: Option<unsafe fn(usize, &Build, usize)>,
}

struct State {
    base: usize,
    build: Build,
    steps: Vec<Step>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn add(base: usize, build: &Build, step: Step) -> Result<(), String> {
    let mut state = STATE.lock().map_err(|_| "internal lock")?;
    if state.is_none() {
        let place = *moments::places(BUILDS, build.sha256)?;
        let hooks = [Hook {
            name: "input of a picture",
            place,
            length: LENGTH,
            detour: input as Input as usize,
            original: &ORIGINAL,
        }];
        unsafe { PLACED.install(base, &hooks)? };
        *state = Some(State { base, build: *build, steps: Vec::new() });
    }
    if let Some(state) = state.as_mut() {
        state.steps.push(step);
    }
    Ok(())
}

/// # Safety
/// As [`add`].
pub unsafe fn remove(name: &str) {
    let Ok(mut state) = STATE.lock() else { return };
    let Some(known) = state.as_mut() else { return };
    known.steps.retain(|step| step.name != name);
    if known.steps.is_empty() {
        unsafe { PLACED.uninstall() };
        *state = None;
    }
}

unsafe extern "system" fn input(screen: usize, up: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Input>(ORIGINAL.load(SeqCst)) };
    let known = STATE
        .lock()
        .ok()
        .and_then(|s| s.as_ref().map(|s| (s.base, s.build, s.steps.clone())));
    let Some((base, build, steps)) = known else { return unsafe { original(screen, up, c, d) } };
    for step in &steps {
        if let Some(before) = step.before {
            unsafe { before(base, &build, screen) };
        }
    }
    let result = unsafe { original(screen, up, c, d) };
    for step in &steps {
        if let Some(after) = step.after {
            unsafe { after(base, &build, screen) };
        }
    }
    result
}
