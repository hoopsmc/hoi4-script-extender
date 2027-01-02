<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->

# Abilities for mod authors

Windows x64, game version 1.20.3.0.bb4c (9926). The extender is a small program that gives mods things the script of the game cannot do.

You and your players need it installed: [install and remove](../README.md#install-and-remove).

Words used on these pages:

- **Trigger file**: a small file you copy into your mod. Its trigger, such as `hse_feature_map`, answers no in the plain game and yes while the extender has switched the ability on. Ask it before you use the ability.
- **Flag**: you ask for most abilities with an ordinary global, country or state flag. The game saves flags, so a flag you leave in place works again after loading.
- **On_action**: script of yours that the extender runs when something happens. ROOT, FROM and FROM.FROM are the countries or states it is about.
- **Game hour**: most flags are read after each hour of game time. Let the clock run to see the result.
- **Map pixels**: a place on the map, counted on the province picture of the map (`map/provinces.bmp`), as x and z.
- **hse.log**: the log of the extender, `%LOCALAPPDATA%\hoi4-script-extender\hse.log`. It says why something stayed off or why a line of yours was refused.
- **Numbers in the examples**: `64` is a state ID, `3007` and `6488` are province IDs. Use the ones of your map.
- **Private game**: single player. In a shared game the extender switches its rules off. See [Multiplayer](MULTIPLAYER.md).

Use your mod as a folder. In a zipped mod every `hse_` trigger file still answers no, even when on_actions run, so a fallback can run next to them. In a shared game a trigger read at startup can still answer yes.

`hse_present` answers yes while the extender runs at all. `hse_feature_terrain_filter` answers like `hse_feature_map`. `hse_feature_native` belongs to [native parts](INTERFACE.md#native-parts), and the release loads none. The pages are made from [abilities.json](abilities.json).

## I want to ...

- [react when a battle is won](abilities/moments.md#battles)
- [react when the player takes a decision](abilities/moments.md#decision-taken)
- [close a state to all troops](abilities/map.md#close-open-state)
- [make a state glow on the map](abilities/light.md#ground-glow)
- [change the weather](abilities/light.md#state-weather)
- [pause the game while my window is open](abilities/time.md#pause-hold)
- [show a short film with the camera](abilities/films.md#scene)
- [change how many battles hurt](abilities/battles.md#battle-strength)
- [change a window without replacing its file](abilities/interface.md#insertions)
- [find the errors of my mod](abilities/errors.md#faults)

<a id="moments"></a>
## Moments

- [A province changes controller](abilities/moments.md#province-captured). Your mod learns when advancing troops take a province.
- [A land battle starts, is won, is lost](abilities/moments.md#battles). Your mod can react to every land battle.
- [A technology is finished](abilities/moments.md#technology). Your mod learns which technology a country finished.
- [A focus is chosen](abilities/moments.md#focus-started). Your mod can react when a country begins a focus.
- [A focus is finished](abilities/moments.md#focus-finished). Your mod can react after the reward of a focus.
- [A building level is finished](abilities/moments.md#building-finished). Your mod learns what was built, and where.
- [A building is destroyed](abilities/moments.md#building-destroyed). Your mod learns when damage leaves no working level of a building.
- [A division is deployed or destroyed](abilities/moments.md#divisions). Your mod learns when a country gains or loses a division.
- [A ship is sunk](abilities/moments.md#ship-sunk). Your mod learns who lost a ship and who sank it.
- [A naval battle is won or lost](abilities/moments.md#naval-battles). Your mod can react to battles at sea.
- [A decision is taken](abilities/moments.md#decision-taken). Your mod learns when the player, the AI or script takes a decision.
- [Trade is ordered](abilities/moments.md#trade). Your mod learns who buys from whom.
- [States of a war goal](abilities/moments.md#war-goals). Your mod can ask which states a war is about.
- [A click on the map](abilities/moments.md#map-clicks). Your mod can react to a click on the map, also while paused.
- [The land in the middle of the view](abilities/moments.md#camera-land). Your mod knows which state the player looks at.

<a id="world"></a>
## Map

- [Close or open a state](abilities/map.md#close-open-state). Your mod can stop all troops from entering a state, or let them into an impassable one.
- [Change the terrain of a state](abilities/map.md#state-terrain). Every province of a state becomes another land terrain.
- [Change the terrain of one province](abilities/map.md#province-terrain). One province becomes another terrain.
- [Close a border](abilities/map.md#close-border). No unit can cross between two neighbouring land provinces.
- [Open an impassable border](abilities/map.md#open-border). An impassable border between two neighbours becomes a normal one.
- [A way between far provinces](abilities/map.md#way). Two provinces that do not touch become neighbours.
- [Raise or sink a prepared island](abilities/map.md#island). An island you prepared comes out of the sea, or goes under.

## Light and weather

- [Colour the ground of a state](abilities/light.md#ground-tint). The ground of a state looks burned, frozen or dark.
- [Glow at the edge of a state](abilities/light.md#ground-glow). A red or blue light pulses at the edge of a state.
- [A gold edge](abilities/light.md#gold-glow). A state gets a gold edge.
- [An edge in one of six colours](abilities/light.md#colour-glow). A state gets an edge in the colour and strength you choose.
- [A pulse that runs on pause](abilities/light.md#pulse). A state pulses, also while the game is paused.
- [Light that passes from state to state](abilities/light.md#light-wave). A light runs along a route of states that you draw.
- [Light that spreads from a neighbour](abilities/light.md#light-spread). A light grows across a state over some game days.
- [Move the snow line](abilities/light.md#snow-line). The height where snow begins moves up or down.
- [Show weather over a state](abilities/light.md#weather-picture). A state looks like it has a storm. The real weather stays.
- [Change the real weather](abilities/light.md#state-weather). Your mod sets temperature, snow, rain and sky of a state.
- [Light around the pointer](abilities/light.md#cursor-light). A circle of light follows the mouse pointer over the map.
- [Colour a river from source to mouth](abilities/light.md#river-colour). A named river takes a colour along its whole length.
- [A wave of colour over water](abilities/light.md#water-wave). Colour runs along a river, lake or sea.
- [Map effects by value](abilities/light.md#map-values). A number from your script reaches the map in the same second: a colour haze over the land, or your own shader.

<a id="rules-and-screen"></a>
## Time and pause

- [Set the game speed](abilities/time.md#speed). Your mod sets the speed of the clock.
- [Hold a speed for an event](abilities/time.md#speed-lock). The speed stays, also when the player presses the speed buttons.
- [Stop the player from pausing](abilities/time.md#no-pause). For some days the pause key and button cannot stop the clock.
- [Pause once](abilities/time.md#pause-once). The game pauses.
- [Hide or replace the date](abilities/time.md#date). The top bar shows no date, or your own text.
- [Pause until your window closes](abilities/time.md#pause-hold). The game pauses when your window opens and goes on when it closes.
- [A longer pause for a solo lesson](abilities/time.md#guide-pause). A lesson can keep the game paused for longer than two minutes.

## Battles and units

- [Take all organisation from your own divisions](abilities/battles.md#battle-retreat). Your fighting divisions lose all organisation.
- [Take all organisation from the enemy](abilities/battles.md#battle-win). The divisions that fight against you lose all organisation.
- [Add or take strength and organisation](abilities/battles.md#battle-strength). Your fighting divisions get stronger or weaker.
- [Plan a parachute landing](abilities/battles.md#drop). Your paratroopers get a target province.
- [Mark one division and hold it](abilities/battles.md#division-mark). Your mod marks one division, finds it again and can stop it from moving.
- [Figures beside a marked division](abilities/battles.md#companions). A horse, a banner or a beast stands, walks and fights beside one chosen division.

<a id="insertions"></a>
## Interface

- [Hide messages](abilities/interface.md#messages). Your mod hides the message popups of the game.
- [Let a production line stop](abilities/interface.md#lines). The player can take the last factory away from a production line.
- [Add lines to a file of the game](abilities/interface.md#insertions). Your mod changes a window or another file without replacing it, so several mods can change the same one.
- [Point at a button in a lesson](abilities/interface.md#guide-pointer). The mouse pointer travels to a button of your lesson and shows the player where to click.
- [Remember a choice in a later campaign](abilities/interface.md#campaign-memory). A new campaign can ask what the player chose in an old one.

## Films and camera

- [A short scene with the camera](abilities/films.md#scene). The camera visits places and the player can press Skip.
- [Cues and moving objects in a scene](abilities/films.md#scene-cues). A scene can run your script at a chosen moment and follow a model across the map.
- [Move the camera along a path](abilities/films.md#camera). The camera flies and cuts between places.
- [Shake the view](abilities/films.md#camera-shake). The view shakes, around a place or everywhere.

## Sound

- [Play a sound at a place](abilities/sound.md#positioned-sound). A sound comes from a place on the map.

## Lua

- [Write effects and triggers in Lua](abilities/lua.md#lua). Script calls a Lua function of your mod by its name.
- [Ask the map: neighbours, distance, a road, regions](abilities/lua.md#lua_map). Lua finds a road across states or cuts a country's land into its connected parts.
- [Control windows: clicks, hover, wheel, keys, labels, pictures](abilities/lua.md#lua_windows). Lua reacts to a named control of a game or mod window and changes how it looks.

## Errors and debugging

- [See the faults of your mod in the game](abilities/errors.md#faults). The game shows a list of your script errors and reads changed files again.
