"""Read one fixed, named lesson button from Agent Tools gui_render layout exports."""
import argparse
import json
from pathlib import Path
import re


def require(value, message):
    if not value:
        raise ValueError(message)


def rect(box):
    xywh = tuple(box[k] for k in ("x", "y", "width", "height"))
    require(all(type(v) is int for v in xywh) and min(xywh[2:]) > 0, "Invalid pixel rectangle")
    return xywh


def contains(outer, inner):
    a, b, w, h = outer
    x, y, width, height = inner
    return a <= x and b <= y and x + width <= a + w and y + height <= b + h


def target(document, window, name):
    """Return client size and rectangle. Never infer the current game window."""
    scene = document["scene"]
    require(scene["windowName"] == window, "Window does not match the lesson")
    require(re.fullmatch(r"[a-z0-9_]{1,80}", name), "Invalid button name")
    scenario = scene["scenario"]
    require(scenario["uiScale"] == 1 and not scenario.get("scrollOffsets"),
            "Use the unscrolled, scale 1 layout")
    size = scene["resolution"]
    require(scenario["resolution"] == size, "Conflicting resolutions")
    w, h = size["width"], size["height"]
    require(all(type(n) is int and 0 < n <= 32768 for n in (w, h)), "Invalid resolution")
    elements = scene["elements"]
    by_id = {e["id"]: e for e in elements}
    require(len(by_id) == len(elements), "Duplicate element ID")
    matches = [e for e in elements if e.get("name") == name]
    require(len(matches) == 1, "Button missing or ambiguous")
    button = matches[0]
    require(button["elementType"] == "buttonType" and button["clickable"] is True
            and button["clickThrough"] is False and button["enablement"] == "enabled",
            "A clickable, enabled button is required")
    box = rect(button["rect"])
    require(contains((0, 0, w, h), box), "Button falls outside the client")
    item = button
    seen = set()
    while True:
        require(item["id"] not in seen, "Cyclic parent chain")
        seen.add(item["id"])
        require(item["visible"] is True and item["visibilityStatus"] == "shown"
                and item["clipped"] is False, "Hidden, unresolved or clipped element")
        if item.get("clipRect") is not None:
            require(contains(rect(item["clipRect"]), box), "Button outside parent clip")
        if item.get("scrollHost"):
            require(all(t["visible"] is False for t in item["scrollHost"]["tracks"]),
                    "A scrolling control needs live geometry")
        parent = item.get("parentId")
        if not parent:
            require(item.get("name") == window, "Button is outside the named window")
            return w, h, *box
        item = by_id[parent]


def rows(window, name, files):
    layouts = {}
    for path in files:
        row = target(json.loads(path.read_bytes()), window, name)
        require(row[:2] not in layouts, "Duplicate client size")
        layouts[row[:2]] = " ".join(map(str, (name, *row)))
    return "\n".join(layouts[key] for key in sorted(layouts))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("window")
    parser.add_argument("button")
    parser.add_argument("layout", type=Path, nargs="+")
    args = parser.parse_args()
    try:
        print(rows(args.window, args.button, args.layout))
    except (OSError, KeyError, TypeError, ValueError, AttributeError) as error:
        parser.error(f"Cannot bind the guide button in this layout ({error})")


if __name__ == "__main__":
    main()
