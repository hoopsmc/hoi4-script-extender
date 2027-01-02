# Windows, Linux and macOS

| Download | For | Holds |
|---|---|---|
| `HOI4-Script-Extender-Setup.exe` | Windows x64 | The installer |
| `hoi4-script-extender-0.4.0-windows-x64.zip` | Windows x64 | `winmm.dll`, examples and docs |
| `hoi4-script-extender-0.4.0-linux-macos-portable.zip` | Linux and macOS | A Python tool that prepares a second local mod |
| `SHA256SUMS.txt` | All | Checksums of the three files |

The native Linux and macOS games get **no in-game ability**. Every `hse_` trigger answers no there and on-actions stay idle, so a mod plays its ordinary fallback. A save made with the extender keeps its flags, which have no effect without it.

The portable tool changes text before launch, for one unpacked mod. It edits `interface/*.gui` and the mod's own scripted effects. It cannot edit shaders, combine several mods or add anything at run time. See [its instructions](../portable/README.md).

Running the Windows version of the game under Proton with the Windows `winmm.dll` has not been tried. Treat it as unsupported.

## Abilities

"Yes" means included in the download. What was seen in a game stands under "How sure" for each ability, linked from [ABILITIES.md](ABILITIES.md).

| What it does | Trigger | Windows | Linux and macOS |
|---|---|---|---|
| A province changes controller | `hse_feature_province_captured` | Yes | Missing |
| Land battle starts, is won, is lost | `hse_feature_battles` | Yes | Missing |
| Technology finished | `hse_feature_technology` | Yes | Missing |
| Focus chosen | `hse_feature_focus_start` | Yes | Missing |
| Focus finished | `hse_feature_focus` | Yes | Missing |
| Building level finished | `hse_feature_construction` | Yes | Missing |
| Building destroyed | `hse_feature_construction` | Yes | Missing |
| Division removed or deployed | `hse_feature_divisions` | Yes | Missing |
| Ship sunk | `hse_feature_naval` | Yes | Missing |
| Naval battle won or lost | `hse_feature_naval` | Yes | Missing |
| Decision taken | `hse_feature_decisions` | Yes | Missing |
| Trade ordered | `hse_feature_trade` | Yes | Missing |
| States of a war goal | `hse_feature_war_goals` | Yes | Missing |
| Close or open a state | `hse_feature_map` | Yes | Missing |
| Raise or sink one stage of a prepared island (experimental) | `hse_feature_land` | Yes | Missing |
| Change a state's terrain | `hse_feature_map` | Yes | Missing |
| Change one province's terrain | `hse_feature_province_terrain` | Yes | Missing |
| Close a border | `hse_feature_border` | Yes | Missing |
| Open an impassable border | `hse_feature_border` | Yes | Missing |
| Colour the ground of a state | `hse_feature_ground` | Yes | Missing |
| Pulse a red or blue glow at the edge of a state | `hse_feature_ground` | Yes | Missing |
| Give a state a pulsing gold edge | `hse_feature_ground_gold` | Yes | Missing |
| Give a state a green edge | `hse_feature_ground_glow` | Yes | Missing |
| Pulse while the game is paused | `hse_feature_ground_pulse` | Yes | Missing |
| Pass a light from state to state | `hse_feature_ground_wave` | Yes | Missing |
| Spread light from a neighbouring state | `hse_feature_ground_spread` | Yes | Missing |
| Move the snow line | `hse_feature_ground_snowline` | Yes | Missing |
| Show weather over a state | `hse_feature_ground_weather` | Yes | Missing |
| Play a spatial sound effect at a map position | `hse_feature_positioned_sound` | Yes | Missing |
| Light the map around the pointer | `hse_feature_cursor_light` | Yes | Missing |
| Send a wave of colour along a river, lake or sea | `hse_feature_water` | Yes | Missing |
| Way between far provinces (experimental) | `hse_feature_tunnel` | Yes | Missing |
| Set the game speed each hour | `hse_feature_time` | Yes | Missing |
| Hold a speed for an event | `hse_feature_speed_lock` | Yes | Missing |
| Temporarily prevent manual pausing | `hse_feature_no_pause` | Yes | Missing |
| Pause once | `hse_feature_time` | Yes | Missing |
| Hide or replace the date | `hse_feature_time` | Yes | Missing |
| Set organisation to zero for your divisions in land battles | `hse_feature_battle_orders` | Yes | Missing |
| Set organisation to zero for enemy divisions in land battles | `hse_feature_battle_orders` | Yes | Missing |
| Plan a parachute landing | `hse_feature_drop` | Yes | Missing |
| Change strength or organisation in battle | `hse_feature_battle_orders` | Yes | Missing |
| Hide messages | `hse_feature_messages` | Yes | Missing |
| Production lines down to 0 factories | `hse_feature_lines` | Yes | Missing |
| Change a window or other text file of the game without replacing it | `hse_feature_insertions` | Yes | Different. Before launch only, with the [portable tool](../portable/README.md) |
| Visit a list of places and return to the original view | `hse_feature_scene` | Yes | Missing |
| Time narration and effects while moving several models | `hse_feature_scene_cues` | Yes | Missing |
| Carry a map model along the camera route | `hse_feature_scene` | Yes | Missing |
| Play a camera path | `hse_feature_camera` | Yes | Missing |
| Keep a solo lesson paused across a save | `hse_feature_guide_pause` | Yes | Missing |
| Pause until a window closes | `hse_feature_pause_hold` | Yes | Missing |
| Recall a choice in a later campaign | `hse_feature_campaign_memory` | Not in the download, needs your own build | Missing |
| Write logic in Lua | `hse_feature_lua` | Yes | Missing |
| Ask the map from Lua | `hse_feature_lua_map` | Yes | Missing |
| Control windows from Lua | `hse_feature_lua_windows` | Yes | Missing |
| A click on the map | `hse_feature_map_clicks` | Yes | Missing |
| The land in the middle of the view | `hse_feature_camera_land` | Yes | Missing |
| Change the real weather | `hse_feature_state_weather` | Yes | Missing |
| Colour a river from source to mouth | `hse_feature_river_colour` | Yes | Missing |
| Map effects by value | `hse_feature_map_values` | Yes | Missing |
| Mark one division and hold it | `hse_feature_division_mark` | Yes | Missing |
| Figures beside a marked division | `hse_feature_companions` | Yes | Missing |
| Point at a button in a lesson | `hse_feature_guide_pointer` | Yes | Missing |
| Shake the view | `hse_feature_camera_shake` | Yes | Missing |
