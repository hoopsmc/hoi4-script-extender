# A mounted escort

Copy the folder and its .mod file into your mod directory. Enable the example
with a scene build of the extender. Start as Germany in 1936 in single player.
Turn on 3D units and zoom in on province 692. Run `effect hse_escort = yes`
once before moving any divisions. Look for a horse beside the soldier.
Order the soldier east to province 3688. Save on the way and reload.
The same soldier should still have the horse. Run
`effect hse_dismiss_escort = yes` to remove it.

Each line of `hse/companions.txt` gives a division mark, an entity, side and
rear offsets in map units, a positive scale and three entity state names
for standing, moving and fighting. Use a negative side to switch flanks.
Use spaces or tabs. A # starts a comment. A malformed line leaves this file out.
Repeat a mark on separate lines for a group. The closest 64 figures to the
camera win across all active mods. Only a division with its own drawn model
can carry figures. Zooming out hides them with the units.

To choose a different division, run `log = "hse: mark escort"` in its scope.
The save keeps the mark. The extender rebuilds the escort when the unit appears.
The horse comes from the base game. This example still needs an in-game check.
