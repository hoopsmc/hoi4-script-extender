<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Map

Flags that change states, provinces and borders. Clearing a flag brings the old state of the map back.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Close or open a state](#close-open-state)
- [Change the terrain of a state](#state-terrain)
- [Change the terrain of one province](#province-terrain)
- [Close a border](#close-border)
- [Open an impassable border](#open-border)
- [A way between far provinces](#way)
- [Raise or sink a prepared island](#island)

<a id="close-open-state"></a>
## Close or open a state

Your mod can stop all troops from entering a state, or let them into an impassable one.

<img src="../images/closed.webp" width="420" alt="Red states along the front in Ethiopia turn blue when the front closes">

### Example

First copy [`hse_feature_map.txt`](../../demo-mod/hse_map_demo/common/scripted_triggers/hse_feature_map.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_close_open_state = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_map = yes }
				64 = { set_state_flag = hse_closed }
			}
			else = {
				64 = { damage_building = { type = infrastructure damage = 3 } }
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

- State flag `hse_closed` or `hse_open`. Only whether the flag is set counts, not its value.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Closed wins over open.

### How sure

Seen in the game.

<a id="state-terrain"></a>
## Change the terrain of a state

Every province of a state becomes another land terrain.

### Example

First copy [`hse_feature_map.txt`](../../demo-mod/hse_map_demo/common/scripted_triggers/hse_feature_map.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_state_terrain = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_map = yes }
				64 = { set_state_flag = hse_terrain_marsh }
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

- State flag `hse_terrain_<category>`, for example `hse_terrain_marsh`. Use a land terrain of your game.
- `hse_terrain_marsh_forest` turns only forest into marsh, unless your map has its own category with this name.
- A name that is no land terrain changes nothing. The log says so.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Two different terrains for one state cancel each other.

### How sure

Seen in the game.

<a id="province-terrain"></a>
## Change the terrain of one province

One province becomes another terrain.

### Example

First copy [`hse_feature_province_terrain.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_province_terrain.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_province_terrain = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_province_terrain = yes }
				set_global_flag = hse_terrain_3007_forest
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

- Global flag `hse_terrain_<province>_<category>` with a land province that belongs to a state. Use a land terrain of your game.
- A name that is no land terrain changes nothing. The log says so. A wrong province number does nothing.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- It wins over the terrain of the state.
- Two different terrains for one province cancel each other.

### How sure

Seen in the game.

<a id="close-border"></a>
## Close a border

No unit can cross between two neighbouring land provinces.

### Example

First copy [`hse_feature_border.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_border.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_close_border = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_border = yes }
				set_global_flag = hse_border_closed_3007_6488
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

- Global flag `hse_border_closed_<a>_<b>` with two neighbouring land provinces, in any order. Replace the numbers with your own.
- Provinces that are no neighbours: nothing happens and the log says so.

### What comes back

- Nothing. The extender wrote the change into its log in a campaign. Nobody has watched units try to cross yet.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Closed wins over open and over a way.

### How sure

Seen in the game.

<a id="open-border"></a>
## Open an impassable border

An impassable border between two neighbours becomes a normal one.

### Example

First copy [`hse_feature_border.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_border.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_open_border = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_border = yes }
				set_global_flag = hse_border_open_3007_6488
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

- Global flag `hse_border_open_<a>_<b>` with two neighbouring land provinces. It changes only an impassable border. It does not change straits, the crossings over water.

### What comes back

- Nothing. Nobody has watched units cross it yet.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Closed wins over open.

### How sure

Seen in the game.

<a id="way"></a>
## A way between far provinces

Two provinces that do not touch become neighbours.

### Example

First copy [`hse_feature_tunnel.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_tunnel.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_way = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_tunnel = yes }
				set_global_flag = hse_way_3007_6488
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

- Global flag `hse_way_<a>_<b>` with two land provinces that do not touch. Only whether the flag is set counts, not its value.
- Provinces that are already neighbours: nothing happens and the log says so.
- Nobody knows if the AI, route finding and supply use the way.
- Clearing the flag leaves an impassable border.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- Also at once when a save has loaded or a new campaign starts.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- A closed border wins.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="island"></a>
## Raise or sink a prepared island

An island you prepared comes out of the sea, or goes under.

### Example

The tool `scripts/land.py` writes `hse_feature_land.txt` into your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_island = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_land = yes }
				hse_land_rise_myisland = yes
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

- Effects `hse_land_rise_<name>` and `hse_land_sink_<name>`. The tool [`scripts/land.py`](../../scripts/land.py) makes them for you, see the guide below. Replace `myisland` with your name.
- Each use moves the island by one stage. A stage is one state.
- To sink, the state must belong to the owner you named and be fully under its control, and be empty: no capital, population, divisions, buildings or resources. Else nothing moves and the global flag `hse_land_blocked_<name>` is set.
- It needs the original map shaders. All active mods together can hold 12 islands.

### What comes back

- The global variable `hse_land_stage_<name>` holds the number of stages above the sea.

### When

- The picture changes at once, also while the game is paused. Troops can use the state after the next game hour.
- The game saves the stage.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

### More

[Land in stages](../LAND.md).
