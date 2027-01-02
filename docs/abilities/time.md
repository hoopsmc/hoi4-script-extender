<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Time and pause

Game speed, pause and the date.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Set the game speed](#speed)
- [Hold a speed for an event](#speed-lock)
- [Stop the player from pausing](#no-pause)
- [Pause once](#pause-once)
- [Hide or replace the date](#date)
- [Pause until your window closes](#pause-hold)
- [A longer pause for a solo lesson](#guide-pause)

<a id="speed"></a>
## Set the game speed

Your mod sets the speed of the clock.

### Example

First copy [`hse_feature_time.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_time.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_speed = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_time = yes }
				set_global_flag = { flag = hse_speed value = 3 }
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

- Global flag `hse_speed`, value 1 to 5. Without a value it is 1. Other numbers do nothing.
- It is set again after each game hour. Clear the flag to give the speed back.

### When

- After the next game hour.
- The game saves the flag.

### Where it works

Single player. In a shared game it does nothing.

### Together with others

- There is one speed flag for all mods. Events that set it change each other's speed.

### How sure

Seen in the game.

<a id="speed-lock"></a>
## Hold a speed for an event

The speed stays, also when the player presses the speed buttons.

<img src="../images/speed.webp" width="420" alt="The pointer presses the speed button and the speed does not change">

### Example

First copy [`hse_feature_speed_lock.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_speed_lock.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_speed_lock = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_speed_lock = yes }
				set_global_flag = { flag = hse_speed value = 5 days = 3 }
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

- Global flag `hse_speed`, value 1 to 5, with `days`. A flag without `days` does not lock.
- Pause still works.

### When

- At the next game hour, or when somebody changes the speed. It ends when the days are over or you clear the flag.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).

<a id="no-pause"></a>
## Stop the player from pausing

For some days the pause key and button cannot stop the clock.

### Example

First copy [`hse_feature_no_pause.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_no_pause.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_no_pause = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_no_pause = yes }
				set_global_flag = { flag = hse_no_pause value = 1 days = 3 }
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

- Global flag `hse_no_pause` with value 1 and `days`.
- The player can still unpause. Pauses by the game itself and menus still work.

### When

- It holds for the `days` of the flag, and days only pass while the clock runs. Loading a save ends it.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).

<a id="pause-once"></a>
## Pause once

The game pauses.

### Example

First copy [`hse_feature_time.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_time.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_pause_once = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_time = yes }
				set_global_flag = hse_pause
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

- Global flag `hse_pause`. The extender clears it.

### When

- After the next game hour. If the game is already paused by then, it stays as it is.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="date"></a>
## Hide or replace the date

The top bar shows no date, or your own text.

<img src="../images/date.webp" width="420" alt="The date in the top bar reads Siege, day 1, then day 2">

### Example

First copy [`hse_feature_time.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_time.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_date = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_time = yes }
				set_global_flag = hse_date_hidden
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

- Global flag `hse_date_hidden`, or `hse_date_text_<key>` with your localisation key.

### When

- After the next game hour, so not while the game is paused. A later change of the flag shows when the game draws the date again.
- Clear the flag to show the date again. The game saves the flag.

### Where it works

Single player. Also in a shared game: it changes only what one player sees. A shared game has not been tried.

### Together with others

- Hidden wins. Two different text keys leave the normal date.

### How sure

Seen in the game.

<a id="pause-hold"></a>
## Pause until your window closes

The game pauses when your window opens and goes on when it closes.

### Example

First copy [`hse_feature_pause_hold.txt`](../../examples/event_controls/common/scripted_triggers/hse_feature_pause_hold.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_pause_hold = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_pause_hold = yes }
				set_global_flag = { flag = hse_pause_hold value = 3 }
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

- Global flag `hse_pause_hold`, value 1 to 9: your reason.
- Clear it with `clr_global_flag = hse_pause_hold` in every option that closes the window.

### When

- At once. The game goes on when you clear the flag, or after 120 seconds of real time. A pause that the player or the game made stays.
- If the game is already paused, it stays paused after your window closes.
- When the player presses Space or the pause button, the player decides again. After loading a save, clear the flag before you set it again.

### Where it works

Single player. In a shared game it may also work for the host. Nobody has tried it. It needs the download with camera or scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/event_controls/README.md).

<a id="guide-pause"></a>
## A longer pause for a solo lesson

A lesson can keep the game paused for longer than two minutes.

### Example

First copy [`hse_feature_guide_pause.txt`](../../examples/guide/hse_guide/common/scripted_triggers/hse_feature_guide_pause.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_guide_pause = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_guide_pause = yes }
				set_global_flag = { flag = hse_pause_hold value = 1 }
				set_country_flag = hse_guide_pause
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

- Global flag `hse_pause_hold`, value 1 to 9, and country flag `hse_guide_pause` on the player. Clear both when the lesson ends.

### When

- At once. No time limit. The player can still unpause with Space or the pause button.
- If the game is already paused, it stays paused after the lesson ends.

### Where it works

Single player. In a shared game it does nothing. It needs the download with camera or scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Guide](../../examples/guide/README.md).
