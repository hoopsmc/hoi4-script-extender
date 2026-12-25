"""Turns a mod author's changed hoi4.exe into one native part (docs/INTERFACE.md, native parts). Reads both files as data.

    py make_native.py <hoi4.exe> <changed.exe> <out.hsn> [--library file.dll] [--off module] [--chain field:from:place]

The part holds the author's own code and places, never bytes of the game: those are only named by a check."""
import argparse, bisect, hashlib, struct


class PE:
    def __init__(self, path):
        self.b = b = open(path, "rb").read()
        e, = struct.unpack_from("<I", b, 60)
        count, = struct.unpack_from("<H", b, e + 6)
        size, = struct.unpack_from("<H", b, e + 20)
        self.base, = struct.unpack_from("<Q", b, e + 48)
        self.size, = struct.unpack_from("<I", b, e + 80)
        self.dirs = [struct.unpack_from("<II", b, e + 136 + 8 * i) for i in range(16)]
        self.sections = []
        for i in range(count):
            vs, va, rs, ro = struct.unpack_from("<IIII", b, e + 24 + size + 40 * i + 8)
            flags, = struct.unpack_from("<I", b, e + 24 + size + 40 * i + 36)
            self.sections.append((va, vs, ro, rs, flags))

    def off(self, rva):
        return next(ro + rva - va for va, vs, ro, rs, _ in self.sections if va <= rva < va + max(vs, rs))

    def rva(self, off):
        return next((va + off - ro for va, vs, ro, rs, _ in self.sections if ro <= off < ro + rs), None)

    def is_code(self, rva):
        return any(va <= rva < va + vs and flags & 0x20000000 for va, vs, _, _, flags in self.sections)

    def text(self, rva):
        o = self.off(rva)
        return self.b[o:self.b.index(b"\0", o)].decode()

    def imports(self, library):
        r, out = self.dirs[1][0], {}
        while True:
            names, _, _, name, slots = struct.unpack_from("<IIIII", self.b, self.off(r))
            r += 20
            if not name:
                return out
            k = 0
            while self.text(name).lower() == library.lower():
                v, = struct.unpack_from("<Q", self.b, self.off(names or slots) + 8 * k)
                if not v:
                    break
                out[slots + 8 * k] = self.text(v + 2)
                k += 1

    def unwind(self):
        r, n = self.dirs[3]
        return {struct.unpack_from("<III", self.b, self.off(r) + 12 * i) for i in range(n // 12)}


def fnv(data):
    s = 0x811C9DC5
    for x in data:
        s = (s ^ x) * 0x01000193 & 0xFFFFFFFF
    return "%08x" % s


def runs(a, b, first):
    out = []
    for i in range(first, len(a), 4096):
        if a[i:i + 4096] != b[i:i + 4096]:
            for j in range(i, min(i + 4096, len(a))):
                if a[j] != b[j]:
                    if out and out[-1][1] == j: out[-1][1] = j + 1
                    else: out.append([j, j + 1])
    return out


def main():
    p = argparse.ArgumentParser()
    p.add_argument("game"); p.add_argument("changed"); p.add_argument("out")
    p.add_argument("--library"); p.add_argument("--off", action="append", default=[]); p.add_argument("--chain")
    args = p.parse_args()
    game, new = PE(args.game), PE(args.changed)
    lines = ["native 1", "build " + hashlib.sha256(game.b).hexdigest()] + ["off " + x for x in args.off]
    stubs = {}
    if args.library:
        name = args.library.replace("\\", "/").split("/")[-1]
        lines.append("library %s %s" % (name, hashlib.sha256(open(args.library, "rb").read()).hexdigest()))
        slots = new.imports(name)
        for va, vs, ro, rs, _ in new.sections:                        # jmp [slot]: the way into the library
            if va >= game.size:
                for i in range(ro, ro + rs - 5):
                    if new.b[i:i + 2] == b"\xff\x25":
                        slot = va + i - ro + 6 + struct.unpack_from("<i", new.b, i + 2)[0]
                        if slot in slots: stubs[va + i - ro] = slots[slot]
    header = min(s[2] for s in game.sections if s[2])
    done = set()
    writes, changed = [], runs(game.b, new.b, header)
    whole = []                                                       # a distance or an address changes as a whole
    known = [int(x, 16) for x in args.chain.split(":")] if args.chain else None
    for s, e in changed:
        rva = game.rva(s)
        assert rva is not None and game.rva(e - 1) == rva + e - 1 - s
        if not game.is_code(rva):
            at = rva & ~7
            if at in done: continue
            done.add(at)
            old, now = (struct.unpack_from("<Q", f.b, f.off(at))[0] - f.base for f in (game, new))
            assert 0 < old < game.size and now >= game.size, hex(at)
            if stubs: lines.append("entry %x %x %s" % (at, old, stubs[now]))
            else: lines.append("pointer %x %x %x" % (at, old, now))
            continue
        # Every distance in or around it that leads to one of the ways into the library.
        for f in range(rva - 3, rva + e - s) if stubs else ():
            if f in done or not game.is_code(f) or not game.is_code(f + 3): continue
            to = f + 4 + struct.unpack_from("<i", new.b, new.off(f))[0]
            if to in stubs:
                done.add(f); o = game.off(f)
                lines.append("call %x %s %s" % (f, fnv(game.b[o:o + 4]), stubs[to]))
        if known and known[2] <= rva < known[2] + 4:
            s, e = game.off(known[2]), game.off(known[2]) + 4
        writes.append((s, e))
    merged = []
    for s, e in sorted(set(writes)):
        if merged and s <= merged[-1][1]: merged[-1][1] = max(e, merged[-1][1])
        else: merged.append([s, e])
    calls = {game.off(f) + i for f in done if game.is_code(f) for i in range(4)}
    for s, e in merged:
        while s < e:
            if s in calls: s += 1; continue
            t = s
            while t < e and t not in calls: t += 1
            lines.append("write %x %s %s" % (game.rva(s), fnv(game.b[s:t]), new.b[s:t].hex()))
            s = t
    if not args.library:
        table, size = new.dirs[3]
        for va, vs, ro, rs, _ in new.sections:
            if va < game.size: continue
            data = bytearray(new.b[ro:ro + min(vs, rs)])
            if va <= table < va + vs: del data[table - va:]          # the game's own table with theirs added: only theirs, below
            i = 0
            while i < len(data):                                      # empty stretches stay out
                if any(data[i:i + 256]):
                    j = i
                    while j < len(data) and any(data[j:j + 256]): j += 256
                    lines.append("code %x %s" % (va + i, data[i:j].hex())); i = j
                else: i += 256
        lines += ["unwind %x %x %x" % x for x in sorted(new.unwind() - game.unwind())]
    if known:                                                        # the field must lead to what the game calls there
        field, start, place = known
        goal = place + 4 + struct.unpack_from("<i", game.b, game.off(place))[0]
        assert start + struct.unpack_from("<i", new.b, new.off(field))[0] == goal, "the chain field does not lead to %x" % goal
    if args.chain: lines.append("chain %x %x %x" % tuple(known))
    text = "\n".join(lines) + "\n"
    open(args.out, "w", encoding="ascii", newline="\n").write(text)
    print(args.out, len(text), {k: sum(x.startswith(k + " ") for x in lines) for k in ("code", "unwind", "write", "pointer", "call", "entry", "chain")})
    print(hashlib.sha256(text.encode()).hexdigest())


main()
