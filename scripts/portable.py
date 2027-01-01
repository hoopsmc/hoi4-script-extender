"""Prepare a separate HOI4 mod from text insertions. Python 3.9+, no dependencies.

Select one unpacked mod. When it also ships native-only recipes, repeat --recipe
for the recipes to include. Use solo play. Multiplayer is untested. Place
both items from the new folder in your HOI4 user mod folder with the game and
launcher closed. Never merge folders or overwrite files. For an update, disable
the old overlay and move its entire folder and matching .mod outside mod/ first.
Enable only the new overlay after the source mod. Disable it to revert. Regenerate
after updates. No native triggers or other mods' overrides are handled.
"""
import argparse
import hashlib
from pathlib import Path
import re


def pieces(recipe):
    """The line-based subset of src/insertions.rs. Reject unsupported instructions."""
    target = None
    steps = []
    lines = iter(enumerate(recipe.read_text("utf-8-sig").splitlines(), 1))
    pending = None
    for number, line in lines:
        words = line.strip().split(maxsplit=1)
        if not words or words[0].startswith("#"):
            continue
        place = f"{recipe.name} line {number}"
        word = words[0]
        arg = words[1] if len(words) == 2 else ""
        if word == "file" and not pending:
            target = arg.replace("\\", "/")
            filename = r"[A-Za-z0-9_][A-Za-z0-9_. -]*"
            gui = re.fullmatch(r"interface/" + filename + r"\.gui", target)
            effect = recipe.suffix.lower() == ".portable" and re.fullmatch(
                r"common/scripted_effects/" + filename + r"\.txt", target)
            if not (gui or effect):
                raise ValueError(f"{place}: expected interface/*.gui or a .portable recipe "
                                 "for a mod's common/scripted_effects/*.txt")
            pending = place
            continue
        if word == "in" and target and arg:
            steps.append(arg.encode())
            pending = place
            continue
        if word != "find" or arg or not target:
            raise ValueError(f"{place}: expected file, in or find")
        old, new, action = [], [], None
        for _, body in lines:
            token = body.strip()
            if token == "end":
                break
            if action:
                new.append(body.encode())
            elif token in ("after", "before", "replace"):
                action = token
            else:
                old.append(token.encode())
        else:
            raise ValueError(f"{place}: missing end")
        if not action or not any(old):
            raise ValueError(f"{place}: expected nonempty find and replace, before or after")
        yield target, steps, old, action, new, place
        steps = []
        pending = None
    if pending:
        raise ValueError(f"{pending}: missing find")


# Preserve quoted strings, comment text and token boundaries during spacing fallback.
TOKEN = re.compile(rb'"(?:\\.|[^"\\])*"|#[^\n]*|[={}]|[^\s="{}#]+|.')


def tokens(line):
    return tuple(t for t in TOKEN.findall(line) if not t.isspace())


def locate(lines, steps, old, place):
    parsed = list(map(tokens, lines))
    start, stop = 0, len(lines)
    for step in steps:
        key = tokens(step)
        hits = [i for i in range(start, stop) if parsed[i] == key]
        if len(hits) != 1:
            raise ValueError(f"{place}: missing or ambiguous in line")
        start = hits[0] + 1
        # A step inside a window or at a block opening cannot cross its closing brace.
        depth = 0
        for i in range(start, stop):
            depth += parsed[i].count(b"{") - parsed[i].count(b"}")
            if depth < 0:
                stop = i
                break
    wanted = list(map(tokens, old))
    hits = [i for i in range(start, stop - len(old) + 1)
            if parsed[i:i + len(old)] == wanted]
    if len(hits) != 1:
        raise ValueError(f"{place}: target lines missing or ambiguous")
    return hits[0]


def metadata(path):
    # Read top-level assignments even when several share a line.
    words = [t.decode() for line in path.read_bytes().decode("utf-8-sig").splitlines()
             for t in tokens(line.encode()) if not t.startswith(b"#")]
    fields = {}
    i = 0
    while i < len(words):
        if i + 2 >= len(words) or words[i+1] != "=":
            raise ValueError(f"{path}: malformed descriptor")
        key, value = words[i].lower(), words[i+2]
        i += 3
        if value == "{":
            depth = 1
            while depth and i < len(words):
                depth += (words[i] == "{") - (words[i] == "}")
                i += 1
            if depth or key in ("name", "replace_path", "path", "archive"):
                raise ValueError(f"{path}: invalid {key}")
            continue
        if value in ('"', "}", "=") or (key in fields and key != "replace_path"
                                      and key in ("name", "path", "archive")):
            raise ValueError(f"{path}: invalid {key}")
        fields.setdefault(key, []).append(value.strip('"'))
    if "archive" in fields or not fields.get("name", [""])[0]:
        raise ValueError(f"{path}: expected an unpacked mod with a name")
    return fields


def source_metadata(mod, descriptor):
    sibling = mod.with_name(mod.name + ".mod")
    if descriptor is None and sibling.is_file():
        descriptor = sibling
    if descriptor is None:
        return metadata(local(mod, "descriptor.mod"))
    data = metadata(descriptor)
    raw = data.get("path", [""])[0].replace("\\", "/")
    # A Windows installation can also be inspected from WSL.
    if re.match(r"^[A-Za-z]:/", raw) and mod.as_posix().startswith("/mnt/"):
        raw = "/mnt/" + raw[0].lower() + raw[2:]
    actual = Path(raw).expanduser()
    if not actual.is_absolute():
        actual = descriptor.resolve().parent.parent / actual
    if not raw or actual.resolve() != mod:
        raise ValueError(f"{descriptor}: external path does not match --mod")
    return data


def local(root, relative):
    path = root
    for part in relative.split("/"):
        path = path / part
        if path.is_symlink() or root not in path.resolve().parents:
            raise ValueError(f"{path}: expected a local path")
    return path


def prepare(game, mod, out, recipes=(), descriptor=None):
    game, mod = game.resolve(strict=True), mod.resolve(strict=True)
    destination = out.resolve()
    for root in (game, mod):
        if not root.is_dir() or root in destination.parents or root == destination:
            raise ValueError("use a new output folder outside the game and mod")
    data = source_metadata(mod, descriptor)
    name = data["name"][0]
    if any(c in name for c in '"\\\r\n'):
        raise ValueError("invalid mod name")
    if not (game / "interface").is_dir():
        raise ValueError("the game folder must contain interface/")
    replaced = data.get("replace_path", [])
    folder = local(mod, "hse/insertions")
    chosen = set(recipes)
    available = {p.name for p in folder.iterdir()
                 if p.suffix.lower() in (".txt", ".portable") and p.is_file()}
    if chosen - available:
        raise ValueError(f"unknown recipes: {sorted(chosen - available)}")

    files, origins = {}, {}
    count = 0
    selected = chosen or {p for p in available if p.lower().endswith(".txt")}
    for recipe in sorted(selected):
        for target, steps, old, action, new, place in pieces(local(folder, recipe)):
            key = target.lower()
            if key not in files:
                source = local(mod, target)
                if not source.exists():
                    if target.startswith("common/"):
                        raise ValueError(f"{place}: {target} must belong to the mod")
                    if any(s.lower().rstrip("/\\") == "interface" for s in replaced):
                        raise ValueError(f"{place}: {target} hidden by replace_path")
                    source = local(game, target)
                files[key] = source.read_bytes().split(b"\n")
                origins[key] = (target, source)
            elif origins[key][0] != target:
                raise ValueError(f"{place}: inconsistent filename case")
            lines = files[key]
            start = locate(lines, steps, old, place)
            end = start + len(old)
            if action == "after":
                start = end
            elif action == "before":
                end = start
            lines[start:end] = new
            count += 1
    if not count:
        raise ValueError("no insertions found")

    # Prepare the external descriptor last so an incomplete output cannot be enabled.
    out.mkdir()
    identity = hashlib.sha256()
    for part in (str(mod), name, *data.get("supported_version", [])):
        identity.update(part.encode() + b"\0")
    for key in sorted(files):
        identity.update(key.encode() + b"\0" + hashlib.sha256(b"\n".join(files[key])).digest())
    stamp = identity.hexdigest()[:16]
    overlay = out / f"hse_portable_{stamp}"
    for key, lines in files.items():
        target, source = origins[key]
        (overlay / target).parent.mkdir(parents=True, exist_ok=True)
        (overlay / target).write_bytes(b"\n".join(lines))
        print(f"{target} from {source}")
    details = f'name="HSE Portable - {name} [{stamp}]"\ndependencies={{ "{name}" }}\n'
    version = data.get("supported_version", [""])[0]
    if re.fullmatch(r"[0-9.*]+", version):
        details += f'supported_version="{version}"\n'
    (overlay / "descriptor.mod").write_text(details, "utf-8")
    overlay.with_suffix(".mod").write_text(details + f'path="mod/{overlay.name}"\n', "utf-8")
    print(f"Applied {count} change(s) to {len(files)} file(s) in {out}.")
    print(f"For solo play, enable HSE Portable - {name} [{stamp}] after {name}.")
    return overlay


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, required=True, help="game data folder containing interface/")
    parser.add_argument("--mod", type=Path, required=True, help="mod folder containing descriptor.mod")
    parser.add_argument("--descriptor", type=Path, help="active external .mod if not beside the mod "
                        "with the same basename. Otherwise uses the sibling or internal descriptor.")
    parser.add_argument("--out", type=Path, required=True, help="new staging folder in an existing directory")
    parser.add_argument("--recipe", action="append", default=[],
                        help="filename in hse/insertions (default all .txt). Select .portable "
                             "explicitly for changes to a mod's scripted effects.")
    args = parser.parse_args()
    try:
        prepare(args.game.expanduser(), args.mod.expanduser(), args.out.expanduser(), args.recipe,
                args.descriptor.expanduser() if args.descriptor else None)
    except (OSError, ValueError) as error:
        parser.error(str(error))
