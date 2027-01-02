"""Read a Windows x64 HOI4 crash without loading any of its modules."""
import argparse
import datetime as dt
import os
from pathlib import Path, PureWindowsPath
import re
import struct
import sys
from dataclasses import dataclass


def block(data, pos, size):
    if pos < 0 or pos + size > len(data):
        raise ValueError("the file is cut short or has an invalid offset")
    return memoryview(data)[pos:pos + size]


def read(data, pos, fmt):
    fmt = "<" + fmt
    return struct.unpack(fmt, block(data, pos, struct.calcsize(fmt)))


def uint(data, pos):
    return read(data, pos, "I")[0]


@dataclass(frozen=True)
class Module:
    path: PureWindowsPath
    base: int
    size: int
    checksum: int
    stamp: int

    @property
    def name(self):
        return self.path.name.lower()


# Based on reCLIdra's pe/minidump.cc. Use the exception context, since
# the reporting thread may already be deep inside the crash handler.
class Dump:
    def __init__(self, data):
        self.data = data
        block(data, 0, 32)
        if data[:4] != b"MDMP":
            raise ValueError("this is not a Windows minidump")
        self.time = uint(data, 20)
        count, directory = read(data, 8, "II")
        streams = {}
        for kind, size, pos in struct.iter_unpack("<III", block(data, directory, count * 12)):
            streams[kind] = block(data, pos, size)
        if 7 in streams and read(streams[7], 0, "H")[0] != 9:
            raise ValueError("only Windows x64 dumps are supported")
        if 6 not in streams or 4 not in streams:
            raise ValueError("the dump lacks the exception or module list")
        ex = streams[6]
        self.code = uint(ex, 8)
        self.pc, params = read(ex, 24, "QI")
        self.access = read(ex, 40, "QQ") if params >= 2 else None
        size, pos = read(ex, 160, "II")
        context = block(data, pos, size)
        self.regs = list(read(context, 120, "17Q"))
        if not self.pc:
            self.pc = self.regs[16]
        self.pid = None
        if 15 in streams and uint(streams[15], 4) & 1:
            self.pid = uint(streams[15], 8)

        self.modules = []
        mods = streams[4]
        for i in range(uint(mods, 0)):
            entry = block(mods, 4 + 108 * i, 108)
            base, size, checksum, stamp, ptr = read(entry, 0, "QIIII")
            name = bytes(block(data, ptr + 4, uint(data, ptr))).decode("utf-16le")
            self.modules.append(Module(PureWindowsPath(name), base, size, checksum, stamp))
        self.game = next((m for m in self.modules if m.name == "hoi4.exe"), None)
        self.memory = []
        if 3 in streams:
            threads = streams[3]
            for i in range(uint(threads, 0)):
                thread = block(threads, 4 + 48 * i, 48)
                if uint(thread, 0) == uint(ex, 0):
                    self.region(*read(thread, 24, "QII"))
        if 5 in streams:
            mem = streams[5]
            for i in range(uint(mem, 0)):
                self.region(*read(mem, 4 + 16 * i, "QII"))
        if 9 in streams:
            mem = streams[9]
            count, pos = read(mem, 0, "QQ")
            for i in range(count):
                base, size = read(mem, 16 + 16 * i, "QQ")
                self.region(base, size, pos)
                pos += size

    def region(self, base, size, pos):
        if not pos or not size:
            return  # Thread descriptors can defer to the memory stream.
        block(self.data, pos, size)
        self.memory.append((base, base + size, pos))

    def word(self, address):
        for start, end, pos in self.memory:
            if start <= address <= end - 8:
                return read(self.data, pos + address - start, "Q")[0]
        raise ValueError("the stack is broken or missing from the dump")

    def module(self, address):
        return next((m for m in self.modules if m.base <= address < m.base + m.size), None)


class Image:
    def __init__(self, data, module):
        self.data = data
        pe = uint(data, 60)
        if data[:2] != b"MZ" or data[pe:pe+6] != b"PE\0\0\x64\x86":
            raise ValueError("invalid x64 image")
        count, stamp = read(data, pe + 6, "HI")
        opt = pe + 24
        if read(data, opt, "H")[0] != 0x20b:
            raise ValueError("expected PE32+")
        size, _, checksum = read(data, opt + 56, "III")
        if ((size, stamp) != (module.size, module.stamp)
                or module.checksum and module.checksum != checksum):
            raise ValueError("different build")
        self.preferred = read(data, opt + 24, "Q")[0]
        table = opt + read(data, pe + 20, "H")[0]
        self.sections = [read(data, table + i * 40 + 12, "III12xI") for i in range(count)]
        rva, size = read(data, opt + 112 + 3 * 8, "II")
        if not size or size % 12:
            raise ValueError("missing or damaged exception table")
        self.pdata = self.at(rva, size)

    def at(self, rva, size, code=False):
        for start, length, offset, flags in self.sections:
            if start <= rva and rva + size <= start + length:
                if code and not flags & 0x20000000:
                    break
                return block(self.data, offset + rva - start, size)
        raise ValueError("invalid image address")

    def function(self, pc):
        self.at(pc, 1, code=True)
        lo, hi = 0, len(self.pdata) // 12
        while lo < hi:
            mid = (lo + hi) // 2
            start, end, info = read(self.pdata, mid * 12, "III")
            if pc < start:
                hi = mid
            elif pc >= end:
                lo = mid + 1
            else:
                return start, end, info
        return None


# Adapted from reCLIdra's StepX64PdataUnwind. Never fall back to a scan.
def unwind(image, pc, regs, word, top):
    entry = image.function(pc)
    if not entry:
        if not top:
            raise ValueError("no exception entry for this caller")
        # A leaf without a runtime function has not moved RSP.
        regs[4] += 8
        return word(regs[4] - 8)
    start, end, info = entry
    if top:
        # A fault during a pop or ret can occur after stack deallocation.
        code = bytes(image.at(pc, min(2, end - pc)))
        if code and code[0] in range(0x40, 0x50):
            code = code[1:]
        if code and (0x58 <= code[0] <= 0x5f or code[0] in (0xc2, 0xc3)):
            raise ValueError("possible partial epilogue")
    partial = True
    for _ in range(16):
        if info & 1:
            start, end, info = read(image.at(info - 1, 12), 0, "III")
            continue
        flags, prolog, count, frame = image.at(info, 4)
        if flags & 7 not in (1, 2):
            raise ValueError("unknown unwind version")
        limit = min(pc - start, prolog) if partial else prolog
        codes = image.at(info + 4, count * 2)
        i = 0
        while i < count:
            offset, operation = read(codes, i * 2, "BB")
            op, reg = operation & 15, operation >> 4
            slots = {1: 2 + reg, 4: 2, 5: 3, 8: 2, 9: 3}.get(op, 1)
            if i + slots > count or (op in (1, 10) and reg > 1):
                raise ValueError("invalid unwind instruction")
            extra = int.from_bytes(codes[i*2+2:(i+slots)*2], "little")
            i += slots
            if offset > limit or op in (8, 9) or (op == 6 and flags & 7 == 2):
                continue  # XMM saves and v2 epilogue descriptors do not move RSP.
            if op == 0:
                regs[reg] = word(regs[4])
                regs[4] += 8
            elif op == 1:
                regs[4] += extra if reg else extra * 8
            elif op == 2:
                regs[4] += (reg + 1) * 8
            elif op == 3 and frame & 15:
                regs[4] = regs[frame & 15] - (frame >> 4) * 16
            elif op in (4, 5):
                regs[reg] = word(regs[4] + (extra if op == 5 else extra * 8))
            elif op == 10:
                sp = regs[4] + reg * 8
                regs[4] = word(sp + 24)
                return word(sp)
            else:
                raise ValueError("unsupported unwind instruction")
        if not flags & 32:
            regs[4] += 8
            return word(regs[4] - 8)
        chain = info + 4 + ((count + 1) & ~1) * 2
        start, end, info = read(image.at(chain, 12), 0, "III")
        partial = False
    raise ValueError("too many chained unwind records")


def documents():
    if os.name == "nt":
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER,
                                r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders") as key:
                return Path(os.path.expandvars(winreg.QueryValueEx(key, "Personal")[0]))
        except OSError:
            pass
    return Path.home() / "Documents"


def latest():
    roots = {documents(), Path.home() / "Documents"}
    dumps = (p for root in roots for p in
             (root / "Paradox Interactive/Hearts of Iron IV/crashes").glob("*/*.dmp"))
    result = max(dumps, default=None, key=lambda p: p.stat().st_mtime)
    if not result:
        raise ValueError("no crash dump found in Documents. Give a crash folder")
    return result


def steam_game():
    if os.name == "nt":
        import winreg
        try:
            with winreg.OpenKey(winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam") as key:
                return Path(winreg.QueryValueEx(key, "SteamPath")[0]) / "steamapps/common/Hearts of Iron IV"
        except OSError:
            pass
    return None


def part_name(path, image, pc, stamp):
    """Only label exact function starts in an adjoining MSVC linker map."""
    entry = image.function(pc)
    if not entry or not path.is_file():
        return None
    with path.open(encoding="utf-8", errors="replace") as lines:
        for line in lines:
            match = re.search(r"Timestamp is\s+([0-9a-fA-F]+)", line)
            if match:
                if int(match[1], 16) != stamp:
                    return None
                break
        else:
            return None
        for line in lines:
            fields = line.split()
            if len(fields) < 4 or fields[2].lower() != f"{image.preferred + entry[0]:016x}":
                continue
            # Rust legacy mangling encodes each component with a decimal length.
            symbol = fields[1]
            if symbol.startswith("_ZN5winmm"):
                symbol = symbol[9:]
                names = []
                while match := re.match(r"(\d+)([A-Za-z_])", symbol):
                    length = int(match[1])
                    symbol = symbol[len(match[1]):]
                    name, symbol = symbol[:length], symbol[length:]
                    if re.fullmatch(r"h[0-9a-f]{16}", name):
                        break
                    if not re.fullmatch(r"\w+", name):
                        break
                    names.append(name)
                if names:
                    return "::".join(names)
    return None


class Trace:
    def __init__(self, dump, folders):
        self.dump = dump
        self.folders = folders
        self.images = {}
        self.frames = []
        self.reason = ""
        self.parts = []
        self.proxy = next((m for m in dump.modules if m.name == "winmm.dll"
                           and dump.game and m.path.parent == dump.game.path.parent
                           and m.path.parent.name.lower() not in ("system32", "syswow64")), None)
        self.confirmed = False
        if self.proxy:
            try:
                image, _ = self.image(self.proxy)
                self.confirmed = bool(re.search(rb"HOI4 Script Extender [\d.]+, (Windows x64 module|single player only)",
                                                image.data))
            except ValueError:
                pass
        self.walk()

    def image(self, module):
        if module not in self.images:
            # Never follow paths supplied by a dump, including UNC shares.
            if (not re.fullmatch(r"[\w .()+-]+\.(exe|dll)", module.name)
                    or re.match(r"^(con|prn|aux|nul|com\d|lpt\d)\s*\.", module.name)):
                raise ValueError("invalid module name")
            reason = "no matching image"
            for folder in self.folders:
                path = folder / module.name
                try:
                    image = Image(path.read_bytes(), module)
                except OSError:
                    continue
                except ValueError as exc:
                    reason = str(exc)
                    continue
                self.images[module] = image, path
                break
            else:
                raise ValueError(f"{module.name}: {reason}")
        return self.images[module]

    def walk(self):
        regs = self.dump.regs.copy()
        address = self.dump.pc
        for depth in range(128):
            module = self.dump.module(address)
            if not module:
                self.reason = "the address is outside all recorded modules"
                return
            rva = address - module.base
            # A saved return address may sit just past the calling function.
            pc = rva - bool(depth)
            self.frames.append(f"{module.name}+0x{rva:x}")
            if module == self.proxy:
                self.parts.append(f"winmm.dll+0x{rva:x}")
            try:
                if not depth and regs[16] != address:
                    raise ValueError("the exception and saved instruction addresses disagree")
                image, path = self.image(module)
                if module == self.proxy and self.confirmed:
                    try:
                        part = part_name(path.with_suffix(".map"), image, pc, module.stamp)
                    except OSError:
                        part = None
                    if part:
                        self.parts[-1] += f" ({part})"
                old = regs[4]
                address = unwind(image, pc, regs, self.dump.word, not depth)
                if regs[4] <= old:
                    raise ValueError("the stack pointer did not advance")
                if not address:
                    return
            except ValueError as exc:
                self.reason = str(exc)
                return
        self.reason = "the chain reached 128 frames"

    def category(self):
        m = self.dump.module(self.dump.pc)
        if not m:
            return "unknown code"
        if m == self.dump.game:
            return "the game"
        if m == self.proxy:
            return "the extender" if self.confirmed else "a possible extender"
        if m.name.startswith(("nvwgf", "nvldum", "nvoglv", "nvd3dum", "nvcompiler",
                              "atidxx", "atio6", "amdxx", "amdxc", "amdvlk", "aticfx",
                              "igd10", "igd12", "igdum", "ig9icd", "igc64", "igvk", "igxel")):
            return "a graphics driver"
        return "another module"


def fault(dump):
    label = {0xc0000005: "Access violation", 0xc00000fd: "Stack overflow",
             0xc0000094: "Integer division by zero", 0xc000001d: "Illegal instruction",
             0xc0000374: "Heap corruption", 0xc0000409: "Fail-fast exception",
             0x80000003: "Breakpoint", 0xe06d7363: "C++ exception"}.get(dump.code, "Exception")
    if dump.code == 0xc0000005 and dump.access:
        mode, address = dump.access
        verb = {0: "reading", 1: "writing", 8: "executing"}.get(mode, "accessing")
        label += f" while {verb} 0x{address:x}"
    return f"{label} (0x{dump.code:08X})"


def crash_time(folder, dump):
    try:
        with (folder / "exception.txt").open(encoding="utf-8", errors="replace") as f:
            match = re.search(r"Date/Time:\s*(\d{4}-\d\d-\d\d \d\d:\d\d:\d\d)", f.read(1024))
            if match:
                return dt.datetime.fromisoformat(match[1])
    except (OSError, ValueError):
        pass
    return dt.datetime.fromtimestamp(dump.time) if dump.time else None


def log_tail(folder, name, dump, when):
    paths = [folder / "logs" / name, folder / name]
    if name == "hse.log" and dump.pid and dump.time and os.getenv("LOCALAPPDATA"):
        paths.append(Path(os.environ["LOCALAPPDATA"]) / "hoi4-script-extender" / name)
    for i, path in enumerate(paths):
        try:
            with path.open("rb") as f:
                if i == 2:
                    # The next game launch replaces the live log.
                    if not 0 <= dump.time - path.stat().st_mtime <= 86400:
                        continue
                    if f"start: pid {dump.pid},".encode() not in f.read(512):
                        continue
                size = f.seek(0, 2)
                f.seek(max(0, size - 65536))
                lines = f.read().decode("utf-8-sig", "replace").splitlines()
        except OSError:
            continue
        result = []
        age = "time unknown"
        for line in lines:
            if not line.strip():
                continue
            match = re.match(r"^\[?(\d\d:\d\d:\d\d)", line)
            if match and when:
                try:
                    t = dt.time.fromisoformat(match[1])
                except ValueError:
                    continue
                seconds = int((when - dt.datetime.combine(when.date(), t)).total_seconds())
                if seconds < -43200:
                    seconds += 86400
                age = f"{seconds}s before" if seconds >= 0 else None
            if age is not None:
                result.append(f"  {age} | {line}")
        if result:
            return "\n".join(result[-3:])
    return "  No matching lines available."


def report(path, images=()):
    folder = path.parent
    dump = Dump(path.read_bytes())
    folders = [folder, *images]
    steam = steam_game()
    if steam:
        folders.append(steam)
    if os.getenv("SystemRoot"):
        folders.append(Path(os.environ["SystemRoot"]) / "System32")
    trace = Trace(dump, folders)
    where = trace.frames[0] if trace.frames else f"0x{dump.pc:x}"
    kind = trace.category()
    lines = [f"{fault(dump)} in {kind} at {where}."]
    if trace.parts:
        who = "The extender" if trace.confirmed else "A game-local winmm.dll (possibly the extender)"
        lines.append(f"{who} appears in the chain at {', '.join(trace.parts)}.")
    elif trace.proxy:
        who = "The extender" if trace.confirmed else "A game-local winmm.dll (possibly the extender)"
        lines.append(f"{who} was loaded but does not appear in the recovered frames.")
    else:
        lines.append("The dump lists no game-local extender in the process.")
    when = crash_time(folder, dump)
    lines.append(f"Last activity before {when or 'an unknown crash time'} (local time):")
    for name in ("error.log", "hse.log"):
        lines.extend([name, log_tail(folder, name, dump, when)])
    lines.append("Calls from the fault back to its callers:")
    lines.extend(f"  {i}. {frame}" for i, frame in enumerate(trace.frames, 1))
    if trace.reason:
        lines.append(f"  Unwinding stopped: {trace.reason}.")
    if trace.parts and not trace.confirmed:
        tip = "Check whether the winmm.dll beside hoi4.exe belongs to the extender."
    elif trace.parts:
        tip = "Repeat the same steps with the extender disabled and compare the fault address."
    elif kind == "a graphics driver":
        tip = "Try the same scene with another renderer in the launcher."
    elif "image" in trace.reason or "different build" in trace.reason:
        tip = "Run this reader again with the matching executable or DLL beside the dump."
    else:
        tip = "Repeat the same steps without the mod to check whether the fault follows it."
    return "\n".join(lines + [tip])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", nargs="?", type=Path, help="crash folder or dump (default: newest in Documents)")
    parser.add_argument("--images", action="append", type=Path, default=[], help="folder of matching executables or DLLs")
    args = parser.parse_args()
    try:
        path = args.folder or latest()
        if path.is_dir():
            path = max(path.glob("*.dmp"), default=None, key=lambda p: p.stat().st_mtime)
            if not path:
                raise ValueError("no .dmp file in this folder")
        print(report(path, args.images))
    except (ValueError, OSError, OverflowError) as exc:
        print(f"Cannot read crash: {exc}.", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
