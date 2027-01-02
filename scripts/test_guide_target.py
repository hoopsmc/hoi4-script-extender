"""Offline checks for guide_target, without a desktop or game."""
import copy
import unittest

from guide_target import target


class GuideButton(unittest.TestCase):
    def setUp(self):
        size = {"width": 1600, "height": 900}
        shown = {"visible": True, "visibilityStatus": "shown", "clipped": False}
        panel = dict(shown, id="p", name="panel")
        button = dict(shown, id="b", parentId="p", name="relations_tab_button",
                      elementType="buttonType", clickable=True, clickThrough=False,
                      enablement="enabled", rect=dict(x=40, y=250, width=256, height=32))
        self.scene = dict(windowName="panel", resolution=size, elements=[panel, button],
                          scenario=dict(uiScale=1, resolution=size.copy()))

    def read(self, scene):
        return target({"scene": scene}, "panel", "relations_tab_button")

    def test_exact_export(self):
        self.assertEqual(self.read(self.scene), (1600, 900, 40, 250, 256, 32))

    def test_reject_unsafe_layouts(self):
        for part, fields in [
            ("scenario", dict(uiScale=1.5)), ("scenario", dict(scrollOffsets={"p": 5})),
            ("scenario", dict(resolution=dict(width=1920, height=1080))),
            (0, dict(visible=False)), (0, dict(parentId="b")), (0, dict(clipped=True)),
            (0, dict(clipRect=dict(x=41, y=0, width=320, height=300))),
            (1, dict(enablement="disabled")), (1, dict(clickThrough=True)),
            (1, dict(rect=dict(x=1580, y=250, width=256, height=32))),
        ]:
            with self.subTest(part=part, fields=fields), self.assertRaises(ValueError):
                scene = copy.deepcopy(self.scene)
                item = scene[part] if isinstance(part, str) else scene["elements"][part]
                item.update(fields)
                self.read(scene)
        self.scene["elements"].append(dict(self.scene["elements"][1], id="duplicate"))
        with self.assertRaises(ValueError):
            self.read(self.scene)


if __name__ == "__main__":
    unittest.main()
