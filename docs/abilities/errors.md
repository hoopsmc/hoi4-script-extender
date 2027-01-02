<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Errors and debugging

Find the faults of your mod.

New to the extender? Read [what it is and the words used here](../ABILITIES.md) first.

- [See the faults of your mod in the game](#faults)

<a id="faults"></a>
## See the faults of your mod in the game

The game shows a list of your script errors and reads changed files again.

### Example

First copy [`hse_present.txt`](../../demo-mod/hse_demo/common/scripted_triggers/hse_present.txt) unchanged to `common/scripted_triggers/` in your mod.

`Launch options of hoi4.exe`

```
-debug
```

### What it takes

- Start the game with `-debug`. A small line at the lower left of the campaign counts the faults. With nothing to report there is no line.
- Ctrl+Shift+E or a click on the line opens and closes the list. PageUp and PageDown turn its pages. Ctrl+Shift+L copies the page as text.

### When

- It looks for changes once a second, also while paused.

### Where it works

Single player, game started with `-debug`. It needs the download with scenes.

### How sure

Experimental. Only the code was checked. It waits for a test in the game.

### More

[Errors](../ERRORS.md).
