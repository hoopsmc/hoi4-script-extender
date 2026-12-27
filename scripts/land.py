"""Turn an ordered list of prepared states into HOI4 scripted effects.

Standard library only. Write to a new folder, then copy the generated folders
into the mod. Existing map files, saves and mod files are never opened for writing.
"""
import argparse
import json
from pathlib import Path
import re
import tempfile

BUILDINGS = """infrastructure arms_factory industrial_complex air_base stronghold_network
dockyard anti_air_building synthetic_refinery fuel_silo radar_station mega_gun_emplacement
rocket_site nuclear_reactor nuclear_reactor_heavy_water commercial_nuclear_reactor
energy_infrastructure industrial_infrastructure""".split()
PROVINCIAL = """supply_node rail_way naval_facility naval_base bunker coastal_bunker
naval_supply_hub naval_headquarters nuclear_facility air_facility land_facility
dam dam_mountain cataract_dam_mountain canal_kiel canal_panama""".split()
RESOURCES = "oil aluminium rubber tungsten steel chromium coal".split()


def check(ok, message):
    if not ok:
        raise ValueError(message)


def validate(spec):
    check(isinstance(spec, dict) and set(spec) == {"islands"}, "expected islands")
    islands = spec["islands"]
    check(isinstance(islands, list) and 1 <= len(islands) <= 12, "one to twelve islands")
    names, used, rectangles = set(), set(), []
    for row in islands:
        check(isinstance(row, dict) and set(row) - {"quiet", "permanent"} == {"name", "owner", "states", "bounds", "anchor"},
              "an island needs name, owner, states, bounds and anchor")
        check(type(row.get("permanent", False)) is bool, "permanent must be true or false")
        name, tag, states = row["name"], row["owner"], row["states"]
        check(isinstance(name, str) and re.fullmatch(r"[a-z][a-z0-9_]{0,31}", name)
              and name not in names, "use a unique lower-case name")
        names.add(name)
        check(isinstance(tag, str) and re.fullmatch(r"[A-Z][A-Z0-9]{2}", tag), "expected a country tag")
        for key, low, high in (("bounds", 4, 4), ("anchor", 2, 2), ("states", 1, 128)):
            values = row[key]
            check(isinstance(values, list) and low <= len(values) <= high
                  and all(type(v) is int and 0 <= v <= 65535 for v in values), "invalid " + key)
        check(all(0 < i < 20000 for i in states) and len(set(states)) == len(states)
              and not used.intersection(states), "each state belongs to one stage")
        used.update(states)
        left, bottom, right, top = row["bounds"]
        x, z = row["anchor"]
        check(left < x < right and bottom < z < top and right-left <= 512 and top-bottom <= 512,
              "place the anchor inside a rectangle no larger than 512 by 512")
        check(not any(left < r and l < right and bottom < t and b < top for l, b, r, t in rectangles),
              "island rectangles overlap")
        quiet = row.get("quiet", [])
        check(isinstance(quiet, list) and (not quiet or len(quiet) == 4 and
              all(type(v) is int for v in quiet) and left <= quiet[0] < quiet[2] <= right and
              bottom <= quiet[1] < quiet[3] <= top), "quiet must be empty or inside bounds")
        rectangles.append(row["bounds"])
    return islands


def block(key, *parts):
    body = "\n".join("\t" + line for part in parts for line in part.splitlines())
    return f"{key} = {{\n{body}\n}}"


def when(test, *effects, other=False):
    return block("else_if" if other else "if", block("limit", test), *effects)


def fallback(trigger):
    return f"{trigger} = {{ hidden_trigger = {{ always = no }} }}"


def generate(row):
    """Use one saved number and ordinary state flags. Never destroy game objects."""
    name, owner, states = row["name"], row["owner"], row["states"]
    effect = lambda action: f"hse_land_{action}_{name}"
    ready, held = effect("ready"), effect("blocked")
    stage = "global." + effect("stage")
    rise, sink, init, clear = map(effect, ("rise", "sink", "init", "clear"))
    enabled = "hse_feature_land = yes"
    started = f"has_global_flag = {ready}"
    blocked = f"set_global_flag = {held}"
    success = f"clr_global_flag = {held}"
    at = lambda level: f"check_variable = {{ {stage} = {level} }}"
    set_to = lambda level: f"set_variable = {{ {stage} = {level} }}"
    empty = lambda state: f"{state} = {{ {clear} = yes }}"
    open_state = lambda state: block(state, "clr_state_flag = hse_submerged", "set_state_flag = hse_surfaced")
    flood = lambda state: block(state, "clr_state_flag = hse_surfaced", "set_state_flag = hse_submerged")

    trigger = block(clear, f"is_owned_by = {owner}", f"is_fully_controlled_by = {owner}",
                    "is_capital = no", "NOT = { any_state_division = { always = yes } }",
                    "NOT = { has_state_flag = hse_land_protected }",
                    "check_variable = { state_population = 0 }",
                    *(f"{b} < 1" for b in BUILDINGS),
                    *(block("NOT", block("any_province_building_level",
                            "province = { all_provinces = yes }", f"building = {b}", "level > 0"))
                      for b in PROVINCIAL),
                    *(f"NOT = {{ has_resources_amount = {{ resource = {r} amount > 0 delivered = no }} }}"
                      for r in RESOURCES))

    # Do not silently hide developed states when enabling this in an existing game.
    initialize = block(init, when(f"{enabled}\nNOT = {{ {started} }}",
        when("\n".join(map(empty, states)), set_to(0), *(flood(s) for s in states),
             f"set_global_flag = {ready}", success), block("else", blocked)))
    steps_up, steps_down = [], []
    for i, state in enumerate(states):
        steps_up.append(when(at(i), open_state(state), set_to(i+1), success, other=i > 0))
        steps_down.append(when(at(i+1),
            when(empty(state), flood(state), set_to(i), success), block("else", blocked), other=i > 0))
    effects = [initialize]
    for command, steps in ((rise, steps_up), (sink, steps_down)):
        effects.append(block(command, f"{init} = yes", when(f"{enabled}\n{started}", *steps)))

    # Flags are an optional daily queue. Two opposed requests cancel. Direct
    # effects above are immediate, with one and only one branch per invocation.
    asks = lambda cmd: f"has_global_flag = {cmd}"
    consume = lambda cmd: f"clr_global_flag = {cmd}"
    queue = [
        when(f"{asks(rise)}\n{asks(sink)}", consume(rise), consume(sink)),
        when(asks(rise), consume(rise), f"{rise} = yes", other=True),
        when(asks(sink), consume(sink), f"{sink} = yes", other=True),
    ]
    daily = when(enabled, f"{init} = yes", when(started, *queue))
    return trigger, "\n\n".join(effects), f"{init} = yes", daily


def files(spec):
    islands = validate(spec)
    result = {}
    manifest, setup, queue = ["land 1"], [], []
    for row in islands:
        key = "hse_land_" + row["name"]
        numeric = row["bounds"] + row["anchor"] + row["states"]
        kind = "coast" if row.get("permanent") else "island"
        manifest.append(f"{kind} {row['name']} " + " ".join(map(str, numeric)))
        if row.get("quiet"):
            manifest.append("quiet " + " ".join(map(str, row["quiet"])))
        trigger, effects, init, daily = generate(row)
        result[f"common/scripted_triggers/{key}_checks.txt"] = trigger
        result[f"common/scripted_effects/{key}.txt"] = effects
        setup.append(init)
        queue.append(daily)
    manifest = "\n".join(manifest)
    check(len(manifest) + 1 <= 16384, "island file too large")
    result["hse/land.txt"] = manifest
    for name in ("hse_present", "hse_feature_land", "hse_feature_map", "hse_feature_ground"):
        result[f"common/scripted_triggers/{name}.txt"] = fallback(name)
    result[f"common/on_actions/hse_land_{islands[0]['name']}.txt"] = block(
        "on_actions", block("on_startup", block("effect", *setup)),
        block("on_daily", block("effect", *queue)))
    return {path: text.rstrip() + "\n" for path, text in result.items()}


def emit(root, generated):
    for path, text in generated.items():
        dest = root / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("x", encoding="utf-8", newline="\n") as out:
            out.write(text)


def build(spec, out):
    generated = files(spec)
    out = Path(out).absolute()
    if out.exists() or out.is_symlink():
        raise FileExistsError("choose a new output directory")
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".land-") as work:
        staging = Path(work) / "scripts"
        emit(staging, generated)
        staging.rename(out)
    return len(generated)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    count = build(json.loads(args.recipe.read_text(encoding="utf-8-sig")), args.out)
    print(f"Wrote {count} files to {args.out}")


if __name__ == "__main__":
    main()
