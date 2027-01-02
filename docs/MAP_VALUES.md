# Numbers from script on the map

**Experimental, pending a game check. Windows x64, game 1.20.3.0.bb4c (9926), Direct3D 11.**

Your script has a number, such as corruption or mana. The map shows it in the same second, also while the game is paused, and glides to a new number in half a second.

Add `hse/map_values.txt` to your mod. One line names a value:

```text
# name       source                  per  start
corruption   global.my_corruption    1
mana         mana                    100
tension      flag:hse_tension        100  0.2
```

* `name`: up to 32 of a-z, 0-9 and `_`. All mods together have 32. Mods that use the same name share the value, and the first line counts.
* `source`: `global.x` is a global variable, `x` is a variable of the player's country, `flag:hse_x` is the number of a global flag (`set_global_flag = { flag = hse_x value = 70 }`, whole numbers only).
* `per`: the number that means 1.0. The default is 1 for a variable, which keeps its fractions, and 100 for a flag, which only holds whole numbers. Write 100 for a variable that goes from 0 to 100.
* `start`: the value in the main menu and while a flag is not set. A variable that was never set is 0.

## A haze, without a shader

```text
haze corruption colour=90,13,115 strength=0.6
```

The colour lies over all land and grows with the value. At 1 or more it covers `strength` of the ground (0 to 1, default 0.6). `states=` is not possible yet. See [the example](../examples/map_values).

## In your own shader

The extender declares every name in `standardfuncsgfx.fxh`. Ask with `#ifdef`, so that your shader also compiles without the extender:

```hlsl
#ifdef HSE_VALUE_corruption
vOut = lerp( vOut, float3( 0.35f, 0.05f, 0.45f ), saturate( hse_value_corruption ) );
#endif
```

Use it in a shader that includes `standardfuncsgfx.fxh`. Put the lines into a stock shader with [insertions](abilities/interface.md#insertions), so that several mods can share the file.

## Check and change

Put this in `common/scripted_triggers/hse_feature_map_values.txt` of your mod:

```text
hse_feature_map_values = {
    hidden_trigger = { always = no }
}
```

The trigger answers yes when the game took the shader with your names. Under Vulkan and on another game build the values stay off and the map looks as always.

A wrong file is ignored and stands in the list of errors. With `-debug` a saved file is read again: sources, `per` and `start` count at once. A new name and a new or changed haze need a restart.
