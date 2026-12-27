import struct
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
try:
    import water
finally:
    sys.path.pop(0)


def bmp(path, bits, rows):
    """rows of bytes from the top, written bottom up as the game's files are."""
    width = len(rows[0]) * 8 // bits
    pad = b"\0" * (-len(rows[0]) % 4)
    data = b"".join(row + pad for row in reversed(rows))
    palette = b"\0" * 1024 if bits == 8 else b""
    start = 54 + len(palette)
    head = struct.pack("<2sI4xIIiiHHIIiiII", b"BM", start + len(data), start, 40, width, len(rows),
                       1, bits, 0, len(data), 0, 0, 0, 0)
    path.write_bytes(head + palette + data)


class Water(unittest.TestCase):
    def test_a_river_is_followed_from_the_south_with_both_banks(self):
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            # 24 rows of 16 pixels. West bank 1 2 3, east bank 4 5 6, from north to south.
            ids = [[(1 if x < 8 else 4) + y // 8 for x in range(16)] for y in range(24)]
            bmp(folder / "provinces.bmp", 24, [b"".join(bytes((i, 0, 0)) for i in row) for row in ids])
            rivers = [bytes(3 if x == 7 else 255 for x in range(16)) for _ in range(24)]
            bmp(folder / "rivers.bmp", 8, rivers)
            (folder / "definition.csv").write_text(
                "0;0;0;0;land\n" + "".join(f"{i};0;0;{i};land\n" for i in range(1, 7)))
            text = water.compile_("water 1\nriver r 3 to 1\nprovinces p 9 8 7\nmouth r 99\n", folder)
            places = {}
            for line in text.splitlines()[1:]:
                _, name, *pairs = line.split()
                places.update({(name, int(p)): int(at) for p, at in (w.split("@") for w in pairs)})
            r = {p: at for (name, p), at in places.items() if name == "r"}
            self.assertEqual(set(r), {1, 2, 3, 4, 5, 6, 99})
            self.assertEqual((r[3], r[6]), (0, 0))
            self.assertTrue(r[3] < r[2] < r[1] < r[99] == 1000)
            self.assertEqual([places["p", i] for i in (9, 8, 7)], [0, 500, 1000])

    def test_a_side_river_turns_from_its_own_source(self):
        """It reaches the main river, it is never entered from there against the current."""
        with tempfile.TemporaryDirectory() as work:
            folder = Path(work)
            # As above, and a side river along row 12 whose source lies in province 7 in the east.
            ids = [[7 if x > 11 and 8 <= y < 16 else (1 if x < 8 else 4) + y // 8 for x in range(16)]
                   for y in range(24)]
            bmp(folder / "provinces.bmp", 24, [b"".join(bytes((i, 0, 0)) for i in row) for row in ids])
            rivers = [bytes(3 if x == 7 or (y == 12 and x > 7) else 255 for x in range(16)) for y in range(24)]
            bmp(folder / "rivers.bmp", 8, rivers)
            (folder / "definition.csv").write_text(
                "0;0;0;0;land\n" + "".join(f"{i};0;0;{i};land\n" for i in range(1, 8)))
            text = water.compile_("water 1\nriver r 3 to 1\nriver r 7 to 1\n", folder)
            r = {int(p): int(at) for line in text.splitlines()[1:]
                 for p, at in (w.split("@") for w in line.split()[2:])}
            self.assertEqual(r[3], 0)
            self.assertTrue(r[3] < r[7] < r[2] < r[1])

    def test_a_broken_recipe_is_refused(self):
        for bad in ("", "water 2", "water 1", "water 1\nriver a 1 2 3", "water 1\nprovinces A 1",
                    "water 1\nmouth a 0"):
            with self.assertRaises(ValueError, msg=bad):
                water.compile_(bad)


if __name__ == "__main__":
    unittest.main()
