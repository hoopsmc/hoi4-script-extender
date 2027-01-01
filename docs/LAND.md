# Land in stages

An event raises West Reach. A second event adds Long Ridge, then East Hook. A setback takes away the last exposed stretch. At zero all three states are closed. The map still contains the original provinces, so ships cannot sail through them.

**Experimental, Windows x64, game 1.20.3.0.bb4c (9926).** Use version 0.2.0 or newer with `hse_feature_land`, Python 3.10 or later and a new campaign. The country example still needs an in-game check at all three zoom levels and after a restart.

In a shared game every player needs the same version of the extender and the same mods. Multiplayer is unverified. Changes to files as the game reads them may affect the checksum.

Land in stages is a rule and does not run in a shared game. Leave the island mod out of shared sessions. See [Multiplayer](MULTIPLAYER.md).

## Start with a new country

Talvyr has a permanent harbour, a population and four neighbouring stretches of empty seabed. Each national focus drains the next stretch. A setback can return all four to the water. Life in the harbour continues.

From the extracted package or repository run

```powershell
py -3 scripts/land_demo.py --out .\my-coast --country TLV --name Talvyr
```

Use an unused three-letter tag and a display name of your choice. For a different Steam library append `--game "D:\SteamLibrary\steamapps\common\Hearts of Iron IV"`. Choose a new output directory. The builder reads the original 1.20.3 map and writes a local mod. Keep the generated game map on your computer.

1. Copy the new `hse_talvyr` folder and `hse_talvyr.mod` file from `my-coast` into your user folder's `mod` directory. The two examples on this page use the same files and IDs. Install just one in an empty playset with the extender.
2. Start in 1936. Pick **Other countries** and choose Talvyr east of the Azores. For a local test you can switch from another country with `tag TLV` in the console.
3. Finish **Close the Salt Gates** and **Drain the Reed Beds**. Save here. Finish **Light the Causeway**, then load the save while paused. The causeway should be underwater and its focus available again. Check the same save after restarting the game.
4. Finish the last two focuses and take **Abandon the Outermost Sea Wall** under **Coastal Works**. The most recent shore should disappear and its focus should reopen. Repeat to return to the harbour alone.

The [country recipe](../examples/talvyr/country.json) uses the internal key `talvyr` even if you change the display name. The builder sets its owner from `--country`. Capital state 1082, province 13414, has the port. Leave it out of the four-step list. The only moving states are 1083 through 1086, provinces 13415 through 13418, all in region 305. The `permanent` option keeps the capital dry at step zero.

To adapt the new country, edit the generated `common/national_focus/talvyr.txt`. A focus for step three needs the preceding focus as a prerequisite and these two blocks

```text
available = {
    hse_feature_land = yes
    has_global_flag = hse_land_ready_talvyr
    check_variable = { global.hse_land_stage_talvyr = 2 }
}
completion_reward = { hse_land_rise_talvyr = yes }
```

Use `talvyr_retreat = yes` in a country event or decision to undo one step. The effect checks whether the stage actually fell before reopening its focus. A refusal leaves the focus completed. If you rename the four focuses, also change the references in `common/scripted_effects/talvyr_retreat.txt` and `events/talvyr.txt`.

## Try Talvyr Shoal

To start with open water and let the whole island disappear, use the smaller example.

```powershell
py -3 scripts/land_demo.py --out .\talvyr-demo
```

Use the same Steam library option as above if needed. The [example sources](../examples/talvyr/) include the recipes, events, decisions and English text.

1. Copy `hse_talvyr` and `hse_talvyr.mod` from the output into your user folder's `mod` directory. Leave existing files alone. Enable only Talvyr Shoal with the general extender.
2. Start a 1936 campaign. Look east of the Azores. Use **Raise the next stretch of land** three times, letting at least one game hour pass after each choice. Use **Let the sea reclaim one stretch** to reverse it.
3. Save with two stretches visible. Raise the third, then reload while paused. Check for two stretches before advancing time. At zero, look near and far for stray colour, names, borders, a port or an airfield.

The example assigns states 1082 to 1084 and provinces 13414 to 13416 to Portugal in strategic region 305. It keeps the same owner at zero. It has no new country, capital, buildings, population, victory points or resources.

## Use it in your mod

Prepare a low island with one connected state per step. Choose a patch of open sea at the stock height of 89. The example uses heights 96 to 108 for the coast and hills. When submerged, they take the local ocean lighting at height 89. Deeper water keeps its own depth.

Make each state empty and impassable in its history. Choose a stable owner. Keep unit models, cities, supply routes, construction and labels off this area. Use a unique name, a three-letter country tag and state IDs in the order they rise.

```json
{
  "islands": [{
    "name": "talvyr",
    "owner": "POR",
    "bounds": [2431, 1244, 2502, 1289],
    "quiet": [2431, 1244, 2502, 1289],
    "anchor": [2447, 1264],
    "states": [1082, 1083, 1084]
  }]
}
```

Use map coordinates in the same orientation as unit positions, with z increasing north. Bounds are left, bottom, right and top. Leave a margin of sea around the shore. Put the anchor well inside the first state that can rise. Keep other land clear of the bounds or add `"permanent": true` so flooding follows the individual province markers even at zero.

The optional `quiet` rectangle hides map names and borders **at every stage**. Keep the whole name inside or outside that rectangle to avoid cutting through a letter. Omit `quiet` or use `[]` for normal names and borders. When unmasked, these can remain visible over water. A playset can declare up to 12 separate rectangles, each at most 512 by 512, with up to 128 distinct states per island.

```powershell
py -3 scripts/land.py examples/talvyr/land.json --out .\island-script
```

For your own map, replace the recipe path. Copy the generated `common` and `hse` contents into the mod, keeping identical feature stubs just once. The generator supplies the startup and daily actions. Use one effect in a decision's `complete_effect`, an event option or a focus's `completion_reward`.

```text
hse_land_rise_talvyr = yes
```

To step back, use `hse_land_sink_talvyr = yes`. The current step is `global.hse_land_stage_talvyr`. Effects change it immediately within the number of stages you declared. The renderer checks for changes even during a pause. Let a game hour pass before testing movement or issuing orders. Loading a save restores access and the coastline together.

For a daily request, use `set_global_flag = hse_land_rise_talvyr` or `set_global_flag = hse_land_sink_talvyr`. Repeated requests in the same direction count once. Opposite requests cancel. The queue waits for the feature and initialization.

## When a step is refused

Initialization checks all stages and retries daily. Sinking checks only the last dry state. Both require the designated owner and full control. Capitals, population, divisions, buildings from `00_buildings.txt` and resources block the move. Protect queued construction, landmarks, custom buildings and other objects the checks cannot see. Set `hse_land_protected` on that state until it is safe. The effects never delete an object or move troops.

Check `has_global_flag = hse_land_blocked_talvyr` after a refused move. Clear the obstruction and request the move again. A successful move clears the flag. Keep the generated `hse_submerged` and `hse_surfaced` flags under the script's control.

The feature trigger `hse_feature_land` checks startup support. Check the extender log for `land: all four shaders delivered`. Without quiet rectangles, look for `land: terrain and water shaders delivered` instead. A changed shader, overlapping rectangle, duplicate name or shared state disables the feature. Without the extender the prepared map remains installed and uses its normal history. Keep that map and its state IDs in place for existing saves. Back up before changing a playset.
