//! One curve for the moving point, the camera and state entry. A thin
//! state between two presented frames must still receive its event.
use super::{Knot, Pose, Scene, integer};
use std::sync::Arc;

#[derive(Debug)]
pub(super) struct Grid {
    width: u32,
    rows: Vec<Vec<(u32, u16)>>,
}

impl Grid {
    pub(super) fn read<'a>(
        w: &str,
        h: &str,
        width: u32,
        height: u32,
        lines: &mut impl Iterator<Item = (usize, Vec<&'a str>)>,
    ) -> Result<Self, String> {
        let w = integer(w)
            .filter(|n| (1..=width).contains(n))
            .ok_or("invalid grid width")?;
        let h = integer(h)
            .filter(|n| (1..=height).contains(n))
            .ok_or("invalid grid height")?;
        let mut rows = Vec::new();
        let mut total = 0;
        for _ in 0..h {
            let (line, words) = lines.next().ok_or("incomplete state grid")?;
            if words.first() != Some(&"row") {
                return Err(format!("line {line}: expected grid row"));
            }
            let mut end = 0;
            let mut spans = Vec::new();
            for word in &words[1..] {
                let (x, id) = word.split_once(':').ok_or("invalid grid span")?;
                end = integer(x)
                    .filter(|x| *x > end && *x <= w)
                    .ok_or("overlapping grid span")?;
                let state = integer(id)
                    .filter(|v| *v < 20000)
                    .ok_or("invalid grid state")?;
                spans.push((end, state as u16));
            }
            total += spans.len();
            if end != w || total > 1_000_000 {
                return Err(format!("line {line}: incomplete or oversized grid"));
            }
            rows.push(spans);
        }
        Ok(Grid { width: w, rows })
    }

    pub(super) fn matches(&self, width: u32, height: u32) -> bool {
        self.width == width && self.rows.len() == height as usize
    }

    fn state(&self, x: i32, z: i32) -> Option<i32> {
        let row = self.rows.get(z as usize)?;
        let x = x.rem_euclid(self.width as i32) as u32;
        Some(i32::from(
            row.get(row.partition_point(|&(end, _)| end <= x))?.1,
        ))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Follow {
    altitude: f32,
    distance: f32,
    pub(super) grid: Arc<Grid>,
}

impl Follow {
    pub(super) fn new(h: &str, d: &str, grid: Option<&Arc<Grid>>) -> Result<Self, String> {
        let h = integer(h)
            .filter(|v| (10..=2048).contains(v))
            .ok_or("invalid follow height")?;
        let d = integer(d)
            .filter(|v| *v <= h)
            .ok_or("invalid follow distance")?;
        Ok(Self {
            altitude: h as f32,
            distance: d as f32,
            grid: Arc::clone(grid.ok_or("follow needs a state grid")?),
        })
    }
}

fn shortest(d: f64, width: u32) -> f64 {
    let map = f64::from(width);
    d - map * (d / map).round()
}

// Monotonic cubic (PCHIP). Adjacent legs share velocity. Only a reversal
// or a hold on this axis needs a stop at an interior waypoint.
struct Axis {
    origin: f64,
    delta: f64,
    left: f64,
    right: f64,
}

impl Axis {
    fn new(knots: &[Knot], i: usize, value: impl Fn(usize) -> f64, wrap: Option<u32>) -> Self {
        let dt = |j: usize| f64::from(knots[j + 1].ms - knots[j].ms);
        let delta = |j: usize| {
            let d = value(j + 1) - value(j);
            wrap.map_or(d, |w| shortest(d, w))
        };
        let speed = |j: usize| {
            if j == 0 || j + 1 == knots.len() {
                return 0.;
            }
            let (l, r) = (dt(j - 1), dt(j));
            let (a, b) = (delta(j - 1) / l, delta(j) / r);
            if a * b <= 0. {
                return 0.;
            }
            3. * (l + r) / ((l + 2. * r) / a + (2. * l + r) / b)
        };
        Self {
            origin: value(i),
            delta: delta(i),
            left: dt(i) * speed(i),
            right: dt(i) * speed(i + 1),
        }
    }

    fn at(&self, t: f64) -> f64 {
        let p = self.delta * t * t * (3. - 2. * t)
            + t * (1. - t) * ((1. - t) * self.left - t * self.right);
        self.origin + p.clamp(self.delta.min(0.), self.delta.max(0.))
    }

    // Knots use integer pixel centres. Solve every half-integer boundary
    // once, before the flight. There is no dependence on refresh rate.
    fn boundaries(&self, axis: usize, out: &mut Vec<(f64, usize, i32)>) {
        let step = self.delta.signum();
        for n in 0..self.delta.abs() as u32 {
            let target = f64::from(n) + 0.5;
            let (mut lo, mut hi) = (0., 1.);
            for _ in 0..36 {
                let t = (lo + hi) * 0.5;
                if (self.at(t) - self.origin) * step < target {
                    lo = t;
                } else {
                    hi = t;
                }
            }
            out.push((hi, axis, step as i32));
        }
    }
}

pub(super) fn sample(knots: &[Knot], ms: u32, start: Pose, width: u32) -> Pose {
    let pose = |i: usize| {
        knots[i].target.map_or(start, |p| Pose {
            zoom: p.zoom * start.zoom,
            ..p
        })
    };
    let i = knots.partition_point(|k| k.ms <= ms) - 1;
    if ms == knots[i].ms {
        return pose(i);
    }
    let t = f64::from(ms - knots[i].ms) / f64::from(knots[i + 1].ms - knots[i].ms);
    let x = Axis::new(knots, i, |j| f64::from(pose(j).x), Some(width)).at(t);
    Pose {
        x: (x.rem_euclid(f64::from(width)) as f32) % width as f32,
        z: Axis::new(knots, i, |j| f64::from(pose(j).z), None).at(t) as f32,
        zoom: Axis::new(knots, i, |j| f64::from(pose(j).zoom), None).at(t) as f32,
    }
}

impl Scene {
    pub(crate) fn steps(&self) -> impl Iterator<Item = (u32, i32)> + '_ {
        self.knots.iter().filter_map(|k| {
            let p = k.target?;
            let state = k
                .state
                .or_else(|| self.follow.as_ref()?.grid.state(p.x as i32, p.z as i32))?;
            (state > 0).then_some((k.ms, state))
        })
    }

    pub(crate) fn following(&self) -> bool {
        self.follow.is_some()
    }

    pub(crate) fn subject(&self, ms: u32) -> Option<Pose> {
        let follow = self.follow.as_ref()?;
        let path = &self.knots[1..self.knots.len() - 1];
        let first = path.first()?;
        if !(first.ms..=path.last()?.ms).contains(&ms) {
            return None;
        }
        Some(sample(path, ms, first.target?, follow.grid.width))
    }

    /// Face the tangent, including on the first and last frame, where the
    /// eased velocity is zero. A dwell leaves the previous heading alone.
    pub(crate) fn motion(&self, ms: u32) -> Option<(Pose, Option<f32>)> {
        let width = self.follow.as_ref()?.grid.width;
        let start = self.knots.get(1)?.ms;
        let end = self.knots.get(self.knots.len().checked_sub(2)?)?.ms;
        if start >= end {
            return None;
        }
        let t = ms.clamp(start, end);
        let p = self.subject(t)?;
        let before = self.subject(t.saturating_sub(35).max(start))?;
        let after = self.subject((t + 35).min(end))?;
        let dx = shortest(f64::from(after.x - before.x), width) as f32;
        let dz = after.z - before.z;
        let angle = (dx.hypot(dz) > 1e-5).then(|| dz.atan2(dx));
        Some((p, angle))
    }

    pub(crate) fn end_of_travel(&self) -> u32 {
        self.knots[self.knots.len() - 2].ms
    }

    /// Height and distance describe the eye relative to the moving subject.
    /// Keep the player's tilt. Approach and return never move the subject.
    pub(crate) fn camera(&self, ms: u32, start: Pose, width: u32, height: f32, tilt: f32) -> Pose {
        let Some(f) = &self.follow else {
            return self.sample(ms, start, width);
        };
        if ms == 0 || ms >= self.duration_ms {
            return start;
        }
        let from = self.knots[1].ms;
        let to = self.knots[self.knots.len() - 2].ms;
        let Some(point) = self.subject(ms.clamp(from, to)) else {
            return start;
        };
        let t = if ms < from {
            ms as f32 / from as f32
        } else if ms > to {
            (self.duration_ms - ms) as f32 / (self.duration_ms - to) as f32
        } else {
            1.
        };
        let weight = t * t * (3. - 2. * t);
        let dx = shortest(f64::from(point.x - start.x), width) as f32;
        let z = (point.z + tilt - f.distance).clamp(0., f.grid.rows.len() as f32);
        Pose {
            x: (start.x + dx * weight).rem_euclid(width as f32),
            z: start.z + (z - start.z) * weight,
            zoom: height / (height + (f.altitude - height) * weight),
        }
    }

    pub(crate) fn visits(&self) -> Option<Vec<(u32, i32)>> {
        let Some(f) = &self.follow else {
            return Some(Vec::new());
        };
        let path = &self.knots[1..self.knots.len() - 1];
        let poses = path.iter().map(|k| k.target).collect::<Option<Vec<_>>>()?;
        let first = poses.first()?;
        let mut cell = [first.x as i32, first.z as i32];
        let mut visits = Vec::new();
        let mut previous = 0;
        let mut visit = |at, cell: [i32; 2]| {
            let state = f.grid.state(cell[0], cell[1])?;
            if state != 0 && state != previous {
                if visits.len() >= 512 {
                    return None;
                }
                visits.push((at, state));
            }
            previous = state;
            Some(())
        };
        visit(path[0].ms, cell)?;
        let mut crossings = Vec::new();
        let mut budget = 100_000;
        for (i, pair) in path.windows(2).enumerate() {
            let x = Axis::new(path, i, |j| f64::from(poses[j].x), Some(f.grid.width));
            let z = Axis::new(path, i, |j| f64::from(poses[j].z), None);
            budget -= (x.delta.abs() + z.delta.abs()) as i32;
            if budget < 0 {
                return None;
            }
            crossings.clear();
            x.boundaries(0, &mut crossings);
            z.boundaries(1, &mut crossings);
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut steps = crossings.iter().copied().peekable();
            while let Some((t, axis, step)) = steps.next() {
                cell[axis] += step;
                // A corner belongs to the diagonal cell, never either side.
                if let Some((_, j, d)) = steps.next_if(|next| (next.0 - t).abs() < 1e-9) {
                    cell[j] += d;
                }
                let dt = f64::from(pair[1].ms - pair[0].ms);
                visit(pair[0].ms + (dt * t - 1e-6).ceil() as u32, cell)?;
            }
        }
        Some(visits)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::camera::scene_path::parse;

    #[test]
    fn model_and_camera_use_one_point_even_when_the_path_wraps() {
        let text = "scenes 1\ngrid 12 1\nrow 12:0\nscene ship\nfollow 120 0\ncarry 7\nat 11 0 1 800\nat 1 0 1 1000\nreturn 400\nend";
        let s = &parse(text, 12, 1).unwrap()[0];
        assert_eq!(s.motion(0).unwrap().0.x, 11.);
        assert_eq!(s.motion(1300).unwrap().0.x, 0.);
        assert_eq!(s.motion(2200).unwrap().0.x, 1.);
        assert_eq!(s.end_of_travel(), 1800);
        for ms in (800..=1800).step_by(7) {
            let (p, a) = s.motion(ms).unwrap();
            assert_eq!(Some(p), s.subject(ms));
            assert_eq!(a, Some(0.));
        }
    }

    #[test]
    fn crosses_a_thin_state_in_both_directions_and_never_on_the_return() {
        let text = "scenes 1\ngrid 12 1\nrow 2:1 3:2 4:0 6:3 12:0\nscene flight\nfollow 160 24\nat 0 0 1 200\nat 5 0 1 100\nat 0 0 1 100\nreturn 500\nend";
        let scene = &parse(text, 12, 1).unwrap()[0];
        let visits = scene.visits().unwrap();
        assert_eq!(
            visits.iter().map(|v| v.1).collect::<Vec<_>>(),
            [1, 2, 3, 2, 1]
        );
        assert_eq!(visits[0].0, 200);
        assert!(visits.last().unwrap().0 <= 400);
        assert!(scene.subject(199).is_none() && scene.subject(401).is_none());
        assert!(!scene.fits(13, 1));
        assert!(parse(&text.replace("12:0", "11:0"), 12, 1).is_err());
        let start = Pose {
            x: 7.,
            z: 0.,
            zoom: 1.,
        };
        assert_eq!(scene.camera(0, start, 12, 320., 24.), start);
        assert_eq!(scene.camera(900, start, 12, 320., 24.), start);
        assert_eq!(
            scene.camera(300, start, 12, 320., 24.),
            Pose {
                x: 5.,
                z: 0.,
                zoom: 2.
            }
        );
    }

    #[test]
    fn wrap_and_diagonal_crossings_keep_only_cells_actually_entered() {
        let s = "scenes 1\ngrid 5 2\nrow 1:8 4:0 5:1\nrow 1:2 4:0 5:9\nscene path\nfollow 120 0\nat 4 0 1 100\nat 0 1 1 1000\nreturn 100\nend";
        let scene = &parse(s, 5, 2).unwrap()[0];
        assert_eq!(scene.visits().unwrap(), [(100, 1), (600, 2)]);
        assert!(scene.subject(600).unwrap().x > 4.);
    }
}
