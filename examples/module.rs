//! The smallest complete module, for docs/MODULES.md: while the global flag `hse_example_bell` is set,
//! the on_action `hse_on_example_bell` runs once an hour, with the first country of the game as ROOT.
//!
//! In the library it would be `src/bell.rs`, with `crate::` in place of `winmm::`.
use winmm::build_table::Build;
use winmm::events::{self, Who};
use winmm::modules::Module;
use winmm::{flags, hour};

/// The entry for `MODULES` in src/modules.rs.
static BELL: Module = Module {
    name: "example_bell",
    trigger: "hse_feature_example_bell",
    install,
    uninstall,
};

/// Called before the game runs. Check here what the module needs. An error keeps only this module off.
unsafe fn install(_base: usize, _build: &Build) -> Result<(), String> {
    hour::subscribe(after_hour);
    Ok(())
}

/// Puts back what `install` changed. This module changes nothing.
unsafe fn uninstall() {}

/// Called on the game's own thread after each hour of game time.
unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if single_player && rings(&flags::global(base, build)) {
        // Sent when the hour is over. A country is its number, a state is `Who::State(number)`.
        events::note("hse_on_example_bell", &[Who::Country(1)]);
    }
}

fn rings(flags: &[flags::Flag]) -> bool {
    flags.iter().any(|flag| &*flag.name == "hse_example_bell")
}

fn main() {
    println!("{} answers {}", BELL.name, BELL.trigger);
}
