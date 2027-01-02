"""Writes the examples of the ability pages into a mod and reads it back."""
import pathlib
import re
import subprocess
import sys
import tempfile
import unittest

ROOT = pathlib.Path(__file__).resolve().parent.parent


def known():
    """The hse_ names the code holds, as patterns: "hse_on_x_{}" and "hse_x_" take any ending."""
    found = []
    for source in [*(ROOT / "src").glob("*.rs"), *(ROOT / "scripts").glob("*.py")]:
        for name in re.findall(r"\bhse_(?:\{\w*\}|\w)+", source.read_text("utf-8")):
            pattern = re.sub(r"\\\{\w*\\\}", r"\\w+", re.escape(name))
            found.append(pattern + (r"\w+" if name.endswith("_") else ""))
    return re.compile("|".join(sorted(set(found))))


class Mod(unittest.TestCase):
    def test_examples_make_a_sound_mod(self):
        with tempfile.TemporaryDirectory() as folder:
            subprocess.run([sys.executable, ROOT / "scripts/abilities.py", "--mod", folder], check=True)
            ids, used, code = [], set(), known()
            for path in pathlib.Path(folder).rglob("*.*"):
                text = re.sub(r"#.*", "", path.read_text("utf-8-sig"))
                name = path.relative_to(folder).as_posix()
                if path.suffix == ".txt":
                    bare = re.sub(r'"[^"\n]*"', "", text)
                    self.assertEqual(bare.count("{"), bare.count("}"), name)
                if name.startswith("common/decisions/") and "categories" not in name:
                    ids += re.findall(r"^\t(\w+) = \{", text, re.M)
                ids += re.findall(r"^(?:scene|path) \w+", text, re.M)
                used |= set(re.findall(r"\bhse_\w+", text)) - set(re.findall(r"^(hse_\w+) = \{", text, re.M))
            self.assertEqual(sorted({i for i in ids if ids.count(i) > 1}), [])
            self.assertEqual(sorted(n for n in used if not code.fullmatch(n)), [])


if __name__ == "__main__":
    unittest.main()
