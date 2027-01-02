<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Light and weather

Colours, light and weather on the map. The [light and weather guide](../LIGHT.md) explains how the light behaves.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Colour the ground of a state](#ground-tint)
- [Glow at the edge of a state](#ground-glow)
- [A gold edge](#gold-glow)
- [An edge in one of six colours](#colour-glow)
- [A pulse that runs on pause](#pulse)
- [Light that passes from state to state](#light-wave)
- [Light that spreads from a neighbour](#light-spread)
- [Move the snow line](#snow-line)
- [Show weather over a state](#weather-picture)
- [Change the real weather](#state-weather)
- [Light around the pointer](#cursor-light)
- [Colour a river from source to mouth](#river-colour)
- [A wave of colour over water](#water-wave)
- [Map effects by value](#map-values)

<a id="ground-tint"></a>
## Colour the ground of a state

The ground of a state looks burned, frozen or dark.

<img src="../images/burned.webp" width="420" alt="Burned ground spreads across Spain">

### Example

First copy [`hse_feature_ground.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_ground_tint = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground = yes }
				64 = { set_state_flag = { flag = hse_ground_burned value = 60 } }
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

- State flag `hse_ground_burned`, `hse_ground_frost` or `hse_ground_dark`.
- Value 20 to 90 sets the strength in steps of 10. 2 to 19 count as 20 and 91 to 100 as 90. Without a value you get the normal strength.
- It changes only the picture. Near the coast shallow water can show steps.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Seen in the game.

<a id="ground-glow"></a>
## Glow at the edge of a state

A red or blue light pulses at the edge of a state.

<img src="../images/two.webp" width="420" alt="A red glow around Berlin and a blue glow around Dresden">

### Example

First copy [`hse_feature_ground.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_ground_glow = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground = yes }
				64 = { set_state_flag = hse_ground_glow_red }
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

- State flag `hse_ground_glow_red` or `hse_ground_glow_blue`. The pulse is soft.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- With two glows on one state the first of red, green, gold, blue, violet, white wins.
- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Seen in the game.

<a id="gold-glow"></a>
## A gold edge

A state gets a gold edge.

### Example

First copy [`hse_feature_ground_gold.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_gold.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_gold_glow = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_gold = yes }
				64 = { set_state_flag = hse_ground_glow_gold }
			}
			else = {
				64 = { set_state_flag = hse_ground_glow_red }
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

- State flag `hse_ground_glow_gold`.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- With two glows on one state the first of red, green, gold, blue, violet, white wins.
- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

<a id="colour-glow"></a>
## An edge in one of six colours

A state gets an edge in the colour and strength you choose.

### Example

First copy [`hse_feature_ground_glow.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_glow.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_colour_glow = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_glow = yes }
				64 = { set_state_flag = { flag = hse_ground_glow_green value = 60 } }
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

- State flag `hse_ground_glow_<colour>`: red, green, gold, blue, violet or white.
- Value 20 to 90 sets the strength in steps of 10. 2 to 19 count as 20 and 91 to 100 as 90. Without a value you get the normal strength.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- With two glows on one state the first of red, green, gold, blue, violet, white wins.
- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

<a id="pulse"></a>
## A pulse that runs on pause

A state pulses, also while the game is paused.

### Example

First copy [`hse_feature_ground_pulse.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_pulse.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_pulse = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_pulse = yes }
				64 = { set_state_flag = { flag = hse_ground_pulse_green value = 80 } }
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

- State flag `hse_ground_pulse_<colour>` with the six colours of the edge.
- One pulse takes four real seconds.
- Value 20 to 90 sets the strength in steps of 10. 2 to 19 count as 20 and 91 to 100 as 90. Without a value you get the normal strength.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- With two pulses on one state the first of red, green, gold, blue, violet, white wins.
- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

<a id="light-wave"></a>
## Light that passes from state to state

A light runs along a route of states that you draw.

### Example

First copy [`hse_feature_ground_wave.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_wave.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_light_wave = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_wave = yes }
				hse_wave_beacon_start = yes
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

- First build your route with the tool of the example. It writes the effects `hse_wave_<name>_start` and `hse_wave_<name>_stop`. `beacon` is the route of the example.
- Use the effects in country scope.

### When

- After the next game hour.
- A route with `ms` steps, like `beacon`, loops in real time, also on pause. A route with `hours` steps moves with the game clock.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- A pulse wins over a glow. A route of light wins over both.
- A glow or pulse shows on top of burned, frozen or dark ground. Of these three, burned wins over frost and frost over dark.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Build a route](../../examples/waves/README.md).

<a id="light-spread"></a>
## Light that spreads from a neighbour

A light grows across a state over some game days.

### Example

First copy [`hse_feature_ground_spread.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_spread.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_light_spread = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_spread = yes }
				64 = {
					set_state_flag = { flag = hse_ground_glow_green value = 60 }
					set_state_flag = { flag = hse_ground_spread_green value = 14 }
				}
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

- State flag `hse_ground_spread_<colour>` with the six colours of the edge. Value: the game days.
- The same state needs the glow or pulse flag of this colour, or burned, frozen or dark ground. Without one of them nothing shows.
- The light starts at the border to a state that already has this colour. With no such neighbour it starts in the middle.
- Clear both flags to remove the light.

### When

- After the next game hour. It grows with the game clock.
- The game saves the flags. Setting the days flag again starts over.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Light guide](../LIGHT.md).

<a id="snow-line"></a>
## Move the snow line

The height where snow begins moves up or down.

### Example

First copy [`hse_feature_ground_snowline.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_snowline.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_snow_line = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_snowline = yes }
				set_global_flag = { flag = hse_snow_line value = 60 }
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

- Global flag `hse_snow_line`, 0 to 100 percent of the land height. 0 covers all land, 100 adds no snow. Without a value it is 1. The line moves over 20 game days.
- `hse_snow_line_from` sets where it starts. Set it together with `hse_snow_line`.
- The state flag `hse_ground_snowline` sets a line for one state that follows the season.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- A state line wins over the global one. Burned, frozen or dark ground and travelling lights hide the snow line of their state.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Light guide](../LIGHT.md).

<a id="weather-picture"></a>
## Show weather over a state

A state looks like it has a storm. The real weather stays.

### Example

First copy [`hse_feature_ground_weather.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_ground_weather.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_weather_picture = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_ground_weather = yes }
				64 = { set_state_flag = { flag = hse_weather_snowstorm value = 80 } }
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

- State flag `hse_weather_snowstorm`, `hse_weather_ash`, `hse_weather_cloud` or `hse_weather_fog`. The value is the strength, as with the ground colours.
- Add `_125`, `_155` or `_185` to the name to show it only on higher land.
- No effect on the real weather or attrition.

### When

- After the next game hour.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- Snowstorm wins over ash, then cloud, then fog.
- Burned, frozen or dark ground and travelling lights hide the weather picture of their state.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Light guide](../LIGHT.md).

<a id="state-weather"></a>
## Change the real weather

Your mod sets temperature, snow, rain and sky of a state.

### Example

First copy [`hse_feature_state_weather.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_state_weather.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_state_weather = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_state_weather = yes }
				64 = {
					set_state_flag = { flag = hse_weather_temperature value = -25 days = 2 }
					set_state_flag = { flag = hse_weather_sky value = 4 days = 2 }
				}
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

- State flags: `hse_weather_temperature` (-90 to 60 Celsius), `hse_weather_snow` and `hse_weather_rain` (0 to 100 percent).
- `hse_weather_sky`: 1 rain, 2 storm, 3 snowfall, 4 blizzard, 5 sandstorm, 6 clear. It covers every whole weather region the state touches.
- A value outside these ranges is ignored. Omit `days` to hold an order until you clear it.

### When

- After the next game hour.
- Loading a save clears the orders.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Two different skies for one region leave the sky to the game.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).

<a id="cursor-light"></a>
## Light around the pointer

A circle of light follows the mouse pointer over the map.

### Example

First copy [`hse_feature_cursor_light.txt`](../../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_cursor_light.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_cursor_light = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_cursor_light = yes }
				set_country_flag = { flag = hse_cursor_light value = 210 days = 7 }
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

- Country flag `hse_cursor_light` on the player, or the same name as a global flag. The country flag wins.
- The value is the radius in pixels, 24 to 1600. Without a value it is 210.
- `hse_cursor_light_dark` instead lights only darkened land. `hse_cursor_light` wins over it.
- Colour: `hse_cursor_red`, `hse_cursor_green`, `hse_cursor_blue`, 0 to 255. Soft edge: `hse_cursor_softness`, 0 to 100. Fade: `hse_cursor_fade_ms`, 0 to 5000. Set them beside the light.

### When

- At once, also while the game is paused.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Cursor light](../CURSOR_LIGHT.md).

<a id="river-colour"></a>
## Colour a river from source to mouth

A named river takes a colour along its whole length.

### Example

The tool `scripts/water.py` writes `hse_feature_river_colour.txt` into your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_river_colour = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_river_colour = yes }
				set_global_flag = { flag = hse_river_blood_nile value = 100 days = 3 }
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

- Global flag `hse_river_<colour>_<river>`, value 1 to 100: strength in percent. Without a value it is 1, which is hardly visible.
- Colours: blood, red, green, black, gold, blue, white or violet.
- You must first make the river list for your map with `scripts/water.py --channels`.

### When

- At once, also while the game is paused.
- Loading a save clears the flag.

### Where it works

Single player. In a shared game it does nothing. It needs the download with scenes.

### Together with others

- Only one river at a time. Two river flags colour nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Named rivers](../../examples/water/README.md).

<a id="water-wave"></a>
## A wave of colour over water

Colour runs along a river, lake or sea.

### Example

First copy [`hse_feature_water.txt`](../../demo-mod/hse_demo/common/scripted_triggers/hse_feature_water.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_water_wave = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_water = yes }
				set_global_flag = { flag = hse_water_spread_nile value = 12 }
				set_global_flag = { flag = hse_water_blood_nile value = 100 }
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

- Global flag `hse_water_<colour>_<name>`: blood, red, green, black, gold, blue, white or violet. Value 2 to 100: strength. Below 20 counts as 20. Without a value it is 100.
- `hse_water_spread_<name>`: seconds for the wave, 0 to 120.
- First make `hse/water.txt` for your map, see the guide. Rivers in one province change together. White freezes the sea.

### When

- At once, also while the game is paused.
- The game saves the flag. Clear it to end the effect.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- With two colours on one water the later one in the list above wins.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Water](../../examples/water/README.md).

<a id="map-values"></a>
## Map effects by value

A number from your script reaches the map in the same second: a colour haze over the land, or your own shader.

### Example

First copy [`hse_feature_map_values.txt`](../../examples/map_values/hse_map_values/common/scripted_triggers/hse_feature_map_values.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_map_values = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			add_to_variable = { global.my_corruption = 0.25 }
			# Without the extender the map cannot show it, so the decision says it.
			if = {
				limit = { NOT = { hse_feature_map_values = yes } }
				add_stability = -0.05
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

`hse/map_values.txt`

```
# name       source                per  start
corruption   global.my_corruption  1

haze corruption colour=90,13,115 strength=0.6
```

### What it takes

- A file `hse/map_values.txt` in your mod. One line names a value: `name source per start`. `per` and `start` can be left out.
- `name`: up to 32 of a-z, 0-9 and `_`. All mods together have 32 names. Mods that use the same name share the value, and the first line counts.
- `source`: `global.x` is a global variable, `x` is a variable of the player's country, `flag:hse_x` is the number of a global flag (whole numbers only).
- `per`: the number that means 1.0. The default is 1 for a variable and 100 for a flag.
- `start`: the value in the main menu and while a flag is not set. A variable that was never set is 0.
- `haze name colour=r,g,b strength=0.6`: a colour over all land that grows with the value. `strength` is 0 to 1. At a value of 1 or more the colour covers that share of the ground.
- A wrong file is ignored and stands in the list of errors. It needs Direct3D 11, not Vulkan.

### What comes back

- The trigger says yes when the game took the shader with your names.
- In your own shader each name is `hse_value_<name>`, see the guide.

### When

- Read about 20 times a second, also while the game is paused. The map glides to a new number in half a second.
- The game saves the variables and flags, so the map shows them again after loading.
- With `-debug` a saved file is read again: sources, `per` and `start` count at once. A new name or a new or changed haze needs a restart.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- Up to 32 names for all mods. If two mods give one name different lines, the first mod counts.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Numbers from script on the map](../MAP_VALUES.md). [Example mod](../../examples/map_values).
