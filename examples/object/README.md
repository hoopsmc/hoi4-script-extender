# Air mail

A scripted plane leaves Berlin, crosses the North Sea, turns south over England and crosses the Channel to Paris. The route has ten land stops and two sea provinces. The plane belongs to no division, air wing or country. Its numeric id is global to the campaign.

## Try it locally

Use the Windows download, which includes scenes, and the standard 1.20 map. Compile the route from the repository root with your local game path. The compiler builds the state grid from that map.

```powershell
py -3 scripts/scenes.py examples/object/scenes.txt --game GAME_FOLDER --mod examples/object/hse_mail
```

Copy `hse_mail.mod` and the compiled `hse_mail` folder into your local mod directory. Enable the example. In the human country's scope run `hse_mail_send = yes`. With scenes unavailable the effect does nothing. Escape or Skip removes the plane. On arrival the camera returns and the plane stays over Paris. Save and reload, look at province 11506, then run `hse_mail_remove = yes` before sending it again.

In a shared game every player needs the same version of the extender and the same mods. Multiplayer is unverified. Changes to files as the game reads them may affect the checksum. The scene player leaves shared sessions alone. Keep this example disabled there because its script creates a saved entity.

## Watch a thirty-second formation

With this recipe compiled and the example installed, run
`effect hse_mail_escort = yes` in a fresh solo campaign. Three planes
travel together. A line appears with the bells at 21.5 seconds. At 24
seconds one escort grows larger. The camera returns at 30 seconds. Both
Skip and Escape remove all three planes, including during the opening
and closing fades. Try skipping before the bells and again after them.

This example reserves ids 7123 through 7125. It uses the game's own bell
effect. A mod with a recorded voice can play its sound effect in the same
callback. The extended recipe requires `hse_feature_scene_cues`. Older
players reject an unknown row for the whole file. For the original solo
flight on an older player, compile only the first scene.

## Use your own model

Reserve one positive id per object. Creating a second entity with the same id replaces the first. Substitute the id in the script, flag names and `carry` line together. The game supplies the model, its named animation states and the save record.

Use the number as written in the script. The game stores the low 32 bits of that number multiplied by 100,000. For unique whole-number keys, choose IDs from 1 through 134,217,727. IDs that differ by 134,217,728 address the same figure.

| Task | One example |
| --- | --- |
| Place in a state | `create_entity = { entity = "medium_plane_entity" id = 7123 state = 64 z = 12 scale = 4 min_zoom = 0 }` |
| Place in a province | `set_entity_position = { id = 7123 province = 11506 z = 12 }` |
| Place at a sea point | `set_entity_position = { id = 7123 x = 2843 y = 1570 z = 12 }` |
| Resize | `set_entity_scale = { id = 7123 scale = 3.5 }` |
| Turn in radians | `set_entity_rotation = { id = 7123 rotation = 1.57 }` |
| Play an asset state | `set_entity_animation = { id = 7123 animation = "idle" }` |
| Carry along the camera path | Put `carry 7123` below `follow 160 24` in the recipe. |
| Correct a model whose nose points along negative Z | `set_global_flag = { flag = hse_object_yaw_7123 value = 90 }` |
| Start the scene | `set_country_flag = hse_scene_play_mail` |
| Run a script at a border | `hse_on_scene_enter_mail = { effect = { log = "Entered [FROM.GetName]" } }` |
| Remove | `destroy_entity = 7123` |

The map axes in script are `x` and `y`. Height `z` is relative to terrain. The sea point above is on the standard map. Use a sea province in a route. A heading correction is in whole degrees and is read once per trip. Omit it for models facing positive X. Clear it on removal. `min_zoom = 0` disables the script's distance cutoff. A model's own bounds still matter at the edge of the screen.

The camera and the object share one curve. The approach holds the plane at the first stop. The return leaves it at the last. A step reports a chosen land stop. Entry reports each actual state crossed, including a return to the same state after water. Both give the requesting country in ROOT and the state in FROM. The route has no state callback in open water. A missing model cancels playback through the skipped action.

To choose the route during play, replace all the stop lines with `path 12`. Before playing, set `set_state_flag = { flag = hse_path_mail value = 1 }` in the first state and number the remaining states consecutively. Clear those flags in both end handlers. Recompile after editing the recipe. The campaign stores the object's current pose and animation name. A save does not restart the film or store its elapsed real time.

## Smooth ordinary hourly movement

For a long journey outside a film, set `set_global_flag = { flag = hse_object_glide_7123 value = 500 }` when creating the plane. Allow one game hour to sample the starting point. Each subsequent change of the scripted position or heading takes 500 real milliseconds to appear. The value is a positive number of milliseconds up to 32767. Pick a shorter duration if the clock runs fast.

For example, advance the ratio in this native effect once per hour.

```text
set_entity_movement = {
    id = 7123
    start = { province = 2799 z = 12 }
    target = { province = 11506 z = 12 }
    ratio = 0.5
    rotation = 1.5708
}
```

The effect adds the rotation in radians to the direction of travel. The renderer follows that heading without adding the film correction again. If another hour starts during a glide, the next leg continues from the interpolated position. Pausing settles the model on the latest script position. The game saves the script position even during a glide. Script owns the route and any gameplay effects. A glide emits no film actions. Clear `clr_global_flag = hse_object_glide_7123` when done.

For an offline check use `cargo test --locked --offline --features scene --lib scene_object -- --test-threads=1`. The test uses an in-memory object and a stand-in renderer.
