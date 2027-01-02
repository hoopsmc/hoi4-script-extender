//! Read the final province model, including its combat placement. Only the
//! independent instances created here are ever passed to graphics setters.
use super::{
    EYE, HOST, Host, View,
    scene_object::{self, Mat},
};
use crate::{
    build_table::{Build, Code, code},
    division_mark, flags, hour, log,
    memory::read,
    moments::{self, Hook, Placed},
};
use std::{
    collections::{BTreeMap, BinaryHeap},
    ffi::CString,
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::SeqCst},
    },
};

pub const TRIGGER: &str = "hse_feature_companions";
const IMAGE: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";
const LIMIT: usize = 64;
const SLOTS: usize = 38;
const GRAPHICS: usize = 0x36f4798;
const PROVINCE_TABLE: usize = 0x2df8670;
const DATABASE: usize = 0x36f4c80;
// Screen destructor, lookup, create, transform, state, destroy, sized delete.
// Remaining signatures cover province lookup, slot owner, pose, cutoff,
// activity, factory arguments, disposal, slot count and occupancy mask.
const PLACES: &[Code] = &[
    code(0x7d8f90, 0x6225b7ddcac7a07f),
    code(0x2355930, 0x67ff01ae8ca3e199),
    code(0x2355b00, 0x549be4805b9ee750),
    code(0x2357150, 0x53bcc963c3625036),
    code(0x23578b0, 0xe6e69b708dc1d887),
    code(0x234de40, 0xb4b9d7f9399a125d),
    code(0x2860a64, 0x3eae387fdd1b9b34),
    code(0x1a2f2d4, 0x5562256e449dd26e),
    code(0x1a2f2f6, 0x1cca2ca8bbe46ed4),
    code(0x1a049bf, 0xf90c79874b73d6a8),
    code(0x1a049d3, 0x3ccdae072d5bdee4),
    code(0x1a04db9, 0x6b1f8c310f45059f),
    code(0x1a056da, 0x24c04de276ec1229),
    code(0x1a05760, 0x68b43cc7add8600d),
    code(0x1a0577b, 0xa8032481443413aa),
    code(0x1a05793, 0x8c5f726acd9ba121),
    code(0x1a05888, 0x3838e1623b1b6515),
    code(0x2357172, 0xdf069a9c3c1f2790),
    code(0x23571b4, 0xbb9ca4124af7eac5),
    code(0x194d57d, 0x6f7afedb00c9006a),
    code(0x194d58b, 0x83a07bb23a65e0b4),
    code(0x1a0a032, 0x30c6777b6c991de2),
    code(0x1a0a170, 0x0073be51cb6d7eae),
    code(0xa4aa7b, 0xeab00a8da1fddaa5),
    code(0xa4a4aa, 0x5dbca9c2da78c540),
    code(0x1a06686, 0x601dfcc46ae831c5),
    code(0x2357c38, 0x194d579b1ede79fe),
    code(0x1a058c8, 0x4d87c90ca0923e80),
    code(0x1a052c0, 0x788dc9623a00f6d4),
];
static END: Placed = Placed::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static BASE: AtomicUsize = AtomicUsize::new(0);
static RULES: Mutex<Vec<Rule>> = Mutex::new(Vec::new());
static LIVE: Mutex<Cast> = Mutex::new(Cast {
    world: None,
    models: BTreeMap::new(),
});

/// # Safety
/// Install before play on the identified image.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if build.sha256 != IMAGE
        || !HOST
            .lock()
            .is_ok_and(|h| h.is_some_and(|h| h.base == base && scene_object::compatible(&h)))
    {
        return Err("companions need the checked scene camera".into());
    }
    moments::check(base, PLACES)?;
    unsafe {
        END.install(
            base,
            &[Hook {
                name: "companion cleanup",
                place: PLACES[0],
                length: 16,
                detour: end as *const () as usize,
                original: &ORIGINAL,
            }],
        )?
    };
    BASE.store(base, SeqCst);
    Ok(())
}
/// # Safety
/// Only during rollback before play.
pub unsafe fn uninstall() {
    BASE.store(0, SeqCst);
    unsafe { END.uninstall() };
}
unsafe extern "system" fn end(screen: usize) {
    clear();
    let original = unsafe {
        std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(ORIGINAL.load(SeqCst))
    };
    unsafe { original(screen) }
}
pub(crate) fn enabled() -> bool {
    BASE.load(SeqCst) != 0
        && division_mark::enabled()
        && hour::campaign().is_none_or(|(_, single)| single)
        && RULES.lock().is_ok_and(|rules| !rules.is_empty())
}

struct Rule {
    mark: String,
    entity: CString,
    side: f32,
    behind: f32,
    scale: f32,
    clip: [CString; 3],
}
fn parse(text: &str) -> Result<Vec<Rule>, usize> {
    let mut rules = Vec::new();
    for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let fields: Vec<_> = line.split_ascii_whitespace().collect();
        let [mark, entity, side, behind, scale, idle, walk, fight] = fields.as_slice() else {
            return Err(i + 1);
        };
        let name = |s: &str| {
            if s.len() <= 255
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b))
            {
                CString::new(s).map_err(|_| i + 1)
            } else {
                Err(i + 1)
            }
        };
        let number = |s: &str| s.parse::<f32>().ok().filter(|v| v.is_finite()).ok_or(i + 1);
        let scale = number(scale)?;
        if !division_mark::sound(mark) || scale <= 0. {
            return Err(i + 1);
        }
        rules.push(Rule {
            mark: mark.to_string(),
            entity: name(entity)?,
            side: number(side)?,
            behind: number(behind)?,
            scale,
            clip: [name(idle)?, name(walk)?, name(fight)?],
        });
    }
    Ok(rules)
}
pub(super) fn select(folders: &[PathBuf]) {
    let mut rules = Vec::new();
    for folder in folders {
        let path = folder.join("hse/companions.txt");
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                log::line(&format!("companions: {} {e}", path.display()));
                continue;
            }
        };
        match parse(&text) {
            Ok(rows) => rules.extend(rows),
            Err(n) => {
                log::line(&format!(
                    "companions: invalid line {n} in {}, this file is left out",
                    path.display()
                ));
            }
        }
    }
    if rules.is_empty() {
        log::line("companions: no usable definitions, disabled");
    }
    if let Ok(mut slot) = RULES.lock() {
        *slot = rules
    }
}

type Key = ([u32; 2], usize);
#[derive(Clone, Copy)]
struct Pose {
    matrix: Mat,
    activity: usize,
}
fn ptr(at: usize, offset: usize) -> Option<usize> {
    read::<usize>(at.checked_add(offset)?).filter(|p| *p != 0)
}
// CUnit + 258 supplies the interpolator. Its +40 and +3c are overridden
// during combat. Follow the province cache through to the final matrix.
fn drawn(base: usize, unit: usize) -> Option<Pose> {
    let province = ptr(unit, 0x1b0)?;
    let index = read::<u32>(province.checked_add(0xa4)?)?;
    let graphics = ptr(base, GRAPHICS)?;
    if index >= read::<u32>(graphics.checked_add(0x74)?)?.min(65536) {
        return None;
    }
    let province = ptr(ptr(graphics, 0x68)?, index as usize * 8)?;
    if read::<usize>(province)? != base + PROVINCE_TABLE {
        return None;
    }
    slot_pose(province, unit)
}

// The renderer hashes its chosen state at 1a0589c. Prefer that state
// over orders, which can include a queued move while still standing.
const fn state(name: &[u8]) -> u32 {
    let mut h = 0x811c9dc5u32;
    let mut i = 0;
    while i < name.len() {
        h = (h ^ name[i] as u32).wrapping_mul(0x1000193);
        i += 1;
    }
    h
}
fn activity(instance: usize, unit: usize) -> Option<usize> {
    const IDLE: u32 = state(b"idle");
    const MOVE: u32 = state(b"move");
    const RETREAT: u32 = state(b"retreat");
    const ATTACK: u32 = state(b"attack");
    const DEFEND: u32 = state(b"defend");
    const SUPPORT: u32 = state(b"support_attack");
    Some(match ptr(instance, 0x48).and_then(read::<u32>) {
        Some(IDLE) => 0,
        Some(MOVE | RETREAT) => 1,
        Some(ATTACK | DEFEND | SUPPORT) => 2,
        _ if read::<i32>(unit.checked_add(0x18c)?)? > 0 => 2,
        _ if read::<i32>(unit.checked_add(0x1cc)?)? > 0
            || read::<i32>(ptr(unit, 0x258)?.checked_add(0x14)?)? > 0 =>
        {
            1
        }
        _ => 0,
    })
}
fn slot_pose(province: usize, unit: usize) -> Option<Pose> {
    let mask = read::<u64>(province.checked_add(0xd30)?)? & ((1 << SLOTS) - 1);
    let mut slots = mask;
    while slots != 0 {
        let n = slots.trailing_zeros() as usize;
        slots &= slots - 1;
        if ptr(province, 0x20 + n * 0x50) != Some(unit) {
            continue;
        }
        let instance = ptr(province, 0xc00 + n * 8)?;
        let matrix = read::<Mat>(instance)?;
        let activity = activity(instance, unit)?;
        return Some(Pose { matrix, activity });
    }
    None
}

// The engine uses atan2(dz,dx) + pi/2 and rotates around Y by its
// negative. Local +X is the side, local +Z points behind the model.
fn offset(mut m: Mat, r: &Rule, width: f32, height: f32) -> Option<Mat> {
    for row in &mut m.0[..3] {
        let len = (row[0] * row[0] + row[1] * row[1] + row[2] * row[2]).sqrt();
        if !(len > 0. && len.is_finite()) {
            return None;
        }
        for v in row.iter_mut() {
            *v /= len
        }
    }
    for k in [0, 2] {
        m.0[3][k] += m.0[0][k] * r.side + m.0[2][k] * r.behind
    }
    m.0[3][0] = m.0[3][0].rem_euclid(width);
    for row in &mut m.0[..3] {
        for v in row {
            *v *= r.scale
        }
    }
    (m.0.iter().flatten().all(|v| v.is_finite())
        && (0. ..height).contains(&m.0[3][2])
        && m.0[3][3] == 1.)
        .then_some(m)
}
fn distance([x, y, z, _]: [f32; 4], eye: [f32; 3], width: f32) -> f32 {
    let dx = (x - eye[0] + width * 0.5).rem_euclid(width) - width * 0.5;
    dx * dx + (y - eye[1]).powi(2) + (z - eye[2]).powi(2)
}
#[derive(Default)]
struct Nearest {
    heap: BinaryHeap<(u32, Key)>,
    poses: BTreeMap<Key, Pose>,
}
impl Nearest {
    fn add(&mut self, key: Key, pose: Pose, d: f32) {
        if !d.is_finite() || self.poses.contains_key(&key) {
            return;
        }
        let item = (d.to_bits(), key);
        if self.heap.len() == LIMIT {
            if self.heap.peek().is_some_and(|last| *last <= item) {
                return;
            }
            if let Some((_, old)) = self.heap.pop() {
                self.poses.remove(&old);
            }
        }
        self.heap.push(item);
        self.poses.insert(key, pose);
    }
}

// Match the scripted map entity factory and destructor. No campaign object,
// saved id, or pointer into a division survives the frame.
struct Model {
    instance: usize,
    activity: usize,
    last: Option<Mat>,
}
impl Model {
    fn new(base: usize, db: usize, rule: &Rule) -> Option<Self> {
        type Lookup = unsafe extern "system" fn(usize, *const i8) -> usize;
        type Create = unsafe extern "system" fn(usize, i32, i32, i32) -> usize;
        unsafe {
            let lookup = std::mem::transmute::<usize, Lookup>(base + PLACES[1].rva);
            let create = std::mem::transmute::<usize, Create>(base + PLACES[2].rva);
            let template = lookup(db, rule.entity.as_ptr());
            if template == 0 {
                return None;
            }
            let instance = create(template, 7, 6, 0);
            (instance != 0).then_some(Self {
                instance,
                activity: usize::MAX,
                last: None,
            })
        }
    }
    fn draw(&mut self, base: usize, native: &scene_object::Native, rule: &Rule, pose: Pose) {
        type Play = unsafe extern "system" fn(usize, *const i8, usize);
        if self.last == Some(pose.matrix) && self.activity == pose.activity {
            return;
        }
        let mut m = pose.matrix;
        let [x, _, z, _] = m.0[3];
        m.0[3][1] = native.ground(x, z);
        if !m.0[3][1].is_finite() {
            return;
        }
        unsafe {
            native.transform(self.instance, &m);
            self.last = Some(pose.matrix);
            if self.activity != pose.activity {
                let play = std::mem::transmute::<usize, Play>(base + PLACES[4].rva);
                play(self.instance, rule.clip[pose.activity].as_ptr(), 0);
                self.activity = pose.activity;
            }
        }
    }
    fn destroy(self, base: usize) {
        type Destroy = unsafe extern "system" fn(usize);
        type Free = unsafe extern "system" fn(usize, usize);
        unsafe {
            std::mem::transmute::<usize, Destroy>(base + PLACES[5].rva)(self.instance);
            std::mem::transmute::<usize, Free>(base + PLACES[6].rva)(self.instance, 0x110);
        }
    }
}
struct Cast {
    world: Option<hour::Campaign>,
    models: BTreeMap<Key, Model>,
}
impl Cast {
    fn retire(&mut self, keep: impl Fn(Key) -> bool, mut release: impl FnMut(Model)) {
        for (_, m) in self.models.extract_if(.., |&k, _| !keep(k)) {
            release(m)
        }
    }
    fn reset(&mut self, base: usize) {
        self.retire(|_| false, |m| m.destroy(base));
        self.world = None;
    }
}
pub(crate) fn clear() {
    let base = BASE.load(SeqCst);
    if base != 0
        && let Ok(mut cast) = LIVE.try_lock()
    {
        cast.reset(base)
    }
}
fn visible(host: Host, screen: usize) -> Option<(View, [f32; 3], usize)> {
    let view = host.view()?;
    if view.screen != screen || hour::paint_campaign() != Some((view.campaign, true)) {
        return None;
    }
    let eye = read::<[f32; 3]>(view.camera + EYE)?;
    let cutoff = read::<f32>(host.base + 0x36f0ed8)?;
    if !eye.iter().all(|n| n.is_finite())
        || !(0. ..cutoff).contains(&read::<f32>(view.camera + 0x194)?)
        || read::<i32>(screen + 0x590)? > read::<i32>(host.base + 0x36f0e58)?
    {
        return None;
    }
    Some((view, eye, ptr(host.base, DATABASE)?))
}
pub(super) fn frame(screen: usize) {
    let base = BASE.load(SeqCst);
    if base == 0 || hour::running() || hour::loading() {
        return;
    }
    let Ok(mut cast) = LIVE.try_lock() else {
        return;
    };
    let Ok(rules) = RULES.try_lock() else { return };
    if rules.is_empty() || !division_mark::enabled() {
        cast.reset(base);
        return;
    }
    let Some(host) = HOST.try_lock().ok().and_then(|h| *h) else {
        return;
    };
    let Some((view, eye, db)) = visible(host, screen) else {
        cast.reset(base);
        return;
    };
    if cast.world != Some(view.campaign) {
        cast.reset(base);
        cast.world = Some(view.campaign)
    }
    let Some(resolve) = division_mark::resolver() else {
        cast.reset(base);
        return;
    };
    let mut nearest = Nearest::default();
    let width = view.width as f32;
    for flag in flags::global(base, &host.build) {
        let Some((mark, id)) = division_mark::parts(&flag.name) else {
            continue;
        };
        let mut matching = rules
            .iter()
            .enumerate()
            .filter(|(_, r)| r.mark == mark)
            .peekable();
        if matching.peek().is_none() {
            continue;
        }
        let Some(pose) = resolve(id).and_then(|unit| drawn(base, unit)) else {
            continue;
        };
        for (i, rule) in matching {
            if let Some(matrix) = offset(pose.matrix, rule, width, view.height as f32) {
                nearest.add(
                    (id, i),
                    Pose { matrix, ..pose },
                    distance(matrix.0[3], eye, width),
                );
            }
        }
    }
    cast.retire(|k| nearest.poses.contains_key(&k), |m| m.destroy(base));
    if nearest.poses.is_empty() {
        return;
    }
    let Ok(native) = scene_object::checked(&host, view) else {
        cast.reset(base);
        return;
    };
    for (_, key) in nearest.heap.into_sorted_vec() {
        let rule = &rules[key.1];
        let model = match cast.models.entry(key) {
            std::collections::btree_map::Entry::Occupied(e) => e.into_mut(),
            std::collections::btree_map::Entry::Vacant(e) => {
                let Some(m) = Model::new(base, db, rule) else {
                    continue;
                };
                e.insert(m)
            }
        };
        model.draw(base, &native, rule, nearest.poses[&key]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LINE: &str = "escort cavalry_2_entity 3 2 0.5 idle move attack";
    const M: Mat = Mat([
        [2., 0., 0., 0.],
        [0., 2., 0., 0.],
        [0., 0., 2., 0.],
        [10., 4., 11., 1.],
    ]);
    #[test]
    fn file_and_limits() {
        let rows = parse(&format!("\u{feff}# example\r\n{LINE} # horse\n{LINE}")).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].clip[2].as_bytes(), b"attack");
        for bad in ["Bad", &"a".repeat(65)] {
            assert!(parse(&LINE.replace("escort", bad)).is_err())
        }
        for bad in ["NaN", "-1", "0", "inf"] {
            assert!(parse(&LINE.replace("0.5", bad)).is_err())
        }
        assert_eq!(
            parse(&format!("{LINE}\n# skip\n{LINE} extra")).err(),
            Some(3)
        );
        assert!(parse("escort horse 3 2 1 idle move").is_err());
    }
    #[test]
    fn side_and_trail_turn_and_wrap() {
        let r = parse(LINE).unwrap().remove(0);
        let a = offset(M, &r, 100., 100.).unwrap();
        assert_eq!(a.0[3], [13., 4., 13., 1.]);
        assert_eq!(a.0[0][0], 0.5);
        let mut m = M;
        m.0[0] = [0., 0., 2., 0.];
        m.0[2] = [-2., 0., 0., 0.];
        assert_eq!(offset(m, &r, 100., 100.).unwrap().0[3], [8., 4., 14., 1.]);
        m.0[3][0] = 1.;
        assert_eq!(offset(m, &r, 100., 100.).unwrap().0[3][0], 99.);
        m.0[2] = [0.; 4];
        assert!(offset(m, &r, 100., 100.).is_none());
    }
    #[test]
    fn nearest_64_across_seam_and_ties() {
        let mut n = Nearest::default();
        for i in (0..100).rev() {
            let d = distance([i as f32, 0., 0., 1.], [0.; 3], 100.);
            n.add(
                ([1, i], 0),
                Pose {
                    matrix: M,
                    activity: 0,
                },
                d,
            );
        }
        assert_eq!(n.heap.len(), 64);
        assert_eq!(n.poses.len(), 64);
        for i in 0..100 {
            assert_eq!(n.poses.contains_key(&([1, i], 0)), i <= 32 || i >= 69);
        }
    }
    #[test]
    fn end_of_unit_and_activity() {
        let mut p = [0usize; 0xd38 / 8];
        let mut instance = [0usize; 10];
        let owner = 100;
        let slot = 37;
        p[0xd30 / 8] = 1 << slot;
        p[(0x20 + slot * 0x50) / 8] = owner;
        p[0xc00 / 8 + slot] = instance.as_ptr() as usize;
        let at = p.as_ptr() as usize;
        for (name, expected) in [("move", 1), ("defend", 2), ("idle", 0)] {
            let hash = state(name.as_bytes());
            instance[9] = &hash as *const u32 as usize;
            assert_eq!(slot_pose(at, owner).unwrap().activity, expected);
        }
        assert!(slot_pose(at, owner + 1).is_none());
        p[0xc00 / 8 + slot] = 0;
        assert!(slot_pose(at, owner).is_none());
        p[0xc00 / 8 + slot] = instance.as_ptr() as usize;
        p[0xd30 / 8] = 0;
        assert!(slot_pose(p.as_ptr() as usize, owner).is_none());
        let mut cast = Cast {
            world: None,
            models: BTreeMap::new(),
        };
        for i in 1..=2 {
            cast.models.insert(
                ([1, i], 0),
                Model {
                    instance: i as usize,
                    activity: 0,
                    last: None,
                },
            );
        }
        let mut gone = vec![];
        for _ in 0..2 {
            cast.retire(|k| k.0[1] == 2, |m| gone.push(m.instance));
        }
        assert_eq!(gone, [1]);
        assert_eq!(cast.models.len(), 1);
    }
    #[test]
    fn sample_cost() {
        let mut p = [0usize; 0xd38 / 8];
        let mut instance = [0usize; 10];
        let hash = state(b"move");
        instance[9] = &hash as *const u32 as usize;
        p[0xd30 / 8] = 1;
        // The entire read path from a resolved division to its rendered matrix.
        let province = [0u32; 0xa8 / 4];
        let mut unit = [0usize; 0x1b8 / 8];
        unit[0x1b0 / 8] = province.as_ptr() as usize;
        let owner = unit.as_ptr() as usize;
        let table = [p.as_ptr() as usize];
        let mut graphics = [0usize; 0x78 / 8];
        graphics[0x68 / 8] = table.as_ptr() as usize;
        graphics[0x70 / 8] = 1 << 32;
        let root = graphics.as_ptr() as usize;
        let base = (&root as *const usize as usize) - GRAPHICS;
        p[0] = base + PROVINCE_TABLE;
        p[0x20 / 8] = owner;
        p[0xc00 / 8] = instance.as_ptr() as usize;
        for (pair, values) in instance[..8]
            .iter_mut()
            .zip(M.0.as_flattened().chunks_exact(2))
        {
            *pair = values[0].to_bits() as usize | ((values[1].to_bits() as usize) << 32);
        }
        std::hint::black_box((&p, &instance, &graphics, &unit, &root));
        assert_eq!(drawn(base, owner).unwrap().matrix, M);
        let rule = parse(LINE).unwrap().remove(0);
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let mut n = Nearest::default();
            for i in (1..=100).rev() {
                let mut pose = drawn(base, owner).unwrap();
                pose.matrix = offset(pose.matrix, &rule, 512., 256.).unwrap();
                pose.matrix.0[3][0] += i as f32;
                n.add(([1, i], 0), pose, distance(pose.matrix.0[3], [0.; 3], 512.));
            }
            assert_eq!(n.poses.len(), 64);
        }
        eprintln!(
            "100 resolved division poses, offsets and nearest selection per frame: {:?}",
            start.elapsed() / 100
        );
    }
}
