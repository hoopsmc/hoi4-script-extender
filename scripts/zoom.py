"""Fade a placed object's own alpha-blended material with the camera."""
import argparse
from pathlib import Path
import re

NAME = r"[A-Za-z_][A-Za-z_0-9]*"
CHANNEL = rf"{NAME}(?:\.[rgba]{{1,4}})?"
RETURN = re.compile(rf"(?m)^[ \t]*return[ \t]+float4\(\s*({CHANNEL})\s*,\s*({CHANNEL})\s*\);[ \t]*$")


def unique(matches, description):
    matches = list(matches)
    if len(matches) != 1:
        raise ValueError(f"expected exactly one {description}, found {len(matches)}")
    return matches[0]


def generate(source, material, direction, near, far):
    """Emit an insertion only. The existing material remains the fallback."""
    if not re.fullmatch(NAME, material) or len(material) > 60:
        raise ValueError("use a shader effect name")
    if direction not in ("near", "far") or not (0 <= near < far <= 100000):
        raise ValueError("use near or far and two increasing heights in 0..100000")
    source = source.replace("\r", "")
    if '"standardfuncsgfx.fxh"' not in source:
        raise ValueError("material must include standardfuncsgfx.fxh")
    effects = re.findall(r"(?ms)^Effect\s+(\w+)\s*\{(.*?)^\s*\}", source)
    def field(body, key):
        return unique(re.findall(rf'\b{key}\s*=\s*"({NAME})"', body), key)
    body = unique((s for name, s in effects if name == material), material)
    pixel = field(body, "PixelShader")
    if sum(bool(re.search(rf'\bPixelShader\s*=\s*"{pixel}"', s)) for _, s in effects) != 1:
        raise ValueError("select a dedicated pixel entry, shared materials would change too")
    shadow = unique((s for name, s in effects if name == material + "Shadow"), "shadow pass")
    if field(shadow, "PixelShader") != "PixelPdxMeshNoShadow":
        raise ValueError("the object needs a no-shadow companion pass")
    blend = field(body, "BlendState")
    blend_body = unique(re.findall(rf"(?ms)^BlendState\s+{blend}\s*\{{(.*?)^\s*\}}", source), "blend state")
    if (not re.search(r"\bBlendEnable\s*=\s*yes\b", blend_body)
            or field(blend_body, "SourceBlend") != "SRC_ALPHA"
            or field(blend_body, "DestBlend") != "INV_SRC_ALPHA"):
        raise ValueError("select a material that blends source alpha")
    anchor, code = unique(re.findall(
        rf"(?ms)^[ \t]*(MainCode[ \t]+{pixel})[ \t]*\n\s*\[\[(.*?)\]\]", source), "pixel entry")
    statement = unique(RETURN.finditer(code), "return float4(colour, opacity) on its own line")
    if len(re.findall(r"\breturn\b", code)) != 1 or "hseZoomAlpha" in code:
        raise ValueError("use a single unmodified return path")
    original = statement.group(0).strip()
    if sum("".join(line.split()) == "".join(original.split()) for line in source.splitlines()) != 1:
        raise ValueError("the return statement must be unique in the active shader")
    rgb, alpha = statement.groups()
    scale = "1.0f - " if direction == "near" else ""
    return f"""file gfx/FX/pdxmesh.shader
together
part zoom_{material.lower()}
in {anchor}
find
{original}
replace
#ifdef HSE_ZOOM_AVAILABLE
            float hseZoomAlpha = {alpha} * ( {scale}hse_zoom( {near}.0f, {far}.0f ) );
            clip( hseZoomAlpha - 0.001f );
            return float4( {rgb}, hseZoomAlpha );
#else
            {original}
#endif
end
"""


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("shader", type=Path, help="effective gfx/FX/pdxmesh.shader")
    parser.add_argument("material", help="dedicated Effect name used by the object")
    parser.add_argument("direction", choices=("near", "far"), help="where the object remains visible")
    parser.add_argument("near", type=int)
    parser.add_argument("far", type=int)
    parser.add_argument("--out", type=Path, required=True, help="new file under hse/insertions")
    args = parser.parse_args()
    try:
        text = generate(args.shader.read_text(encoding="utf-8-sig"), args.material,
                        args.direction, args.near, args.far)
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with args.out.open("x", encoding="utf-8", newline="\n") as out:
            out.write(text)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(f"Wrote {args.out}")


if __name__ == "__main__":
    main()
