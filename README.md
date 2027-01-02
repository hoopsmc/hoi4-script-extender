<p align="center">
  <img src="https://raw.githubusercontent.com/hoopsmc/hoi4-script-extender/main/docs/images/logo.png" width="96" height="96" alt="HOI4 Script Extender">
</p>

<h1 align="center">HOI4 Script Extender</h1>

<p align="center">
  Gives <em>Hearts of Iron IV</em> mods abilities the game’s own script does not have: new moments to react to, a map that changes, light and weather, camera scenes, windows and rules of your own.<br>
  <b>In-game abilities need Windows and the Hearts of Iron IV 1.20.3 open beta on Steam.</b><br>
  <a href="docs/PLATFORMS.md">What Linux and macOS get</a>
</p>

<p align="center">
  <a href="https://hoi4factory.app"><img src="https://hoi4factory.app/img/workshop/cards/website.gif" width="100%" alt="HOI4 Factory website"></a>
  <a href="https://hoi4factory.app/wiki/tools/script-extender"><img src="https://hoi4factory.app/img/workshop/cards/docs.gif" width="100%" alt="Documentation"></a>
  <a href="https://discord.gg/rAXesGcT2t"><img src="https://hoi4factory.app/img/workshop/cards/discord.gif" width="100%" alt="HOI4 Factory Discord"></a>
  <a href="https://www.youtube.com/@ChaosRedux"><img src="https://hoi4factory.app/img/workshop/cards/youtube.gif" width="100%" alt="Chaos Redux on YouTube"></a>
</p>

<p align="center">
  <a href="https://github.com/hoopsmc/hoi4-script-extender/releases/latest"><img alt="Download" src="https://img.shields.io/github/v/release/hoopsmc/hoi4-script-extender?label=Download&logo=github&color=2ea44f"></a>
  <a href="LICENSE"><img alt="License" src="https://img.shields.io/github/license/hoopsmc/hoi4-script-extender"></a>
  <a href="https://steamcommunity.com/sharedfiles/filedetails/?id=3864353188"><img alt="Steam Workshop" src="https://img.shields.io/badge/Steam-Workshop-1b2838?logo=steam&logoColor=white"></a>
  <a href="https://ko-fi.com/hoopsmccann"><img alt="Ko-fi" src="https://img.shields.io/badge/Ko--fi-Support%20the%20Project-ff5e5b?logo=kofi&logoColor=white"></a>
  <a href="https://github.com/hoopsmc/hoi4-script-extender/issues"><img alt="Issues" src="https://img.shields.io/badge/Bugs%20%26%20Ideas-Issues-24292f?logo=github&logoColor=white"></a>
</p>

Only [install the extender](#install-and-remove) if your mod requires it. A [ten-line example](#a-mod-in-ten-lines) shows how to use it in a mod.

<p align="center">
  <a href="docs/images/volcanic-crater.png"><img src="docs/images/volcanic-crater.png" width="100%" alt="A glowing volcanic crater beside a walled town in a total conversion"></a><br>
  <em>A volcano beside a walled town in a total conversion</em>
</p>

## What a mod can do

Each example pairs the result in the game with the script behind it.

<table>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-two.mp4"><img src="docs/images/two.webp" width="312" align="left" alt="A red glow around Berlin and a blue glow around Dresden light up on the map"></a>
      <b>Give each side a colour</b><br>
      Brandenburg glows red and Saxony blue. Where they meet the light mixes.
      <br clear="all"><pre>64 = { set_state_flag =
  hse_ground_glow_red }
65 = { set_state_flag =
  hse_ground_glow_blue }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-war.mp4"><img src="docs/images/war.webp" width="312" align="left" alt="In Ethiopia states glow red as battles start, and one turns to ash when its battle is won"></a>
      <b>Mark active battles on the map</b><br>
      New on-actions report every battle. Here a state in Ethiopia glows red when a battle starts in it and turns to ash when the battle is won.
      <br clear="all"><pre>hse_on_battle_started = {
  effect = { FROM.FROM = {
    set_state_flag =
      hse_ground_glow_red
  } }
}</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-frost.mp4"><img src="https://hoi4factory.app/img/workshop/extender-frost.gif" width="312" align="left" alt="Frost covers Italy from the Alps to the south"></a>
      <b>Let winter arrive</b><br>
      The mod sets <code>hse_ground_frost</code> one state at a time as winter spreads south through Italy. It clears the flag in spring.
      <br clear="all"><pre>158 = { set_state_flag = {
  flag = hse_ground_frost
  value = 80
} }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-ultimatum.mp4"><img src="docs/images/ultimatum.webp" width="312" align="left" alt="Red and blue light on both sides of the Rhine"></a>
      <b>Show a border before it breaks</b><br>
      Blue on one bank of the Rhine, red on the other. The player sees the crisis before the ultimatum arrives.
      <br clear="all"><pre>42 = { set_state_flag =
  hse_ground_glow_red }
28 = { set_state_flag =
  hse_ground_glow_blue }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-burned.mp4"><img src="docs/images/burned.webp" width="312" align="left" alt="Burned ground spreads across Spain, seen from near"></a>
      <b>Leave burned ground behind</b><br>
      Fire crosses Spain from the south. The ash follows hills, rivers and roads.
      <br clear="all"><pre>41 = { set_state_flag = {
  flag = hse_ground_burned
  value = 80
} }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-closed.mp4"><img src="docs/images/closed.webp" width="312" align="left" alt="Red states along the front in Ethiopia turn blue when the front closes"></a>
      <b>Close a front</b><br>
      Red states are fighting. Then the script closes the states along the front and paints them blue. No new battle begins there.
      <br clear="all"><pre>842 = { set_state_flag =
  hse_closed }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="docs/images/rome.webp"><img src="docs/images/rome.webp" width="312" align="left" alt="Frost covers the land around Rome"></a>
      <b>Cover a city in frost</b><br>
      A closer view shows frost reaching Rome.
      <br clear="all"><pre>2 = { set_state_flag = {
  flag = hse_ground_frost
  value = 80
} }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="https://hoi4factory.app/blog/hoi4-script-extender/loop-london.mp4"><img src="docs/images/london.webp" width="312" align="left" alt="Darkness spreads from London to Wales"></a>
      <b>Turn the lights out</b><br>
      Darkness starts in London and moves west.
      <br clear="all"><pre>126 = { set_state_flag = {
  flag = hse_ground_dark
  value = 80
} }</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="docs/images/date.webp"><img src="docs/images/date.webp" width="312" align="left" alt="The date in the top bar reads Siege, day 1, then day 2"></a>
      <b>Write your own date</b><br>
      The top bar shows a text of the mod instead of the date.
      <br clear="all"><pre>set_global_flag =
  hse_date_text_siege_day_1</pre>
    </td>
  </tr>
  <tr>
    <td>
      <a href="docs/images/speed.webp"><img src="docs/images/speed.webp" width="312" align="left" alt="The pointer presses the speed button and the speed does not change"></a>
      <b>Hold the game speed</b><br>
      The player presses the button and the speed stays where the mod wants it.
      <br clear="all"><pre>set_global_flag = {
  flag = hse_speed
  value = 2
}</pre>
    </td>
  </tr>
</table>

### More scripting options

<table>
  <tr>
    <td>
      <img src="docs/images/x-events.webp" width="312" align="left" alt="An on-action for a started battle and the line it wrote into game.log">
      <b>React to what happens</b><br>
      More on-actions tell of a battle won or lost, a province taken, a ship sunk, a focus or decision chosen and a trade ordered.<br><br><i>These are seen in the game. <a href="docs/ABILITIES.md#moments">All of them</a>.</i>
    </td>
  </tr>
  <tr>
    <td>
      <img src="docs/images/x-map.webp" width="312" align="left" alt="Script that closes Iceland and turns it into marsh, and the lines in hse.log">
      <b>Shape the map</b><br>
      Close or open a state, change terrain, close the border between two provinces or open an impassable one.<br><br><i><a href="docs/ABILITIES.md#world">What is confirmed for each</a>.</i>
    </td>
  </tr>
  <tr>
    <td>
      <img src="docs/images/x-rules.webp" width="312" align="left" alt="Script that locks the game speed, hides the date and leaves every battle">
      <b>Set the rules</b><br>
      Lock the game speed, pause once, hide the date or hide messages.<br><br><i><a href="docs/ABILITIES.md#rules-and-screen">What was seen in the game</a>.</i>
    </td>
  </tr>
  <tr>
    <td>
      <img src="docs/images/x-window.webp" width="312" align="left" alt="An insertion file that moves and shrinks a part of the alert window">
      <b>Change game windows</b><br>
      A mod adds its lines to a window of the game without replacing the file, so several mods can change the same one.<br><br><i>Seen in the game. <a href="docs/ABILITIES.md#insertions">Insertions</a>.</i>
    </td>
  </tr>
  <tr>
    <td>
      <b>Write logic in Lua</b><br>
      One line in a decision, focus or event calls a Lua function of your mod. It reads and sets variables, runs the game's own effects and triggers, asks the map for neighbours, distances and roads, and controls windows.
      <br clear="all"><pre>complete_effect = { lua = "council.reward" }
available = { lua = "hoi4.get('num_of_factories') > 5" }</pre>
      <i><a href="docs/LUA.md">Lua in your script files</a>. What was seen in the game stands in the <a href="docs/abilities/lua.md">ability list</a>.</i>
    </td>
  </tr>
</table>

> [!IMPORTANT]
> **Open beta 1.20.3.** Version 0.4.0 runs on Windows x64 with the Hearts of Iron IV **1.20.3.0.bb4c (9926)** Steam open beta. Other builds leave the extensions off. Back up your saves first. The Linux and macOS download is a [small preparation tool](docs/PLATFORMS.md) with no in-game abilities.

In a shared game every player needs the same version of the extender and the same mods. Multiplayer is unverified. Changes to files as the game reads them may affect the checksum.

Shared games disable rules, films and Lua. [Visual mode](docs/MULTIPLAYER.md) leaves trigger files unchanged and displays local map effects from existing flags. Joining a player without the extender and staying in sync remain unverified.

## A mod in ten lines

Give a country one percentage point of war support after each land battle it wins. Save this as `common/on_actions/my_battles.txt` in your mod.

```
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

To turn off the whole extender for a launch, close the game and put an empty `hse-disabled.txt` beside `hoi4.exe`. Remove that marker to turn it on again. Versions 0.1.0 and 0.1.1 ignore the marker.

## For mod authors

Build [a rising island](docs/LAND.md), [spread a light or set local snow](docs/LIGHT.md), or follow [a camera route](examples/scenes/README.md) with [a moving model](examples/object/README.md). [Hold the clock for a choice or play a sound at a place](examples/event_controls/README.md), or [keep a lesson paused](examples/guide/README.md).

To mark the two German states in the picture at the top, copy `hse_present.txt` and `hse_feature_ground.txt` from [the world demo](demo-mod/hse_world_demo/common/scripted_triggers/) into your unpacked mod's `common/scripted_triggers/`. Keep the files unchanged. Put this in an event option and let one game hour pass.

```text
if = {
  limit = {
    hse_feature_ground = yes
  }
  64 = {
    set_state_flag =
      hse_ground_glow_red
  }
  65 = {
    set_state_flag =
      hse_ground_glow_blue
  }
}
```

Use `clr_state_flag` with the same names to remove the glow. The trigger answers no when the feature is absent. Use `else` for a fallback.

[Abilities](docs/ABILITIES.md) lists each feature, its trigger and what has been seen in a game. Tools can read [the same list as JSON](docs/abilities.json). To try a mod in `demo-mod/`, copy its folder and matching `.mod` file to `Documents\Paradox Interactive\Hearts of Iron IV\mod` and enable it in your playset. See [the interface](docs/INTERFACE.md) for shared windows and [writing a module](docs/MODULES.md) for adding an ability.

## How it works

The game loads the local `winmm.dll` at startup. It forwards multimedia calls to Windows, checks the executable against a known SHA-256 digest and checks the code and pointers it uses before installing hooks. If the build is unknown, it skips the hooks. The extender applies edits as the game reads files. It leaves `hoi4.exe` and the mod's source files untouched. The release loads no [native mod code](docs/INTERFACE.md#native-parts).

## Build

On Windows with Rust, the Visual Studio build tools and Python 3, run these commands in PowerShell from a checkout.

```powershell
$env:CARGO_PROFILE_RELEASE_PANIC = 'unwind'
cargo build --release --locked `
  --examples --features scene,lua
cargo build --release --locked `
  --features scene,lua
$previousProfile = $env:HSE_TEST_PROFILE
$env:HSE_TEST_PROFILE = "$PWD\target\release"
cargo test --release --locked --features scene,lua --target-dir target/tests
$env:HSE_TEST_PROFILE = $previousProfile
python scripts/abilities.py `
  --check
cargo test --release --locked `
  --manifest-path `
  setup/Cargo.toml
cargo build --release --locked `
  --manifest-path `
  setup/Cargo.toml
python scripts/package.py
python scripts/package_portable.py `
  portable-release
```

The DLL is in `target/release/`. Tests that need the game read the installed files without starting the game and skip those checks if the files are absent. Packaging writes the ZIP and installer to `dist/`.

## HOI4 Factory tools

The wiki has a guide to [this tool](https://hoi4factory.app/wiki/tools/script-extender) and to [all the others](https://hoi4factory.app/wiki/tools). The [changelog](docs/CHANGELOG.md) lists what each version changed.

| Tool | What it does | How to get it |
| --- | --- | --- |
| [HOI4 Agentic Setup](https://github.com/hoopsmc/HOI4-Mod-Setup) | Prepares a new or existing mod for AI agents, installs the tools and keeps them updated. | [Desktop app](https://hoi4factory.app/downloads) or [browser ZIP export](https://hoi4factory.app/setup/) |
| [Agentic HOI4 Modding](https://github.com/hoopsmc/Agentic-HOI4-Modding) | Teaches a coding agent to plan, build and test a whole mod, with skills, specialist agents, an offline wiki and checks. | [Desktop](https://hoi4factory.app/downloads) or [browser Setup](https://hoi4factory.app/setup/) |
| [HOI4 Agent Tools](https://github.com/hoopsmc/hoi4-agent-tools) | Looks up script, finds errors, edits and draws maps, focus trees, technologies, windows and events, and tests mechanics. | [Desktop Setup](https://hoi4factory.app/downloads) |
| [HOI4 Imagegen](https://github.com/hoopsmc/hoi4-imagegen-mcp) | Makes all the art of a mod: icons, portraits, flags, event pictures, unit counters, buildings, interface skins and animated sprites. | [Desktop Setup](https://hoi4factory.app/downloads) |
| [HOI4 ComfyUI Portrait Workflow](https://github.com/hoopsmc/comfyui-hoi4-portraits) | Makes painted leader portraits from photos or descriptions, restores old photos and exports single pictures or whole folders. | [Desktop Setup](https://hoi4factory.app/downloads) with ComfyUI or RunPod |
| [HOI4 Blender Tools](https://github.com/hoopsmc/hoi4-blender-tools) | Opens, edits, checks, previews and exports the game’s 3D models and animations. | [Desktop Setup](https://hoi4factory.app/downloads)’s 3D workflow or separate add-on |
| [HOI4 Live Tools](https://github.com/hoopsmc/HOI4-Live-Tools) | Lets an agent use the running game: test a mod, read the campaign, give orders like a player and play whole campaigns. | [Desktop Setup](https://hoi4factory.app/downloads) on Windows and macOS. Separate Linux reader |
| [HOI4 Script Extender](https://github.com/hoopsmc/hoi4-script-extender) | Gives mods abilities the game’s own script does not have: new moments to react to, map changes, light and weather, camera scenes, windows and rules. | [Downloads and supported platforms](https://github.com/hoopsmc/hoi4-script-extender/releases/latest) |
| [HOI4 Engine Accelerator](https://github.com/hoopsmc/hoi4-engine-accelerator) | Explores a faster game simulation for test campaigns with the same outcome. | Experimental, no release yet |
| [ChaosX Bot](https://github.com/hoopsmc/chaosx-discord-bot) | Answers questions about Chaos Redux and Factory tools in Discord. | Separate Discord bot |

## License

[MIT](LICENSE). [NOTICE](NOTICE) lists the libraries and project credits. Screenshots are from Hearts of Iron IV. Hearts of Iron IV is a trademark of Paradox Interactive AB. This is an independent project, not affiliated with or endorsed by Paradox Interactive.
