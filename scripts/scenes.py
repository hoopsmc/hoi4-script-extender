"""Compile a scene recipe against one mod and its base game. No game launch needed."""
import argparse
from array import array
from decimal import Decimal
from pathlib import Path
import re
import struct
import tempfile
import warnings

MAX_SECONDS = 600


def parse(text, *, follows=None, captions=None, carried=None, signals=None, actors=None):
    if signals is None:
        signals = {}
    if actors is None:
        actors = {}
    if follows is None:
        follows = {}
    if captions is None:
        captions = {}
    if carried is None:
        carried = {}
    rows = (line.partition("#")[0].split() for line in text.removeprefix("\ufeff").splitlines())
    scenes = {}
    callbacks = {}
    expected = "scenes 1"
    for line, row in enumerate(rows, 1):
        if not row:
            continue

        def require(condition, message):
            if not condition:
                raise ValueError(f"line {line}: {message}")

        if expected == "scenes 1":
            require(row == ["scenes", "1"], "expected scenes 1")
            expected = "scene"
        elif expected == "scene":
            require(len(row) == 2 and row[0] == "scene", "expected scene NAME")
            name = row[1]
            require(re.fullmatch(r"[a-z][a-z0-9_]{0,31}", name), "invalid scene name")
            require(name not in scenes, f"duplicate scene {name}")
            legs, elapsed, cues = [], 0, []
            expected = "state, province or return"
        elif row[0] == "follow":
            require(expected != "end" and not legs and name not in follows and len(row) == 3,
                    "put follow HEIGHT DISTANCE immediately after the scene name")
            require(all(re.fullmatch(r"[0-9]+", v) for v in row[1:]), "use whole map units")
            height, distance = map(int, row[1:])
            require(10 <= height <= 2048 and 0 <= distance <= height,
                    "height must be 10 to 2048, distance 0 to height")
            follows[name] = height, distance
        elif row[0] == "carry":
            require(name in follows and name not in carried and not legs and len(row) == 2
                    and re.fullmatch(r"[1-9][0-9]{0,9}", row[1]) and int(row[1]) < 2**31,
                    "put carry ENTITY_ID after follow and before the route")
            carried[name] = int(row[1])
            entity_keys = {(carried[name] * 100_000) & 0xffff_ffff}
            require(0 not in entity_keys, "invalid scene entity")
        elif row[0] == "actor":
            require(name in carried and not legs and len(row) == 4
                    and re.fullmatch(r"[1-9][0-9]{0,9}", row[1]) and int(row[1]) < 2**31
                    and all(re.fullmatch(r"-?[0-9]{1,5}", v) and abs(int(v)) <= 65535 for v in row[2:]),
                    "put actor ENTITY_ID DX DZ after carry and before the route")
            entity, dx, dz = map(int, row[1:])
            cast = actors.setdefault(name, {})
            fixed_key = (entity * 100_000) & 0xffff_ffff
            require(fixed_key and fixed_key not in entity_keys, "invalid or duplicate scene entity")
            entity_keys.add(fixed_key)
            cast[entity] = dx, dz
        elif row[0] in ("line", "cue", "look"):
            require(len(row) in {"line": (3, 4), "cue": (3,), "look": (5,)}[row[0]],
                    "invalid cue")
            require(re.fullmatch(r"[0-9]*\.?[0-9]+", row[1]) and Decimal(row[1]) <= MAX_SECONDS,
                    "invalid cue time")
            cues.append(Decimal(row[1]) * 1000)
            if row[0] == "line":
                require(re.fullmatch(r"[a-zA-Z0-9_.-]+", row[2]), "invalid localisation key")
                times = captions.setdefault(name, {})
                at = int(cues[-1])
                require(at == cues[-1] and at not in times,
                        "use distinct line times in whole milliseconds")
                times[at] = row[2]
            if row[0] == "cue" or (row[0] == "line" and len(row) == 4):
                key = row[-1]
                require(re.fullmatch(r"[a-z][a-z0-9_]{0,31}", key), "invalid cue key")
                at = int(cues[-1])
                events = signals.setdefault(name, {})
                require(at == cues[-1] and (at, key) not in events,
                        "use distinct cues timed in whole milliseconds")
                callback = f"hse_on_scene_cue_{name}_{key}"
                other, other_key = callbacks.setdefault(callback, (name, key))
                require((name, key) == (other, other_key),
                        f"ambiguous {callback}: scene {other} cue {other_key} and scene {name} cue {key}")
                events[at, key] = None
            if row[0] == "look":
                require(row[4] in ("dark","red","burned","frost","none") and
                        ((row[2] == "state" and re.fullmatch(r"[1-9][0-9]*", row[3])) or
                         (row[2] == "flag" and re.fullmatch(r"[a-z][a-z0-9_]{0,62}", row[3]))),
                        "invalid look")
                warnings.warn(f"line {line}: look is not timed. Apply {row[4]} in the event before the scene.",
                              UserWarning, stacklevel=2)
        elif expected == "end":
            require(row == ["end"], "expected end after return")
            require(all(t < elapsed for t in cues), "cue after end of scene")
            expected = "scene"
        else:
            returning = row[0] == "return"
            if returning:
                require(len(row) == 2 and legs, "expected return SECONDS after at least one place")
                require(name not in follows or len(legs) >= 2 or legs[0][0][0] == "path",
                        "follow needs at least two places")
            else:
                require(not legs or legs[0][0][0] != "path", "path replaces the entire route")
                if row[0] == "at":
                    require(len(row) == (4 if name in follows else 5),
                            "use at X Z ZOOM SECONDS or at X Z SECONDS after follow")
                    require(all(re.fullmatch(r"[0-9]{1,5}", v) and int(v) < 65536 for v in row[1:3]),
                            "expected whole map coordinates in 0..65535")
                    target = (int(row[1]), int(row[2]))
                    row = ["at", target, "1" if name in follows else row[3], row[-1]]
                elif row[0] == "path":
                    require(not legs and len(row) == (2 if name in follows else 3),
                            "use path SECONDS ZOOM or path SECONDS after follow")
                    row = ["path", "0", "1" if name in follows else row[2], row[1]]
                elif name in follows:
                    require(len(row) == 3, "use target and seconds with follow, omit zoom")
                    row.insert(2, "1")
                require(len(row) == 4 and row[0] in ("state", "province", "flag", "path", "at"),
                        "expected state, province, flag, path or at")
                if row[0] == "flag":
                    require(re.fullmatch(r"[a-z][a-z0-9_]{0,62}", row[1]), "invalid state flag")
                elif row[0] in ("state", "province"):
                    require(re.fullmatch(r"[1-9][0-9]*", row[1]), "expected positive ID")
                require(re.fullmatch(r"[0-9]*\.?[0-9]+", row[2])
                        and Decimal("0.5") <= Decimal(row[2]) <= 3, "zoom must be 0.5 to 3.0")
            require(re.fullmatch(r"[0-9]*\.?[0-9]+", row[-1]), "expected decimal seconds")
            seconds = Decimal(row[-1])
            require(Decimal("0.1") <= seconds <= MAX_SECONDS, "duration must be 0.1 to 600 seconds")
            whole, _, fraction = row[-1].partition(".")
            require(len(fraction.rstrip("0")) <= 3, "duration must use whole milliseconds")
            ms = int(whole or 0) * 1000 + int((fraction + "000")[:3])
            elapsed += ms
            require(elapsed <= MAX_SECONDS * 1000, "scene exceeds 600 seconds including return")
            if returning:
                scenes[name] = legs, ms
                expected = "end"
            else:
                target = row[1] if row[0] in ("flag", "at") else int(row[1])
                legs.append(((row[0], target), row[2], ms))
    if expected != "scene" or not scenes:
        raise ValueError(f"expected {expected} before end of file")
    return scenes


def read_states(folder, blocked=()):
    result = {}
    for path in folder.glob("*.txt"):
        if path.name.casefold() in blocked:
            continue
        # Ignore quoted strings, comments and nested history (which may have its own id).
        text = path.read_text(encoding="utf-8-sig", errors="replace")
        tokens = re.findall(r'"(?:\\.|[^"\\])*"|#[^\n]*|[{}=]|[^\s{}="#]+', text)
        tokens = [word for word in tokens if not word.startswith("#")]
        depth, number, provinces = 0, None, None
        for i, word in enumerate(tokens):
            if word == "{":
                depth += 1
            elif word == "}":
                depth -= 1
            elif depth == 1 and tokens[i+1:i+2] == ["="]:
                if word == "id" and i + 2 < len(tokens):
                    number = int(tokens[i+2])
                elif word == "provinces" and tokens[i+2:i+3] == ["{"]:
                    provinces = set(map(int, tokens[i+3:tokens.index("}", i+3)]))
        if number is not None:
            if number in result:
                raise ValueError(f"{path}: duplicate state {number}")
            result[number] = provinces
    return result


def map_files(game, mod, targets, state_of=None, province_stops=None):
    descriptor = mod / "descriptor.mod"
    replace = set()
    if descriptor.is_file():
        text = descriptor.read_text(encoding="utf-8-sig")
        for value in re.findall(r'(?m)^\s*replace_path\s*=\s*"?([^"\s#]+)', text):
            replace.add(value.replace("\\", "/").strip("/").lower())

    def source(name):
        override = mod / "map" / name
        return override if override.exists() or "map" in replace else game / "map" / name

    states = {}
    dynamic = any(kind in ("flag", "path") for kind, _ in targets)
    if dynamic or state_of is not None or province_stops is not None or any(kind == "state" for kind, _ in targets):
        folder = mod / "history/states"
        states = read_states(folder)
        if not replace.intersection({"history", "history/states"}):
            blocked = {p.name.casefold() for p in folder.glob("*.txt")}
            states = {**read_states(game / "history/states", blocked), **states}

    if province_stops is not None:
        wanted = {number for kind, number in targets if kind == "province"}
        for state, group in states.items():
            for pid in wanted.intersection(group or ()):
                if pid in province_stops or not 0 < state < 20000:
                    raise ValueError(f"invalid or ambiguous state of province {pid}")
                province_stops[pid] = state
    if state_of is not None:
        for state, group in states.items():
            if not (0 < state < 20000):
                raise ValueError(f"invalid state {state} in follow map")
            for province in group or ():
                if province in state_of:
                    raise ValueError(f"province {province} belongs to more than one state")
                state_of[province] = state
        if not state_of:
            raise ValueError("follow needs state history")
    groups = {}
    if dynamic:
        groups.update({("state", n): group for n, group in states.items() if group and 0 < n < 20000})
        if not groups:
            raise ValueError("state flags need a map with at least one state")
    for target in sorted(targets):
        kind, number = target
        if kind in ("flag", "path", "at"):
            continue
        group = states.get(number) if kind == "state" else {number}
        if not group or kind == "state" and number >= 20000:
            raise ValueError(f"missing or empty state {number}")
        groups[target] = group
    return source("definition.csv"), source("provinces.bmp"), groups


def pixels(definition, bitmap, needed, state_of=None, grid=None, *, pins=()):
    colours, points, owners = {}, {}, {}
    with definition.open(encoding="utf-8-sig", errors="replace") as stream:
        for line, raw in enumerate(stream, 1):
            fields = raw.partition("#")[0].strip().split(";")
            if not fields[0]:
                continue
            try:
                number, red, green, blue = map(int, fields[:4])
                bgr = bytes((blue, green, red))
            except ValueError as error:
                raise ValueError(f"{definition}, line {line}: invalid province or RGB") from error
            if bgr in owners and (state_of is not None or number in needed or owners[bgr] in needed):
                raise ValueError(f"{definition}, line {line}: duplicate province colour")
            owners[bgr] = number
            if number in needed:
                if number in points:
                    raise ValueError(f"{definition}, line {line}: duplicate province ID")
                points[number] = colours[bgr] = array("I")
    missing = needed - points.keys()
    if missing:
        raise ValueError(f"undefined province {min(missing)}")

    with bitmap.open("rb") as stream:
        header = stream.read(54)
        if len(header) != 54 or header[:2] != b"BM":
            raise ValueError(f"{bitmap}: expected a BMP")
        offset, dib, width, height, planes, bits, compression = struct.unpack_from("<IIiiHHI", header, 10)
        if dib < 40 or offset < 14 + dib or (planes, bits, compression) != (1, 24, 0):
            raise ValueError(f"{bitmap}: expected an uncompressed 24-bit BMP")
        if not (1 <= width <= 65536 and 1 <= abs(height) <= 65536):
            raise ValueError(f"{bitmap}: invalid map dimensions")
        for x, z in sorted(pins):
            if not (0 <= x < width and 0 <= z < abs(height)):
                raise ValueError(f"at {x} {z} outside the {width} by {abs(height)} map")
        stride = (width * 3 + 3) & ~3
        if grid is not None:
            unknown = state_of.keys() - set(owners.values())
            if unknown:
                raise ValueError(f"undefined province {min(unknown)} in state history")
            regions = {colour: state_of.get(p, 0) for colour, p in owners.items()}
            grid.extend([f"grid {width} {abs(height)}"] + [""] * abs(height))
        stream.seek(offset)
        for row in range(abs(height)):
            data = stream.read(stride)
            if len(data) != stride:
                raise ValueError(f"{bitmap}: truncated row {row}")
            z = row if height > 0 else -height - 1 - row
            spans = []
            # One lookup per horizontal run. Store only pixels of requested provinces.
            for run in re.finditer(rb"(...)(?:\1)*", data[:width*3], re.DOTALL):
                group = colours.get(run[1])
                if group is not None:
                    group.extend(range(z*width + run.start()//3, z*width + run.end()//3))
                if grid is not None:
                    state = regions.get(run[1], 0)
                    if spans and spans[-1][1] == state:
                        spans[-1] = run.end()//3, state
                    else:
                        spans.append((run.end()//3, state))
            if grid is not None:
                grid[1+z] = "row " + " ".join(f"{end}:{state}" for end, state in spans)
    for number, group in points.items():
        if not group:
            raise ValueError(f"province {number} has no pixels in {bitmap}")
    return width, points


def centre(width, groups):
    # Cut the cylindrical map in its largest empty gap before averaging X.
    columns = sorted({p % width for group in groups for p in group})
    gaps = zip([columns[-1] - width, *columns[:-1]], columns)
    start = max(gaps, key=lambda gap: gap[1] - gap[0])[1]

    def unwrapped():
        for group in groups:
            for p in group:
                yield (p % width - start) % width, p // width

    sx = sz = 0
    count = sum(map(len, groups))
    for x, z in unwrapped():
        sx += x
        sz += z

    def distance(point):
        x, z = point
        return (count*x - sx)**2 + (count*z - sz)**2, z, x

    x, z = min(unwrapped(), key=distance)
    return (x + start) % width, z


def encode_caption(key, value):
    value = value.strip() if isinstance(value, str) else ""
    if not 1 <= len(value) <= 144 or not value.isprintable() or any(
            c in value for c in ("[", "$", "§", "\\", "£")):
        raise ValueError(f"use one short plain line for {key}")
    return value.encode("utf-8").hex()


def caption_text(mod, keys, language):
    """Only plain single-line localisations. No script evaluation or substitutions."""
    if not keys:
        return {}
    if not re.fullmatch(r"[a-z_]{1,32}", language):
        raise ValueError("invalid localisation language")
    result = {}
    for path in sorted((mod / "localisation").rglob(f"*_l_{language}.yml")):
        for line in path.read_text(encoding="utf-8-sig").splitlines():
            match = re.fullmatch(r'\s*([\w.-]+):[0-9]*\s*"((?:[^"\\]|\\.)*)"\s*(?:#.*)?', line)
            if not match or match[1] not in keys:
                continue
            key = match[1]
            value = match[2].replace(r'\"', '"').strip()
            if key in result:
                raise ValueError(f"{path}: duplicate caption for {key}")
            result[key] = encode_caption(key, value)
    if keys - result.keys():
        raise ValueError(f"missing {language} caption: {sorted(keys - result.keys())[0]}")
    return result


def compile_recipe(text, game, mod, language="english", *, translations=None):
    """Compile against the map. Generators may pass plain, unencoded captions by key."""
    follows, captions, carried, signals, actors = {}, {}, {}, {}, {}
    scenes = parse(text, follows=follows, captions=captions, carried=carried,
                   signals=signals, actors=actors)
    keys = {k for lines in captions.values() for k in lines.values()}
    if translations is None:
        words = caption_text(mod, keys, language)
    else:
        if not isinstance(translations, dict):
            raise ValueError("expected a dictionary of captions")
        words = {key: encode_caption(key, translations.get(key)) for key in sorted(keys)}
    targets = {place for legs, _ in scenes.values() for place, _, _ in legs}
    state_of = {} if follows else None
    grid = [] if follows else None
    province_stops = {}
    definition, bitmap, groups = map_files(game, mod, targets, state_of, province_stops)
    pins = (point for kind, point in targets if kind == "at")
    width, points = pixels(definition, bitmap, set().union(*groups.values()), state_of, grid, pins=pins)
    centres = {key: centre(width, [points[p] for p in group]) for key, group in groups.items()}
    lines = ["scenes 1"]
    if grid:
        lines.extend(grid)
    if any(kind in ("flag", "path") for kind, _ in targets):
        lines.extend(f"point {number} {x} {z}" for (kind,number),(x,z) in sorted(centres.items())
                     if kind == "state")
    for name, (legs, back) in scenes.items():
        lines.append(f"scene {name}")
        if name in follows:
            height, distance = follows[name]
            lines.append(f"follow {height} {distance}")
        if name in carried:
            lines.append(f"carry {carried[name]}")
        for entity, (dx, dz) in actors.get(name, {}).items():
            lines.append(f"actor {entity} {dx} {dz}")
        for at, key in sorted(captions.get(name, {}).items()):
            lines.append(f"line {at} {words[key]}")
        for at, key in sorted(signals.get(name, {}), key=lambda event: event[0]):
            lines.append(f"cue {at} {key}")
        for place, zoom, ms in legs:
            if place[0] == "path":
                lines.append(f"path {zoom} {ms}")
                continue
            if place[0] == "flag":
                lines.append(f"flag {place[1]} {zoom} {ms}")
                continue
            if place[0] == "at":
                x, z = place[1]
                lines.append(f"at {x} {z} {zoom} {ms}")
                continue
            x, z = centres[place]
            state = place[1] if place[0] == "state" else province_stops.get(place[1])
            # A sea stop has no valid state scope. A follow route can read
            # the state from the grid, even with an older compiled file.
            scope = f" {state}" if state and name not in follows else ""
            lines.append(f"at {x} {z} {zoom} {ms}{scope}")
        lines.extend([f"return {back}", "end"])
    output = "\n".join(lines) + "\n"
    if len(output) > 8 * 1024 * 1024:
        raise ValueError("compiled scenes exceed 8 MiB")
    return output


def build(recipe, game, mod, language="english"):
    game, mod = game.resolve(strict=True), mod.resolve(strict=True)
    if not game.is_dir() or not mod.is_dir() or game == mod or game in mod.parents:
        raise ValueError("choose a mod folder outside the game installation")
    out = mod / "hse/scenes.txt"
    if out.resolve() != out or out.is_symlink() or out.parent.is_symlink():
        raise ValueError("refusing redirected scene output")
    if out.exists() and out.samefile(recipe):
        raise ValueError("keep the recipe outside hse/scenes.txt")
    output = compile_recipe(recipe.read_text(encoding="utf-8-sig"), game, mod, language)
    out.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".scenes-") as work:
        staging = Path(work) / out.name
        staging.write_bytes(output.encode("ascii"))
        staging.replace(out)
    return out


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("--game", type=Path, required=True)
    parser.add_argument("--mod", type=Path, required=True)
    parser.add_argument("--language", default="english", help="language for plain line captions")
    args = parser.parse_args()
    try:
        print("Wrote", build(args.recipe, args.game, args.mod, args.language))
    except (OSError, ValueError) as error:
        parser.error(str(error))
