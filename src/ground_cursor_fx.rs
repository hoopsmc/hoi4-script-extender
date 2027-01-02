//! Use three spare floats in the existing 416-byte scene constants. No
//! additional binding, texture, pass or change to the user's files.
use super::super::{CAPTURE, INSERTION};

const SHAPE: &str = "float4x4 ViewProjectionMatrix float4x4 InvViewProjMatrix \
float4 vGBCamDistOverride_GBOutlineCutoff float4 vVirtualSunPos float4 vVirtualMoonPos \
float4 vSecondVirtualSunPos float4 vSecondVirtualMoonPos float3 vCamPos float HdrRange \
float3 vCamLookAtDir float vGlobalTime float4 vFoWOpacity_FoWTime_SnowMudFade_MaxGameSpeed \
float4 DayNight_Hour_SunDir float3 AmbientPosX float ShadowFadeFactor float3 AmbientNegX \
float FOWFadeFactor float3 AmbientPosY float MinMeshAlpha float3 AmbientNegY float NegFogMultiplier \
float3 AmbientPosZ float3 AmbientNegZ float CubemapIntensity float4 SunDiffuseIntensity \
float4 MoonDiffuseIntensity float GB_TextureHeight float SunSpecularIntensity";

// Three tagged, finite floats. A normal shader with no sender stays inert.
// The two callers use the same normalized, top-left client coordinates.
pub(super) const LAMP: &str = r#"
    #define HSE_CURSOR_AVAILABLE 1
    static float3 hseLampWorld = float3(0.0f, 0.0f, 0.0f);
    float hseLampAmount( bool darkLand )
    {
    #ifdef PDX_DIRECTX_11
        uint position = asuint( hseLampPos );
        uint style = asuint( hseLampData.x );
        uint tint = asuint( hseLampData.y );
        uint tag = position >> 26;
        if ( ( tag != 14u && ( tag & 56u ) != 16u ) || ( style >> 29 ) != 2u || ( tint >> 29 ) != 2u )
            return 0.0f;
        if ( ( ( style & 262144u ) != 0u ) != darkLand ) return 0.0f;
        return float( tint & 255u ) / 255.0f;
    #else
        return 0.0f;
    #endif
    }

    float3 hseLampScene( float3 scene, float2 uv )
    {
    #ifdef PDX_DIRECTX_11
        uint position = asuint( hseLampPos );
        uint style = asuint( hseLampData.x );
        uint packedTint = asuint( hseLampData.y );
        float2 lampUv = float2( ( position >> 13 ) & 8191u, position & 8191u ) / 8190.0f;
        float aspect = float( ( style >> 19 ) & 1023u ) / 128.0f;
        float radius = float( style & 2047u ) / 1080.0f;
        float softness = float( ( style >> 11 ) & 127u ) / 100.0f;
        float3 tint = float3( ( packedTint >> 22 ) & 127u, ( packedTint >> 15 ) & 127u,
                              ( packedTint >> 8 ) & 127u ) / 127.0f;
        uint tag = position >> 26;
        if ( ( tag & 56u ) == 16u )
            tint = float3( ( packedTint >> 16 ) & 15u, ( packedTint >> 12 ) & 15u, ( packedTint >> 8 ) & 15u ) / 15.0f;
        float d = length( ( uv - lampUv ) * float2( aspect, 1.0f ) );
        float inside = 1.0f - smoothstep( radius - max( 0.0009f, softness * radius ), radius, d );
        if ( lampUv.x > 1.0f ) inside = 0.0f;
        // A clear centre, coloured penumbra and a very dark outer field.
        float rim = 4.0f * inside * ( 1.0f - inside );
        float3 lit = scene * lerp( float3(1.0f, 1.0f, 1.0f), tint, 0.34f + 0.46f * rim );
        lit += tint * ( 0.025f + 0.075f * rim );
        return lerp( scene * 0.018f, lit, inside );
    #else
        return scene;
    #endif
    }

    float4 hseLampRestore( float4 scene, float2 uv )
    {
        float amount = hseLampAmount( false );
        if ( amount > 0.0f ) scene.rgb = lerp( scene.rgb, hseLampScene( scene.rgb, uv ), amount );
        return scene;
    }
"#;

pub(super) const DARK: &str = r#"
            float hseLocalLamp = hseLampAmount( true ) * hseCover * hseDrift / hseOurs;
            if ( hseLocalLamp > 0.0f && hseAltitude >= 0.0f )
            {
                float4 hseClip = mul( ViewProjectionMatrix, float4( hseLampWorld, 1.0f ) );
                if ( hseClip.w > 0.0001f )
                {
                    float2 hseUv = float2(0.5f, 0.5f) + float2(0.5f, -0.5f) * hseClip.xy / hseClip.w;
                    vColor = lerp( vColor, hseLampScene( hseBaseGround, hseUv ), hseLocalLamp );
                }
            }
"#;

const TINT: &str = "vColor = lerp( vColor, hseLand, hseWeight );";

pub(super) fn include(bytes: &[u8]) -> Option<Vec<u8>> {
    let source = std::str::from_utf8(bytes).ok()?;
    // The existing terrain effect already uses a local named hseLamp.
    if source.contains("HSE_CURSOR_AVAILABLE")
        || source.contains("hseLampPos")
        || source.contains("hseLampData")
        || !source.contains(INSERTION)
        || !source.contains(CAPTURE)
    {
        return None;
    }
    let (_, tail) = source.split_once("ConstantBuffer( 0, 0 )")?;
    let (_, tail) = tail.split_once('{')?;
    let (layout, _) = tail.split_once('}')?;
    if !layout
        .split(|c: char| c.is_whitespace() || c == ';')
        .filter(|s| !s.is_empty())
        .eq(SHAPE.split_whitespace())
    {
        return None;
    }
    let start = source.len() - tail.len();
    let pos = start + layout.find("AmbientPosZ;")? + "AmbientPosZ;".len();
    let end = start + layout.find("SunSpecularIntensity;")? + "SunSpecularIntensity;".len();
    let mut result = source.to_owned();
    result.insert_str(end, "\n\tfloat2 hseLampData;");
    result.insert_str(pos, "\n\tfloat hseLampPos;");
    result.insert_str(
        result.find(CAPTURE)? + CAPTURE.len(),
        "\t\thseLampWorld = vPos;\n",
    );
    result.insert_str(result.find(super::super::ALTITUDE)?, LAMP);
    let at = result.find(TINT)?;
    result.insert_str(at + TINT.len(), DARK);
    result.insert_str(at, "float3 hseBaseGround = vColor;\n\t\t\t");
    Some(result.into_bytes())
}

/// Wrap the last colour, preserving any existing tone map and vignette.
/// All menus, windows, tooltips and controls are drawn in later GUI passes.
pub(super) fn post(bytes: &[u8]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if !text.contains("\"standardfuncsgfx.fxh\"")
        || text.contains("hseLampRestore")
        || text.matches("float4 main( VS_OUTPUT_BLOOM Input )").count() != 1
    {
        return None;
    }
    let head = text.find("float4 main( VS_OUTPUT_BLOOM Input )")?;
    let end = head + text[head..].find("]]")?;
    let body = &text[head..end];
    let mut returns = body
        .lines()
        .filter(|l| l.trim_start().starts_with("return "));
    let line = returns.next()?;
    let expr = line
        .trim()
        .strip_prefix("return ")?
        .strip_suffix(';')?
        .trim();
    if returns.next().is_some()
        || !body.contains("Input.uv")
        || expr.is_empty()
        || expr.contains([';', '{', '}', '#'])
        || body.matches(line).count() != 1
    {
        return None;
    }
    let at = head + body.find(line)?;
    let replacement = format!(
        "\n#ifdef HSE_CURSOR_AVAILABLE\n\t\t\treturn hseLampRestore( {expr}, Input.uv );\n#else\n{line}\n#endif\n"
    );
    Some(
        [
            &bytes[..at],
            replacement.as_bytes(),
            &bytes[at + line.len()..],
        ]
        .concat(),
    )
}
