//! A direct days flag lets an existing colour grow from the matching state
//! next door. Work only on the provinces of states that are still changing.
//! Everything here is discarded at the end of one refresh.
use super::{LIGHTS, STILL, colour, light::timestamp};
use crate::build_table::Build;
use crate::flags::{Flag, Store};
use crate::memory::{read, read_into};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

type Graph = BTreeMap<usize, Vec<usize>>;

pub(super) struct Front {
    start: i32,
    elapsed: i32,
    hours: i32,
    hue: u32,
    marker: u32,
    edges: Graph,
}

fn hue(paint: u32) -> Option<u32> {
    let code = (paint >> 16) & 255;
    match code {
        192..=215 => Some((code - 192) % 6),
        21..=80 => Some(((code - 16) / 5 - 1) % 6),
        _ => None,
    }
}

// B is zero for a generated route. Direct fades store the underlying style
// (glow, pulse, or tint alone) and, when present, the tint and its strength.
pub(super) fn tint(flags: &[Flag]) -> u32 {
    flags.iter().filter_map(|f| {
        let kind = match &*f.name {
            "hse_ground_dark" => 0,
            "hse_ground_frost" => 1,
            "hse_ground_burned" => 2,
            _ => return None,
        };
        let level = if (2..=100).contains(&f.value) {
            (f.value.clamp(20, 90) as u32 - 15) / 10
        } else if kind == 1 { 6 } else { 7 };
        Some(1 + 8 * kind + level)
    }).max().unwrap_or_default()
}

impl Front {
    pub(super) fn for_paint(flags: &[Flag], store: Store, now: Option<i32>, paint: u32) -> Option<Self> {
        // An explicitly ordered route already owns its progress byte. Do
        // not let a dormant days flag on the same state replace that route.
        if matches!((paint >> 16) & 255, 210..=215) && paint & 255 == 0 {
            return None;
        }
        Self::request(flags, store, now?)
    }

    fn request(flags: &[Flag], store: Store, now: i32) -> Option<Self> {
        let (flag, index) = flags.iter().filter_map(|f| {
            let name = f.name.strip_prefix("hse_ground_spread_")?;
            let idx = LIGHTS.iter().position(|&(key, _)| key == name)?;
            (f.value > 0).then_some((f, idx as u32))
        }).max_by_key(|(f, idx)| ([6, 3, 4, 5, 2, 1][*idx as usize], f.value))?;
        let start = timestamp(store, flag.token)?;
        let elapsed = now.checked_sub(start)?;
        let hours = i32::from(flag.value) * 24;
        if !(0..hours).contains(&elapsed) { return None; }
        let base = colour(flags, true)?;
        let red = (base >> 16) & 255;
        let tint = tint(flags);
        let style = match red {
            192..=203 if hue(base) == Some(index) => 1 + (red - 192) / 6,
            0 | 90 | 245 if tint != 0 => 3,
            _ => return None,
        };
        let alpha = if style == 3 { STILL } else { base >> 24 };
        let marker = (alpha << 24) | ((210 + index) << 16) | (4 * tint + style);
        Some(Self { start, elapsed, hours, hue: index, marker, edges: Graph::new() })
    }

    pub(super) fn add(&mut self, build: &Build, province: usize, id: usize) {
        self.edges.insert(id, neighbours(build, province).unwrap_or_default());
    }
}

// Same table as the border module. Check the neighbour finder fingerprint
// before enabling this reader. Never retain a list across an hourly change.
fn neighbours(build: &Build, at: usize) -> Option<Vec<usize>> {
    let map = read::<usize>(at.checked_add(build.map.province_map)?).filter(|&p| p != 0)?;
    let count = read::<i32>(map.checked_add(0x7c)?).filter(|n| (1..=4096).contains(n))?;
    let list = read::<usize>(map.checked_add(0x70)?).filter(|&p| p != 0)?;
    let mut entries = vec![[0u8; 0x30]; count as usize];
    if !read_into(list, &mut entries) { return None; }
    Some(entries.iter().filter_map(|entry| {
        let id = i32::from_le_bytes(entry[8..12].try_into().ok()?);
        (id > 0).then_some(id as usize)
    }).collect())
}

fn distances(graph: &Graph, seeds: &[usize]) -> BTreeMap<usize, usize> {
    let mut q = VecDeque::from(seeds.to_vec());
    let mut depth: BTreeMap<_, _> = seeds.iter().map(|&id| (id, 0)).collect();
    while let Some(p) = q.pop_front() {
        let d = depth[&p] + 1;
        for &id in &graph[&p] {
            if graph.contains_key(&id) && !depth.contains_key(&id) {
                depth.insert(id, d);
                q.push_back(id);
            }
        }
    }
    depth
}

fn layers(graph: &Graph, same: impl Fn(usize) -> bool) -> BTreeMap<usize, usize> {
    let mut seeds = Vec::new();
    let mut boundary = BTreeSet::new();
    for (&p, edges) in graph {
        for &id in edges {
            if !graph.contains_key(&id) {
                boundary.insert(p);
                if same(id) { seeds.push(p); break; }
            }
        }
    }
    let mut result = distances(graph, &seeds);
    // Each disconnected island without a lit neighbour starts in its interior.
    // Farthest from its perimeter wins, then highest local degree and lowest id.
    let inside = distances(graph, &boundary.into_iter().collect::<Vec<_>>());
    let mut remaining: BTreeSet<_> = graph.keys().copied().filter(|id| !result.contains_key(id)).collect();
    while let Some(&first) = remaining.first() {
        let component = distances(graph, &[first]);
        let centre = component.keys().copied().filter(|id| remaining.contains(id)).max_by_key(|&id| (
            inside.get(&id).copied().unwrap_or(0),
            graph[&id].iter().filter(|&&other| graph.contains_key(&other)).count(),
            std::cmp::Reverse(id),
        )).unwrap_or(first);
        let outward = distances(graph, &[centre]);
        for (&id, &depth) in &outward {
            if remaining.remove(&id) { result.insert(id, depth); }
        }
    }
    result
}

pub(super) fn apply(fronts: &[Front], wanted: &mut BTreeMap<usize, u32>) {
    if fronts.is_empty() { return; }
    let active: BTreeMap<_, _> = fronts.iter().flat_map(|f| f.edges.keys().map(|&id| (id, (f.hue, f.start)))).collect();
    for f in fronts {
        let by_step = layers(&f.edges, |id| {
            if let Some(&(colour, start)) = active.get(&id) {
                return colour == f.hue && start < f.start;
            }
            wanted.get(&id).copied().and_then(hue) == Some(f.hue)
        });
        let farthest = by_step.values().copied().max().unwrap_or(0) as f32;
        // Overlap adjacent ramps. The first layer starts at t=0 and the last
        // reaches full strength exactly at the end of the requested duration.
        let phase = f.elapsed as f32 / f.hours as f32 * (farthest + 2.0);
        for (id, depth) in by_step {
            let level = ((phase - depth as f32) * 0.5).clamp(0.0, 1.0);
            let byte = (255.0 * level).round() as u32;
            if byte == 0 { wanted.remove(&id); }
            else { wanted.insert(id, f.marker | (byte << 8)); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_days_flag_keeps_the_saved_start_as_the_companion_strength_changes() {
        let mut row = [0u8; 48];
        row[8..12].copy_from_slice(&7i32.to_le_bytes());
        row[24..28].copy_from_slice(&43_800_024i32.to_le_bytes());
        let head = [0u64, row.as_ptr() as u64, 1 << 32];
        let store = Store::wide(head.as_ptr() as usize);
        let mut flags = [
            Flag { token: 7, name: "hse_ground_spread_green".into(), value: 14 },
            Flag { token: 8, name: "hse_ground_pulse_green".into(), value: 20 },
            Flag { token: 9, name: "hse_ground_burned".into(), value: 40 },
        ];
        let middle = 24 + 7 * 24;
        let first = Front::request(&flags, store, middle).unwrap();
        assert_eq!((first.elapsed, first.hours), (168, 336));
        assert_eq!(first.marker, 0xf6d5_004e);
        assert!(Front::for_paint(&flags, store, Some(middle), 0xfcd5_8000).is_none());
        assert!(Front::for_paint(&flags, store, Some(middle), 0xf6d5_ff4e).is_some());
        flags[1].value = 50;
        let later = Front::request(&flags, store, middle).unwrap();
        assert_eq!(later.marker, 0xf9d5_004e);
        assert_eq!(later.elapsed, first.elapsed);
        assert!(Front::request(&flags, store, 24 + 14 * 24).is_none());
        assert!(Front::request(&flags, Store::wide(0), middle).is_none());
        assert!(Front::request(&flags[1..], store, middle).is_none());
        let finished = super::super::light::paint(&flags, store, true, Some(360), true, None).unwrap();
        assert_eq!(finished, later.marker | 0xff00);
        let tint_only = [flags[0].clone(), flags[2].clone()];
        assert_eq!(Front::request(&tint_only, store, middle).unwrap().marker & 255, 0x4f);
    }

    #[test]
    fn neighbouring_light_seeds_the_matching_edge_otherwise_the_interior() {
        let edges = Graph::from([(1, vec![7, 2]), (2, vec![1, 3]), (3, vec![2, 8]), (4, vec![9])]);
        assert_eq!(layers(&edges, |id| id == 7), BTreeMap::from([(1,0),(2,1),(3,2),(4,0)]));
        assert_eq!(layers(&edges, |_| false), BTreeMap::from([(1,1),(2,0),(3,1),(4,0)]));
        let f = Front { start: 20, elapsed: 12, hours: 24, hue: 3, marker: 0xfcd5_0001, edges };
        let mut wanted = BTreeMap::from([(7, 0xfcc3_0000), (8, 0xfcc2_0000)]);
        apply(&[f], &mut wanted);
        assert_eq!(wanted[&1], 0xfcd5_ff01);
        assert_eq!(wanted[&2], 0xfcd5_8001);
        assert!(!wanted.contains_key(&3));
        assert_eq!(wanted[&4], 0xfcd5_ff01);
    }
}
