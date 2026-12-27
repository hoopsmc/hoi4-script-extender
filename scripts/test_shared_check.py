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


if __name__ == "__main__":
    unittest.main()
