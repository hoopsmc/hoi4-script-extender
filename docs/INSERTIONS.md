# Insertions

Put your changes in `hse/insertions/<any name>.txt` in your mod. Use a relative path to a game data file such as `interface/alerts.gui`, `common/ideas/my_ideas.txt` or `gfx/FX/pdxmap.shader`. The extender reads the file from the game or an active mod. It rejects absolute paths, parent folders, saves and its own `hse_` trigger files.

A syntax error skips the entire insertion file. Check the log for the line number.

An optional `in` line tells the extender where to start searching. Use `before` or `after` instead of `replace` to keep the lines you found. Use `append` without `find` to add lines at the end of the file.

```
file interface/alerts.gui
in name = "global_alerticon_window"
find
	spriteType = "GFX_global_alert_icons"
replace
	spriteType = "GFX_global_alert_icons_no_backgrounds"
end
```

### Changing a window by the name of an element

In interface files, name the element to keep the change working when another mod rearranges the window. The `of` lines apply to one change. Repeat them before each `move`, `set` or `add`.

```
file interface/alerts.gui
of global_alerticon_window
of red_alert_glow
move 4 3
of global_alerticon_window
of red_alert_glow
set scale = 0.8
of global_alerticon_window
add
	iconType = {
		name = "signal_stack"
		spriteType = "GFX_global_alert_stack"
		position = { x = -3 y = -2 }
		alwaystransparent = yes
	}
end
```

| Line | What it does | When the element is not there |
|---|---|---|
| `of name` | Names the element. Several lines lead from an element to one inside it. A part without a name, such as `background = { ... }`, is the last step by its key | |
| `set key = value` | Gives it a value, new or changed | nothing to change, not missing |
| `move x y` | Moves it from where it is now | nothing to change, not missing |
| `add` to `end` | Puts new elements inside. An identical group of named elements goes in once. If some names are taken or a definition differs, the group counts as missing | counts as missing |

- Part names are shared across mods. Use your mod’s prefix, for example `part signal_alerts` with `hse_missing_signal_alerts`.
- When two mods set the same property or move the same element, the first change stays. A different request counts as missing. See [how to tell the player](INTERFACE.md#telling-the-player-what-is-missing).
- The extender takes the first element with the name. Name the window first when a name such as `icon` occurs often. `move` needs whole numbers that fit in a signed 32-bit integer before and after the move. New elements come last in the window, so they are drawn on top.
- **Without the extender:** the window of the game or of the other mod stays as it is.
