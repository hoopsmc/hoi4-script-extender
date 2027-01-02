# Guide a player through a lesson

The guide moves the real mouse pointer to a button. The player decides whether to click. Moving the mouse, pressing Escape, clicking or switching away ends the cue. A held destination cannot start it again. Keep the lesson playable without the pointer.

The named guide is experimental, pending a game check. Use the Windows 9926 `scene` build and a local single-player campaign.

## Show the menu button

Enable `hse_guide` and start a solo campaign. On the map, run `effect hse_guide_test = yes` while paused. Close the console, unpause at low speed and keep the mouse still. The sample arms the guide after one game hour and requests the menu button an hour later. The pointer should glide to the top right in 0.9 seconds. The menu should stay closed. Run `effect hse_guide_leave = yes` to clear the lesson.

Repeat at another window size. Try moving the mouse and pressing Escape on separate attempts. Each should stop the pointer immediately. Leave before starting another test and let any previous two-hour timer expire.

## Bind a button by name

Put one row per destination in [hse/guide_elements.txt](hse_guide/hse/guide_elements.txt).

```text
# alias window button
menu topbar menu_button
```

Use a lowercase alias with digits or underscores and the exact window and standard button names from the GUI file. Use a unique button in a scrolled list. The guide reads the drawn position and interface scale on each frame. It follows a moving panel and never scrolls the list for you.

In the local human country, check `hse_feature_guide_pointer = yes`. Clear all destination flags and set `hse_guide_open` after any film ends. Allow at least 100 ms and a still frame with all mouse buttons released. Then set just one destination.

```text
set_country_flag = hse_guide_to_menu
```

On close or Leave, clear both flags. Between cues clear the destination and allow another still frame. A window has up to three real seconds to open. If the button stays hidden, lies outside the client or another control covers its centre, the guide skips the cue and logs the reason. Never wait for arrival in your script.

## Call from Lua

With both `scene` and `lua`, call this once from a handler with the mouse released. No flags or target files are needed.

```lua
local queued = hoi4.element("topbar", "menu_button"):point(0.9)
```

Use positive seconds. A true result means the guide accepted the request. It cannot confirm arrival or a click.

## Keep a measured layout

The original [guide_targets.txt](hse_guide/hse/guide_targets.txt) still accepts one measured row per exact client size. The fields are alias, client width, client height, left, top, width and height in client pixels. Generate a row from a layout export with `py -3 -B scripts/guide_target.py countrydiplomacyview relations_tab_button countrydiplomacyview-layout.json` and verify it in the game. Use fixed rows only for a stationary, visible, uncovered button at the measured scale. They cannot detect changes inside the interface.

A live row takes precedence over a measured row with the same alias, even when the button is missing. Remove the live row to use the measurement. Older builds ignore the live file. Malformed files or duplicate rows disable flag lookup at startup.

## Pause a solo lesson

In a standalone single-player lesson on Windows 9926, use the `camera` or `scene` build. This works independently of the pointer and needs no button layout. Keep the menu, save and exit controls available while paused. Do not rely on an event scheduled for a later game hour to release the clock.

If your lesson already owns [a window hold](../event_controls/README.md#pause-while-a-window-is-open), add one line in the human player's country scope when the lesson takes over.

```text
if = { limit = { hse_feature_guide_pause = yes } set_country_flag = hse_guide_pause }
```

Keep both flags in the save. Clear `hse_guide_pause` before the lesson releases `hse_pause_hold` or passes control to another window. Leave the marker off while waiting for a film. Never clear another window's hold or reissue Begin after loading. The marker alone does nothing. Without the trigger, keep the ordinary window timeout and offer manual pause.

Only a marked lesson for the current player can exceed two minutes or request a fresh pause after loading. A change of player ends the lesson's claim. If a reader takes over for the same player without a frame between them, the reader gets its own two minutes. Space or the pause button overrides the request until the hold clears. A pause the player already had stays theirs. Escape, saving and other controls are untouched. Never run these sample effects in a shared game.

### Check the clock

Enable `hse_guide` by itself in a disposable, unpaused solo campaign. Run `effect hse_guide_pause_begin = yes` and close the console. After two real minutes the date should still be the same. Save and reload, then run `effect hse_guide_pause_end = yes`. Only a pause taken by the lesson should be released. Repeat with Space immediately after loading. The clock must follow the player. The sample leaves existing window holds alone.

Run `cargo test --locked --features camera --lib time::pause_hold` to exercise the fifteen-minute read, reload, player change, manual overrides and handoffs without opening the game.
