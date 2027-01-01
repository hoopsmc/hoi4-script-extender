"""Run with python3 -m unittest discover -s scripts -p test_portable.py."""
import contextlib
import io
from pathlib import Path
import tempfile
import unittest

import portable


class Portable(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.game, self.mod, self.out = root / "Game", root / "A mod", root / "Separate"
        self.recipes = self.mod / "hse/insertions"
        self.recipes.mkdir(parents=True)
        self.descriptor = self.mod / "descriptor.mod"
        self.descriptor.write_text('name="A mod"\nsupported_version="1.20.*"\n', "utf-8-sig")
        (self.game / "interface").mkdir(parents=True)
        self.window = self.game / "interface/top.gui"
        self.window.write_bytes(b"first\r\nx = 0\r\nsecond\r\nx=0\r\n")
        self.recipe = self.recipes / "title.txt"
        self.recipe.write_text("file interface/top.gui\nin second\nfind\nx = 0\nreplace\nx = 1\nend\n",
                               "utf-8-sig")

    def build(self, *recipes):
        with contextlib.redirect_stdout(io.StringIO()):
            return portable.prepare(self.game, self.mod, self.out, recipes)

    def test_base_window_and_mod_window(self):
        (self.mod / "interface").mkdir()
        other = self.mod / "interface/other.gui"
        other.write_bytes(b"old\n")
        (self.recipes / "extra.txt").write_text(
            "file interface/other.gui\nfind\nold\nafter\nnew\nend\n", "utf-8")
        overlay = self.build()
        self.assertEqual((overlay / "interface/top.gui").read_bytes(), b"first\r\nx = 0\r\nsecond\r\nx = 1\n")
        self.assertEqual((overlay / "interface/other.gui").read_bytes(), b"old\nnew\n")
        self.assertEqual(other.read_bytes(), b"old\n")
        descriptor = overlay.with_suffix(".mod").read_text("utf-8")
        self.assertIn('dependencies={ "A mod" }', descriptor)
        self.assertIn(f'path="mod/{overlay.name}"', descriptor)
        self.assertFalse((overlay / "common").exists())
        with self.assertRaises(FileExistsError):
            self.build()

    def test_effects_require_explicit_selection_and_a_mod_source(self):
        recipe = self.recipes / "event.portable"
        recipe.write_text("file common/scripted_effects/my_event.txt\nfind\nmy_effect = {\nafter\n  goto_state = 64\nend\n",
                          "utf-8")
        with self.assertRaisesRegex(ValueError, "must belong"):
            self.build(recipe.name)
        self.assertFalse(self.out.exists())
        source = self.mod / "common/scripted_effects/my_event.txt"
        source.parent.mkdir(parents=True)
        source.write_bytes(b"my_effect = {\n}\n")
        self.assertFalse((self.build() / "common").exists())
        self.out = self.out.with_name("Chosen")
        out = self.build(recipe.name)
        self.assertEqual((out / source.relative_to(self.mod)).read_bytes(), b"my_effect = {\n  goto_state = 64\n}\n")
        self.assertEqual(source.read_bytes(), b"my_effect = {\n}\n")

    def test_reject_incomplete_or_unsupported_requests_before_output(self):
        invalid = self.recipes / "z.txt"
        for text in ("file interface/../top.gui", "file common/scripted_triggers/hse_present.txt",
                     "file interface/top.gui\nof button\nmove 2 3",
                     "file interface/top.gui\nfind\nmissing\nreplace\nX\nend",
                     "file interface/top.gui\nfind\nfirst\nreplace\nX"):
            invalid.write_text(text, "utf-8")
            with self.subTest(text=text), self.assertRaisesRegex(ValueError, "z.txt line"):
                self.build()
            self.assertFalse(self.out.exists())
        self.descriptor.write_text('name="A mod"\nreplace_path="interface"\n', "utf-8")
        with self.assertRaisesRegex(ValueError, "hidden"):
            self.build(self.recipe.name)
        self.out = self.mod / "output"
        with self.assertRaisesRegex(ValueError, "outside"):
            self.build()

    def test_tokens_scope_and_mixed_case_discovery(self):
        self.recipe.rename(self.recipe.with_suffix(".TxT"))
        self.window.write_bytes(b'window = {\n name="A B"\n x=0\n}\nwindow = {\n name="AB"\n x=0\n}\n')
        recipe = self.recipe.with_suffix(".TxT")
        recipe.write_text('file interface/top.gui\nin name = "AB"\nfind\nx = 0\nreplace\nx = 1\nend\n',
                          "utf-8")
        overlay = self.build()
        self.assertEqual((overlay / "interface/top.gui").read_bytes(),
                         self.window.read_bytes().replace(b' name="AB"\n x=0', b' name="AB"\nx = 1'))
        self.out = self.out.with_name("Again")
        for text in (b'name="A B"\nx=0', b'name="AB"\n}\nx=0', b'name="AB"\nx=0\nx = 0'):
            self.window.write_bytes(text)
            with self.assertRaisesRegex(ValueError, "missing or ambiguous"):
                self.build()

    def test_external_metadata_and_fresh_identity(self):
        sibling = self.mod.with_name(self.mod.name + ".mod")
        sibling.write_text(f'name="Installed" path="{self.mod.as_posix()}" replace_path="interface"',
                           "utf-8")
        with self.assertRaisesRegex(ValueError, "hidden"):
            self.build()
        sibling.write_text('name="Installed" path="wrong"', "utf-8")
        with self.assertRaisesRegex(ValueError, "does not match"):
            self.build()
        sibling.write_text(f'name="Installed" path="{self.mod.as_posix()}" # replace_path="interface"',
                           "utf-8")
        first = self.build()
        self.assertIn('dependencies={ "Installed" }', first.with_suffix(".mod").read_text("utf-8"))
        self.out = self.out.with_name("Update")
        self.window.write_bytes(b"second\nx=0\n")
        second = self.build()
        self.assertNotEqual(first.name, second.name)
        self.assertTrue((first / "interface/top.gui").read_bytes().startswith(b"first"))
