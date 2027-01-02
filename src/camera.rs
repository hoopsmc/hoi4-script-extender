//! Timed shots on the campaign map. Only a declared path and a one-shot flag
//! can move the camera. The game itself handles zoom, clipping and rendering.

#[path = "camera_path.rs"]
pub mod path;
#[path = "camera_effects.rs"]
pub(crate) mod effects;
#[cfg(feature = "scene")]
#[path = "scene.rs"]
pub(crate) mod scene;
#[cfg(feature = "scene")]
#[path = "scene_hud.rs"]
mod scene_hud;
#[cfg(feature = "scene")]
#[path = "scene_input.rs"]
mod scene_input;
#[cfg(feature = "scene")]
#[path = "scene_object.rs"]
mod scene_object;
#[cfg(feature = "scene")]
#[path = "companions.rs"]
pub mod companions;
#[cfg(feature = "scene")]
#[path = "scene_path.rs"]
mod scene_path;
#[cfg(feature = "scene")]
#[path = "guide_pointer.rs"]
pub(crate) mod guide_pointer;

#[path = "local_player.rs"]
pub(crate) mod local_player;

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::{self, read};
use crate::{flags, hour, log};
use path::{Plan, Track};
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_ESCAPE, VK_LBUTTON, VK_MBUTTON,
    VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

pub const TRIGGER: &str = "hse_feature_camera";
const PLAY: &str = "hse_camera_play_";
const STOP: &str = "hse_camera_stop";

// Like the game's own state and province jumps, use the same camera and
// world position. Never retain a camera to call in a later frame.
#[derive(Clone, Copy)]
pub struct Places {
    pub sha256: &'static str,
    pub update: Code,
    pub get_camera: Code,
    /// Signature of the inlined placement sequence. Never call this site.
    pub place: Code,
    pub constrain: Code,
    pub rebuild: Code,
    pub project: Code,
    pub wrap: Code,
    pub checks: &'static [Code],
    pub toggle: Code,
    pub paused: Code,
    pub settings: usize,
    pub map: usize,
    pub input: fn() -> Result<Input, &'static str>,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    update: code(0x7e0c00, 0xc0a4_f6b7_f046_bba7),
    get_camera: code(0x7d5d30, 0x88d9_c55d_222b_8387),
    place: code(0x2652c7, 0xf5e0_2259_9534_e14f),
    constrain: code(0x1945c90, 0x4d26_25ef_3239_9b7e),
    rebuild: code(0x239e260, 0x67ff_1aae_8ca4_0c14),
    project: code(0x19463d0, 0x1030_5862_f92f_87ea),
    wrap: code(0x1946970, 0x5d53_81e9_42f0_eae9),
    checks: &[
        local_player::CHECK,
        code(0x2652d9, 0x74fa_bea7_f51f_f257),
        code(0x26533a, 0x1373_4578_79e4_d050),
        code(0x2653a3, 0xa081_fd9e_6c71_e585),
        code(0x26541b, 0x6d94_d14e_1a8b_ffd0),
        code(0x2652f6, 0x5b85_f366_f655_bf75),
        code(0x1944ae0, 0x047f_5dc0_ac6e_1f3f),
        code(0x265375, 0xbd20_6341_87fe_2ba7),
        code(0x7e2b09, 0x128c_c641_ffa2_1010),
        code(0x7f6abc, 0x3776_6f89_0122_56b4),
    ],
    toggle: code(0x7f69f0, 0x48fa_c62f_1302_7b4a),
    paused: code(0x7d5d40, 0x8d3d_58c5_1c3d_d6b9),
    settings: 0x37c17b0,
    map: 0x36f46d0,
    input,
}];

const UPDATE: usize = 4;
const GET_CAMERA: [usize; 2] = [38, 39];
const CAMERA: usize = 0x760;
const EYE: usize = 0x680;
const CURRENT: usize = 0x68c;
const TARGET: usize = 0x6a4;
const PAUSED: usize = 0x6d9;
type Toggle = unsafe extern "system" fn(usize, i32);
type Update = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;
#[path = "camera_pose.rs"]
mod pose;

#[derive(Clone, Copy)]
struct Host {
    base: usize,
    build: Build,
    places: Places,
}

static HOST: Mutex<Option<Host>> = Mutex::new(None);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// Replaced when `-debug` reads a changed file. The old one stays: a shot may still use it.
static PATHS: std::sync::RwLock<Option<&'static Plan>> = std::sync::RwLock::new(None);
static SHOT: Mutex<Option<Playback>> = Mutex::new(None);
// At most one path can start in a given hour. Zero means no active shot.
// The game can run another callback during a move or a pause change.
static HOUR: AtomicUsize = AtomicUsize::new(0);
static PLAYING: AtomicUsize = AtomicUsize::new(0);
static HAND_BACK: AtomicBool = AtomicBool::new(false);

/// The paths of all mods, and in `faults` each mod and what was wrong with its file.
fn read_paths(folders: &[PathBuf], faults: &mut Vec<(PathBuf, String)>) -> Plan {
    let mut plan = Plan::default();
    for folder in folders {
        let mut report = |why: String| {
            let name = folder.file_name().unwrap_or_default().to_string_lossy();
            log::line(&format!("camera: {name}/hse/camera.txt, {why}"));
            faults.push((folder.clone(), why));
        };
        let file = match std::fs::File::open(folder.join("hse/camera.txt")) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => {
                report("unreadable file".into());
                continue;
            }
        };
        let mut text = String::new();
        if file
            .take(path::MAX_BYTES as u64 + 1)
            .read_to_string(&mut text)
            .is_err()
        {
            report("invalid camera file".into());
            continue;
        }
        plan.read(&text, &mut report);
    }
    plan
}

pub fn select(folders: &[PathBuf]) {
    #[cfg(feature = "scene")]
    companions::select(folders);
    #[cfg(feature = "scene")]
    scene::select(folders);
    #[cfg(feature = "scene")]
    crate::river_colour::select(folders);
    if PATHS.read().is_ok_and(|paths| paths.is_none()) {
        set_paths(folders);
    }
}

fn set_paths(folders: &[PathBuf]) -> Vec<(PathBuf, String)> {
    let mut faults = Vec::new();
    let paths = read_paths(folders, &mut faults);
    if !paths.tracks.is_empty() {
        log::line(&format!("camera: {} paths", paths.tracks.len()));
    }
    if let Ok(mut known) = PATHS.write() {
        *known = Some(Box::leak(Box::new(paths)));
    }
    faults
}

/// What the readers of `hse/<name>` find wrong in this text, for the list of faults.
pub(crate) fn check(name: &str, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    match name {
        "camera.txt" => Plan::default().read(text, |why| found.push(why)),
        #[cfg(feature = "scene")]
        "scenes.txt" => found.extend(scene::check(text).err()),
        #[cfg(feature = "scene")]
        "guide_targets.txt" => found.extend(guide_pointer::check(text, false).err()),
        #[cfg(feature = "scene")]
        "guide_elements.txt" => found.extend(guide_pointer::check(text, true).err()),
        _ => {}
    }
    found
}

/// Reads a changed file of every mod again. `None` for a file that the game needs a restart for,
/// the reason when the version before stays.
pub(crate) fn reread(name: &str, folders: &[PathBuf]) -> Option<Result<(), String>> {
    let (read, found) = match name {
        "camera.txt" => (Ok(()), set_paths(folders)),
        #[cfg(feature = "scene")]
        "scenes.txt" => (scene::reread(folders), Vec::new()),
        #[cfg(feature = "scene")]
        "guide_targets.txt" | "guide_elements.txt" => (guide_pointer::reread(folders), Vec::new()),
        _ => return None,
    };
    if read.is_ok() {
        // Every mod's file was just read: what was said of them before is over.
        let file = |folder: &PathBuf| crate::faults::name(folders, &folder.join("hse").join(name));
        folders.iter().for_each(|folder| crate::faults::forget(&file(folder)));
        // Camera paths can clash between two mods that are each right alone.
        for (folder, why) in found.iter().rev() {
            let (_, line, reason) = crate::faults::split(why);
            crate::faults::add(crate::faults::Kind::Extender, &file(folder), line, reason);
        }
    }
    Some(read)
}

fn plan() -> Option<&'static Plan> {
    PATHS.read().ok().and_then(|p| *p).filter(|p| !p.tracks.is_empty())
}

pub(crate) fn enabled() -> bool {
    plan().is_some() && HOST.lock().is_ok_and(|h| h.is_some())
}

impl Host {
    fn slot(&self, n: usize) -> usize {
        self.base + self.build.in_game_screen_table + n * 8
    }

    fn intact(&self) -> bool {
        let p = self.places;
        let known = |c: &Code| {
            let at = self.base + c.rva;
            memory::in_image_code(self.base, at)
                && read::<[u8; 16]>(at).is_some_and(|b| Code::of(c.rva, b).print == c.print)
        };
        GET_CAMERA
            .iter()
            .all(|&n| read::<usize>(self.slot(n)) == Some(self.base + p.get_camera.rva))
            && crate::time::no_pause::matches(self.slot(72), self.base + p.toggle.rva)
            && read::<usize>(self.slot(94)) == Some(self.base + p.paused.rva)
            && [
                p.update,
                p.get_camera,
                p.place,
                p.toggle,
                p.paused,
                p.constrain,
                p.rebuild,
                p.project,
                p.wrap,
            ]
            .iter()
            .chain(p.checks)
            .all(known)
    }

    fn attached(&self) -> bool {
        read::<usize>(self.slot(UPDATE)) == Some(update as Update as usize) && self.intact()
    }

    fn pause(&self, screen: usize, on: bool) -> bool {
        // The second byte says that the player made the last switch, and it stays
        // set while the clock runs again. Mode zero cannot lift a player's pause.
        let state = || read::<[u8; 2]>(screen + PAUSED);
        let Some([paused, manual]) = state() else {
            return false;
        };
        if (on && paused != 0)
            || (!on && [paused, manual] != [1, 0])
            || !self.attached()
        {
            return false;
        }
        let toggle =
            unsafe { std::mem::transmute::<usize, Toggle>(self.base + self.places.toggle.rva) };
        unsafe { toggle(screen, 0) };
        state() == Some([u8::from(on), 0])
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
struct View {
    campaign: hour::Campaign,
    screen: usize,
    camera: usize,
    map: usize,
    width: u32,
    height: u32,
}

impl Host {
    fn view(&self) -> Option<View> {
        let (campaign, true) = hour::campaign()? else {
            return None;
        };
        let screen = read::<usize>(self.base + self.build.in_game_screen)?;
        if screen == 0 || read::<usize>(screen) != Some(self.slot(0)) {
            return None;
        }
        let camera = read::<usize>(screen.checked_add(CAMERA)?)?;
        let map = read::<usize>(self.base + self.places.map)?;
        if !memory::writable(camera, 0x730)
            || map == 0
            || read::<u8>(map.checked_add(0x4c)?) != Some(1)
        {
            return None;
        }
        let [width, height] = read::<[u32; 2]>(map + 0x40)?;
        if !(1..=65536).contains(&width) || !(1..=65536).contains(&height) {
            return None;
        }
        Some(View {
            campaign,
            screen,
            camera,
            map,
            width,
            height,
        })
    }
}

// A nested hour can replace a shot even while the frame callback holds it.
// Leave the deadline in the slot throughout, so a replacement cannot extend it.
struct Playback {
    view: View,
    deadline: Instant,
    shot: Option<Shot>,
}

fn deadline_for(now: Instant, previous: Option<Instant>, duration_ms: u32) -> Option<Instant> {
    let deadline = previous.unwrap_or_else(|| now + Duration::from_millis(path::MAX_MS.into()));
    (now + Duration::from_millis(duration_ms.into()) <= deadline).then_some(deadline)
}

const QUIET_MS: u32 = 500;

pub struct Input {
    pub stamp: u32,
    pub idle_ms: u32,
}

fn input() -> Result<Input, &'static str> {
    // The timestamp covers typing without asking which characters were typed.
    // It cannot distinguish pointer motion, so that also returns control.
    unsafe {
        let window = GetForegroundWindow();
        let mut owner = 0;
        if window.is_null()
            || GetWindowThreadProcessId(window, &mut owner) == 0
            || owner != std::process::id()
        {
            return Err("lost focus");
        }
        let down = |key: u16| GetAsyncKeyState(key.into()) < 0;
        if down(VK_ESCAPE) {
            return Err("Escape");
        }
        if [VK_LBUTTON, VK_MBUTTON, VK_RBUTTON, VK_XBUTTON1, VK_XBUTTON2]
            .into_iter()
            .any(down)
        {
            return Err("mouse button held");
        }
        let mut last = LASTINPUTINFO {
            cbSize: size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        if GetLastInputInfo(&mut last) == 0 || GetForegroundWindow() != window {
            return Err("input unavailable");
        }
        Ok(Input {
            stamp: last.dwTime,
            idle_ms: GetTickCount().wrapping_sub(last.dwTime),
        })
    }
}

struct Shot {
    hour: usize,
    view: View,
    name: &'static str,
    track: &'static Track,
    country: i32,
    pause_hour: Option<usize>,
    input_stamp: u32,
    start: Option<Instant>,
    deadline: Instant,
    check_stop: Instant,
    last: Option<[f32; 3]>,
    samples: u32,
    trace: bool,
}

fn drop_shot() {
    if let Ok(mut active) = SHOT.lock() {
        *active = None;
        PLAYING.store(0, SeqCst);
    }
}

unsafe fn after_hour(base: usize, build: &Build, single: bool) {
    // Sample the mod's saved poses even if it has no separate camera plan.
    #[cfg(feature = "scene")]
    scene_object::after_hour(base, build, single);
    let Some(plan) = plan() else { return };
    let Some(host) = HOST.lock().ok().and_then(|h| *h) else {
        return;
    };
    let hour = HOUR.fetch_add(1, SeqCst).wrapping_add(1);
    if !single || hour == 0 {
        drop_shot();
        return;
    }
    let global = flags::global_store(base, build);
    let mut stop = false;
    for flag in flags::ours(base, build, global)
        .into_iter()
        .filter(|f| &*f.name == STOP)
    {
        unsafe { flags::clear(base, build, global, flag.token) };
        stop = true;
    }
    // AI orders must neither start a shot nor cancel the player's request.
    let mut request = None;
    if let Some((tag, store)) = local_player::player_flags(base, build, &mut None) {
        for f in flags::ours(base, build, store) {
            let Some(name) = f.name.strip_prefix(PLAY) else {
                continue;
            };
            unsafe { flags::clear(base, build, store, f.token) };
            if request.is_some() {
                stop = true;
            }
            request = Some((tag, plan.tracks.get_key_value(name)));
        }
    }
    #[cfg(feature = "scene")]
    if scene::busy() {
        if stop || request.is_some() {
            scene::cancel();
        }
        return;
    }
    if stop {
        drop_shot();
        log::line("camera: cancelled");
        return;
    }
    let Some((country, named)) = request else {
        return;
    };
    // Fast clocks can deliver a completion action and another order between
    // renders. Leave at least one full, ordinary frame under player control.
    if HAND_BACK.load(SeqCst) {
        return;
    }
    let Some((name, track)) = named else {
        log::line("camera: unknown path");
        return;
    };
    let Some(view) = host.view() else { return };
    if !track.fits(view.width, view.height) || !host.attached() {
        log::line("camera: path or view is invalid");
        return;
    }
    let Ok(input) = (host.places.input)() else {
        drop_shot();
        return;
    };
    let now = Instant::now();
    let wait = QUIET_MS.saturating_sub(input.idle_ms);
    let Ok(active) = SHOT.lock() else { return };
    let previous = active
        .as_ref()
        .filter(|p| p.view == view)
        .map(|p| p.deadline);
    drop(active);
    if previous.is_some() && wait != 0 {
        drop_shot();
        return;
    }
    let earliest = now + Duration::from_millis(wait.into());
    let Some(deadline) = deadline_for(earliest, previous, track.duration_ms()) else {
        log::line("camera: replacement would exceed 600 seconds");
        return;
    };
    let mut shot = Shot {
        hour,
        view,
        name,
        track,
        country,
        pause_hour: None,
        input_stamp: input.stamp,
        start: None,
        deadline,
        last: None,
        check_stop: now,
        samples: 0,
        trace: std::env::var("HSE_CAMERA_TRACE").is_ok_and(|v| v == "1"),
    };
    if wait == 0 {
        shot.begin(&host, now);
    }
    if let Ok(mut active) = SHOT.lock()
        && HOUR.load(SeqCst) == hour
    {
        *active = Some(Playback {
            view,
            deadline,
            shot: Some(shot),
        });
        PLAYING.store(hour, SeqCst);
    }
}

impl Shot {
    fn begin(&mut self, host: &Host, now: Instant) {
        self.start = Some(now);
        let hour = HOUR.load(SeqCst);
        let owns_pause = self.track.pause && host.pause(self.view.screen, true);
        self.pause_hour = owns_pause.then_some(hour);
        log::line(&format!(
            "camera: armed {} for {} ms, owns pause {owns_pause}",
            self.name,
            self.track.duration_ms()
        ));
    }

    fn advance(&mut self, host: &Host, screen: usize, now: Instant) -> Result<bool, &'static str> {
        if self.view.screen != screen || host.view() != Some(self.view) || !host.attached() {
            return Err("view changed");
        }
        if self.pause_hour.is_some() && read::<[u8; 2]>(screen + PAUSED) != Some([1, 0]) {
            self.pause_hour = None;
        }
        let input = (host.places.input)()?;
        if input.stamp != self.input_stamp {
            return Err("player input");
        }
        if now >= self.check_stop {
            self.check_stop = now + Duration::from_millis(100);
            if flags::global(host.base, &host.build)
                .iter()
                .any(|f| &*f.name == STOP)
            {
                return Err("skipped");
            }
        }
        // Include time waiting for the first frame. Never snap to a stale
        // destination if rendering was suspended past the deadline.
        if now >= self.deadline {
            return if self.samples == 0 {
                Err("expired before first frame")
            } else {
                Ok(false)
            };
        }
        let start = match self.start {
            Some(start) => start,
            None if input.idle_ms < QUIET_MS => return Ok(true),
            None => {
                self.begin(host, now);
                if PLAYING.load(SeqCst) != self.hour || host.view() != Some(self.view) {
                    return Err("view changed");
                }
                now
            }
        };
        let camera = self.view.camera;
        let [_, elevation, _] = read::<[f32; 3]>(camera + EYE).ok_or("no position")?;
        let [tx, _, tz] = read::<[f32; 3]>(camera + TARGET).ok_or("no target")?;
        if !tx.is_finite() || !tz.is_finite() || !(1.0..=65536.0).contains(&elevation) {
            return Err("invalid camera position");
        }
        let width = self.view.width as f32;
        let dx = |a: f32, b: f32| {
            let d = (a - b).abs().rem_euclid(width);
            d.min(width - d)
        };
        if let Some([lx, ly, lz]) = self.last
            && (dx(tx, lx) > 0.5 || (tz - lz).abs() > 0.5 || (elevation - ly).abs() > 0.5)
        {
            return Err("another camera move");
        }
        let settings = read::<usize>(host.base + host.places.settings)
            .filter(|s| *s != 0)
            .ok_or("no preferences")?;
        let [speed, tilt] =
            read::<[f32; 2]>(settings.checked_add(0x25c).ok_or("no tilt")?).ok_or("no tilt")?;
        if !(0.0..=100.0).contains(&speed) || !(-180.0..=180.0).contains(&tilt) {
            return Err("invalid camera settings");
        }
        let duration = self.track.duration_ms();
        let elapsed = if self.samples == 0 {
            0
        } else {
            now.saturating_duration_since(start).as_millis()
        };
        let ms = elapsed.min(u128::from(duration)) as u32;
        let [x, z] = self.track.at(ms);
        // The game adds the current tilt offset to the eye's z to get the aim.
        // Set the visible position in one call. Neither setting is changed.
        let eye = [x, elevation, z - tilt * 0.3];
        // In the trial, also record what survived the next ordinary frame.
        let before = self
            .trace
            .then(|| read::<[f32; 3]>(camera + CURRENT))
            .flatten();
        host.place(self.view, eye)
            .ok_or("camera placement failed")?;
        let [ex, _, ez] = read::<[f32; 3]>(camera + EYE).ok_or("lost eye")?;
        let [cx, _, cz] = read::<[f32; 3]>(camera + CURRENT).ok_or("lost aim")?;
        let [tx, _, tz] = read::<[f32; 3]>(camera + TARGET).ok_or("lost target")?;
        if let Some([px, _, pz]) = before {
            log::line(&format!(
                "camera frame {} {elapsed} {speed} {x:.3} {z:.3} {ex:.3} {ez:.3} {cx:.3} {cz:.3} {tx:.3} {tz:.3} {px:.3} {pz:.3}",
                self.name
            ));
        }
        if ![ex, ez, cx, cz, tx, tz].iter().all(|v| v.is_finite())
            || dx(cx, x) > 0.02
            || dx(ex, eye[0]) > 0.02
            || (ez - eye[2]).abs() > 0.02
            || (cz - z).abs() > 0.02
            || dx(tx, cx) > 0.02
            || (tz - cz).abs() > 0.02
        {
            return Err("visible position differs");
        }
        self.last = Some([tx, elevation, tz]);
        self.samples = self.samples.saturating_add(1);
        Ok(ms < duration)
    }

    fn finish(&self, host: &Host, done: bool) {
        if host.view() != Some(self.view) {
            return;
        }
        if done {
            let who = [Who::Country(self.country)];
            events::note_later("hse_on_camera_finished", &who);
            events::note_later(format!("hse_on_camera_finished_{}", self.name), &who);
            log::line(&format!(
                "camera: finished {} in {} samples",
                self.name, self.samples
            ));
        }
        // Any elapsed game hour ends our ownership, even if a different
        // callback paused again before the camera returned.
        if self.pause_hour == Some(HOUR.load(SeqCst)) && host.pause(self.view.screen, false) {
            log::line("camera: released own pause");
        }
    }
}

unsafe extern "system" fn update(screen: usize, b: usize, c: usize, d: usize) -> usize {
    effects::around(screen, || update_camera(screen, b, c, d))
}

fn update_camera(screen: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Update>(ORIGINAL.load(SeqCst)) };
    let returning = HAND_BACK.load(SeqCst);
    let result = unsafe { original(screen, b, c, d) };
    crate::time::pause_hold::frame(screen);
    #[cfg(feature = "scene")]
    companions::frame(screen);
    #[cfg(feature = "scene")]
    if scene::frame(screen) {
        guide_pointer::cancel();
        return result;
    }
    #[cfg(feature = "scene")]
    {
        guide_pointer::frame(screen, returning || PLAYING.load(SeqCst) != 0);
        scene_object::frame(screen);
    }
    if returning {
        HAND_BACK.store(false, SeqCst);
        return result;
    }
    if PLAYING.load(SeqCst) != 0
        && !hour::running()
        && !hour::loading()
        && let Some(host) = HOST.lock().ok().and_then(|h| *h)
        && let Some(mut shot) = SHOT
            .try_lock()
            .ok()
            .and_then(|mut p| p.as_mut()?.shot.take())
    {
        // No camera lock across a game call. A nested update finds no shot,
        // and a newer request can cancel or replace this one immediately.
        let next = shot.advance(&host, screen, Instant::now());
        let Ok(mut slot) = SHOT.lock() else {
            return result;
        };
        let Some(active) = slot.as_mut() else {
            return result;
        };
        if PLAYING.load(SeqCst) != shot.hour {
            return result;
        }
        if next == Ok(true) {
            active.shot = Some(shot);
            return result;
        }
        *slot = None;
        if next.is_ok() {
            HAND_BACK.store(true, SeqCst);
        }
        PLAYING.store(0, SeqCst);
        drop(slot);
        if let Err(reason) = next {
            log::line(&format!("camera: stopped, {reason}"));
        }
        shot.finish(&host, next.is_ok());
    }
    result
}

/// Check the optional parts independently of whether a mod supplied routes.
#[cfg(feature = "scene")]
pub fn scene_supported(carry: bool) -> bool {
    HOST.lock().is_ok_and(|h| {
        h.is_some_and(|host| {
            host.base == 0
                || (host.attached()
                    && scene_hud::ready()
                    && (!carry || scene_object::compatible(&host)))
        })
    })
}

/// # Safety
/// Called only at startup with the identified image and its build.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = PLACES
        .iter()
        .find(|p| p.sha256 == build.sha256)
        .ok_or("unknown camera build")?;
    unsafe {
        install_at(base, build, places)?;
    }
    #[cfg(feature = "scene")]
    if let Err(why) = unsafe { scene_hud::install(base) } {
        // A missing film interface must never disable ordinary camera paths.
        log::line(&format!("scene stays off: {why}"));
    }
    Ok(())
}

/// # Safety
/// As for install. The supplied places must belong to this image or the test stand-in.
pub unsafe fn install_at(base: usize, build: &Build, places: &Places) -> Result<(), String> {
    let host = Host {
        base,
        build: *build,
        places: *places,
    };
    let original = base + places.update.rva;
    let slot = host.slot(UPDATE);
    let mut state = HOST.lock().map_err(|_| "internal lock")?;
    if state.is_some() || !host.intact() || read::<usize>(slot) != Some(original) {
        return Err("unexpected camera controls".into());
    }
    ORIGINAL.store(original, SeqCst);
    if !unsafe { memory::replace_pointer(slot, original, update as Update as usize) } {
        return Err("the camera update could not be hooked".into());
    }
    *state = Some(host);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// Called before play if installation fails. Leave any later replacement alone.
pub unsafe fn uninstall() {
    effects::cancel();
    #[cfg(feature = "scene")]
    {
        scene::cancel();
        unsafe { scene_hud::uninstall() };
    }
    drop_shot();
    if let Ok(mut state) = HOST.lock()
        && let Some(host) = state.take()
    {
        let original = host.base + host.places.update.rva;
        unsafe { memory::replace_pointer(host.slot(UPDATE), update as Update as usize, original) };
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn several_hundred_paths_load_from_one_mod_file() {
        let mod_folder = std::env::temp_dir().join(format!("hse-paths-{}", std::process::id()));
        std::fs::create_dir_all(mod_folder.join("hse")).unwrap();
        let mut text = String::from("camera 1\n");
        for n in 0..500 {
            text.push_str(&format!("path tour_{n}\nat 1 2\npan 1000 3 4\nhold 30000\nend\n"));
        }
        std::fs::write(mod_folder.join("hse/camera.txt"), &text).unwrap();
        let plan = super::read_paths(std::slice::from_ref(&mod_folder), &mut Vec::new());
        std::fs::remove_dir_all(mod_folder).unwrap();
        // Above the 64 paths, 64 KiB and 20 seconds of 0.2.0.
        assert!(text.len() > 16 * 1024);
        assert_eq!(plan.tracks.len(), 500);
        assert!(plan.tracks.contains_key("tour_499"));
    }
    use super::*;

    #[test]
    fn replacing_an_active_shot_never_extends_its_deadline() {
        let start = Instant::now();
        let first = deadline_for(start, None, 598_000);
        let later = start + Duration::from_secs(597);
        assert_eq!(first, Some(start + Duration::from_secs(600)));
        assert_eq!(deadline_for(later, first, 3_000), first);
        assert_eq!(deadline_for(later, first, 3_001), None);
    }
}
