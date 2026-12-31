"""Exercise the unpacked CLI. Pass the Linux release ZIP to check the same bytes elsewhere."""
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from package_portable import git, package


def check(archive, root):
    with zipfile.ZipFile(archive) as bundle:
        sources = {"portable.py": "scripts/portable.py", "README.md": "portable/README.md",
                   "LICENSE": "LICENSE", "NOTICE": "NOTICE"}
        if sorted(bundle.namelist()) != sorted(sources):
            raise ValueError("unexpected archive members")
        for name, source in sources.items():
            if bundle.read(name) != git("show", "HEAD:" + source):
                raise ValueError(f"unexpected contents in {name}")
        bundle.extractall(root)

    sample = root / "sample"
    effect = Path("common/scripted_effects/reward.txt")
    source = sample / "reward" / effect
    recipe = sample / "reward/hse/insertions/double.portable"
    example = (root / "README.md").read_text("utf-8").split("```sh\n")[1].split("```")[0]
    if sys.platform == "win32":
        (sample / "game/interface").mkdir(parents=True)
        source.parent.mkdir(parents=True)
        recipe.parent.mkdir(parents=True)
        (sample / "reward/descriptor.mod").write_text('name="Harbour Reward"', "utf-8")
        source.write_bytes(b"harbour_reward = {\n    add_political_power = 10\n}\n")
        recipe.write_bytes(example.split("<<'EOF'\n")[1].split("EOF\n")[0].encode())
        command = example.split("\npython3 ")[1].splitlines()[0].split()
        subprocess.run([sys.executable, "-I", *command], cwd=root, check=True)
    else:
        subprocess.run(["sh", "-ec", example], cwd=root, check=True)

    overlay, = (sample / "result").glob("hse_portable_*/descriptor.mod")
    folder = overlay.parent
    if (folder / effect).read_bytes() != b"harbour_reward = {\n    add_political_power = 20\n}\n":
        raise ValueError("wrong reward")
    if b"add_political_power = 10" not in source.read_bytes():
        raise ValueError("source changed")
    if f'path="mod/{folder.name}"' not in folder.with_suffix(".mod").read_text("utf-8"):
        raise ValueError("wrong external descriptor")


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        archive = Path(sys.argv[1]) if len(sys.argv) > 1 else package(root / "release")
        check(archive, root / "unpacked")
