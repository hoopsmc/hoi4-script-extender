# A mod with one fault of each kind

`hse_faulty` shows the list of faults of [`-debug`](../../docs/ERRORS.md). Copy the folder and `hse_faulty.mod` into the game's `mod` folder, start the game with `-debug` and load a campaign.

| File | Fault |
|---|---|
| `hse/camera.txt` | line 5 has one of its two places |
| `hse/scenes.txt` | the zoom in line 5 is out of range |
| `hse/insertions/faulty.txt` | `replase` is no word |
| `common/lua/faulty.lua` | a bracket is missing |
| `common/decisions/hse_faulty.txt` | the game does not know `colour_of_the_day` |

`fixed/` holds corrected files. Copy one over its faulty twin while the game runs and watch the list.
