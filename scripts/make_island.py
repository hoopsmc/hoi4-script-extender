"""Makes the simple island of the map demo: a mesh and three small textures. Everything is computed here."""
import math
import os
import struct

HERE = os.path.dirname(os.path.abspath(__file__))
OUT = os.path.join(HERE, "..", "demo-mod", "hse_map_demo", "gfx", "models", "hse_demo_island")
RINGS, SPOKES = 14, 64


def height(r, a):
    """Radius 0 to 1 and angle to height. Below zero is the part that stays under water."""
    if r > 0.85:
        return -0.25 * (r - 0.85) / 0.15
    ridge = 1 + 0.25 * math.sin(3 * a + 1) + 0.12 * math.sin(7 * a)
    return 0.3 * (1 - (r / 0.85) ** 1.4) * (1 - r + r * ridge)


def coast(a):
    return 1 + 0.13 * math.sin(2 * a + 0.6) + 0.07 * math.sin(5 * a) + 0.04 * math.sin(11 * a + 2)


def point(ring, spoke):
    r, a = ring / RINGS, 2 * math.pi * spoke / SPOKES
    x = r * coast(a)
    return x * math.cos(a) * 1.3, height(r, a), x * math.sin(a) * 0.8


def unit(v):
    length = math.sqrt(sum(c * c for c in v)) or 1
    return [c / length for c in v]


def mesh():
    p, n, ta, uv, tri = [], [], [], [], []
    for ring in range(RINGS + 1):
        for spoke in range(SPOKES + 1):
            here = point(ring, spoke)
            e = 0.02
            a = 2 * math.pi * spoke / SPOKES
            r = max(ring / RINGS, e)
            slope = (height(r + e, a) - height(r - e, a)) / (2 * e)
            p += here
            n += unit((-slope * math.cos(a), 1, -slope * math.sin(a)))
            ta += [1, 0, 0, 1]
            uv += [spoke / SPOKES, min(max(1 - (here[1] + 0.05) / 0.4, 0.02), 0.98)]
    for ring in range(RINGS):
        for spoke in range(SPOKES):
            a = ring * (SPOKES + 1) + spoke
            b = a + SPOKES + 1
            tri += [a, a + 1, b, b, a + 1, b + 1]
    return p, n, ta, uv, tri


def prop(name, kind, values):
    head = b"!" + bytes([len(name)]) + name.encode() + kind.encode() + struct.pack("<i", len(values))
    if kind == "s":
        return head + b"".join(struct.pack("<i", len(v) + 1) + v.encode() + b"\0" for v in values)
    return head + struct.pack("<%d%s" % (len(values), kind), *values)


def node(depth, name):
    return b"[" * depth + name.encode() + b"\0"


def write_mesh(path):
    p, n, ta, uv, tri = mesh()
    low = [min(p[i::3]) for i in range(3)]
    high = [max(p[i::3]) for i in range(3)]
    data = b"@@b@" + prop("pdxasset", "i", [1, 0]) + node(1, "object") + node(2, "island") + node(3, "mesh")
    data += prop("p", "f", p) + prop("n", "f", n) + prop("ta", "f", ta) + prop("u0", "f", uv) + prop("tri", "i", tri)
    data += node(4, "aabb") + prop("min", "f", low) + prop("max", "f", high)
    data += node(4, "material") + prop("shader", "s", ["PdxMeshAdvanced"]) + prop("diff", "s", ["island_d.dds"])
    data += prop("n", "s", ["island_n.dds"]) + prop("spec", "s", ["island_s.dds"]) + node(1, "locator")
    with open(path, "wb") as f:
        f.write(data)


def write_dds(path, size, colour):
    """An uncompressed picture, blue green red alpha."""
    head = struct.pack("<4s7I44x", b"DDS ", 124, 0x100F, size, size, size * 4, 0, 0)
    head += struct.pack("<2I4s5I", 32, 0x41, b"\0" * 4, 32, 0xFF0000, 0xFF00, 0xFF, 0xFF000000)
    head += struct.pack("<5I", 0x1000, 0, 0, 0, 0)
    with open(path, "wb") as f:
        f.write(head + b"".join(bytes(colour(x, y)) for y in range(size) for x in range(size)))


def ground(x, y):
    high = 1 - y / 63
    grain = (x * 37 + y * 91 + x * y * 13) % 17 - 8
    steps = [(0.0, (120, 170, 190)), (0.17, (130, 185, 205)), (0.24, (60, 115, 90)), (0.6, (50, 90, 80)), (0.75, (95, 100, 105)),
             (1.01, (150, 155, 160))]
    for (a, low), (b, up) in zip(steps, steps[1:]):
        if a <= high < b:
            t = (high - a) / (b - a)
            return [min(max(int(p + (q - p) * t) + grain, 0), 255) for p, q in zip(low, up)] + [255]
    return [150, 155, 160, 255]


def main():
    os.makedirs(OUT, exist_ok=True)
    write_mesh(os.path.join(OUT, "island.mesh"))
    write_dds(os.path.join(OUT, "island_d.dds"), 64, ground)
    # Normal and gloss pictures of the game keep their directions in green and alpha. This is "flat" and "matt".
    write_dds(os.path.join(OUT, "island_n.dds"), 4, lambda x, y: (128, 128, 128, 128))
    write_dds(os.path.join(OUT, "island_s.dds"), 4, lambda x, y: (0, 10, 0, 20))


if __name__ == "__main__":
    main()
