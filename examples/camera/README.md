# A camera tour from Sicily to Venice

Multiplayer is planned, untested and switched off. Build the Windows example with
`cargo build --release --locked --features camera`. The standard build leaves the
camera controls out. The tour still needs an in-game check.

Copy `hse_coast.mod` and `hse_coast/` into the game's local mod directory and enable
the example. Choose a zoom where towns are easy to see. Take **Follow the Italian
coast**, close the decisions panel and let one game hour pass. Palermo is the first
shot. A hidden event in Rome starts the second shot. The clock stops again in
Venice if the time module is available.

## Move the camera from your own mod

Reserve tours for a few major events. Leave routine decisions and alerts
under player control.

Copy the camera trigger from `hse_coast/common/scripted_triggers/`. Put a file named
`hse/camera.txt` at the root of your mod. Pick a point in `map/provinces.bmp`.
The camera counts pixels from the bottom left. If your editor counts from the
top left, keep X and use `image height - 1 - row` for Z. On the 5632 × 2048 map,
column 3013 and row 763 give `at 3013 1284` in Palermo. The player controls zoom.

```text
camera 1
path my_arrival pause
at 3013 1284
hold 1500
pan 3500 3042 1285
pan 4500 3030 1341
hold 2000
cut 3006 1360
hold 2500
end
```

From a country effect, including a decision, event or focus reward, write

```text
if = {
    limit = { hse_feature_camera = yes }
    set_country_flag = hse_camera_play_my_arrival
}
else = { goto_state = 2 }
```

The request waits for the next game hour. If the player has paused the game, they
must let it run first. The optional word `pause` asks the extender to pause the
clock for this path and release only the pause it took. Omit it to keep time moving.

A pan takes real milliseconds and joins the next pan smoothly. A hold stays at
the last point. A cut moves to the new point on the first frame at the cut time.
Always give the new point a hold or pan. To go across the map seam, use a cut.
Each pan or hold takes at least 50 ms. Together they can take up to 20,000 ms
per path, including any time spent looking at the last point.
Each file can use up to 64 KiB. Count the starting point and each pan, hold
and cut toward the limit of 128 points per path.

## Follow one shot with another

The next game hour after a path finishes sends two on_actions with the requesting
country as ROOT. Use `hse_on_camera_finished` for every path, or use the named
action for one. The example uses a hidden country event between the paths. This
shorter version starts the next path directly.

```text
on_actions = {
    hse_on_camera_finished_my_arrival = {
        effect = { set_country_flag = hse_camera_play_my_return }
    }
}
```

Declare `my_return` in the same file. Leave room for the game hours that deliver
the action and start the next path. For a cut with no game time in between, use
one path.

## Give the player control

Press **Escape** to stop a shot. The game still sees the key. A shot needs the
game in front, all mouse buttons up and half a second without input. A recent
click or unpause can settle first without stopping the clock. Further typing,
even a pointer move, or switching windows cancels playback. The extender checks
when input last happened without reading what the player typed.

A mod can set the global flag `hse_camera_stop` even while the clock is
paused. Moving the camera, changing the view or loading a campaign also ends it.
Interrupted shots do not send finish actions. The playback position is transient.

An order during playback can replace the current shot only if it fits within
20 seconds of the original start. Longer orders are discarded. After completion
one ordinary game frame must pass before another order can start. Nothing queues.

Give each path a unique name across the playset. Use up to 48 lowercase letters,
digits or underscores, starting with a letter. The combined limit is 64 paths.
Two requests in one hour cancel each other. A bad file or duplicate name disables
the camera trigger. Keep the fallback useful and check `hse.log` if a tour stops.
