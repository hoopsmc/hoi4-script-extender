//! HOI4 Script Extender. The game loads this library when it starts, before any of its own code runs.
#![cfg(all(windows, target_arch = "x86_64"))]

#[cfg(feature = "general")]
pub mod battle_orders;
#[cfg(feature = "general")]
pub mod battles;
#[cfg(feature = "general")]
pub mod border;
#[cfg_attr(not(feature = "general"), path = "known_builds.rs")]
pub mod build_table;
#[cfg(feature = "camera")]
pub mod camera;
#[cfg(feature = "scene")]
pub mod river_colour;
#[cfg(feature = "campaign-memory")]
pub mod campaign_memory;
#[cfg(feature = "general")]
pub mod camera_land;
#[cfg(feature = "general")]
pub mod captures;
#[cfg(feature = "general")]
pub mod construction;
#[cfg(feature = "general")]
pub mod decisions;
#[cfg(feature = "general")]
pub mod divisions;
#[cfg(feature = "general")]
pub mod drop;
#[cfg(feature = "general")]
pub mod division_mark;
#[cfg(feature = "general")]
pub mod words;
pub mod elements;
#[cfg(feature = "general")]
pub mod events;
pub mod faults;
#[cfg(feature = "general")]
pub mod flags;
#[cfg(feature = "general")]
pub mod focus;
#[cfg(feature = "general")]
pub mod focus_start;
#[cfg(feature = "general")]
pub mod frame;
#[cfg(feature = "general")]
pub mod ground;
mod hash;
#[cfg(feature = "general")]
pub mod hour;
#[cfg(any(feature = "lua", feature = "scene"))]
mod gui_lookup;
pub mod image;
pub mod insertions;
#[cfg(feature = "general")]
pub mod land;
#[cfg(feature = "general")]
pub mod lines;
pub mod log;
#[cfg(feature = "lua")]
pub mod lua;
#[cfg(feature = "lua")]
pub mod lua_game;
#[cfg(feature = "general")]
pub mod map;
pub mod memory;
#[cfg(feature = "general")]
pub mod map_clicks;
#[cfg(feature = "general")]
pub mod map_values;
#[cfg(feature = "general")]
pub mod map_view;
#[cfg(feature = "general")]
pub mod messages;
pub mod modules;
#[cfg(feature = "general")]
pub mod moments;
pub mod native;
#[cfg(feature = "general")]
pub mod naval;
#[cfg(feature = "general")]
pub mod province_terrain;
#[cfg(feature = "general")]
pub mod script_vars;
pub mod reloads;
pub mod stubs;
#[cfg(feature = "general")]
pub mod technology;
#[cfg(feature = "general")]
pub mod time;
#[cfg(feature = "general")]
pub mod trade;
#[cfg(feature = "general")]
pub mod tunnel;
#[cfg(feature = "general")]
pub mod update;
#[cfg(feature = "general")]
pub mod war_goals;
#[cfg(feature = "general")]
pub mod water;
#[cfg(feature = "general")]
pub mod weather;
#[cfg(feature = "general")]
pub mod world;

/// The terms travel inside the file, wherever it is copied.
#[used]
static TERMS: &str = include_str!(env!("HSE_TERMS_PATH"));

pub use hash::sha256;
use std::ffi::c_void;
use std::path::Path;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

#[cfg_attr(not(feature = "general"), allow(dead_code))]
mod installation;
pub use installation::{OLD, tidy};

/// Before the game reads the playset it cannot yet tell us which type of
/// session the player will join. A marker opts out for the whole process.
fn disabled(program: &Path) -> bool {
    marker(program, "hse-disabled.txt")
}

/// A visual launch leaves mod triggers alone for the lifetime of the process.
fn shared(program: &Path) -> bool {
    marker(program, "hse-shared.txt")
}

/// Is there a file of this name beside the game? When that cannot be said, the careful answer is yes.
fn marker(program: &Path, name: &str) -> bool {
    let Some(game) = program.parent() else { return true };
    match std::fs::symlink_metadata(game.join(name)) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => false,
        _ => true,
    }
}

/// Recognises the game and switches everything on, or leaves the game exactly as it is.
unsafe fn start(program: &Path) {
    log::start();
    if disabled(program) {
        log::line("OFF: hse-disabled.txt is present or could not be checked. No modules or updates.");
        return;
    }
    let Ok(bytes) = std::fs::read(program) else {
        log::line("OFF: hoi4.exe could not be read. The game runs without the extender.");
        return;
    };
    let hash = sha256(&bytes);
    drop(bytes);
    let Some(build) = build_table::find(&hash) else {
        log::line(&format!(
            "OFF: this game version is not known (SHA-256 {hash}). The game runs without the extender."
        ));
        return;
    };
    if shared(program) {
        stubs::only_pictures();
        log::line("SHARED: hse-shared.txt selected. Pictures only. Trigger files unchanged. \
                   Multiplayer compatibility has not been verified.");
    } else {
        if let Some(game) = program.parent() {
            tidy(game);
        }
        #[cfg(feature = "general")]
        update::start(program);
    }
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    match unsafe { switch_on(base, build) } {
        Ok(()) => {
            log::line(&format!("ON: game version {}", build.name));
        }
        Err(reason) => {
            log::line(&format!("OFF: {reason}. The game runs without the extender."));
        }
    }
}

/// Without the general modules nothing loads the library under another name.
#[cfg(not(feature = "general"))]
mod update {
    pub fn is_the_one_in_use(_: *mut std::ffi::c_void) -> bool {
        true
    }
}

/// The game's own functions that the core calls. They must stand unchanged.
#[cfg(feature = "general")]
pub fn core_code(base: usize, build: &build_table::Build) -> Result<(), String> {
    for (what, code) in [
        ("hourly tick", &build.hourly),
        ("load game", &build.load_game),
        ("scope new", &build.scope_new),
        ("scope drop", &build.scope_drop),
        ("scope country", &build.scope_set_country),
        ("scope state", &build.scope_set_state),
        ("on_action find", &build.on_action_find),
        ("on_action fire", &build.on_action_fire),
        ("token of text", &build.token_of_text),
        ("text of token", &build.text_of_token),
        ("flag clear", &build.flag_clear),
    ] {
        if !hour::stands(base, code) {
            return Err(format!("the game's code at \"{what}\" is not as expected"));
        }
    }
    Ok(())
}

/// Switches on the core and every module that works here. An error means that nothing was changed.
///
/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn switch_on(base: usize, build: &build_table::Build) -> Result<(), String> {
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW")
        .ok_or("the game's file access was not found")?;
    if stubs::original_create(slot).is_none() {
        return Err("the game's file access was changed or is unresolved".into());
    }
    #[cfg(feature = "general")]
    core_code(base, build)?;
    #[cfg(feature = "general")]
    unsafe {
        hour::install(base, build)?;
        if let Err(reason) = hour::watch_load(&build.load_game) {
            hour::uninstall();
            return Err(reason);
        }
    };
    let results = unsafe { modules::install(modules::MODULES, base, build) };
    let mut yes = vec![stubs::PRESENT];
    for (module, result) in &results {
        match result {
            Ok(()) => yes.push(module.trigger),
            Err(reason) => log::line(&format!("{} stays off: {reason}", module.name)),
        }
    }
    if yes.contains(&"hse_feature_map") {
        yes.push("hse_feature_terrain_filter");
    }
    #[cfg(feature = "camera")]
    if yes.contains(&camera::TRIGGER) && camera::effects::select(base) {
        yes.push(camera::effects::SHAKE);
    }
    #[cfg(feature = "camera")]
    if yes.contains(&camera::TRIGGER) && camera::effects::sound::select(base) {
        yes.push(camera::effects::sound::TRIGGER);
    }
    #[cfg(feature = "camera")]
    if yes.contains(&camera::TRIGGER) && yes.contains(&"hse_feature_no_pause")
        && time::pause_hold::select(base, build) {
        yes.extend([time::pause_hold::TRIGGER, time::pause_hold::GUIDE]);
    }
    #[cfg(feature = "scene")]
    if yes.contains(&camera::TRIGGER) {
        yes.extend([
            camera::scene::TRIGGER,
            camera::scene::CUES,
            camera::guide_pointer::TRIGGER,
        ]);
    }
    // Older builds can draw red and blue but cannot answer the new stubs.
    if yes.contains(&"hse_feature_ground") {
        yes.extend([
            "hse_feature_ground_gold", "hse_feature_ground_glow",
            "hse_feature_ground_pulse", "hse_feature_ground_wave",
            "hse_feature_ground_spread", "hse_feature_ground_snowline",
            "hse_feature_ground_weather",
        ]);
        #[cfg(feature = "scene")]
        yes.extend(["hse_feature_cursor_light", river_colour::TRIGGER]);
    }
    if stubs::pictures_only() {
        yes.clear();
    }
    #[cfg(feature = "general")]
    if faults::debug()
        && !stubs::pictures_only()
        && let Err(why) = unsafe { reloads::install(base, build) }
    {
        log::line(&format!("reload notices stay off: {why}"));
    }
    // After the modules, so that what they noted in an hour is sent in the same hour.
    #[cfg(feature = "general")]
    if !stubs::pictures_only() {
        hour::subscribe(events::after_hour);
    }
    // Last, so that a mod reads "yes" only for what works.
    if !unsafe { stubs::install(slot, yes) } {
        for (module, _) in results.iter().rev().filter(|(_, result)| result.is_ok()) {
            unsafe { (module.uninstall)() };
        }
        #[cfg(feature = "general")]
        unsafe {
            reloads::uninstall(base);
            hour::uninstall()
        };
        return Err("the game's file access could not be hooked".into());
    }
    Ok(())
}

#[unsafe(no_mangle)]
unsafe extern "system" fn DllMain(module: *mut c_void, reason: u32, _: *mut c_void) -> i32 {
    const PROCESS_ATTACH: u32 = 1;
    if reason == PROCESS_ATTACH
        && let Ok(program) = std::env::current_exe()
        && program.file_name().is_some_and(|name| name.eq_ignore_ascii_case("hoi4.exe"))
        // The update loads the next version once under another name to see whether it runs.
        && update::is_the_one_in_use(module)
    {
        unsafe { start(&program) };
    }
    1
}

#[cfg(test)]
#[test]
fn local_opt_out_is_checked_beside_the_game_before_activation() {
    let root = std::env::temp_dir().join(format!("hse-opt-out-{}",std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let game = root.join("hoi4.exe");
    let marker = root.join("hse-disabled.txt");
    assert!(!disabled(&game));
    std::fs::File::create_new(&marker).unwrap();
    assert!(disabled(&game));
    std::fs::remove_file(marker).unwrap();
    assert!(!disabled(&game));
    assert!(!shared(&game));
    let marker = root.join("hse-shared.txt");
    std::fs::File::create_new(&marker).unwrap();
    assert!(shared(&game) && !disabled(&game));
    std::fs::remove_file(marker).unwrap();
    std::fs::remove_dir(root).unwrap();
}
