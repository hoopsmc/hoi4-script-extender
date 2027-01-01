import pathlib
import tempfile
import unittest

import shared_check


class SharedCheck(unittest.TestCase):
    def mod(self, files):
        folder = pathlib.Path(tempfile.mkdtemp())
        self.addCleanup(__import__("shutil").rmtree, folder)
        for name, text in files.items():
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).write_text(text, "utf-8")
        return folder

    def test_faults_and_notes(self):
        effect = "a = { if = { limit = { hse_feature_battles = yes } } }\nhse_on_battle_won = {\n"
        stub = "common/scripted_triggers/hse_feature_battles.txt"
        faults, notes = shared_check.check(self.mod({"common/on_actions/a.txt": effect}))
        self.assertEqual((len(faults), len(notes)), (1, 2))
        good = "# ship\nhse_feature_battles = {\n\thidden_trigger = { always = no }\n}\n"
        faults, _ = shared_check.check(self.mod({"common/on_actions/a.txt": effect, stub: good}))
        self.assertEqual(faults, [])
        faults, _ = shared_check.check(self.mod({
            "common/on_actions/a.txt": effect, stub: good.replace("no", "yes"),
            "descriptor.mod": 'archive="a.zip"\n'}))
        self.assertEqual(len(faults), 2)

    def test_picture_flags_do_not_need_a_positive_trigger(self):
        flag = "set_state_flag = { flag = hse_ground_glow_green value = 60 }"
        features = ("hse_feature_ground", "hse_feature_ground_weather", "hse_present", "hse_feature_water",
                    "hse_feature_cursor_light", "hse_feature_insertions", "hse_missing_caption")
        gated = " ".join(f"{n} = yes" for n in features)
        text = "a = { if = { limit = { " + gated + " } " + flag + " } }"
        stubs = {f"common/scripted_triggers/{n}.txt": f"{n} = {{ always = no }}"
                 for n in features}
        faults, notes = shared_check.check(self.mod({"common/ideas/a.txt": text, **stubs}))
        self.assertFalse(faults)
        self.assertEqual(len(notes), len(features))
        self.assertTrue(all("hse-shared.txt" in note for note in notes))
        self.assertEqual(shared_check.check(self.mod({"common/ideas/a.txt": flag, **stubs})), ([], []))

    def test_date_text_and_clock_commands_share_one_trigger(self):
        faults, notes = shared_check.check(self.mod({
            "common/scripted_triggers/hse_feature_time.txt": "hse_feature_time = { always = no }",
            "events/date.txt": "trigger = { hse_feature_time = yes }",
        }))
        self.assertFalse(faults)
        self.assertTrue(any("Date text" in note and "speed and pause" in note for note in notes))
        self.assertTrue(any("hse-shared.txt" in note for note in notes))

    def test_solo_lesson_borrows_a_free_clock_and_releases_only_its_own(self):
        mod = pathlib.Path(__file__).resolve().parents[1] / "examples/guide/hse_guide"
        trigger = "hse_feature_guide_pause"
        faults, notes = shared_check.check(mod)
        self.assertFalse(faults)
        self.assertTrue(any(trigger in n and "shared game" in n for n in notes))
        source = " ".join(shared_check.code(mod / "common/scripted_effects/hse_guide_pause.txt"))
        start, end = " ".join(source.split()).split("hse_guide_pause_end = {")
        self.assertIn("is_ai = no NOT = { any_other_country = { is_ai = no } }", start)
        self.assertIn(trigger + " = yes NOT = { has_global_flag = hse_pause_hold }", start)
        self.assertIn("set_country_flag = hse_guide_pause set_global_flag = { flag = hse_pause_hold value = 1 }", start)
        self.assertIn("limit = { has_country_flag = hse_guide_pause } "
                      "clr_country_flag = hse_guide_pause clr_global_flag = hse_pause_hold", end)

    def test_the_window_sets_the_same_reason_on_every_computer_and_clears_while_paused(self):
        root = pathlib.Path(__file__).resolve().parents[1] / "examples/event_controls/common"
        trigger = "hse_feature_pause_hold"
        stub = root / "scripted_triggers" / (trigger + ".txt")
        self.assertTrue(shared_check.stub_is_plain_no(stub, trigger))
        source = "\n".join(shared_check.code(root / "scripted_effects/hse_event_controls.txt"))
        stop = source.split("hse_event_pause_release = {", 1)[1]
        self.assertNotIn(trigger, source)
        page = (root.parent / "README.md").read_text("utf-8")
        self.assertIn("set_global_flag = { flag = hse_pause_hold value = 3 }", page)
        self.assertEqual(stop.split("}", 1)[0].split(), ["clr_global_flag", "=", "hse_pause_hold"])
        faults, notes = shared_check.check(self.mod({
            "common/scripted_triggers/" + stub.name: stub.read_text("utf-8"),
            "events/window.txt": "trigger = { hse_feature_pause_hold = yes }",
        }))
        self.assertFalse(faults)
        self.assertEqual(len(notes), 1)
        self.assertIn("only the host", notes[0])

    def test_no_example_passes_parameters_to_a_scripted_effect(self):
        # Hearts of Iron IV reads "$NAME$" in a scripted effect as plain text.
        root = pathlib.Path(__file__).resolve().parents[1]
        for folder in ("examples", "demo-mod", "docs"):
            for path in (root / folder).rglob("*"):
                if path.suffix in (".txt", ".md", ".json"):
                    self.assertNotRegex(path.read_text("utf-8-sig", "replace"), r"\$[A-Z_]+\$|hse_event_\w+ = \{ [A-Z]", str(path))


if __name__ == "__main__":
    unittest.main()
