//! Local effects sampled once on the map frame. Keep the world camera intact.
#[path = "positioned_sound.rs"]
pub(crate) mod sound;
use super::{HOST, Host, View};
use crate::build_table::code;
use crate::memory::{self, read};
use crate::{flags, hour, log};
use std::f32::consts::TAU;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};

pub(crate) const SHAKE: &str = "hse_feature_camera_shake";
const VIEW: [usize; 3] = [0x10, 0x230, 0x450];
const EYE: usize = 0x180;
const AIM: usize = 0x18c;
const UP: usize = 0x198;
const POLL: Duration = Duration::from_millis(50);
static SUPPORTED: AtomicBool = AtomicBool::new(false);
static UPDATING: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<Effects>> = Mutex::new(None);

pub(crate) fn select(base: usize) -> bool {
    let ok = base != 0
        && [
            code(0x194697b, 0x8ad7_c144_5518_c0c4),
            code(0x1946c12, 0x94dc_e3ec_5fc8_d413),
            code(0x1946d2d, 0x906d_ceaa_9612_ea97),
            code(0x1946e5e, 0x1b11_6976_461f_87eb),
            code(0x1944bc7, 0x5b42_ea3c_851c_8305),
            code(0x239e369, 0x6bc2_f7dc_50a0_8369),
        ]
        .iter()
        .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c));
    SUPPORTED.store(ok, SeqCst);
    ok
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shake {
    start: Instant,
    seconds: f32,
    strength: f32,
    centre: Option<(f32, f32, f32)>,
}

fn value(list: &[flags::Flag], key: &str) -> Option<i16> {
    let mut values = list
        .iter()
        .filter(|f| f.name.as_ref() == key)
        .map(|f| f.value);
    let first = values.next()?;
    values.all(|v| v == first).then_some(first)
}

fn shake_field(name: &str) -> bool {
    matches!(
        name,
        "hse_camera_shake"
            | "hse_shake_ms"
            | "hse_shake_x"
            | "hse_shake_z"
            | "hse_shake_radius"
            | "hse_camera_shake_stop"
    )
}

pub(crate) fn loaded(base: usize, build: &crate::build_table::Build) {
    let store = flags::global_store(base, build);
    for f in flags::ours(base, build, store) {
        if (SUPPORTED.load(SeqCst) && shake_field(&f.name))
            || (sound::active() && sound::owns(&f.name))
        {
            unsafe { flags::clear(base, build, store, f.token) };
        }
    }
}

impl Shake {
    fn read(list: &[flags::Flag], now: Instant, width: u32, height: u32) -> Option<Self> {
        let strength = value(list, "hse_camera_shake").filter(|s| (1..=100).contains(s))?;
        let ms = value(list, "hse_shake_ms").filter(|d| (100..=30_000).contains(d))?;
        let centre = match (
            value(list, "hse_shake_x"),
            value(list, "hse_shake_z"),
            value(list, "hse_shake_radius"),
        ) {
            (None, None, None) => None,
            (Some(x), Some(z), Some(r)) if (x as u32) < width && (z as u32) < height && r > 0 => {
                Some((x as f32, z as f32, r as f32))
            }
            _ => return None,
        };
        Some(Self {
            start: now,
            seconds: ms as f32 / 1000.,
            strength: strength as f32 / 100.,
            centre,
        })
    }

    fn offset(self, now: Instant, original: Vectors, width: f32) -> Option<[f32; 3]> {
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        if t >= self.seconds {
            return None;
        }
        let attenuation = self.centre.map_or(1., |(x, z, r)| {
            let dx = (original.aim[0] - x).abs().rem_euclid(width);
            let d = dx.min(width - dx).hypot(original.aim[2] - z);
            let u = (1. - d / r).clamp(0., 1.);
            u * u * (3. - 2. * u)
        });
        // A short attack and a smooth decay end at zero even at low frame
        // rates. Absolute time makes a paused clock and a dropped frame safe.
        let envelope = (t / 0.055).min(1.) * (1. - t / self.seconds).powi(2);
        let height = (original.eye[1] - original.aim[1]).abs().clamp(5., 240.);
        let a = height * 0.022 * self.strength * attenuation * envelope;
        let wave = |f: f32| (TAU * t * f).sin();
        Some([
            a * (0.68 * wave(7.7) + 0.32 * wave(14.3)),
            0.,
            a * (0.63 * wave(10.1) + 0.37 * wave(17.9)),
        ])
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Vectors {
    eye: [f32; 3],
    aim: [f32; 3],
    up: [f32; 3],
}

impl Vectors {
    fn read(at: usize) -> Option<Self> {
        let eye = read::<[f32; 3]>(at + EYE)?;
        let aim = read::<[f32; 3]>(at + AIM)?;
        let up = read::<[f32; 3]>(at + UP)?;
        eye.iter()
            .chain(&aim)
            .chain(&up)
            .all(|n| n.is_finite())
            .then_some(Self { eye, aim, up })
    }

    fn shifted(self, delta: [f32; 3]) -> Self {
        Self {
            eye: std::array::from_fn(|i| self.eye[i] + delta[i]),
            aim: std::array::from_fn(|i| self.aim[i] + delta[i]),
            up: self.up,
        }
    }

    fn put(self, host: &Host, at: usize) {
        type Rebuild = unsafe extern "system" fn(usize);
        // The entire camera is writable and the view builder was checked by
        // Host::attached. Wrap and project would change gameplay coordinates.
        unsafe {
            ((at + EYE) as *mut [f32; 3]).write_unaligned(self.eye);
            ((at + AIM) as *mut [f32; 3]).write_unaligned(self.aim);
            ((at + UP) as *mut [f32; 3]).write_unaligned(self.up);
            let rebuild =
                std::mem::transmute::<usize, Rebuild>(host.base + host.places.rebuild.rva);
            rebuild(at);
        }
    }
}

#[derive(Default)]
struct Effects {
    view: Option<View>,
    next: Option<Instant>,
    shake: Option<Shake>,
    previous: [Option<(Vectors, Vectors)>; 3],
}

impl Effects {
    fn restore(&mut self, host: &Host) {
        let previous = std::mem::take(&mut self.previous);
        if previous.iter().all(Option::is_none) {
            return;
        }
        let Some(view) = self
            .view
            .filter(|v| host.view() == Some(*v) && host.attached())
        else {
            return;
        };
        for (off, pair) in VIEW.into_iter().zip(previous) {
            let at = view.camera + off;
            if let Some((original, drawn)) = pair
                && let Some(live) = Vectors::read(at)
            {
                // A game pan can replace the eye and aim between updates.
                // Restore each field only while it still contains our draw.
                let next = Vectors {
                    eye: if live.eye == drawn.eye {
                        original.eye
                    } else {
                        live.eye
                    },
                    aim: if live.aim == drawn.aim {
                        original.aim
                    } else {
                        live.aim
                    },
                    up: if live.up == drawn.up {
                        original.up
                    } else {
                        live.up
                    },
                };
                if next != live {
                    next.put(host, at);
                }
            }
        }
    }

    fn scan(&mut self, host: &Host, view: View, now: Instant) {
        let store = flags::global_store(host.base, &host.build);
        let request = flags::ours(host.base, &host.build, store);
        sound::dispatch(host, view, store, &request);
        if !SUPPORTED.load(SeqCst) {
            return;
        }
        let stop = value(&request, "hse_camera_shake_stop").is_some();
        if stop || value(&request, "hse_camera_shake").is_some() {
            if !host.attached() || host.view() != Some(view) {
                self.shake = None;
                return;
            }
            self.shake = if stop {
                None
            } else {
                Shake::read(&request, now, view.width, view.height)
            };
            if !stop && self.shake.is_none() {
                log::line("camera: invalid shake strength, time or centre");
            }
            for f in &request {
                if shake_field(&f.name) {
                    // Copy the request before clearing its one-shot fields.
                    unsafe { flags::clear(host.base, &host.build, store, f.token) };
                }
            }
        }
    }

    fn render(&mut self, host: &Host, screen: usize) {
        let now = Instant::now();
        let scan = self.next.is_none_or(|t| now >= t);
        if !scan && self.shake.is_none() {
            return;
        }
        if scan {
            self.next = Some(now + POLL);
        }
        let Some(view) = host.view().filter(|v| v.screen == screen) else {
            self.shake = None;
            self.view = None;
            return;
        };
        if self.view.replace(view) != Some(view) {
            self.shake = None;
        }
        if scan {
            self.scan(host, view, now);
        }
        if self.shake.is_none() {
            return;
        }
        let Some(original) = Vectors::read(view.camera + VIEW[0]) else {
            return;
        };
        let offset = self
            .shake
            .and_then(|s| s.offset(now, original, view.width as f32));
        if offset.is_none() {
            self.shake = None
        }
        let delta = offset.unwrap_or_default();
        if delta == [0.; 3] || !host.attached() || host.view() != Some(view) {
            return;
        }
        let wrap = read::<u8>(view.camera + 0x6f8) == Some(1);
        for (i, off) in VIEW.into_iter().enumerate() {
            if i != 0 && (!wrap || read::<u8>(view.camera + 0x66f + i) != Some(1)) {
                continue;
            }
            let at = view.camera + off;
            let Some(before) = Vectors::read(at) else {
                continue;
            };
            let after = before.shifted(delta);
            after.put(host, at);
            self.previous[i] = Some((before, after));
        }
    }
}

pub(super) fn around(screen: usize, original: impl FnOnce() -> usize) -> usize {
    if (!SUPPORTED.load(SeqCst) && !sound::active())
        || hour::loading()
        || hour::running()
        || UPDATING.swap(true, SeqCst)
    {
        return original();
    }
    let host = HOST.lock().ok().and_then(|h| *h);
    let mut state = STATE
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .unwrap_or_default();
    let generation = hour::generation();
    if let Some(host) = host {
        state.restore(&host);
    }
    let result = original();
    if let Some(host) = host
        && generation == hour::generation()
        && !hour::loading()
        && !hour::running()
    {
        state.render(&host, screen);
        if let Ok(mut slot) = STATE.lock() {
            *slot = Some(state);
        }
    }
    UPDATING.store(false, SeqCst);
    result
}

pub(crate) fn cancel() {
    let saved = STATE.lock().ok().and_then(|mut slot| slot.take());
    if let Some(mut state) = saved
        && let Some(host) = HOST.lock().ok().and_then(|h| *h)
    {
        state.restore(&host);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn camera_shake_uses_the_short_seam_and_never_changes_the_look_direction() {
        let start = Instant::now();
        let at = |x| Vectors {
            eye: [x, 110., 30.],
            aim: [x, 10., 60.],
            up: [0., 1., 0.],
        };
        let shake = Shake {
            start,
            seconds: 1.,
            strength: 1.,
            centre: Some((2., 60., 20.)),
        };
        let now = start + Duration::from_millis(100);
        let delta = shake.offset(now, at(998.), 1000.).unwrap();
        assert_ne!(delta, [0.; 3]);
        assert_eq!(delta, shake.offset(now, at(6.), 1000.).unwrap());
        assert_eq!(shake.offset(now, at(22.), 1000.), Some([0.; 3]));
        assert_eq!(
            shake.offset(start + Duration::from_secs(1), at(2.), 1000.),
            None
        );
        let shifted = at(998.).shifted(delta);
        assert!((shifted.aim[2] - shifted.eye[2] - 30.).abs() < 1e-4);
        assert!((shifted.eye[0] - at(-2.).shifted(delta).eye[0] - 1000.).abs() < 1e-4);
        assert_eq!(shifted.eye[1], 110.);
    }
}
