# A light around the pointer

A darkness event can leave a moving circle of light under each player's
pointer. The circle follows the mouse while paused and stays the same size
on screen as the map zooms. Menus, event windows and tooltips keep their
normal brightness. This is a visual effect. It does not change fog of war,
unit visibility, combat or what the player can click.

## A seven-day eclipse

Put this in an event option to dim the map for everyone. Each computer
uses its own pointer.

```txt
set_global_flag = { flag = hse_cursor_light value = 210 days = 7 }
```

For just the country receiving the event, use country scope.

```txt
set_country_flag = { flag = hse_cursor_light value = 210 days = 7 }
```

To light only land painted with `hse_ground_dark`, use the other request.
The circle reveals the terrain beneath the dark tint. Outside that land
the map stays unchanged. Replace 64 with a state on your map.

```txt
64 = { set_state_flag = { flag = hse_ground_dark value = 90 days = 7 } }
set_country_flag = { flag = hse_cursor_light_dark value = 130 days = 7 }
```

## Control the beam

Set the optional flags alongside the request in the same scope. Give them
the same expiry. This example makes a soft amber light.

```txt
set_country_flag = { flag = hse_cursor_red value = 255 days = 7 }
set_country_flag = { flag = hse_cursor_green value = 185 days = 7 }
set_country_flag = { flag = hse_cursor_blue value = 80 days = 7 }
set_country_flag = { flag = hse_cursor_softness value = 65 days = 7 }
set_country_flag = { flag = hse_cursor_fade_ms value = 600 days = 7 }
set_country_flag = { flag = hse_cursor_light value = 220 days = 7 }
```

| Flag | Range | Default |
| --- | --- | --- |
| `hse_cursor_light` or `hse_cursor_light_dark` | Radius 24 to 1600 pixels at 1080 pixels high | 210 |
| `hse_cursor_softness` | 0 for a sharp edge through 100 for a gradual falloff across the radius | 60 |
| `hse_cursor_red`, `hse_cursor_green`, `hse_cursor_blue` | 0 to 255 each | 255, 218, 154 |
| `hse_cursor_fade_ms` | 0 to 5000 real milliseconds to fade in or out | 350 |

A country request overrides the global request for that country. When
both modes are set in one scope, the whole map wins. A spectator with
no country sees only a global request. Leaving the client area moves
the light off the map. Returning the pointer brings it back.

## End the event

Use `clr_global_flag = hse_cursor_light` to end the eclipse early.
For a local request clear the corresponding country flag and any settings
you set. For example, `clr_country_flag = hse_cursor_light_dark` ends
the beam and leaves the dark terrain in place. Clear `hse_ground_dark`
in state scope if the event also owns that tint.

The game saves only the ordinary flags and their expiry dates. Loading
reads them again, starts a fresh fade and uses the current pointer.
No cursor position goes into the save. Closing the campaign discards
the local picture.

## Try it in the World Demo

Use a disposable campaign with the [example effects](../demo-mod/hse_world_demo/common/scripted_effects/hse_cursor_demo.txt).
In the console, try `effect hse_cursor_demo_world = yes`, then
`effect hse_cursor_demo_country = yes`. Centre state 64 and try
`effect hse_cursor_demo_dark = yes`. Move the pointer across its edge.
Finish with `effect hse_cursor_demo_clear = yes`.

The feature uses the scene build, ground module and supported DirectX 11
shaders. Copy the [false fallback](../demo-mod/hse_world_demo/common/scripted_triggers/hse_feature_cursor_light.txt)
if you use `hse_feature_cursor_light = yes` for local explanatory text.
Without the extender the flags expire normally and no light appears.
In a shared game, run the same scripted effects on every computer.
Never use a local feature check to decide a synchronized outcome.
