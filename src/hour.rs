//! The moment after each hour of game time, when none of the game's own loops runs any more.
//! The core also observes a successful load before the next game hour.

use crate::build_table::{Build, Code};
use crate::log;
use crate::memory::{self, read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
type GetSession = unsafe extern "system" fn(usize) -> usize;
type Load = unsafe extern "system" fn(usize, usize, usize) -> u8;
/// Gets the image base, the build, and whether the session is single player. If not, it must not act.
pub type After = unsafe fn(usize, &Build, bool);

struct Hook {
    base: usize,
    build: Build,
    original: usize,
    load: Option<usize>,
    screen: usize,
    pending: Option<Entry>,
    /// The shared campaign whose map was put back to the game's own.
    shared: Option<Campaign>,
    after: Vec<After>,
}

static HOOK: Mutex<Option<Hook>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static LOAD_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static LOADING: AtomicBool = AtomicBool::new(false);
static RECONCILING: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicUsize = AtomicUsize::new(0);
static RUNNING: AtomicBool = AtomicBool::new(false);
static REFUSED: AtomicBool = AtomicBool::new(false);

/// True while the game computes an hour.
pub fn running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

pub fn stands(base: usize, code: &Code) -> bool {
    memory::code_at(base + code.rva).is_some_and(|bytes| Code::of(code.rva, bytes).print == code.print)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let original = base + build.hourly.rva;
    let slot = base + build.hourly_slot;
    if read::<usize>(slot) != Some(original) || !stands(base, &build.hourly) {
        return Err("another program already took the hourly tick".into());
    }
    if session_function(base, build).is_none() || !stands(base, &build.get_session) {
        return Err("the game's session function is not as expected".into());
    }
    ORIGINAL.store(original, Ordering::SeqCst);
    let mut hook = HOOK.lock().map_err(|_| "internal lock")?;
    if !unsafe { memory::replace_pointer(slot, original, detour as Four as usize) } {
        return Err("the hourly tick could not be hooked".into());
    }
    *hook = Some(Hook {
        base, build: *build, original, load: None, screen: 0, pending: None, shared: None, after: Vec::new(),
    });
    drop(hook);
    log::line("hook: hourly tick");
    Ok(())
}

/// Watch the operation called by Load or Continue. Browsing the list
/// of saves and reading their headers must leave the current game alone.
///
/// # Safety
/// As [`install`]. The first 16 bytes at this entry are whole instructions
/// that save registers without any relative addresses.
pub unsafe fn watch_load(code: &Code) -> Result<(), String> {
    const ENTRY: usize = 16;
    let mut slot = HOOK.lock().map_err(|_| "internal lock")?;
    let hook = slot.as_mut().ok_or("the clock is not installed")?;
    if hook.load.is_some() || !stands(hook.base, code) {
        return Err("the game's load function is not as expected".into());
    }
    let target = hook.base + code.rva;
    let original = memory::trampoline(target, ENTRY).ok_or("no memory for the load hook")?;
    LOAD_ORIGINAL.store(original, Ordering::SeqCst);
    if !unsafe { memory::redirect(target, ENTRY, load_game as Load as usize) } {
        return Err("the load function could not be hooked".into());
    }
    hook.load = Some(target);
    drop(slot);
    log::line("hook: load game");
    Ok(())
}

pub fn subscribe(after: After) {
    if let Ok(mut hook) = HOOK.lock()
        && let Some(hook) = hook.as_mut()
    {
        hook.after.push(after);
    }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut hook) = HOOK.lock()
        && let Some(hook) = hook.take()
    {
        if let Some(target) = hook.load {
            unsafe { memory::restore(target) };
        }
        let slot = hook.base + hook.build.hourly_slot;
        unsafe { memory::replace_pointer(slot, detour as Four as usize, hook.original) };
    }
}

unsafe extern "system" fn detour(a: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    before_frame();
    if loading() || RUNNING.swap(true, Ordering::SeqCst) {
        return unsafe { original(a, b, c, d) };
    }
    let result = unsafe { original(a, b, c, d) };
    RUNNING.store(false, Ordering::SeqCst);
    let hook = HOOK.lock().ok().and_then(|hook| {
        hook.as_ref().map(|hook| (hook.base, hook.build, hook.after.clone()))
    });
    let Some((base, build, after)) = hook else { return result };
    let now = unsafe { session(base, &build) };
    let single = single_player(now, base, &build);
    if !single && !REFUSED.swap(true, Ordering::SeqCst) {
        log::line("SHARED GAME: rules are off on this computer. Pictures use existing flags. \
                   Trigger files keep the answers they had at launch.");
    }
    for after in after {
        unsafe { after(base, &build, single) };
    }
    result
}

/// The running session, or 0.
pub fn current_session() -> usize {
    let place = HOOK.lock().ok().and_then(|hook| hook.as_ref().map(|hook| (hook.base, hook.build)));
    place.map_or(0, |(base, build)| unsafe { session(base, &build) })
}

/// A successful load can reuse every address, including the flag stores.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Campaign {
    generation: usize,
    screen: usize,
    session: usize,
    game: usize,
    flags: usize,
    states: usize,
}

pub(crate) fn campaign() -> Option<(Campaign, bool)> {
    if loading() {
        return None;
    }
    let (base, build) = HOOK.lock().ok()?.as_ref().map(|h| (h.base, h.build))?;
    let (mut now, single) = snapshot(base, &build)?;
    if single {
        // A paused focus, trade or order can arrive before the first frame.
        // Assign it to this campaign now. Apply the map only on the game thread.
        let mut slot = HOOK.lock().ok()?;
        if loading() || now.generation != generation() {
            return None;
        }
        observe_screen(slot.as_mut()?, &mut now);
    }
    Some((now, single))
}

fn snapshot(base: usize, build: &Build) -> Option<(Campaign, bool)> {
    let screen = read::<usize>(base + build.in_game_screen)?;
    let session = unsafe { session_of(screen, base, build) };
    let game = read::<usize>(base + build.game_state)?;
    if session == 0 || game == 0 {
        return None;
    }
    let flags = read::<usize>(game.checked_add(build.global_flags)?)?;
    let states = read::<usize>(game.checked_add(build.map.states)?)?;
    let generation = generation();
    let source = Campaign { generation, screen, session, game, flags, states };
    Some((source, single_player(session, base, build)))
}

/// During front-end construction the screen and state table can arrive in
/// different frames. Do not lose the old stripe list in between them.
pub(crate) fn paint_campaign() -> Option<(Campaign, bool)> {
    let current = campaign()?;
    // A shared game has no map to restore first, only pictures to draw.
    (!current.1 || HOOK.lock().ok()?.as_ref()?.pending.is_none()).then_some(current)
}

/// A shared load can leave a private map pass pending indefinitely. The local
/// cursor can still read flags once the exact shared campaign has been drawn.
pub(crate) fn paint_source(campaign: Campaign) -> Option<(usize, Build)> {
    let hooks = HOOK.lock().ok()?;
    let h = hooks.as_ref()?;
    let ready = h.pending.is_none() || h.shared == Some(campaign);
    (ready && !loading() && !running()).then_some((h.base, h.build))
}

pub(crate) fn loading() -> bool {
    LOADING.load(Ordering::SeqCst) || RECONCILING.load(Ordering::SeqCst)
}

pub(crate) fn generation() -> usize {
    GENERATION.load(Ordering::SeqCst)
}

/// Distinguish a saved game from entry via New Game. Loading can complete
/// before the front end creates a campaign screen or binds its server.
#[derive(Clone, Copy)]
enum Entry {
    Saved(Option<Campaign>),
    New,
}

fn observe_screen(hook: &mut Hook, now: &mut Campaign) {
    if hook.load.is_none() || hook.screen == now.screen {
        return;
    }
    hook.screen = now.screen;
    if !matches!(hook.pending, Some(Entry::Saved(_))) {
        now.generation = GENERATION.fetch_add(1, Ordering::SeqCst).wrapping_add(1);
        hook.pending = Some(Entry::New);
    }
}

/// Called only by the game's own load, paint and clock callbacks. Keep the
/// request until a real map of the player's own exists. Never call subscribers here.
fn reconcile(base: usize, build: &Build) {
    let Some((mut now, single)) = snapshot(base, build) else {
        if let Ok(mut slot) = HOOK.lock()
            && let Some(h) = slot.as_mut()
        {
            h.screen = 0;
        }
        return;
    };
    if !single {
        return shared(base, build, now);
    }
    let entry = {
        let Ok(mut slot) = HOOK.lock() else { return };
        let Some(h) = slot.as_mut() else { return };
        if h.load.is_none() {
            return;
        }
        observe_screen(h, &mut now);
        let Some(reason) = h.pending else { return };
        // At some menu transitions the table is attached a frame later.
        if now.states == 0 || crate::world::states(base, build).is_empty() {
            return;
        }
        h.pending = None;
        now.generation = generation();
        reason
    };
    match entry {
        Entry::Saved(Some(old)) => {
            let same = |a, b| if a == b { "same" } else { "new" };
            log::line(&format!(
                "load: {} session {}, game {}, flags {}, states {}",
                now.generation, same(old.session, now.session), same(old.game, now.game),
                same(old.flags, now.flags), same(old.states, now.states),
            ));
        }
        Entry::Saved(None) => log::line(&format!("load: {} no previous campaign", now.generation)),
        Entry::New => log::line(&format!("campaign: {} entered", now.generation)),
    }
    crate::world::forget_provinces();
    if matches!(entry, Entry::Saved(_)) {
        crate::time::no_pause::loaded(base, build);
        crate::weather::loaded(base, build);
        #[cfg(feature = "camera")]
        crate::camera::effects::loaded(base, build);
        #[cfg(feature = "scene")]
        crate::river_colour::loaded(base, build);
    }
    unsafe {
        crate::map::after_load(base, build, true);
        crate::border::after_hour(base, build, true);
        crate::tunnel::after_hour(base, build, true);
        crate::ground::after_load(base, build, now, true);
    }
    log::line(match entry {
        Entry::Saved(_) => "load: map restored",
        Entry::New => "campaign: map restored",
    });
}

/// Takes back what an earlier campaign of this run changed on the map, once and before the first
/// shared hour, and draws the pictures of the save. The pending request stays: a private campaign
/// looks like this for a moment until its server is bound, and gets its own pass then.
fn shared(base: usize, build: &Build, now: Campaign) {
    #[cfg(feature = "scene")]
    crate::river_colour::clear();
    let done = |h: &Hook| h.load.is_none() || h.shared == Some(now);
    if now.states == 0 || HOOK.lock().ok().is_none_or(|h| h.as_ref().is_none_or(done))
        || crate::world::states(base, build).is_empty()
    {
        return;
    }
    if let Ok(mut slot) = HOOK.lock() && let Some(h) = slot.as_mut() {
        h.shared = Some(now);
    }
    crate::world::forget_provinces();
    unsafe {
        // A visual launch never installed these modules or changed a private map.
        if !crate::stubs::pictures_only() {
            crate::map::after_load(base, build, false);
            crate::border::after_hour(base, build, false);
            crate::tunnel::after_hour(base, build, false);
        }
        crate::ground::after_load(base, build, now, false);
    }
}

/// The menu can go by without drawing a map. An existing file or UI callback
/// may observe the missing screen even when its address is later reused.
/// Only remember the gap. Never touch the world on a file-reading thread.
pub(crate) fn observe_menu() {
    if !loading() && let Ok(mut slot) = HOOK.try_lock()
        && let Some(h) = slot.as_mut()
        && h.screen != 0 && read::<usize>(h.base + h.build.in_game_screen) == Some(0)
    {
        h.screen = 0;
        #[cfg(feature = "lua")]
        crate::lua::windows::game::reset();
        #[cfg(feature = "scene")]
        crate::river_colour::clear();
    }
}

/// Usually just compare the screen pointer. No world scan on ordinary frames.
pub(crate) fn before_frame() {
    if loading() || running() {
        return;
    }
    let place = HOOK.lock().ok().and_then(|slot| {
        let h = slot.as_ref()?;
        h.load?;
        let screen = read::<usize>(h.base + h.build.in_game_screen).unwrap_or(0);
        (h.pending.is_some() || screen != h.screen).then_some((h.base, h.build))
    });
    let Some((base, build)) = place else { return };
    if RECONCILING.swap(true, Ordering::SeqCst) {
        return;
    }
    if !LOADING.load(Ordering::SeqCst) {
        reconcile(base, &build);
    }
    RECONCILING.store(false, Ordering::SeqCst);
}

unsafe extern "system" fn load_game(controller: usize, save: usize, tag: usize) -> u8 {
    let original = unsafe { std::mem::transmute::<usize, Load>(LOAD_ORIGINAL.load(Ordering::SeqCst)) };
    let place = HOOK.lock().ok().and_then(|slot| slot.as_ref().map(|h| (h.base, h.build)));
    let Some((base, build)) = place else { return unsafe { original(controller, save, tag) } };
    #[cfg(feature = "camera")]
    crate::camera::effects::cancel();
    if LOADING.swap(true, Ordering::SeqCst) {
        return unsafe { original(controller, save, tag) };
    }
    #[cfg(feature = "lua")]
    crate::lua::windows::game::reset();
    #[cfg(feature = "scene")]
    crate::camera::scene::on_load();
    #[cfg(feature = "scene")]
    crate::camera::companions::clear();
    #[cfg(feature = "scene")]
    crate::river_colour::clear();
    let before = snapshot(base, &build).map(|(campaign, _)| campaign);
    // The game can paint during the load. Do not hold a lock across its call.
    let result = unsafe { original(controller, save, tag) };
    if result != 0 {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        #[cfg(feature = "camera")]
        crate::time::pause_hold::on_load();
        if let Ok(mut slot) = HOOK.lock()
            && let Some(hook) = slot.as_mut()
        {
            hook.pending = Some(Entry::Saved(before));
        }
        reconcile(base, &build);
        if HOOK.lock().ok().is_some_and(|s| s.as_ref().is_some_and(|h| h.pending.is_some())) {
            log::line("load: waiting for the map");
        }
    }
    LOADING.store(false, Ordering::SeqCst);
    result
}

/// Check the live session for UI callbacks that can run before the next hourly tick.
pub fn is_single_player() -> bool {
    if loading() {
        return false;
    }
    let place = HOOK.lock().ok().and_then(|hook| hook.as_ref().map(|hook| (hook.base, hook.build)));
    place.is_some_and(|(base, build)| {
        let now = unsafe { session(base, &build) };
        single_player(now, base, &build)
    })
}

fn session_function(base: usize, build: &Build) -> Option<usize> {
    let table = base + build.in_game_screen_table;
    read::<usize>(table + 8 * build.session_slot)
        .filter(|&get| get != 0 && get == base + build.get_session.rva)
}

unsafe fn session(base: usize, build: &Build) -> usize {
    let screen = read::<usize>(base + build.in_game_screen).unwrap_or(0);
    unsafe { session_of(screen, base, build) }
}

unsafe fn session_of(screen: usize, base: usize, build: &Build) -> usize {
    let table = base + build.in_game_screen_table;
    if screen == 0 || read::<usize>(screen) != Some(table) {
        return 0;
    }
    let Some(get) = session_function(base, build) else { return 0 };
    unsafe { std::mem::transmute::<usize, GetSession>(get)(screen) }
}

/// A visual launch never enables rules, even if a private session opens first.
fn single_player(session: usize, base: usize, build: &Build) -> bool {
    !crate::stubs::pictures_only()
        && session != 0
        && read::<usize>(session + build.session_server)
            .filter(|&server| server != 0)
            .and_then(read::<usize>)
            == Some(base + build.single_player_server_table)
}
