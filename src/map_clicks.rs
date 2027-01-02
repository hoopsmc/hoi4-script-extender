//! `hse_on_map_clicked` and `hse_on_map_right_clicked`: the local player's click on a province, at
//! once, also while the game is paused. ROOT = the player's country, FROM = the state of the
//! province (none at sea). The global variables `hse_clicked_province` and `hse_clicked_state`
//! are set before.
//!
//! Left: the game's own "clicked on a thing of the map", which it reaches only after windows, drag
//! frames and unit counters are sorted out. Right: the release of the button is taken out of the
//! game's input, so the game gives no order.

use crate::build_table::{Build, Code, code};
use crate::map_view::{self as map, Point};
use crate::events::{self, Who};
use crate::memory::{self, read};
use crate::moments::{self, Four, Hook, Placed};
use crate::{flags, frame, hour, script_vars};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};

pub const TRIGGER: &str = "hse_feature_map_clicks";
const LEFT: &str = "hse_map_clicks";
const RIGHT: &str = "hse_map_right_clicks";
/// The type that the game gives a thing on the map: a unit's counter.
const UNIT: i32 = 0;

/// The list of input of one picture, and what stands in one entry of it.
const EVENTS: usize = 0x768;
const ACTION: usize = 0x48;
const BUTTON: usize = 0x4c;
const DEVICE: usize = 0x7c;
const HANDLED: usize = 0x80;
const NEXT: usize = 0x90;
const MOUSE: i32 = 0;
const DOWN: i32 = 3;
const UP: i32 = 4;
const RIGHT_BUTTON: i32 = 2;
/// A right button that moved further is a drag and stays the game's.
const DRAG: i32 = 8;

const BUILDS: &[(&str, Code)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    code(0x1f77880, 0xe186_a65c_5496_33ae),
)];
const LENGTH: usize = 15;

static PLACED: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static LEFT_CLICK: AtomicBool = AtomicBool::new(false);
static RIGHT_PRESS: Mutex<Option<[i32; 2]>> = Mutex::new(None);
static RIGHT_CLICK: Mutex<Option<Point>> = Mutex::new(None);

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let place = *moments::places(BUILDS, build.sha256)?;
    map::check(base, build)?;
    script_vars::check(base, build)?;
    let hooks = [Hook {
        name: "click on the map",
        place,
        length: LENGTH,
        detour: clicked as Four as usize,
        original: &ORIGINAL,
    }];
    unsafe { PLACED.install(base, &hooks)? };
    let step = frame::Step { name: "map_clicks", before: Some(before), after: Some(after) };
    if let Err(reason) = unsafe { frame::add(base, build, step) } {
        unsafe { PLACED.uninstall() };
        return Err(reason);
    }
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe {
        frame::remove("map_clicks");
        PLACED.uninstall();
    }
}

unsafe extern "system" fn clicked(handler: usize, thing: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(SeqCst)) };
    if read::<i32>(thing + 8).is_some_and(|kind| kind != UNIT) {
        LEFT_CLICK.store(true, SeqCst);
    }
    unsafe { original(handler, thing, c, d) }
}

fn asked(base: usize, build: &Build, name: &str) -> bool {
    flags::global(base, build).iter().any(|flag| &*flag.name == name)
}

unsafe fn before(base: usize, build: &Build, screen: usize) {
    LEFT_CLICK.store(false, SeqCst);
    let Ok(mut right) = RIGHT_CLICK.lock() else { return };
    *right = None;
    let mut entry = read::<usize>(screen + EVENTS).unwrap_or(0);
    let mut listening = None;
    for _ in 0..256 {
        if entry == 0 {
            break;
        }
        let at = entry;
        entry = read::<usize>(at + NEXT).unwrap_or(0);
        if read::<i32>(at + DEVICE) != Some(MOUSE)
            || read::<u8>(at + HANDLED) != Some(0)
            || read::<i32>(at + BUTTON) != Some(RIGHT_BUTTON)
        {
            continue;
        }
        let action = read::<i32>(at + ACTION);
        if !matches!(action, Some(DOWN | UP)) {
            continue;
        }
        if !*listening.get_or_insert_with(|| {
            matches!(hour::campaign(), Some((_, true))) && asked(base, build, RIGHT)
        }) {
            return;
        }
        let Ok(mut press) = RIGHT_PRESS.lock() else { return };
        let point = unsafe { map::pointer_on_map(base, screen) };
        if action == Some(DOWN) {
            *press = point.map(|p| p.screen);
            continue;
        }
        let start = press.take();
        if let (Some(start), Some(point)) = (start, point)
            && (0..2).all(|i| (point.screen[i] - start[i]).abs() <= DRAG)
            && memory::writable(at + HANDLED, 1)
        {
            // The game skips an entry that a window already used.
            unsafe { ((at + HANDLED) as *mut u8).write(1) };
            *right = Some(point);
        }
    }
}

unsafe fn after(base: usize, build: &Build, screen: usize) {
    let right = RIGHT_CLICK.lock().ok().and_then(|mut right| right.take());
    if let Some(point) = right {
        unsafe { send(base, build, "hse_on_map_right_clicked", point) };
    }
    if LEFT_CLICK.swap(false, SeqCst)
        && asked(base, build, LEFT)
        && let Some(point) = unsafe { map::pointer_on_map(base, screen) }
    {
        unsafe { send(base, build, "hse_on_map_clicked", point) };
    }
}

unsafe fn send(base: usize, build: &Build, name: &str, point: Point) {
    let Some((campaign, true)) = hour::campaign() else { return };
    let Some(country) = map::player(base, build) else { return };
    if hour::running() || hour::paint_campaign() != Some((campaign, true)) {
        return;
    }
    let state = map::state_of(build, point.province);
    unsafe {
        events::with_country(base, build, country, |scope| {
            script_vars::set_global(base, build, scope, "hse_clicked_province", point.id.into());
            script_vars::set_global(base, build, scope, "hse_clicked_state", state.unwrap_or(0).into());
        });
    }
    let mut chain = vec![Who::Country(country)];
    chain.extend(state.map(Who::State));
    if unsafe { events::now(base, build, campaign, name.into(), &chain) } {
        // So that a ground colour which the click asked for shows while the game stands.
        #[cfg(feature = "scene")]
        crate::ground::after_scene_effect(base, build, campaign);
    }
}
