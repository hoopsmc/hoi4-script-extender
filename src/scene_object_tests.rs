//! Exercise the real path, id lookup, pose and transform code with a stand-in renderer.
use super::*;
use crate::camera::scene_path::parse;
use std::f32::consts::FRAC_PI_2;

#[test]
fn exact_id_only_including_at_the_end_of_the_list() {
    let entries = [[2u64, 88], [4, 91], [9, 0]];
    let start = entries.as_ptr() as usize;
    assert_eq!(lookup(start, 3, 2), Some(88));
    assert_eq!(lookup(start, 3, 4), Some(91));
    for n in [0, 1, 3, 8, 9, 10, u32::MAX] {
        assert_eq!(lookup(start, 3, n), None);
    }
    assert_eq!(lookup(start, 2, 9), None);
    assert_eq!(lookup(start, -1, 2), None);
    assert_eq!(lookup(usize::MAX, 3, 4), None);
}

#[test]
fn sampler_requires_an_attached_height_map_and_a_valid_byte_stride() {
    let data = [1u8; 8];
    let mut grid = [0usize; 6];
    let mut map = [0usize; 0x180 / 8];
    assert_eq!(height_map(map.as_ptr() as usize), None);
    map[0x178 / 8] = grid.as_mut_ptr() as usize;
    let ptr = map.as_ptr() as usize;
    grid[1] = (2usize << 32) | 4;
    grid[2] = 1;
    grid[3] = 4usize << 32;
    grid[5] = data.as_ptr() as usize;
    assert_eq!(height_map(ptr), Some(()));
    grid[3] = 3usize << 32;
    assert_eq!(height_map(ptr), None);
    grid[3] = (i32::MAX as usize) << 32;
    std::hint::black_box(&grid);
    assert_eq!(height_map(ptr), None);
}

unsafe extern "system" fn rotate(mat: *mut Mat, yaw: f32, _: f32, _: f32) {
    let (s, c) = yaw.sin_cos();
    unsafe {
        (*mat).0[0] = [c, 0., s, 0.];
        (*mat).0[1] = [0., 1., 0., 0.];
        (*mat).0[2] = [-s, 0., c, 0.];
    }
}

unsafe extern "system" fn apply(instance: usize, mat: *const Mat) {
    unsafe { (instance as *mut Mat).write_unaligned(*mat) };
}

unsafe extern "system" fn terrain(_: usize, _: f32, _: f32) -> f32 {
    7.
}

pub(super) const NATIVE: Native = Native {
    map: 0,
    rotate,
    apply,
    height: terrain,
};

pub(super) struct Stand {
    object: Box<[u64; 19]>,
    instance: Box<[u64; 26]>,
    model: Box<[u64; 53]>,
    graphics: Box<[u64; 13]>,
}

impl Stand {
    pub(super) fn new() -> Self {
        let mut s = Self {
            object: Box::new([0; 19]),
            instance: Box::new([0; 26]),
            model: Box::new([0; 53]),
            graphics: Box::new([0; 13]),
        };
        s.object[0] = 77;
        s.object[1] = 123;
        s.object[8] = 1_200_000;
        s.object[10] = u64::from(1f32.to_bits()) << 32;
        s.object[11] = 400_000;
        s.object[13] = u64::from_le_bytes(*b"idle\0\0\0\0");
        s.object[18] = s.instance.as_mut_ptr() as u64;
        s.instance[8] = s.model.as_mut_ptr() as u64;
        s.instance[10] = s.graphics.as_mut_ptr() as u64;
        s.model[52] = 1f32.to_bits() as u64;
        s
    }

    pub(super) fn resolve(&mut self) -> Option<Entity> {
        Entity::resolve(self.object.as_mut_ptr() as usize, 123, 77).ok()
    }
}

#[test]
fn script_ids_use_the_same_fixed_point_key_for_lookup_and_identity() {
    let mut stand = Stand::new();
    for (script, key) in [
        (123, 12_300_000),
        (911, 91_100_000),
        (748001, 1_785_655_968),
    ] {
        let entries = [[script as u64, 0], [key, stand.object.as_mut_ptr() as u64]];
        let find = || resolve_id(entries.as_ptr() as usize, 2, script, 77);
        stand.object[1] = key;
        assert_eq!(find().unwrap().object, entries[1][1] as usize);
        stand.object[1] = script as u64;
        assert_eq!(find(), Err("entity table or id mismatch"));
        stand.object[1] = key;
        stand.object[18] = 0;
        assert_eq!(find(), Err(DETACHED));
        stand.object[18] = stand.instance.as_mut_ptr() as u64;
        assert!(find().is_ok());
        assert_eq!(
            resolve_id(entries.as_ptr() as usize, 1, script, 77),
            Err(ABSENT)
        );
    }
}

#[test]
fn three_actors_keep_distinct_poses_across_the_seam_and_on_arrival() {
    let source = "scenes 1\ngrid 12 3\nrow 12:0\nrow 12:0\nrow 12:0\nscene flight\nfollow 120 0\ncarry 123\nactor 124 -2 -1\nactor 125 2 1\nat 11 1 1 100\nat 1 1 1 500\nreturn 100\nend";
    let routes = parse(source, 12, 3).unwrap();
    let route = &routes[0];
    assert!(route.fits(12, 3));
    let mut cast = Cast::new(route);
    let mut stands = [Stand::new(), Stand::new(), Stand::new()];
    assert_eq!(cast.0.len(), stands.len());
    for (i, stand) in stands.iter_mut().enumerate() {
        let id = (123 + i) as u32;
        stand.object[1] = id as u64;
        let entity = Entity::resolve(stand.object.as_mut_ptr() as usize, id, 77).unwrap();
        for (ms, xs) in [(100, [11, 9, 1]), (350, [0, 10, 2]), (600, [1, 11, 3])] {
            cast.0[i].advance(entity, &NATIVE, route, ms, [12, 3], false).unwrap();
            assert_eq!(stand.object[6], xs[i] * 100_000);
            assert_eq!(stand.object[7], [1, 0, 2][i] * 100_000);
        }
        assert!(cast.0[i].arrived);
    }
    assert!(!parse(&source.replace("-2 -1", "-2 -2"), 12, 3).unwrap()[0].fits(12, 3));
    for bad in ["actor 123 0 0", "actor 124 0 0", "actor 134217851 0 0", "actor 0 0 0", "actor 42 0 x"] {
        assert!(parse(&source.replace("actor 125 2 1", bad), 12, 3).is_err());
    }
}

#[test]
fn removal_reuse_and_incomplete_models_stop_before_native_calls() {
    let route = &parse("scenes 1\ngrid 12 1\nrow 12:0\nscene test\nfollow 120 0\ncarry 123\nat 1 0 1 100\nat 8 0 1 500\nreturn 100\nend",12,1).unwrap()[0];
    let mut stand = Stand::new();
    let mut rider = Rider::default();
    let entity = stand.resolve().unwrap();
    rider
        .advance(entity, &NATIVE, route, 100, [12, 1], false)
        .unwrap();
    stand.object[1] = 124;
    assert!(stand.resolve().is_none());
    stand.object[1] = 123;
    stand.instance[10] = 0;
    assert!(stand.resolve().is_none());
    stand.instance[10] = stand.graphics.as_mut_ptr() as u64;
    let mut replacement = Box::new([0u64; 53]);
    stand.instance[8] = replacement.as_mut_ptr() as u64;
    let newer = stand.resolve().unwrap();
    assert_eq!(
        rider.advance(newer, &NATIVE, route, 200, [12, 1], false),
        Err("scripted entity replaced")
    );
    assert_eq!(stand.object[6], 100_000);
    stand.object[10] = u64::from(f32::NAN.to_bits()) << 32;
    assert!(newer.size().is_none());
}

#[test]
fn ten_stops_turn_cross_water_and_leave_the_saved_pose_at_the_destination() {
    // The optional locally compiled route exercises the same test on a full map.
    let (text, order, bounds) = if let Ok(path) = std::env::var("HSE_TEST_OBJECT") {
        let ids = std::env::var("HSE_TEST_OBJECT_STATES").unwrap();
        (
            std::fs::read_to_string(path).unwrap(),
            ids.split(',')
                .map(|s| s.parse::<usize>().unwrap())
                .collect::<Vec<_>>(),
            [5632, 2048],
        )
    } else {
        let mut file = String::from("scenes 1\ngrid 24 2\n");
        file.push_str(&"row 2:1 4:2 6:3 8:4 10:5 14:0 16:6 18:7 20:8 22:9 24:10\n".repeat(2));
        for n in 1..=10 {
            let x = 2 * n - 1 + if n > 5 { 4 } else { 0 };
            file.push_str(&format!("point {n} {x} {}\n", usize::from(n > 5)));
        }
        file.push_str("scene flight\nfollow 160 24\ncarry 123\npath 1 12000\nreturn 3000\nend");
        (file, (1..=10).collect(), [24, 2])
    };
    let numbered: Vec<_> = order
        .iter()
        .enumerate()
        .map(|(i, &id)| ((i + 1) as i16, id))
        .collect();
    let scene = parse(&text, bounds[0], bounds[1])
        .unwrap()
        .into_iter()
        .find(|s| s.name == "flight")
        .unwrap()
        .numbered(&numbered)
        .unwrap();
    assert!(scene.fits(bounds[0], bounds[1]));
    assert_eq!(scene.carry, Some(123));
    let steps: Vec<_> = scene.steps().collect();
    assert_eq!(steps.len(), 10);
    let visits = scene.visits().unwrap();
    let mut stand = Stand::new();
    let mut rider = Rider {
        offset: Some(FRAC_PI_2),
        ..Default::default()
    };
    let mut times = (0..=15000)
        .step_by(37)
        .chain(steps.iter().map(|s| s.0))
        .chain(visits.iter().map(|s| s.0))
        .collect::<Vec<_>>();
    times.sort_unstable();
    let mut angles = std::collections::BTreeSet::new();
    for t in times {
        let entity = stand.resolve().unwrap();
        rider
            .advance(entity, &NATIVE, &scene, t, bounds, false)
            .unwrap();
        let (p, heading) = scene.motion(t).unwrap();
        let mat = read::<Mat>(entity.instance).unwrap().0;
        assert_eq!(mat[3], [p.x, 19., p.z, 1.]);
        assert_eq!(mat[1][1], 4.);
        assert_eq!(
            read::<[i64; 3]>(entity.object + 0x30),
            Some([fixed(p.x), fixed(p.z), 1_200_000])
        );
        assert_eq!(stand.object[13].to_le_bytes(), *b"idle\0\0\0\0");
        if let Some(angle) = heading {
            // With a quarter-turn correction the model's -Z nose follows travel.
            assert!((-mat[2][0] / 4. - angle.cos()).abs() < 0.00002);
            assert!((-mat[2][2] / 4. - angle.sin()).abs() < 0.00002);
            angles.insert(stand.object[12]);
        }
    }
    assert!(angles.len() > 5);
    assert!(rider.arrived);
    // A reloaded object has new native addresses, but retains the serialized fields.
    let mut loaded = Stand::new();
    loaded.object[1..=13].copy_from_slice(&stand.object[1..=13]);
    let restored = loaded.resolve().unwrap();
    assert_ne!(restored, stand.resolve().unwrap());
    assert_eq!(restored.size(), Some(4.));
    assert_eq!(loaded.object[12], stand.object[12]);
    let mut next = 0;
    for &(_, state) in &visits {
        assert!(state > 0);
        if order.get(next) == Some(&(state as usize)) {
            next += 1;
        }
    }
    assert_eq!(next, 10);
    println!(
        "{} stops, {} entries, {} headings, parked after return",
        steps.len(),
        visits.len(),
        angles.len()
    );
}
