# Multiplayer

**Multiplayer remains unverified.** Use the same game version, mods and extender build for everyone. If you need a session you can rely on, remove the extender on every computer and use a mod that works without it.

## What the game compares

The game's file list covers `common`, `events`, `history` and `map`, including files from mods. The DLL itself is outside those folders. A normal launch can change what the game reads from them. For example, a mod's `hse_` trigger can read "yes" instead of "no" and carry the extender's build mark.

Different reads can give players different checksums. Even a matching lobby checksum does not establish that both computers will simulate a campaign identically.

## Try visual mode

Put an empty file `hse-shared.txt` beside `hoi4.exe` and restart the game. The extender leaves trigger files alone and limits insertions to `interface`, `gfx` and `localisation`. It skips native plug-ins and updates. The map can still show fire, frost, darkness, coloured light and water tints.

Mod authors should set the same visual flags on every computer. For example, `64 = { set_state_flag = { flag = hse_ground_frost value = 70 } }` can be part of an ordinary event. Leave that request outside any `hse_feature_*` condition. In visual mode those triggers keep their fallback answers. Each renderer reads the existing flags locally, including the radius of a light that follows the player's own pointer.

The setting lasts for the whole process, including any private campaign you open. To restore normal operation, remove the file and restart. If `hse-disabled.txt` is also present the extender stays off completely. Versions 0.1.0 and 0.1.1 ignore both files.

## What runs in a shared game

| Runs | Stays off |
|---|---|
| Ground colours, pulse, burned ground, frost, darkness and light. New state flags take effect on the next game hour | Borders, terrain, closed states, ways between provinces, land in stages |
| Water colours, a local cursor light and the weather overlay when their shaders load | Speed changes, one-shot `hse_pause` and restrictions on manual pause |
| In a normal launch, the host alone can request `hse_pause_hold` | Pause holds in visual mode or on clients. The solo lesson extension stays off for everyone in shared play |
| Your date text | |
| Changes to windows (`interface`, `gfx`, `localisation`) | All `hse_on_` actions |
| | Films, camera, campaign memory, Lua, orders to units, drops, war goals, messages, combat lines |

Restart the game before you join or host if you played a private campaign first. Borders and terrain that it changed are put back when the shared map opens. A way between two provinces stays in the game's memory as a closed one until you quit.

The log in `%LOCALAPPDATA%\hoi4-script-extender\hse.log` says `SHARED GAME: rules are off` in the first hour.

The [pause hold](../examples/event_controls/README.md#pause-while-a-window-is-open) uses the same game command as the host's space key. Clients send nothing. A change of host or loading a save ends ownership. Clear the global flag on every exit from the window. All players must run identical script irrespective of their local feature trigger. This host path has not been tested in a real shared session.

For a compatibility trial, compare checksums with a second computer without the extender, try joining in both directions, advance at least ten game days and reload together. Check both logs for desynchronization. There are no verified results for that combination yet.

## For mod authors

The `hse_feature_` trigger of a rule can say "yes" in a shared game while the rule does nothing, because the game reads the trigger files before anybody joins a game. Do not let a game depend on it:

- Set your picture flags on every computer, without asking a trigger first.
- Give each rule a way that works without the extender. With `hse-shared.txt` the trigger says "no" and that way runs.
- To stop using a rule by yourself, ask for a second human country, for example `any_other_country = { is_ai = no }`. It misses players who share one country.
- Never test an `hse_` trigger whose file your mod does not ship unpacked and unchanged.

`python scripts/shared_check.py <mod folder>` lists missing trigger files, rule calls and positive checks that stay false in visual mode. For example, put `set_state_flag = { flag = hse_ground_glow_green value = 60 }` in the same state effect on every computer. If you wrap it in `hse_feature_ground = yes`, visual mode never sees the flag.
