<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Battles and units

Orders for divisions, battles and plans.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Take all organisation from your own divisions](#battle-retreat)
- [Take all organisation from the enemy](#battle-win)
- [Add or take strength and organisation](#battle-strength)
- [Plan a parachute landing](#drop)
- [Mark one division and hold it](#division-mark)
- [Figures beside a marked division](#companions)

<a id="battle-retreat"></a>
## Take all organisation from your own divisions

Your fighting divisions lose all organisation.

### Example

First copy [`hse_feature_battle_orders.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_battle_orders.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_battle_retreat = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_battle_orders = yes }
				set_country_flag = hse_battle_retreat
			}
			else = {
				army_experience = 10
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

- Country flag `hse_battle_retreat`. The extender clears it after the next game hour, also when none of your divisions is fighting.

### What comes back

- Nothing. The game decides if the divisions move or stop.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- It works once. The extender clears the flag, also when none of your divisions is fighting.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Retreat and win in the same hour cancel both.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="battle-win"></a>
## Take all organisation from the enemy

The divisions that fight against you lose all organisation.

### Example

First copy [`hse_feature_battle_orders.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_battle_orders.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_battle_win = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_battle_orders = yes }
				set_country_flag = hse_battle_win
			}
			else = {
				army_experience = 10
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

- Country flag `hse_battle_win`. Reserves count too.

### What comes back

- Nothing. The game decides how the battle ends.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- It works once. The extender clears the flag, also when none of your divisions is fighting.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- Retreat and win in the same hour cancel both.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="battle-strength"></a>
## Add or take strength and organisation

Your fighting divisions get stronger or weaker.

### Example

First copy [`hse_feature_battle_orders.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_battle_orders.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_battle_strength = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_battle_orders = yes }
				set_country_flag = { flag = hse_battle_strength value = 20 }
				set_country_flag = { flag = hse_battle_organisation value = 30 }
			}
			else = {
				army_experience = 10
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

- Country flags `hse_battle_strength` and `hse_battle_organisation`. The value is a percent of the full strength or organisation of each division. A negative value takes away.
- Strength never drops to zero. Only land battles count.

### When

- At the next game hour. A flag set while the game is paused waits until the clock runs.
- It works once. The extender clears the flag, also when none of your divisions is fighting.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="drop"></a>
## Plan a parachute landing

Your paratroopers get a target province.

### Example

First copy [`hse_feature_drop.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_drop.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_drop = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_drop = yes }
				set_country_flag = hse_drop_3007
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

- Country flag `hse_drop_<province>`, with the number of a land province.
- Paratroopers of one army must stand on an air base. With several targets the lowest number comes first.

### What comes back

- Nothing. The game decides when and whether the planes fly. A flag that cannot work is cleared and the log says why.

### When

- It takes at least two game hours: one for the order, one for the target. The extender then clears the flag.
- It gives up after 48 game hours.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="division-mark"></a>
## Mark one division and hold it

Your mod marks one division, finds it again and can stop it from moving.

### Example

First copy [`hse_feature_division_mark.txt`](../../examples/companions/hse_companions/common/scripted_triggers/hse_feature_division_mark.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
# The two lines with `log` also load without the extender. Then they only write to the log.
my_mod_category = {
	my_mod_mark = {
		icon = generic_political_discussion
		cost = 0
		complete_effect = {
			capital_scope = {
				every_state_division = {
					random_select_amount = 1
					log = "hse: mark held"
				}
			}
			if = {
				limit = { NOT = { hse_feature_division_mark = yes } }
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

- Division scope. `hse_mark_division = <mark>`, `hse_unmark_division = <mark>`, trigger `hse_division_marked = <mark>`. A mark has up to 64 of a-z, 0-9 and `_`.
- The plain game does not know these three words. A mod that must also load without the extender writes `log = "hse: mark <mark>"`, `log = "hse: unmark <mark>"` and the trigger `log = "hse: marked <mark>"`. That trigger is true in the plain game, so also ask `hse_feature_division_mark = yes`.
- The mark `held`, or any mark with the global flag `hse_mark_holds_<mark>`, holds the division: orders to move, redeploy or sail give it no path. A retreat is not stopped.
- The three words write no line into a tooltip.

### When

- At once. The save keeps the mark.
- Once a game day the extender removes the marks of divisions that are gone.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Example mod](../../examples/division_mark).

<a id="companions"></a>
## Figures beside a marked division

A horse, a banner or a beast stands, walks and fights beside one chosen division.

### Example

First copy [`hse_feature_companions.txt`](../../examples/companions/hse_companions/common/scripted_triggers/hse_feature_companions.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/companions.txt`

```
# mark  entity  side  behind  scale  standing walking fighting
escort cavalry_2_entity 3 2 0.5 idle move attack
```

`common/scripted_effects/my_escort.txt`

```
my_escort = {
	capital_scope = {
		every_state_division = {
			random_select_amount = 1
			log = "hse: mark escort"
		}
	}
}
```

### What it takes

- `hse/companions.txt`, one line for each figure: mark, entity, distance to the side and behind in map units, size, and the names of the entity states for standing, walking and fighting.
- A negative side puts the figure on the other flank. Repeat a mark on more lines for a group.
- The division carries the mark, see [Mark one division and hold it](#division-mark).
- The 64 figures nearest to the camera are shown, across all mods.
- A file with a wrong line is left out and named in `hse.log`. The files of other mods still work.

### When

- As soon as the division has the mark and its own model is drawn. Zoomed out the figures go with the units.
- The save keeps the marks, and the figures come back after a load.
- Single player only. Needs 3D units switched on.

### Where it works

Single player. In a shared game it does nothing. It needs the download with scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Example mod](../../examples/companions/README.md).
