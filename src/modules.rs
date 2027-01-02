//! The abilities of the extender. Each one is a module that is switched on by itself.
//!
//! A module that cannot be switched on leaves the game untouched at its places, its trigger keeps
//! saying "no", and the other modules work on.

use crate::build_table::Build;
use crate::{insertions, native};
#[cfg(feature = "general")]
use crate::{
    battle_orders, battles, border, captures, construction, decisions, division_mark, divisions, drop, focus,
    camera_land, focus_start, ground, land, map_clicks, lines, map, messages, naval, province_terrain, technology,
    time, trade, tunnel, war_goals, water, weather, map_values,
};

pub struct Module {
    /// The name in the log.
    pub name: &'static str,
    /// The trigger that says "yes" while the module works.
    pub trigger: &'static str,
    /// Checks the module's own places and changes all of them, or none.
    pub install: unsafe fn(usize, &Build) -> Result<(), String>,
    pub uninstall: unsafe fn(),
}

pub const MODULES: &[Module] = &[
    #[cfg(feature = "general")]
    Module {
        name: "province_captured",
        trigger: "hse_feature_province_captured",
        install: captures::install,
        uninstall: captures::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "map",
        trigger: "hse_feature_map",
        install: map::install,
        uninstall: map::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "border",
        trigger: "hse_feature_border",
        install: border::install,
        uninstall: border::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "ground",
        trigger: "hse_feature_ground",
        install: ground::install,
        uninstall: ground::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "state_weather",
        trigger: weather::TRIGGER,
        install: weather::install,
        uninstall: weather::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "water",
        trigger: water::TRIGGER,
        install: water::install,
        uninstall: water::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "map_values",
        trigger: map_values::TRIGGER,
        install: map_values::install,
        uninstall: map_values::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "land",
        trigger: land::TRIGGER,
        install: land::install,
        uninstall: land::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "province_terrain",
        trigger: "hse_feature_province_terrain",
        install: province_terrain::install,
        uninstall: province_terrain::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "battles",
        trigger: "hse_feature_battles",
        install: battles::install,
        uninstall: battles::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "technology",
        trigger: "hse_feature_technology",
        install: technology::install,
        uninstall: technology::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "focus",
        trigger: "hse_feature_focus",
        install: focus::install,
        uninstall: focus::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "focus_start",
        trigger: "hse_feature_focus_start",
        install: focus_start::install,
        uninstall: focus_start::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "construction",
        trigger: "hse_feature_construction",
        install: construction::install,
        uninstall: construction::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "divisions",
        trigger: "hse_feature_divisions",
        install: divisions::install,
        uninstall: divisions::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "division_mark",
        trigger: division_mark::TRIGGER,
        install: division_mark::install,
        uninstall: division_mark::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "naval",
        trigger: "hse_feature_naval",
        install: naval::install,
        uninstall: naval::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "decisions",
        trigger: "hse_feature_decisions",
        install: decisions::install,
        uninstall: decisions::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "time",
        trigger: "hse_feature_time",
        install: time::install,
        uninstall: time::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "speed_lock",
        trigger: "hse_feature_speed_lock",
        install: time::speed_lock::install,
        uninstall: time::speed_lock::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "no_pause",
        trigger: "hse_feature_no_pause",
        install: time::no_pause::install,
        uninstall: time::no_pause::uninstall,
    },
    #[cfg(feature = "camera")]
    Module {
        name: "camera",
        trigger: crate::camera::TRIGGER,
        install: crate::camera::install,
        uninstall: crate::camera::uninstall,
    },
    #[cfg(feature = "scene")]
    Module {
        name: "companions",
        trigger: crate::camera::companions::TRIGGER,
        install: crate::camera::companions::install,
        uninstall: crate::camera::companions::uninstall,
    },
    #[cfg(feature = "campaign-memory")]
    Module {
        name: "campaign_memory",
        trigger: crate::campaign_memory::TRIGGER,
        install: crate::campaign_memory::install,
        uninstall: crate::campaign_memory::uninstall,
    },
    #[cfg(feature = "lua")]
    Module {
        name: "lua",
        trigger: crate::lua_game::TRIGGER,
        install: crate::lua_game::install,
        uninstall: crate::lua_game::uninstall,
    },
    #[cfg(feature = "lua")]
    Module {
        name: "lua_windows",
        trigger: crate::lua::windows::game::TRIGGER,
        install: crate::lua::windows::game::install,
        uninstall: crate::lua::windows::game::uninstall,
    },
    #[cfg(feature = "lua")]
    Module {
        name: "lua_map",
        trigger: crate::lua::map::TRIGGER,
        install: crate::lua::map::install,
        uninstall: crate::lua::map::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "battle_orders",
        trigger: "hse_feature_battle_orders",
        install: battle_orders::install,
        uninstall: battle_orders::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "messages",
        trigger: "hse_feature_messages",
        install: messages::install,
        uninstall: messages::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "lines",
        trigger: "hse_feature_lines",
        install: lines::install,
        uninstall: lines::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "tunnel",
        trigger: "hse_feature_tunnel",
        install: tunnel::install,
        uninstall: tunnel::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "drop",
        trigger: "hse_feature_drop",
        install: drop::install,
        uninstall: drop::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "trade",
        trigger: "hse_feature_trade",
        install: trade::install,
        uninstall: trade::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "map_clicks",
        trigger: map_clicks::TRIGGER,
        install: map_clicks::install,
        uninstall: map_clicks::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "camera_land",
        trigger: camera_land::TRIGGER,
        install: camera_land::install,
        uninstall: camera_land::uninstall,
    },
    Module {
        name: "insertions",
        trigger: "hse_feature_insertions",
        install: insertions::install,
        uninstall: insertions::uninstall,
    },
    #[cfg(feature = "general")]
    Module {
        name: "war_goals",
        trigger: "hse_feature_war_goals",
        install: war_goals::install,
        uninstall: war_goals::uninstall,
    },
    Module {
        name: "native",
        trigger: "hse_feature_native",
        install: native::install,
        uninstall: native::uninstall,
    },
];

/// The modules that only change what one player sees. In a launch for a shared game the others
/// are not installed.
pub const PICTURES: &[&str] = &["ground", "water", "map_values", "time", "insertions"];

/// Switches on what works. Returns each module with the reason when it stays off.
///
/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(
    modules: &'static [Module],
    base: usize,
    build: &Build,
) -> Vec<(&'static Module, Result<(), String>)> {
    modules
        .iter()
        .filter(|module| !crate::stubs::pictures_only() || PICTURES.contains(&module.name))
        .map(|module| (module, unsafe { (module.install)(base, build) }))
        .collect()
}
