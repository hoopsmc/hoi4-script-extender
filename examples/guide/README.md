# Pause a solo lesson

Keep a guided lesson paused while the player reads, also after loading a save.

## Set it up

In a standalone single-player lesson on Windows 9926, the downloaded extender is enough. Keep the menu, save and exit controls available while paused. Do not rely on an event scheduled for a later game hour to release the clock.

If your lesson already owns [a window hold](../event_controls/README.md#pause-while-a-window-is-open), add one line in the human player's country scope when the lesson takes over.

```text
if = { limit = { hse_feature_guide_pause = yes } set_country_flag = hse_guide_pause }
```

Keep both flags in the save. Clear `hse_guide_pause` before the lesson releases `hse_pause_hold` or passes control to another window. Leave the marker off while waiting for a film. Never clear another window's hold or reissue Begin after loading. The marker alone does nothing. Without the trigger, keep the ordinary window timeout and offer manual pause.

Only a marked lesson for the current player can exceed two minutes or request a fresh pause after loading. A change of player ends the lesson's claim. If a reader takes over for the same player without a frame between them, the reader gets its own two minutes. Space or the pause button overrides the request until the hold clears. A pause the player already had stays theirs. Escape, saving and other controls are untouched. Never run these sample effects in a shared game.

## Check the clock

Enable `hse_guide` by itself in a disposable, unpaused solo campaign. Run `effect hse_guide_pause_begin = yes` and close the console. After two real minutes the date should still be the same. Save and reload, then run `effect hse_guide_pause_end = yes`. Only a pause taken by the lesson should be released. Repeat with Space immediately after loading. The clock must follow the player. The sample leaves existing window holds alone.

Run `cargo test --locked --features camera --lib time::pause_hold` to exercise the fifteen-minute read, reload, player change, manual overrides and handoffs without opening the game.
