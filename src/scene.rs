//! A bounded round trip on the campaign map. The original screen update
//! always runs. Only the game thread moves the view or fires an on_action.
use super::scene_input::{self, Guard};
use super::scene_path::{self, Pose, Scene};
use super::{CURRENT, EYE, HOST, Host, PAUSED, PLAYING, QUIET_MS, TARGET, View};
use crate::memory::read;
use crate::{events, flags, hour, log};
use std::collections::{BTreeMap, VecDeque};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub(crate) const TRIGGER: &str = "hse_feature_scene";
pub(crate) const CUES: &str = "hse_feature_scene_cues";
const PLAY: &str = "hse_scene_play_";
const SCAN: Duration = Duration::from_millis(100);
type Library = BTreeMap<String, Scene>;
static LIBRARY: std::sync::RwLock<Option<&'static Library>> = std::sync::RwLock::new(None);

fn library() -> Option<&'static Library> {
    LIBRARY.read().ok().and_then(|library| *library)
}
static IN_FRAME: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
static GENERATION: AtomicUsize = AtomicUsize::new(0);
static LOADS: AtomicUsize = AtomicUsize::new(0);
static NEXT_SCAN: Mutex<Option<Instant>> = Mutex::new(None);
static MOVIE: Mutex<Option<Playback>> = Mutex::new(None);

fn read_all(folders: &[PathBuf]) -> Result<Library, String> {
    let mut library = Library::new();
    for folder in folders {
        let file = match std::fs::File::open(folder.join("hse/scenes.txt")) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err("unreadable scene file".into()),
        };
        let mut text = String::new();
        file.take(8_388_609)
            .read_to_string(&mut text)
            .map_err(|_| "invalid scene file")?;
        if text.len() > 8_388_608 {
            return Err("scene file exceeds 8 MiB".into());
        }
        let owner = folder.file_name().unwrap_or_default().to_string_lossy();
        if text.trim().is_empty() {
            continue;
        }
        // No campaign yet. Check against the loaded map again on request.
        for scene in scene_path::parse(&text, 65536, 65536).map_err(|why| format!("{owner}: {why}"))? {
            if library.insert(scene.name.clone(), scene).is_some() {
                return Err(format!("{owner}: duplicate scene name across mods"));
            }
        }
    }
    scene_path::check_cue_names(library.values())?;
    Ok(library)
}

pub(super) fn select(folders: &[PathBuf]) {
    super::guide_pointer::select(folders);
    if library().is_some() {
        return;
    }
    let read = read_all(folders).unwrap_or_else(|why| {
        log::line(&format!("scene stays off: {why}"));
        Library::new()
    });
    if !read.is_empty() {
        log::line(&format!("scene: {} routes", read.len()));
    }
    set_library(read);
}

fn set_library(read: Library) {
    if let Ok(mut known) = LIBRARY.write() {
        *known = Some(Box::leak(Box::new(read)));
    }
}

pub(super) fn check(text: &str) -> Result<(), String> {
    if text.trim().is_empty() {
        return Ok(());
    }
    scene_path::parse(text, 65536, 65536).map(drop)
}

/// A faulty set of files keeps the routes from before.
pub(super) fn reread(folders: &[PathBuf]) -> Result<(), String> {
    read_all(folders).map(set_library)
}

pub(crate) fn enabled() -> bool {
    library().is_some_and(|s| {
        !s.is_empty() && super::scene_supported(s.values().any(|route| route.carry.is_some()))
    })
}

pub(super) fn busy() -> bool {
    BUSY.load(SeqCst)
}

pub(crate) fn cancel() {
    GENERATION.fetch_add(1, SeqCst);
    scene_input::cancel();
}

// A load can reuse every address of the previous view. A mere camera
// conflict still needs a handback, but a new campaign must get neither
// the old position nor a late notification.
pub(crate) fn on_load() {
    super::guide_pointer::cancel();
    LOADS.fetch_add(1, SeqCst);
    cancel();
}

#[derive(Clone, Copy)]
struct Request {
    country: i32,
    scene: &'static Scene,
    load: usize,
}

impl Request {
    fn current(self) -> bool {
        !hour::loading() && self.load == LOADS.load(SeqCst)
    }

    fn resolve(self, host: &Host) -> Option<Scene> {
        if let Some(flag) = self.scene.path_flag.as_deref() {
            let token = unsafe { flags::token_of(host.base, &host.build, flag) };
            if unsafe { flags::text_of(host.base, &host.build, token) }.as_deref() != Some(flag) {
                return None;
            }
            let mut order = Vec::new();
            for (id, state) in crate::world::states(host.base, &host.build) {
                let store = read::<usize>(state + host.build.map.state_flags)?;
                for (other, n) in flags::tokens(&host.build, store) {
                    if other == token {
                        if order.len() >= (super::path::MAX_MS / 100) as usize {
                            return None;
                        }
                        order.push((n, id));
                    }
                }
            }
            order.sort_unstable();
            return self.scene.numbered(&order);
        }
        let mut names = BTreeMap::new();
        let mut matches = BTreeMap::new();
        for flag in self.scene.flags() {
            let token = unsafe { flags::token_of(host.base, &host.build, flag) };
            if unsafe { flags::text_of(host.base, &host.build, token) }.as_deref() == Some(flag) {
                names.insert(flag, token);
                matches.insert(token, None);
            }
        }
        if !matches.is_empty() {
            for (id, state) in crate::world::states(host.base, &host.build) {
                let store = read::<usize>(state + host.build.map.state_flags).unwrap_or(0);
                for (token, _) in flags::tokens(&host.build, store) {
                    if let Some(slot) = matches.get_mut(&token) {
                        *slot = Some(match *slot {
                            None => id,
                            Some(other) if other == id => id,
                            _ => 0,
                        });
                    }
                }
            }
        }
        self.scene
            .resolve(|key| matches.get(names.get(key)?).copied().flatten())
    }

    fn notify(self, host: &Host, view: View, finished: bool) {
        if !self.current() || host.view() != Some(view) || !host.attached() {
            return;
        }
        let outcome = if finished { "finished" } else { "skipped" };
        let name = format!("hse_on_scene_{outcome}_{}", self.scene.name);
        log::line(&format!(
            "scene: {outcome} {} for {}",
            self.scene.name, self.country
        ));
        unsafe {
            events::scene_result(
                host.base,
                &host.build,
                view.campaign,
                self.country,
                name,
                None,
            )
        };
    }
}

fn requests(host: &Host, library: &'static Library, view: View) -> Vec<Request> {
    let load = LOADS.load(SeqCst);
    let mut found = Vec::new();
    if let Some((tag, store)) =
        super::local_player::player_flags(host.base, &host.build, &mut None)
    {
        for flag in flags::ours(host.base, &host.build, store) {
            let Some(name) = flag.name.strip_prefix(PLAY) else {
                continue;
            };
            if view.screen == 0 || hour::paint_campaign() != Some((view.campaign, true)) {
                cancel();
                return Vec::new();
            }
            unsafe { flags::clear(host.base, &host.build, store, flag.token) };
            if let Some(scene) = library.get(name) {
                found.push(Request {
                    country: tag,
                    scene,
                    load,
                });
            } else {
                cancel();
                log::line("scene: undeclared or invalid request");
            }
        }
    }
    found
}

#[derive(Clone, Copy)]
struct Origin {
    eye: [f32; 3],
    aim: [f32; 3],
    tilt: f32,
    pause: [u8; 2],
    speed: i32,
}

// A script can change the campaign clock. Check again even after the last
// callback, before the cast and camera take their final sample for this frame.
fn dispatch_due(
    visits: &mut VecDeque<(u32, scene_path::Signal)>,
    elapsed: u128,
    clock_held: impl Fn() -> bool,
    mut dispatch: impl FnMut(u32, scene_path::Signal) -> Result<(), &'static str>,
) -> Result<bool, &'static str> {
    let mut changed = false;
    loop {
        if !clock_held() {
            return Err("scene clock changed");
        }
        let Some((when, signal)) = visits.pop_front_if(|e| u128::from(e.0) <= elapsed) else {
            return Ok(changed);
        };
        dispatch(when, signal)?;
        changed = true;
    }
}

fn speed(host: &Host) -> Option<i32> {
    let game = read::<usize>(host.base + host.build.game_state).filter(|&p| p != 0)?;
    let offset = crate::time::PLACES
        .iter()
        .find(|p| p.sha256 == host.build.sha256)?
        .speed;
    read::<i32>(game.checked_add(offset)?).filter(|n| (0..5).contains(n))
}

fn near(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 0.02)
}

// The engine stops easing before the view reaches its target. On 9926 a still
// view kept 310.137 against 310.0 in height, another 0.130 to the north.
// Allow such a remainder only after seeing the same view on another frame.
type Pair = ([f32; 3], [f32; 3]);
fn settled(eye: Pair, aim: Pair, previous: &mut Option<(Pair, Pair)>) -> bool {
    let unchanged = previous.replace((eye, aim)) == Some((eye, aim));
    let slack = if unchanged { 0.25 } else { 0.02 };
    [eye, aim].iter().all(|(at, target)| {
        at.iter().zip(target).all(|(x, y)| (x - y).abs() <= slack)
    })
}

// A clock which the player started keeps the byte of a player's switch.
fn clock(pause: [u8; 2]) -> Option<[u8; 2]> {
    match pause {
        [0, 0 | 1] => Some([0, 0]),
        [1, 0 | 1] => Some(pause),
        _ => None,
    }
}

fn position(view: View) -> Option<([f32; 3], [f32; 3])> {
    let eye = read::<[f32; 3]>(view.camera + EYE)?;
    let aim = read::<[f32; 3]>(view.camera + CURRENT)?;
    (eye.iter().chain(&aim).all(|v| v.is_finite())
        && (1.0..=65536.0).contains(&eye[1])
        && eye[1] > aim[1])
        .then_some((eye, aim))
}

impl Origin {
    fn read(host: &Host, view: View, previous: &mut Option<(Pair, Pair)>) -> Option<Self> {
        let (eye, aim) = position(view)?;
        let settings = read::<usize>(host.base + host.places.settings).filter(|&p| p != 0)?;
        let tilt = read::<f32>(settings.checked_add(0x260)?)? * 0.3;
        let pause = clock(read(view.screen + PAUSED)?)?;
        // Never start while the player's own camera is still moving.
        if !(-54.0..=54.0).contains(&tilt)
            || !near(aim, [eye[0], aim[1], eye[2] + tilt])
            || !settled(
                (eye, read(view.camera + TARGET - 12)?),
                (aim, read(view.camera + TARGET)?),
                previous,
            )
        {
            return None;
        }
        Some(Self {
            eye,
            aim,
            tilt,
            pause,
            speed: speed(host)?,
        })
    }

    fn clock_held(self, speed: Option<i32>, pause: Option<[u8; 2]>) -> bool {
        speed == Some(self.speed) && pause == Some([1, self.pause[1]])
    }

    fn pose(self) -> Pose {
        Pose {
            x: self.aim[0],
            z: self.aim[2],
            zoom: 1.0,
        }
    }

    fn target(self, p: Pose) -> [f32; 3] {
        [
            p.x,
            self.aim[1] + (self.eye[1] - self.aim[1]) / p.zoom,
            p.z - self.tilt,
        ]
    }
}

fn place(host: &Host, view: View, eye: [f32; 3]) -> Option<([f32; 3], [f32; 3])> {
    host.place(view, eye)?;
    position(view)
}

struct Active {
    origin: Origin,
    guard: Guard,
    started: Instant,
    trace: bool,
    samples: u32,
}

struct Movie {
    request: Request,
    route: Scene,
    rider: super::scene_object::Cast,
    visits: VecDeque<(u32, scene_path::Signal)>,
    view: View,
    received: Instant,
    waiting: &'static str,
    previous: Option<(Pair, Pair)>,
    generation: usize,
    active: Option<Active>,
}

enum Playback {
    Moving(Movie),
    AfterEscape {
        request: Request,
        view: View,
        guard: Guard,
    },
}

// A button can still be down from the window that requested this scene.
// Leave its release to the game. Only the armed guard owns a skip press.
fn ready_for_scene(input: Result<super::Input, &'static str>) -> Result<bool, &'static str> {
    match input {
        Err("Escape" | "mouse button held") => Ok(false),
        other => Ok(other?.idle_ms >= QUIET_MS),
    }
}

impl Movie {
    fn advance(&mut self, host: &Host, now: Instant) -> Result<bool, &'static str> {
        let view = self.view;
        if !self.request.current()
            || GENERATION.load(SeqCst) != self.generation
            || !host.attached()
            || host.view() != Some(view)
            || PLAYING.load(SeqCst) != 0
        {
            return Err("cancelled or view changed");
        }
        let route = &self.route;
        // The resolved path and view dimensions cannot change during playback.
        if self.active.is_none() && !route.fits(view.width, view.height) {
            return Err("route outside map");
        }
        if !super::scene_hud::ready() {
            return Err("no verified scene renderer");
        }
        if self.active.is_none() {
            if now.duration_since(self.received) >= Duration::from_secs(2) {
                return Err(self.waiting);
            }
            self.waiting = "view never settled";
            if !ready_for_scene((host.places.input)())? {
                self.previous = None;
                return Ok(true);
            }
            let Some(origin) = Origin::read(host, view, &mut self.previous) else {
                return Ok(true);
            };
            if let Some(why) = super::scene_object::Rider::pending(host, view, route)? {
                self.waiting = why;
                return Ok(true);
            }
            let guard = Guard::arm()?;
            self.active = Some(Active {
                origin,
                guard,
                started: now,
                samples: 0,
                trace: std::env::var("HSE_CAMERA_TRACE").is_ok_and(|s| s == "1"),
            });
            if origin.pause == [0, 0] && !host.pause(view.screen, true) {
                return Err("cannot pause");
            }
            log::line(&format!(
                "scene: start {} {} ms eye {:?} aim {:?} pause {:?} speed {}",
                route.name, route.duration_ms, origin.eye, origin.aim, origin.pause, origin.speed
            ));
        }
        let Some(active) = self.active.as_mut() else {
            return Err("missing view");
        };
        let origin = active.origin;
        let elapsed = now.duration_since(active.started).as_millis();
        if host.view() != Some(view) || self.generation != GENERATION.load(SeqCst) {
            return Err("view changed");
        }
        let complete = elapsed >= u128::from(route.duration_ms);
        let allowed = || {
            // A frame crossing 600 s may finish its last cues, but must never
            // restore a cancelled scene or keep filtering the player's input.
            active.guard.uninterrupted()
                && (active.guard.live()
                    || (complete && active.started.elapsed().as_millis() <= u128::from(super::path::MAX_MS) + 250))
        };
        if !allowed() {
            return Err("interrupted");
        }
        // Consume through the time of this frame, including any narrow state
        // crossed between two frames. The camera's approach and return are
        // absent from the table. No lock is held while a mod runs its effect.
        let clock_held = || origin.clock_held(speed(host), read(view.screen + PAUSED));
        let changed = dispatch_due(&mut self.visits, elapsed, clock_held, |when, signal| {
            if !allowed()
                || !self.request.current()
                || host.view() != Some(view)
                || !host.attached()
                || self.generation != GENERATION.load(SeqCst)
            {
                return Err("state entry cancelled");
            }
            self.rider.place(host, view, route, when, active.trace)?;
            let (name, state) = signal.callback(&route.name);
            if active.trace {
                let kind = match &signal {
                    scene_path::Signal::Enter(_) => "enter",
                    scene_path::Signal::Step(_) => "step",
                    scene_path::Signal::Cue(_) => "cue",
                };
                let target = state.map(|n| n.to_string()).unwrap_or_else(|| name.clone());
                log::line(&format!("scene {kind} {} {target} due {when} actual {elapsed}", route.name));
            }
            unsafe {
                events::scene_result(
                    host.base,
                    &host.build,
                    view.campaign,
                    self.request.country,
                    name,
                    state,
                )
            };
            if !self.request.current()
                || host.view() != Some(view)
                || !allowed()
                || self.generation != GENERATION.load(SeqCst)
            {
                return Err("scene changed during state entry");
            }
            Ok(())
        })?;
        if changed || active.samples == 0 {
            crate::ground::after_scene_effect(host.base, &host.build, view.campaign);
        }
        self.rider.place(host, view, route, elapsed as u32, active.trace)?;
        if complete {
            return if active.samples > 1 {
                Ok(false)
            } else {
                Err("no travel")
            };
        }
        let requested = route.camera(
            elapsed as u32,
            origin.pose(),
            view.width,
            origin.eye[1] - origin.aim[1],
            origin.tilt,
        );
        let before = position(view).ok_or("lost position")?;
        let (eye, aim) = place(host, view, origin.target(requested)).ok_or("placement failed")?;
        if active.trace
            && let Some(p) = route.subject(elapsed as u32)
        {
            log::line(&format!(
                "scene point {} {elapsed} {:.3} {:.3}",
                route.name, p.x, p.z
            ));
        }
        // The game can limit height near high ground. Horizontal drift is not a zoom limit.
        if !near(aim, [requested.x, origin.aim[1], requested.z]) {
            return Err("aim changed");
        }
        if active.trace {
            log::line(&format!(
                "scene frame {} {elapsed} {:.3} {:.3} {:.3} {:.3} {:.3} {:.3}",
                route.name, aim[0], aim[2], eye[1], before.1[0], before.1[2], before.0[1]
            ));
        }
        active.guard.present(
            view.screen,
            elapsed as u32,
            route.duration_ms,
            route.caption(elapsed as u32),
            route.gui,
            active.trace,
        )?;
        active.samples = active.samples.saturating_add(1);
        Ok(true)
    }

    // True only when the view and clock are already back but the event
    // must wait for the physical release of the key which skipped the trip.
    fn finish(self, host: &Host, mut done: bool) -> bool {
        let view = self.view;
        if let Some(active) = self.active {
            let held = active.guard.draining().then_some(active.guard);
            if !self.request.current() || host.view() != Some(view) || !host.attached() {
                return false;
            }
            let origin = active.origin;
            let restored = place(host, view, origin.eye)
                .is_some_and(|(eye, aim)| near(eye, origin.eye) && near(aim, origin.aim));
            if !self.request.current() || host.view() != Some(view) {
                return false;
            }
            if origin.pause == [0, 0] {
                host.pause(view.screen, false);
            }
            let clock = host.view() == Some(view)
                && speed(host) == Some(origin.speed)
                && read::<[u8; 2]>(view.screen + PAUSED) == Some(origin.pause);
            log::line(&format!(
                "scene: handback {} view {restored} clock {clock} frames {} elapsed {}",
                self.request.scene.name,
                active.samples,
                active.started.elapsed().as_millis()
            ));
            done &= restored && clock;
            if let Some(guard) = held {
                done = false;
                if guard.draining()
                    && let Ok(mut slot) = MOVIE.lock()
                {
                    *slot = Some(Playback::AfterEscape {
                        request: self.request,
                        view,
                        guard,
                    });
                    return true;
                }
            }
        }
        self.request.notify(host, view, done);
        false
    }
}

struct Frame;
impl Drop for Frame {
    fn drop(&mut self) {
        IN_FRAME.store(false, SeqCst);
    }
}

pub(super) fn frame(screen: usize) -> bool {
    let Some(library) = library().filter(|s| !s.is_empty()) else {
        return false;
    };
    if IN_FRAME.swap(true, SeqCst) {
        return true;
    }
    let _frame = Frame;
    if hour::running() || hour::loading() {
        return busy();
    }
    let now = Instant::now();
    let scan = NEXT_SCAN.try_lock().is_ok_and(|mut next| {
        if next.is_some_and(|at| now < at) {
            return false;
        }
        *next = Some(now + SCAN);
        true
    });
    if !scan && !busy() {
        return false;
    }
    // A campaign can open paused. The camera may be the first callback
    // after the state table appears, even before a ground or date redraw.
    // The load watcher defers incomplete maps and restores each one once.
    if scan && !busy() {
        hour::before_frame();
    }
    let Some(host) = HOST.lock().ok().and_then(|h| *h) else {
        cancel();
        return false;
    };
    let playback = MOVIE.lock().ok().and_then(|mut slot| slot.take());
    let Some(view) = host
        .view()
        .filter(|v| v.screen == screen && hour::paint_campaign() == Some((v.campaign, true)))
    else {
        cancel();
        BUSY.store(false, SeqCst);
        return false;
    };
    let mut movie = match playback {
        Some(Playback::AfterEscape {
            request,
            view: old,
            guard,
        }) => {
            if old == view && request.current() {
                if guard.draining()
                    && let Ok(mut slot) = MOVIE.lock()
                {
                    *slot = Some(Playback::AfterEscape {
                        request,
                        view,
                        guard,
                    });
                    return true;
                }
                drop(guard);
                request.notify(&host, view, false);
            }
            BUSY.store(false, SeqCst);
            return true;
        }
        Some(Playback::Moving(movie)) => Some(movie),
        None => None,
    };
    let generation = GENERATION.load(SeqCst);
    let mut incoming = if scan {
        requests(&host, library, view)
    } else {
        Vec::new()
    };
    if !incoming.is_empty()
        && (movie.is_some()
            || incoming.len() > 1
            || PLAYING.load(SeqCst) != 0
            || GENERATION.load(SeqCst) != generation)
    {
        cancel();
        if let Some(m) = movie.take() {
            m.finish(&host, false);
        }
        BUSY.store(false, SeqCst);
        for request in incoming {
            request.notify(&host, view, false);
        }
        return false;
    }
    if let Some(request) = incoming.pop() {
        let Some(route) = request.resolve(&host) else {
            request.notify(&host, view, false);
            return false;
        };
        let Some(visits) = route.visits().filter(|v| {
            if !route.following() && route.steps().next().is_none() {
                return true;
            }
            if !route.fits(view.width, view.height) {
                return false;
            }
            let states = crate::world::states(host.base, &host.build);
            v.iter().copied().chain(route.steps()).all(|(_, id)| {
                states
                    .binary_search_by_key(&(id as usize), |&(n, _)| n)
                    .is_ok()
            })
        }) else {
            log::line("scene: invalid path or mismatched state map");
            request.notify(&host, view, false);
            return false;
        };
        let visits = route.schedule(visits);
        let rider = super::scene_object::Cast::new(&route);
        movie = Some(Movie {
            request,
            route,
            rider,
            visits,
            view,
            generation,
            received: now,
            waiting: "view never settled",
            previous: None,
            active: None,
        });
    }
    let Some(mut movie) = movie else { return false };
    BUSY.store(true, SeqCst);
    match movie.advance(&host, now) {
        Ok(true) if generation == GENERATION.load(SeqCst) => {
            if let Ok(mut slot) = MOVIE.lock() {
                *slot = Some(Playback::Moving(movie));
                return true;
            }
            movie.finish(&host, false);
        }
        result => {
            if let Err(why) = result {
                log::line(&format!("scene: {why}"));
            }
            if movie.finish(&host, result == Ok(false)) {
                return true;
            }
        }
    }
    BUSY.store(false, SeqCst);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_from_the_previous_window_cannot_skip_a_pending_scene() {
        let idle = |idle_ms| Ok(super::super::Input { stamp: 1, idle_ms });
        for held in ["Escape", "mouse button held"] {
            assert_eq!(ready_for_scene(Err(held)), Ok(false));
            assert_eq!(ready_for_scene(idle(QUIET_MS - 1)), Ok(false));
            assert_eq!(ready_for_scene(idle(QUIET_MS)), Ok(true));
        }
        for fault in ["lost focus", "input unavailable"] {
            assert_eq!(ready_for_scene(Err(fault)), Err(fault));
        }
    }

    #[test]
    fn a_still_remainder_does_not_block_the_scene_and_a_moving_camera_does() {
        let mut last = None;
        let to = ([3320., 50., 1040.], [3320., 9.5, 1070.]);
        let view = |x, y, z| (([x, y, z], to.0), ([x, 9.5, z + 30.], to.1));
        // Two views read while they stood still in a running campaign.
        for (eye, aim) in [view(3320., 50.137, 1040.), view(3319.986, 50.047, 1040.13)] {
            assert!(!settled(eye, aim, &mut last));
            assert!(settled(eye, aim, &mut last));
        }
        // Still on its way, or stopped too far from its target.
        for (eye, aim) in [
            view(3319.98, 50.1, 1040.2),
            view(3319.98, 50.1, 1040.1),
            view(3319., 50., 1040.),
            view(3319., 50., 1040.),
            view(3320., 50.4, 1040.),
            view(3320., 50.4, 1040.),
        ] {
            assert!(!settled(eye, aim, &mut last));
        }
    }

    #[test]
    fn a_clock_started_by_the_player_counts_as_running() {
        assert_eq!(clock([0, 1]), Some([0, 0]));
        assert_eq!(clock([0, 0]), Some([0, 0]));
        assert_eq!(clock([1, 0]), Some([1, 0]));
        assert_eq!(clock([1, 1]), Some([1, 1]));
        assert_eq!(clock([2, 0]), None);
    }

    #[test]
    fn zoom_is_relative_to_the_aim_and_never_changes_the_saved_eye() {
        let original = Origin {
            eye: [12., 209.5, 340.],
            aim: [12., 9.5, 370.],
            tilt: 30.,
            pause: [1, 1],
            speed: 4,
        };
        let target = original.target(Pose {
            x: 42.,
            z: 90.,
            zoom: 2.,
        });
        assert_eq!(target, [42., 109.5, 60.]);
        assert_eq!(original.target(original.pose()), original.eye);
    }

    #[test]
    fn callback_clock_changes_stop_the_same_frame_even_after_the_last_cue() {
        use super::scene_path::Signal;
        use std::cell::Cell;

        let origin = Origin {
            eye: [0.; 3],
            aim: [0.; 3],
            tilt: 0.,
            pause: [0, 0],
            speed: 3,
        };
        let held = (Some(3), Some([1, 0]));
        for changed in [
            (Some(4), Some([1, 0])),
            (Some(3), Some([0, 0])),
            (Some(3), Some([1, 1])),
            (None, Some([1, 0])),
            (Some(3), None),
        ] {
            for count in [1, 2] {
                let clock = Cell::new(held);
                let mut queue = VecDeque::from(vec![(100, Signal::Cue("voice".into())); count]);
                let result = dispatch_due(
                    &mut queue,
                    200,
                    || origin.clock_held(clock.get().0, clock.get().1),
                    |_, _| {
                        clock.set(changed);
                        Ok(())
                    },
                );
                assert_eq!(result, Err("scene clock changed"));
                assert_eq!(queue.len(), count - 1);
            }
        }
    }
}
