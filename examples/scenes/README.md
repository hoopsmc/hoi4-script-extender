# The Night Train

This example needs a Windows build with `cargo build --release --features scene`.
The scene player is experimental. Keep both report paths in your mod.

Copy `hse_outbreak.mod` and `hse_outbreak/` into the local mod directory.
Multiplayer is planned, untested and switched off.
Enable the mod, start a solo campaign on the standard map and take
**Trace the night train**. The example includes the compiled route.

With scene support, the camera has four seconds to reach Berlin, five to
reach Paris and three to return to the starting view. A film hides the
interface and slides black bars into place over half a second. Choose
**Skip** in the lower right or press **Escape** to return early.
If you are still holding Escape or a mouse button when the mod requests
a scene, release it first. The scene waits for half a second of quiet
within its two-second startup window. A fresh press skips the film.
With the extender absent or scenes disabled, the report opens immediately.
The example leaves music to the game.

## Write a route

Edit [scenes.txt](scenes.txt). Keep this source outside the mod's `hse/`
folder. Each place takes an ID, a zoom multiplier relative to the starting
view (larger means closer) and a travel time in real seconds.

```text
scenes 1
scene outbreak
state 64 1.2 4
province 11506 1.6 5
return 3
end
```

From the repository root, substitute the game installation and the mod
folder containing `descriptor.mod` in this command.

```powershell
py -3 scripts/scenes.py examples/scenes/scenes.txt --game GAME_FOLDER --mod MOD_FOLDER
```

The compiler replaces `MOD_FOLDER/hse/scenes.txt` after a successful build.
It reads the mod's state history, province definitions and 24-bit province
bitmap, using the base game for missing files. It reads one mod at a time.
Rebuild after changing maps. A state or province resolves to the nearest
pixel inside it to its geographic centre. Use a province for a specific
city or a point at sea.

Use UTF-8 and `#` for comments. Give each scene a unique name of up to
32 lowercase letters, digits or underscores starting with a letter.
One file holds up to 32 scenes. Each scene takes 1 to 64 places at zoom
0.5 to 3.0, followed by a required return. Allow at least 0.1 seconds per
leg and up to 20 seconds including the return. Times must be whole
milliseconds, so `0.125` works.

## Follow a state chosen in the campaign

For an outbreak that can begin anywhere, have the event mark its origin
with `set_state_flag = outbreak_origin` in state scope. Replace the first
stop with `flag outbreak_origin 1.2 4`. Rebuild the recipe. The compiler
adds an index of state positions. The player reads the flags once as it
accepts the request and leaves them intact.

Flag names start with a lowercase letter and may include lowercase
letters, digits and underscores, up to 63 characters. Each flag must
identify exactly one state. If it is absent or ambiguous, the trip
skips that leg and its duration. With no destinations left the mod
receives the skipped action. Clear the flags in both end handlers if
you intend to reuse them.

## Track a moving point or model

This second route follows a point 160 map units above the aim plane and
24 units south of it. The game keeps the player's tilt and zoom limits.
Choose a distance that keeps the subject on screen. Travel takes twelve
seconds including the approach, followed by a three-second return.

```text
scenes 1
scene crossing
follow 160 24
carry 123
path 12
return 3
end
```

Omit `carry 123` to follow an invisible point. To carry a model, have
your mod create a scripted entity with a unique positive ID before
requesting the trip. The extender positions the entity at the first
stop, moves it along the same curve as the camera and turns it in the
direction of travel. Your mod controls its height, scale and animation.
Set `min_zoom = 0` on creation to remove the engine's distance limit.
Mesh bounds and graphics settings can still affect what is visible.
If the model belongs only to the film, remove it in both end handlers.

Set numbered state flags before requesting a route with `path`. In a
human player's country scope, a three-stop example is

```text
64 = { set_state_flag = { flag = hse_path_crossing value = 1 } }
55 = { set_state_flag = { flag = hse_path_crossing value = 2 } }
16 = { set_state_flag = { flag = hse_path_crossing value = 3 } }
set_country_flag = hse_scene_play_crossing
```

Use consecutive numbers from 1 through 64 without duplicates or gaps.
The player reads them once, divides travel time equally between legs
and requires at least 0.1 seconds per leg. Follow needs at least two
different stops. Clear the flags after the trip if they are temporary.
For a fixed route replace `path 12` with `state 64 4` and
`province 11506 8` on separate lines. For a numbered route with
ordinary zoom, omit `carry` and `follow` and use `path 12 1.5`.

Two signals are available with the player country as `ROOT` and
the state as `FROM`.

| Action for this example | When it runs |
|---|---|
| `hse_on_scene_step_crossing` | On arrival at each land stop, including fixed, flagged and numbered states |
| `hse_on_scene_enter_crossing` | At the first state and each state entered while tracking, including crossings between frames |

Use one of these actions per effect. A winding border can cause a second
entry into the same state. Use a flag in the mod for a once-only effect.
The initial approach and the return cross no borders for script purposes.
Skipped stops do not fire. Set ground flags in the arrival effect. The
player requests a fresh ground pass while paused. The mod owns cleanup.
The compiler warns about old `look` instructions.

## Add a caption

If a mod builder already has the text in memory, call
`scenes.compile_recipe(recipe, game, mod, translations={"train_caption": "The train crosses the border."})`.
Use paths for `game` and `mod` and a string for `recipe`. Pass plain strings for every caption key.
The compiler checks and encodes each line. For files on disk, omit `translations`.

Put `line 1 train_caption` in the recipe and define
`train_caption:0 "The train crosses the border."` in the mod's English
localisation. The caption appears one real second into the film and
stays until the next line or the end. Use plain text, up to 144 characters
per line and 32 lines at distinct times. The compiler embeds the selected
language. Pass `--language french` to use the mod's French strings.
Rebuild after editing the translation.

## Connect a country event

Copy the [feature trigger](hse_outbreak/common/scripted_triggers/hse_feature_scene.txt).
In a human player's country scope, follow the
[decision](hse_outbreak/common/decisions/hse_outbreak.txt) to set
`hse_scene_play_outbreak` or open the event immediately. The two
[on_actions](hse_outbreak/common/on_actions/hse_outbreak.txt) open the
event for the calling country after completion or a skip. Replace
`outbreak` in the flag and both action names when renaming the scene.
