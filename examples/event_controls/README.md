# Temporary event controls

Give an event a fixed number of **game days**. Each request is an ordinary global flag. The game saves the remaining days and removes the flag at expiry. On every early end, clear the flags that your event set. Removing an event definition from an existing save cannot run its cleanup. The timer still runs down.

Use the commands below in a private campaign. A trigger describes what the local installation supports. Never let a shared game depend on that answer. Without the extender the supplied trigger files answer no.

## Speed

Copy the `common` directory into your mod. In an event option use

```text
if = {
    limit = { hse_feature_speed_lock = yes }
    set_global_flag = { flag = hse_speed value = 5 days = 3 }
}
```

`value` is the speed and `days` the duration. Use whole numbers. The request accepts 1 to 32,767 days and a speed from 1 to 5. Speed changes on the next game hour or speed command. During those three days the plus, minus and direct speed commands keep the chosen speed. To stop early use `hse_event_speed_stop = yes`. The player can change speed again as soon as the flag expires or is cleared. The selected speed remains until someone changes it.

Do not overlap events that own the same flag. A permanent `hse_speed` retains the older hourly behaviour. It does not enable command filtering.

## Manual pause

To keep time moving for three game days, use

```text
if = {
    limit = { hse_feature_no_pause = yes }
    set_global_flag = { flag = hse_no_pause value = 1 days = 3 }
}
```

The pause key and top-bar button can still resume a paused game. The game can still pause automatically. Escape, menus, saving, leaving and console commands keep their normal behaviour.

Stop early with `hse_event_no_pause_stop = yes`. Manual pause also returns on loading a private save, even if the event had days left. The restriction never applies in a shared game. Use `hse_pause` if an event needs to pause the game once.

For a full-speed emergency, put both blocks in the same event option. Each has its own feature check. If the emergency ends early, run both stop effects.

## Pause while a window is open

Copy `common` into your mod. When the window opens, run

```text
set_global_flag = { flag = hse_pause_hold value = 3 }
```

In the close button and every exit option, run `hse_event_pause_release = yes`. Closing the window works while the clock is stopped. Keep the choice usable if the clock keeps running.

Use a whole number from 1 to 9 as `value` to identify the reason. `hse_event_pause_release` clears the flag. One window owns the flag. Changing the reason does not extend the 120 real seconds allowed for a hold.

The extender releases only a pause it took. Space and the pause button give control back to the player. After a timeout, a manual override or loading a save, clear the flag before requesting another pause. A saved window cannot pause a new session. A [solo lesson](../guide/README.md#pause-a-solo-lesson) can opt into a longer pause that follows its save. The extender never clears a shared flag itself.

The camera and scene builds provide `hse_feature_pause_hold`. In a shared game, only the host sends the normal game command. Keep the flag changes identical on all computers, independent of the local trigger. Visual mode leaves this control off. A real shared session has not been tested.

## Camera shake

For a tremor around Berlin set these flags in one effect. For a worldwide shock leave out x, z and radius, and clear them if an earlier shake set them. `hse_shake_stop = yes` ends it early.

```text
set_global_flag = { flag = hse_shake_x value = 3007 }
set_global_flag = { flag = hse_shake_z value = 1568 }
set_global_flag = { flag = hse_shake_radius value = 320 }
set_global_flag = { flag = hse_shake_ms value = 1400 }
set_global_flag = { flag = hse_camera_shake value = 35 }
```

The trigger is `hse_feature_camera_shake`. Set the global flags `hse_shake_ms` (100 to 30,000 real milliseconds) and `hse_camera_shake` (1 to 100). For a local effect also set `hse_shake_x`, `hse_shake_z` and `hse_shake_radius` in map pixels. The pulse fades to zero at the radius and travels across the map seam. `hse_camera_shake_stop` cancels a pulse. The extender consumes these flags together.

The movement affects the current image while the clock runs or is paused. It leaves the map position, destination, zoom and pointer alone. Loading a save or leaving the campaign ends the motion. Shared games leave this effect off.

## State weather

For two days of frost, snow cover and a blizzard run the block below. `64 = { hse_restore_weather = yes }` releases it early. The trigger is `hse_feature_state_weather`. This changes the weather used by the game. Use it only in a private campaign.

```text
64 = {
	set_state_flag = { flag = hse_weather_temperature value = -25 days = 2 }
	set_state_flag = { flag = hse_weather_snow value = 80 days = 2 }
	set_state_flag = { flag = hse_weather_sky value = 4 days = 2 }
}
```

Set any of these flags in state scope. Omit `days` to hold an order until you clear it, for example `set_state_flag = { flag = hse_weather_rain value = 80 }` followed later by `clr_state_flag = hse_weather_rain`.

| Flag | Value | Area |
|---|---|---|
| `hse_weather_temperature` | −90 to 60 degrees Celsius | Enabled provinces of the state |
| `hse_weather_snow` | 0 to 100 percent of the game's maximum added snow depth | Same provinces |
| `hse_weather_rain` | 0 to 100 percent of maximum rain accumulation | Same provinces |
| `hse_weather_sky` | 1 rain, 2 storm, 3 snowfall, 4 blizzard, 5 sandstorm, 6 clear | Every strategic region touched by the state |

Precipitation can cross a state border. Two different requests for the same region leave its sky to the game. Temperature and amounts still work separately. The extender applies orders after each game hour, refreshes the game's modifiers and releases each field independently. A later native update takes precedence when an order ends. Loading a private save clears the orders. Weather already recorded in the save can take time to change naturally.

## Sound at a place

In a private game, set the place first and then name the sound effect in a flag.

```text
if = {
    limit = { hse_feature_positioned_sound = yes }
    set_global_flag = { flag = hse_sound_x value = 2817 }
    set_global_flag = { flag = hse_sound_z value = 1602 }
    set_global_flag = { flag = hse_sound_y value = 10 }
    set_global_flag = hse_sound_at_bells_big_ben_normal
}
```

Use a short, non-looping sound effect declared with `is3d = yes` and a falloff curve such as `falloff_100`. The game controls volume, distance and any limit on simultaneous voices.

`hse_sound_x` and `hse_sound_z` are map pixels. `hse_sound_y` is the height, 0 to 255, and can be left out (default 10). The name after `hse_sound_at_` is the sound effect, up to 96 letters, digits or underscores. Set all flags in the same effect. Send a single request at a time. The extender consumes it on the next map poll, including while paused. An unknown effect or two names together produce no sound. Loading a save discards pending requests.
