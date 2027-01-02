<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Lua

Write effects and triggers of your mod in Lua.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Write effects and triggers in Lua](#lua)
- [Ask the map: neighbours, distance, a road, regions](#lua_map)
- [Control windows: clicks, hover, wheel, keys, labels, pictures](#lua_windows)

<a id="lua"></a>
## Write effects and triggers in Lua

Script calls a Lua function of your mod by its name.

### Example

First copy [`hse_feature_lua.txt`](../../examples/lua/hse_council/common/scripted_triggers/hse_feature_lua.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/lua/my_mod.lua`

```
my_mod = {}
function my_mod.reward()
	hoi4.effect.add_political_power(25)
end
```

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_reward = {
		cost = 0
		complete_effect = {
			if = {
				limit = { hse_feature_lua = yes }
				lua = "my_mod.reward"
			}
			else = {
				add_political_power = 25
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

- Functions in `common/lua/<name>.lua` of your mod.
- `lua = "name"` in an effect or a trigger. In a trigger the function returns true or false.
- A function with an error stops there: what it changed stays, a trigger answers no, and `hse.log` names file and line.
- Lua keeps nothing between calls. Only variables and flags are saved.
- Without the extender the game does not know the word `lua` and writes a line to its `error.log`. `log = "lua: name"` in an effect does the same and stays clean.

### When

- At once, where the script stands.

### Where it works

Single player. In a shared game it does nothing. It is in the download from version 0.4.0.

### How sure

Seen in the game.

### More

[Lua guide](../LUA.md). [Example mod](../../examples/lua/README.md).

<a id="lua_map"></a>
## Ask the map: neighbours, distance, a road, regions

Lua finds a road across states or cuts a country's land into its connected parts.

### Example

First copy [`hse_feature_lua_map.txt`](../../examples/lua/hse_council/common/scripted_triggers/hse_feature_lua_map.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/lua/my_road.lua`

```
function my_road()
	local road = hoi4.path(64, 66, function(state)
		if state == 65 then return nil end
		return 1
	end)
	if road then hoi4.set("my_next_state", road[2]) end
end
```

### What it takes

- `hoi4.neighbours(state)` gives the state IDs beside it, `hoi4.distance(a, b)` the distance as the game measures it.
- `hoi4.path(from, to, cost)` gives the cheapest road with both ends, or `nil`. Your function `cost(state)` returns a number, or `nil` for no way through. Without it each step costs 1.
- `hoi4.regions(list)` cuts a list of states into connected parts, the biggest first.

### When

- At once, where the script stands.

### Where it works

Single player. In a shared game it does nothing. It is in the download from version 0.4.0.

### How sure

Seen in the game.

### More

[Ask the map](../LUA.md#ask-the-map). [Example mod](../../examples/lua/README.md).

<a id="lua_windows"></a>
## Control windows: clicks, hover, wheel, keys, labels, pictures

Lua reacts to a named control of a game or mod window and changes how it looks.

### Example

First copy [`hse_feature_lua_windows.txt`](../../examples/lua_windows/hse_lua_windows/common/scripted_triggers/hse_feature_lua_windows.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/lua/my_window.lua`

```
local button = hoi4.element("countrypoliticsview", "my_button")
button:on("click", function(ui)
	hoi4.effect.add_political_power(-10)
	ui.element:set_visible(false)
end)
```

### What it takes

- `hoi4.element(window, name)` with the names from the `.gui` file. `:on(event, function)` listens to `click`, `right_click`, `hover`, `leave` or `wheel`. Write it at the top of a `common/lua` file.
- `hoi4.on_open(window, function)` and `hoi4.hotkey("ctrl+shift+m", function, {window = window})`.
- `set_text` on instant text boxes, `set_picture` and `set_frame` on standard buttons and icons, `set_visible`, `set_enabled`, `move`, `set_size`.
- List rows and map icons are left out.

### When

- When the player acts. Changes of looks last until the window closes.

### Where it works

Single player. In a shared game it does nothing. It is in the download from version 0.4.0.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Windows](../LUA.md#windows). [Example mod](../../examples/lua_windows/hse_lua_windows).
