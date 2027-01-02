//! The land under the camera: global variables `hse_camera_state`, `hse_camera_province` and
//! `hse_camera_height` (0 to 100) while a mod sets `hse_camera_land`, and `hse_on_camera_land`
//! (ROOT = the player, FROM = the state) when another state is in the middle of a view that rests.
//! This is the local picture, so never in a shared game.

use crate::build_table::Build;
use crate::events::{self, Who};
use crate::map_view::{self as map, Look};
use crate::{flags, frame, hour, script_vars, world};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const TRIGGER: &str = "hse_feature_camera_land";
const FLAG: &str = "hse_camera_land";
const REST: Duration = Duration::from_millis(400);
const PACE: Duration = Duration::from_millis(100);
/// The game's own nearest and farthest camera height.
const LOW: f32 = 50.0;
const HIGH: f32 = 3000.0;

/// 0 at the nearest zoom, 100 at the farthest. Each step of the wheel counts alike.
pub fn height(eye: f32) -> i32 {
    ((eye.clamp(LOW, HIGH) / LOW).ln() / (HIGH / LOW).ln() * 100.0).round() as i32
}

/// Follows one campaign. Pure, so that it can be tried without the game.
#[derive(Default)]
pub struct Watch {
    seen: Option<(Look, Instant)>,
    told: i32,
}

impl Watch {
    /// The state that is to be reported now, if any.
    pub fn step(&mut self, look: Look, state: i32, now: Instant) -> Option<i32> {
        let moved = |a: [f32; 3], b: [f32; 3]| (0..3).any(|i| (a[i] - b[i]).abs() > 0.5);
        match self.seen {
            Some((old, since)) if !moved(old.eye, look.eye) && !moved(old.aim, look.aim) => {
                if now.saturating_duration_since(since) >= REST && state > 0 && state != self.told {
                    self.told = state;
                    return Some(state);
                }
            }
            _ => self.seen = Some((look, now)),
        }
        None
    }
}

struct Live {
    campaign: hour::Campaign,
    watch: Watch,
    written: Option<[i32; 3]>,
}

static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
static LIVE: Mutex<Option<Live>> = Mutex::new(None);

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    map::check(base, build)?;
    script_vars::check(base, build)?;
    let step = frame::Step { name: "camera_land", before: None, after: Some(after) };
    unsafe { frame::add(base, build, step) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    unsafe { frame::remove("camera_land") };
    if let Ok(mut live) = LIVE.lock() {
        *live = None;
    }
}

unsafe fn after(base: usize, build: &Build, screen: usize) {
    let now = Instant::now();
    // Also without a mod that asks: looking for the flag in every picture would cost everybody.
    let Ok(mut next) = NEXT.lock() else { return };
    if next.is_some_and(|next| now < next) {
        return;
    }
    *next = Some(now + PACE);
    drop(next);
    let Ok(mut slot) = LIVE.lock() else { return };
    let Some((campaign, true)) = hour::campaign() else {
        *slot = None;
        return;
    };
    if hour::running() || hour::paint_campaign() != Some((campaign, true)) {
        return;
    }
    if !flags::global(base, build).iter().any(|f| &*f.name == FLAG) {
        *slot = None;
        return;
    }
    if slot.as_ref().is_none_or(|live| live.campaign != campaign) {
        *slot = Some(Live { campaign, watch: Watch::default(), written: None });
    }
    let Some(live) = slot.as_mut() else { return };
    let (Some(look), Some(country)) = (map::look(screen), map::player(base, build)) else { return };
    let province = unsafe { map::province_at(base, screen, look.aim[0], look.aim[2]) }.unwrap_or(0);
    let state = world::province(base, build, province)
        .and_then(|at| map::state_of(build, at))
        .unwrap_or(0);
    let values = [province, state, height(look.eye[1])];
    if live.written != Some(values) {
        let names = ["hse_camera_province", "hse_camera_state", "hse_camera_height"];
        unsafe {
            events::with_country(base, build, country, |scope| {
                for (name, value) in names.into_iter().zip(values) {
                    script_vars::set_global(base, build, scope, name, value.into());
                }
            });
        }
        live.written = Some(values);
    }
    let report = live.watch.step(look, state, now);
    // The script may load or change anything. Hold no lock over it.
    drop(slot);
    if let Some(state) = report {
        let chain = [Who::Country(country), Who::State(state)];
        if unsafe { events::now(base, build, campaign, "hse_on_camera_land".into(), &chain) } {
            #[cfg(feature = "scene")]
            crate::ground::after_scene_effect(base, build, campaign);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_is_told_once_and_only_when_the_view_rests() {
        let at = |x: f32| Look { eye: [x, 300.0, 0.0], aim: [x, 9.5, 0.0] };
        let start = Instant::now();
        let ms = |n| start + Duration::from_millis(n);
        let mut watch = Watch::default();
        assert_eq!(watch.step(at(0.0), 64, ms(0)), None);
        assert_eq!(watch.step(at(0.0), 64, ms(300)), None);
        assert_eq!(watch.step(at(0.0), 64, ms(400)), Some(64));
        assert_eq!(watch.step(at(0.0), 64, ms(900)), None);
        // Moving: the time of rest starts anew.
        assert_eq!(watch.step(at(9.0), 16, ms(1000)), None);
        assert_eq!(watch.step(at(18.0), 16, ms(1500)), None);
        assert_eq!(watch.step(at(18.0), 16, ms(1800)), None);
        assert_eq!(watch.step(at(18.0), 16, ms(1900)), Some(16));
        // Sea is not a state.
        assert_eq!(watch.step(at(40.0), 0, ms(2000)), None);
        assert_eq!(watch.step(at(40.0), 0, ms(3000)), None);
        assert_eq!([height(50.0), height(3000.0), height(9.0), height(387.0)], [0, 100, 0, 50]);
    }
}
