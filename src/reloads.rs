//! With `-debug` the game itself watches the folders of its databases and reads a changed one again.
//! Nothing says so on the screen. Here each of its reload functions is timed and reported in the
//! list of faults, with what the game wrote to `error.log` while it read.

use crate::build_table::{Build, Code, code};
use crate::{faults, hour, memory};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::time::Instant;

const SHA256: &str = "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1";
/// The reload function's place in a `CDatabaseReloader` table.
const SLOT: usize = 2;

#[derive(Clone, Copy)]
struct Database {
    /// Its name in the list.
    name: &'static str,
    /// The folder of the game, and of a mod, that it reads.
    folder: &'static str,
    table: usize,
    reload: Code,
}

const fn db(name: &'static str, folder: &'static str, table: usize, function: usize, print: u64) -> Database {
    Database { name, folder, table, reload: code(function, print) }
}

const DATABASES: [Database; 24] = [
    db("scripted_guis", "common/scripted_guis", 0x2c9ccf8, 0x689a00, 0x4733_6132_0435_566b),
    db("scripted_diplomatic_actions", "common/scripted_diplomatic_actions", 0x2c9cd20, 0x6898e0, 0xa827_9b39_09b8_bf26),
    db("decisions", "common/decisions", 0x2c9cd48, 0x689c40, 0xfa95_ad70_3de7_9439),
    db("abilities", "common/abilities", 0x2c9cd70, 0x689b20, 0x6255_e777_4931_4ef4),
    db("scripted_triggers", "common/scripted_triggers", 0x2c9cd98, 0x689580, 0x5975_0258_1085_1bf2),
    db("scripted_effects", "common/scripted_effects", 0x2c9cdc0, 0x689460, 0x3840_3469_00a4_0371),
    db("map_modes", "common/map_modes", 0x2c9cde8, 0x6897c0, 0x33fc_cd40_29da_50a5),
    db("on_actions", "common/on_actions", 0x2c9ce10, 0x6896a0, 0xedd9_8751_0468_9720),
    db("continuous_focus", "common/continuous_focus", 0x2c9ce38, 0x689d60, 0x7665_fb69_2445_1efa),
    db("ideas", "common/ideas", 0x2c9ce60, 0x689fa0, 0x4948_4651_371b_376d),
    db("national_focus", "common/national_focus", 0x2c9ce88, 0x689e80, 0xbbaf_c158_48fe_0e3f),
    db("peace_conference", "common/peace_conference", 0x2c9ceb0, 0x6888d0, 0x7455_aab5_cd4d_f566),
    db("equipment_graphics", "gfx/interface/equipmentdesigner/graphic_db", 0x2c9ced8, 0x6887b0, 0x002a_dcbc_ed6f_86e5),
    db("historical_agencies", "common/intelligence_agencies", 0x2c9cf00, 0x6889f0, 0xb99f_70a4_f206_e4ab),
    db("bop", "common/bop", 0x2c9cf28, 0x688960, 0xdad6_8f69_5c2a_ccb6),
    db("train_gfx", "gfx/train_gfx_database", 0x2c9cf50, 0x688680, 0x02e4_f958_71dd_caa7),
    db("ai_equipment_roles", "common/ai_equipment", 0x2c9cf78, 0x689100, 0xf79b_8232_6691_dabe),
    db("ai_roles", "common/ai_templates", 0x2c9cfa0, 0x688fe0, 0x844a_3439_876c_367d),
    db("ai_strategy", "common/ai_strategy", 0x2c9cfc8, 0x689340, 0xb37c_ce70_a77b_ff0c),
    db("ai_strategy_plans", "common/ai_strategy_plans", 0x2c9cff0, 0x689220, 0x3e5d_5077_c6cd_ad03),
    db("resistance_activity", "common/resistance_activity", 0x2c9d018, 0x688c50, 0xf394_7bdc_18c6_e299),
    db("agency_upgrades", "common/intelligence_agency_upgrades", 0x2c9d040, 0x688b20, 0xeba7_5777_969c_0a44),
    db("occupation_modifiers", "common/resistance_compliance_modifiers", 0x2c9d068, 0x688eb0, 0x281b_0dbd_031a_1a28),
    db("occupation_laws", "common/occupation_laws", 0x2c9d090, 0x688d80, 0x2ad5_2a58_8788_5dea),
];

static ORIGINALS: [AtomicUsize; DATABASES.len()] = [const { AtomicUsize::new(0) }; DATABASES.len()];

type Reload = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

fn words(name: &str, seconds: f32, faults: usize) -> String {
    let name = name.replace('_', " ");
    match faults {
        0 => format!("{name} reloaded: {seconds:.1} s"),
        1 => format!("{name} reloaded: {seconds:.1} s, with 1 fault"),
        n => format!("{name} reloaded: {seconds:.1} s, with {n} faults"),
    }
}

unsafe extern "system" fn timed<const N: usize>(a: usize, b: usize, c: usize, d: usize) -> usize {
    let Database { name, folder, .. } = DATABASES[N];
    faults::reloading(folder);
    let started = Instant::now();
    let original = unsafe { std::mem::transmute::<usize, Reload>(ORIGINALS[N].load(SeqCst)) };
    let result = unsafe { original(a, b, c, d) };
    let seconds = started.elapsed().as_secs_f32();
    faults::reloaded(folder, name, seconds, words);
    result
}

macro_rules! all {
    ($($n:literal)*) => { [$(timed::<$n> as Reload),*] };
}
const OURS: [Reload; DATABASES.len()] = all!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 19 20 21 22 23);

/// Only with `-debug`. All places or none.
///
/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if build.sha256 != SHA256 {
        return Err("this game version is not known".into());
    }
    let there = |db: &Database| {
        hour::stands(base, &db.reload) && memory::read::<usize>(base + db.table + 8 * SLOT) == Some(base + db.reload.rva)
    };
    if !DATABASES.iter().all(there) {
        return Err("the game's reload functions are not as expected".into());
    }
    for (n, db) in DATABASES.iter().enumerate() {
        ORIGINALS[n].store(base + db.reload.rva, SeqCst);
        let place = base + db.table + 8 * SLOT;
        if !unsafe { memory::replace_pointer(place, base + db.reload.rva, OURS[n] as usize) } {
            unsafe { uninstall(base) };
            return Err("the game's reload tables could not be changed".into());
        }
    }
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall(base: usize) {
    for (n, db) in DATABASES.iter().enumerate() {
        let original = ORIGINALS[n].load(SeqCst);
        if original != 0 {
            unsafe { memory::replace_pointer(base + db.table + 8 * SLOT, OURS[n] as usize, original) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reload_is_said_in_words_and_no_place_is_named_twice() {
        assert_eq!(words("national_focus", 0.21, 0), "national focus reloaded: 0.2 s");
        assert_eq!(words("decisions", 1.0, 2), "decisions reloaded: 1.0 s, with 2 faults");
        for (n, a) in DATABASES.iter().enumerate() {
            assert!(DATABASES[n + 1..].iter().all(|b| a.table != b.table && a.name != b.name));
        }
    }

    #[test]
    fn every_database_reads_a_folder_of_the_installed_game() {
        let game = std::path::Path::new("C:/Program Files (x86)/Steam/steamapps/common/Hearts of Iron IV");
        if !game.is_dir() {
            return;
        }
        let gone: Vec<_> = DATABASES.iter().map(|db| db.folder).filter(|folder| !game.join(folder).is_dir()).collect();
        assert_eq!(gone, Vec::<&str>::new());
    }
}
