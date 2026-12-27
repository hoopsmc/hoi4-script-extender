# Send a light around three states

The gold light visits 65 → 64 → 66 → 65, moving every two game hours.
The green light takes 750 milliseconds per step and keeps moving on pause.
Try one at a time to see the difference.

From the repository root, generate the scripts in a new folder.

```powershell
py -3 scripts/waves.py examples/waves/waves.txt --out wave-demo
```

Copy the contents of `wave-demo` into your mod, merging `common` and `events`.
Keep one copy of the `hse_feature_ground_wave` trigger. It returns false when
the extender lacks this feature, so a start then does nothing.

Call a scripted effect in **country scope**, for example in a focus reward.

```text
completion_reward = { hse_wave_bells_start = yes }
```

In another reward, decision or event, switch to the real-time route.

```text
hse_wave_bells_stop = yes
hse_wave_beacon_start = yes
```

Use `hse_wave_beacon_stop = yes` to turn it off. A stop clears only that
route's lights. All countries share the route. Check `has_global_flag = hse_wave_bells`
to tell whether the gold route is active.

## Write your own route

```text
waves 1
wave bells gold 70 hours 2 65 64 66
wave beacon green 60 ms 750 65 64 66
```

Save as UTF-8. After `wave`, give a unique name, colour, strength, time unit,
step duration and 2 to 32 distinct state IDs in travel order. Use IDs from 1
to 19999 that exist on your map. Start the name with a lowercase ASCII letter
and use up to 32 characters total, including digits and underscores. Prefix it
with your mod's initials to avoid collisions across mods.

* Choose red, blue, gold, green, violet or white. Use 20 to 90 in steps of 10.
* Use `hours` with 1 to 720, or `ms` with 250, 500, 750, 1000, 1500, 2000, 3000 or 4000.

For `hours`, the current state carries a saved light flag. A hidden event runs
in the country that started the route, so choose a country that will stay in
play. Starting twice leaves one timer. Stopping clears the light immediately.
The queued event expires on its next tick. Restarting before then uses that
tick, so the first step may be shorter.

For `ms`, each state carries its position in a saved flag. The renderer uses
a shared clock, so starting or loading can show any step first. Keep route
definitions stable across saves so the stop effect still knows which flags
to clear.

## Let the light spread and stay

Use the same generator with [spread.txt](spread.txt).

```text
waves 1
spread dawn green 80 days 2 65 64 66
```

In country scope, `hse_spread_dawn_start = yes` lights 65. Over two game
days 64 gains colour. Over the next two, 66 does too. Earlier states stay
lit. The renderer reads the saved time of each state flag every game hour,
including on load. Pausing freezes the advance. Starting twice keeps its
original time. `hse_spread_dawn_stop = yes` removes this route and exposes any
previous tint on the next refresh. There is no delayed event to cancel.

Use `days` from 1 to 30 or `hours` from 2 to 720. Supply neighbouring states
in the order to light them. As with waves, names must be unique. Ship the
generated `hse_feature_ground_spread` trigger so the start does nothing on a
game without support.
