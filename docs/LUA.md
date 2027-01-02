# Lua in your script files

Write logic in Lua right where the game reads script. A decision, focus, event or on_action calls it with one line, and it runs in that scope.

```text
complete_effect = { lua = "council.reward" }
available = { lua = "hoi4.get('num_of_factories') > 5" }
```

**Experimental, Windows x64, game 1.20.3.0.bb4c (9926), single player.** The download has it from version 0.4.0. To build it yourself in PowerShell: `$env:CARGO_PROFILE_RELEASE_PANIC='unwind'; cargo build --release --locked --features scene,lua`. What was seen in the game stands under [Lua in the ability list](abilities/lua.md). In a shared game effects do nothing and triggers say no.

## Start

1. [Install the extender](../README.md#install-and-remove), version 0.4.0 or newer.
2. Copy the stub `hse_feature_lua.txt` from the [example mod](../examples/lua) into `common/scripted_triggers`.
3. Put longer code into `common/lua/<name>.lua` of your mod:

```lua
function reward()
    local power = 20 + hoi4.get("num_of_factories") / 2
    if hoi4.trigger.has_war(true) then power = power / 2 end
    hoi4.effect.add_political_power(power)
end
```

4. Call it from any effect with `lua = "reward"`. In a trigger the function returns `true` or `false`.

| You write | It does |
|---|---|
| `lua = "reward"` | Calls that function |
| `lua = "council.reward"` | Calls a function in a table |
| `lua = "reward(5)"`, `lua = "hoi4.set('x', 1)"` | Runs the text. Use single quotes inside |
| `lua = "hoi4.get('x') > 5"` in a trigger | The answer is the value. `false` and `nil` are no |
| `log = "lua: reward"` | The same. Without the extender it is an ordinary line in the game's log |

Without the extender the game does not know the word `lua` and writes one line about it to its `error.log`. Use the `log` form when your mod must stay clean there. Give both kinds of player a way with `if = { limit = { hse_feature_lua = yes } ... else = { ... } }`.

## Tooltips

A `lua` line in an effect writes its own tooltip. When the player points at the decision, the extender runs your function without changing anything and shows the game's own lines for every effect it would carry out, each state or country under its name.

```text
+45 political power
Berlin:
  +1 building slot
```

- The numbers are the ones of this moment. `hoi4.set` counts within the tooltip and is forgotten after it.
- At `hoi4.random`, a `random_` scope or a variable that was just set to a name, the tooltip ends. It shows only what is certain.
- `hoi4.tooltip("my_key")` shows your localisation text instead. Use it for a surprise, or for a function that only sets variables.

A trigger shows its line by itself when the answer hangs on one condition of the game, such as `lua = "hoi4.trigger.has_war(false)"`. For numbers and several conditions call `hoi4.tooltip`, otherwise the player sees no reason:

```lua
function rich()
    hoi4.tooltip("rich_tt")
    return hoi4.get("num_of_factories") > 5 and hoi4.get("stability") > 0.5
end
```

## What Lua can ask the game

| Call | Takes | Returns |
|---|---|---|
| `hoi4.get(name)` | Any name that `set_variable` accepts as a value: `x`, `FROM.x`, `global.x`, `GER.stability`, `building_level@arms_factory`, `list^0` | A number, 0 when nothing is stored |
| `hoi4.get(name, default)`, `hoi4.has(name)` | The name of a variable | The default when nothing is stored, `true` when something is |
| `hoi4.set(name, value)` | A number, or a name as text: `"THIS"`, `"GER"`, `"FROM.x"` | |
| `hoi4.country(name)` | `"THIS"`, `"ROOT"`, `"FROM"`, `"PREV"` or a variable | A tag such as `"GER"`, or `nil` |
| `hoi4.state(name)` | The same | A state ID, or `nil` |
| `hoi4.numbers(array)`, `hoi4.countries(array)`, `hoi4.states(array)` | The name of an array | A list |
| `hoi4.effect.<name>(value)` | Any effect of the game or of a mod. A table becomes a block | |
| `hoi4.trigger.<name>(value)` | Any trigger | `true` or `false` |
| `hoi4.effect("text")`, `hoi4.trigger("text")` | Plain script | As above |
| `hoi4.scope(who, act)` | A tag, a state ID, `"capital_scope"`, `"var:x"`, `"FROM"` and a function | What the function returns, `nil` when the scope does not exist |
| `hoi4.each(kind, limit, act)` | `"owned_state"`, `"neighbor_country"`, `"country"`, what follows `every_` and `any_`. The limit is script and can be left out | Runs the function in each. `return true` stops |
| `hoi4.random(n)` | A whole number, or nothing | 1 to `n`, or 0 up to 1. From the game's own random numbers |
| `hoi4.date()` | | `year`, and `days` as a running count |
| `hoi4.tooltip(key)` | A localisation key | Nothing. Outside of a tooltip it does nothing |
| `hoi4.log(...)` | Anything | A line in `hse.log` |

Flags use the game's own words:

```lua
hoi4.effect.set_country_flag { flag = "asked", value = 2, days = 30 }
if hoi4.trigger.has_country_flag("asked") then ... end
```

Numbers have five digits after the point, as everywhere in script. A country and a state are stored as names: `hoi4.set("target", "FRA")` can be shown with `[?target.GetName]`.

## Windows

With the Lua build, check `hse_feature_lua_windows = yes`. Put registrations at
the top level of a file in `common/lua`. Use the names from the game's or your
mod's `.gui` file. A handle stores two names and looks up the control on each
call. A visible window wins if two have the same name. The search includes
child windows and leaves out list rows and map icons.

```lua
local window = "countrypoliticsview"
hoi4.on_open(window, function()
    local debt = hoi4.element(window, "my_debt")
    debt:set_text(tostring(hoi4.get("my_debt")))
    debt:set_visible(hoi4.get("my_debt") > 0)
end)
hoi4.element(window, "my_button"):on("click", function(ui)
    hoi4.effect.add_political_power(-10)
    ui.element:set_picture("GFX_my_button_used")
end)
hoi4.hotkey("ctrl+shift+m", function() hoi4.effect.add_political_power(10) end)
```

The [Politics example](../examples/lua_windows/hse_lua_windows) adds the two
controls. Click the button to spend 10 political power and pay down the debt.
Ctrl+Shift+M gives 10 power back while Politics is open.

| Call | Result |
|---|---|
| `hoi4.is_open(window)`, `element:exists()` | Is the window visible? Does the control exist, even if hidden? |
| `element:set_text(text)` | An instant text box shows the translation of a localisation key or the text itself. |
| `element:set_picture(sprite, frame)`, `element:set_frame(n)` | Change a standard button or icon. Frames start at 1. Omitting the frame selects 1. |
| `element:set_visible(bool)`, `element:set_enabled(bool)` | Show or hide a control, or enable or disable a button or icon. |
| `element:point(seconds)` | With `scene`, queue one glide to a standard button. Give positive seconds. A true result means queued. Mouse input or Escape cancels it. See [the guide](../examples/guide/README.md#call-from-lua). |
| `element:position()`, `element:set_position(x, y)`, `element:move(x, y, seconds)` | Read two coordinates, place a button, icon or label, or ease it to the destination in real seconds, even while paused. |
| `element:size()`, `element:set_size(w, h)` | Read or set the control's width and height. This does not rescale the artwork. |

Use `element:on(event, fn, options)` for `click`, `right_click`, `hover`,
`leave` or `wheel`. The handler receives `ui.window`, `ui.name`, `ui.event`,
`ui.shift`, `ui.ctrl` and the control as `ui.element`. For the wheel,
`ui.wheel` is 1 up or -1 down. Handlers run in file order on the game
thread in the player's country, even in pause. A later `{replace = true}`
overrides previous handlers and suppresses the game's click. A failure
leaves the game action available and reports the file and line.

Pass `{window = "countrypoliticsview"}` as the third argument to
`hoi4.hotkey` to limit a key to that window. Keys ignore repeats and text
input. Use Ctrl, Shift or Alt with a letter, digit, F1 through F24, Space,
Tab, Enter, Esc, Left, Right, Up, Down, PageUp, PageDown, Home or End.

Calls return `false` for missing or unsupported controls. Triggers may only
read. Windows are off in shared games. Closing a window cancels movement.
Keep lasting values in game variables and apply them again in `on_open`
when the game opens or rebuilds the window. Reloading the Lua files
replaces their handlers.

## Ask the map

Find a road across states or separate a country's land into connected regions. Copy both stubs from the [example mod](../examples/lua/hse_council/common/scripted_triggers) and check `hse_feature_lua_map = yes` before using these calls.

| Call | Answer |
|---|---|
| `hoi4.neighbours(state)` | Adjacent state IDs in increasing order, once each. Pass `true` as a second argument to include impassable borders and states. An unknown state gives an empty list |
| `hoi4.distance(a, b)` | The game's `a.distance_to@b` between state centres, or `nil` for an unknown state |
| `hoi4.path(from, to, cost)` | The cheapest route including both ends, or `nil` if either end is unknown or no route exists |
| `hoi4.regions(list)` | Connected groups using only the supplied states. Biggest first, then lowest ID. Each group is sorted. Duplicate and unknown IDs drop out |

A step costs one unless you supply a function. It runs once per state considered for entry, including the destination. The start costs nothing. Return a finite number of zero or more, or `nil` to block entry. Equal totals visit the lower state ID first. A cost error ends the call. The search and your function share the Lua step limit.

```lua
local route = hoi4.path(64, 66, function(state)
    if state == 65 then return nil end
    return 1
end)
if route then hoi4.set("next_state", route[2]) end
```

The first neighbour, path or region query reads the borders for this call. One open crossing connects two states. Impassable states stand alone in a region list. A road follows the map only. Use costs for rules such as military access.

See [road.lua](../examples/lua/hse_council/common/lua/road.lua) for a monster's next step and [split.lua](../examples/lua/hse_council/common/lua/split.lua) for the heartland and breakaway regions.

## Example

A rival looks at each neighbour outside its faction and remembers the best victim.

```lua
function rival()
    local own, best, most = hoi4.get("num_divisions")
    hoi4.each("neighbor_country", "NOT = { is_in_faction_with = ROOT }", function()
        local points = hoi4.get("num_of_factories") + 2 * (own - hoi4.get("num_divisions"))
        if not most or points > most then
            best, most = hoi4.country("THIS"), points
        end
    end)
    if best then
        hoi4.set("rival_target", best)
        hoi4.effect.add_ai_strategy { type = "antagonize", id = best, value = 100 }
    end
end
```

The [example mod](../examples/lua) has this, a reward that depends on four values, and a list of the three states most in need.

## Rules

- **Lua remembers nothing.** Only variables and flags are in a save. A changed local at the top of a file is set back after the call, and writing to a global or to a table from a file is an error that says so. Use `local` inside your functions.
- **A trigger only looks.** `set`, `effect` and `random` are errors there.
- **A call has a million steps.** Then it stops with an error. The count is of Lua's own steps, never of time.
- **The same everywhere.** `pairs` goes through numbers, then texts in order. `math.random`, `sin`, `exp` and `log` are missing. So are files, network, programs, `require`, `load` and `debug`.
- **All files share one space.** Put your functions into one table with your own name. A file with the name of another mod's file replaces it, the later mod wins.
- **Not while history loads.** `lua` in `history/` does nothing. Use `on_startup`.
- **An error ends that call.** What it changed before stays, a trigger says no and the game goes on.

## Find a mistake

`%LOCALAPPDATA%\hoi4-script-extender\hse.log` names file, line and reason:

```text
lua: common/lua/council.lua:31: attempt to compare nil with number
lua: common/decisions/council.txt:40 lua:1: attempt to call a nil value (global 'rewrd')
```

A mistake in script text that Lua hands to the game also stands in the game's `error.log`. The same message is logged three times at most.

Start the game with `-debug` and a saved `.lua` file counts at the next call, about a second later. When the new version cannot be read, the one before stays.

`cargo run --features lua --example lua_try -- <mod>/common/lua` finds typing errors without the game. Set `$env:CARGO_PROFILE_DEV_PANIC='unwind'` first.

Lua 5.4 is copyright Lua.org, PUC-Rio. The bridge uses [mlua](https://github.com/mlua-rs/mlua). See [NOTICE](../NOTICE).
