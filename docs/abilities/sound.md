<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Sound

Sounds at a place on the map.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Play a sound at a place](#positioned-sound)

<a id="positioned-sound"></a>
## Play a sound at a place

A sound comes from a place on the map.

### Example

First copy [`hse_feature_positioned_sound.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_positioned_sound.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_positioned_sound = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_positioned_sound = yes }
				set_global_flag = { flag = hse_sound_x value = 2817 }
				set_global_flag = { flag = hse_sound_z value = 1602 }
				set_global_flag = hse_sound_at_bells_big_ben_normal
			}
		}
	}
}
```

`common/decisions/categories/my_mod.txt`

```
my_mod_category = {
}
```

### What it takes

- Global flag `hse_sound_at_<sound effect>`: the name of a sound effect, letters, digits and `_`. Only one at a time.
- Global flags `hse_sound_x` and `hse_sound_z`: the place in map pixels. Both are needed.
- Global flag `hse_sound_y`: the height, 0 to 255. Default 10.
- Use a short sound effect with `is3d = yes` and a falloff curve.
- A wrong name or place plays nothing, and the log says so.

### When

- At once, also while the game is paused. The extender clears the flags.
- Loading a save drops a request that has not played.

### Where it works

Single player. In a shared game it does nothing. It needs the download with camera or scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).
