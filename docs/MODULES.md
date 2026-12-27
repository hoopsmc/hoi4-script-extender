# Write a module of your own

A module is one ability: a file in `src/`, one entry in the list, one stub trigger and one line in the docs. It is checked and switched on by itself. When it cannot work, its trigger says "no" and everything else runs on.

First ask whether you need one. A changed window needs only [insertions](ABILITIES.md#insertions), and a new reaction often needs only one of the existing moments.

## The smallest complete module

[`examples/module.rs`](../examples/module.rs) is complete and is built with the project. While a mod sets the flag `hse_example_bell`, the game runs the on_action `hse_on_example_bell` once an hour. The part that does the work:

```rust
unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    if single_player && rings(&flags::global(base, build)) {
        events::note("hse_on_example_bell", &[Who::Country(1)]);
    }
}
```

## The steps

1. **The file.** Copy the example to `src/<name>.rs` and write `crate::` in place of `winmm::`. Make `install` and `uninstall` `pub`, and leave out `BELL` and `main`. Name it in `src/lib.rs`, below `#[cfg(feature = "general")]`.
2. **The entry.** Add it to `MODULES` in `src/modules.rs`. The trigger is `hse_feature_<name>`.
3. **The stub.** Add `hse_feature_<name>.txt` to a demo mod. It says "no". Copy one that is there and change the name.
4. **The test.** Build a small stand-in of the game's data in memory and let the module work on it. `tests/lines.rs` is a short one.
5. **The docs.** Add the ability to `docs/abilities.json` and run `python scripts/abilities.py`. Its state is `tested without the game` until somebody has seen it in the game.

## What you can use

| You want to | Use |
|---|---|
| Do something after each hour of game time | `hour::subscribe` |
| Read what a mod asks for | `flags::global` for global flags, `flags::ours` for the flags of a country or state |
| Run script of the mod | `events::note(name, chain)` with ROOT, FROM and FROM.FROM as `Who::Country` or `Who::State` |
| Change a text file while the game reads it | `stubs::patch` |
| Know when the game calls one of its functions | `moments::Placed` with a `Hook`, as `src/technology.rs` does |
| Read memory that may not be there | `memory::read`, which gives `None` in place of a crash |

## Places in the game

A module that needs a function of the game names its place in a table: `code(offset, fingerprint)`. The fingerprint stands for the first 16 bytes there, and `Code::of` computes it. So the extender sees at once when another version or another tool has something else at this place, and no code of the game is in this repository.

- One table entry for each game version, chosen by the SHA-256 of `hoi4.exe`.
- Check in `install`, before you change anything. Change all of your places or none.
- `uninstall` puts everything back. `tests/all_modules.rs` compares every byte afterwards.
- Never hook a place that another module has. The same test finds that too.

## Rules for every module

- **Act only in the game's own time.** Work in the hourly call or in a call of the game, never in a thread of your own.
- **Keep nothing that a save should know.** Read the wish from a flag each time. A loaded game then does the right thing by itself.
- **A rule does nothing when `single_player` is false.** A change on one computer only would break a shared game. A module that only changes the picture runs there too and is named in `modules::PICTURES`, which is all that a launch with `hse-shared.txt` installs. It must not write anything that the save holds, send an on_action or change a file in `common`, `events`, `history` or `map`. See [Multiplayer](MULTIPLAYER.md).
- **Do nothing without the flag.** A player whose mods do not use your ability must not notice it.

## From a native part to a module

A [native part](INTERFACE.md#native-parts) serves one mod. When other mods could use the same thing, make it a module:

1. Find the one thing it does, without the rules of your mod. "Troops may cross this border" is an ability, "my peace treaty" is not.
2. Replace fixed numbers and names with a flag that any mod can set.
3. Leave windows, texts and decisions in the mod.
4. Add the table entry, the trigger and the test as above. Then let your own mod use the module, and remove the part.

Open a pull request with the module, its test and the changed docs. Bring only code that you wrote yourself or may pass on under the MIT license, and nothing from the game's files.
