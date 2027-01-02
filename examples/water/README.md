# Named rivers

The scene build can colour a whole course without changing the other water in a province. Run this from the extender folder with the map and mod paths for your campaign.

```text
python scripts/water.py examples/water/nile.txt --channels --map "<game>/map" --mod "<mod>"
```

This writes `hse/rivers.txt` and the fallback trigger. The example includes two mouths and the Blue Nile. Keep only the first river line for a single course. To specify a branch at a junction, use a line such as `course turn 5,3 5,16 22,16` under `water 1`. Replace the pairs with pixels on the river in your own `rivers.bmp`, counted from the upper left. The tool follows connected river pixels through the points in order and leaves nearer tributaries out of the mask.

```text
if = {
    limit = { hse_feature_river_colour = yes }
    set_global_flag = { flag = hse_river_blood_nile value = 100 days = 3 }
}
```

Use `clr_global_flag = hse_river_blood_nile` to stop early. The global flag uses `hse_river_<colour>_<name>` and strength 1 to 100. Choose blood, red, green, black, gold, blue, white or violet. Clear the first flag before setting another. Two active orders suspend the effect. Private games only. Loading a save clears these requests.

The loaded mods can define up to eight named channels and 4,096 occupied tiles of 8 by 8 map pixels in total. Compile again when the map changes. The river pass alone uses this mask. Sea, lake and occupation colours are untouched. For the older travelling wave over whole provinces, omit `--channels` and use `hse_feature_water` with `hse_water_blood_nile`.
