"""Exercise generated scripts with a small flag and event interpreter, offline."""
import json
from pathlib import Path
import runpy
import tempfile
import unittest

HERE = Path(__file__).parent
WAVES = runpy.run_path(str(HERE / "waves.py"))
SYNTAX = runpy.run_path(str(HERE / "test_land.py"))
parse, get = SYNTAX["parse"], SYNTAX["get"]
EXAMPLE = (HERE.parent / "examples/waves/waves.txt").read_text(encoding="utf-8")
BELLS = "hse_ground_wave_gold_0_1_0_bells"
STATES = ["65", "64", "66"]


class Game:
    def __init__(self, recipe=EXAMPLE):
        self.effects = {}
        self.enabled = False
        self.data = {"flags": {}, "lights": {s: {} for s in STATES}, "queue": []}
        for path, text in WAVES["files"](recipe).items():
            tree = parse(text)
            if path.startswith("events/"):
                event = get(tree, "country_event")
                self.event = get(event, "id")
                assert self.event == get(tree, "add_namespace") + ".1"
                assert get(event, "hidden") == get(event, "is_triggered_only") == "yes"
                self.tick = get(event, "immediate")
            elif path.startswith("common/scripted_effects/"):
                self.effects.update({k: v for k, _, v in tree})
            else:
                stub = get(tree, Path(path).stem)
                assert get(get(stub, "hidden_trigger"), "always") == "no"

    def test(self, key, value, state):
        if key in (WAVES["FEATURE"], WAVES["SPREAD"]):
            return self.enabled == (value == "yes")
        if key == "has_global_flag":
            return value in self.data["flags"]
        if key == "has_state_flag":
            return value in self.data["lights"][state]
        if key == "NOT":
            return not any(self.test(k, v, state) for k, _, v in value)
        if key in STATES:
            return all(self.test(k, v, key) for k, _, v in value)
        raise ValueError(key)

    def apply(self, tree, state=None):
        taken = False
        for key, op, value in tree:
            assert op == "="
            if key in ("if", "else_if", "else"):
                if key == "if":
                    taken = False
                if not taken and (key == "else" or all(
                        self.test(k, v, state) for k, _, v in get(value, "limit"))):
                    self.apply([e for e in value if e[0] != "limit"], state)
                    taken = True
            elif key in STATES:
                self.apply(value, key)
            elif key == "set_global_flag":
                self.data["flags"][value] = True
            elif key == "clr_global_flag":
                self.data["flags"].pop(value, None)
            elif key == "set_state_flag":
                self.data["lights"][state][get(value, "flag")] = int(get(value, "value"))
            elif key == "clr_state_flag":
                self.data["lights"][state].pop(value, None)
            elif key == "country_event":
                self.data["queue"].append([get(value, "id"), int(get(value, "hours"))])
            elif key in self.effects and value == "yes":
                self.apply(self.effects[key])
            else:
                raise ValueError(key)

    def fire(self):
        assert self.data["queue"] == [[self.event, 2]]
        self.data["queue"].pop()
        self.apply(self.tick)


class Waves(unittest.TestCase):
    def test_spread_saves_one_start_time_and_leaves_no_timer(self):
        game = Game((HERE.parent / "examples/waves/spread.txt").read_text(encoding="utf-8"))
        start = game.effects["hse_spread_dawn_start"]
        stop = game.effects["hse_spread_dawn_stop"]
        game.apply(start)
        self.assertFalse(game.data["flags"] or any(game.data["lights"].values()))
        game.enabled = True
        game.data["lights"]["64"]["existing"] = 20
        game.apply(start)
        game.data = json.loads(json.dumps(game.data))
        for i, state in enumerate(STATES):
            self.assertEqual(game.data["lights"][state][f"hse_ground_spread_green_48_{i}_dawn"], 80)
        game.data["lights"]["64"]["hse_ground_spread_green_48_1_dawn"] = 60
        game.apply(start)
        self.assertEqual(game.data["lights"]["64"]["hse_ground_spread_green_48_1_dawn"], 60)
        game.enabled = False
        game.apply(stop)
        self.assertEqual(game.data, {"flags": {}, "lights": {"65": {}, "64": {"existing": 20}, "66": {}},
                                     "queue": []})
        for bad in ("days 31", "hours 1", "ms 250", "hours 721"):
            with self.assertRaises(ValueError):
                WAVES["files"](f"waves 1\nspread dawn green 80 {bad} 65 64 66")

    def test_saved_route_stop_restart_and_overlap(self):
        game = Game()
        start = game.effects["hse_wave_bells_start"]
        stop = game.effects["hse_wave_bells_stop"]
        game.apply(start)
        self.assertFalse(game.data["flags"] or game.data["queue"])
        game.enabled = True
        game.data["lights"]["65"]["existing"] = 20
        game.apply(game.effects["hse_wave_beacon_start"])
        before = {s: {f"hse_ground_wave_green_750_3_{i}_beacon": 60} for i, s in enumerate(STATES)}
        before["65"]["existing"] = 20
        self.assertEqual(game.data["lights"], before)
        game.apply(start)
        game.apply(stop)
        game.apply(start)
        for state in STATES + STATES[:1]:
            game.apply(start)
            self.assertIn("hse_wave_bells", game.data["flags"])
            self.assertEqual(game.data["lights"], {**before, state: {**before[state], BELLS: 70}})
            game.data = json.loads(json.dumps(game.data))
            game.fire()
        game.apply(stop)
        self.assertEqual(game.data["lights"], before)
        game.fire()
        self.assertFalse(game.data["queue"])
        game.apply(start)
        game.enabled = False
        game.fire()
        game.apply(game.effects["hse_wave_beacon_stop"])
        self.assertEqual(game.data, {"flags": {}, "queue": [], "lights": {
            "65": {"existing": 20}, "64": {}, "66": {}}})

    def test_reject_conflicts_and_malformed_routes(self):
        for row in ("bells red 20 ms 250 1 2", "a red 20 hours 721 1 2", "a red 20 hours 0 1 2",
                    "a red 20 ms 255 1 2", "../a red 20 ms 250 1 2", "a red 25 ms 250 1 2",
                    "a blue 90 ms 250 2 2", "a blue 90 ms 250 2 }", "a pink 90 ms 250 1 2",
                    "a red 20 hours 1 " + " ".join(map(str, range(1, 34)))):
            with self.subTest(row=row), self.assertRaises(ValueError):
                WAVES["files"](EXAMPLE + "\nwave " + row)
        with tempfile.TemporaryDirectory() as folder:
            out = Path(folder) / "waves"
            self.assertEqual(WAVES["build"](EXAMPLE, out), 4)
            with self.assertRaises(FileExistsError):
                WAVES["build"](EXAMPLE, out)


if __name__ == "__main__":
    unittest.main()
