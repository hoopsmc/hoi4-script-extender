<p align="center">
  <img src="https://raw.githubusercontent.com/hoopsmc/hoi4-script-extender/main/docs/images/logo.png" width="96" height="96" alt="HOI4 Script Extender">
</p>

<h1 align="center">HOI4 Script Extender</h1>

<p align="center">
  Lets <em>Hearts of Iron IV</em> mods react to battles, close borders and change the ground with ordinary script.
</p>

<p align="center">
  <a href="https://hoi4factory.app"><img alt="Website" src="https://img.shields.io/badge/Website-hoi4factory.app-1f6feb"></a>
  <a href="https://github.com/hoopsmc/hoi4-script-extender/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/hoopsmc/hoi4-script-extender?label=Download&logo=github&color=2ea44f"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/github/license/hoopsmc/hoi4-script-extender"></a>
  <a href="https://discord.gg/rAXesGcT2t"><img alt="Discord" src="https://img.shields.io/badge/Discord-Join%20Community-7289da?logo=discord&logoColor=white"></a>
  <a href="https://www.youtube.com/@ChaosRedux"><img alt="YouTube" src="https://img.shields.io/badge/YouTube-Chaos%20Redux-ff0000?logo=youtube&logoColor=white"></a>
  <a href="https://ko-fi.com/hoopsmccann"><img alt="Ko-fi" src="https://img.shields.io/badge/Ko--fi-Support%20the%20Project-ff5e5b?logo=kofi&logoColor=white"></a>
  <a href="https://github.com/hoopsmc/hoi4-script-extender/issues"><img alt="Issues" src="https://img.shields.io/badge/Bugs%20%26%20Ideas-Issues-24292f?logo=github&logoColor=white"></a>
</p>

<p align="center">
  <a href="https://github.com/hoopsmc/hoi4-script-extender/releases/latest">Download</a> ·
  <a href="#what-a-mod-can-do">What a mod can do</a> ·
  <a href="#a-mod-in-ten-lines">Example</a> ·
  <a href="#install-and-remove">Install</a> ·
  <a href="docs/ABILITIES.md">Abilities</a> ·
  <a href="docs/CHANGELOG.md">Changelog</a>
</p>

## What a mod can do

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="docs/images/abruzzo-and-lazio.png"><img src="docs/images/card-ground.webp" width="100%" alt="Burned ground and frost on the map around Ancona"></a>
      <h3>Colour the ground</h3>
      A state flag covers a state in ash, frost or shadow. Here burned ground meets frost in central Italy. <sub>Seen in the game.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="docs/images/brandenburg-and-saxony.png"><img src="docs/images/card-glow.webp" width="100%" alt="A red glow around Berlin and a blue glow around Dresden"></a>
      <h3>Mark an objective</h3>
      A red or blue glow pulses at the edge of a state. Here Brandenburg is red and Saxony blue. <sub>Seen in the game.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>React to what happens</h3>
      New on-actions for a battle started, won or lost, a province changing hands, a ship sunk, a focus or decision taken and a trade ordered. <sub>These are seen in the game. <a href="docs/ABILITIES.md#moments">All of them</a>.</sub>
    </td>
    <td width="50%" valign="top">
      <h3>Shape the map</h3>
      Close or open a state, change terrain, close the border between two provinces or open an impassable one, all with flags. <sub><a href="docs/ABILITIES.md#world">What is confirmed for each</a>.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Rules and screen</h3>
      Lock the game speed, pause once, replace the date, order a retreat or hide messages. <sub>Tested without the game so far. <a href="docs/ABILITIES.md#rules-and-screen">Details</a>.</sub>
    </td>
    <td width="50%" valign="top">
      <h3>Change game windows</h3>
      A mod adds its lines to a window or other text file of the game without replacing the file, so several mods can change the same one. <sub>Seen in the game. <a href="docs/ABILITIES.md#insertions">Insertions</a>.</sub>
    </td>
  </tr>
</table>

> [!IMPORTANT]
> **Open beta 1.20.3.** Version 0.1.0 runs on Windows x64 with the Hearts of Iron IV **1.20.3.0.ffbb (02c5)** Steam open beta. Other builds leave the extensions off. Back up your saves first.

Multiplayer: every player needs the same version of the extender and the same mods. This is new and not tested yet. In 0.1.0 the effects pause in shared games.

## A mod in ten lines

Give a country one percentage point of war support after each land battle it wins.

```
# my_mod/common/on_actions/my_battles.txt
on_actions = {
    hse_on_battle_won = {
        effect = {
            add_war_support = 0.01
        }
    }
}

```

Without the extender the on-action stays idle. Use an unpacked mod.

## Install and remove

Install the extender if a mod you play asks for it.

1. Close the game. If another tool owns `winmm.dll` next to `hoi4.exe`, leave it in place. The two files cannot share that name.
2. Run `HOI4-Script-Extender-Setup.exe` from the [latest release](https://github.com/hoopsmc/hoi4-script-extender/releases/latest), or copy `winmm.dll` from the ZIP next to `hoi4.exe` yourself. These files are unsigned. Automatic updates are off.
3. Start the game. Check `%LOCALAPPDATA%\hoi4-script-extender\hse.log` for **ON** with the game version or **OFF** with the reason. Even when the extender is on, the log can name individual features that stayed off.

To remove it, close the game and uninstall **HOI4 Script Extender** from Installed apps. For a manual installation, remove only the DLL you copied. Restart the game to clear in-memory changes.

> [!NOTE]
> An existing save can keep flags, orders, territory changes and the results of effects. Removing the extender cannot undo those results. Keep the mods and map the save needs, or return to a backup.

## For mod authors

To mark the two German states shown above, copy `hse_present.txt` and `hse_feature_ground.txt` from [the world demo](demo-mod/hse_world_demo/common/scripted_triggers/) into your unpacked mod's `common/scripted_triggers/`. Keep the files unchanged. Put this in an event option and let one game hour pass.

```text
if = {
    limit = { hse_feature_ground = yes }
    64 = { set_state_flag = hse_ground_glow_red }
    65 = { set_state_flag = hse_ground_glow_blue }
}
```

Use `clr_state_flag` with the same names to remove the glow. The trigger answers no when the feature is absent. Use `else` for a fallback.

[Abilities](docs/ABILITIES.md) lists each feature, its trigger and what has been seen in a game. Tools can read [the same list as JSON](docs/abilities.json). To try a mod in `demo-mod/`, copy its folder and matching `.mod` file to `Documents\Paradox Interactive\Hearts of Iron IV\mod` and enable it in your playset. See [the interface](docs/INTERFACE.md) for shared windows and [writing a module](docs/MODULES.md) for adding an ability.

## How it works

The game loads the local `winmm.dll` at startup. It forwards multimedia calls to Windows, checks the executable against a known SHA-256 digest and checks the code and pointers it uses before installing hooks. If the build is unknown, it skips the hooks. The extender applies edits as the game reads files. It leaves `hoi4.exe` and the mod's source files untouched. The release loads no [native mod code](docs/INTERFACE.md#native-parts).

## Build

On Windows with Rust, the Visual Studio build tools and Python 3, run these commands from a checkout.

```
cargo build --release --locked --examples
cargo build --release --locked
cargo test --release --locked
python scripts/abilities.py --check
cargo test --release --locked --manifest-path setup/Cargo.toml
cargo build --release --locked --manifest-path setup/Cargo.toml
python scripts/package.py
```

The DLL is in `target/release/`. Tests that need the game read the installed files without starting the game and skip those checks if the files are absent. Packaging writes the ZIP and installer to `dist/`.

## Part of the Agentic HOI4 Modding workflow

Downloads and docs for all HOI4 Factory tools are on [hoi4factory.app](https://hoi4factory.app) ([docs.hoi4factory.app](https://docs.hoi4factory.app)).

<table>
  <tr>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/HOI4-Mod-Setup">HOI4 Agentic Setup</a></h3>
      The desktop app that prepares your mod for a coding agent and installs the tools.
    </td>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/Agentic-HOI4-Modding">Agentic HOI4 Modding</a></h3>
      Skills, specialist agents and an offline wiki for building mods with a coding agent.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/hoi4-agent-tools">HOI4 Agent Tools</a></h3>
      Builds and previews focus trees, events, interfaces and maps, and checks script.
    </td>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/HOI4-Live-Tools">HOI4 Live Tools</a></h3>
      Lets your agent test the mod in the running game.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/hoi4-imagegen-mcp">HOI4 Imagegen</a></h3>
      Focus icons, event pictures, portraits and flags at the sizes the game expects.
    </td>
    <td width="50%" valign="top">
      <h3><a href="https://github.com/hoopsmc/hoi4-blender-tools">HOI4 Blender Tools</a></h3>
      Open, edit, check and export the game's models and animations in Blender.
    </td>
  </tr>
</table>

## License

[MIT](LICENSE). [NOTICE](NOTICE) lists the libraries and project credits. Screenshots are from Hearts of Iron IV. Hearts of Iron IV is a trademark of Paradox Interactive AB. This is an independent project, not affiliated with or endorsed by Paradox Interactive.
