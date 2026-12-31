"""Build the portable ZIP from a single committed revision into a new directory."""
import argparse
import hashlib
from pathlib import Path
import re
import subprocess
import zipfile

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ("scripts/portable.py", "portable/README.md", "LICENSE", "NOTICE")


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def package(output):
    output = output.resolve()
    if output.is_relative_to((ROOT / "dist").resolve()):
        raise ValueError("use a new folder outside dist")
    commit = git("rev-parse", "HEAD").strip().decode("ascii")

    def read(source):
        entry = git("ls-tree", commit, "--", source).split()
        if entry[:2] not in ([b"100644", b"blob"], [b"100755", b"blob"]):
            raise ValueError(f"expected a committed regular file: {source}")
        return git("cat-file", "blob", entry[2].decode("ascii"))

    version = re.search(rb'^version = "([0-9A-Za-z.+-]+)"$', read("Cargo.toml"), re.M)[1].decode()
    files = {Path(source).name: read(source) for source in SOURCES}
    output.mkdir()
    target = output / f"hoi4-script-extender-{version}-linux-macos-portable.zip"
    with zipfile.ZipFile(target, "x") as archive:
        for name, data in files.items():
            info = zipfile.ZipInfo(name)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            # Keep these small files identical across zlib versions.
            archive.writestr(info, data)
    print(target.name, hashlib.sha256(target.read_bytes()).hexdigest())
    return target


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    package(parser.parse_args().output)
