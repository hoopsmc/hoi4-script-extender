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
    "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    Places {
        find: code(0x2299910, 0x6cf0_e1c5_9865_7a3d),
        proofs: &[
            code(0x3fd370, 0xf752_f07a_725b_d895),
            code(0x3fd395, 0x1bd2_a303_49a5_620a),
            code(0x3fd3e6, 0xd4c8_80c4_6d17_5565),
            code(0xd8d97b, 0x6a07_35eb_d765_e556),
            code(0xd8d98d, 0x22c5_8074_8538_277e),
            code(0x16c8c65, 0x8836_a636_d53a_5e90),
            code(0x16c8a11, 0xe6b0_aa0c_d953_bf4b),
            code(0x16c8a21, 0x6346_0d7c_950c_54df),
        ],
        country_list: 0x310,
        country_count: 0x31c,
        country_tag: 0x8,
        country_flags: 0x230,
        country_diplomacy: 0xf88,
        relations: 0x8,
        relation_count: 0x14,
        relation_war: 0x2e8,
        war_ended: 0x49,
        war_goals: [0x168, 0x180],
        goal_type: 0x30,
        goal_actor: 0x38,
        goal_enemy: 0x3c,
        goal_states: 0x48,
        goal_state_count: 0x54,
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
    for relation in list(diplomacy, places.relations, places.relation_count) {
        let war = read::<usize>(relation + places.relation_war).filter(|&war| war != 0);
        let Some(war) = war.filter(|&war| read::<u8>(war + places.war_ended) == Some(0)) else {
            continue;
        };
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
