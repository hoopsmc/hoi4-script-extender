//! Local country for single-player camera orders and cursor light.
//! Both hooks verify the same player load before using its displacement.
use crate::build_table::{Build, Code, code};
use crate::memory::read;
use crate::{moments, war_goals};

pub(crate) const CHECK: Code = code(0x1bc044e, 0xf9aa_7ae6_9788_53c0);

pub(crate) fn tag(build: &Build, game: usize) -> Option<i32> {
    match build.sha256 {
        "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1" => {
            read::<i32>(game.checked_add(0x4b0)?)
        }
        _ => None,
    }
}

// Re-read the table head every time. Cache only the numeric index, and
// recheck its tag so a tag switch or a new campaign cannot borrow another country's flags.
pub(crate) fn country_store(
    build: &Build,
    game: usize,
    player: i32,
    index: &mut Option<usize>,
) -> Option<usize> {
    if player <= 0 {
        return None;
    }
    let layout = moments::places(war_goals::BUILDS, build.sha256).ok()?;
    let list = moments::pointers(
        game.checked_add(layout.country_list)?,
        game.checked_add(layout.country_count)?,
    );
    let matches = |&at: &usize| {
        at != 0 && at.checked_add(layout.country_tag).and_then(read::<i32>) == Some(player)
    };
    let cached = (*index).filter(|&i| list.get(i).is_some_and(matches));
    *index = cached.or_else(|| list.iter().position(matches));
    let at = *list.get((*index)?)?;
    read::<usize>(at.checked_add(layout.country_flags)?).filter(|&p| p != 0)
}

pub(crate) fn player_flags(
    base: usize,
    build: &Build,
    index: &mut Option<usize>,
) -> Option<(i32, usize)> {
    let game = read::<usize>(base.checked_add(build.game_state)?).filter(|&p| p != 0)?;
    let player = tag(build, game)?;
    Some((player, country_store(build, game, player, index)?))
}
