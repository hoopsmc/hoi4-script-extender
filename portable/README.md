# HOI4 Script Extender for Linux and macOS

Use Python 3.9 or newer with its standard library. Unzip the download in a
fresh folder and open a terminal there. Nothing goes in the game directory.

This tool takes one unpacked mod and prepares a second, local mod containing
the changed files. It can edit interface windows and a mod's scripted effects
before launch. It cannot run native triggers, add new engine effects, draw
map overlays or combine changes from other mods. A mod that requires those
features still needs the Windows extender. Use the portable tool for solo
play. Multiplayer is untested and changes can affect the checksum. All
players would need the same extender version, mods and changes.

## Try a change without starting the game

Suppose a mod gives a country 10 political power. This example doubles the
reward in a separate copy. Run once in the freshly extracted folder.

```sh
mkdir -p sample/game/interface sample/reward/common/scripted_effects sample/reward/hse/insertions
echo 'name="Harbour Reward"' > sample/reward/descriptor.mod
printf '%s\n' 'harbour_reward = {' '    add_political_power = 10' '}' > sample/reward/common/scripted_effects/reward.txt
cat > sample/reward/hse/insertions/double.portable <<'EOF'
file common/scripted_effects/reward.txt
in harbour_reward = {
find
    add_political_power = 10
replace
    add_political_power = 20
end
EOF
python3 portable.py --game sample/game --mod sample/reward --recipe double.portable --out sample/result
cat sample/result/hse_portable_*/common/scripted_effects/reward.txt
```

Look for `add_political_power = 20`. The original still says `10`.
You can remove the entire `sample` folder now.

## Prepare a mod you play

1. Back up your saves. Close the game and launcher. Check which recipes
   the mod author recommends for portable use in `hse/insertions/`.
2. Replace both example paths and the recipe name below. The game folder
   contains `interface/`. The mod folder contains `descriptor.mod`.
   Use a new output folder outside both.

```sh
python3 portable.py --game "/path/to/Hearts of Iron IV" --mod "/path/to/mod" --recipe window.txt --out prepared
```

Repeat `--recipe` for each additional file. Without it, the tool uses all
`.txt` recipes. These can change `interface/*.gui` from the mod or game.
Select `.portable` files explicitly to edit the mod's own
`common/scripted_effects/*.txt`. The tool matches whole lines, optionally
inside a block as above. Use `before`, `after` or `replace`. If a match is
missing or ambiguous, check the recipe and installed versions before retrying.

If the launcher's external descriptor has a different base name or location
from the mod folder, add `--descriptor "/path/to/active.mod"`.

3. Inspect the reported files. Move both the `hse_portable_…` folder and
   its matching `.mod` file from `prepared` into the `mod/` directory in
   your HOI4 user data beside the other local mod descriptors. Never merge
   or overwrite existing files.
4. In the launcher, enable the original mod followed by the printed
   **HSE Portable** entry. Use a fresh game to check the intended change.
   Avoid other mods that replace the same files.

To undo the change, disable the portable entry. With the game and launcher
closed, move that folder and matching `.mod` out of `mod/`. This leaves the
source files intact. Changes already saved in a campaign may persist.
After a game or mod update, remove the old pair and prepare a fresh one.
