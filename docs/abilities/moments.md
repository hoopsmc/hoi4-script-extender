<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Moments

On_actions the extender runs when something happens. Each block goes into your own on_actions file. Without the extender the game never calls them, and there is no error.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [A province changes controller](#province-captured)
- [A land battle starts, is won, is lost](#battles)
- [A technology is finished](#technology)
- [A focus is chosen](#focus-started)
- [A focus is finished](#focus-finished)
- [A building level is finished](#building-finished)
- [A building is destroyed](#building-destroyed)
- [A division is deployed or destroyed](#divisions)
- [A ship is sunk](#ship-sunk)
- [A naval battle is won or lost](#naval-battles)
- [A decision is taken](#decision-taken)
- [Trade is ordered](#trade)
- [States of a war goal](#war-goals)
- [A click on the map](#map-clicks)
- [The land in the middle of the view](#camera-land)

<a id="province-captured"></a>
## A province changes controller

Your mod learns when advancing troops take a province.

### Example

First copy [`hse_feature_province_captured.txt`](../../demo-mod/hse_demo/common/scripted_triggers/hse_feature_province_captured.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_province_captured = {
		effect = {
			add_to_variable = { my_mod_captures = 1 }
		}
	}
}
```

### What comes back

- ROOT: the new controller. FROM: the old one. FROM.FROM: the state.
- Every change of controller while the game works out a game hour, mostly by advancing troops.
- A change made while the game stands, such as by the console or by an option the player picks in a pause, is not reported. Impassable states, closed ones too, report nothing.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="battles"></a>
## A land battle starts, is won, is lost

Your mod can react to every land battle.

<img src="../images/war.webp" width="420" alt="In Ethiopia states glow red as battles start, and one turns to ash when its battle is won">

### Example

First copy [`hse_feature_battles.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_battles.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_battle_won = {
		effect = {
			add_to_variable = { my_mod_victories = 1 }
		}
	}
	# Without the extender the weekly pulse stands in.
	on_weekly = {
		effect = {
			if = {
				limit = { NOT = { hse_feature_battles = yes } }
				if = {
					limit = { has_war = yes }
					add_to_variable = { my_mod_victories = 0.25 }
				}
			}
		}
	}
}
```

### What comes back

- Three on_actions: `hse_on_battle_started`, `hse_on_battle_won`, `hse_on_battle_lost`.
- ROOT: a country of that side. FROM: the first enemy. FROM.FROM: the state.
- Each runs once for every country of a side.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="technology"></a>
## A technology is finished

Your mod learns which technology a country finished.

### Example

First copy [`hse_feature_technology.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_technology.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_technology_finished_radio = {
		effect = {
			add_political_power = 10
		}
	}
}
```

### What comes back

- `hse_on_technology_finished` for every technology and `hse_on_technology_finished_<technology>` for one.
- ROOT: the country.
- Also when script gives a technology during a game hour, not when it does so while the game stands.

### When

- At the end of the game hour. Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="focus-started"></a>
## A focus is chosen

Your mod can react when a country begins a focus.

### Example

First copy [`hse_feature_focus_start.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_focus_start.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_focus_started = {
		effect = {
			add_political_power = 5
		}
	}
}
```

### What comes back

- `hse_on_focus_started` and `hse_on_focus_started_<focus>`.
- ROOT: the country.

### When

- At the end of the next game hour. A choice made while paused is kept until then.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="focus-finished"></a>
## A focus is finished

Your mod can react after the reward of a focus.

### Example

First copy [`hse_feature_focus.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_focus.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_focus_finished = {
		effect = {
			add_political_power = 5
		}
	}
}
```

### What comes back

- `hse_on_focus_finished` and `hse_on_focus_finished_<focus>`.
- ROOT: the country.
- A focus that script completes while the game stands, such as by an option picked in a pause, is not reported.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="building-finished"></a>
## A building level is finished

Your mod learns what was built, and where.

### Example

First copy [`hse_feature_construction.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_construction.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_building_finished_infrastructure = {
		effect = {
			add_political_power = 5
		}
	}
}
```

### What comes back

- `hse_on_building_finished` and `hse_on_building_finished_<building>`.
- ROOT: the builder. FROM: the state. Once for each level.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="building-destroyed"></a>
## A building is destroyed

Your mod learns when damage leaves no working level of a building.

### Example

First copy [`hse_feature_construction.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_construction.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_building_destroyed = {
		effect = {
			add_stability = -0.01
		}
	}
}
```

### What comes back

- `hse_on_building_destroyed` and `hse_on_building_destroyed_<building>`.
- ROOT: the country that holds the place. FROM: the state.
- Nobody knows yet if bombing counts.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="divisions"></a>
## A division is deployed or destroyed

Your mod learns when a country gains or loses a division.

### Example

First copy [`hse_feature_divisions.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_divisions.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_division_destroyed = {
		effect = {
			add_to_variable = { my_mod_losses = 1 }
		}
	}
}
```

### What comes back

- `hse_on_division_destroyed` and `hse_on_division_deployed`. ROOT: the owner.
- Counted: battle losses, overrun, surrender, disbanding, deletion by script, training and creation by script.
- Not counted: transfers, ships, decoy divisions, loading a save, removing a whole template at once.

### When

- At the end of the next game hour. It also notes what happens while the game is paused.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="ship-sunk"></a>
## A ship is sunk

Your mod learns who lost a ship and who sank it.

### Example

First copy [`hse_feature_naval.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_naval.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_ship_sunk = {
		effect = {
			add_war_support = -0.01
		}
	}
}
```

### What comes back

- ROOT: the owner of the ship. FROM: the country that sank it. There is no FROM when no country sank it.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="naval-battles"></a>
## A naval battle is won or lost

Your mod can react to battles at sea.

### Example

First copy [`hse_feature_naval.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_naval.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_naval_battle_won = {
		effect = {
			add_war_support = 0.01
		}
	}
}
```

### What comes back

- `hse_on_naval_battle_won` and `hse_on_naval_battle_lost`.
- ROOT: a country of that side. FROM: the first enemy. Once for each country.

### When

- At the end of the game hour in which it happens.
- Only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="decision-taken"></a>
## A decision is taken

Your mod learns when the player, the AI or script takes a decision.

### Example

First copy [`hse_feature_decisions.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_decisions.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_decision_taken = {
		effect = {
			add_to_variable = { my_mod_decisions = 1 }
		}
	}
}
```

### What comes back

- `hse_on_decision_taken` and `hse_on_decision_taken_<decision>`.
- ROOT: the country.
- For a targeted decision the target is not passed on.

### When

- At the end of the next game hour. It also notes what happens while the game is paused.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="trade"></a>
## Trade is ordered

Your mod learns who buys from whom.

### Example

First copy [`hse_feature_trade.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_trade.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	hse_on_trade_made = {
		effect = {
			add_political_power = 1
		}
	}
}
```

### What comes back

- ROOT: the buyer. FROM: the seller.
- A changed amount is reported again. The end of a trade and trade made by script are not reported. The amount is not passed on.

### When

- At the end of the next game hour. It also notes what happens while the game is paused.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="war-goals"></a>
## States of a war goal

Your mod can ask which states a war is about.

### Example

First copy [`hse_feature_war_goals.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_war_goals.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	on_declare_war = {
		effect = {
			if = {
				limit = { hse_feature_war_goals = yes }
				set_country_flag = hse_read_war_goals
			}
			else = {
				add_war_support = 0.01
			}
		}
	}
	hse_on_war_goal_state = {
		effect = {
			FROM.FROM = { set_state_flag = my_mod_war_aim }
		}
	}
	hse_on_war_goals_read = {
		effect = {
			add_political_power = 10
		}
	}
}
```

### What it takes

- Country flag `hse_read_war_goals`. The extender clears it after reading.

### What comes back

- `hse_on_war_goal_state` once for each state, and `hse_on_war_goal_state_<type of war goal>`, such as `_take_state`.
- ROOT: your country. FROM: the enemy. FROM.FROM: the state.
- `hse_on_war_goals_read` then runs once for each enemy, without FROM.FROM, also when no state was named.
- A country with no war goals in a running war gets nothing.

### When

- At the end of the next game hour, so only while the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Seen in the game.

<a id="map-clicks"></a>
## A click on the map

Your mod can react to a click on the map, also while paused.

### Example

First copy [`hse_feature_map_clicks.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_map_clicks.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	on_startup = {
		effect = {
			if = {
				limit = { hse_feature_map_clicks = yes }
				set_global_flag = hse_map_clicks
			}
			else = {
				log = "my_mod: map clicks need the extender"
			}
		}
	}
	hse_on_map_clicked = {
		effect = {
			if = {
				limit = { check_variable = { global.hse_clicked_state > 0 } }
				set_variable = { my_mod_state = global.hse_clicked_state }
			}
		}
	}
}
```

### What it takes

- Global flag `hse_map_clicks` for the left button, `hse_map_right_clicks` for the right one.
- With the right button flag set, the game gives no order on a right click.

### What comes back

- `hse_on_map_clicked` and `hse_on_map_right_clicked`. ROOT: the player. FROM: the state, none at sea.
- Variables `global.hse_clicked_province` and `global.hse_clicked_state`.
- Clicks on windows, unit counters and drag frames do not count.

### When

- At once, also while paused.
- Do not change the player's country or load a game here. Events with a delay wait until the clock runs.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Example mod](../../examples/map_clicks).

<a id="camera-land"></a>
## The land in the middle of the view

Your mod knows which state the player looks at.

### Example

First copy [`hse_feature_camera_land.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_camera_land.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/on_actions/my_mod.txt`

```
on_actions = {
	on_startup = {
		effect = {
			if = {
				limit = { hse_feature_camera_land = yes }
				set_global_flag = hse_camera_land
			}
			else = {
				log = "my_mod: the view is not known without the extender"
			}
		}
	}
	hse_on_camera_land = {
		effect = {
			set_variable = { my_mod_seen_state = global.hse_camera_state }
		}
	}
}
```

### What it takes

- Global flag `hse_camera_land`.

### What comes back

- `hse_on_camera_land`. ROOT: the player. FROM: the state.
- `global.hse_camera_state` (0 at sea), `global.hse_camera_province`, `global.hse_camera_height` (0 nearest, 100 farthest).

### When

- The variables follow the view as it moves. The on_action comes when another state is in the middle and the view has rested for 0.4 seconds, also while paused.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Example mod](../../examples/camera_land).
