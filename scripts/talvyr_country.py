"""Country and focus tree for the five-state Talvyr map. No map or land files."""
from pathlib import Path
import re
import struct


STEPS = (
    ("Salt Reach", "Close the Salt Gates", "construct_infrastructure",
     "Shut the sluices at low tide and drain the salt flats behind them."),
    ("Reedbank", "Drain the Reed Beds", "construction",
     "From Salt Reach our crews can dig a channel through the reeds."),
    ("Lantern Shoals", "Light the Causeway", "construction2",
     "Mark the shallow channel with lanterns so the stone barges can work at night."),
    ("Stormbreak", "Build the Outer Wall", "construct_naval_dockyard",
     "A breakwater beyond the shoals will shelter the last stretch of coast."),
)
READY = "hse_feature_land = yes\nhas_global_flag = hse_land_ready_talvyr"
STAGE = "global.hse_land_stage_talvyr"


def block(key, *parts):
    lines = "\n".join("\t" + line for part in parts for line in part.splitlines())
    return f"{key} = {{\n{lines}\n}}"


def at(n):
    return f"check_variable = {{ {STAGE} = {n} }}"


def focus_tree(tag):
    country = block("country", "factor = 0", f"modifier = {{ add = 100 tag = {tag} }}")
    focuses = []
    for i, (_, _, icon, _) in enumerate(STEPS, 1):
        prev = f"talvyr_raise_{i - 1}"
        position = ("x = 5\ny = 0" if i == 1 else
                    f"prerequisite = {{ focus = {prev} }}\nrelative_position_id = {prev}\nx = 0\ny = 1")
        focuses.append(block("focus", f"id = talvyr_raise_{i}", f"icon = GFX_goal_generic_{icon}",
                             position, "cost = 1", "cancel_if_invalid = yes",
                             block("available", READY, at(i - 1)),
                             block("completion_reward", "hse_land_rise_talvyr = yes"),
                             "ai_will_do = { factor = 0 }"))
    return block("focus_tree", "id = talvyr_tree", country, *focuses)


def actions(tag):
    up, down = [], []
    for i in range(1, len(STEPS) + 1):
        focus = f"talvyr_raise_{i}"
        branch = "if" if i == 1 else "else_if"
        # A scripted completion may already have run the reward. Never rise twice.
        up.append(block(branch, block("limit", at(i - 1)),
                        f"complete_national_focus = {focus}",
                        block("if", block("limit", at(i - 1)), "hse_land_rise_talvyr = yes")))
        # Check the result, as the land effect can refuse a developed state.
        down.append(block(branch, block("limit", at(i)), "hse_land_sink_talvyr = yes",
                          block("if", block("limit", at(i - 1), f"has_completed_focus = {focus}"),
                                block("uncomplete_national_focus", f"focus = {focus}",
                                      "uncomplete_children = yes"))))
    guard = f"tag = {tag}\n{READY}"
    effects = block("talvyr_retreat", block("if", block("limit", guard), *down))
    events = ["add_namespace = talvyr"]
    for i, commands in enumerate((up, ["talvyr_retreat = yes"]), 1):
        events.append(block("country_event", f"id = talvyr.{i}", "hidden = yes",
                            "is_triggered_only = yes", block("trigger", guard),
                            block("immediate", block("if", block("limit", guard), *commands))))
    return effects, "\n\n".join(events)


def state(tag, i):
    state_id, province = 1082 + i, 13414 + i
    capital = not i
    town = (block("buildings", "infrastructure = 3", "industrial_complex = 2",
                  "arms_factory = 1", "dockyard = 1", "13414 = { naval_base = 2 }")
            + "\nvictory_points = { 13414 5 }") if capital else ""
    return block("state", f"id = {state_id}", f'name = "STATE_{state_id}"',
                 "manpower = 84000\nstate_category = town" if capital else
                 "manpower = 0\nstate_category = wasteland\nimpassable = yes",
                 block("history", f"owner = {tag}", f"add_core_of = {tag}", town),
                 f"provinces = {{ {province} }}")


def english(tag, name):
    labels = {
        tag: name, tag + "_DEF": name, tag + "_ADJ": name,
        "STATE_1082": f"{name} Harbour", "VICTORY_POINTS_13414": name,
        "STRATEGICREGION_305": f"{name} Sound", "talvyr_tree": f"The Coast of {name}",
        "talvyr_coast": "Coastal Works",
        "talvyr_coast_desc": "Each completed focus brings one more stretch of shore above water.",
        "talvyr_setback": "Abandon the Outermost Sea Wall",
        "talvyr_setback_desc": "Flood the last stretch of coast and reopen its focus. "
                                "The sea wall stays in place if the land is occupied or developed.",
    }
    for i, (shore, title, _, desc) in enumerate(STEPS, 1):
        labels[f"STATE_{1082 + i}"] = shore
        labels[f"talvyr_raise_{i}"] = title
        labels[f"talvyr_raise_{i}_desc"] = desc
    return "\ufeffl_english:\n" + "\n".join(f' {k}:0 "{v}"' for k, v in labels.items())


def flag(width, height):
    """Uncompressed TGA, bottom row first. Gold below deep teal."""
    header = struct.pack("<BBB9xHHBB", 0, 0, 2, width, height, 32, 8)
    gold, teal = bytes((70, 193, 244, 255)), bytes((108, 91, 13, 255))
    return header + gold * (width * (height // 2)) + teal * (width * (height - height // 2))


def emit(mod: Path, tag: str, name: str):
    """Add the country to a fresh mod. Use the same tag as the land recipe owner."""
    if not re.fullmatch(r"[A-Z][A-Z0-9]{2}", tag):
        raise ValueError("expected a three-character country tag")
    if not name.strip() or not name.isprintable() or any(c in name for c in '"\\$[]§'):
        raise ValueError("expected a plain country name")
    effects, events = actions(tag)
    files = {
        "common/country_tags/talvyr.txt": f'{tag} = "countries/Talvyr.txt"',
        "common/countries/Talvyr.txt": "graphical_culture = western_european_gfx\n"
                                       "graphical_culture_2d = western_european_2d\n"
                                       "color = { 13 145 146 }",
        f"history/countries/{tag} - Talvyr.txt":
            "capital = 1082\nset_research_slots = 2\n"
            "set_politics = { ruling_party = neutrality elections_allowed = no }\n"
            "set_popularities = { neutrality = 100 }",
        "common/national_focus/talvyr.txt": focus_tree(tag),
        "common/scripted_effects/talvyr_retreat.txt": effects,
        "events/talvyr.txt": events,
        "common/decisions/categories/talvyr.txt":
            block("talvyr_coast", "icon = generic_naval", f"allowed = {{ tag = {tag} }}",
                  block("visible", READY)),
        "common/decisions/talvyr.txt":
            block("talvyr_coast", block("talvyr_setback", "icon = generic_naval", "cost = 0",
                  block("available", READY, f"check_variable = {{ {STAGE} > 0 }}"),
                  "complete_effect = { talvyr_retreat = yes }", "ai_will_do = { factor = 0 }")),
        "localisation/english/talvyr_l_english.yml": english(tag, name),
    }
    for i in range(5):
        files[f"history/states/{1082 + i} - Talvyr.txt"] = state(tag, i)
    for subdir, width, height in (("", 82, 52), ("medium/", 41, 26), ("small/", 10, 7)):
        files[f"gfx/flags/{subdir}{tag}.tga"] = flag(width, height)
    for path, data in files.items():
        dest = mod / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        with dest.open("xb") as out:
            out.write(data if isinstance(data, bytes) else (data + "\n").encode("utf-8"))
