# Find the faults of your mod in the game

Start Hearts of Iron IV with the extender and the launch option `-debug`, in single player. A small line at the lower left of the campaign says how many faults your active mods have. Without `-debug` a player sees and pays nothing.

| Key | What it does |
|---|---|
| Ctrl+Shift+E, or a click on the line | opens and closes the list |
| PageUp, PageDown | turns the pages, 15 rows each |
| Ctrl+Shift+L | copies the rows of the page as text |

A row gives the file, the line, the reason and how often it happened. The newest stands on top. The list keeps the last 100.

## What it lists

- Faults in `camera.txt`, `scenes.txt`, `guide_targets.txt`, `water.txt`, `map_values.txt`, `land.txt` and insertions in your `hse/` folder.
- Faults in `common/lua`, when the files are read and while a script runs.
- Every line of the game's `error.log` that names a file of an active mod.

A fault without a known line shows the file alone.

## Correct it without a restart

Save the file and look at the game. It checks your `hse/` files once a second.

| File | After a change |
|---|---|
| `hse/camera.txt`, `hse/scenes.txt`, `hse/guide_targets.txt`, `hse/map_values.txt` | read again at once |
| `common/lua` | read again at the next call |
| other `hse/` files: insertions, water, land, rivers, memory, native parts | checked at once where possible, used after a restart |

A faulty version of a file leaves the version before in use.

A line of `error.log` stays in the list until the game reads that folder again. After you save a file that the game does not read again, the row says `changed, needs a restart`.

The game itself reads many of its own databases again when `-debug` is on. The extender adds a row such as `decisions reloaded: 0.2 s` and says how many faults the game found. The number can grow for a few seconds while the game still writes its log. This covers decisions, national and continuous focuses, ideas, on_actions, scripted effects, scripted triggers, scripted windows, scripted diplomatic actions, map modes, abilities, AI strategies and plans, AI roles, occupation laws and modifiers, resistance, agencies and their upgrades, power balances, peace conferences and equipment and train graphics.

Do not start the game with `-nofilewatcher`, which switches this off. A folder that your mod did not have when the game started is not watched.

The example [`examples/faulty`](../examples/faulty) has one fault of each kind.
