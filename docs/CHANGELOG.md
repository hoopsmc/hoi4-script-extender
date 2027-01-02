# Changelog

## 0.4.0

Windows x64, Hearts of Iron IV 1.20.3.0.bb4c (9926). Another game build leaves the extender off. Back up your saves before updating.

[Lua in your script files](LUA.md): one line in an effect or a trigger calls a Lua function of your mod. It reads and sets variables, runs the game's own effects and triggers, writes its own tooltip and [asks the map](LUA.md#ask-the-map) for neighbours, distances, roads and connected regions. Single player only.

[Windows from Lua](LUA.md#windows): clicks, hover, wheel, keys, labels and pictures of a named control, in a window of the game or of a mod.

[A lesson can point at a button](../examples/guide/README.md). The mouse pointer travels to it, also when the window moved.

[Map values](MAP_VALUES.md) hand up to 32 numbers from variables and flags to the map shaders while the game runs, and one line tints the land by such a number.

[Marks on one division](../examples/division_mark) stay in the save, and a marked division can be held where it stands. [A figure](../examples/companions), such as a horse or a banner, can go beside it.

[Clicks on the map](../examples/map_clicks) reach a mod at once, also while the game is paused, and a right click can be taken from the game. A mod can also follow [the land under the camera](../examples/camera_land).

[Your mod's errors in the game](ERRORS.md): with `-debug` the game shows a list of your script errors and reads changed files again.

[Weather, river colours and a shaking view](../examples/event_controls/README.md) for events.

[Find where the game crashed](CRASH.md) with a small Python script that reads the crash folder.

A shader insertion that calls a function this version does not have stays out, and the log names the function. Before, the game drew no ground at all. A mod can also ask first with `#ifdef HSE_CURSOR_AVAILABLE`.

The last caption of a film leaves when the camera starts its flight back to the player's view.

Lua inside the game's own files, its automatic tooltips and the reload of game files build on reClausewitz by Ropyxa, used with permission.

[The ability list](ABILITIES.md) says for each ability whether it was seen in the game.

To update, close the game and run the 0.4.0 setup program or replace `winmm.dll` with the one in the ZIP.

## 0.3.0

Windows x64, Hearts of Iron IV 1.20.3.0.bb4c (9926). Another game build leaves the extender off. Back up your saves before updating.

[Longer films](../examples/scenes/README.md) run for up to ten minutes. Timed captions, narration and effects follow the scene clock, several models can travel with the camera and Skip stays in one place. The new trigger is `hse_feature_scene_cues`.

[Camera paths](../examples/camera/README.md) support 1,024 shots across mods and files up to 8 MiB each. A bad path produces one log entry and leaves the other shots available. When two paths share a name, the first valid one wins. Version 0.2.0 [turns the whole camera off](../examples/camera/README.md#older-versions) above 64 paths.

A [pause hold](../examples/event_controls/README.md#pause-while-a-window-is-open) waits for a choice for up to 120 real seconds. A [solo lesson](../examples/guide/README.md) can keep its pause longer and ask for it again after loading. Space and the pause button still work. Shared play is unverified.

[A sound at a map position](../examples/event_controls/README.md#sound-at-a-place) plays through the game's own 3D audio.

Loading a solo save now lifts a manual pause restriction.

The examples for holding a speed and preventing a pause now set their flags directly. The effects with values in braces from 0.2.0 never worked, because the game does not pass values to a scripted effect.

A first [portable tool for Linux and macOS](PLATFORMS.md) prepares interface and scripted effect changes as a separate local mod before launch. It runs none of the Windows features.

Pause holds, timed lessons, sounds and film timing have passed tests without the game. Check [the ability list](ABILITIES.md) for what has been seen in a game.

To update from an earlier version, close the game and run the 0.3.0 setup program or replace `winmm.dll` with the one in the ZIP.

## 0.2.0

Updated the Windows x64 build for Hearts of Iron IV 1.20.3.0.bb4c (9926). A different game build leaves the extender off.

[Temporary event controls](../examples/event_controls/README.md) let an event hold a speed or prevent manual pausing for a limited number of game days. The two requests work independently. [Cursor light](CURSOR_LIGHT.md) adds a beam that follows the local pointer during a darkness event.

In a shared game every player needs the same version of the extender and the same mods. Multiplayer is unverified. Changes to files as the game reads them may affect the checksum.

An empty `hse-shared.txt` beside `hoi4.exe` selects experimental [visual mode](MULTIPLAYER.md) at startup. It leaves trigger files unchanged. `scripts/shared_check.py` lists places where a mod depends on extender rules. Joining players without the extender remains unverified.

To disable the entire extender before a launch, place `hse-disabled.txt` beside `hoi4.exe`. Version 0.2.0 checks this marker before activating modules, file changes or updates.

To update from 0.1.0 or 0.1.1, run the 0.2.0 setup program or replace `winmm.dll` with the one in the ZIP. Use the new setup program to remove 0.2.0 as well. Earlier installers do not recognize the new DLL.

### Map changes

- Raise and sink a prepared chain of empty states from a decision, event or focus reward. Each island keeps its stage in the save.
- Build [Talvyr Shoal](LAND.md) locally or generate the effects and checks for your own map. Use the new trigger `hse_feature_land` to check support.
- Start with a populated harbour and four adjoining states using `--country TLV`. A successful setback reopens the corresponding national focus.
- A submerged province remains in the map. A ship cannot cross it. Keep inhabited states and permanent buildings outside the changing area.

### Effects for modders

- Send a wave of colour along a river or across a lake or sea. The [Nile example](../examples/water/nile.txt) follows both the White Nile and the Blue Nile.
- Add a green or gold glow, send a wave through neighbouring states or let a tint spread over several days. The [light guide](LIGHT.md) lists the flags and shows how to clear them.
- Set a seasonal snow line or show local fog, cloud, falling snow or ash. These effects change the picture and leave simulation weather alone.
- The optional scene build follows a fixed or numbered path, carries a scripted model and returns the camera. A mod can react at each selected stop or each state boundary. Keep an ordinary event path for players without that feature.

## 0.1.1

Supports the Hearts of Iron IV 1.20.3.0.bb4c (9926) Steam open beta on Windows x64. For 1.20.3.0.ffbb (02c5), use version 0.1.0.

When a mod closes or opens a state or a border, the game may keep showing the previous line. The rule changes at once. The drawn border line follows when the game next redraws it.

In a shared game every player needs the same version of the extender and the same mods. This is new and not tested yet, and in 0.1.1 the effects pause in shared games. Changes to files as the game reads them may affect the checksum.

## 0.1.0

First public release for Windows x64, Hearts of Iron IV 1.20.3.0.ffbb (02c5).

### Mod features

- Run an effect when a province changes hands, a battle ends or a country selects a focus.
- Open or close a border, change terrain and mark states with frost, burned ground or a red or blue glow.
- Add a button or change a property in a shared window without replacing the whole file.
- Check individual features with scripted triggers. The [ability list](ABILITIES.md) gives the syntax and the evidence for each one.

### Installation

- Install with the Windows setup program or copy `winmm.dll` from the ZIP into the game directory. Updates are manual.
- The extender checks the game build at startup and reports which features are available in `%LOCALAPPDATA%\hoi4-script-extender\hse.log`.
- Close the game before removal. A save can retain the results of a mod's actions. Keep a backup.

### Known limits

- Use unpacked mods for feature checks. Trigger files in archives can still answer no when an on-action is active.
- Shallow water next to tinted land can show stepped edges. The tint itself changes the appearance of the map and leaves terrain values alone.
