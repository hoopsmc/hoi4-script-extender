# Map light, snow and weather

These experimental effects change how the map looks. They do
not set the weather used by combat or change the ground a unit walks on.
They require the ground module and the supported map shaders.

For an eclipse that follows the player's pointer, see
[A light around the pointer](CURSOR_LIGHT.md).

## Try one effect

Each line below goes in **state scope**, except the global snow line.
Clear a flag with `clr_state_flag = NAME` or `clr_global_flag = NAME`.
The next game hour picks up changes. A scene callback can also refresh the
picture during pause. Loading reads the saved flags and their dates.

| Picture | One line of script | Feature trigger |
|---|---|---|
| Green light | `set_state_flag = { flag = hse_ground_glow_green value = 50 }` | `hse_feature_ground_glow` |
| Gold light | `set_state_flag = { flag = hse_ground_glow_gold value = 70 }` | `hse_feature_ground_glow` |
| Stronger pulse | `set_state_flag = { flag = hse_ground_pulse_green value = 80 }` | `hse_feature_ground_pulse` |
| Grow the green light over 14 days | `set_state_flag = { flag = hse_ground_spread_green value = 14 }` | `hse_feature_ground_spread` |
| White frost | `set_state_flag = { flag = hse_ground_frost value = 70 }` | `hse_feature_ground` |
| Winter snow that retreats in summer | `set_state_flag = { flag = hse_ground_snowline value = 80 }` | `hse_feature_ground_snowline` |
| Global snow above 60% of the land height | `set_global_flag = { flag = hse_snow_line value = 60 }` | `hse_feature_ground_snowline` |
| Ten days of blowing snow | `set_state_flag = { flag = hse_weather_snowstorm value = 80 days = 10 }` | `hse_feature_ground_weather` |
| Clouds over high ground | `set_state_flag = { flag = hse_weather_cloud_155 value = 70 }` | `hse_feature_ground_weather` |
| Low mist | `set_state_flag = { flag = hse_weather_fog value = 50 }` | `hse_feature_ground_weather` |
| Falling ash | `set_state_flag = { flag = hse_weather_ash value = 70 }` | `hse_feature_ground_weather` |

Give each trigger its own file under `common/scripted_triggers`, named
after the trigger. Copy the [fallback files](../demo-mod/hse_world_demo/common/scripted_triggers)
or write a single definition such as
`hse_feature_ground_weather = { hidden_trigger = { always = no } }`.
Ordinary flags have no visual effect without the extender. Keep any gameplay
changes independent of these local feature checks.

## Light that travels or spreads

Use strengths 20 through 90 in steps of ten. Pulse beats glow. Within
a style, the first available colour wins in the order red, green, gold,
blue, violet, white. A pulse takes four real seconds. It keeps moving on pause.

For direct spread set the colour and its matching days flag once. The
days flag also works alongside a ground tint. Provinces touching the same
light in an earlier state start first. An isolated group starts inside,
then grows through the province network. Changing the light strength keeps
the start date. Setting the days flag again restarts it. To finish early,
clear only the days flag. Clear both flags to remove the light.

For an ordered chain, use the [route generator](../examples/waves/README.md).
`hse_spread_dawn_start = yes` in country scope starts the example.
`hse_spread_dawn_stop = yes` clears it. The saved start times determine the
progress. A looping real-time wave uses the renderer's clock, so its phase
can differ after loading.

## Snow and weather

The state snow line defaults to 12.5 world units in midwinter and 21 in
midsummer. Use `hse_ground_snowline_135_200` for 13.5 and 20, or reverse
the numbers for a southern winter. A state setting overrides the global
line. A bare global line leaves active occupation stripes in place.

The global line moves to a new target over 20 game days. Zero covers the
land down to the sea. At 100 there is no extra snow. For a custom change,
set `hse_snow_line_from` to the previous percentage and `hse_snow_line`
to the new one together. Clear both to return to the game's snow. Without
a starting value the previous calendar month's target is used. January
through December use 45, 45, 55, 65, 75, 85, 92, 92, 85, 75, 65 and 55.

Apply the same weather flag to adjacent states for one moving bank. Add
`_125`, `_155` or `_185` to start near heights 12.5, 15.5 or 18.5.
Snowstorm includes cloud and moving flakes. Snowstorm wins over ash,
then cloud, then fog. A state can show weather, a snow line and an ordinary
light together. A travelling light, an advancing front or a ground tint
uses the same province channel and takes precedence until it clears.

## Fade a placed object with zoom

In shaders that include the shared graphics functions, `hse_zoom(160.0f, 500.0f)`
returns zero through camera height 160, half at 330 and one from 500 up.
Wrap references in `#ifdef HSE_ZOOM_AVAILABLE`. For a near detail, multiply
its opacity by `1.0f - hse_zoom(160.0f, 500.0f)`. For a distant label,
multiply by the value itself.

For a placed object with its own alpha-blended material, run this from
the repository root. Replace Beacon with the material's effect name.

```powershell
py -3 scripts/zoom.py MOD/gfx/FX/pdxmesh.shader Beacon near 160 500 --out MOD/hse/insertions/beacon.txt
```

Use `far` for the opposite fade. The generator needs a dedicated pixel
entry with one `return float4(colour, opacity);` and a no-shadow companion.
Use `min_zoom = 0` on the placed entity so an earlier hard cutoff cannot
hide it. The fade follows camera height automatically, including after a
load. Removing the insertion restores the original material next launch.
The mod's shader on disk stays intact.
