"""Turns a recipe of rivers and waters into hse/water.txt, which the extender reads.

water 1
river nile 1234 to 5678      # a province at the source and one at the mouth: every province on the way
mouth nile 901 902           # sea or lake provinces that turn when the front arrives
provinces lake 11 12 13      # any provinces, in the order in which the colour reaches them
"""
import argparse
from collections import deque
from pathlib import Path
import re
import struct

FEATURE = "hse_feature_water"
RIVER_LAST = 11  # rivers.bmp: indices 0 to 11 are river pixels, higher ones are land and sea
BANK = 2  # pixels on each side. The colours of the provinces have half the map's size.


class Picture:
    """An uncompressed BMP of 8 or 24 bits, without any library."""

    def __init__(self, path):
        data = Path(path).read_bytes()
        if data[:2] != b"BM":
            raise ValueError(f"{path}: not a BMP")
        start, header = struct.unpack_from("<I4xI", data, 10)[0], struct.unpack_from("<I", data, 14)[0]
        self.width, height = struct.unpack_from("<ii", data, 18)
        bits, packed = struct.unpack_from("<HI", data, 28)
        if header < 40 or bits not in (8, 24) or packed:
            raise ValueError(f"{path}: expected an uncompressed BMP of 8 or 24 bits")
        self.height, self.bytes, self.bottom_up = abs(height), bits // 8, height > 0
        self.stride = (self.width * self.bytes + 3) & ~3
        self.data, self.start = data, start

    def row(self, y):
        """The bytes of row y, counted from the top."""
        line = self.height - 1 - y if self.bottom_up else y
        at = self.start + line * self.stride
        return self.data[at:at + self.width * self.bytes]


class Map:
    def __init__(self, folder):
        folder = Path(folder)
        self.provinces = Picture(folder / "provinces.bmp")
        self.rivers = Picture(folder / "rivers.bmp")
        if (self.provinces.width, self.provinces.height) != (self.rivers.width, self.rivers.height):
            raise ValueError("provinces.bmp and rivers.bmp differ in size")
        self.ids, self.sea = {}, set()
        for line in (folder / "definition.csv").read_text("utf-8-sig", errors="replace").splitlines():
            words = line.split(";")
            if len(words) > 4 and words[0].isdigit():
                r, g, b = map(int, words[1:4])
                self.ids[bytes((b, g, r))] = int(words[0])
                if words[4] == "sea":
                    self.sea.add(int(words[0]))
        river = bytes(range(RIVER_LAST + 1))
        self.pixels = set()
        for y in range(self.rivers.height):
            row = self.rivers.row(y)
            self.pixels.update((m.start(), y) for m in re.finditer(b"[" + re.escape(river) + b"]", row))
        self._rows = {}

    def province(self, x, y):
        row = self._rows.get(y)
        if row is None:
            row = self._rows[y] = self.provinces.row(y)
        return self.ids.get(row[3 * x:3 * x + 3], 0)

    def around(self, x, y, radius=BANK):
        """The provinces on and beside a pixel."""
        return {
            self.province(i, j)
            for j in range(max(y - radius, 0), min(y + radius + 1, self.provinces.height))
            for i in range(max(x - radius, 0), min(x + radius + 1, self.provinces.width))
        } - {0}

    def search(self, starts):
        """Distance in river pixels from the starts, and the pixel before each one."""
        distance = {p: 0 for p in starts}
        before = {}
        queue = deque(starts)
        while queue:
            x, y = here = queue.popleft()
            for next_ in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1)):
                if next_ in self.pixels and next_ not in distance:
                    distance[next_] = distance[here] + 1
                    before[next_] = here
                    queue.append(next_)
        return distance, before

    def is_end(self, x, y):
        return sum(p in self.pixels for p in ((x + 1, y), (x - 1, y), (x, y + 1), (x, y - 1))) == 1

    def touching(self, province):
        found = sorted(p for p in self.pixels if province in self.around(*p))
        if not found:
            raise ValueError(f"no river at province {province}")
        return found

    def river(self, legs):
        """legs: (source province, mouth province).
        Returns {province: place along the river} and the length of the longest way.
        A place counts back from the sea, so a side river runs with the current into the main one."""
        river, seaward = set(), []
        for source, mouth in legs:
            to_mouth, _ = self.search(self.touching(mouth))
            starts = [p for p in self.touching(source) if p in to_mouth]
            if not starts:
                raise ValueError(f"the river does not lead from province {source} to {mouth}")
            # The farthest pixel on each side, so that the first and the last stretch are in.
            start = max(starts, key=lambda p: (to_mouth[p], p))
            from_source, before = self.search([start])
            ends = [p for p in self.touching(mouth) if p in from_source]
            path = set()
            # The farthest pixel at the mouth, and every other river end there: a delta has several.
            for here in [max(ends, key=lambda p: (from_source[p], p))] + [p for p in ends if self.is_end(*p)]:
                seaward.append(here)
                while here not in path:
                    path.add(here)
                    here = before.get(here, here)
            river |= path
            if start not in self.search(seaward[:1])[0]:
                raise ValueError(f"province {source} is not on the river of the first line")
        to_sea, _ = self.search(seaward)
        length = max(max(to_sea[pixel] for pixel in river), 1)
        places = {}
        for pixel in river:
            place = length - to_sea[pixel]
            # A sea province is large: it turns only when the recipe says mouth.
            for province in self.around(*pixel) - self.sea:
                places[province] = min(places.get(province, place), place)
        return places, length


def read(recipe):
    """{name: {"river": [(source, mouth)], "mouth": [ids], "provinces": [ids]}}"""
    sets, header = {}, False
    for number, raw in enumerate(recipe.splitlines(), 1):
        def require(condition, message):
            if not condition:
                raise ValueError(f"line {number}: {message}")

        words = raw.partition("#")[0].split()
        if not words:
            continue
        if not header:
            require(words == ["water", "1"], "expected water 1")
            header = True
            continue
        require(len(words) >= 3 and words[0] in ("river", "mouth", "provinces"),
                "expected river, mouth or provinces, a name and numbers")
        kind, name, *numbers = words
        require(re.fullmatch(r"[a-z0-9_]{1,32}", name), "a name has a to z, 0 to 9 and _")
        if kind == "river":
            require(len(numbers) == 3 and numbers[1] == "to", "expected river NAME SOURCE to MOUTH")
            numbers = [numbers[0], numbers[2]]
        require(all(re.fullmatch("[1-9][0-9]{0,4}", n) for n in numbers), "use province numbers")
        ids = [int(n) for n in numbers]
        entry = sets.setdefault(name, {"river": [], "mouth": [], "provinces": []})
        entry[kind] += [tuple(ids)] if kind == "river" else ids
    if not sets:
        raise ValueError("expected water 1 and at least one set")
    return sets


def compile_(recipe, folder=None):
    """The text of hse/water.txt."""
    sets = read(recipe)
    world = None
    lines = ["water 1"]
    for name, entry in sets.items():
        places = {}
        if entry["river"]:
            if folder is None:
                raise ValueError("a river needs --map")
            world = world or Map(folder)
            along, length = world.river(entry["river"])
            places = {p: round(1000 * d / length) for p, d in along.items()}
        for i, province in enumerate(entry["provinces"]):
            places[province] = round(1000 * i / max(len(entry["provinces"]) - 1, 1))
        for province in entry["mouth"]:
            places[province] = 1000
        ordered = sorted(places.items(), key=lambda item: (item[1], item[0]))
        for first in range(0, len(ordered), 20):
            lines.append(f"set {name} " + " ".join(f"{p}@{at}" for p, at in ordered[first:first + 20]))
    return "\n".join(lines) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("recipe", type=Path)
    parser.add_argument("--map", type=Path, help="the map folder with provinces.bmp, rivers.bmp and definition.csv")
    parser.add_argument("--mod", type=Path, required=True, help="the mod folder that gets the two files")
    args = parser.parse_args()
    try:
        text = compile_(args.recipe.read_text("utf-8-sig"), args.map)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    stub = f"{FEATURE} = {{ hidden_trigger = {{ always = no }} }}\n"
    for name, content in (("hse/water.txt", text), (f"common/scripted_triggers/{FEATURE}.txt", stub)):
        path = args.mod / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content, "utf-8", newline="\n")
        print(f"Wrote {path}")


if __name__ == "__main__":
    main()
