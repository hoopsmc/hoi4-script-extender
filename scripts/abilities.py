"""Writes the tables of docs/ABILITIES.md from docs/abilities.json. With --check it only compares."""
import json
import pathlib
import re
import sys

DOCS = pathlib.Path(__file__).resolve().parent.parent / "docs"
HEAD = "| What it does | Line of script | Stub trigger | What to know | State |\n|---|---|---|---|---|\n"


def main():
    page = DOCS / "ABILITIES.md"
    old = text = page.read_text("utf-8")
    for group in json.loads((DOCS / "abilities.json").read_text("utf-8"))["groups"]:
        rows = "".join(
            f"| {a['what']} | {a['script']} | `{a['trigger']}` | {a['notes']} | {a['state']} |\n" for a in group["abilities"]
        )
        body = f"<!-- {group['group']} -->\n\n{group['about']}\n\n{HEAD}{rows}\n"
        text, found = re.subn(rf"<!-- {group['group']} -->\n.*?(?=^## )", lambda _: body, text, flags=re.S | re.M)
        if found != 1:
            raise SystemExit(f"no place for {group['group']}")
    if "--check" in sys.argv:
        raise SystemExit("docs/ABILITIES.md is older than docs/abilities.json" if text != old else 0)
    page.write_text(text, "utf-8", newline="\n")


main()
