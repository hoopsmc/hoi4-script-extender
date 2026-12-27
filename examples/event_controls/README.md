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

Stop early with `hse_event_no_pause_stop = yes`. A speed request alone always leaves manual pause available. Use `hse_pause` if an event needs to pause the game once.
