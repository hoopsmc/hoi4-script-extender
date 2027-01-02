# The council

Three pieces of logic in Lua, called from ordinary decisions. See [Lua in your script files](../../docs/LUA.md) for everything it can do. It needs version 0.4.0 or newer.

Copy `hse_council.mod` and the `hse_council` folder into your local mod directory, start a single-player campaign and open **The Council** under Decisions. Its text shows the results.

| Decision | What Lua does |
|---|---|
| Ask the council for support | Weighs industry, stability, war and earlier visits into one reward. The trigger closes the decision when nothing is left |
| Ask whom we would attack | Gives every neighbor a score and keeps the best. Large AI countries do the same each month |
| Help the three states most in need | Compares all owned states and gives the first three a building slot |
| Roll a dice | Lua written inside the decision |
| Make a mistake | Calls a function that is not there. `hse.log` names the file and the line |

The code is in [council.lua](hse_council/common/lua/council.lua). Start the game with `-debug`, change a number there, save, and ask again.
