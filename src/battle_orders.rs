//! Orders into running land battles, given by a country flag and carried out once:
//!
//! - `hse_battle_retreat`: the fighting divisions of this country lose all organisation.
//!   The game resolves combat. An attacker can stop attacking without leaving its province.
//! - `hse_battle_win`: the divisions that fight against them lose all organisation
//! - `hse_battle_strength`, value in percent: added to the strength of its fighting divisions
//! - `hse_battle_organisation`, value in percent: added to their organisation
//!
//! A percent is taken of the division's own maximum, and may be negative. After the hour the module
//! only changes numbers in divisions: it calls nothing of the game except the clearing of the flag,
//! and it adds or removes no unit and no battle.

use crate::build_table::{Build, Code, code};
use crate::flags;
use crate::hour::{self, stands};
use crate::log;
use crate::memory::{self, read};
use std::collections::HashSet;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

/// Lines in the log. A mod may give an order every hour.
const MOST_LOGGED: u32 = 40;
static LOGGED: AtomicU32 = AtomicU32::new(0);

#[derive(Clone, Copy, Debug)]
pub struct Places {
    pub sha256: &'static str,
    /// Function tables of a land division and of a land battle, each with one entry to know them by.
    pub army_table: usize,
    pub army_slot: usize,
    pub army_entry: Code,
    pub battle_table: usize,
    pub battle_slot: usize,
    pub battle_entry: Code,
    /// Code of the game that names the offsets below.
    pub proofs: &'static [Code],
    pub countries: usize,
    pub country_count: usize,
    pub country_flags: usize,
    pub country_divisions: usize,
    pub country_division_count: usize,
    pub division_owner: usize,
    pub division_battles: usize,
    pub division_battle_count: usize,
    pub division_stats: usize,
    pub stats_organisation: usize,
    pub stats_strength: usize,
    pub strength: usize,
    pub organisation: usize,
    pub sides: [usize; 2],
    pub side_divisions: usize,
    pub side_division_count: usize,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    army_table: 0x2b21890,
    army_slot: 39,
    army_entry: code(0x199850, 0xe0a1_b562_69d0_69b3),
    battle_table: 0x2b26a70,
    battle_slot: 24,
    battle_entry: code(0x23c980, 0x7dbf_ed54_3aba_e338),
    proofs: &[
        code(0x68677a, 0x03c0_ef75_e2d1_b39c),
        code(0x10b4e13, 0xc6df_3871_0455_23e7),
        code(0x11fe53e, 0xbe73_6c48_facc_0ade),
        code(0x1211f4b, 0x25c9_96da_8b4a_5189),
        code(0x2228ad, 0x04aa_2ea1_4f58_8838),
        code(0x198d40, 0x74cf_9923_b7b8_4b5b),
        code(0x198d70, 0xdc07_56fc_1ff0_2c83),
        code(0x198dd0, 0x661d_e0cf_9b18_0ed1),
        code(0x198da0, 0x4dff_e267_0d59_f0c9),
        code(0x222878, 0xec53_047e_d097_eb8c),
        code(0x222891, 0x89cd_6d51_0a50_1138),
        code(0x2228a1, 0x3d2f_ebbd_0d64_0a0c),
    ],
    countries: 0x2d0,
    country_count: 0x2dc,
    country_flags: 0x230,
    country_divisions: 0x268,
    country_division_count: 0x274,
    division_owner: 0x19c,
    division_battles: 0x180,
    division_battle_count: 0x18c,
    division_stats: 0x138,
    stats_organisation: 0x280,
    stats_strength: 0x288,
    strength: 0x3e0,
    organisation: 0x3e8,
    sides: [0x28, 0x30],
    side_divisions: 0x20,
    side_division_count: 0x2c,
}];

static STATE: Mutex<Option<Places>> = Mutex::new(None);

#[derive(Default)]
struct Order {
    strength: i16,
    organisation: i16,
    retreat: bool,
    win: bool,
}

fn places(build: &Build) -> Option<&'static Places> {
    PLACES.iter().find(|places| places.sha256 == build.sha256)
}

pub fn check_at(base: usize, places: &Places) -> Result<(), String> {
    for (what, table, slot, entry) in [
        ("division", places.army_table, places.army_slot, &places.army_entry),
        ("battle", places.battle_table, places.battle_slot, &places.battle_entry),
    ] {
        let found = read::<usize>(base + table + 8 * slot);
        if found != Some(base + entry.rva) || !stands(base, entry) {
            return Err(format!("the game's {what} is not as expected"));
        }
    }
    if let Some(proof) = places.proofs.iter().find(|proof| !stands(base, proof)) {
        return Err(format!("the game's code at {:#x} is not as expected", proof.rva));
    }
    Ok(())
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    check_at(base, places(build).ok_or("this game version is not known")?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = places(build).ok_or("this game version is not known")?;
    unsafe { install_at(base, places) }
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    check_at(base, places)?;
    *STATE.lock().map_err(|_| "internal lock")? = Some(*places);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    if let Ok(mut state) = STATE.lock() {
        *state = None;
    }
}

/// The pointers of one of the game's lists. A list that does not look like one is empty.
fn list(owner: usize, data: usize, count: usize) -> Vec<usize> {
    let count = read::<i32>(owner + count).filter(|count| (1..=20_000).contains(count));
    let data = read::<usize>(owner + data).filter(|&data| data != 0);
    let (Some(count), Some(data)) = (count, data) else { return Vec::new() };
    let mut entries = vec![0usize; count as usize];
    if !memory::read_into(data, &mut entries) {
        entries.clear();
    }
    entries.retain(|&entry| entry != 0);
    entries
}

struct Game<'a> {
    base: usize,
    places: &'a Places,
}

impl Game<'_> {
    /// The land divisions of a country.
    fn divisions(&self, country: usize) -> Vec<usize> {
        let p = self.places;
        let mut all = list(country, p.country_divisions, p.country_division_count);
        all.retain(|&unit| read::<usize>(unit) == Some(self.base + p.army_table));
        all
    }

    /// The land battles this division is in.
    fn battles(&self, division: usize) -> Vec<usize> {
        let p = self.places;
        let mut all = list(division, p.division_battles, p.division_battle_count);
        all.retain(|&battle| read::<usize>(battle) == Some(self.base + p.battle_table));
        all
    }

    fn owner(&self, division: usize) -> i32 {
        read(division + self.places.division_owner).unwrap_or(0)
    }

    /// Adds `percent` of the maximum to a value of the division, which stays from `least` to the
    /// maximum.
    fn add(&self, division: usize, field: usize, maximum: usize, percent: i64, least: i64) {
        let stats = read::<usize>(division + self.places.division_stats).unwrap_or(0);
        let max = read::<i64>(stats + maximum).filter(|&max| stats != 0 && max > least);
        let (Some(max), Some(now)) = (max, read::<i64>(division + field)) else { return };
        let new = now.saturating_add(max.saturating_mul(percent) / 100).clamp(least, max);
        if memory::writable(division + field, size_of::<i64>()) {
            unsafe { ((division + field) as *mut i64).write_unaligned(new) };
        }
    }

    /// Takes all organisation. The division was just read, so the place is there.
    fn tire(&self, division: usize) {
        let field = division + self.places.organisation;
        if memory::writable(field, size_of::<i64>()) {
            unsafe { (field as *mut i64).write_unaligned(0) };
        }
    }

    /// Every battle of these divisions with the countries that stand on the other side.
    fn enemies(&self, divisions: &[usize]) -> HashSet<(usize, i32)> {
        let p = self.places;
        let mut enemies = HashSet::new();
        for &division in divisions {
            for battle in self.battles(division) {
                let sides = p.sides.map(|side| {
                    let side = read::<usize>(battle + side).unwrap_or(0);
                    list(side, p.side_divisions, p.side_division_count)
                });
                let Some(own) = sides.iter().position(|side| side.contains(&division)) else {
                    continue;
                };
                enemies.extend(sides[1 - own].iter().map(|&other| (battle, self.owner(other))));
            }
        }
        enemies
    }
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let Some(places) = STATE.lock().ok().and_then(|state| *state) else { return };
    if !single_player {
        return;
    }
    let world = Game { base, places: &places };
    let Some(game) = read::<usize>(base + build.game_state).filter(|&game| game != 0) else {
        return;
    };
    let countries = list(game, places.countries, places.country_count);
    let mut enemies = HashSet::new();
    let mut retreating = Vec::new();
    for &country in &countries {
        let store = read::<usize>(country + places.country_flags).unwrap_or(0);
        let mut order = Order::default();
        let mut tokens = Vec::new();
        for flag in flags::ours(base, build, store) {
            match &*flag.name {
                "hse_battle_strength" => order.strength = flag.value,
                "hse_battle_organisation" => order.organisation = flag.value,
                "hse_battle_retreat" => order.retreat = true,
                "hse_battle_win" => order.win = true,
                _ => continue,
            }
            tokens.push(flag.token);
        }
        if tokens.is_empty() {
            continue;
        }
        let mut fighting = world.divisions(country);
        fighting.retain(|&division| !world.battles(division).is_empty());
        for &division in &fighting {
            if order.strength != 0 {
                // Never down to nothing: the game removes such a division by its own rules only.
                let percent = order.strength.into();
                world.add(division, places.strength, places.stats_strength, percent, 1);
            }
            if order.organisation != 0 {
                let percent = order.organisation.into();
                world.add(division, places.organisation, places.stats_organisation, percent, 0);
            }
        }
        // Two mods may give opposite commands in one hour. Consume both
        // without breaking the organisation of both sides of the battle.
        if order.win && order.retreat {
            order.win = false;
            order.retreat = false;
            log::line("battles: conflicting win and retreat flags ignored");
        }
        if order.win {
            enemies.extend(world.enemies(&fighting));
        }
        let report = LOGGED.fetch_add(1, Ordering::SeqCst) < MOST_LOGGED;
        if order.retreat {
            retreating.push((fighting, report));
        } else if report {
            log::line(&format!("battles: order for {} fighting divisions", fighting.len()));
        }
        for token in tokens {
            unsafe { flags::clear(base, build, store, token) };
        }
    }
    // Over all countries, so that the enemy's reserves are found too.
    if !enemies.is_empty() {
        for &country in &countries {
            for division in world.divisions(country) {
                let owner = world.owner(division);
                if world.battles(division).iter().any(|&b| enemies.contains(&(b, owner))) {
                    world.tire(division);
                }
            }
        }
    }
    for (fighting, report) in retreating {
        let mut changed = 0;
        let mut zero = 0;
        for &division in &fighting {
            let field = division + places.organisation;
            let had_org = report && read::<i64>(field).is_some_and(|org| org > 0);
            world.tire(division);
            if report && read::<i64>(field) == Some(0) {
                zero += 1;
                if had_org {
                    changed += 1;
                }
            }
        }
        if report {
            log::line(&format!(
                "battles: order for {} fighting divisions, hse_battle_retreat: \
                 {changed} dropped to zero organisation, {zero} at zero",
                fighting.len()
            ));
        }
    }
}
