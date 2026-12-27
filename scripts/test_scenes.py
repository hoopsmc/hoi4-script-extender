"""Check map overlays, scene timing and the playable example without starting the game."""
from pathlib import Path
import runpy
import struct
import tempfile
import unittest

HERE = Path(__file__).parent
SCENES = runpy.run_path(str(HERE / "scenes.py"))
EXAMPLE = HERE.parent / "examples/scenes"
RECIPE = (EXAMPLE / "scenes.txt").read_text(encoding="utf-8")
DEFS = "1;10;20;30;sea\n2;40;50;60;land\n3;70;80;90;land\n"


def bitmap(rows, top_down=False):
    width, height = len(rows[0]), len(rows)
    colours = {str(i): bytes((30*i, 30*i - 10, 30*i - 20)) for i in range(1, 4)}
    data = b"".join(b"".join(colours[c] for c in row) + bytes((-3*width) % 4)
                    for row in (rows if top_down else reversed(rows)))
    return (struct.pack("<2sIII", b"BM", 54 + len(data), 0, 54)
            + struct.pack("<IiiHH24x", 40, width, -height if top_down else height, 1, 24)
            + data)


class Recipes(unittest.TestCase):
    def test_contract(self):
        parse = SCENES["parse"]
        self.assertEqual(parse("\ufeff# train\n" + RECIPE)["outbreak"],
                         ([(("state", 64), "1.2", 4000), (("province", 11506), "1.6", 5000)], 3000))
        body = "scene s{}\n" + "state 1 0.5 .100\n"*63 + "province 1 3 0.101\nreturn 13.5990\nend\n"
        maximum = "scenes 1\n" + "".join(body.format(i) for i in range(32))
        self.assertEqual(len(parse(maximum)), 32)
        for bad in (maximum + body.format(32), maximum.replace("s1\n", "s0\n"),
                    maximum.replace("13.5990", "13.600"), maximum.replace("13.5990", "13.5991"),
                    maximum.replace("return 13.5990", "state 1 1 1\nreturn 1"),
                    maximum.replace("s0\n", "a"*33 + "\n"), maximum.replace("s0\n", "_s\n"),
                    maximum.replace("s0\n", "Bad\n"), maximum.replace(".100", ".099"),
                    maximum.replace("0.5", "0.499"), maximum.replace(" 3 ", " 3.1 "),
                    RECIPE.replace("1.2", "nan"), RECIPE.replace("return 3", ""),
                    RECIPE.replace("end", "return 2\nend"), RECIPE.replace("end", ""),
                    "scenes 1\nscene a\nreturn 1\nend", "scenes 1", ""):
            with self.subTest(recipe=bad[:65]), self.assertRaises(ValueError):
                parse(bad)

    def test_example(self):
        demo = EXAMPLE / "hse_outbreak"

        def read(path):
            return (demo / path).read_text(encoding="utf-8").strip()

        self.assertEqual(read("common/scripted_triggers/hse_feature_scene.txt"),
                         "hse_feature_scene = { hidden_trigger = { always = no } }")
        decision = read("common/decisions/hse_outbreak.txt")
        self.assertIn("is_ai = no hse_feature_scene = yes", decision)
        self.assertIn("set_country_flag = hse_scene_play_outbreak", decision)
        event = "country_event = { id = hse_outbreak.1 }"
        self.assertIn("else = { " + event + " }", decision)
        actions = read("common/on_actions/hse_outbreak.txt")
        for outcome in ("finished", "skipped"):
            self.assertIn(f"hse_on_scene_{outcome}_outbreak", actions)
        self.assertEqual(actions.count(event), 2)
        self.assertIn("id = hse_outbreak.1", read("events/hse_outbreak.txt"))
        self.assertEqual(read("hse/scenes.txt"), "scenes 1\nscene outbreak\n"
                         "at 3007 1568 1.2 4000 64\nat 2842 1495 1.6 5000 16\nreturn 3000\nend")


class Map(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.game, self.mod = root / "game", root / "mod"
        for folder in (self.game, self.mod):
            (folder / "map").mkdir(parents=True)
            (folder / "history/states").mkdir(parents=True)
        (self.game / "map/definition.csv").write_text(DEFS, encoding="utf-8-sig")
        (self.game / "map/provinces.bmp").write_bytes(bitmap(["1122221", "2233322", "2222222"]))
        (self.game / "history/states/base.txt").write_text(
            'state={id=64 name="id=#9" history={id=8} provinces={ 3 # 2\n }}')
        self.source = root / "recipe.txt"
        self.source.write_text(RECIPE.replace("11506", "1"), encoding="utf-8-sig")

    def build(self):
        return SCENES["build"](self.source, self.game, self.mod)

    def test_saved_target(self):
        folder = self.mod / "localisation/english"
        folder.mkdir(parents=True)
        (folder / "test_l_english.yml").write_text('l_english:\n my_caption:0 "Hé"\n',
                                                    encoding="utf-8-sig")
        self.source.write_text("scenes 1\nscene crossing\nflag first_stop 1.5 4\n"
                               "line 1 my_caption\nlook 3 flag first_stop dark\nreturn 2\nend")
        with self.assertWarnsRegex(UserWarning, "look is not timed"):
            result = self.build().read_text()
        self.assertEqual(result, "scenes 1\npoint 64 3 1\nscene crossing\nline 1000 48c3a9\nflag first_stop 1.5 4000\nreturn 2000\nend\n")

    def test_generated_captions_have_the_same_limits(self):
        body = "scenes 1\nscene ferry\nline 1 spoken\npath 16 1.3\nreturn 2\nend"
        def compile_with(words):
            return SCENES["compile_recipe"](body, self.game, self.mod, translations=words)
        self.assertIn("line 1000 48c3a9\npath 1.3 16000", compile_with({"spoken": "Hé"}))
        for value in ("[ROOT.GetName]", "a\nb", "x" * 145, "", None):
            with self.assertRaises(ValueError):
                compile_with({"spoken": value})

    def test_runtime_path_and_one_entity(self):
        start = "scenes 1\nscene flight\n"
        self.source.write_text(start + "follow 160 24\ncarry 123\npath 12\nreturn 3\nend\n")
        result = self.build().read_text()
        self.assertIn("grid 7 3", result)
        self.assertIn("point 64 3 1\nscene flight\nfollow 160 24\ncarry 123\npath 1 12000", result)
        self.source.write_text(start + "path 12 1.5\nreturn 3\nend")
        self.assertIn("path 1.5 12000", self.build().read_text())
        for bad in ("path 12 1.5\nstate 64 1.2 1", "follow 100 0\ncarry 0\npath 12",
                    "follow 100 5\npath 12 1.5", "path 12 1\nline 1 missing"):
            self.source.write_text(start + bad + "\nreturn 2\nend")
            with self.assertRaises(ValueError):
                self.build()

    def test_follow_indexes_the_actual_states_between_stops(self):
        body = "scenes 1\nscene flight\nfollow 160 24\nstate 64 1\nprovince 2 6\nreturn 2\nend\n"
        self.source.write_text(body)
        (self.mod / "history/states/new.txt").write_text("state={id=72 provinces={2}}")
        for top_down in (False, True):
            (self.mod / "map/provinces.bmp").write_bytes(bitmap(["1112233","2233322"], top_down))
            result = self.build().read_text()
            self.assertIn("grid 7 2\nrow 2:72 5:64 7:72\nrow 3:0 5:72 7:64\n", result)
            self.assertIn("scene flight\nfollow 160 24\nat ", result)
        for bad in (body.replace("160 24", "30 40"), body.replace("province 2 6\n", ""),
                    body.replace("state 64 1", "state 64 1 4")):
            with self.assertRaises(ValueError):
                SCENES["parse"](bad)
        (self.mod / "history/states/new.txt").write_text("state={id=72 provinces={2 3}}")
        with self.assertRaisesRegex(ValueError, "more than one state"):
            self.build()

    def test_map(self):
        self.assertEqual(self.build().read_bytes(), b"scenes 1\nscene outbreak\n"
                         b"at 3 1 1.2 4000 64\nat 0 2 1.6 5000\nreturn 3000\nend\n")
        # A top-down mod map. Sea swaps colours with province 3. Province 2 surrounds a hole.
        (self.mod / "map/provinces.bmp").write_bytes(
            bitmap(["3322233", "3321233", "3322233", "3311133"], top_down=True))
        (self.mod / "map/definition.csv").write_text(
            "1;70;80;90;sea\n2;40;50;60;land\n3;10;20;30;land\n")
        (self.mod / "history/states/custom.txt").write_text("state={provinces={2} id=64}")
        self.assertEqual(self.build().read_bytes(), b"scenes 1\nscene outbreak\n"
                         b"at 3 1 1.2 4000 64\nat 6 1 1.6 5000\nreturn 3000\nend\n")

    def test_missing_and_failed_rebuild(self):
        output = self.build()
        old = output.read_bytes()
        (self.mod / "descriptor.mod").write_text('replace_path="history/states"')
        with self.assertRaisesRegex(ValueError, "state 64"):
            self.build()
        (self.mod / "history/states/base.txt").write_text("state={id=64 provinces={4}}")
        with self.assertRaisesRegex(ValueError, "undefined province 4"):
            self.build()
        (self.mod / "history/states/base.txt").write_text("state={id=64 provinces={2}}")
        (self.mod / "map/provinces.bmp").write_bytes(bitmap(["111"]))
        with self.assertRaisesRegex(ValueError, "no pixels"):
            self.build()
        (self.mod / "map/provinces.bmp").write_bytes(bitmap(["112"])[:-1])
        with self.assertRaisesRegex(ValueError, "truncated"):
            self.build()
        self.assertEqual(output.read_bytes(), old)

    def test_output_protection(self):
        with self.assertRaisesRegex(ValueError, "outside"):
            SCENES["build"](self.source, self.game, self.game)
        self.source = self.build()
        with self.assertRaisesRegex(ValueError, "recipe"):
            self.build()


if __name__ == "__main__":
    unittest.main()
