//! Optional interpolation for ordinary hourly script movement. Only the
//! render instance moves between hours. Script and saves always see the
//! last position, height and rotation written by the mod.
use super::{Entity, Host, Native, UNIT, View, find};
use crate::build_table::Build;
use crate::camera::{HOST, PAUSED, scene};
use crate::memory::read;
use crate::{flags, hour};
use std::collections::BTreeMap;
use std::f32::consts::TAU;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
struct Point {
    x: f32,
    z: f32,
    lift: f32,
    yaw: f32,
}

impl Point {
    fn saved(entity: Entity, width: u32, height: u32) -> Option<Self> {
        let [x, z, lift] = read::<[i64; 3]>(entity.object + 0x30)?;
        let yaw = read::<i64>(entity.object + 0x60)?;
        let units = |n: i64| n as f32 / UNIT as f32;
        let p = Self {
            x: units(x),
            z: units(z),
            lift: units(lift),
            yaw: units(yaw),
        };
        ((0. ..width as f32).contains(&p.x)
            && (0. ..height as f32).contains(&p.z)
            && p.lift.abs() <= 10_000.)
            .then_some(p)
    }

    fn between(self, to: Self, t: f32, width: f32) -> Self {
        if t <= 0. {
            return self;
        }
        if t >= 1. {
            return to;
        }
        let short = |d: f32, period: f32| (d + period / 2.).rem_euclid(period) - period / 2.;
        Self {
            x: (self.x + t * short(to.x - self.x, width)).rem_euclid(width) % width,
            z: self.z + (to.z - self.z) * t,
            lift: self.lift + (to.lift - self.lift) * t,
            yaw: self.yaw + t * short(to.yaw - self.yaw, TAU),
        }
    }

    fn show(self, entity: Entity, native: &Native) -> Option<()> {
        let size = entity.size()?;
        // Same terrain and water sampling as the position setter, without
        // ever passing the scripted object to a setter or refreshing its clip.
        let y = unsafe { (native.height)(native.map, self.x, self.z) } + self.lift;
        entity
            .draw(native, [self.x, y, self.z], self.yaw, size)
            .ok()
    }
}

#[derive(Clone, Copy)]
struct Track {
    // Comparison only. A frame always acquires a fresh entity by id.
    identity: Entity,
    from: Point,
    to: Point,
    start: Instant,
    duration: Duration,
    retiring: bool,
}

impl Track {
    fn at(&self, now: Instant, width: f32) -> Point {
        if self.duration.is_zero() {
            return self.to;
        }
        let elapsed = now.saturating_duration_since(self.start);
        self.from.between(
            self.to,
            elapsed.as_secs_f32() / self.duration.as_secs_f32(),
            width,
        )
    }

    fn target(
        old: Option<&Self>,
        identity: Entity,
        to: Point,
        now: Instant,
        width: f32,
        duration: Duration,
    ) -> Self {
        let old = old.filter(|t| t.identity == identity && !t.retiring);
        if let Some(track) = old.filter(|t| t.to == to) {
            return *track;
        }
        let from = old.map_or(to, |t| t.at(now, width));
        Self {
            identity,
            from,
            to,
            start: now,
            duration,
            retiring: false,
        }
    }
}

struct Batch {
    view: View,
    tracks: BTreeMap<u32, Track>,
}

static BATCH: Mutex<Option<Batch>> = Mutex::new(None);

// A film can finish at a different location while the game clock is still
// in the same hour. Never blend back from a pre-film location afterwards.
pub(super) fn forget(id: u32) {
    if let Ok(mut slot) = BATCH.lock()
        && let Some(batch) = slot.as_mut()
    {
        batch.tracks.remove(&id);
    }
}

fn request(name: &str, value: i16) -> Option<(u32, Duration)> {
    let digits = name.strip_prefix("hse_object_glide_")?;
    if value <= 0 || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let id = digits.parse::<i32>().ok()?;
    Some((id as u32, Duration::from_millis(value as u64)))
}

fn host() -> Option<Host> {
    HOST.lock().ok().and_then(|host| *host)
}

pub(crate) fn after_hour(base: usize, build: &Build, single: bool) {
    let previous = BATCH.lock().ok().and_then(|mut slot| slot.take());
    if !single
        || base == 0
        || build.sha256 != super::IMAGE
        || hour::loading()
        || hour::running()
        || scene::busy()
    {
        return;
    }
    let requests: Vec<_> = flags::global(base, build)
        .into_iter()
        .filter_map(|f| request(&f.name, f.value))
        .collect();
    if requests.is_empty() && previous.is_none() {
        return;
    }
    let Some(host) = host().filter(|h| h.base == base && h.build.sha256 == build.sha256) else {
        return;
    };
    let Some(view) = host.view() else { return };
    let now = Instant::now();
    let mut old = previous
        .filter(|b| b.view == view)
        .map(|b| b.tracks)
        .unwrap_or_default();
    let mut tracks = BTreeMap::new();
    for (id, duration) in requests {
        let before = old.remove(&id);
        let Ok((entity, _)) = find(&host, view, id) else {
            continue;
        };
        let Some(to) = Point::saved(entity, view.width, view.height) else {
            continue;
        };
        tracks.insert(
            id,
            Track::target(
                before.as_ref(),
                entity,
                to,
                now,
                view.width as f32,
                duration,
            ),
        );
    }
    // A flag cleared halfway through a long blend must leave the visual
    // exactly at its script position on the next frame.
    for (id, mut t) in old {
        if t.from != t.to {
            t.retiring = true;
            tracks.insert(id, t);
        }
    }
    if !tracks.is_empty()
        && let Ok(mut slot) = BATCH.lock()
    {
        *slot = Some(Batch { view, tracks });
    }
}

pub(crate) fn frame(screen: usize) {
    // A nested paint during the tick must not consume the previous sample.
    if hour::running() || hour::loading() || scene::busy() {
        return;
    }
    // Take ownership before calling the game. Nested frames see an empty
    // slot and a newer hour supersedes this frame when we put it back.
    let Some(mut batch) = BATCH.try_lock().ok().and_then(|mut slot| {
        if slot.as_ref()?.tracks.values().any(|t| t.from != t.to) {
            slot.take()
        } else {
            None
        }
    }) else {
        return;
    };
    let view = batch.view;
    if view.screen != screen || hour::paint_campaign() != Some((view.campaign, true)) {
        return;
    }
    let Some(host) = host() else { return };
    let now = Instant::now();
    let paused = read::<u8>(screen + PAUSED) != Some(0);
    batch.tracks.retain(|&id, track| {
        if track.from == track.to {
            return true;
        }
        let Ok((entity, native)) = find(&host, view, id) else {
            return false;
        };
        if entity != track.identity
            || Point::saved(entity, view.width, view.height) != Some(track.to)
        {
            return false;
        }
        let p = if paused || track.retiring {
            track.to
        } else {
            track.at(now, view.width as f32)
        };
        if p.show(entity, &native).is_none() || track.retiring {
            return false;
        }
        if p == track.to {
            track.from = track.to;
        }
        true
    });
    if !batch.tracks.is_empty()
        && let Ok(mut slot) = BATCH.lock()
        && slot.is_none()
    {
        *slot = Some(batch);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glide_changes_only_the_displayed_transform() {
        use super::super::tests::{NATIVE, Stand};
        let mut stand = Stand::new();
        let entity = stand.resolve().unwrap();
        let saved = read::<[u8; 0x98]>(entity.object).unwrap();
        let to = Point::saved(entity, 100, 100).unwrap();
        let from = Point {
            x: 10.,
            z: 8.,
            lift: 6.,
            yaw: 1.,
        };
        for i in 0..=50 {
            let p = from.between(to, i as f32 / 50., 100.);
            p.show(entity, &NATIVE).unwrap();
            let mat = read::<super::super::Mat>(entity.instance).unwrap().0;
            assert_eq!(mat[3], [p.x, p.lift + 7., p.z, 1.]);
            assert_eq!(read::<[u8; 0x98]>(entity.object).unwrap(), saved);
        }
    }

    #[test]
    fn hourly_targets_wrap_retarget_and_reset_at_replacement() {
        assert_eq!(
            request("hse_object_glide_123", 500),
            Some((123, Duration::from_millis(500)))
        );
        for name in [
            "hse_object_glide_0",
            "hse_object_glide_01",
            "hse_object_glide_+1",
            "hse_object_glide_2147483648",
            "hse_object_yaw_123",
        ] {
            assert!(request(name, 500).is_none());
        }
        assert!(request("hse_object_glide_123", 0).is_none());
        let id = Entity {
            object: 1,
            instance: 2,
            model: 3,
            graphics: 4,
        };
        let t = Instant::now();
        let ms = Duration::from_millis;
        let a = Point {
            x: 99.,
            z: 10.,
            lift: 7.,
            yaw: 179f32.to_radians(),
        };
        let b = Point {
            x: 1.,
            z: 20.,
            lift: 11.,
            yaw: (-179f32).to_radians(),
        };
        let still = Track::target(None, id, a, t, 100., ms(500));
        let next = Track::target(Some(&still), id, b, t, 100., ms(500));
        let halfway = next.at(t + ms(250), 100.);
        assert_eq!([halfway.x, halfway.z, halfway.lift], [0., 15., 9.]);
        assert!((halfway.yaw.to_degrees() - 180.).abs() < 0.001);
        let turn = Track::target(Some(&next), id, a, t + ms(250), 100., ms(500));
        assert_eq!(turn.from, halfway);
        assert_eq!(turn.at(t + ms(750), 100.), a);
        let another = Entity { model: 5, ..id };
        assert_eq!(
            Track::target(Some(&turn), another, b, t, 100., ms(500)).from,
            b
        );
    }
}
