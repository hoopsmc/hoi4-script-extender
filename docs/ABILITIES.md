# Abilities for mod authors

Use the Windows x64 build for **1.20.3.0.bb4c (9926)**. Copy `hse_present.txt` and each `hse_feature_<module>.txt` you need from `demo-mod/*/common/scripted_triggers/` into your mod unchanged. They answer no until the extender recognizes the game and enables the feature. Put a fallback in `else`.

Two triggers have no row below. `hse_feature_terrain_filter` answers yes whenever `hse_feature_map` does. `hse_feature_native` belongs to [native parts](INTERFACE.md#native-parts) and the release loads none.

Use an unpacked mod. In a zipped mod all `hse_` trigger files still answer no, even when the extender fires the on-actions. A fallback can then run alongside the on-action.

Most flags take effect after a game hour. Advance the clock before checking them. The game saves flags, so a flag left in place can take effect again after the extender returns. Script effects already carried out can persist without it.

For [land in stages](LAND.md), use the generated files together. The island example builds its map locally.

The [light and weather guide](LIGHT.md) covers state colours, snow, weather and zoom. For a camera route, start with [a short journey](../examples/scenes/README.md) or [a moving model](../examples/object/README.md).

In a shared game every player needs the same version of the extender and the same mods. Multiplayer is unverified. Changes to files as the game reads them may affect the checksum.

In shared games the extender disables its rules. Triggers read at startup can still answer yes. [Visual mode](MULTIPLAYER.md) leaves those triggers unchanged for the whole launch.

“Seen in the game” means an earlier run exercised that feature. It does not certify every version or combination of mods. The other entries have offline coverage only. The tables come from [abilities.json](abilities.json).

## Moments

<!-- Moments -->

On_actions that the extender runs. "Time only" means: not for changes made by script while the game is paused.

| What it does | Line of script | Stub trigger | What to know | State |
|---|---|---|---|---|
| A province changes controller | `hse_on_province_captured` | `hse_feature_province_captured` | ROOT new controller, FROM old, FROM.FROM state. Advancing troops, not decisions, events, console or peace. Not in closed states. Time only | seen in the game |
| Land battle starts, is won, is lost | `hse_on_battle_started`, `_won`, `_lost` | `hse_feature_battles` | Once per country of a side. ROOT country, FROM first enemy, FROM.FROM state. Time only | seen in the game |
| Technology finished | `hse_on_technology_finished`, `..._finished_<technology>` | `hse_feature_technology` | ROOT country. Time only | tested without the game |
| Focus chosen | `hse_on_focus_started`, `..._started_<focus>` | `hse_feature_focus_start` | ROOT country. A choice made in pause arrives after the next hour | seen in the game |
| Focus finished | `hse_on_focus_finished`, `..._finished_<focus>` | `hse_feature_focus` | ROOT country, after the reward. Time only | tested without the game |
| Building level finished | `hse_on_building_finished`, `..._finished_<building>` | `hse_feature_construction` | ROOT builder, FROM state, once per level. Time only | tested without the game |
| Building destroyed | `hse_on_building_destroyed`, `..._destroyed_<building>` | `hse_feature_construction` | ROOT country holding the location, FROM state. Damage left no working level. Whether bombing counts is open. Time only | tested without the game |
| Division removed or deployed | `hse_on_division_destroyed`, `hse_on_division_deployed` | `hse_feature_divisions` | ROOT is the owning country. Reports battle losses, surrender, disbanding, scripted destruction or deletion, training and scripted creation. Transfers, ships, intel decoys and loading a save stay silent. Bulk template removal and other unrecognized routes are excluded | tested without the game |
| Ship sunk | `hse_on_ship_sunk` | `hse_feature_naval` | ROOT owner of the ship, FROM the sinker. Time only | seen in the game |
| Naval battle won or lost | `hse_on_naval_battle_won`, `_lost` | `hse_feature_naval` | Once per country of a side, FROM first enemy. Time only | seen in the game |
| Decision taken | `hse_on_decision_taken`, `..._taken_<decision>` | `hse_feature_decisions` | ROOT country. Player, AI and script activation | seen in the game |
| Trade ordered | `hse_on_trade_made` | `hse_feature_trade` | ROOT buyer, FROM seller. A changed amount is reported again. Not for trade made by script | seen in the game |
| States of a war goal | `set_country_flag = hse_read_war_goals` in `on_declare_war`. For each state, `hse_on_war_goal_state` and `..._state_<type>` | `hse_feature_war_goals` | ROOT country, FROM enemy, FROM.FROM state. `hse_on_war_goals_read` fires once per enemy targeted by a war goal, after its states, without FROM.FROM. A goal can name zero states. A country with no goals in active wars gets no on-actions | seen in the game |

## World

<!-- World -->

The map follows the flags. Clearing a flag brings the old state back (a way closes instead).

| What it does | Line of script | Stub trigger | What to know | State |
|---|---|---|---|---|
| Close or open a state | `set_state_flag = hse_closed` or `hse_open` (state scope) | `hse_feature_map` | Closed wins | seen in the game |
| Raise or sink one stage of a prepared island (experimental) | `hse_land_rise_<name> = yes` or `hse_land_sink_<name> = yes` | `hse_feature_land` | [Generate the effects](LAND.md) for empty states. One saved stage per island. Requires the original map shaders. Visuals and in-game loading are unverified | tested without the game |
| Change a state's terrain | `set_state_flag = hse_terrain_<category>` (state scope) | `hse_feature_map` | Use a land terrain such as `marsh`. A campaign log confirmed the change and restoration in all seven provinces of Iceland. Competing terrain requests for one state cancel each other | seen in the game |
| Change one province's terrain | `set_global_flag = hse_terrain_<province>_<category>` | `hse_feature_province_terrain` | Overrides the state's terrain. Different requests for one province cancel each other | seen in the game |
| Close a border | `set_global_flag = hse_border_closed_<a>_<b>` | `hse_feature_border` | Neighbouring land provinces. Closed takes priority. The change was logged in a campaign. Unit routing still needs a game check | seen in the game |
| Open an impassable border | `set_global_flag = hse_border_open_<a>_<b>` | `hse_feature_border` | Only for neighbouring land provinces. Straits keep their own rules. A campaign log confirmed that the border opened and closed again. Unit movement through it remains unverified | seen in the game |
| Colour the ground of a state | `set_state_flag = { flag = hse_ground_burned value = 60 }` in state scope. Also `hse_ground_frost` or `hse_ground_dark` | `hse_feature_ground` | Cosmetic. Set tint strength with `value` (20% to 90% in steps of 10 percentage points). Burned takes priority over frost, then dark. Near the coast, shallow water can show stepped edges | seen in the game |
| Pulse a red or blue glow at the edge of a state | `set_state_flag = hse_ground_glow_red` or `hse_ground_glow_blue` (state scope) | `hse_feature_ground` | Red takes priority over blue. Both colours were visible near and far over Brandenburg and Saxony. The pulse is subtle | seen in the game |
| Give a state a pulsing gold edge | `set_state_flag = hse_ground_glow_gold` (state scope). Clear the flag to restore the previous colour | `hse_feature_ground_gold` | Within each style, red and green take priority over gold, then blue. A glow currently takes priority over tints. Use red as a fallback on older builds with ground support | experimental, pending a game check |
| Give a state a green edge | `set_state_flag = { flag = hse_ground_glow_green value = 60 }` in state scope | `hse_feature_ground_glow` | Choose red, green, gold, blue, violet or white. Use strengths from 20 to 90. Clear the same flag to remove the light | experimental, pending a game check |
| Pulse while the game is paused | `set_state_flag = { flag = hse_ground_pulse_green value = 80 }` in state scope | `hse_feature_ground_pulse` | A full pulse takes four real seconds. It takes priority over an ordinary glow | experimental, pending a game check |
| Pass a light from state to state | `hse_wave_beacon_start = yes` in country scope after compiling the [example route](../examples/waves/README.md) | `hse_feature_ground_wave` | Loop in real time, including on pause. The phase can differ after a reload. Stop with `hse_wave_beacon_stop = yes` | experimental, pending a game check |
| Spread light from a neighbouring state | `set_state_flag = { flag = hse_ground_spread_green value = 14 }` beside a green glow in state scope | `hse_feature_ground_spread` | The light spreads through the province network over 14 game days. Clear both flags to remove it. See [light and weather](LIGHT.md) | experimental, pending a game check |
| Move the snow line | `set_global_flag = { flag = hse_snow_line value = 60 }` | `hse_feature_ground_snowline` | Set a height from 0 to 100. The line moves over 20 game days. Set `hse_snow_line_from` to the previous percentage for a custom starting level. The state flag `hse_ground_snowline` sets a seasonal local line | experimental, pending a game check |
| Show weather over a state | `set_state_flag = { flag = hse_weather_snowstorm value = 80 }` in state scope | `hse_feature_ground_weather` | Use `hse_weather_ash`, `hse_weather_cloud` or `hse_weather_fog` for other pictures. These effects leave simulation weather and attrition alone | experimental, pending a game check |
| Play a spatial sound effect at a map position | `set_global_flag = { flag = hse_sound_x value = 2817 }`, the same with `hse_sound_z`, then `set_global_flag = hse_sound_at_bells_big_ben_normal` | `hse_feature_positioned_sound` | Use a one-shot 3D effect with a falloff curve. The camera chooses the nearest copy of the map at the seam. Private games only | experimental, pending a game check |
| Light the map around the pointer | `set_country_flag = { flag = hse_cursor_light value = 210 days = 7 }` | `hse_feature_cursor_light` | Use `hse_cursor_light_dark` to light only darkened land. The beam follows the local pointer during a pause. See [Cursor light](CURSOR_LIGHT.md) | experimental, pending a game check |
| Send a wave of colour along a river, lake or sea | `set_global_flag = { flag = hse_water_blood_nile value = 100 }`. Set `hse_water_spread_nile` to 12 first for a 12-second wave | `hse_feature_water` | Generate `hse/water.txt` with `python scripts/water.py examples/water/nile.txt --map <map folder> --mod <mod>`. Choose blood, red, green, black, gold, blue, white or violet. Rivers in the same province change together. White freezes the sea under normal lighting and leaves active game stripes alone. Other colours temporarily cover occupation stripes and ground effects in those provinces | experimental, pending a game check |
| Way between far provinces (experimental) | `set_global_flag = hse_way_<a>_<b>` | `hse_feature_tunnel` | Unknown whether AI, pathfinding and supply use it. A closed border wins. Clearing the way leaves an impassable border | tested without the game |

## Rules and screen

<!-- Rules and screen -->



| What it does | Line of script | Stub trigger | What to know | State |
|---|---|---|---|---|
| Set the game speed each hour | `set_global_flag = { flag = hse_speed value = 3 }` | `hse_feature_time` | Value 1 to 5, set each hour. Conflicting speeds leave the current speed alone | seen in the game |
| Hold a speed for an event | `set_global_flag = { flag = hse_speed value = 5 days = 3 }` | `hse_feature_speed_lock` | A timed request keeps the speed through the speed controls. Pause remains available. Clear the flag to end early. See [Temporary event controls](../examples/event_controls/README.md) | experimental, pending a game check |
| Temporarily prevent manual pausing | `set_global_flag = { flag = hse_no_pause value = 1 days = 3 }` | `hse_feature_no_pause` | Only the pause key and button are affected while running. Unpause, automatic pauses and menus still work. Loading a private save clears this restriction. See `examples/event_controls` | experimental, pending a game check |
| Pause once | `set_global_flag = hse_pause` | `hse_feature_time` | The flag is cleared | tested without the game |
| Hide or replace the date | `set_global_flag = hse_date_hidden` or `hse_date_text_<loc key>` | `hse_feature_time` | Hidden wins. Two different text keys leave the normal date. Refreshes with the top bar | seen in the game |
| Set organisation to zero for your divisions in land battles | `set_country_flag = hse_battle_retreat` (country scope) | `hse_feature_battle_orders` | Applies once. The game decides whether divisions move or stop attacking. Setting both win and retreat flags in the same hour cancels both | tested without the game |
| Set organisation to zero for enemy divisions in land battles | `set_country_flag = hse_battle_win` (country scope) | `hse_feature_battle_orders` | Applies once to opponents in your battles, including reserves. The game decides the outcome. Setting both win and retreat flags in the same hour cancels both | tested without the game |
| Plan a parachute landing | `set_country_flag = hse_drop_<province>` (country scope) | `hse_feature_drop` | Paratroopers of one army that stand on an air base get the target. The lowest target number is considered first. Failures are logged | tested without the game |
| Change strength or organisation in battle | `set_country_flag = { flag = hse_battle_strength value = 20 }` or `hse_battle_organisation` | `hse_feature_battle_orders` | Percent of each fighting division's maximum, may be negative. Once | tested without the game |
| Hide messages | `set_global_flag = hse_messages_hidden` or `hse_diplomatic_messages_hidden`, also with your own ending such as `_mymod`. Set it before an effect and clear it after | `hse_feature_messages` | After the first game hour since launch, the extender checks the flags as messages arrive. Event windows, including `news_event`, stay visible. A hidden request may time out unseen | tested without the game |
| Production lines down to 0 factories | `set_global_flag = hse_lines_can_stop` | `hse_feature_lines` | Lets the "-" button reach 0 | tested without the game |
| Change a window or other text file of the game without replacing it | a file in `hse/insertions/` of your mod, see [insertions](#insertions) | `hse_feature_insertions` | Several mods can change the same file. A piece without its place is named in the log. Not for zipped mods | seen in the game |

## Films, cameras and lessons
<!-- Films, cameras and lessons -->

Check the feature trigger before starting an effect. Supply its fallback file from the matching example. The download contains everything here except campaign memory, which needs your own build.

| What it does | Line of script | Stub trigger | What to know | State |
|---|---|---|---|---|
| Visit a list of places and return to the original view | `set_country_flag = hse_scene_play_outbreak` on the local player. Supply `hse/scenes.txt` | `hse_feature_scene` | Up to 600 real seconds including the return. Listen for `hse_on_scene_finished_outbreak` and `hse_on_scene_skipped_outbreak`. The mod supplies the event and fallback. See `examples/scenes` | experimental, pending a game check |
| Time narration and effects while moving several models | `effect hse_mail_escort = yes` in the [Air Mail example](../examples/object/README.md) | `hse_feature_scene_cues` | Use `line 4 caption voice`, `cue 8 thunder` and `actor 7124 -12 -8`. The requesting country handles each cue. Skip drops future cues. The game owns any sound already playing. | tested without the game |
| Carry a map model along the camera route | Create a scripted entity with a unique id. Add `carry 7123` below `follow 160 24` in the scene recipe | `hse_feature_scene` | The mod owns the model and its animation. The campaign saves its pose. A scene can report selected stops and state crossings. See [Air Mail](../examples/object/README.md) | experimental, pending a game check |
| Play a camera path | `set_country_flag = hse_camera_play_<path>` on the local player or `set_global_flag = hse_camera_stop` | `hse_feature_camera` | Declare up to 1,024 shots across mods in `hse/camera.txt`. A bad path is skipped individually. A country can use `hse_on_camera_finished` or `hse_on_camera_finished_<path>` to start the next scene. See `examples/camera` | experimental, pending a game check |
| Keep a solo lesson paused across a save | While holding `hse_pause_hold`, `set_country_flag = hse_guide_pause` for the player. Clear it on exit | `hse_feature_guide_pause` | Windows 9926. No two-minute timeout for a marked lesson. Space and the pause button win. A queued window for the same player gets a fresh two minutes. See [Guide](../examples/guide/README.md) | experimental, pending a game check |
| Pause until a window closes | `set_global_flag = { flag = hse_pause_hold value = 3 }` and `clr_global_flag = hse_pause_hold` | `hse_feature_pause_hold` | Reasons 1 to 9. Releases its own pause on clear or after 120 real seconds. Manual control wins. Only the host sends orders in shared play. See `examples/event_controls` | experimental, pending a game check. Shared play unverified |
| Recall a choice in a later campaign | `set_country_flag = { flag = hse_remember_<slot> value = 2 }`, `set_country_flag = hse_recall_<slot>` or `set_country_flag = hse_forget_<slot>` | `hse_feature_campaign_memory` | Declare slots in `hse/memory.txt`. Recall sends `hse_on_recall_<slot>_<number>` or `hse_on_recall_<slot>_empty`. The choice lives in the local Windows profile. See `examples/memory` for replies, limits and erasure | experimental, pending a game check |

## Insertions

Put your changes in `hse/insertions/<any name>.txt` in your mod. Use a relative path to a game data file such as `interface/alerts.gui`, `common/ideas/my_ideas.txt` or `gfx/FX/pdxmap.shader`. The extender reads the file from the game or an active mod. It rejects absolute paths, parent folders, saves and its own `hse_` trigger files.

A syntax error skips the entire insertion file. Check the log for the line number.

An optional `in` line tells the extender where to start searching. Use `before` or `after` instead of `replace` to keep the lines you found. Use `append` without `find` to add lines at the end of the file.

```
file interface/alerts.gui
in name = "global_alerticon_window"
find
	spriteType = "GFX_global_alert_icons"
replace
	spriteType = "GFX_global_alert_icons_no_backgrounds"
end
```

### Changing a window by the name of an element

In interface files, name the element to keep the change working when another mod rearranges the window. The `of` lines apply to one change. Repeat them before each `move`, `set` or `add`.

```
file interface/alerts.gui
of global_alerticon_window
of red_alert_glow
move 4 3
of global_alerticon_window
of red_alert_glow
set scale = 0.8
of global_alerticon_window
add
	iconType = {
		name = "signal_stack"
		spriteType = "GFX_global_alert_stack"
		position = { x = -3 y = -2 }
		alwaystransparent = yes
	}
end
```

| Line | What it does | When the element is not there |
|---|---|---|
| `of name` | Names the element. Several lines lead from an element to one inside it. A part without a name, such as `background = { ... }`, is the last step by its key | |
| `set key = value` | Gives it a value, new or changed | nothing to change, not missing |
| `move x y` | Moves it from where it is now | nothing to change, not missing |
| `add` to `end` | Puts new elements inside. An identical group of named elements goes in once. If some names are taken or a definition differs, the group counts as missing | counts as missing |

- Part names are shared across mods. Use your mod’s prefix, for example `part signal_alerts` with `hse_missing_signal_alerts`.
- When two mods set the same property or move the same element, the first change stays. A different request counts as missing. See [how to tell the player](INTERFACE.md#telling-the-player-what-is-missing).
- The extender takes the first element with the name. Name the window first when a name such as `icon` occurs often. `move` needs whole numbers that fit in a signed 32-bit integer before and after the move. New elements come last in the window, so they are drawn on top.
- **Without the extender:** the window of the game or of the other mod stays as it is.

## Examples

Moments: the block runs with the extender, the weekly pulse stands in without it.

```
on_actions = {
	hse_on_battle_won = {
		effect = { add_to_variable = { victories = 1 } }
	}
	on_weekly = {
		effect = {
			if = {
				limit = { NOT = { hse_feature_battles = yes } has_war = yes }
				add_to_variable = { victories = 0.25 }
			}
		}
	}
}
```

World: an effect for an event or a decision.

```
if = {
	limit = { hse_feature_map = yes }
	64 = { set_state_flag = hse_closed }
}
else = {
	64 = { damage_building = { type = infrastructure damage = 3 } }
}
```

Rules and screen: an effect in country scope.

```
if = {
	limit = { hse_feature_battle_orders = yes }
	set_country_flag = hse_battle_retreat
}
else = {
	army_experience = 10
}
```
