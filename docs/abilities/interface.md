<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Interface

Windows, messages, counters and the pointer.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [Hide messages](#messages)
- [Let a production line stop](#lines)
- [Add lines to a file of the game](#insertions)
- [Point at a button in a lesson](#guide-pointer)
- [Remember a choice in a later campaign](#campaign-memory)

<a id="messages"></a>
## Hide messages

Your mod hides the message popups of the game.

### Example

First copy [`hse_feature_messages.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_messages.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_messages = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_messages = yes }
				set_global_flag = hse_messages_hidden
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

- Global flag `hse_messages_hidden` for all, `hse_diplomatic_messages_hidden` for diplomacy only. A name with `_something` after it works too, so two mods can each set their own. The value means nothing.
- The windows of events, `news_event` too, are not messages. They still come.

### When

- At once: the flag is read when a message arrives. A flag set before an effect and cleared right after it hides only the messages of that effect.
- In the first game hour after the game was started, messages are not hidden yet.
- The game saves the flag. Messages are hidden until you clear it.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="lines"></a>
## Let a production line stop

The player can take the last factory away from a production line.

### Example

First copy [`hse_feature_lines.txt`](../../demo-mod/hse_rules_demo/common/scripted_triggers/hse_feature_lines.txt) unchanged to `common/scripted_triggers/` in your mod.

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_lines = {
		icon = generic_political_discussion
		cost = 0
		fire_only_once = no
		complete_effect = {
			if = {
				limit = { hse_feature_lines = yes }
				set_global_flag = hse_lines_can_stop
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

- Global flag `hse_lines_can_stop`. The line stays in the list and produces nothing. Only the lowest value of the button changes.

### When

- After the next game hour, also after loading. Clear the flag to get the normal game.
- The game saves the flag.

### Where it works

Single player. In a shared game it does nothing.

### How sure

Tested without the game. Nobody has seen it in the game yet.

<a id="insertions"></a>
## Add lines to a file of the game

Your mod changes a window or another file without replacing it, so several mods can change the same one.

<img src="../images/x-window.webp" width="420" alt="An insertion file that moves and shrinks a part of the alert window">

### Example

First copy [`hse_feature_insertions.txt`](../../demo-mod/hse_moments_demo/common/scripted_triggers/hse_feature_insertions.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/insertions/my_mod.txt`

```
file interface/alerts.gui
in name = "global_alerticon_window"
find
	spriteType = "GFX_global_alert_icons"
replace
	spriteType = "GFX_global_alert_icons_no_backgrounds"
end
```

### What it takes

- A file in `hse/insertions/`. A syntax error skips the whole file, the log names the line.
- A piece that does not find its place is left out and the log names it. The other pieces go in.

### What comes back

- Without the extender the window stays as it is.

### When

- While the game reads the file.

### Where it works

Single player. Also in a shared game when the extender runs in [visual mode](../MULTIPLAYER.md): it changes only what one player sees. A shared game has not been tried.

### Together with others

- The pieces of all mods go in, in the order of the mods. If two mods ask for different values of the same thing, the first one stays.

### How sure

Seen in the game.

### More

[All commands](../INSERTIONS.md).

<a id="guide-pointer"></a>
## Point at a button in a lesson

The mouse pointer travels to a button of your lesson and shows the player where to click.

### Example

First copy [`hse_feature_guide_pointer.txt`](../../examples/guide/hse_guide/common/scripted_triggers/hse_feature_guide_pointer.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/guide_elements.txt`

```
# alias window button
menu topbar menu_button
```

`common/scripted_effects/my_mod.txt`

```
my_mod_open = {
    if = {
        limit = { is_ai = no hse_feature_guide_pointer = yes }
        clr_country_flag = hse_guide_to_menu
        set_country_flag = hse_guide_open
    }
}
# Call later, after a still frame with the mouse released.
my_mod_point = {
    if = {
        limit = { has_country_flag = hse_guide_open }
        set_country_flag = hse_guide_to_menu
    }
}
my_mod_leave = {
    clr_country_flag = hse_guide_to_menu
    clr_country_flag = hse_guide_open
}
```

### What it takes

- Named buttons are experimental, pending a game check. Put the alias, window name and standard button name in `hse/guide_elements.txt`. The guide follows the drawn button as its window or list moves.
- Set `hse_guide_open` with no destination. Allow at least 100 ms and a still frame with the mouse released. Set one `hse_guide_to_<alias>` flag. Clear both flags on close.
- Mouse input or Escape stops the glide. The guide never clicks. Clear the destination between cues. Keep a manual way forward.
- With Lua you can also call `hoi4.element("topbar", "menu_button"):point(0.9)` once in a handler. True means queued.
- Measured rows in `hse/guide_targets.txt` still work for exact client sizes. A named row wins even when the button is hidden.

### When

- The guide waits up to three real seconds for the window to open. Flag requests take 0.9 seconds to travel. A hidden, covered or offscreen button gets no movement.

### Where it works

Single player. In a shared game it does nothing. It needs the download with scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Guide](../../examples/guide/README.md).

<a id="campaign-memory"></a>
## Remember a choice in a later campaign

A new campaign can ask what the player chose in an old one.

### Example

First copy [`hse_feature_campaign_memory.txt`](../../examples/memory/hse_harbour/common/scripted_triggers/hse_feature_campaign_memory.txt) unchanged to `common/scripted_triggers/` in your mod.

`hse/memory.txt`

```
memory 1
slot my_mod_choice 2
```

`common/decisions/my_mod.txt`

```
my_mod_category = {
	my_mod_recall = {
		cost = 0
		complete_effect = {
			if = {
				limit = { hse_feature_campaign_memory = yes }
				set_country_flag = hse_recall_my_mod_choice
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
	hse_on_recall_my_mod_choice_2 = {
		effect = {
			add_political_power = 50
		}
	}
	hse_on_recall_my_mod_choice_empty = {
		effect = {
			add_political_power = 10
		}
	}
}
```

### What it takes

- A file `hse/memory.txt`: the first line `memory 1`, then `slot <name> <highest choice>` for each slot. Up to 16 slots. A name starts with a letter a to z and has up to 40 of a-z, 0-9 and `_`.
- Country flags: `set_country_flag = { flag = hse_remember_<slot> value = 2 }` stores a choice from 1 to the highest, `hse_recall_<slot>` asks, `hse_forget_<slot>` erases. The extender clears the flag.

### What comes back

- `hse_on_recall_<slot>_<number>` or `hse_on_recall_<slot>_empty`, `hse_on_remember_<slot>`, `hse_on_forget_<slot>`. ROOT: the country that asked.
- `hse_on_memory_<slot>_unavailable` when it did not work: a wrong number, two requests for one slot in the same hour, or the file could not be written.

### When

- At the next game hour.
- The choice is kept in a file in the Windows profile of the player, not in the save. It belongs to your mod folder: another folder does not see it.

### Where it works

Single player. In a shared game it does nothing. It is not in the download: build the extender yourself with the feature `campaign-memory`.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Details](../../examples/memory/README.md).
