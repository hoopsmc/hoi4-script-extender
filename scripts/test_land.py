"""Run the generated commands in a small, strict stand-in for the script engine.

This exercises the actual emitted branches, flags, state scopes and visible events.
It cannot validate engine syntax, rendering or the game's save format.
"""
import json
from pathlib import Path
import re
import runpy
import tempfile
import unittest

HERE = Path(__file__).parent
DEMO = HERE.parent / "examples/talvyr"
LAND = runpy.run_path(str(HERE / "land.py"))
RECIPE = json.loads((DEMO / "land.json").read_text(encoding="utf-8"))
STATES = list(map(str, RECIPE["islands"][0]["states"]))
NUMBER = "global.hse_land_stage_talvyr"
RISE, SINK = "hse_land_rise_talvyr", "hse_land_sink_talvyr"
BLOCKED = "hse_land_blocked_talvyr"


def parse(text):
    tokens = iter(re.findall(r"[{}<>=]|[^\s{}<>=]+", text))

    def scope(root=False):
        result = []
        for key in tokens:
            if key == "}" and not root:
                return result
            op, value = next(tokens), next(tokens)
            if op not in ("=", ">", "<"):
                raise ValueError(op)
            result.append((key, op, scope() if value == "{" else value))
        if not root:
            raise ValueError("unclosed scope")
        return result

    return scope(True)


def get(block, key):
    value, = [v for k, op, v in block if k == key and op == "="]
    return value


class Session:
    def __init__(self, feature=True):
        self.feature = feature
        self.data = {"flags": {}, NUMBER: 0}
        self.blocks = {}
        for path, text in LAND["files"](RECIPE).items():
            if path.startswith("common/"):
                for key, _, block in parse(text):
                    self.blocks[key] = block
        for state in STATES:
            self.data[state] = {"is_owned_by": "POR", "is_fully_controlled_by": "POR",
                                "is_capital": "no", "divisions": 0}

    def condition(self, key, op, val, scope):
        if key in STATES:
            return self.check(val, self.data[key])
        if key == "NOT":
            return not any(self.condition(*item, scope) for item in val)
        if key == "has_global_flag":
            return val in self.data["flags"]
        if key == "has_state_flag":
            return val in scope
        if key == "hse_feature_land":
            return self.feature == (val == "yes")
        if key == "always":
            return val == "yes"
        if key == "any_state_division":
            return scope["divisions"] > 0 and self.check(val, scope)
        if key in LAND["BUILDINGS"] and op == "<":
            return scope.get(key, 0) < int(val)
        if key == "any_province_building_level":
            assert get(get(val, "province"), "all_provinces") == "yes" and ("level", ">", "0") in val
            return scope.get(get(val, "building"), 0) > 0
        if key == "has_resources_amount":
            assert get(val, "delivered") == "no" and ("amount", ">", "0") in val
            return scope.get(get(val, "resource"), 0) > 0
        if key == "check_variable":
            (var, op, n), = val
            source = self.data if var.startswith("global.") else scope
            have = source.get(var, 0)
            return {"=": have == int(n), "<": have < int(n), ">": have > int(n)}[op]
        if key in self.blocks and val == "yes":
            return self.check(self.blocks[key], scope)
        return scope[key] == val

    def check(self, block, scope):
        return all(self.condition(*item, scope) for item in block)

    def apply(self, block, scope=None):
        taken = False
        for key, _, val in block:
            if key in ("if", "else_if", "else"):
                if key == "if":
                    taken = False
                if not taken and (key == "else" or self.check(get(val, "limit"), scope)):
                    self.apply([e for e in val if e[0] != "limit"], scope)
                    taken = True
            elif key in STATES:
                self.apply(val, self.data[key])
            elif key == "set_variable":
                self.data[NUMBER] = int(get(val, NUMBER))
            elif key in ("set_global_flag", "set_state_flag"):
                (self.data["flags"] if "global" in key else scope)[val] = True
            elif key in ("clr_global_flag", "clr_state_flag"):
                (self.data["flags"] if "global" in key else scope).pop(val, None)
            elif val == "yes" and key in self.blocks:
                self.apply(self.blocks[key], scope)
            else:
                raise ValueError(key)

    def on(self, action):
        self.apply(get(get(self.blocks["on_actions"], action), "effect"))


class Land(unittest.TestCase):
    def test_permanent_capital_has_a_connected_low_shore_at_every_stage(self):
        demo = runpy.run_path(str(HERE / "land_demo.py"))
        row, = demo["country_recipe"]("TLV")["islands"]
        self.assertEqual(row["states"], [1083, 1084, 1085, 1086])
        self.assertIn("coast talvyr ", LAND["files"]({"islands": [row]})["hse/land.txt"])
        with self.assertRaises(ValueError):
            LAND["files"]({"islands": [{**row, "permanent": "yes"}]})
        points, depth = demo["relief"](5)
        for i in range(5):
            visible = {p for p, k in points.items() if k <= i}
            self.assertTrue(demo["connected"](visible))
            for p in visible:
                if any(q not in visible for q in demo["neighbours"](p)):
                    self.assertEqual(demo["height"](p, depth), 96)
        edge = {p for p, k in points.items() if not k and
                any(points.get(q) == 1 for q in demo["neighbours"](p))}
        self.assertTrue(edge)
        self.assertFalse(any(all((x+j*dx, z+j*dz) in edge for j in range(4))
                             for x, z in edge for dx, dz in ((1, 0), (0, 1))))

    def stage(self, game, level):
        self.assertEqual(game.data[NUMBER], level)
        for i, state in enumerate(STATES):
            self.assertEqual("hse_submerged" in game.data[state], i >= level)
            self.assertEqual("hse_surfaced" in game.data[state], i < level)

    def test_decisions_events_bounds_and_restored_flags(self):
        game = Session()
        game.on("on_startup")
        self.stage(game, 0)
        events = {get(v, "id"): get(v, "immediate")
                  for k, _, v in parse((DEMO / "events.txt").read_text()) if k == "country_event"}
        decisions = get(parse((DEMO / "decisions.txt").read_text()), "hse_talvyr")
        rise, sink = [get(decisions, "hse_talvyr_" + cmd) for cmd in ("rise", "sink")]
        self.assertFalse(game.check(get(sink, "available"), None))
        for level in (1, 2):
            game.apply(events["hse_talvyr.1"])
            self.stage(game, level)
        snapshot = json.dumps(game.data)
        for _ in range(2):
            game.apply(get(rise, "complete_effect"))
            self.stage(game, 3)
        self.assertFalse(game.check(get(rise, "available"), None))
        restored = Session()
        restored.data = json.loads(snapshot)
        restored.on("on_startup")
        self.stage(restored, 2)
        restored.apply(events["hse_talvyr.2"])
        self.stage(restored, 1)
        for _ in range(2):
            restored.apply(get(sink, "complete_effect"))
            self.stage(restored, 0)

    def test_never_hide_occupied_or_developed_land(self):
        for key, value in (("is_owned_by", "FRA"), ("is_fully_controlled_by", "FRA"),
                           ("is_capital", "yes"), ("divisions", 1), ("state_population", 1),
                           ("air_base", 1), ("naval_base", 1), ("coal", 1), ("hse_land_protected", 1)):
            with self.subTest(key=key):
                game = Session()
                state = game.data[STATES[0]]
                clean = dict(state)
                state[key] = value
                game.on("on_startup")
                self.assertIn(BLOCKED, game.data["flags"])
                self.assertNotIn("hse_submerged", state)
                state.clear()
                state.update(clean)
                game.on("on_daily")
                self.stage(game, 0)
                game.apply(game.blocks[RISE])
                self.stage(game, 1)
                state[key] = value
                game.apply(game.blocks[SINK])
                self.stage(game, 1)
                self.assertIn(BLOCKED, game.data["flags"])
                state.pop(key)
                state.update(clean)
                game.apply(game.blocks[SINK])
                self.stage(game, 0)
                self.assertNotIn(BLOCKED, game.data["flags"])

    def test_daily_queue_conflicts_and_no_extender(self):
        for enabled in (False, True):
            game = Session(enabled)
            game.on("on_startup")
            for commands, expected in (((RISE, RISE), 1), ((SINK, RISE), 1), ((), 1), ((SINK,), 0)):
                for command in commands:
                    game.data["flags"][command] = True
                game.on("on_daily")
                if enabled:
                    self.assertNotIn(RISE, game.data["flags"])
                    self.assertNotIn(SINK, game.data["flags"])
                    self.stage(game, expected)
                else:
                    self.assertIn(RISE, game.data["flags"])
                    self.assertNotIn("hse_land_ready_talvyr", game.data["flags"])
                    self.assertNotIn("hse_submerged", game.data[STATES[0]])

    def test_files_are_bounded_and_existing_output_is_left_alone(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "mod"
            LAND["build"](RECIPE, out)
            with self.assertRaises(FileExistsError):
                LAND["build"](RECIPE, out)
            self.assertEqual((out / "hse/land.txt").read_text(),
                             "land 1\nisland talvyr 2431 1244 2502 1289 2447 1264 1082 1083 1084\n"
                             "quiet 2431 1244 2502 1289\n")
            row, = RECIPE["islands"]
            for quiet in ([], [2434, 1249, 2490, 1285]):
                result = LAND["files"]({"islands": [{**row, "quiet": quiet}]})["hse/land.txt"]
                self.assertEqual("quiet " in result, bool(quiet))
            for change in ({"quiet": [0, 0, 1, 1]}, {"quiet": [2435, 1255, 2432, 1254]},
                           {"name": "../x"}, {"states": [1, 1]}, {"states": [True]}, {"anchor": [0, 0]}):
                with self.assertRaises(ValueError):
                    LAND["files"]({"islands": [{**row, **change}]})


if __name__ == "__main__":
    unittest.main()
