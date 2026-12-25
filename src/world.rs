//! What the modules of the world group read alike: the game's states and their provinces.

use crate::build_table::Build;
use crate::flags;
use crate::memory::{self, read};
use std::collections::HashMap;
use std::sync::Mutex;

/// Addresses that lie side by side, as many as the count says.
fn pointers(owner: usize, data: usize, count: usize, most: i32) -> Vec<usize> {
    let count = read::<i32>(owner + count).filter(|&count| (1..=most).contains(&count)).unwrap_or(0);
    let mut values = vec![0usize; count as usize];
    let data = read::<usize>(owner + data).unwrap_or(0);
    if count > 0 && !memory::read_into(data, &mut values) {
        values.clear();
    }
    values
}

pub fn game(base: usize, build: &Build) -> usize {
    read::<usize>(base + build.game_state).unwrap_or(0)
}

/// Every state with its number.
pub fn states(base: usize, build: &Build) -> Vec<(usize, usize)> {
    let game = game(base, build);
    if game == 0 {
        return Vec::new();
    }
    let all = pointers(game, build.map.states, build.map.state_count, 20_000);
    all.into_iter().enumerate().skip(1).filter(|&(_, state)| state != 0).collect()
}

pub fn provinces(build: &Build, state: usize) -> Vec<usize> {
    let map = &build.map;
    let mut all = pointers(state, map.state_provinces, map.state_province_count, 10_000);
    all.retain(|&province| province != 0);
    all
}

pub fn province_id(build: &Build, province: usize) -> i32 {
    read::<i32>(province + build.map.province_id).unwrap_or(0)
}

struct Index {
    game: usize,
    states: usize,
    // A load may reuse a game object while its old provinces are still readable.
    by_id: HashMap<i32, (usize, usize, usize)>,
}

static INDEX: Mutex<Option<Index>> = Mutex::new(None);

pub(crate) fn forget_provinces() {
    if let Ok(mut index) = INDEX.lock() {
        *index = None;
    }
}

/// The game's province object of a land province. Sea provinces belong to no state and give `None`.
pub fn province(base: usize, build: &Build, id: i32) -> Option<usize> {
    province_location(base, build, id).map(|(_, at)| at)
}

/// Return the current owning state object and the province together. A cached
/// address is valid only while both are still members of the live lists.
pub(crate) fn province_location(base: usize, build: &Build, id: i32) -> Option<(usize, usize)> {
    let game = game(base, build);
    if game == 0 || id <= 0 {
        return None;
    }
    let list = read::<usize>(game + build.map.states).filter(|&p| p != 0)?;
    let mut index = INDEX.lock().ok()?;
    let known = index.as_ref().filter(|i| i.game == game && i.states == list);
    let stale = match known.map(|i| i.by_id.get(&id)) {
        None => true,
        Some(Some(&(number, state, at))) => {
            !read::<i32>(game + build.map.state_count)
                .is_some_and(|count| (1..=20_000).contains(&count) && number < count as usize)
                || read::<usize>(list.checked_add(number * size_of::<usize>())?) != Some(state)
                || province_id(build, at) != id
                || !provinces(build, state).contains(&at)
        }
        Some(None) => false,
    };
    if stale {
        let all = states(base, build)
            .into_iter()
            .flat_map(|(number, state)| provinces(build, state).into_iter().map(move |province| {
                (province_id(build, province), (number, state, province))
            }))
            .collect();
        *index = Some(Index { game, states: list, by_id: all });
    }
    let &(_, state, province) = index.as_ref()?.by_id.get(&id)?;
    Some((state, province))
}

/// The global flags that ask for a change of the map. In a shared game nobody asks, so what an earlier
/// campaign of this program run changed goes back to the map's own state. A joined way closes instead.
pub fn asked(base: usize, build: &Build, single_player: bool) -> Vec<flags::Flag> {
    if single_player { flags::global(base, build) } else { Vec::new() }
}
