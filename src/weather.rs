//! State orders for the two weather tables. The game has already joined its
//! weather workers when it calls our hourly subscribers.
use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::{flags, hour, log, world};
use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

pub const TRIGGER: &str = "hse_feature_state_weather";
const FIELDS: [&str; 4] = [
    "hse_weather_temperature",
    "hse_weather_snow",
    "hse_weather_rain",
    "hse_weather_sky",
];
const AMOUNTS: [usize; 3] = [0x118, 0x40, 0x38];
const PHENOMENA: [usize; 5] = [0x108, 0x110, 0x118, 0x120, 0x128];
const REGION: Code = code(0xbe2d90, 0x2f1f_87e2_65d7_5efe);
const PROVINCE: Code = code(0xbe0f90, 0x48fa_c62f_1302_7b4a);
const TEXTURE: Code = code(0xbdf650, 0x6213_4db8_9519_a9f8);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static WEATHER: Mutex<Option<Weather>> = Mutex::new(None);

fn compatible(base: usize) -> bool {
    [
        REGION,
        PROVINCE,
        TEXTURE,
        code(0x74ce6e, 0xc963_cd49_d500_79c0), // hourly manager
        code(0xbd7840, 0x0b42_9272_c0bb_1cad),
        code(0x1714ef5, 0x67da_59c5_bcbf_bae6), // province temperature trigger
        code(0x2ce0e0, 0x76fb_9cb8_fb4b_3c31),  // strategic region index
        code(0x2ce3ec, 0x23b6_82cb_9bac_fd97),  // region expiry and modifiers
        code(0xbe4615, 0x443b_2c0c_b888_e69a),  // serial temperature commit
        code(0x2cf79e, 0xbd32_4f14_3183_79dd),  // snow depth
        code(0xbd7420, 0x35e3_184e_6335_4264),  // texture update
        code(0xbe0530, 0xfaf2_02dc_baeb_b4f7),  // rain accumulation
        code(0xbe18e0, 0xeb32_3aac_4a23_4caf),  // game hour comparison
    ]
    .iter()
    .all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c))
}

/// # Safety
/// Called once on the selected build, before play.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if build.game_state != 0x36f4680 || build.map.province_id != 0xa4 || !compatible(base) {
        return Err("unrecognised weather manager or record layout".into());
    }
    ACTIVE.store(true, SeqCst);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As for install. The world may already have been destroyed.
pub unsafe fn uninstall() {
    ACTIVE.store(false, SeqCst);
    forget();
}

fn forget() {
    if let Ok(mut slot) = WEATHER.lock() {
        *slot = None;
    }
}

fn requests(base: usize, build: &Build, state: usize) -> (usize, Vec<flags::Flag>) {
    let store = read::<usize>(state + build.map.state_flags).unwrap_or_default();
    let mut list = flags::ours(base, build, store);
    list.retain(|f| FIELDS.contains(&f.name.as_ref()));
    (store, list)
}

// A saved order must not start a storm again. Only the private save
// reconciliation calls this, after the game's flag stores are ready.
pub(crate) fn loaded(base: usize, build: &Build) {
    forget();
    if ACTIVE.load(SeqCst) {
        for (_, state) in world::states(base, build) {
            let (store, list) = requests(base, build, state);
            for f in list {
                unsafe { flags::clear(base, build, store, f.token) };
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Table {
    start: usize,
    count: i32,
    stride: usize,
}

impl Table {
    fn new(header: usize, stride: usize) -> Option<Self> {
        let start = read::<usize>(header).filter(|p| *p != 0 && p.is_multiple_of(8))?;
        let count = read::<i32>(header + 12).filter(|n| (1..=200_000).contains(n))?;
        start.checked_add(count as usize * stride)?;
        Some(Self {
            start,
            count,
            stride,
        })
    }

    fn record(self, id: i32) -> Option<usize> {
        if !(1..self.count).contains(&id) {
            return None;
        }
        let p = self.start + id as usize * self.stride;
        (memory::writable(p, self.stride) && read::<i32>(p + 8) == Some(id)).then_some(p)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Layout {
    manager: usize,
    provinces: Table,
    regions: Table,
}

impl Layout {
    fn current(game: usize) -> Option<Self> {
        let manager = read::<usize>(game.checked_add(0x618)?).filter(|p| *p != 0)?;
        manager.checked_add(0x349)?;
        Some(Self {
            manager,
            provinces: Table::new(manager + 0x10, 0x180)?,
            regions: Table::new(manager + 0x40, 0x148)?,
        })
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq, Debug)]
struct Request {
    amount: [Option<i64>; 3],
    sky: Option<u8>,
}

impl Request {
    fn parse(list: &[flags::Flag], snow: i64, rain: i64) -> Self {
        let field = |i: usize| {
            list.iter()
                .find(|f| f.name.as_ref() == FIELDS[i])
                .map(|f| f.value)
        };
        let percent = |i, max: i64| {
            let n = field(i).filter(|n| (0..=100).contains(n))?;
            (max > 0).then_some((max as i128 * i128::from(n) / 100) as i64)
        };
        Self {
            amount: [
                field(0)
                    .filter(|v| (-90..=60).contains(v))
                    .map(|v| i64::from(v) * 100_000),
                percent(1, snow),
                percent(2, rain),
            ],
            sky: field(3).filter(|n| (1..=6).contains(n)).map(|n| n as u8),
        }
    }
}

#[derive(Default)]
struct Plan {
    local: BTreeMap<i32, [Option<i64>; 3]>,
    // None here is a conflict. Two neighbours must agree or leave it to the game.
    regional: BTreeMap<i32, Option<u8>>,
}

impl Plan {
    fn add(&mut self, province: i32, region: Option<i32>, request: Request) {
        if request.amount != [None; 3] {
            self.local.insert(province, request.amount);
        }
        if let (Some(id), Some(sky)) = (region, request.sky) {
            self.regional
                .entry(id)
                .and_modify(|prior| {
                    if *prior != Some(sky) {
                        *prior = None
                    }
                })
                .or_insert(Some(sky));
        }
    }

    fn read(base: usize, build: &Build, layout: Layout) -> Self {
        let snow = read::<i64>(layout.manager + 0x1f8).unwrap_or_default();
        let rain = read::<i64>(layout.manager + 0x1a8).unwrap_or_default();
        let mut plan = Plan::default();
        for (_, state) in world::states(base, build) {
            let (_, flags) = requests(base, build, state);
            if flags.is_empty() {
                continue;
            }
            let request = Request::parse(&flags, snow, rain);
            if request == Request::default() {
                continue;
            }
            for p in world::provinces(build, state) {
                let id = world::province_id(build, p);
                if !(1..layout.provinces.count).contains(&id) {
                    continue;
                }
                let region = request.sky.and_then(|_| {
                    let ptr = read::<usize>(p.checked_add(0xc8)?).filter(|r| *r != 0)?;
                    read::<i32>(ptr.checked_add(0x58)?)
                });
                plan.add(id, region, request);
            }
        }
        plan
    }
}

// Store values by ID. If stock simulation advanced under an override, its
// latest value supersedes our old baseline, even on the hour of expiry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held<T> {
    original: T,
    shown: T,
}

fn adjust<T: Copy + Eq>(held: &mut Option<Held<T>>, current: T, wanted: Option<T>) -> T {
    let original = held
        .take()
        .filter(|h| h.shown == current)
        .map_or(current, |h| h.original);
    if let Some(shown) = wanted {
        *held = Some(Held { original, shown });
        shown
    } else {
        original
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Sky {
    flags: [u8; 5],
    end: i32,
}

impl Sky {
    fn requested(code: u8, now: i32) -> Self {
        Self {
            flags: std::array::from_fn(|i| u8::from(i + 1 == code as usize)),
            // Cover the next native update only. Never change the generator seed.
            end: now.saturating_add(2),
        }
    }

    fn current(p: usize) -> Option<Self> {
        let mut flags = [0; 5];
        for (f, off) in flags.iter_mut().zip(PHENOMENA) {
            *f = read::<u8>(p + off).filter(|v| *v <= 1)?;
        }
        Some(Self {
            flags,
            end: read(p + 0x144)?,
        })
    }
}

type Local = [Option<Held<i64>>; 3];
struct Weather {
    campaign: hour::Campaign,
    layout: Layout,
    local: BTreeMap<i32, Local>,
    regional: BTreeMap<i32, Held<Sky>>,
}

struct Native {
    region: unsafe extern "system" fn(usize),
    province: unsafe extern "system" fn(usize, usize, u8),
    texture: unsafe extern "system" fn(usize, usize, u8),
}

impl Native {
    fn province(
        &self,
        layout: Layout,
        id: i32,
        mut held: Local,
        wanted: [Option<i64>; 3],
    ) -> Option<Local> {
        let p = layout.provinces.record(id)?;
        if read::<u8>(p + 0x28) != Some(1) {
            return None;
        }
        let mode = read::<u8>(layout.manager + 0x348)?;
        let mut changed = false;
        for ((h, off), target) in held.iter_mut().zip(AMOUNTS).zip(wanted) {
            if h.is_none() && target.is_none() {
                continue;
            }
            let Some(current) = read::<i64>(p + off) else {
                continue;
            };
            let next = adjust(h, current, target);
            if current != next {
                // Table::record checked this whole record and its province ID.
                unsafe { ((p + off) as *mut i64).write_unaligned(next) };
                changed = true;
            }
        }
        if changed {
            unsafe {
                (self.province)(p, layout.manager, 1);
                (self.texture)(layout.manager, p, mode);
            }
        }
        (held != [None; 3]).then_some(held)
    }

    fn region(
        &self,
        layout: Layout,
        id: i32,
        mut held: Option<Held<Sky>>,
        wanted: Option<Sky>,
    ) -> Option<Held<Sky>> {
        let p = layout.regions.record(id)?;
        let current = Sky::current(p)?;
        let next = adjust(&mut held, current, wanted);
        if current != next {
            // The sixth slot (Arctic water) and the region mean stay untouched.
            unsafe {
                for (off, value) in PHENOMENA.into_iter().zip(next.flags) {
                    ((p + off) as *mut u8).write(value);
                }
                ((p + 0x144) as *mut i32).write_unaligned(next.end);
                if current.flags != next.flags {
                    (self.region)(p)
                }
            }
        }
        held
    }
}

impl Weather {
    fn apply(&mut self, mut plan: Plan, now: i32, native: &Native) {
        let mut local = std::mem::take(&mut self.local);
        let mut regional = std::mem::take(&mut self.regional);
        for &id in local.keys() {
            plan.local.entry(id).or_default();
        }
        for &id in regional.keys() {
            plan.regional.entry(id).or_default();
        }
        for (id, value) in plan.regional {
            let wanted = value.map(|code| Sky::requested(code, now));
            if let Some(h) = native.region(self.layout, id, regional.remove(&id), wanted) {
                self.regional.insert(id, h);
            }
        }
        for (id, values) in plan.local {
            let held = local.remove(&id).unwrap_or_default();
            if let Some(h) = native.province(self.layout, id, held, values) {
                self.local.insert(id, h);
            }
        }
    }
}

unsafe fn after_hour(base: usize, build: &Build, single: bool) {
    if !single || !ACTIVE.load(SeqCst) {
        forget();
        return;
    }
    let Some((campaign, true)) = hour::paint_campaign() else {
        return;
    };
    let game = world::game(base, build);
    let Some(layout) = Layout::current(game) else {
        return;
    };
    let Some(now) = read::<i32>(game + 0x41c) else {
        return;
    };
    let plan = Plan::read(base, build, layout);
    let mut state = WEATHER
        .lock()
        .ok()
        .and_then(|mut slot| slot.take())
        .filter(|s| s.campaign == campaign && s.layout == layout)
        .unwrap_or_else(|| Weather {
            campaign,
            layout,
            local: BTreeMap::new(),
            regional: BTreeMap::new(),
        });
    if plan.local.is_empty()
        && plan.regional.is_empty()
        && state.local.is_empty()
        && state.regional.is_empty()
    {
        return;
    }
    if hour::paint_campaign() != Some((campaign, true))
        || Layout::current(game) != Some(layout)
        || !compatible(base)
    {
        return;
    }
    let native = unsafe {
        Native {
            region: std::mem::transmute::<usize, unsafe extern "system" fn(usize)>(
                base + REGION.rva,
            ),
            province: std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize, u8)>(
                base + PROVINCE.rva,
            ),
            texture: std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize, u8)>(
                base + TEXTURE.rva,
            ),
        }
    };
    let was = (state.local.len(), state.regional.len());
    state.apply(plan, now, &native);
    let active = (state.local.len(), state.regional.len());
    if active != was {
        log::line(&format!(
            "weather: {} provinces, {} regions",
            active.0, active.1
        ));
    }
    if let Ok(mut slot) = WEATHER.lock() {
        *slot = Some(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    static MODIFIERS: AtomicUsize = AtomicUsize::new(0);
    static TEXTURES: AtomicUsize = AtomicUsize::new(0);
    static SKIES: AtomicUsize = AtomicUsize::new(0);
    unsafe extern "system" fn province(_: usize, _: usize, force: u8) {
        MODIFIERS.fetch_add(force as usize, SeqCst);
    }
    unsafe extern "system" fn texture(_: usize, _: usize, mode: u8) {
        TEXTURES.fetch_add(mode as usize, SeqCst);
    }
    unsafe extern "system" fn region(_: usize) {
        SKIES.fetch_add(1, SeqCst);
    }

    #[test]
    fn two_states_share_the_sky_but_keep_their_own_temperature_and_depth() {
        let flags: Vec<_> = FIELDS
            .iter()
            .zip([-25, 80, 20, 4])
            .enumerate()
            .map(|(i, (&name, value))| flags::Flag {
                token: i as i32,
                name: name.into(),
                value,
            })
            .collect();
        let request = Request::parse(&flags, 250_000, 500_000);
        assert_eq!(
            request.amount,
            [Some(-2_500_000), Some(200_000), Some(100_000)]
        );
        let mut plan = Plan::default();
        plan.add(1, Some(1), request);
        plan.add(
            2,
            Some(1),
            Request {
                sky: Some(4),
                ..Request::default()
            },
        );
        assert_eq!(plan.regional[&1], Some(4));
        assert!(!plan.local.contains_key(&2));
        plan.add(
            3,
            Some(1),
            Request {
                sky: Some(5),
                ..Request::default()
            },
        );
        plan.add(4, Some(1), request);
        assert_eq!(plan.regional[&1], None);
        assert_eq!(plan.local[&1], request.amount);
        assert_eq!(Sky::requested(6, 10).flags, [0; 5]);

        let mut manager = [0u64; 0x350 / 8];
        let mut w = [0u64; 2 * 0x180 / 8];
        let mut r = [0u64; 2 * 0x148 / 8];
        let wi = |off: usize| (0x180 + off) / 8;
        let ri = |off: usize| (0x148 + off) / 8;
        manager[0x348 / 8] = 1;
        w[wi(8)] = 1;
        w[wi(0x28)] = 1;
        w[wi(0x118)] = 800_000;
        w[wi(0x130)] = 1;
        r[ri(8)] = 1;
        r[ri(0x108)] = 1;
        r[ri(0x130)] = 1;
        r[ri(0x138)] = 123_456;
        let layout = Layout {
            manager: manager.as_mut_ptr() as usize,
            provinces: Table {
                start: w.as_mut_ptr() as usize,
                count: 2,
                stride: 0x180,
            },
            regions: Table {
                start: r.as_mut_ptr() as usize,
                count: 2,
                stride: 0x148,
            },
        };
        let api = Native {
            province,
            texture,
            region,
        };
        assert!(api.province(layout, 2, [None; 3], request.amount).is_none());
        let held = api.province(layout, 1, [None; 3], request.amount).unwrap();
        assert_eq!(w[wi(0x118)] as i64, -2_500_000);
        assert_eq!((w[wi(0x40)], w[wi(0x38)]), (200_000, 100_000));
        let blizzard = Sky::requested(4, 100);
        let sky = api.region(layout, 1, None, Some(blizzard));
        let record = layout.regions.record(1).unwrap();
        assert_eq!(
            Sky::current(record),
            Some(Sky {
                flags: [0, 0, 0, 1, 0],
                end: 102
            })
        );
        // A stock temperature update on the hour of expiry must survive.
        w[wi(0x118)] = 300_000;
        assert!(api.province(layout, 1, held, [None; 3]).is_none());
        assert!(api.region(layout, 1, sky, None).is_none());
        assert_eq!(w[wi(0x118)], 300_000);
        assert_eq!((w[wi(0x40)], w[wi(0x38)]), (0, 0));
        assert_eq!(Sky::current(record).unwrap().flags, [1, 0, 0, 0, 0]);
        assert_eq!((w[wi(0x130)], r[ri(0x130)], r[ri(0x138)]), (1, 1, 123_456));
        assert_eq!(
            (
                MODIFIERS.load(SeqCst),
                TEXTURES.load(SeqCst),
                SKIES.load(SeqCst)
            ),
            (2, 2, 2)
        );
    }
}
