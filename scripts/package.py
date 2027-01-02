"""Makes dist/hoi4-script-extender-<version>-windows-x64.zip from a finished release build."""
import hashlib
import json
import os
import pathlib
import re
import subprocess
import zipfile

ROOT = pathlib.Path(__file__).resolve().parent.parent


def release_sources():
    # Keep local experiments and generated map files out of the public package.
    tracked = subprocess.check_output(
        ["git", "ls-files", "-z", "--", "demo-mod", "docs", "portable/README.md", "examples/talvyr",
         "scripts/land.py", "scripts/land_demo.py", "scripts/talvyr_country.py",
         "examples/waves", "scripts/waves.py", "scripts/zoom.py", "scripts/shared_check.py",
         "examples/water", "scripts/water.py",
         "examples/object", "examples/scenes", "scripts/scenes.py", "examples/camera",
         "examples/event_controls", "examples/guide", "examples/module.rs",
         "examples/lua", "examples/lua_windows", "examples/map_values", "examples/map_clicks",
         "examples/camera_land", "examples/division_mark", "examples/companions", "examples/faulty", "examples/memory",
         "scripts/crash.py", "scripts/guide_target.py"], cwd=ROOT
    )
    for raw in tracked.split(b"\0"):
        if raw:
            path = ROOT / raw.decode("utf-8")
            if not path.is_file() or path.resolve() != path:
                raise SystemExit(f"expected a regular tracked file: {path.name}")
            yield path


def main():
    if any(os.getenv(name) for name in (
        "HSE_NATIVE", "HSE_DLL", "HSE_MODS", "HSE_TERMS", "HSE_TITLE", "HSE_COMPANY",
        "HSE_PRODUCT", "HSE_ABOUT",
    )):
        raise SystemExit("use a standard build without custom parts for the public package")
    version = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text("utf-8"), re.M)[1]
    table = (ROOT / "src/build_table.rs").read_text("utf-8")
    files = {
        "winmm.dll": ROOT / "target/release/winmm.dll",
        "LICENSE": ROOT / "LICENSE",
        "NOTICE": ROOT / "NOTICE",
        "README.md": ROOT / "README.md",
    }
    for path in release_sources():
        files[path.relative_to(ROOT).as_posix()] = path
    content = {name: path.read_bytes() for name, path in files.items()}
    if any(name not in content["winmm.dll"] for name in (b"hse_feature_scene_cues", b"hse_feature_lua")):
        raise SystemExit("the package needs films and Lua: cargo build --release --features scene,lua")
    built = (ROOT / "setup/target/release/HOI4-Script-Extender-Setup.exe").read_bytes()
    if not content["winmm.dll"] or content["winmm.dll"] not in built:
        raise SystemExit("the installer carries another extender: build it after winmm.dll")
    manifest = {
        "name": "hoi4-script-extender",
        "version": version,
        "platform": "windows-x64",
        "commit": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(),
        "game_builds": [
            {"name": name, "sha256": sha}
            for name, sha in re.findall(r'name: "([^"]+)",\s+sha256: "([0-9a-f]{64})"', table)
        ],
        "files": [
            {"path": name, "sha256": hashlib.sha256(data).hexdigest()} for name, data in content.items()
        ],
    }
    content["extender.json"] = (json.dumps(manifest, indent=2) + "\n").encode()
    if not manifest["game_builds"]:
        raise SystemExit("the package has no supported game builds")
    target = ROOT / "dist" / f"hoi4-script-extender-{version}-windows-x64.zip"
    target.parent.mkdir(exist_ok=True)
    with zipfile.ZipFile(target, "w", zipfile.ZIP_DEFLATED) as archive:
        for name, data in content.items():
            archive.writestr(zipfile.ZipInfo(name, (2026, 1, 1, 0, 0, 0)), data, zipfile.ZIP_DEFLATED)
    setup = target.parent / "HOI4-Script-Extender-Setup.exe"
    setup.write_bytes(built)
    if os.getenv("GITHUB_OUTPUT"):
        with open(os.environ["GITHUB_OUTPUT"], "a", encoding="utf-8") as outputs:
            print("archive=" + target.relative_to(ROOT).as_posix(), file=outputs)
    for path in (target, setup):
        print(path, hashlib.sha256(path.read_bytes()).hexdigest())


main()
