"""Tiny byte fixtures. No game installation, linker or Windows APIs needed."""
from pathlib import Path
import struct
import tempfile
import unittest
from unittest.mock import patch

import crash


GAME, DLL, SP = 0x140000000, 0x180000000, 0x70000000
STAMP = 0x12345678


def image(base, stamp=STAMP):
    data = bytearray(0x800)

    def put(pos, fmt, *values):
        struct.pack_into("<" + fmt, data, pos, *values)

    put(0, "2s58xI", b"MZ", 0x80)
    put(0x80, "4sHHI8xH", b"PE\0\0", 0x8664, 1, stamp, 240)
    put(0x98, "H22xQ24xI", 0x20b, base, 0x2000)
    put(0x98 + 108, "I24xII", 16, 0x1100, 24)
    put(0x98 + 240, "8sIIII12xI", b".pdata", 0x600, 0x1000, 0x600, 0x200, 0x60000020)
    put(0x300, "6I", 0x1000, 0x1040, 0x1200, 0x1050, 0x1090, 0x1220)
    # First frame allocates 32 bytes. The next entry chains to a push.
    put(0x400, "6B", 1, 4, 1, 0, 4, 0x32)
    put(0x420, "8B3I", 33, 7, 2, 0, 7, 1, 4, 0, 0x1000, 0x1040, 0x1240)
    put(0x440, "6B", 1, 1, 1, 0, 1, 0x50)
    if base == DLL:
        put(0x500, "64s", b"HOI4 Script Extender 0.4.0, Windows x64 module")
    return data


def dump(pc=GAME+0x1010, caller=DLL+0x1090, dll=r"game\winmm.dll"):
    data = bytearray(0x900)

    def put(pos, fmt, *values):
        struct.pack_into("<" + fmt, data, pos, *values)

    streams = [(4, 220, 0x100), (6, 168, 0x200), (3, 52, 0x300),
               (5, 20, 0x340), (7, 56, 0x380)]
    put(0, "4sIIII", b"MDMP", 0xa793, len(streams), 32, 0)
    for i, entry in enumerate(streams):
        put(32 + 12*i, "III", *entry)
    put(0x100, "I", 2)
    for i, (name, base) in enumerate([(r"game\hoi4.exe", GAME), (dll, DLL)]):
        pos = 0x600 + i*128
        put(0x104 + 108*i, "QIIII", base, 0x2000, 0, STAMP, pos)
        raw = name.encode("utf-16le")
        put(pos, f"I{len(raw)}s", len(raw), raw)
    put(0x200, "I4xI12xQI4xQQ", 42, 0xc0000005, pc, 2, 1, 0x18)
    put(0x2a0, "II", 256, 0x400)
    # A null thread stack RVA leaves MemoryList as the only source.
    put(0x300, "II20xQII", 1, 42, SP, 256, 0)
    put(0x340, "IQII", 1, SP, 256, 0x800)
    put(0x380, "H", 9)
    put(0x430, "I", 0x100003)
    put(0x498, "Q", SP)
    put(0x4f8, "Q", pc)
    # Plausible but false addresses flank the real return slot.
    put(0x800, "Q24xQQ", DLL+0x1011, caller, DLL+0x1012)
    put(0x850, "Q", GAME+0x1020)
    return data


class Reader(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.folder = Path(temp.name)
        self.path = self.folder / "sample.dmp"
        (self.folder / "hoi4.exe").write_bytes(image(GAME))
        (self.folder / "winmm.dll").write_bytes(image(DLL))
        (self.folder / "exception.txt").write_text("Date/Time: 2026-07-01 00:00:03")
        steam = patch.object(crash, "steam_game", return_value=None)
        steam.start()
        self.addCleanup(steam.stop)

    def run_dump(self, data):
        self.path.write_bytes(data)
        return crash.report(self.path)

    def test_game_and_chained_extender_caller(self):
        (self.folder / "winmm.map").write_text(
            " Timestamp is 12345678\n 0001:00000050 _ZN5winmm4hour4tickE 0000000180001050 f\n")
        logs = self.folder / "logs"
        logs.mkdir()
        (logs / "error.log").write_text("[23:59:59] before\n[00:00:04] later")
        (logs / "hse.log").write_text("start: pid 42, build sample\nlast action")
        out = self.run_dump(dump())
        self.assertIn("writing 0x18", out)
        self.assertIn("in the game at hoi4.exe+0x1010", out)
        self.assertIn("winmm.dll+0x1090 (hour::tick)", out)
        self.assertIn("3. hoi4.exe+0x1020", out)
        self.assertIn("4s before", out)
        self.assertIn("time unknown | last action", out)
        self.assertNotIn("later", out)
        self.assertNotIn("Unwinding stopped", out)
        self.assertNotIn("0x1011", out)

    def test_fault_in_extender(self):
        out = self.run_dump(dump(DLL+0x1010, 0))
        self.assertIn("in the extender at winmm.dll+0x1010", out)
        self.assertIn("extender disabled", out)

    def test_loaded_only_and_system_copy(self):
        self.assertIn("loaded but does not appear", self.run_dump(dump(caller=0)))
        out = self.run_dump(dump(DLL+0x1010, 0, r"Windows\System32\winmm.dll"))
        self.assertIn("another module", out)
        self.assertIn("no game-local extender", out)

    def test_broken_stack_never_scans(self):
        out = self.run_dump(dump(caller=0xdead))
        self.assertIn("outside all recorded modules", out)
        self.assertNotIn("2. winmm", out)
        data = dump()
        struct.pack_into("<I", data, 0x34c, 16)
        self.assertIn("stack is broken", self.run_dump(data))

    def test_cut_dump(self):
        for size in (0, 64, 0x350, 0x8ff):
            with self.assertRaisesRegex(ValueError, "cut short"):
                self.run_dump(dump()[:size])

    def test_other_build_preserves_fault_only(self):
        (self.folder / "hoi4.exe").write_bytes(image(GAME, STAMP+1))
        out = self.run_dump(dump())
        self.assertIn("hoi4.exe+0x1010", out)
        self.assertIn("different build", out)
        self.assertNotIn("2. winmm", out)

    def test_partial_prologue_and_memory64(self):
        data = dump(pc=GAME+0x1002)
        struct.pack_into("<III", data, 32+3*12, 9, 32, 0x340)
        struct.pack_into("<4Q", data, 0x340, 1, 0x800, SP, 256)
        struct.pack_into("<Q", data, 0x800, 0)
        self.assertNotIn("2. winmm", self.run_dump(data))

    def test_driver(self):
        out = self.run_dump(dump(DLL+0x1010, 0, "nvwgf2umx.dll"))
        self.assertIn("a graphics driver", out)

    def test_unidentified_proxy(self):
        (self.folder / "winmm.dll").write_bytes(image(GAME))
        out = self.run_dump(dump(DLL+0x1010, 0))
        self.assertIn("possible extender", out)
        self.assertNotIn("extender disabled", out)

    def test_default_folder(self):
        root = self.folder / "Paradox Interactive/Hearts of Iron IV/crashes"
        for i in range(2):
            folder = root / str(i)
            folder.mkdir(parents=True)
            path = folder / "sample.dmp"
            path.write_bytes(dump())
            crash.os.utime(path, (100+i, 100+i))
        with patch.object(crash, "documents", return_value=self.folder), \
                patch.object(Path, "home", return_value=self.folder):
            self.assertEqual(crash.latest(), path)


if __name__ == "__main__":
    unittest.main()
