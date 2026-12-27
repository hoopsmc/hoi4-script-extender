"""Exercise the actual country effects with the land script stand-in."""
import importlib.util
import json
from pathlib import Path
import runpy
import struct
import tempfile
import unittest


HERE = Path(__file__).parent
emit = runpy.run_path(str(HERE / "talvyr_country.py"))["emit"]
# Use an isolated copy so the three-state example keeps its own fixtures.
spec = importlib.util.spec_from_file_location("country_land", HERE / "test_land.py")
land = importlib.util.module_from_spec(spec)
spec.loader.exec_module(land)
land.RECIPE = json.loads((land.DEMO / "country.json").read_text(encoding="utf-8"))
land.STATES = list(map(str, land.RECIPE["islands"][0]["states"]))
get = land.get


class Country(land.Session):
    def __init__(self, mod, auto_reward):
        super().__init__()
        self.auto_reward = auto_reward
        self.done = set()
        for state in land.STATES:
            self.data[state].update(is_owned_by="TLV", is_fully_controlled_by="TLV")

        def read(path):
            return land.parse((mod / path).read_text(encoding="utf-8"))

        tree = get(read("common/national_focus/talvyr.txt"), "focus_tree")
        self.focuses = {get(v, "id"): v for k, _, v in tree if k == "focus"}
        self.events = {get(v, "id"): get(v, "immediate")
                       for k, _, v in read("events/talvyr.txt") if k == "country_event"}
        self.blocks["talvyr_retreat"] = get(read("common/scripted_effects/talvyr_retreat.txt"),
                                             "talvyr_retreat")
        self.decision = get(get(read("common/decisions/talvyr.txt"), "talvyr_coast"), "talvyr_setback")
        self.on("on_startup")

    def condition(self, key, op, val, scope):
        if key == "tag":
            return val == "TLV"
        if key == "has_completed_focus":
            return val in self.done
        return super().condition(key, op, val, scope)

    def apply(self, block, scope=None):
        if block and block[0][0] == "complete_national_focus":
            focus = block[0][2]
            self.done.add(focus)
            if self.auto_reward:
                self.apply(get(self.focuses[focus], "completion_reward"))
            block = block[1:]
        if block and block[0][0] == "uncomplete_national_focus":
            self.done.remove(get(block[0][2], "focus"))
            block = block[1:]
        super().apply(block, scope)


class Talvyr(unittest.TestCase):
    def test_four_focuses_blocked_setback_and_recovery(self):
        with tempfile.TemporaryDirectory() as tmp:
            emit(Path(tmp), "TLV", "Talvyr")
            for auto_reward in (True, False):
                game = Country(Path(tmp), auto_reward)
                self.assertFalse(game.check(get(game.decision, "available"), None))
                for n in range(1, 5):
                    focus = game.focuses[f"talvyr_raise_{n}"]
                    if n > 1:
                        self.assertEqual(get(get(focus, "prerequisite"), "focus"), f"talvyr_raise_{n-1}")
                    self.assertTrue(game.check(get(focus, "available"), None))
                    game.apply(game.events["talvyr.1"])
                    self.assertEqual(game.data[land.NUMBER], n)
                game.data["1086"]["divisions"] = 1
                game.apply(get(game.decision, "complete_effect"))
                self.assertEqual(game.data[land.NUMBER], 4)
                self.assertEqual(len(game.done), 4)
                game.data["1086"]["divisions"] = 0
                game.apply(get(game.decision, "complete_effect"))
                self.assertTrue(game.check(get(focus, "available"), None))
                self.assertNotIn("talvyr_raise_4", game.done)
                game.apply(game.events["talvyr.1"])
                for n in reversed(range(4)):
                    game.apply(game.events["talvyr.2"])
                    self.assertEqual(game.data[land.NUMBER], n)
                    self.assertEqual(game.done, {f"talvyr_raise_{i+1}" for i in range(n)})

    def test_custom_identity_and_capital_only_port(self):
        with tempfile.TemporaryDirectory() as tmp:
            mod = Path(tmp)
            emit(mod, "T2V", "Veyra")
            loc = (mod / "localisation/english/talvyr_l_english.yml").read_text(encoding="utf-8")
            self.assertTrue(loc.startswith("\ufeffl_english:"))
            self.assertIn('T2V:0 "Veyra"', loc)
            self.assertIn('STRATEGICREGION_305:0 "Veyra Sound"', loc)
            for i in range(5):
                text = (mod / f"history/states/{1082+i} - Talvyr.txt").read_text()
                self.assertIn("owner = T2V", text)
                self.assertIn(f"provinces = {{ {13414+i} }}", text)
                self.assertEqual("naval_base" in text, i == 0)
                self.assertEqual("impassable = yes" in text, i > 0)
            sizes = {struct.unpack_from("<HH", f.read_bytes(), 12)
                     for f in (mod / "gfx/flags").rglob("T2V.tga")}
            self.assertEqual(sizes, {(82, 52), (41, 26), (10, 7)})


if __name__ == "__main__":
    unittest.main()
