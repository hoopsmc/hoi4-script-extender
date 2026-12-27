"""Build the Talvyr Shoal demo from an installed map into a new local directory.

The repository contains no game map. The source files are only read. Do not
redistribute the generated map or use these IDs in another map without checking.
"""
import argparse
from collections import Counter, deque
import json
import math
from pathlib import Path
import re
import runpy
import struct
import tempfile

NAME = "hse_talvyr"
ROOT = Path(__file__).resolve().parent.parent
W, H = 5632, 2048
FIRST_STATE, FIRST_PROVINCE, REGION, SEA = 1082, 13414, 305, 1477
BOUNDS = 2431, 1244, 2502, 1289
ANCHOR = 2447, 1264
CENTRES = ((2447, 1264), (2465, 1270), (2485, 1265))
COUNTRY_CENTRES = ((2442, 1264), (2457, 1267), (2469, 1273), (2481, 1266), (2494, 1264))
COUNTRY_BOUNDS = 2428, 1244, 2507, 1289
NAMES = ("West Reach", "Long Ridge", "East Hook")
DEFAULT_GAME = Path(r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV")
NEIGHBOURS = ((-1, 0), (1, 0), (0, -1), (0, 1))


def need(ok, reason):
    if not ok:
        raise ValueError(reason)


def neighbours(p):
    x, z = p
    for dx, dz in NEIGHBOURS:
        yield x + dx, z + dz


def connected(pixels):
    left = set(pixels)
    if not left:
        return False
    todo = [left.pop()]
    while todo:
        for q in neighbours(todo.pop()):
            if q in left:
                left.remove(q)
                todo.append(q)
    return not left


def relief(n):
    """Integer world points in a low, west-to-east volcanic chain."""
    country = n == len(COUNTRY_CENTRES)
    centres = COUNTRY_CENTRES if country else CENTRES[:n]
    need(n > 0 and n == len(centres), "unknown number of demo stages")
    outline = set()
    lo, bottom, hi, top = COUNTRY_BOUNDS if country else BOUNDS
    for x in range(lo, hi):
        for z in range(bottom, top):
            u, v = x - ANCHOR[0], z - ANCHOR[1]
            # Three ridges joined by narrow headlands. Noise only roughens the coast.
            y = v - 1.8 * math.sin(u / 4.7) - 0.9 * math.cos(u / 2.8)
            rough = 0.10 * math.sin(0.98 * u + 0.49 * v) + 0.065 * math.cos(1.7 * v - u)
            bulges = ((u / 11.6) ** 2 + ((y - 0.28 * u) / 10.1) ** 2,
                      ((u - 18) / 14.6) ** 2 + ((y - 6 + 0.12 * (u - 18)) / 9.8) ** 2,
                      ((u - 37) / 11.6) ** 2 + ((y - 1.2 + 0.4 * (u - 37)) / 7.8) ** 2)
            if country:
                # The port is on the western headland. A narrow isthmus joins it
                # to the first reclaimable state, clear of the capital and docks.
                bulges = (((u + 5) / 10.1) ** 2 + ((y - 1 + .26 * (u + 5)) / 9.5) ** 2,
                          ((u - 10) / 9.3) ** 2 + ((y - 3 - .40 * (u - 10)) / 6.8) ** 2,
                          ((u - 22) / 9.8) ** 2 + ((y - 9 + .32 * (u - 22)) / 9.2) ** 2,
                          ((u - 34) / 10.3) ** 2 + ((y - 2 + .49 * (u - 34)) / 8.6) ** 2,
                          ((u - 47) / 8.2) ** 2 + ((y - 1 - .25 * (u - 47)) / 6.7) ** 2)
            ridge = max(1.0 - b for b in bulges[:n]) + rough
            if ridge > 0.0:
                outline.add((x, z))
    # Grow each stage from its centre along land. A simple X cut can create
    # disconnected tips on the far side of a bay.
    points = {p: i for i, p in enumerate(centres)}
    need(points.keys() <= outline, "centre in water")
    todo = deque(points)
    while todo:
        p = todo.popleft()
        for q in neighbours(p):
            if q in outline and q not in points:
                points[q] = points[p]
                todo.append(q)
    need(len(points) == len(outline), "outlying land without a stage")
    # Keep the narrow headland on the north shore with the adjoining ridge.
    if country:
        # A low neck of rock turns out into a point at the first state line.
        # Both adjoining states still have a continuous path to their centre.
        for x, z in points:
            if points[x, z] <= 1:
                edge = 2451 + round(2 * math.sin((z - 1263) * .65))
                points[x, z] = int(x >= edge)
    elif n > 1:
        for z in range(1276, 1280):
            points[2453, z] = 1
    # No isolated tips, disconnected states, lakes or diagonal four-way crossings.
    for i, point in enumerate(centres):
        part = {p for p, k in points.items() if k == i}
        need(points.get(point) == i and connected(part), "a demo stage is disconnected")
        if i:
            need(any(points.get(q) == i - 1 for p in part for q in neighbours(p)), "no land link")
    sea = {(x, z) for x in range(lo, hi) for z in range(bottom, top)} - points.keys()
    need(connected(sea), "island cuts the sea in two")
    for x, z in points:
        need(lo + 2 < x < hi - 3 and bottom + 2 < z < top - 3, "missing water margin")
    # Distance from the coast gives the native terrain a shallow, textured relief.
    # Each temporary shore slopes back to sea level on its own exposed side.
    depth = {p: 0 for p in points if any(q not in points or (country and points[q] > points[p])
                                         for q in neighbours(p))}
    todo = deque(depth)
    while todo:
        p = todo.popleft()
        for q in neighbours(p):
            if q in points and q not in depth:
                depth[q] = depth[p] + 1
                todo.append(q)
    return points, depth


def height(p, depth):
    if p not in depth:
        return 89
    x, z = p
    grain = math.sin(0.55 * x - 0.17 * z) + math.sin(0.89 * z + 0.29 * x)
    return 96 + min(12, round(depth[p] * (1.36 + 0.28 * grain)))


class Raster:
    """Bottom-up, uncompressed map grid. World Z starts at the southern edge."""
    def __init__(self, base, name, size, bits):
        self.name = name + ".bmp"
        self.data = bytearray((base / self.name).read_bytes())
        self.offset = struct.unpack_from("<I", self.data, 10)[0]
        w, h, planes, bpp, codec = struct.unpack_from("<iiHHI", self.data, 18)
        self.width, self.channels = w, bits // 8
        self.step = (w * self.channels + 3) & ~3
        need(self.data[:2] == b"BM" and (w, h) == size and (planes, bpp, codec) == (1, bits, 0)
             and self.offset + self.step * h <= len(self.data), "unsupported " + self.name)

    def pixel(self, p, new=None):
        x, z = p
        at = self.offset + z * self.step + x * self.channels
        if new is not None:
            need(len(new) == self.channels, "wrong channel count")
            self.data[at:at + self.channels] = bytes(new)
        return bytes(self.data[at:at + self.channels])

    def save(self, folder):
        (folder / self.name).write_bytes(self.data)


def add_lines(base, target, name, rows):
    data = (base / name).read_bytes()
    nl = b"\r\n" if b"\r\n" in data else b"\n"
    (target / name).write_bytes(data.rstrip(b"\r\n") + nl + nl.join(r.encode("ascii") for r in rows) + nl)


def provinces(base, target, points, count):
    definitions = (base / "definition.csv").read_bytes()
    rows = definitions.splitlines()
    fields = [r.split(b";") for r in rows if r.strip()]
    need(len(fields) == FIRST_PROVINCE and all(int(row[0]) == i for i, row in enumerate(fields))
         and fields[SEA][4] == b"sea", "the demo requires the original 1.20.3 province list")
    colours = {bytes(map(int, row[1:4][::-1])) for row in fields}
    water = bytes(map(int, fields[SEA][1:4][::-1]))
    grid = Raster(base, "provinces", (W, H), 24)
    fresh, records = [], []
    for i in range(count):
        bgr = next(bytes((203 - 33*i, 81 + i*25, r)) for r in range(51, 250)
                   if bytes((203 - 33*i, 81 + i*25, r)) not in colours)
        fresh.append(bgr)
        records.append(f"{FIRST_PROVINCE+i};{bgr[2]};{bgr[1]};{bgr[0]};land;true;plains;1")
    for point in points:
        need(grid.pixel(point) == water and all(grid.pixel(q) == water for q in neighbours(point)),
             "island crosses a sea border or existing land")
    for point, i in points.items():
        grid.pixel(point, fresh[i])
    grid.save(target)
    sea = fields[SEA]
    changed = sea.copy()
    changed[5] = b"true"
    old = b";".join(sea)
    need(definitions.count(old) == 1, "ambiguous sea definition")
    definitions = definitions.replace(old, b";".join(changed))
    nl = b"\r\n" if b"\r\n" in definitions else b"\n"
    (target / "definition.csv").write_bytes(definitions.rstrip(b"\r\n") + nl
                                            + nl.join(r.encode("ascii") for r in records) + nl)
    return grid, water


def terrain(base, target, depth):
    for name in ("heightmap", "rivers", "terrain"):
        grid = Raster(base, name, (W, H), 8)
        for (x, z), d in depth.items():
            if name == "heightmap":
                need(grid.pixel((x, z))[0] == 89, "unexpected water depth")
                value = height((x, z), depth)
            elif name == "rivers":
                value = 255
            else:
                value = 3 if d == 0 else (17 if d >= 6 else (0 if (x + 2*z) % 7 < 2 else 5))
            grid.pixel((x, z), (value,))
        grid.save(target)

    # The normal map is half resolution. Colour is BGRA, with no city lights.
    normals = Raster(base, "world_normal", (W//2, H//2), 24)
    name = "colormap_rgb_cityemissivemask_a.dds"
    tint = bytearray((base / "terrain" / name).read_bytes())
    need(tint[:4] == b"DDS " and struct.unpack_from("<III", tint, 12) == (H//2, W//2, 2*W)
         and struct.unpack_from("<IIIII", tint, 84) == (0, 32, 0xff0000, 0xff00, 0xff)
         and len(tint) == W*H + 128, "unknown colour map format")
    for x, z in {(x//2, z//2) for x, z in depth}:
        p = (2*x, 2*z)
        d = max(depth.get((p[0]+i, p[1]+j), 0) for i in (0, 1) for j in (0, 1))
        dx = (height((p[0]-1, p[1]), depth) - height((p[0]+1, p[1]), depth)) * 0.05
        dz = (height((p[0], p[1]-1), depth) - height((p[0], p[1]+1), depth)) * 0.05
        k = 127 / math.sqrt(1 + dx*dx + dz*dz)
        normals.pixel((x, z), (round(128+k), round(128+k*dz), round(128+k*dx)))
        at = 128 + 4*((H//2 - 1 - z)*(W//2) + x)
        tone = round(6*math.sin(0.65*x + z) + 4*math.cos(1.7*x - z))
        rgb = (187, 172, 125) if d == 0 else (115+tone, 134+tone, 83+tone)
        tint[at:at+4] = bytes((*rgb[::-1], 0))
    normals.save(target)
    (target / "terrain").mkdir()
    (target / "terrain" / name).write_bytes(tint)

def positions(base, target, points, depth, grid, water, n):
    """Placement records are potential positions, never built levels."""
    buildings, stacks = [], []
    types = {
        "arms_factory": 6, "industrial_complex": 6, "air_base": 1, "naval_base_spawn": 1,
        "bunker": 1, "coastal_bunker": 1, "dockyard": 1, "anti_air_building": 3,
        "nuclear_reactor_spawn": 1, "rocket_site_spawn": 1, "synthetic_refinery": 1,
        "radar_station": 1, "fuel_silo": 1, "floating_harbor": 1, "supply_node": 1,
        "special_project_facility_spawn": 1, "stronghold_network": 1, "naval_supply_hub": 1,
        "naval_headquarters": 1,
    }
    centres = COUNTRY_CENTRES if n == len(COUNTRY_CENTRES) else CENTRES[:n]
    for i, centre in enumerate(centres):
        province = FIRST_PROVINCE + i
        cells = sorted((p for p in points if points[p] == i), key=lambda p: (-depth[p], p))
        shore = next(p for p in cells if (p[0], p[1]-1) not in points and p[0] == centre[0])
        j = 0
        for kind, copies in types.items():
            for _ in range(copies):
                marine = kind in ("naval_base_spawn", "floating_harbor")
                x, z = shore if marine else cells[j]
                if kind == "floating_harbor":
                    z -= 1
                    need(grid.pixel((x, z)) == water, "floating harbour is not offshore")
                y = 9.5 if marine else height((x, z), depth) / 10
                dest = SEA if kind == "naval_base_spawn" else province if kind == "floating_harbor" else 0
                buildings.append(f"{FIRST_STATE+i};{kind};{x:.2f};{y:.2f};{z:.2f};0.00;{dest}")
                j += 1
        for j, k in enumerate((0, 1, 2, 3, 4, 9, 10, 19, 20, 21, 22, 23, 24, 25, 38)):
            x, z = shore if k in (19, 20) else cells[3*j]
            y = 9.5 if k in (19, 20) else height((x, z), depth) / 10
            stacks.append(f"{province};{k};{x:.2f};{y:.2f};{z:.2f};0.00;0.45")
    add_lines(base, target, "buildings.txt", buildings)
    add_lines(base, target, "weatherpositions.txt", [f"{REGION};{ANCHOR[0]};10.0;{ANCHOR[1]};small"])

    # Keep sea unit positions off the new land. All other records stay byte-for-byte.
    records = (base / "unitstacks.txt").read_bytes().splitlines(keepends=True)
    lo, bottom, hi, top = COUNTRY_BOUNDS if n == len(COUNTRY_CENTRES) else BOUNDS
    candidates = [(x, z) for x in range(lo, hi) for z in range(bottom, top)
                  if grid.pixel((x, z)) == water and not any(q in points for q in neighbours((x, z)))]
    for i, line in enumerate(records):
        if not line.startswith((b"1477;", b"8453;")):
            continue
        row = line.split(b";")
        x, z = float(row[2]), float(row[4])
        if (int(x), int(z)) in points:
            # For an adjacent sea province use its own unambiguous offshore position.
            if int(row[0]) == SEA:
                x, z = min(candidates, key=lambda p: (p[0]-x)**2 + (p[1]-z)**2)
                candidates.remove((x, z))
            else:
                source = next(r for r in records if r.startswith(row[0] + b";0;"))
                x, z = (float(source.split(b";")[k]) for k in (2, 4))
                need((int(x), int(z)) not in points, "sea unit centre on land")
            row[2], row[4] = f"{x:.2f}".encode(), f"{z:.2f}".encode()
            records[i] = b";".join(row)
    data = b"".join(records).rstrip(b"\r\n") + b"\n"
    (target / "unitstacks.txt").write_bytes(data + ("\n".join(stacks) + "\n").encode("ascii"))


def put(root, path, text, bom=False):
    file = root / path
    file.parent.mkdir(parents=True, exist_ok=True)
    with file.open("x", encoding="utf-8-sig" if bom else "utf-8", newline="\n") as out:
        out.write(text.rstrip() + "\n")


def states(target, n):
    names = ['l_english:', f' STRATEGICREGION_{REGION}:0 "Talvyr Shoal"']
    for i in range(n):
        state = FIRST_STATE + i
        names.append(f' STATE_{state}:0 "Talvyr {NAMES[i]}"')
        put(target, f"history/states/{state}-Talvyr-{i+1}.txt", f"""
state = {{
    id = {state}
    name = "STATE_{state}"
    manpower = 0
    state_category = wasteland
    impassable = yes
    history = {{
        owner = POR
        add_core_of = POR
    }}
    provinces = {{ {FIRST_PROVINCE+i} }}
    local_supplies = 0
}}""".lstrip())
    put(target, "localisation/english/hse_talvyr_l_english.yml", "\n".join(names), bom=True)


def region(target, n):
    months = (30, 27, 30, 29, 30, 29, 30, 30, 29, 30, 29, 30)
    weather = "\n".join(f"""        period = {{
            between = {{ 0.{m} {last}.{m} }}
            temperature = {{ 12 23 }}
            no_phenomenon = 0.8
            rain_light = 0.2
        }}""" for m, last in enumerate(months))
    provinces = " ".join(str(FIRST_PROVINCE + i) for i in range(n))
    put(target, f"map/strategicregions/{REGION}-Talvyr.txt", f"""
strategic_region = {{
    id = {REGION}
    name = "STRATEGICREGION_{REGION}"
    provinces = {{ {provinces} }}
    weather = {{
{weather}
    }}
}}""".lstrip())


def add_demo_script(mod):
    demo = ROOT / "examples/talvyr"
    recipe = json.loads((demo / "land.json").read_text(encoding="utf-8"))
    land = runpy.run_path(str(ROOT / "scripts/land.py"))
    land["emit"](mod, land["files"](recipe))
    for path, dest in (
        ("category.txt", "common/decisions/categories/hse_talvyr.txt"),
        ("decisions.txt", "common/decisions/hse_talvyr.txt"),
        ("events.txt", "events/hse_talvyr.txt"),
        ("english.yml", "localisation/english/hse_talvyr_choices_l_english.yml"),
    ):
        put(mod, dest, (demo / path).read_text(encoding="utf-8-sig"), bom=path.endswith(".yml"))


def country_recipe(tag):
    recipe = json.loads((ROOT / "examples/talvyr/country.json").read_text(encoding="utf-8"))
    row, = recipe["islands"]
    row["owner"] = tag
    need(row["states"] == list(range(FIRST_STATE+1, FIRST_STATE+len(COUNTRY_CENTRES)))
         and row["anchor"] == list(COUNTRY_CENTRES[1]) and row["name"] == "talvyr"
         and row["bounds"] == list(COUNTRY_BOUNDS) and row["permanent"] is True, "country recipe mismatch")
    return recipe


def prepare(game, out, *, probe=False, country=None, name="Talvyr"):
    game, out = Path(game).resolve(), Path(out).absolute()
    if out.exists() or out.is_symlink() or game == out.resolve() or game in out.resolve().parents:
        raise ValueError("use a new output directory outside the game")
    base = game / "map"
    for folder, expected in ((game/"history/states", FIRST_STATE), (base/"strategicregions", REGION)):
        ids = [int(m[1]) for f in folder.glob("*.txt") if (m := re.match(r"(\d+)", f.name))]
        need(ids and max(ids) == expected - 1, "unexpected state or region list")
    if country is not None:
        need(not probe and re.fullmatch(r"[A-Z]{3}", country), "use a new three-letter tag")
        for tags in (game / "common/country_tags").glob("*.txt"):
            need(not re.search(rb"(?im)^\s*" + country.encode() + rb"\s*=", tags.read_bytes()),
                 "country tag already in use")
        need(re.fullmatch(r"[A-Za-z][A-Za-z '-]{0,40}", name), "use a short country name")
    n = len(COUNTRY_CENTRES) if country else (1 if probe else len(CENTRES))
    points, depth = relief(n)
    out.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out.parent, prefix=".talvyr-") as temp:
        staging = Path(temp) / "bundle"
        mod = staging / NAME
        target = mod / "map"
        target.mkdir(parents=True)
        grid, water = provinces(base, target, points, n)
        terrain(base, target, depth)
        positions(base, target, points, depth, grid, water, n)
        region(mod, n)
        if country:
            land = runpy.run_path(str(ROOT / "scripts/land.py"))
            land["emit"](mod, land["files"](country_recipe(country)))
            runpy.run_path(str(ROOT / "scripts/talvyr_country.py"))["emit"](mod, country, name)
        else:
            states(mod, n)
        title = name if country else "Talvyr Shoal"
        descriptor = (f'name="{title}"\n' 'version="1.0"\ntags={ "Map" }\n'
                      'supported_version="1.20.*"\n')
        put(mod, "descriptor.mod", descriptor)
        put(staging, NAME + ".mod", descriptor + f'path="mod/{NAME}"')
        if probe:
            numbers = (*BOUNDS, *ANCHOR, FIRST_STATE)
            put(mod, "hse/land.txt", "land 1\nisland talvyr " + " ".join(map(str, numbers)) +
                "\nquiet " + " ".join(map(str, BOUNDS)))
            for trigger in ("hse_present", "hse_feature_map", "hse_feature_ground", "hse_feature_land"):
                put(mod, f"common/scripted_triggers/{trigger}.txt",
                    f"{trigger} = {{ hidden_trigger = {{ always = no }} }}")
        elif not country:
            add_demo_script(mod)
        staging.rename(out)
    return dict(sorted(Counter(i+1 for i in points.values()).items()))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--game", type=Path, default=DEFAULT_GAME)
    parser.add_argument("--out", type=Path, required=True, help="a new folder, never the game or an existing mod")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--probe", action="store_true", help="prepare a single stage for manual flag checks")
    mode.add_argument("--country", metavar="TAG", help="create a playable capital with four outer states")
    parser.add_argument("--name", default="Talvyr", help="display name for the new country")
    args = parser.parse_args()
    print("Land pixels by state", prepare(args.game, args.out, probe=args.probe, country=args.country, name=args.name))


if __name__ == "__main__":
    main()
