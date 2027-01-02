# How mods and the extender work together

The core checks the game build and records which [modules](MODULES.md) it could install. A feature trigger reports that installation. Check the log for failures and test your effect in the game and playset you plan to support.

| A mod asks or uses | Name |
|---|---|
| Is the extender here? | trigger `hse_present` |
| Is the module installed? | trigger `hse_feature_<module>` |
| Moments | on_action `hse_on_<moment>` |
| Wishes | flags that begin with `hse_` |
| Changed windows and files | `hse/insertions/<any name>.txt` in the mod |

**Names.** `hse_` belongs to the extender. Give your own flags, triggers and events your own beginning.

Use an unpacked mod. In a zipped mod all `hse_` trigger files keep answering no, even when the extender fires the on-actions.

Several mods can listen for the same moment. For file edits the extender orders enabled mods by descriptor name and declared dependencies. This approximates the game’s order. The first replacement keeps its place and the log names later conflicting pieces. See [Insertions](ABILITIES.md#insertions) for the syntax.

The game reads the feature answers at startup. Saves can still depend on modded map data and scripts. Flags survive removal of the extender and can reactivate when you reinstall it.

[Land in stages](LAND.md) uses a separate `hse/land.txt` declaration. Its generator includes the feature stubs, saved stage, safety checks and the effects to use in events, decisions or focus rewards.

## Updates

Automatic updates are off in this build. Link players to the release. Replace the DLL only while the game is closed. The future update path checks the signature and the version inside the DLL, then stages the replacement for the next start. Delivery through the Workshop has not been verified.

## Native parts

This interface is for custom builds. Native code runs with the player's permissions. Review all the code and dependencies before allowing a part.

1. Make the part from your changed game: `py scripts/make_native.py <hoi4.exe> <changed.exe> <name>.hsn`. With `--library your.dll` for calls that lead into a library of yours. Review generated data before distributing it. Only include code and data you have the right to distribute.
2. Put it into your mod as `hse/native/<name>.hsn`, with the library and its data files beside it.
3. Ship the stub `common/scripted_triggers/hse_native_<name>.txt`. It says "yes" only while your part works.

- **Which parts load:** only those whose SHA-256 was given when the extender was built (`HSE_NATIVE`). The released extender knows none, so this is for a build of your own. Program code from a mod has every right of the player, so an unknown part stays off and the log says so.
- **Other game version:** the part names the exact build it was made for and stays off in any other.
- **Two parts at one place:** a second part can use `--chain` only at a call already registered by a part in this run with the same original check. Other overlapping changes are refused.
- **Files:** what your library writes without a folder goes to the player's `logs`. What it reads is looked for beside the library, then in the active mods.

## Grouping insertions

- Put `optional` before `find` if another mod may have made the same change. The same operation and text on the same original lines count as a match. A different replacement still counts as missing.
- Put `together` after `file` to apply the marked pieces of that file as a group. If one fails, the extender skips the group. This keeps a shader from referring to a missing function.
- A shader piece that calls one of the extender’s own functions, such as `hseLampScene(`, needs a version that has it. If the function is missing, all pieces of your mod for that file stay out and the log names the function.

## Telling the player what is missing

All mods share part names. Prefix each name with your mod’s identifier so a missing piece in another mod cannot trigger your warning.

1. Write `part signal_alerts` before the pieces that belong together.
2. Ship `common/scripted_triggers/hse_missing_signal_alerts.txt` with `hse_missing_signal_alerts = { hidden_trigger = { always = no } }`.
3. When a piece of that part is lost, the trigger says yes. Show one short event at the start of a campaign that names the part in plain words.

## A build of your own

These variables are read while building. Without them you get the normal extender.

| Variable | What it sets |
|---|---|
| `HSE_NATIVE` | SHA-256 of the native parts that may load |
| `HSE_COMPANY`, `HSE_PRODUCT`, `HSE_ABOUT` | publisher, name and description in the file details. They need `HSE_RC` |
| `HSE_RC` | the path of `rc.exe` from the Windows SDK, which writes the file details |
| `HSE_TERMS` | another file with the license texts, only for the small build |
| `HSE_TITLE` | the name of the installer in Windows |
| `HSE_MODS` | a folder with mods that the installer also puts in place |
| `HSE_DLL` | the `winmm.dll` that the installer carries |

`cargo build --release --no-default-features` makes a small one: only the triggers, insertions and native parts. Keep [LICENSE](../LICENSE) and [NOTICE](../NOTICE) with every copy you pass on.
