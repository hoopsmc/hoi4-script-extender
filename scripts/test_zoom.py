"""Offline checks for a material opt-in and its unextended fallback."""
from pathlib import Path
import runpy
import unittest

generate = runpy.run_path(str(Path(__file__).with_name("zoom.py")))["generate"]

SOURCE = """Includes = { "standardfuncsgfx.fxh" }
PixelShader = {
    MainCode PixelBeacon
    [[
        float4 main() : PDX_COLOR {
            float3 lit = float3(1,1,1);
            float opacity = 0.6f;
            return float4( lit, opacity );
        }
    ]]
}
BlendState Translucent
{
    BlendEnable = yes
    SourceBlend = "SRC_ALPHA"
    DestBlend = "INV_SRC_ALPHA"
}
Effect Beacon
{
    PixelShader = "PixelBeacon"
    BlendState = "Translucent"
}
Effect BeaconShadow
{
    PixelShader = "PixelPdxMeshNoShadow"
}
"""


class Zoom(unittest.TestCase):
    def test_insert_into_one_material_and_keep_the_original_alpha(self):
        for direction in ("near", "far"):
            out = generate(SOURCE, "Beacon", direction, 160, 500)
            self.assertIn("in MainCode PixelBeacon\nfind\nreturn float4( lit, opacity );", out)
            self.assertEqual(out.count("return float4( lit, opacity );"), 2)
            self.assertIn("#ifdef HSE_ZOOM_AVAILABLE", out)
            self.assertIn("opacity * ( ", out)
            self.assertIn("hse_zoom( 160.0f, 500.0f )", out)
            self.assertEqual("1.0f - hse_zoom" in out, direction == "near")
            self.assertIn("clip( hseZoomAlpha - 0.001f );", out)

    def test_refuse_shared_opaque_shadowed_or_ambiguous_materials(self):
        for source in (SOURCE.replace("BlendEnable = yes", "BlendEnable = no"),
                       SOURCE.replace("PixelPdxMeshNoShadow", "OpaqueShadow"),
                       SOURCE + '\nEffect Duplicate\n{\nPixelShader = "PixelBeacon"\n}\n',
                       SOURCE + '\nreturn float4(lit,opacity);\n',
                       SOURCE.replace("float3 lit", "return invalid;\nfloat3 lit")):
            with self.assertRaises(ValueError):
                generate(source, "Beacon", "near", 100, 400)
        for args in (("Beacon", "near", 300, 300), ("Beacon", "mid", 0, 100),
                     ("Beacon", "far", 700, 100), ("Beacon\nend", "near", 0, 100)):
            with self.assertRaises(ValueError):
                generate(SOURCE, *args)


if __name__ == "__main__":
    unittest.main()
