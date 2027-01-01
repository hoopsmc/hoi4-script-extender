//! Real-time camera paths. A cut has two positions at the same millisecond.
use std::collections::BTreeMap;

pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PATHS: usize = 1024;
pub const MAX_MS: u32 = 600_000;
type Point = [f32; 2];

#[derive(Debug, Default)]
pub struct Plan {
    pub tracks: BTreeMap<String, Track>,
}

#[derive(Debug, Clone)]
pub struct Track {
    knots: Vec<Knot>,
    pub pause: bool,
}

#[derive(Debug, Clone)]
struct Knot {
    ms: u32,
    point: Point,
    speed: [f64; 2],
}

fn point(x: &str, z: &str) -> Result<Point, &'static str> {
    let coord = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|v| (0.0..=65535.0).contains(v))
            .map(|v| v as f32)
            .ok_or("expected coordinates in 0..65535")
    };
    Ok([coord(x)?, coord(z)?])
}

fn duration(s: &str) -> Result<u32, &'static str> {
    s.parse()
        .ok()
        .filter(|v| (50..=MAX_MS).contains(v))
        .ok_or("expected 50..600000 ms")
}

impl Plan {
    pub fn parse<'a>(files: impl IntoIterator<Item = &'a str>) -> Result<Self, String> {
        let mut plan = Self::default();
        let mut first = None;
        for (i, file) in files.into_iter().enumerate() {
            plan.read(file, |why| {
                first.get_or_insert_with(|| format!("camera file {}: {why}", i + 1));
            });
        }
        if plan.tracks.is_empty()
            && let Some(why) = first
        {
            return Err(why);
        }
        Ok(plan)
    }

    pub(super) fn read(&mut self, file: &str, mut report: impl FnMut(String)) {
        if file.len() > MAX_BYTES {
            report("file exceeds 8 MiB".into());
            return;
        }
        let mut rows = file
            .trim_start_matches('\u{feff}')
            .lines()
            .enumerate()
            .filter_map(|(i, s)| {
                let row = s.split('#').next()?.trim();
                // Five tokens already exceed the longest valid command.
                (!row.is_empty()).then(|| {
                    (
                        i + 1,
                        row.split_ascii_whitespace().take(5).collect::<Vec<_>>(),
                    )
                })
            })
            .peekable();
        if !rows.next().is_some_and(|(_, row)| row == ["camera", "1"]) {
            report("expected camera 1".into());
            return;
        }
        if rows.peek().is_none() {
            report("missing camera path".into());
        }
        while let Some((line, header)) = rows.next() {
            // Stop before the next declaration even if this one lost its end.
            // Consume the remainder of a bad block without reporting every row.
            let mut body = std::iter::from_fn(|| {
                rows.next_if(|(_, row)| row.first() != Some(&"path"))
                    .map(|(_, row)| row)
            });
            let result = self.add_path(&header, &mut body);
            if let Err(why) = result {
                let name = header
                    .get(1)
                    .filter(|s| s.len() <= 48)
                    .copied()
                    .unwrap_or("?");
                report(format!("line {line}, skipped path {name}: {why}"));
            }
            body.for_each(drop);
        }
    }

    fn add_path<'a>(
        &mut self,
        header: &[&str],
        rows: &mut impl Iterator<Item = Vec<&'a str>>,
    ) -> Result<(), &'static str> {
        let (name, pause) = match *header {
            ["path", name] => (name, false),
            ["path", name, "pause"] => (name, true),
            _ => return Err("expected path <name> with optional pause"),
        };
        if name.len() > 48
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err("invalid path name");
        }
        if self.tracks.contains_key(name) {
            return Err("duplicate name, keeping first path");
        }
        if self.tracks.len() == MAX_PATHS {
            return Err("1024 paths already loaded across all mods");
        }
        let track = Track::read(rows, pause)?;
        if rows.next().is_some() {
            return Err("unexpected command after end");
        }
        self.tracks.insert(name.to_owned(), track);
        Ok(())
    }
}

impl Track {
    fn read<'a>(
        rows: &mut impl Iterator<Item = Vec<&'a str>>,
        pause: bool,
    ) -> Result<Self, &'static str> {
        let first = rows.next().ok_or("missing at")?;
        let ["at", x, z] = first[..] else {
            return Err("expected at <x> <z>");
        };
        let mut knots = vec![Knot {
            ms: 0,
            point: point(x, z)?,
            speed: [0.0; 2],
        }];
        let mut timed = false;
        for row in rows {
            let last = knots.last().unwrap();
            let (dt, target) = match row[..] {
                ["hold", ms] => (duration(ms)?, last.point),
                ["pan", ms, x, z] => (duration(ms)?, point(x, z)?),
                ["cut", x, z] if timed => (0, point(x, z)?),
                ["end"] if timed => return Ok(Self { knots, pause }),
                ["end"] | ["cut", _, _] => return Err("expected hold or pan before cut or end"),
                _ => return Err("expected hold, pan, cut or end"),
            };
            let ms = last.ms + dt;
            if ms > MAX_MS {
                return Err("path exceeds 600 seconds");
            }
            timed = dt > 0;
            if let [.., a, b] = knots.as_mut_slice() {
                let prev = b.ms - a.ms;
                if prev > 0 && timed {
                    b.speed = std::array::from_fn(|i| {
                        tangent(a.point[i], b.point[i], target[i], prev as f64, dt as f64)
                    });
                }
            }
            knots.push(Knot {
                ms,
                point: target,
                speed: [0.0; 2],
            });
        }
        Err("missing end")
    }

    pub fn fits(&self, width: u32, height: u32) -> bool {
        self.knots
            .iter()
            .all(|k| k.point[0] < width as f32 && k.point[1] < height as f32)
    }

    pub fn duration_ms(&self) -> u32 {
        self.knots.last().unwrap().ms
    }

    pub fn at(&self, time_ms: u32) -> Point {
        // Choose the new shot at a cut, skipping the zero-length interval.
        let next = self.knots.partition_point(|k| k.ms <= time_ms);
        let a = &self.knots[next - 1];
        let Some(b) = self.knots.get(next) else {
            return a.point;
        };
        let dt = (b.ms - a.ms) as f64;
        let t = (time_ms - a.ms) as f64 / dt;
        std::array::from_fn(|i| {
            let (x, y) = (a.point[i] as f64, b.point[i] as f64);
            let slope = (1.0 - t) * a.speed[i] - t * b.speed[i];
            let p = x + (y - x) * t * t * (3.0 - 2.0 * t) + dt * t * (1.0 - t) * slope;
            p.clamp(x.min(y), x.max(y)) as f32
        })
    }
}

// PCHIP weighted harmonic mean in map units/ms. Holds and reversals flatten that axis.
fn tangent(a: f32, b: f32, c: f32, left: f64, right: f64) -> f64 {
    let l = (b as f64 - a as f64) / left;
    let r = (c as f64 - b as f64) / right;
    if l * r <= 0.0 {
        return 0.0;
    }
    3.0 * (left + right) / ((left + 2.0 * right) / l + (2.0 * left + right) / r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connected_pans_hold_and_cut() {
        let file = "\u{feff}camera 1 # shots\npath demo_1\nat 0 20\npan 100 10 10\n\
                    pan 300 40 15\nhold 50\ncut 2 3\npan 100 6 3\nend";
        let plan = Plan::parse([file]).unwrap();
        let t = &plan.tracks["demo_1"];
        assert!(t.fits(41, 21) && !t.fits(40, 21) && !t.fits(41, 20));
        assert_eq!(t.duration_ms(), 550);
        assert_eq!(t.at(100), [10.0, 10.0]);
        for ms in 99..=101 {
            assert!((t.at(ms)[0] - ms as f32 / 10.0).abs() < 0.002);
        }
        for ms in 100..400 {
            assert!((10.0..=15.0).contains(&t.at(ms)[1]));
        }
        assert_eq!(t.at(449), [40.0, 15.0]);
        assert_eq!(t.at(450), [2.0, 3.0]);
        assert_eq!(t.at(475), [2.625, 3.0]);
        assert_eq!(t.at(u32::MAX), [6.0, 3.0]);
    }

    #[test]
    fn example_hits_the_five_pan_midpoints_and_cuts_to_florence() {
        let paths =
            Plan::parse([include_str!("../examples/camera/hse_coast/hse/camera.txt")]).unwrap();
        let south = &paths.tracks["demo_coast"];
        let north = &paths.tracks["demo_north"];
        assert!(south.pause && north.pause);
        assert_eq!((south.duration_ms(), north.duration_ms()), (15500, 10200));
        assert_eq!(south.at(15500), north.at(1799));
        assert_eq!(north.at(1800), [2982.0, 1391.0]);
        for (track, ms, expected) in [
            (south, 4000, [3027.5, 1284.2664]),
            (south, 7500, [3038.0, 1309.7648]),
            (south, 11500, [3016.0, 1354.0466]),
            (north, 4200, [2982.0, 1398.3969]),
            (north, 6400, [2988.5, 1421.5237]),
        ] {
            let point = track.at(ms);
            assert!((0..2).all(|i| (point[i] - expected[i]).abs() < 0.001));
        }
    }

    #[test]
    fn holds_and_pans_share_ten_minutes_across_cuts() {
        let file = "camera 1\npath demo pause\nat 0 0\nhold 300000\ncut 2 3\npan 300000 4 5\nend";
        let plan = Plan::parse([file]).unwrap();
        assert_eq!(plan.tracks["demo"].duration_ms(), MAX_MS);
        assert!(Plan::parse([file.replace("hold 300000", "hold 300001").as_str()]).is_err());
    }

    #[test]
    fn dense_path_uses_time_instead_of_a_command_count() {
        let file = format!("camera 1\npath a\nat 1 1\n{}end", "hold 50\n".repeat(12_000));
        let plan = Plan::parse([file.as_str()]).unwrap();
        assert_eq!(plan.tracks["a"].duration_ms(), MAX_MS);
        assert_eq!(plan.tracks["a"].at(599_999), [1., 1.]);
        assert!(Plan::parse([file.replace("end", "hold 50\nend").as_str()]).is_err());
    }

    #[test]
    fn reject_ambiguous_or_unbounded_paths() {
        assert!(Plan::parse([]).unwrap().tracks.is_empty());
        let file = "camera 1\npath demo\nat 0 0\nhold 50\nend";
        assert_eq!(Plan::parse([file, file]).unwrap().tracks.len(), 1);
        for body in [
            "cut 0 0\nhold 50",
            "hold 50\ncut 0 0",
            "hold 50\ncut 0 0\ncut 1 1\nhold 50",
            "pan 100 NaN 0",
            "hold 49",
            "hold 300000\nhold 300001",
        ] {
            assert!(Plan::parse([file.replace("hold 50", body).as_str()]).is_err());
        }
    }

    #[test]
    fn a_bad_path_cannot_consume_the_next_one_or_replace_an_earlier_mod() {
        let mut plan = Plan::default();
        let mut errors = Vec::new();
        for file in [
            "camera 1\npath a pause\nat 1 1\nhold 50\nend",
            "camera 2\npath a\nat 1 1\nhold 100\nend",
            "camera 1\npath a\nat 2 2\nhold 100\nend\npath bad\nat 1 1\npan 49 1 1\ncut 2 2\nend\n\
             path missing\nat 0 0\nhold 100\npath b\nat 3 3\nhold 200\nend",
        ] {
            plan.read(file, |s| errors.push(s));
        }
        assert_eq!(errors.len(), 4);
        for (error, why) in errors
            .iter()
            .zip(["camera 1", "duplicate", "path bad", "path missing"])
        {
            assert!(error.contains(why), "{error}");
        }
        assert_eq!(plan.tracks.len(), 2);
        assert!(plan.tracks["a"].pause);
        assert_eq!(plan.tracks["b"].duration_ms(), 200);
    }

    #[test]
    fn one_thousand_and_twenty_four_valid_paths_across_mods_survive_overflow() {
        let file = |range: std::ops::Range<usize>| {
            let mut text = String::from("camera 1\n");
            for n in range {
                text.push_str(&format!("path tour_{n}\nat 1 2\npan 1000 3 4\nhold 100\npan 2000 5 6\nhold 100\npan 500 1 2\nend\n"));
            }
            text
        };
        let mut plan = Plan::default();
        let mut errors = Vec::new();
        for data in [file(0..200), file(200..1025)] {
            plan.read(&data, |s| errors.push(s));
        }
        assert_eq!(plan.tracks.len(), 1024);
        assert!(plan.tracks.contains_key("tour_1023"));
        assert_eq!(errors.len(), 1);
        assert!(errors[0].contains("tour_1024"));
    }
}
