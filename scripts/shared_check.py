"""Checks a mod for shared games: python scripts/shared_check.py <mod folder>

The game counts scripted trigger files in its checksum. Visual mode leaves the mod's
original answers in place. See docs/MULTIPLAYER.md."""
import pathlib
import re
import sys

USED = re.compile(r"\b(hse_present|hse_(?:feature|missing)_[a-z0-9_]+)\s*=\s*(yes|no)\b")
MOMENT = re.compile(r"^\s*(hse_on_[A-Za-z0-9_]+)\s*=\s*\{")
# Date text shares a trigger with speed and pause commands.
PICTURES = {"hse_present", "hse_feature_ground", "hse_feature_insertions", "hse_feature_water",
            "hse_feature_cursor_light", "hse_feature_time"}


def code(path):
    return [line.split("#")[0] for line in path.read_text("utf-8-sig", "replace").splitlines()]


def stub_is_plain_no(path, name):
    words = " ".join(code(path)).replace("=", " = ").replace("{", " { ").replace("}", " } ").split()
    no = f"{name} = {{ always = no }}".split()
    hidden = f"{name} = {{ hidden_trigger = {{ always = no }} }}".split()
    return [w.lower() for w in words] in (no, hidden)


def check(mod):
    faults, notes, used = [], [], {}
    descriptor = mod / "descriptor.mod"
    if descriptor.is_file() and any(line.strip().startswith("archive") for line in code(descriptor)):
        faults.append("descriptor.mod: a packed mod. Its trigger files are never answered")
    for folder in ("common", "events"):
        for path in sorted((mod / folder).rglob("*.txt")):
            for number, line in enumerate(code(path), 1):
                place = f"{path.relative_to(mod).as_posix()}:{number}"
                for name, answer in USED.findall(line):
                    used.setdefault(name, place)
                    if name == "hse_feature_time":
                        notes.append(f"{place}: speed and pause commands stay off in a shared game. Date text can still appear")
                    if name == "hse_feature_pause_hold":
                        notes.append(f"{place}: only the host sends pause orders. Keep the same hold flag on "
                                     "all computers outside this condition. Visual mode leaves holds off")
                    elif name not in PICTURES and not name.startswith(("hse_feature_ground_", "hse_missing_")):
                        notes.append(f"{place}: {name} is a rule and does nothing in a shared game")
                    elif answer == "yes":
                        notes.append(f"{place}: {name} stays no with hse-shared.txt. "
                                     "Set picture flags on all computers outside this condition")
                if moment := MOMENT.match(line):
                    notes.append(f"{place}: {moment[1]} never fires in a shared game")
    for name, place in sorted(used.items()):
        stub = mod / "common" / "scripted_triggers" / f"{name}.txt"
        if not stub.is_file():
            faults.append(f"{place}: {name} has no file common/scripted_triggers/{name}.txt")
        elif not stub_is_plain_no(stub, name):
            faults.append(f"common/scripted_triggers/{name}.txt: ship the file that says \"no\", unchanged")
    return faults, notes


def main():
    mod = pathlib.Path(sys.argv[1])
    if not (mod / "common").is_dir():
        raise SystemExit(f"no mod folder: {mod}")
    faults, notes = check(mod)
    print("\n".join([f"FAULT {f}" for f in faults] + [f"note  {n}" for n in notes]))
    if notes:
        print("Use ordinary flags for pictures. Give each rule a fallback without the extender.")
    print(f"{len(faults)} faults, {len(notes)} notes")
    raise SystemExit(1 if faults else 0)


if __name__ == "__main__":
    main()
