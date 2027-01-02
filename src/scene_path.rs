//! Compiled map scenes, sampled in real milliseconds from the player's saved view.

use super::path::MAX_MS;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

#[path = "scene_follow.rs"]
mod follow;
use follow::{Follow, Grid};

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pose {
    pub x: f32,
    pub z: f32,
    pub zoom: f32,
}

#[derive(Clone, Debug)]
struct Knot {
    ms: u32,
    flag: Option<String>,
    state: Option<i32>,
    // Both endpoints refer to the view at playback start.
    target: Option<Pose>,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Actor {
    pub id: i32,
    pub dx: i32,
    pub dz: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Signal {
    Enter(i32),
    Step(i32),
    Cue(Arc<str>),
}

fn cue_callback(scene: &str, key: &str) -> String {
    format!("hse_on_scene_cue_{scene}_{key}")
}

impl Signal {
    pub(super) fn callback(&self, scene: &str) -> (String, Option<i32>) {
        match self {
            Self::Enter(id) => (format!("hse_on_scene_enter_{scene}"), Some(*id)),
            Self::Step(id) => (format!("hse_on_scene_step_{scene}"), Some(*id)),
            Self::Cue(key) => (cue_callback(scene, key), None),
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Scene {
    pub name: String,
    pub duration_ms: u32,
    knots: Vec<Knot>,
    points: Arc<BTreeMap<usize, [u32; 2]>>,
    follow: Option<Follow>,
    pub(crate) path_flag: Option<String>,
    pub(crate) carry: Option<i32>,
    captions: BTreeMap<u32, Arc<str>>,
    /// The game's own interface stays on screen, without bars.
    pub(crate) gui: bool,
    cues: Vec<(u32, Arc<str>)>,
    pub(super) actors: Vec<Actor>,
}

fn caption(s: &str) -> Option<Arc<str>> {
    if s.is_empty()
        || s.len() > 1152
        || s.len() % 2 != 0
        || !s.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let bytes = s
        .as_bytes()
        .chunks_exact(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect::<Option<Vec<_>>>()?;
    let text = std::str::from_utf8(&bytes).ok()?;
    (!text.trim().is_empty() && text.chars().count() <= 144 && !text.chars().any(char::is_control))
        .then(|| Arc::from(text))
}

fn integer(s: &str) -> Option<u32> {
    if s.bytes().all(|b| b.is_ascii_digit()) {
        s.parse().ok()
    } else {
        None
    }
}

pub(crate) fn parse(text: &str, width: u32, height: u32) -> Result<Vec<Scene>, String> {
    let mut rows = text
        .strip_prefix('\u{feff}')
        .unwrap_or(text)
        .lines()
        .enumerate()
        .filter_map(|(i, line)| {
            let limit = if line.trim_start().starts_with("row ") {
                65538
            } else {
                7
            };
            let fields: Vec<_> = line.split_ascii_whitespace().take(limit).collect();
            (!fields.is_empty()).then_some((i + 1, fields))
        });
    if !matches!(rows.next(), Some((_, fields)) if fields == ["scenes", "1"]) {
        return Err("expected scenes 1".into());
    }
    let mut scenes = Vec::new();
    let mut names = BTreeSet::new();
    let mut points = Arc::new(BTreeMap::new());
    let mut grid = None;
    while let Some((line, fields)) = rows.next() {
        if let ["grid", w, h] = fields[..] {
            if grid.is_some() || !scenes.is_empty() {
                return Err(format!("line {line}: late or duplicate grid"));
            }
            grid = Some(Arc::new(Grid::read(w, h, width, height, &mut rows)?));
            continue;
        }
        if let ["point", id, x, z] = fields[..] {
            let Some((id, (x, z))) = integer(id).filter(|n| (1..20000).contains(n)).zip(
                integer(x)
                    .filter(|n| *n < width)
                    .zip(integer(z).filter(|n| *n < height)),
            ) else {
                return Err(format!("line {line}: invalid state position"));
            };
            if !scenes.is_empty()
                || Arc::make_mut(&mut points)
                    .insert(id as usize, [x, z])
                    .is_some()
            {
                return Err(format!("line {line}: late or duplicate state position"));
            }
            continue;
        }
        let ["scene", name] = fields[..] else {
            return Err(format!("line {line}: expected scene <name>"));
        };
        if name.len() > 32
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !names.insert(name)
        {
            return Err(format!("line {line}: invalid or duplicate scene name"));
        }
        let mut knots = vec![Knot {
            ms: 0,
            flag: None,
            state: None,
            target: None,
        }];
        let mut elapsed = 0;
        let mut follow = None;
        let mut path_flag = None;
        let mut carry = None;
        let mut captions = BTreeMap::new();
        let mut gui = false;
        let mut cues = Vec::new();
        let mut seen_cues = BTreeSet::new();
        let mut actors = Vec::new();
        let mut actor_ids = BTreeSet::new();
        loop {
            let (line, mut fields) = rows
                .next()
                .ok_or_else(|| format!("{name}: missing return"))?;
            let mut flag = None;
            let mut state = None;
            if fields.len() == 6 && fields[0] == "at" {
                state = Some(
                    integer(fields.pop().ok_or("missing stop state")?)
                        .filter(|n| (1..20000).contains(n))
                        .ok_or("invalid stop state")? as i32,
                );
            }
            if path_flag.is_some() && fields.first() != Some(&"return") {
                return Err(format!("line {line}: path replaces all waypoints"));
            }
            let (target, duration) = match fields[..] {
                ["line", at, words] if knots.len() == 1 => {
                    let at = integer(at).ok_or("invalid caption time")?;
                    let words = caption(words).ok_or("invalid plain caption")?;
                    if captions.insert(at, words).is_some() {
                        return Err(format!("line {line}: duplicate caption time"));
                    }
                    continue;
                }
                ["gui"] if knots.len() == 1 && !gui => {
                    gui = true;
                    continue;
                }
                ["cue", at, key] if knots.len() == 1 => {
                    let at = integer(at).ok_or("invalid cue time")?;
                    if key.len() > 32
                        || !key.starts_with(|c: char| c.is_ascii_lowercase())
                        || !key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                        || !seen_cues.insert((at, key))
                    {
                        return Err(format!("line {line}: invalid or duplicate cue"));
                    }
                    cues.push((at, Arc::from(key)));
                    continue;
                }
                ["actor", id, dx, dz] if knots.len() == 1 && carry.is_some() => {
                    let id = integer(id)
                        .filter(|n| (1..=i32::MAX as u32).contains(n))
                        .ok_or("invalid actor id")? as i32;
                    // The engine indexes entities by the low 32 bits of their
                    // fixed-point key. Even distinct script numbers can alias.
                    let key = (id as u32).wrapping_mul(100_000);
                    if key == 0 || !actor_ids.insert(key) {
                        return Err(format!("line {line}: duplicate scene entity"));
                    }
                    let offset = |s: &str| s.parse::<i32>().ok()
                        .filter(|n| (-65535..=65535).contains(n)).ok_or("invalid actor offset");
                    actors.push(Actor { id, dx: offset(dx)?, dz: offset(dz)? });
                    continue;
                }
                ["carry", id] if knots.len() == 1 && follow.is_some() && carry.is_none() => {
                    let id = integer(id)
                        .filter(|n| (1..=i32::MAX as u32).contains(n))
                        .ok_or("invalid entity id")?;
                    let key = id.wrapping_mul(100_000);
                    if key == 0 || !actor_ids.insert(key) {
                        return Err(format!("line {line}: invalid scene entity"));
                    }
                    carry = Some(id as i32);
                    continue;
                }
                ["path", zoom, duration] if knots.len() == 1 && !points.is_empty() => {
                    let zoom = zoom
                        .parse::<f64>()
                        .ok()
                        .filter(|v| (0.5..=3.0).contains(v))
                        .ok_or("invalid path zoom")?;
                    path_flag = Some(format!("hse_path_{name}"));
                    (
                        Some(Pose {
                            x: 0.,
                            z: 0.,
                            zoom: zoom as f32,
                        }),
                        duration,
                    )
                }
                ["follow", altitude, distance] if knots.len() == 1 && follow.is_none() => {
                    follow = Some(Follow::new(altitude, distance, grid.as_ref())?);
                    continue;
                }
                ["flag", key, zoom, duration] => {
                    if points.is_empty()
                        || key.len() > 63
                        || !key.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                        || !key
                            .bytes()
                            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    {
                        return Err(format!("line {line}: invalid state flag or missing map"));
                    }
                    let zoom = zoom
                        .parse::<f64>()
                        .ok()
                        .filter(|v| (0.5..=3.0).contains(v))
                        .ok_or_else(|| format!("line {line}: expected zoom in 0.5..3.0"))?;
                    flag = Some(key.to_owned());
                    (
                        Some(Pose {
                            x: 0.,
                            z: 0.,
                            zoom: zoom as f32,
                        }),
                        duration,
                    )
                }
                ["at", x, z, zoom, duration] => {
                    let coord = |s, bound| {
                        integer(s)
                            .filter(|v| *v < bound)
                            .ok_or_else(|| format!("line {line}: invalid map coordinate"))
                    };
                    let zoom = zoom
                        .parse::<f64>()
                        .ok()
                        .filter(|v| (0.5..=3.0).contains(v))
                        .ok_or_else(|| format!("line {line}: expected zoom in 0.5..3.0"))?;
                    (
                        Some(Pose {
                            x: coord(x, width)? as f32,
                            z: coord(z, height)? as f32,
                            zoom: zoom as f32,
                        }),
                        duration,
                    )
                }
                ["return", duration] if knots.len() > 1 => (None, duration),
                _ => {
                    return Err(format!(
                        "line {line}: expected at <x> <z> <zoom> <ms> or return <ms> after a waypoint"
                    ));
                }
            };
            elapsed += integer(duration)
                .filter(|ms| (100..=MAX_MS).contains(ms))
                .ok_or_else(|| format!("line {line}: expected 100..600000 ms"))?;
            if elapsed > MAX_MS {
                return Err(format!(
                    "line {line}: scene exceeds 600 seconds including return"
                ));
            }
            knots.push(Knot {
                ms: elapsed,
                flag,
                state,
                target,
            });
            if target.is_none() {
                break;
            }
        }
        if !matches!(rows.next(), Some((_, fields)) if fields == ["end"]) {
            return Err(format!("{name}: expected end immediately after return"));
        }
        if cues.iter().any(|(at, _)| *at >= elapsed) {
            return Err(format!("{name}: cue after the end"));
        }
        if captions.keys().any(|&at| at >= elapsed) {
            return Err(format!("{name}: caption after the end"));
        }
        if follow.is_some()
            && ((knots.len() < 4 && path_flag.is_none())
                || knots.iter().filter_map(|k| k.target).any(|p| p.zoom != 1.0))
        {
            return Err(format!(
                "{name}: follow needs two or more places without zoom"
            ));
        }
        scenes.push(Scene {
            name: name.into(),
            duration_ms: elapsed,
            points: Arc::clone(&points),
            knots,
            follow,
            path_flag,
            carry,
            captions,
            gui,
            cues,
            actors,
        });
    }
    if scenes.is_empty() {
        return Err("missing scene".into());
    }
    Ok(scenes)
}

// A scene name and a cue key can both contain underscores. Check the actual
// on-action names once, across all mods, before exposing the scene feature.
pub(super) fn check_cue_names<'a>(scenes: impl Iterator<Item = &'a Scene>) -> Result<(), String> {
    let mut owners = BTreeMap::new();
    for scene in scenes {
        for (_, key) in &scene.cues {
            let name = cue_callback(&scene.name, key);
            let pair = (scene.name.as_str(), key.as_ref());
            let (other, other_key) = *owners.entry(name).or_insert(pair);
            if pair != (other, other_key) {
                return Err(format!(
                    "ambiguous {}: scene {other} cue {other_key} and scene {} cue {key}",
                    cue_callback(&scene.name, key), scene.name
                ));
            }
        }
    }
    Ok(())
}

impl Scene {
    // Stable ordering preserves recipe order for cues sharing an instant. Each
    // request gets its own queue. Skipping drops the unfired tail with the movie.
    pub(super) fn schedule(&self, entries: Vec<(u32, i32)>) -> VecDeque<(u32, Signal)> {
        let mut signals: Vec<_> = entries.into_iter()
            .map(|(ms, id)| (ms, Signal::Enter(id)))
            .chain(self.steps().map(|(ms, id)| (ms, Signal::Step(id))))
            .chain(self.cues.iter().map(|(ms, key)| (*ms, Signal::Cue(key.clone()))))
            .collect();
        signals.sort_by_key(|s| s.0);
        signals.into()
    }

    /// The flight back is not part of the story: words of the last stop end with it.
    /// A caption timed inside that flight is meant for it and stays.
    pub(crate) fn caption(&self, ms: u32) -> Option<Arc<str>> {
        let back = self.knots.iter().rev().nth(1).map_or(0, |k| k.ms);
        self.captions
            .range(..=ms)
            .next_back()
            .filter(|(at, _)| ms < back || **at >= back)
            .map(|(_, text)| text.clone())
    }

    /// State numbers come from this play, never from a previous campaign.
    /// Split the time at exact millisecond offsets without cumulative rounding.
    pub(crate) fn numbered(&self, order: &[(i16, usize)]) -> Option<Self> {
        self.path_flag.as_ref()?;
        let count = order.len();
        let leg = self.knots.get(1)?;
        if count < if self.follow.is_some() { 2 } else { 1 }
            || count > (leg.ms / 100) as usize
        {
            return None;
        }
        let mut path = self.clone();
        path.path_flag = None;
        path.knots.truncate(1);
        for (index, &(n, id)) in order.iter().enumerate() {
            if n as usize != index + 1 {
                return None;
            }
            let &[x, z] = self.points.get(&id)?;
            path.knots.push(Knot {
                ms: (u64::from(leg.ms) * (index as u64 + 1) / count as u64) as u32,
                target: Some(Pose {
                    x: x as f32,
                    z: z as f32,
                    zoom: leg.target?.zoom,
                }),
                flag: None,
                state: Some(id as i32),
            });
        }
        path.knots.push(self.knots.last()?.clone());
        Some(path)
    }

    pub(crate) fn flags(&self) -> impl Iterator<Item = &str> {
        self.knots.iter().filter_map(|k| k.flag.as_deref())
    }

    /// Resolve once before the flight. Dropped legs consume no real time.
    pub(crate) fn resolve(&self, mut state: impl FnMut(&str) -> Option<usize>) -> Option<Self> {
        if self.path_flag.is_some() {
            return None;
        }
        let mut path = self.clone();
        let mut previous = 0;
        let mut elapsed = 0;
        path.knots.retain_mut(|k| {
            let duration = k.ms - previous;
            previous = k.ms;
            if let Some(flag) = k.flag.take() {
                let Some((id, [x, z])) =
                    state(&flag).and_then(|id| Some((id, *self.points.get(&id)?)))
                else {
                    return false;
                };
                let Some(p) = k.target.as_mut() else {
                    return false;
                };
                k.state = Some(id as i32);
                p.x = x as f32;
                p.z = z as f32;
            }
            elapsed += duration;
            k.ms = elapsed;
            true
        });
        // An absent optional stop can shorten a legacy route. Never dispatch
        // a caption, voice or action at or beyond the resolved end.
        path.captions.retain(|at, _| *at < elapsed);
        path.cues.retain(|(at, _)| *at < elapsed);
        path.duration_ms = elapsed;
        (path.knots.len() >= if path.follow.is_some() { 4 } else { 3 }).then_some(path)
    }

    pub(crate) fn fits(&self, width: u32, height: u32) -> bool {
        let (low, high) = self.actors.iter().fold((0, 0), |(lo, hi), actor| {
            (lo.min(actor.dz), hi.max(actor.dz))
        });
        self.follow
            .as_ref()
            .is_none_or(|f| f.grid.matches(width, height))
            && self
                .knots
                .iter()
                .filter_map(|k| k.target)
                .all(|p| p.x < width as f32 && p.z + low as f32 >= 0.
                    && p.z + (high as f32) < height as f32)
    }

    pub(crate) fn sample(&self, ms: u32, start: Pose, width: u32) -> Pose {
        if ms == 0 || ms >= self.duration_ms || width == 0 {
            return start;
        }
        follow::sample(&self.knots, ms, start, width)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinct_mods_must_not_share_a_cue_callback() {
        let route = |head| parse(&format!("scenes 1\n{head}\nat 1 1 1 1000\nreturn 1000\nend"), 4, 4).unwrap();
        let first = route("scene a_b\ncue 0 c\ncue 500 c");
        let second = route("scene a\ncue 0 b_c");
        assert!(check_cue_names(first.iter()).is_ok());
        let error = check_cue_names(first.iter().chain(&second)).unwrap_err();
        assert_eq!(error, "ambiguous hse_on_scene_cue_a_b_c: scene a_b cue c and scene a cue b_c");
    }

    #[test]
    fn a_scene_keeps_the_game_interface_only_when_it_asks_once() {
        let route = |rows: &str| {
            parse(&format!("scenes 1\nscene s\n{rows}at 1 1 1 1000\nreturn 1000\nend"), 4, 4)
        };
        assert!(!route("").unwrap()[0].gui);
        assert!(route("gui\n").unwrap()[0].gui);
        assert!(route("gui\ngui\n").is_err());
    }

    #[test]
    fn spoken_captions_and_cues_share_the_paused_clock_and_skip_drops_the_tail() {
        let text = "scenes 1\nscene show\nline 0 4869\ncue 0 hello\ncue 25000 voice\ncue 25000 rain\nline 25000 427965\ncue 599999 late\nat 1 1 1 25000 7\nreturn 575000\nend";
        let routes = parse(text, 4, 4).unwrap();
        let s = &routes[0];
        let mut pending = s.schedule(vec![(25000, 5)]);
        let mut due = |ms| {
            let mut fired = Vec::new();
            while let Some((_, signal)) = pending.pop_front_if(|e| e.0 <= ms) {
                fired.push(signal.callback(&s.name));
            }
            fired
        };
        assert_eq!(due(0), [("hse_on_scene_cue_show_hello".into(), None)]);
        assert!(due(24999).is_empty());
        assert_eq!(s.caption(24999).as_deref(), Some("Hi"));
        assert_eq!(s.caption(25000).as_deref(), Some("Bye"));
        assert_eq!(due(25017), [
            ("hse_on_scene_enter_show".into(), Some(5)),
            ("hse_on_scene_step_show".into(), Some(7)),
            ("hse_on_scene_cue_show_voice".into(), None),
            ("hse_on_scene_cue_show_rain".into(), None),
        ]);
        assert!(due(25017).is_empty());
        assert_eq!(pending.len(), 1);
        drop(pending);
        assert_eq!(s.schedule(vec![]).front().unwrap().0, 0);
        for bad in ["cue 600000 late", "cue 25000 rain", "cue 0 bad-name", "cue -1 early"] {
            assert!(parse(&text.replace("cue 599999 late", bad), 4, 4).is_err());
        }
    }

    #[test]
    fn static_and_dynamic_stops_have_state_scopes_but_the_sea_does_not() {
        let text = "scenes 1\npoint 12 3 2\npoint 13 3 3\nscene reveal\nline 0 4869\nline 800 4f4b\nat 1 4 1 200 11\nflag west 1 300\nflag east 1 200\nat 2 4 1 200 14\nat 3 4 1 200\nreturn 300\nend";
        let table = parse(text, 10, 6).unwrap();
        let s = table[0]
            .resolve(|key| match key {
                "west" => Some(12),
                "east" => Some(13),
                _ => None,
            })
            .unwrap();
        assert_eq!(
            s.steps().collect::<Vec<_>>(),
            [(200, 11), (500, 12), (700, 13), (900, 14)]
        );
        assert_eq!(s.caption(799).as_deref(), Some("Hi"));
        assert_eq!(s.caption(800).as_deref(), Some("OK"));
        assert!(parse(&text.replace("200 14", "200 14 extra"), 10, 6).is_err());
        assert!(parse(&text.replace("200 14", "200 0"), 10, 6).is_err());
    }

    #[test]
    fn numbered_route_takes_the_current_flags_once_and_rejects_bad_orders() {
        let text = "scenes 1\ngrid 12 1\nrow 3:1 5:2 12:3\npoint 1 1 0\npoint 2 4 0\npoint 3 5 0\nscene march\nfollow 160 24\ncarry 123\nline 200 48c3a9\npath 1 1000\nreturn 200\nend";
        let scene = &parse(text, 12, 1).unwrap()[0];
        assert_eq!(scene.path_flag.as_deref(), Some("hse_path_march"));
        assert_eq!(scene.carry, Some(123));
        assert!(scene.caption(199).is_none());
        assert_eq!(scene.caption(200).as_deref(), Some("Hé"));
        assert!(scene.numbered(&[(1, 1)]).is_none());
        assert!(scene.numbered(&[(1, 1), (1, 3)]).is_none());
        assert!(scene.numbered(&[(1, 1), (3, 3)]).is_none());
        assert!(scene.numbered(&[(1, 1), (2, 9)]).is_none());
        let forward = scene.numbered(&[(1, 1), (2, 3)]).unwrap();
        assert_eq!(forward.steps().collect::<Vec<_>>(), [(500, 1), (1000, 3)]);
        assert_eq!(
            forward
                .visits()
                .unwrap()
                .iter()
                .map(|e| e.1)
                .collect::<Vec<_>>(),
            [1, 2, 3]
        );
        let reverse = scene.numbered(&[(1, 3), (2, 2), (3, 1)]).unwrap();
        assert_eq!(
            reverse.steps().collect::<Vec<_>>(),
            [(333, 3), (666, 2), (1000, 1)]
        );
        assert_eq!(reverse.duration_ms, 1200);
        assert!(parse(&text.replace("48c3a9", "8800"), 12, 1).is_err());
        assert!(parse(&text.replace("carry 123", "carry 0"), 12, 1).is_err());
        assert!(
            parse(
                &text.replace("path 1 1000", "path 1 1000\nat 4 0 1 100"),
                12,
                1
            )
            .is_err()
        );
    }

    #[test]
    fn combined_profile_matches_the_map_and_every_scripted_stop() {
        let Some(path) = std::env::var_os("HSE_TEST_COMBINED") else {
            return;
        };
        let text = std::fs::read_to_string(path).unwrap();
        let routes = parse(&text, 5632, 2048).unwrap();
        let find = |name: &str| routes.iter().find(|r| r.name == name).unwrap();
        let route = find("outbreak");
        let expected = std::env::var("HSE_TEST_CROSSINGS").unwrap();
        let visits: Vec<(u32, i32)> = expected
            .split_whitespace()
            .map(|pair| {
                let (t, id) = pair.split_once('/').unwrap();
                (t.parse().unwrap(), id.parse().unwrap())
            })
            .collect();
        let actual = route.visits().unwrap();
        eprintln!("Map crossings {actual:?}");
        assert_eq!(actual, visits);
        assert_eq!(route.steps().collect::<Vec<_>>(), [(4000, 64), (9000, 16)]);
        assert_eq!(route.duration_ms, 12000);
        let states = [64, 59, 56, 36, 7, 125, 126, 127, 15, 16];
        let order: Vec<_> = states
            .into_iter()
            .enumerate()
            .map(|(i, id)| (i as i16 + 1, id))
            .collect();
        let flight = find("flight").numbered(&order).unwrap();
        assert_eq!(flight.carry, Some(123));
        assert_eq!(flight.duration_ms, 15000);
        assert_eq!(flight.end_of_travel(), 12000);
        let stops: Vec<_> = order
            .iter()
            .map(|&(i, id)| (i as u32 * 1200, id as i32))
            .collect();
        assert_eq!(flight.steps().collect::<Vec<_>>(), stops);
        let entries = flight.visits().unwrap();
        eprintln!("Flight crossings {entries:?}");
        assert!(entries.len() >= stops.len());
        assert_eq!(entries.first(), stops.first());
        assert_eq!(entries.last().unwrap().1, 16);
        for (t, id) in stops {
            let (place, _) = flight.motion(t).unwrap();
            let [x, z] = flight.points[&(id as usize)];
            assert_eq!([place.x, place.z], [x as f32, z as f32]);
        }
    }

    #[test]
    fn compiled_route_uses_the_same_curve_for_camera_and_signals() {
        let Some(path) = std::env::var_os("HSE_TEST_FOLLOW") else {
            return;
        };
        let file = std::fs::read_to_string(path).unwrap();
        let route = &parse(&file, 5632, 2048).unwrap()[0];
        let states = route.visits().unwrap();
        eprintln!("State entries {states:?}");
        assert_eq!(states.first(), Some(&(2000, 64)));
        assert_eq!(states.last().unwrap().1, 16);
        assert!(
            states
                .windows(2)
                .all(|p| p[0].0 <= p[1].0 && p[0].1 != p[1].1)
        );
        assert!(states.iter().all(|e| (2000..=10000).contains(&e.0)));
        let start = Pose {
            x: 2950.,
            z: 1580.,
            zoom: 1.,
        };
        for ms in (2000..=10000).step_by(13) {
            let subject = route.subject(ms).unwrap();
            let view = route.camera(ms, start, 5632, 300., 78.);
            assert!((view.x - subject.x).abs() < 0.001);
            assert!((view.z - subject.z - 78. + 24.).abs() < 0.001);
            assert!((300. / view.zoom - 160.).abs() < 0.001);
        }
        assert_eq!(route.camera(13000, start, 5632, 300., 78.), start);
    }

    #[test]
    fn shortened_replay_trims_caption_and_voice_together_without_changing_the_recipe() {
        let input = "scenes 1\npoint 17 75 4\nscene trip\nline 0 4869\nline 800 4f4b\ncue 800 voice\nflag first 1.5 500\nflag last 2 600\nreturn 200\nend";
        let routes = parse(input, 100, 8).unwrap();
        let short = routes[0].resolve(|key| (key == "last").then_some(17)).unwrap();
        assert_eq!(short.duration_ms, 800);
        assert_eq!(short.caption(599).as_deref(), Some("Hi"));
        assert!(short.caption(600).is_none(), "no words of the last stop over the flight back");
        assert!(short.cues.is_empty());

        let full = routes[0].resolve(|_| Some(17)).unwrap();
        assert_eq!(full.caption(800).as_deref(), Some("OK"));
        assert_eq!(full.cues[0].0, 800);
    }

    #[test]
    fn late_bound_stops_skip_only_the_missing_places() {
        let input = "scenes 1\npoint 17 75 4\nscene a\nflag first 1.5 500\nflag last 2 600\nreturn 200\nend";
        let s = &parse(input, 100, 8).unwrap()[0];
        let start = Pose {
            x: 70.,
            z: 2.,
            zoom: 1.,
        };
        assert!(s.resolve(|_| None).is_none());
        // A small country may use one state for several different stops.
        let same = s.resolve(|_| Some(17)).unwrap();
        assert_eq!(same.steps().collect::<Vec<_>>(), [(500, 17), (1100, 17)]);
        assert_eq!(same.duration_ms, 1300);
        let trip = s.resolve(|flag| (flag == "last").then_some(17)).unwrap();
        assert_eq!(trip.duration_ms, 800);
        assert_eq!(
            trip.sample(600, start, 100),
            Pose {
                x: 75.,
                z: 4.,
                zoom: 2.
            }
        );
        assert_eq!(trip.sample(800, start, 100), start);
        assert!(!trip.fits(64, 8));
        assert!(parse(&input.replace("point 17", "point 17 5 5\npoint 17"), 100, 8).is_err());
    }

    #[test]
    fn wraps_both_ways_and_returns_to_the_exact_saved_view() {
        let file = "\u{feff}scenes 1\r\nscene a_1\r\nat 2 0 3 100\r\nreturn 19900\r\nend";
        let scene = &parse(file, 100, 50).unwrap()[0];
        let start = Pose {
            x: 98.0,
            z: 47.5,
            zoom: 1.25,
        };
        let at = |ms| scene.sample(ms, start, 100);
        assert_eq!(scene.duration_ms, 20_000);
        assert_eq!(at(0), start);
        assert_eq!(
            at(50),
            Pose {
                x: 0.0,
                z: 23.75,
                zoom: 2.5
            }
        );
        assert_eq!(
            at(100),
            Pose {
                x: 2.0,
                z: 0.0,
                zoom: 3.75
            }
        );
        assert_eq!(at(10050), at(50));
        assert_eq!(at(20_000), start);
        assert_eq!(at(u32::MAX), start);
    }

    #[test]
    fn carries_speed_across_the_seam_and_holds_without_overshoot() {
        let file = "scenes 1\nscene march\nat 0 49 1.5 500\nat 20 24 2.5 1000\nat 20 24 2.5 100\nreturn 400\nend";
        let scene = &parse(file, 100, 50).unwrap()[0];
        let start = Pose {
            x: 90.0,
            z: 0.0,
            zoom: 1.0,
        };
        let at = |ms| scene.sample(ms, start, 100);
        assert_eq!(
            at(500),
            Pose {
                x: 0.0,
                z: 49.0,
                zoom: 1.5
            }
        );
        assert!((at(499).x - 99.98).abs() < 0.001);
        assert!((at(501).x - 0.02).abs() < 0.001);
        assert!(at(499).zoom < 1.5 && at(501).zoom > 1.5);
        for ms in 500..=1500 {
            let p = at(ms);
            assert!((0.0..=20.0).contains(&p.x));
            assert!((24.0..=49.0).contains(&p.z));
            assert!((1.5..=2.5).contains(&p.zoom));
        }
        assert_eq!(at(1500), at(1550));
        assert_eq!(at(1550), at(1600));
    }

    #[test]
    fn rejects_partial_or_ambiguous_scenes() {
        let file = "scenes 1\nscene a\nat 99 49 0.5 100\nreturn 100\nend";
        for (old, new) in [
            ("scenes 1", "scenes 2"),
            ("scene a", "scene A"),
            ("scene a", "scene 1"),
            ("scene a", "scene a-b"),
            ("scene a", "scene a b"),
            ("99", "100"),
            ("49", "50"),
            ("49", "1.5"),
            ("49", "-1"),
            ("0.5", "NaN"),
            ("0.5", "3.01"),
            ("0.5", "0.499"),
            ("0.5 100", "0.5 99"),
            ("return 100", "return 599901"),
            ("return 100", "return 4294967295"),
            ("return 100", ""),
            ("at 99 49 0.5 100", ""),
            ("end", "return 100\nend"),
            ("end", "at 0 0 1 100\nend"),
            ("end", ""),
            ("end", "end extra"),
            ("end", "end\nscene a\nat 1 2 1 100\nreturn 100\nend"),
        ] {
            assert!(
                parse(&file.replace(old, new), 100, 50).is_err(),
                "{old} -> {new}"
            );
        }
        assert!(parse("scenes 1", 100, 50).is_err());
    }

    #[test]
    fn scene_and_waypoint_counts_are_bounded_by_bytes_and_time() {
        let file = |count, legs| {
            let mut s = String::from("scenes 1\n");
            for i in 0..count {
                s.push_str(&format!(
                    "scene a{i}\n{}return 100\nend\n",
                    "at 0 0 1 100\n".repeat(legs)
                ));
            }
            s
        };
        assert_eq!(parse(&file(205, 1), 1, 1).unwrap().len(), 205);
        assert_eq!(parse(&file(1, 5999), 1, 1).unwrap()[0].duration_ms, MAX_MS);
        assert!(parse(&file(1, 6000), 1, 1).is_err());
        let mut input = String::from("scenes 1\n");
        let mut order = Vec::new();
        for n in 1..=5999 {
            input.push_str(&format!("point {n} 0 0\n"));
            order.push((n as i16, n));
        }
        input.push_str("scene long\n");
        for at in 0..144 {
            input.push_str(&format!("line {} 4869\n", at * 4000));
        }
        input.push_str("line 599999 427965\npath 1 599900\nreturn 100\nend");
        let routes = parse(&input, 1, 1).unwrap();
        let route = routes[0].numbered(&order).unwrap();
        assert_eq!(route.steps().last(), Some((599900, 5999)));
        assert_eq!(route.caption(599999).as_deref(), Some("Bye"));
        assert!(parse(&input.replace("599999", "600000"), 1, 1).is_err());
    }
}
