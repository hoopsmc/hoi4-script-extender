"""Writes docs/ABILITIES.md and docs/abilities/*.md from docs/abilities.json. With --check it only
compares and tests the json against the code. With --public it leaves out what is marked "next".
With --mod FOLDER it writes all examples into one mod."""
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DOCS = ROOT / "docs"
NOTE = "<!-- Made by scripts/abilities.py from docs/abilities.json. Do not edit by hand. -->\n\n"


def stub(trigger):
    """The trigger file a mod copies, as a path from the root of the project."""
    for base in ("demo-mod", "examples"):
        found = sorted((ROOT / base).glob(f"**/common/scripted_triggers/{trigger}.txt"))
        if found:
            return found[0].relative_to(ROOT).as_posix()
    return None


# These trigger files are written into the mod by a tool instead of being copied.
TOOLS = {"hse_feature_land": "scripts/land.py", "hse_feature_river_colour": "scripts/water.py"}


def written_by(trigger):
    tool = TOOLS.get(trigger)
    # water.py names it through a constant, so the trigger is in the tool's text either way.
    return tool if tool and trigger in (ROOT / tool).read_text("utf-8") else None


def indent(text, tabs):
    return "\n".join("\t" * tabs + line if line else "" for line in text.strip("\n").split("\n"))


def blocks(a):
    """The files to copy: (file, text)."""
    e, t = a["example"], a["trigger"]
    kind = e["kind"]
    if kind == "decision":
        name = "my_mod_" + a["id"].replace("-", "_")
        do = f"if = {{\n\tlimit = {{ {t} = yes }}\n{indent(e['do'], 1)}\n}}"
        if "else" in e:
            do += f"\nelse = {{\n{indent(e['else'], 1)}\n}}"
        text = (f"my_mod_category = {{\n\t{name} = {{\n\t\ticon = generic_political_discussion\n\t\tcost = 0\n"
                f"\t\tfire_only_once = no\n\t\tcomplete_effect = {{\n{indent(do, 3)}\n\t\t}}\n\t}}\n}}")
        return [("common/decisions/my_mod.txt", text),
                ("common/decisions/categories/my_mod.txt", "my_mod_category = {\n}")] + e.get("also", [])
    if kind == "on":
        text = f"on_actions = {{\n\t{e['on']} = {{\n\t\teffect = {{\n{indent(e['do'], 3)}\n\t\t}}\n\t}}\n"
        if "else" in e:
            text += (f"\t# Without the extender the weekly pulse stands in.\n\t{e.get('pulse', 'on_weekly')} = {{\n"
                     f"\t\teffect = {{\n\t\t\tif = {{\n\t\t\t\tlimit = {{ NOT = {{ {t} = yes }} }}\n"
                     f"{indent(e['else'], 4)}\n\t\t\t}}\n\t\t}}\n\t}}\n")
        return [("common/on_actions/my_mod.txt", text + "}")] + e.get("also", [])
    return e["files"]


def section(a, data):
    up = "../"
    out = [f'<a id="{a["id"]}"></a>\n## {a["name"]}\n\n{a["line"]}\n']
    if "picture" in a:
        out.append(f'<img src="{up}images/{a["picture"][0]}" width="420" alt="{a["picture"][1]}">\n')
    out.append("### Example\n")
    path = stub(a["trigger"])
    if path:
        out.append(f'First copy [`{a["trigger"]}.txt`]({up}../{path}) unchanged to '
                   f'`common/scripted_triggers/` in your mod.\n')
    elif written_by(a["trigger"]):
        out.append(f'The tool `{written_by(a["trigger"])}` writes `{a["trigger"]}.txt` into your mod.\n')
    for file, text in blocks(a):
        out.append(f"`{file}`\n\n```\n{text.strip()}\n```\n")
    for key, title in (("takes", "What it takes"), ("back", "What comes back"), ("when", "When")):
        if key in a:
            out.append(f"### {title}\n\n" + "".join(f"- {line}\n" for line in a[key]))
    where = data["where"][a.get("where", "single")]
    if "build" in a:
        where += " " + data["builds"][a["build"]]
    out.append(f"### Where it works\n\n{where}\n")
    if "together" in a:
        out.append("### Together with others\n\n" + "".join(f"- {line}\n" for line in a["together"]))
    out.append(f"### How sure\n\n{data['sure'][a['sure']]}\n")
    if "more" in a:
        out.append("### More\n\n" + " ".join(f"[{text}]({link})." for text, link in a["more"]) + "\n")
    return "\n".join(out)


def pages(data, public):
    abilities = [a for a in data["abilities"] if not (public and a.get("since") == "next")]
    ids = {a["id"]: a["page"] for a in abilities}
    made = {}
    over = [NOTE + "# Abilities for mod authors\n", data["intro"], "\n## I want to ...\n"]
    over += [f"- [{wish}](abilities/{ids[i]}.md#{i})" for wish, i in data["wishes"] if i in ids]
    for page in data["pages"]:
        mine = [a for a in abilities if a["page"] == page["id"]]
        if not mine:
            continue
        anchors = "".join(f'<a id="{x}"></a>\n' for x in page.get("anchors", []))
        over.append(f"\n{anchors}## {page['title']}\n")
        over += [f"- [{a['name']}](abilities/{a['page']}.md#{a['id']}). {a['line']}" for a in mine]
        head = NOTE + f"# {page['title']}\n\n{page['about']}\n\nNew to the extender? Read [what it is and the words used here](../ABILITIES.md) first.\n\n"
        head += "".join(f"- [{a['name']}](#{a['id']})\n" for a in mine) + "\n"
        made[DOCS / "abilities" / f"{page['id']}.md"] = head + "\n".join(section(a, data) for a in mine)
    made[DOCS / "ABILITIES.md"] = "\n".join(over) + "\n"
    return made


def faults(data, made):
    found = []
    for a in data["abilities"]:
        name = a["id"]
        if not (stub(a["trigger"]) or written_by(a["trigger"])):
            found.append(f"{name}: no stub file for {a['trigger']}")
        if not a.get("example"):
            found.append(f"{name}: no example")
            continue
        for file, text in blocks(a):
            bare = re.sub(r'"[^"\n]*"|#.*', "", text) if file.endswith(".txt") else ""
            depth = 0
            for c in bare:
                depth += (c == "{") - (c == "}")
                if depth < 0:
                    break
            if depth:
                found.append(f"{name}: unbalanced braces in {file}")
    text = "".join(made.values())
    for trigger in sorted(set(re.findall(r"\bhse_(?:present|feature_[a-z_]+[a-z])", text))):
        # The last two are only named in the introduction and have no file to copy.
        if not (stub(trigger) or written_by(trigger)) and trigger not in (
                "hse_feature_native", "hse_feature_terrain_filter"):
            found.append(f"{trigger}: no stub file in demo-mod or examples")
    have = {a["trigger"] for a in data["abilities"]}
    # These two have no ability of their own. See the introduction.
    have |= {"hse_feature_native", "hse_feature_terrain_filter"}
    code = (ROOT / "src" / "modules.rs").read_text("utf-8")
    wanted = set(re.findall(r'"(hse_feature_[a-z_]+)"', code))
    for module in re.findall(r"trigger: (?:crate::)?(\w+)::TRIGGER", code):
        source = (ROOT / "src" / f"{module}.rs").read_text("utf-8")
        wanted |= set(re.findall(r'const TRIGGER: &str = "(hse_feature_\w+)"', source))
    found += [f"{t}: in src/modules.rs but in no ability" for t in sorted(wanted - have)]
    return found + parameter_faults()


def parameter_faults():
    """The game has no scripted effects with parameters: such a call sets nothing."""
    found = []
    for base in ("examples", "demo-mod", "docs"):
        for path in sorted((ROOT / base).rglob("*")):
            if path.suffix not in (".txt", ".md"):
                continue
            text = path.read_text("utf-8", errors="replace")
            where = path.relative_to(ROOT).as_posix()
            if re.search(r"\$[A-Za-z_]+\$", text):
                found.append(f"{where}: $...$ parameter")
            for name in re.findall(r"\b(hse_\w+) = \{\s*[A-Z_]+ = [^{\s]", text):
                found.append(f"{where}: {name} is called with parameters")
    return found


def write_mod(data, folder):
    """Every example as one mod. Names and files get the ability added, so that nothing collides."""
    files, names, shared = {}, {}, {}
    for a in data["abilities"]:
        short = a["id"].replace("-", "_")
        mine = []
        for file, text in blocks(a):
            if "/" not in file:  # launch options and such are no file of a mod
                continue
            text = text.strip().replace("my_mod_category", "\0").replace("my_mod", "my_mod_" + short)
            text = text.replace("\0", "my_mod_examples")
            if file.startswith("common/decisions/categories/"):
                files[file] = "my_mod_examples = {\n}"
            elif file.startswith("hse/") and file.count("/") == 1:  # one file for all mods' lines
                shared.setdefault(file, []).append(text)
            else:
                stem, ending = file.rsplit(".", 1)
                files[f"{stem.replace('my_mod', 'my_mod_' + short)}.{ending}"] = text
                if file.startswith("common/decisions/"):
                    mine += re.findall(r"^\t(\w+) = \{", text, re.M)
        for key in mine:
            names[key] = f"EX {a['name']}" + (f" {key.rsplit('_', 1)[1]}" if len(mine) > 1 else "")
        trigger = a["trigger"]
        source = stub(trigger)
        files[f"common/scripted_triggers/{trigger}.txt"] = (
            (ROOT / source).read_text("utf-8") if source
            else f"{trigger} = {{ hidden_trigger = {{ always = no }} }}")
    # Scripted effects the examples call: taken from the example mod that has them. Those that
    # a tool makes from the modder's own names are empty here.
    called = set(re.findall(r"\b(hse_\w+) = yes", "\n".join(files.values())))
    for source in sorted((ROOT / "examples").glob("*/**/common/scripted_effects/*.txt")):
        text = source.read_text("utf-8")
        if called & set(re.findall(r"^(hse_\w+) = \{", text, re.M)):
            files[f"common/scripted_effects/{source.name}"] = text
    made = "\n".join(files.values())
    empty = sorted(n for n in called if n.startswith(("hse_land_", "hse_wave_")) and f"\n{n} = {{" not in made)
    if empty:
        files["common/scripted_effects/my_mod_tool_made.txt"] = "\n".join(f"{n} = {{ }}" for n in empty)
    for file, texts in shared.items():
        rows = [text.split("\n") for text in texts]
        # "scenes 1" and "camera 1" stand once at the top.
        head = rows[0][:1] if re.fullmatch(r"\w+ 1", rows[0][0]) else []
        files[file] = "\n".join(head + [line for r in rows for line in r[len(head):]])
    names["my_mod_examples"] = "Extender examples"
    files["localisation/english/my_mod_l_english.yml"] = "\ufeffl_english:\n" + "".join(
        f' {key}: "{name}"\n' for key, name in names.items())
    files["descriptor.mod"] = 'name="Ability page examples"\nversion="1"\nsupported_version="1.20.*"'
    for file, text in files.items():
        path = pathlib.Path(folder) / file
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes((text.rstrip("\n") + "\n").encode("utf-8"))


def main():
    data = json.loads((DOCS / "abilities.json").read_text("utf-8"))
    if "--mod" in sys.argv:
        return write_mod(data, sys.argv[sys.argv.index("--mod") + 1])
    made = pages(data, "--public" in sys.argv)
    old = [p for p in (DOCS / "abilities").glob("*.md") if p not in made]
    if "--check" in sys.argv:
        found = faults(data, made)
        found += [f"{p.name} is older than docs/abilities.json" for p, text in made.items()
                  if not p.exists() or p.read_text("utf-8") != text]
        found += [f"{p.name} should not be there" for p in old]
        raise SystemExit("\n".join(found) if found else 0)
    (DOCS / "abilities").mkdir(exist_ok=True)
    for page, text in made.items():
        page.write_bytes(text.encode("utf-8"))
    for page in old:
        page.unlink()


if __name__ == "__main__":
    main()
