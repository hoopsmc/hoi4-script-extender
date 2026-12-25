# HOI4 Script Extender

Give a country war support when it wins a battle, close a pass for the winter or mark an objective on the map. A mod can do all three with ordinary Hearts of Iron IV script and the extender.

<p><img src="docs/images/brandenburg-and-saxony.png" width="49%" alt="Brandenburg glows red around Berlin and Saxony glows blue around Dresden."> <img src="docs/images/abruzzo-and-lazio.png" width="49%" alt="Burned ground in Abruzzo meets frost in Lazio."></p>

*Two views from a test campaign. State flags give Brandenburg and Saxony a red and blue glow and cover central Italy in ash and frost.*

> [!IMPORTANT]
> Version **0.1.0** supports **Windows x64, single player** on the Hearts of Iron IV **1.20.3.0.ffbb (02c5)** Steam open beta. Other builds leave the extensions off. Back up your saves first.
>
> Before multiplayer, close the game, remove the extender and disable mods that require it. A mod can still see a positive trigger in a shared game. Changes to files as the game reads them may affect the checksum. Multiplayer compatibility has not been verified.

## Install and remove

Install the extender if a mod you play asks for it.

1. Close the game. If another tool owns `winmm.dll` next to `hoi4.exe`, leave it in place. The two files cannot share that name.
2. Run `HOI4-Script-Extender-Setup.exe` from the release, or copy `winmm.dll` from the zip next to `hoi4.exe` yourself. These files are unsigned. Automatic updates are off.
3. Start the game. Check `%LOCALAPPDATA%\hoi4-script-extender\hse.log` for **ON** with the game version or **OFF** with the reason. Even when the extender is on, the log can name individual features that stayed off.

To remove it, close the game and uninstall **HOI4 Script Extender** from Installed apps. For a manual installation, remove only the DLL you copied. Restart the game to clear in-memory changes.

An existing save can keep flags, orders, territory changes and the results of effects. Removing the extender cannot undo those results. Keep the mods and map the save needs. Use a backup if you want to return to an earlier campaign.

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

Put this in an on-action file to give a country one percentage point of war support after each land battle it wins.

```
on_actions = {
	hse_on_battle_won = {
		effect = {
			add_war_support = 0.01
		}
	}
}
```

Without the extender the on-action stays idle. [Abilities](docs/ABILITIES.md) lists each feature, its trigger and what has been seen in a game. Tools can read [the same list as JSON](docs/abilities.json).

To try a mod in `demo-mod/`, copy its folder and matching `.mod` file to `Documents\Paradox Interactive\Hearts of Iron IV\mod` and enable it in your playset. See [the interface](docs/INTERFACE.md) for shared windows and [writing a module](docs/MODULES.md) for adding an ability.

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

The DLL is in `target/release/`. Tests that need the game read the installed files without starting the game and skip those checks if the files are absent. Packaging writes the zip and installer to `dist/`.

## Releases and license

See the [changelog](docs/CHANGELOG.md) for what ships in each version. The extender uses the [MIT license](LICENSE). [NOTICE](NOTICE) lists the libraries and project credits. Screenshots are from Hearts of Iron IV. This project is independent of Paradox Interactive.
