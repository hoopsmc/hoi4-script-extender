//! One voluntary pointer demonstration at a live button or a measured fallback.
//! The script owns visibility. We never synthesize clicks, keep focus, grab
//! input, clear a campaign flag or reclaim the pointer after interruption.
use super::{HOST, Host, input, local_player, scene_input};
use crate::{flags, hour, log, memory};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetClientRect, GetClipCursor, GetCursorPos, SetCursorPos, WindowFromPoint,
};

pub(crate) const TRIGGER: &str = "hse_feature_guide_pointer";
const WIN_9926: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";
const OPEN: &str = "hse_guide_open";
const GO: &str = "hse_guide_to_";
const TRAVEL: Duration = Duration::from_millis(900);
const MAX_GAP: Duration = Duration::from_millis(200);
const SCAN: Duration = Duration::from_millis(80);
const MAX_BYTES: u64 = 256 * 1024;
type Point = [i32; 2];
#[path = "guide_hit.rs"]
mod hit;

#[derive(Clone, Debug)]
struct Named {
    window: String,
    button: String,
    travel: Duration,
}

#[derive(Default)]
struct Layouts {
    fixed: BTreeMap<Point, Point>,
    live: Option<Named>,
}

const OPENING: Duration = Duration::from_secs(3);
#[derive(Debug, PartialEq)]
enum Hit {
    Wait,
    Skip(&'static str),
    At(Point),
}
type Targets = BTreeMap<String, Layouts>;
static TARGETS: std::sync::RwLock<Option<&'static Targets>> = std::sync::RwLock::new(None);

fn targets() -> Option<&'static Targets> {
    TARGETS.read().ok().and_then(|targets| *targets)
}
static SESSION: Mutex<Option<Session>> = Mutex::new(None);

#[cfg(test)]
#[path = "guide_pointer_tests.rs"]
mod tests;

fn add(targets: &mut Targets, text: &str) -> Result<(), &'static str> {
    parse(targets, text, false)
}

fn parse(targets: &mut Targets, text: &str, live: bool) -> Result<(), &'static str> {
    for line in text.trim_start_matches('\u{feff}').lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut words = line.split_whitespace();
        let name = words.next().ok_or("missing button name")?;
        if name.len() > 80
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err("invalid button name");
        }
        if live {
            let valid = |word: &&str| word.len() <= 255 && !word.chars().any(char::is_control);
            let window = words.next().filter(valid).ok_or("expected window name")?;
            let button = words.next().filter(valid).ok_or("expected element name")?;
            if words.next().is_some() {
                return Err("expected alias window button");
            }
            let slot = &mut targets.entry(name.to_owned()).or_default().live;
            if slot.is_some() {
                return Err("duplicate guide element");
            }
            *slot = Some(Named {
                window: window.into(),
                button: button.into(),
                travel: TRAVEL,
            });
            continue;
        }
        let mut numbers = [0i32; 6];
        for value in &mut numbers {
            *value = words
                .next()
                .and_then(|s| s.parse().ok())
                .ok_or("expected six integers")?;
        }
        let [w, h, x, y, width, height] = numbers;
        if words.next().is_some()
            || !(1..=32768).contains(&w)
            || !(1..=32768).contains(&h)
            || width <= 0
            || height <= 0
            || x < 0
            || y < 0
            || x > w - width
            || y > h - height
        {
            return Err("invalid or clipped button");
        }
        let point = [x + width / 2, y + height / 2];
        if targets
            .entry(name.to_owned())
            .or_default()
            .fixed
            .insert([w, h], point)
            .is_some()
        {
            return Err("duplicate guide button and client size");
        }
    }
    Ok(())
}

fn read_all(folders: &[PathBuf]) -> Result<Targets, String> {
    let mut targets = Targets::new();
    for folder in folders {
        for (path, live) in [
            ("hse/guide_targets.txt", false),
            ("hse/guide_elements.txt", true),
        ] {
            let file = match std::fs::File::open(folder.join(path)) {
                Ok(f) => f,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                Err(_) => return Err("unreadable guide file".into()),
            };
            let mut text = String::new();
            file.take(MAX_BYTES + 1)
                .read_to_string(&mut text)
                .map_err(|_| "invalid guide file")?;
            if text.len() as u64 > MAX_BYTES {
                return Err("guide file too large".into());
            }
            let owner = folder.file_name().unwrap_or_default().to_string_lossy();
            parse(&mut targets, &text, live).map_err(|why| format!("{owner}: {path}: {why}"))?;
        }
    }
    Ok(targets)
}

pub(super) fn select(folders: &[PathBuf]) {
    if targets().is_some() {
        return;
    }
    set(read_all(folders).unwrap_or_else(|why| {
        log::line(&format!("guide pointer stays off: {why}"));
        Targets::new()
    }));
}

fn set(read: Targets) {
    if let Ok(mut known) = TARGETS.write() {
        *known = Some(Box::leak(Box::new(read)));
    }
}

pub(super) fn check(text: &str, live: bool) -> Result<(), String> {
    let read = |part: &str| {
        if live {
            parse(&mut Targets::new(), part, true)
        } else {
            add(&mut Targets::new(), part)
        }
    };
    read(text).map_err(|why| match crate::faults::line_of(text, &why, read) {
        0 => why.to_owned(),
        line => format!("line {line}: {why}"),
    })
}

pub(super) fn reread(folders: &[PathBuf]) -> Result<(), String> {
    read_all(folders).map(set)
}

fn supported(host: Host) -> bool {
    host.base != 0
        && host.build.sha256 == WIN_9926
        && memory::in_image_code(host.base, host.base + local_player::CHECK.rva)
        && hour::stands(host.base, &local_player::CHECK)
}

pub(crate) fn enabled() -> bool {
    targets().is_some_and(|t| {
        t.values().any(|l| {
            if l.live.is_some() {
                hit::ready()
            } else {
                !l.fixed.is_empty()
            }
        })
    }) && HOST.lock().is_ok_and(|h| h.is_some_and(supported))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Sample {
    window: usize,
    origin: Point,
    size: Point,
    cursor: Point,
    stamp: u32,
}

impl Sample {
    fn screen(self, [x, y]: Point) -> Option<POINT> {
        if !(0..self.size[0]).contains(&x) || !(0..self.size[1]).contains(&y) {
            return None;
        }
        Some(POINT {
            x: self.origin[0].checked_add(x)?,
            y: self.origin[1].checked_add(y)?,
        })
    }
}

fn inside(window: HWND, p: POINT) -> bool {
    let mut clip = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    unsafe {
        GetClipCursor(&mut clip) != 0
            && (clip.left..clip.right).contains(&p.x)
            && (clip.top..clip.bottom).contains(&p.y)
            && WindowFromPoint(p) == window
    }
}

// Read the OS pointer, never the spotlight position.
fn sample() -> Option<Sample> {
    let window = scene_input::focused_window()?;
    let stamp = input().ok()?.stamp;
    let mut rect = RECT {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    let mut origin = POINT { x: 0, y: 0 };
    let mut pos = POINT { x: 0, y: 0 };
    unsafe {
        if GetClientRect(window, &mut rect) == 0
            || ClientToScreen(window, &mut origin) == 0
            || GetCursorPos(&mut pos) == 0
            || !inside(window, pos)
        {
            return None;
        }
    }
    let now = Sample {
        window: window as usize,
        origin: [origin.x, origin.y],
        size: [rect.right, rect.bottom],
        cursor: [pos.x.checked_sub(origin.x)?, pos.y.checked_sub(origin.y)?],
        stamp,
    };
    now.screen(now.cursor)?;
    Some(now)
}

#[derive(Clone, Copy)]
struct Flight {
    token: i32,
    start: Instant,
    last: Instant,
    from: Point,
    expected: Sample,
}

#[derive(Default)]
struct Guide {
    ready: Option<Sample>,
    interrupted: bool,
    flight: Option<Flight>,
    waiting: Option<(i32, Instant)>,
}

// A held flag is a single demonstration, even after arrival, cancellation or
// loading a save. Only a separate, target-free lesson frame can arm it.
impl Guide {
    fn advance(
        &mut self,
        order: Order<'_>,
        now: Instant,
        observe: impl FnOnce() -> Option<Sample>,
    ) -> Option<(Sample, Point, Point)> {
        match order {
            Order::Ready => {
                // Capture the first released frame once. Escape, a click or
                // moving away while a delayed cue waits revokes this attempt.
                self.flight = None;
                self.waiting = None;
                if !self.interrupted {
                    let current = observe();
                    if self.ready.is_some() && self.ready != current {
                        self.interrupted = true;
                        self.ready = None;
                    } else {
                        self.ready = current;
                    }
                }
            }
            Order::Point(token, layouts) if self.ready.is_some() || self.flight.is_some() => {
                if layouts.live.is_none()
                    && let Some(current) = observe()
                    && let Some(&to) = layouts.fixed.get(&current.size)
                {
                    return self
                        .step(now, token, to, current, TRAVEL, false)
                        .map(|p| (current, p, to));
                }
                *self = Self::default();
            }
            _ => *self = Self::default(),
        }
        None
    }

    fn live(
        &mut self,
        now: Instant,
        token: i32,
        target: &Named,
        current: Option<Sample>,
        locate: impl FnOnce(Point) -> Hit,
    ) -> Option<(Sample, Point, Point)> {
        let expected = self.flight.map(|f| f.expected).or(self.ready);
        let Some(current) = current.filter(|c| Some(*c) == expected) else {
            *self = Self::default();
            return None;
        };
        let (initial, since) = *self.waiting.get_or_insert((token, now));
        if initial != token {
            *self = Self::default();
            return None;
        }
        let result = if self.flight.is_none() && now.saturating_duration_since(since) >= OPENING {
            Hit::Skip("not visible within three seconds")
        } else {
            locate(current.size)
        };
        let reason = match result {
            Hit::At(to) => {
                return self
                    .step(now, token, to, current, target.travel, true)
                    .map(|p| (current, p, to));
            }
            Hit::Wait if self.flight.is_none() => return None,
            Hit::Wait => "button disappeared",
            Hit::Skip(reason) => reason,
        };
        log::line(&format!(
            "guide pointer skipped {}/{}: {reason}",
            target.window, target.button
        ));
        *self = Self::default();
        None
    }

    fn step(
        &mut self,
        now: Instant,
        token: i32,
        to: Point,
        observed: Sample,
        travel: Duration,
        follow: bool,
    ) -> Option<Point> {
        if let Some(ready) = self.ready.take() {
            if ready != observed {
                return None;
            }
            self.flight = Some(Flight {
                token,
                start: now,
                last: now,
                from: observed.cursor,
                expected: observed,
            });
            return None;
        }
        let mut flight = self.flight.take()?;
        if flight.token != token
            || flight.expected != observed
            || now.saturating_duration_since(flight.last) > MAX_GAP
        {
            return None;
        }
        let elapsed = now.saturating_duration_since(flight.start);
        let t = (elapsed.as_secs_f64() / travel.as_secs_f64()).min(1.0);
        let blend = t * t * (3.0 - 2.0 * t);
        let next = std::array::from_fn(|i| {
            (flight.from[i] as f64 + (to[i] - flight.from[i]) as f64 * blend).round() as i32
        });
        if elapsed < travel && (follow || next != to) {
            flight.last = now;
            flight.expected.cursor = next;
            self.flight = Some(flight);
        }
        (next != observed.cursor).then_some(next)
    }
}

enum Order<'a> {
    Off,
    Ready,
    Point(i32, &'a Layouts),
}

fn order<'a>(list: &[flags::Flag], targets: &'a Targets) -> Order<'a> {
    if !list.iter().any(|f| f.name.as_ref() == OPEN) {
        return Order::Off;
    }
    let mut selected = list
        .iter()
        .filter_map(|f| Some((f.token, f.name.strip_prefix(GO)?)));
    let Some((token, name)) = selected.next() else {
        return Order::Ready;
    };
    match (targets.get(name), selected.next()) {
        (Some(layouts), None) => Order::Point(token, layouts),
        _ => Order::Off,
    }
}

struct Session {
    campaign: hour::Campaign,
    player: i32,
    index: Option<usize>,
    next: Instant,
    guide: Guide,
    live: Option<Cue>,
    paint: bool,
}

struct Cue {
    token: i32,
    target: Named,
    lua: bool,
}

struct Request {
    campaign: hour::Campaign,
    player: i32,
    target: Named,
    at: Instant,
    sample: Sample,
}

static REQUEST: Mutex<Option<Request>> = Mutex::new(None);

#[cfg(feature = "lua")]
pub(crate) fn point(window: &str, button: &str, seconds: f64) -> bool {
    let Ok(travel) = Duration::try_from_secs_f64(seconds) else {
        return false;
    };
    if travel.is_zero()
        || window.is_empty()
        || button.is_empty()
        || window.len() > 255
        || button.len() > 255
        || window.contains('\0')
        || button.contains('\0')
    {
        return false;
    }
    let Some(host) = HOST.lock().ok().and_then(|h| *h).filter(|h| supported(*h)) else {
        return false;
    };
    let Some((campaign, true)) = hour::paint_campaign() else {
        return false;
    };
    if !hit::ready() || !hour::is_single_player() || hour::loading() || hour::running() {
        return false;
    }
    let Some((player, _)) = local_player::player_flags(host.base, &host.build, &mut None) else {
        return false;
    };
    let Some(sample) = sample() else { return false };
    let Ok(mut request) = REQUEST.try_lock() else {
        return false;
    };
    if request.is_some()
        || !SESSION.try_lock().is_ok_and(|s| {
            s.as_ref()
                .is_none_or(|s| s.live.is_none() && s.guide.flight.is_none())
        })
    {
        return false;
    }
    *request = Some(Request {
        campaign,
        player,
        at: Instant::now(),
        sample,
        target: Named {
            window: window.into(),
            button: button.into(),
            travel,
        },
    });
    true
}

pub(super) fn check_renderer(base: usize) {
    hit::check(base);
}

pub(super) fn painted(base: usize, arg: usize) {
    let Ok(mut state) = SESSION.try_lock() else {
        return;
    };
    let Some(s) = state.as_mut().filter(|s| s.paint) else {
        return;
    };
    s.paint = false;
    let Some(cue) = &s.live else { return };
    let now = Instant::now();
    if now.saturating_duration_since(s.next) > MAX_GAP
        || hour::loading()
        || hour::running()
        || hour::paint_campaign() != Some((s.campaign, true))
    {
        *state = None;
        return;
    }
    if let Some(step) = s.guide.live(now, cue.token, &cue.target, sample(), |size| {
        hit::locate(base, arg, &cue.target, size)
    }) && !move_cursor(step, s.campaign)
    {
        log::line("guide pointer stopped: input changed or client covered");
        s.guide = Guide::default();
    }
    if s.guide.ready.is_none() && s.guide.flight.is_none() {
        s.live = None;
        s.guide = Guide::default();
    }
}

pub(super) fn cancel() {
    if let Ok(mut pending) = REQUEST.try_lock() {
        *pending = None;
    }
    if let Ok(mut state) = SESSION.try_lock() {
        *state = None;
    }
}

pub(super) fn frame(screen: usize, blocked: bool) {
    let request = REQUEST.try_lock().ok().and_then(|mut q| q.take());
    let targets = targets();
    let Ok(mut state) = SESSION.try_lock() else {
        return;
    };
    let now = Instant::now();
    if blocked || hour::running() || hour::loading() {
        *state = None;
        return;
    }
    if request.is_none()
        && state.as_ref().is_none_or(|s| s.live.is_none())
        && targets.is_none_or(|t| t.is_empty())
    {
        *state = None;
        return;
    }
    if request.is_none()
        && state
            .as_ref()
            .is_some_and(|s| s.guide.flight.is_none() && now < s.next)
    {
        return;
    }
    // A failed read drops the old permission. Recheck the local tag and store each scan.
    let old = state.take();
    let Some(host) = HOST.lock().ok().and_then(|h| *h).filter(|h| supported(*h)) else {
        return;
    };
    let Some(view) = host
        .view()
        .filter(|v| v.screen == screen && hour::paint_campaign() == Some((v.campaign, true)))
    else {
        return;
    };
    let mut index = old.as_ref().and_then(|s| s.index);
    let Some((player, store)) = local_player::player_flags(host.base, &host.build, &mut index)
    else {
        return;
    };
    let list = flags::ours(host.base, &host.build, store);
    let mut old = old.filter(|s| s.campaign == view.campaign && s.player == player);
    let mut live = old.as_mut().and_then(|s| s.live.take()).filter(|c| c.lua);
    let mut guide = old
        .map(|s| {
            if now > s.next + MAX_GAP && (s.guide.ready.is_some() || s.guide.flight.is_some()) {
                Guide {
                    interrupted: true,
                    ..Guide::default()
                }
            } else {
                s.guide
            }
        })
        .unwrap_or_default();
    let command = targets.map_or(Order::Off, |t| order(&list, t));
    if let Some(q) = request.filter(|q| {
        q.campaign == view.campaign && q.player == player && now.duration_since(q.at) <= MAX_GAP
    }) {
        live = Some(Cue {
            token: 0,
            target: q.target,
            lua: true,
        });
        guide = Guide {
            ready: Some(q.sample),
            waiting: Some((0, q.at)),
            ..Guide::default()
        };
    }
    let active = guide.ready.is_some() || guide.flight.is_some();
    if !active {
        live = None;
    }
    if live.is_none()
        && active
        && let Order::Point(token, layouts) = &command
        && let Some(target) = &layouts.live
    {
        if hit::ready() {
            live = Some(Cue {
                token: *token,
                target: target.clone(),
                lua: false,
            });
        } else {
            guide = Guide::default();
        }
    }
    if let Some(cue) = &live {
        let (_, since) = *guide.waiting.get_or_insert((cue.token, now));
        if guide.flight.is_none() && now.saturating_duration_since(since) >= OPENING {
            log::line(&format!(
                "guide pointer skipped {}/{}: not visible within three seconds",
                cue.target.window, cue.target.button
            ));
            guide = Guide::default();
            live = None;
        }
    }
    let paint = live.is_some();
    let arming = matches!(command, Order::Ready);
    if !paint
        && let Some(step) = guide.advance(command, now, sample)
        && !move_cursor(step, view.campaign)
    {
        guide = Guide::default();
    }
    *state = Some(Session {
        campaign: view.campaign,
        player,
        index,
        next: if arming || paint { now } else { now + SCAN },
        guide,
        live,
        paint,
    });
}

fn move_cursor((current, next, to): (Sample, Point, Point), campaign: hour::Campaign) -> bool {
    let window = current.window as HWND;
    // Don't cross an overlay or leave the window, even on the last pixel.
    let safe = current.screen(to).is_some_and(|p| inside(window, p))
        && hour::paint_campaign() == Some((campaign, true));
    safe && current.screen(next).is_some_and(|p| {
        inside(window, p) && sample() == Some(current) && unsafe { SetCursorPos(p.x, p.y) != 0 }
    })
}
