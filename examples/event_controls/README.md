# Temporary event controls

Give an event a fixed number of **game days**. Each request is an ordinary global flag. The game saves the remaining days and removes the flag at expiry. On every early end, clear the flags that your event set. Removing an event definition from an existing save cannot run its cleanup. The timer still runs down.

Use the commands below in a private campaign. A trigger describes what the local installation supports. Never let a shared game depend on that answer. Without the extender the supplied trigger files answer no.

## Speed

Copy the `common` directory into your mod. In an event option use

```text
hse_event_speed = { SPEED = 5 DAYS = 3 }
```

Use whole numbers. The effect accepts 1 to 32,767 days and a speed from 1 to 5. Speed changes on the next game hour or speed command. During those three days the plus, minus and direct speed commands keep the chosen speed. To stop early use `hse_event_speed_stop = yes`. The player can change speed again as soon as the flag expires or is cleared. The selected speed remains until someone changes it.

The script uses `hse_feature_speed_lock` and `set_global_flag = { flag = hse_speed value = 5 days = 3 }`. Do not overlap events that own the same flag. A permanent `hse_speed` retains the older hourly behaviour. It does not enable command filtering.

## Manual pause

To keep time moving for three game days, use

```text
hse_event_no_pause = { DAYS = 3 }
```

This uses `hse_feature_no_pause` and `set_global_flag = { flag = hse_no_pause value = 1 days = 3 }`. The pause key and top-bar button can still resume a paused game. The game can still pause automatically. Escape, menus, saving, leaving and console commands keep their normal behaviour.

Stop early with `hse_event_no_pause_stop = yes`. Manual pause also returns on loading a private save, even if the event had days left. The restriction never applies in a shared game. Use `hse_pause` if an event needs to pause the game once.

For a full-speed emergency, issue both orders in the same event option. Each has its own feature check. If the emergency ends early, run both stop effects.

```text
hse_event_speed = { SPEED = 5 DAYS = 3 }
hse_event_no_pause = { DAYS = 3 }
```

## Pause while a window is open

Copy `common` into your mod. When the window opens, run

```text
hse_event_pause_hold = { REASON = 3 }
```

In the close button and every exit option, run `hse_event_pause_release = yes`. Closing the window works while the clock is stopped. Keep the choice usable if the clock keeps running.

The effects set `set_global_flag = { flag = hse_pause_hold value = 3 }` and clear it with `clr_global_flag = hse_pause_hold`. Use a whole number from 1 to 9 to identify the reason. One window owns the flag. Changing the reason does not extend the 120 real seconds allowed for a hold.

The extender releases only a pause it took. Space and the pause button give control back to the player. After a timeout, a manual override or loading a save, clear the flag before requesting another pause. A saved window cannot pause a new session. A [solo lesson](../guide/README.md) can opt into a longer pause that follows its save. The extender never clears a shared flag itself.

The Windows download provides `hse_feature_pause_hold`. In a shared game, only the host sends the normal game command. Keep the flag changes identical on all computers, independent of the local trigger. Visual mode leaves this control off. A real shared session has not been tested.

## Sound at a place

Use `hse_sound_at = { EFFECT = bells_big_ben_normal X = 2817 Z = 1602 Y = 10 }` in a private game. The trigger is `hse_feature_positioned_sound`. Use a short, non-looping sound effect declared with `is3d = yes` and a falloff curve such as `falloff_100`. The game controls volume, distance and any limit on simultaneous voices.

Set the global flags `hse_sound_x` and `hse_sound_z` in map pixels, optionally `hse_sound_y` for height (0 to 255, default 10), then `hse_sound_at_<effect>` in the same effect. Give the sound effect name, up to 96 letters, digits or underscores. Send a single request at a time. The extender consumes it on the next map poll, including while paused. An unknown effect or two names together produce no sound. Loading a save discards pending requests.
