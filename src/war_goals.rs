//! Which states a war is about. A mod asks with the country flag `hse_read_war_goals`, for example in
//! `on_declare_war`. After the next hour `hse_on_war_goal_state` comes once for each state in the war
//! goals of this country in its running wars: ROOT = the country, FROM = the enemy, FROM.FROM = the
//! state. A second one has the type of the war goal at its end, such as
//! `hse_on_war_goal_state_take_state`. Then `hse_on_war_goals_read` comes once for each enemy, also when no state was named. The
//! flag is cleared.

use crate::build_table::{Build, Code, code};
use crate::events::{self, Who};
use crate::memory::{self, read};
use crate::moments::{self, pointers};
use crate::{flags, hour};
use std::collections::BTreeSet;
use std::sync::Mutex;

const FLAG: &str = "hse_read_war_goals";
/// The game gives a war goal no more states than this. More means that we read the wrong place.
const MOST_STATES: usize = 2_000;

type Find = unsafe extern "system" fn(*const [i32; 2]) -> usize;

#[derive(Clone, Copy)]
pub struct Places {
    /// find(id): the war goal with this number, or 0.
    pub find: Code,
    /// Code that shows the positions below.
    pub proofs: &'static [Code],
    pub country_list: usize,
    pub country_count: usize,
    pub country_tag: usize,
    pub country_flags: usize,
    pub country_diplomacy: usize,
    pub relations: usize,
    pub relation_count: usize,
    /// Diplomacy owns a contiguous array of records in this build.
    pub relation_stride: usize,
    pub relation_war: usize,
    pub war_ended: usize,
    /// The war goals of both sides: position of the list, the number is 12 bytes behind it.
    pub war_goals: [usize; 2],
    pub goal_type: usize,
    pub goal_actor: usize,
    pub goal_enemy: usize,
    pub goal_states: usize,
    pub goal_state_count: usize,
}

pub const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        find: code(0x22d3b50, 0x6cf0_e1c5_9865_7a3d),
        proofs: &[
            code(0x1798d40, 0x141a_8343_c6b0_6f27),
            code(0x1798d61, 0xcace_bcb4_74e7_b5a1),
            code(0x1798db6, 0x3679_aaf0_60c8_fa09),
            code(0xffb9e2, 0xb4ee_df02_c206_12e1),
            code(0xffb9ef, 0x58df_f7c8_8267_5bee),
            code(0xbd1e11, 0xd06f_87a5_bf17_490a),
            code(0xbd2f23, 0xb9d2_c4a6_1666_468c),
            code(0xbd2f30, 0x1fc6_ea61_a131_08b4),
        ],
        country_list: 0x2d0,
        country_count: 0x2dc,
        country_tag: 0x8,
        country_flags: 0x230,
        country_diplomacy: 0xf68,
        relations: 0x8,
        relation_count: 0x10,
        relation_stride: 0x100,
        relation_war: 0xc0,
        war_ended: 0x21,
        war_goals: [0x140, 0x158],
        goal_type: 0x1c,
        goal_actor: 0x20,
        goal_enemy: 0x24,
        goal_states: 0x30,
        goal_state_count: 0x3c,
    },
)];

static STATE: Mutex<Option<Places>> = Mutex::new(None);

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    check_at(base, moments::places(BUILDS, build.sha256)?)
}

fn check_at(base: usize, places: &Places) -> Result<(), String> {
    moments::check(base, places.proofs.iter().chain([&places.find]))
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    unsafe { install_at(base, moments::places(BUILDS, build.sha256)?) }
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

/// The entries of one of the game's lists of pointers.
fn list(owner: usize, data: usize, count: usize) -> Vec<usize> {
    pointers(owner + data, owner + count)
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    let Some(places) = STATE.lock().ok().and_then(|state| *state) else { return };
    let game = read::<usize>(base + build.game_state).filter(|&game| game != 0);
    let (true, Some(game)) = (single_player, game) else { return };
    for country in list(game, places.country_list, places.country_count) {
        let store = read::<usize>(country + places.country_flags).unwrap_or(0);
        let asked = flags::ours(base, build, store).into_iter().find(|flag| &*flag.name == FLAG);
        if let Some(flag) = asked {
            unsafe {
                tell(base, build, &places, country);
                flags::clear(base, build, store, flag.token);
            }
        }
    }
}

/// Read only the war pointer in each diplomacy record. A malformed array
/// must not turn a country tag or an inline value into a pointer.
fn relations(diplomacy: usize, places: &Places) -> Option<Vec<usize>> {
    if diplomacy == 0 || places.relation_war.checked_add(size_of::<usize>())? > places.relation_stride {
        return None;
    }
    let count = read::<i32>(diplomacy.checked_add(places.relation_count)?)?;
    if !(1..=65_536).contains(&count) {
        return None;
    }
    let start = read::<usize>(diplomacy.checked_add(places.relations)?)?;
    if start == 0 {
        return None;
    }
    let mut wars = Vec::new();
    for i in 0..count as usize {
        let record = start.checked_add(i.checked_mul(places.relation_stride)?)?;
        let war = read::<usize>(record.checked_add(places.relation_war)?)?;
        if war != 0 {
            wars.push(war);
        }
    }
    Some(wars)
}

/// Notes the states of every running war of this country.
unsafe fn tell(base: usize, build: &Build, places: &Places, country: usize) {
    struct Enemy {
        tag: i32,
        states: Vec<(i32, Option<String>)>,
    }

    let find = unsafe { std::mem::transmute::<usize, Find>(base + places.find.rva) };
    let Some(tag) = read::<i32>(country + places.country_tag).filter(|&tag| tag > 0) else { return };
    let diplomacy = read::<usize>(country + places.country_diplomacy).unwrap_or(0);
    let mut wars = BTreeSet::new();
    let mut enemies: Vec<Enemy> = Vec::new();
    let Some(records) = relations(diplomacy, places) else { return };
    for war in records {
        if war.checked_add(places.war_ended).and_then(read::<u8>) != Some(0) {
            continue;
        }
        if !wars.insert(war) {
            continue;
        }
        for goals in places.war_goals {
            // The list holds numbers of eight bytes each, not pointers.
            let count = read::<i32>(war + goals + 12).unwrap_or(0).clamp(0, 1_000) as usize;
            let mut ids = vec![[0i32; 2]; count];
            let data = read::<usize>(war + goals).unwrap_or(0);
            if count == 0 || !memory::read_into(data, &mut ids) {
                continue;
            }
            for id in ids.iter().filter(|&&id| id != [0, 0]) {
                let goal = unsafe { find(id) };
                if goal == 0 || read::<i32>(goal + places.goal_actor) != Some(tag) {
                    continue;
                }
                let Some(enemy) = read::<i32>(goal + places.goal_enemy)
                    .filter(|&id| id > 0 && id != tag) else { continue };
                let index = enemies.iter().position(|e| e.tag == enemy).unwrap_or_else(|| {
                    enemies.push(Enemy { tag: enemy, states: Vec::new() });
                    enemies.len() - 1
                });
                let states = &mut enemies[index].states;
                let kind = read::<i32>(goal + places.goal_type)
                    .and_then(|token| unsafe { moments::token_name(base, build, token) });
                let named = list(goal, places.goal_states, places.goal_state_count);
                for state in named.into_iter().take(MOST_STATES) {
                    let id = read::<i32>(state + build.state_id).filter(|&id| id > 0);
                    let Some(id) = id.filter(|&id| !states.iter().any(|(known, _)| *known == id))
                    else {
                        continue;
                    };
                    states.push((id, kind.clone()));
                }
            }
        }
    }
    // A relation can refer to the same war as another relation. A war can
    // also name several enemies, including enemies with no states to report.
    for enemy in enemies {
        let who = [Who::Country(tag), Who::Country(enemy.tag)];
        for (state, kind) in enemy.states {
            let chain = [who[0], who[1], Who::State(state)];
            events::note_later("hse_on_war_goal_state", &chain);
            if let Some(kind) = kind {
                events::note_later(format!("hse_on_war_goal_state_{kind}"), &chain);
            }
        }
        events::note_later("hse_on_war_goals_read", &who);
    }
}
