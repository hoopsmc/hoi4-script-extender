<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Films and camera

Camera moves and short scenes. Check the trigger before you start one.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [A short scene with the camera](#scene)
- [Cues and moving objects in a scene](#scene-cues)
- [Move the camera along a path](#camera)
- [Shake the view](#camera-shake)

<a id="scene"></a>
## A short scene with the camera

The camera visits places and the player can press Skip.

### Example

First copy [`hse_feature_scene.txt`](../../examples/object/hse_mail/common/scripted_triggers/hse_feature_scene.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/scenes.txt`

```
scenes 1
scene my_mod
at 3007 1568 1.2 4000 64
at 2842 1495 1.6 5000 16
return 3000
end
```

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_play = {
		cost = 0
		complete_effect = {
			if = {
				limit = { is_ai = no hse_feature_scene = yes }
				set_country_flag = hse_scene_play_my_mod
			}
			else = {
				add_political_power = 10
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

- The file `hse/scenes.txt` of your mod. The first line is `scenes 1`. Each scene is `scene <name>`, some `at` lines, one `return` line and `end`. A name has up to 32 small letters, digits and `_`, and starts with a letter.
- `at <x> <z> <zoom> <milliseconds>` flies to a place in map pixels. Zoom is 0.5 to 3: 1 keeps the height of the player's camera, 2 is twice as close. A fifth number, a state id, reports the arrival in that state.
- `return <milliseconds>` flies back. Each time is 100 to 600000, and the whole scene is at most 600 seconds.
- Country flag `hse_scene_play_<name>` on the player's country. A flag on an AI country is not read.
- A wrong line in any `hse/scenes.txt` switches scenes off for all mods: the trigger answers no and hse.log says why. An unknown name starts nothing. A second request while a scene runs skips both.

### What comes back

- `hse_on_scene_finished_<name>` at the end, or `hse_on_scene_skipped_<name>` after Skip, Escape or a fault. ROOT: the player's country.
- `hse_on_scene_step_<name>` on arrival at an `at` line with a state id. ROOT: the player's country. FROM: the state.

### When

- The flag is read within a tenth of a second, also while paused. The flag is then removed.
- The scene starts when the player has not moved the mouse or pressed a key for half a second. If it cannot start within two seconds, it is skipped.
- The game is paused while it plays, and goes on afterwards if the scene paused it. The camera returns to where it was.
- A save does not keep a running scene. Loading ends it and no on_action runs.

### Where it works

Single player. In a shared game it does nothing. It needs the download with scenes.

### How sure

Seen in the game.

### More

[A short journey](../../examples/scenes/README.md).

<a id="scene-cues"></a>
## Cues and moving objects in a scene

A scene can run your script at a chosen moment and follow a model across the map.

### Example

First copy [`hse_feature_scene_cues.txt`](../../examples/object/hse_mail/common/scripted_triggers/hse_feature_scene_cues.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/scenes.txt`

```
scenes 1
scene my_mod
cue 2000 hello
at 3007 1568 1.2 4000
at 2842 1495 1.6 5000
return 3000
end
```

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_play = {
		cost = 0
		complete_effect = {
			if = {
				limit = { is_ai = no hse_feature_scene_cues = yes }
				set_country_flag = hse_scene_play_my_mod
			}
			else = {
				add_political_power = 10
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

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_scene_cue_my_mod_hello = {
		effect = {
			add_political_power = 5
		}
	}
}
```

### What it takes

- `cue <milliseconds> <key>` stands before the first `at` line. The time counts from the start of the scene and must be before its end. A key has up to 32 small letters, digits and `_`.
- Everything else is as in [a short scene](#scene).
- To follow a moving model you need the lines `follow` and `carry`. They need map data that `scripts/scenes.py` writes into the file. The guide of the example shows it.

### What comes back

- `hse_on_scene_cue_<scene>_<key>` at the chosen time. ROOT: the player's country.
- `hse_on_scene_finished_<name>` at the end, or `hse_on_scene_skipped_<name>` after Skip, Escape or a fault. ROOT: the player's country.

### When

- The flag is read within a tenth of a second, also while paused. The flag is then removed.
- The scene starts when the player has not moved the mouse or pressed a key for half a second. If it cannot start within two seconds, it is skipped.
- The game is paused while it plays, and goes on afterwards if the scene paused it. The camera returns to where it was.
- A save does not keep a running scene. Loading ends it and no on_action runs.

### Where it works

Single player. In a shared game it does nothing. It needs the download with scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[A moving model](../../examples/object/README.md).

<a id="camera"></a>
## Move the camera along a path

The camera flies and cuts between places.

### Example

First copy [`hse_feature_camera.txt`](../../examples/camera/hse_coast/common/scripted_triggers/hse_feature_camera.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/camera.txt`

```
camera 1
path my_mod pause
at 3013 1284
hold 2500
pan 3000 3042 1285
end
```

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_fly = {
		cost = 0
		complete_effect = {
			if = {
				limit = { is_ai = no hse_feature_camera = yes }
				set_country_flag = hse_camera_play_my_mod
			}
			else = {
				add_political_power = 10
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

- The file `hse/camera.txt` of your mod. The first line is `camera 1`. Each path is `path <name>`, then `at <x> <z>` for the start, then steps, then `end`. A name has up to 48 small letters, digits and `_`, and starts with a letter.
- Steps: `hold <ms>` waits, `pan <ms> <x> <z>` flies, `cut <x> <z>` jumps (only after a `hold` or `pan`). Times are 50 to 600000 milliseconds, a path at most 600 seconds.
- `pause` after the name, as in `path my_mod pause`, pauses the game for the path.
- Country flag `hse_camera_play_<path>` on the player's country. Global flag `hse_camera_stop` stops the path.
- A path with a wrong line is left out and hse.log says why. An unknown name starts nothing. Two requests in the same game hour cancel each other.

### What comes back

- `hse_on_camera_finished` and `hse_on_camera_finished_<path>`. ROOT: the country. They do not run when the path was stopped.

### When

- The flag is read after the next game hour, so the clock must run. The flag is then removed.
- The path starts when the player has not moved the mouse or pressed a key for half a second. Any input of the player stops it.
- The camera stays where the path ends.

### Where it works

Single player. In a shared game it does nothing. It needs the download with camera or scenes.

### How sure

Seen in the game.

### More

[Example mod](../../examples/camera/README.md).

<a id="camera-shake"></a>
## Shake the view

The view shakes, around a place or everywhere.

### Example

First copy [`hse_feature_camera_shake.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_camera_shake.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_camera_shake = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_camera_shake = yes }
				set_global_flag = { flag = hse_shake_ms value = 1400 }
				set_global_flag = { flag = hse_camera_shake value = 35 }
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

- Global flag `hse_camera_shake`: strength, a whole number from 1 to 100.
- Global flag `hse_shake_ms`: how long, 100 to 30000 milliseconds of real time. Both flags are needed.
- For one place add all three of `hse_shake_x`, `hse_shake_z` (map pixels) and `hse_shake_radius`. The shake gets weaker away from the place.
- Global flag `hse_camera_shake_stop` ends it. With a wrong number nothing shakes and hse.log says so.

### When

- At once, also while paused. The flags are then removed.
- Loading a save ends it.

### Where it works

Single player. In a shared game it does nothing. It needs the download with camera or scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).
