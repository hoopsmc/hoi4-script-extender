//! The ground of a state gets a tint, a glow, a pulse or a travelling light.
//!
//! State flags carry a strength from 20 to 90 percent. Clearing the flag restores the old look.
//!
//! The game already draws diagonal stripes over occupied land, from one colour and strength for each
//! province. This module writes its colours into that list right before the game paints it, so the
//! ground gets stripes in our colour, in every map mode.
//!
//! It also gives the game's ground shader a few lines of our own as the game reads it: a strength in
//! a reserved range is drawn as a new ground with a soft edge instead of stripes: black land under a
//! slow mist, ash with brown and black spots, or snow through which the land shows. Where those lines do not fit the file, the stripes stay.

use crate::build_table::{Build, Code, code};
use crate::flags;
use crate::hour::{self, stands};
use crate::log;
use crate::memory::{self, read};
use crate::stubs;
use crate::world;
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

#[path = "ground_light.rs"]
mod light;
#[path = "ground_front.rs"]
mod front;
#[cfg(feature = "scene")]
#[path = "ground_cursor.rs"]
pub(crate) mod cursor;
pub use light::CLOCK_LAYOUT;

/// The game's colours are blue, green, red and strength, from the lowest byte up: `0xAARRGGBB`.
pub const DARK: u32 = 0xb000_0000;
pub const BURNED: u32 = 0xd05a_1e08;
pub const FROST: u32 = 0xc8f5_f5f5;
/// The actual colours for the ordinary stripe fallback.
pub const GLOW_RED: u32 = 0x80ff_0000;
pub const GLOW_BLUE: u32 = 0x8000_30ff;
pub const GLOW_GOLD: u32 = 0x80ff_c01a;
pub const GLOW_GREEN: u32 = 0x8010_ef5e;
pub const GLOW_VIOLET: u32 = 0x80ae_41ff;
pub const GLOW_WHITE: u32 = 0x80f5_faff;
/// Reserved for the separate river pass. The still-strength byte is shared.
/// The middle and low bytes belong to the river and have no ground meaning.
pub const RIVER_RED: u8 = 216;
const LIGHTS: [(&str, u32); 6] = [
    ("red", GLOW_RED), ("blue", GLOW_BLUE), ("gold", GLOW_GOLD),
    ("green", GLOW_GREEN), ("violet", GLOW_VIOLET), ("white", GLOW_WHITE),
];
const SPEEDS: [u32; 8] = [250, 500, 750, 1000, 1500, 2000, 3000, 4000];

/// The shader that draws the list, the start of its function and the line our lines follow.
pub const SHADER: &str = "\\gfx\\fx\\standardfuncsgfx.fxh";
pub const FUNCTION: &str = "void secondary_color_mask(";
/// What our lines use of the function.
pub const NAMES: [&str; 5] = ["vColor", "vNormal", "vUV", "TexMaskSampler", "vBloomAlpha"];
/// Our lines follow the one that fills this.
pub const AFTER: &str = "vColorMask =";

/// Strengths with a meaning of their own: eight drifting ones, then eight still ones. A step is a
/// tint of 20 percent plus 10 for each step.
const DRIFTING: u32 = 238;
const STILL: u32 = 246;

// A writable static in HLSL belongs to a single invocation. Capture the
// terrain's interpolated height before even an early exit from ApplySnow.
// Other passes start with no height. No new shader input or sampler.
pub const ALTITUDE: &str = "static float hseAltitude = -1.0f;\n\t";
pub const CAPTURE: &str = "\n\t\thseAltitude = vPos.y * 10.0f;\n";

/// Stands before the function: smooth noise from 0 to 1.
pub const HELPER: &str = r#"
	#define HSE_ZOOM_AVAILABLE 1
	#define HSE_MASK_TEXEL 1
	// At a texel centre UNORM is within 0.00002 of the original byte.
	// Linearised pulse red (198) is only 0.0014 above 144.
	#define HSE_BYTE_EPSILON 0.0001f
	// This texture contains byte codes, not display colours. A normalised
	// view returns the bytes directly. A linearising view turns 90 (ash)
	// into 26 (blue weather light) and 216 (water) into 175. Undo the
	// transfer at the texel centre before interpreting any packed field.
	float4 hse_mask_texel( float4 cell )
	{
		float alpha = floor( cell.a * 255.0f + 0.5f );
		if ( alpha > 253.0f || ( alpha < 238.0f && ( alpha != 0.0f || cell.g < 0.25f ) ) ) return cell;
		float3 raw = saturate( cell.rgb ) * 255.0f;
		float3 nearest = floor( raw + 0.5f );
		float3 error = abs( raw - nearest );
		if ( max( error.r, max( error.g, error.b ) ) > HSE_BYTE_EPSILON )
		{
			float3 srgb = lerp( cell.rgb * 12.92f, 1.055f * pow( saturate( cell.rgb ), 1.0f / 2.4f ) - 0.055f,
				step( 0.0031308f, cell.rgb ) );
			nearest = floor( saturate( srgb ) * 255.0f + 0.5f );
		}
		if ( alpha == 0.0f )
		{
			if ( nearest.r >= 160.0f ) nearest = nearest.bgr;
			if ( nearest.r >= 128.0f && nearest.r < 144.0f && nearest.g >= 152.0f && nearest.g < 160.0f
				&& nearest.b >= 160.0f && nearest.b < 176.0f )
				return float4( 216.0f, nearest.g - 152.0f, ( nearest.r - 128.0f ) * 16.0f + nearest.b - 160.0f, 246.0f ) / 255.0f;
			return cell;
		}
		// The engine stores B,G,R,A. Only reverse a raw RGBA upload when
		// its palette signature rules out an ordinary BGRA texture view.
		if ( ( alpha == 246.0f && nearest.b == 216.0f && nearest.g < 8.0f && nearest.r != 216.0f )
			|| ( nearest.r == 8.0f && nearest.g == 30.0f && nearest.b == 90.0f )
			|| ( alpha >= 246.0f && nearest.r < 16.0f && nearest.b >= 16.0f && nearest.b < 216.0f ) )
			nearest = nearest.bgr;
		return float4( nearest, alpha ) / 255.0f;
	}

	float hse_zoom( float nearHeight, float farHeight )
	{
		return smoothstep( nearHeight, max( nearHeight + 0.001f, farHeight ), vCamPos.y );
	}

	float hse_corner( float2 vCell )
	{
		// The same corner gives the same value from every side, else the picture falls into blocks.
		float2 vSmall = vCell - 128.0f * floor( vCell / 128.0f );
		return frac( sin( dot( vSmall, float2( 23.417f, 41.863f ) ) ) * 5271.337f );
	}

	float hse_noise( float2 vAt )
	{
		float2 vCell = floor( vAt );
		float2 vPart = vAt - vCell;
		vPart = vPart * vPart * ( 3.0f - 2.0f * vPart );
		float vTop = lerp( hse_corner( vCell ), hse_corner( vCell + float2( 1.0f, 0.0f ) ), vPart.x );
		float vLow = lerp( hse_corner( vCell + float2( 0.0f, 1.0f ) ), hse_corner( vCell + float2( 1.0f, 1.0f ) ), vPart.x );
		return lerp( vTop, vLow, vPart.y );
	}

	float3 hse_light( float index )
	{
		if ( index < 0.5f ) return float3( 1.0f, 0.0f, 0.0f );
		if ( index < 1.5f ) return float3( 0.0f, 48.0f, 255.0f ) / 255.0f;
		if ( index < 2.5f ) return float3( 255.0f, 192.0f, 26.0f ) / 255.0f;
		if ( index < 3.5f ) return float3( 16.0f, 239.0f, 94.0f ) / 255.0f;
		if ( index < 4.5f ) return float3( 174.0f, 65.0f, 255.0f ) / 255.0f;
		return float3( 245.0f, 250.0f, 255.0f ) / 255.0f;
	}

	// Each province knows its own place on the same repeating track. Ease
	// from one state into the next, including the last-to-first transition.
	float hse_wave( float place, float packedStep, float clockSeconds )
	{
		float count = floor( packedStep * 0.125f ) + 1.0f;
		if ( count < 1.5f ) return 1.0f; // A saved country event moves this one.
		float speed = packedStep - 8.0f * ( count - 1.0f );
		float seconds = speed < 4.0f ? 0.25f * ( speed + 1.0f )
			: ( speed < 6.0f ? 0.5f * ( speed - 1.0f ) : speed - 3.0f );
		float phase = frac( ( clockSeconds / seconds - place ) / count + 0.5f );
		return 1.0f - smoothstep( 0.10f, 0.90f, abs( phase - 0.5f ) * count );
	}

	// Wind is measured in world units. The mask stays fixed while detail
	// drifts through it. Zoom fades away the finest moving specks first.
	float hse_flakes( float2 p )
	{
		float2 cell = floor( p );
		float2 d = frac( p ) - 0.15f - 0.70f * float2( hse_corner( cell ), hse_corner( cell + 37.0f ) );
		d.y *= 2.5f;
		return 1.0f - smoothstep( 0.04f, 0.21f, length( d ) );
	}

	void hse_air( inout float3 ground, inout float bloom, float2 p, float4 air )
	{
		float t = vGlobalTime;
		float detail = 1.0f - hse_zoom( 95.0f, 430.0f );
		float2 wind = float2( 1.7f, -0.5f ) * t;
		float swell = hse_noise( ( p - wind ) * 0.055f );
		float thread = hse_noise( ( p - wind * 1.55f ) * float2( 0.13f, 0.32f ) );
		float bank = smoothstep( 0.30f, 0.86f, 0.68f * swell + 0.32f * thread );
		float fog = air.x * ( 0.32f + 0.40f * swell );
		float cloud = ( air.y + air.w ) * bank;
		float ash = air.z * ( 0.18f + 0.66f * bank );
		float storm = air.w * ( 0.19f + 0.26f * thread );
		float shadow = hse_noise( ( p - wind + float2( 4.0f, -2.0f ) ) * 0.055f );
		ground *= 1.0f - 0.25f * ( air.y + air.w ) * shadow;
		ground = lerp( ground, float3( 0.64f, 0.66f, 0.65f ), fog );
		ground = lerp( ground, float3( 0.85f, 0.86f, 0.86f ) * ( 0.66f + 0.34f * swell ), cloud );
		ground = lerp( ground, float3( 0.18f, 0.15f, 0.13f ) * ( 0.65f + thread ), ash );
		ground = lerp( ground, float3( 0.96f, 0.96f, 0.96f ), storm );
		if ( detail > 0.0f && air.z + air.w > 0.0f )
		{
			float2 gust = float2( p.x, p.y + p.x * 0.35f );
			float flurry = hse_flakes( gust * 0.80f - float2( 5.2f, 0.3f ) * t );
			flurry += 0.6f * hse_flakes( gust * 1.37f - float2( 8.6f, -0.4f ) * t );
			ground = lerp( ground, float3( 1.0f, 1.0f, 1.0f ), saturate( detail * air.w * flurry ) );
			float soot = hse_flakes( p.yx * 0.72f + float2( 1.7f, -0.9f ) * t );
			ground = lerp( ground, float3( 0.045f, 0.036f, 0.029f ), detail * air.z * soot );
		}
		bloom *= 1.0f - saturate( fog + cloud + ash + storm );
	}

	"#;

/// Our lines. `vGlobalTime` is the shader's own clock. The picture with the colours is read at 16
/// points around, each at the centre of one of its texels, so that no mixture of two codes is taken
/// for one of ours. The mask has one texel for each map pixel, our cells are two wide, and three
/// quarters into a cell is a texel centre. How many of them are ours, by distance, gives a soft edge on both sides of the border.
pub const INSERTION: &str = r#"
		float2 hseSize = float2( MAP_SIZE_X, MAP_SIZE_Y ) * 0.5f;
		float2 hseAt = vUV * hseSize;
		float2 hseFirst = floor( hseAt / 3.0f ) * 3.0f + 0.75f;
		float hseAll = 0.0001f;
		float hseOurs = 0.0f;
		float hseSteps = 0.0f;
		float hseDrift = 0.0f;
		float hseGlow = 0.0f;
		float hseEnergy = 0.0f;
		float4 hseAir = float4( 0.0f, 0.0f, 0.0f, 0.0f );
		float hseClimate = 0.0f;
		float hseSnow = 0.0f;
		float hseLine = 0.0f;
		float hsePulse = 0.5f - 0.5f * cos( vGlobalTime * 1.57079633f );
		float3 hseColor = float3( 0.0f, 0.0f, 0.0f );
		float3 hseGlowColor = float3( 0.0f, 0.0f, 0.0f );
		if ( vNormal.y > -4.0f )
		for ( int hseY = -1; hseY <= 2; ++hseY )
		{
			for ( int hseX = -1; hseX <= 2; ++hseX )
			{
				float2 hsePoint = hseFirst + 3.0f * float2( float( hseX ), float( hseY ) );
				float hseNear = max( 0.0f, 1.0f - length( hsePoint - hseAt ) / 5.0f );
				float4 hseCell = hse_mask_texel( tex2Dlod( TexMaskSampler, float4( hsePoint / hseSize, 0.0f, 0.0f ) ) );
				float hseStep = floor( hseCell.a * 255.0f + 0.5f ) - 238.0f;
				float hseIs = hseNear * step( 0.0f, hseStep ) * step( hseStep, 15.0f );
				float hseMoves = step( hseStep, 7.5f );
				hseAll += hseNear;
				float3 hseCode = floor( hseCell.rgb * 255.0f + 0.5f );
				// The river pass owns R=216. Never turn its payload into a
				// tint on the banks, even where it meets a coloured state.
				if ( hseStep >= 8.0f && hseCode.r == 216.0f ) hseIs = 0.0f;
				if ( hseIs > 0.0f && hseStep >= 8.0f && hseCode.r >= 16.0f && hseCode.r < 81.0f )
				{
					hseClimate += hseIs;
					float hseLamp = floor( ( hseCode.r - 16.0f ) / 5.0f );
					float hseMode = hseCode.r - 16.0f - 5.0f * hseLamp;
					float hseFloor = floor( hseCode.b / 64.0f );
					float hseBits = hseCode.b - 64.0f * hseFloor;
					float hseIce = floor( hseBits / 8.0f );
					float hseLimit = 95.0f + 30.0f * hseFloor;
					float hseHill = hseFloor < 0.5f ? 1.0f : smoothstep( hseLimit - 6.0f, hseLimit + 6.0f, hseAltitude );
					float hseSky = hseIs * hseHill * ( hseStep - 6.0f ) * 0.1f;
					if ( hseMode == 1.0f ) hseAir.x += hseSky;
					if ( hseMode == 2.0f ) hseAir.y += hseSky;
					if ( hseMode == 3.0f ) hseAir.z += hseSky;
					if ( hseMode == 4.0f ) hseAir.w += hseSky;
					if ( hseCode.g > 0.0f && hseAltitude >= 0.0f )
					{
						float hseIceWeight = hseIs * ( 2.0f + hseIce ) * 0.1f;
						hseSnow += hseIceWeight;
						hseLine += hseIceWeight * hseCode.g;
					}
					hseCode.r = 191.0f + hseLamp;
					hseStep = 8.0f + hseBits - 8.0f * hseIce;
					if ( hseLamp < 0.5f ) hseIs = 0.0f;
				}
				if ( hseIs > 0.0f && hseStep >= 8.0f && hseCode.r >= 192.0f && hseCode.r < 216.0f )
				{
					float hseStyle = floor( ( hseCode.r - 192.0f ) / 6.0f );
					float hseIndex = hseCode.r - 192.0f - 6.0f * hseStyle;
					float hseLevel = lerp( 0.30f, 0.62f, hsePulse );
					// Keep the two original glows. Gold and green hold their hue
					// through the trough. A pulse distinctly dims and recovers.
					if ( hseIndex == 2.0f || hseIndex == 3.0f ) hseLevel = lerp( 0.65f, 0.86f, hsePulse );
					if ( hseStyle == 1.0f ) hseLevel = lerp( 0.035f, 1.0f, hsePulse );
					if ( hseStyle == 2.0f ) hseLevel = 0.96f * hse_wave( hseCode.g, hseCode.b, vGlobalTime );
					if ( hseStyle == 3.0f )
					{
						float hseTint = floor( hseCode.b / 4.0f );
						float hseType = hseCode.b - 4.0f * hseTint;
						float hseRise = smoothstep( 0.0f, 255.0f, hseCode.g );
						if ( hseType == 0.0f ) hseLevel = 0.93f;
						if ( hseType == 2.0f ) hseLevel = lerp( 0.035f, 1.0f, hsePulse );
						if ( hseType == 3.0f ) hseLevel = 0.0f;
						hseLevel *= hseRise;
						if ( hseTint > 0.0f )
						{
							float hseKind = floor( ( hseTint - 1.0f ) / 8.0f );
							float hseDegree = hseTint - 1.0f - 8.0f * hseKind;
							hseOurs += hseIs;
							hseDrift += hseIs * ( 1.0f - step( 0.5f, hseKind ) );
							hseSteps += hseIs * ( ( hseDegree + 2.0f ) * hseRise - 2.0f );
							if ( hseKind == 1.0f ) hseColor += hseIs * float3( 245.0f, 245.0f, 245.0f ) / 255.0f;
							if ( hseKind == 2.0f ) hseColor += hseIs * float3( 90.0f, 30.0f, 8.0f ) / 255.0f;
						}
					}
					float hsePower = hseIs * hseLevel * ( hseStep - 6.0f ) / 9.0f;
					hseGlow += hseIs;
					hseEnergy += hsePower;
					hseGlowColor += hsePower * hse_light( hseIndex );
					hseIs = 0.0f;
				}
				hseOurs += hseIs;
				hseDrift += hseIs * hseMoves;
				hseSteps += hseIs * ( hseStep - 8.0f * ( 1.0f - hseMoves ) );
				hseColor += hseIs * hseCell.rgb;
			}
		}
		if ( hseOurs > 0.0f )
		{
			hseColor /= hseOurs;
			float hseStrength = 0.2f + 0.1f * hseSteps / hseOurs;
			float2 hseP = vUV * float2( MAP_SIZE_X, MAP_SIZE_Y );
			float hseCoarse = 2.0f * hse_noise( hseP * 0.16f ) - 1.0f;
			float hseFine = 1.2f * hse_noise( hseP * 0.55f ) + 0.8f * hse_noise( hseP * 1.7f ) - 1.0f;
			float hseCover = smoothstep( 0.12f, 0.52f, hseOurs / hseAll + 0.10f * hseCoarse + 0.10f * hseFine );
			float hseLight = dot( vColor, float3( 0.3f, 0.6f, 0.1f ) );
			// Burned: ash with brown and black spots. Frost: the light and dark of the land stays.
			float3 hseBurned = lerp( float3( 0.30f, 0.285f, 0.27f ), float3( 0.17f, 0.105f, 0.065f ), smoothstep( -0.2f, 0.7f, hseCoarse + 0.5f * hseFine ) );
			hseBurned = lerp( hseBurned, float3( 0.030f, 0.027f, 0.025f ), smoothstep( 0.05f, 0.65f, hseFine - 0.4f * hseCoarse ) );
			hseBurned *= 0.6f + 1.2f * hseLight;
			float3 hseFrost = hseColor * saturate( 0.50f + 1.1f * hseLight + 0.06f * hseFine );
			float hseCold = step( hseColor.r, hseColor.b );
			float3 hseLand = lerp( hseBurned, hseFrost, hseCold );
			hseStrength *= lerp( 1.0f, 0.9f, hseCold );
			// Dark: black land with a slow, faint mist.
			float hseMist = 0.5f + 0.5f * sin( hseP.x * 0.11f + vGlobalTime * 0.35f + 1.6f * sin( hseP.y * 0.09f ) )
				* sin( hseP.y * 0.13f - vGlobalTime * 0.22f );
			float3 hseDark = hseColor + vColor * 0.06f + float3( 0.012f, 0.011f, 0.020f ) * hseMist;
			hseLand = lerp( hseLand, hseDark, step( 0.5f, hseDrift / hseOurs ) );
			float hseWeight = saturate( hseStrength * hseCover );
			vBloomAlpha *= 1.0f - hseWeight;
			vColor = lerp( vColor, hseLand, hseWeight );
		}
		if ( hseSnow > 0.0f )
		{
			float2 hseP = vUV * float2( MAP_SIZE_X, MAP_SIZE_Y );
			float hseGrain = hse_noise( hseP * 0.39f ) - 0.5f;
			float hseShift = 12.0f * ( hse_noise( hseP * 0.08f ) - 0.5f ) + 4.0f * hseGrain;
			float hseRidge = smoothstep( -5.0f, 5.0f, hseAltitude + hseShift - hseLine / hseSnow );
			// Bright land bends off below white, so that the grain stays visible.
			float hseSnowLight = 0.54f + dot( vColor, float3( 0.3f, 0.6f, 0.1f ) );
			float hseWhite = min( hseSnowLight, 0.72f + 0.2f * max( hseSnowLight - 0.72f, 0.0f ) ) + 0.14f * hseGrain;
			float hseCover = hseRidge * ( hseSnow / hseAll ) * lerp( 0.48f, 1.0f, smoothstep( 0.25f, 0.90f, vNormal.y ) );
			vColor = lerp( vColor, hseWhite * float3( 0.95f, 0.98f, 1.02f ), hseCover );
			vBloomAlpha *= 1.0f - hseCover;
		}
		if ( dot( hseAir, float4( 1.0f, 1.0f, 1.0f, 1.0f ) ) > 0.0f )
			hse_air( vColor, vBloomAlpha, vUV * float2( MAP_SIZE_X, MAP_SIZE_Y ), hseAir / hseAll );
		if ( hseEnergy > 0.0f )
		{
			// Brightest along the outside edge. Blend adjacent lights by intensity.
			float hseShare = hseGlow / hseAll;
			float hseShine = smoothstep( 0.32f, 0.58f, hseShare ) * ( hseEnergy / hseGlow )
				* lerp( 1.0f, 0.54f, smoothstep( 0.60f, 0.98f, hseShare ) );
			hseGlowColor /= hseEnergy;
			vBloomAlpha *= 1.0f - hseShine;
			vColor = lerp( vColor, vColor * ( 0.45f + 0.55f * hseGlowColor ) + 0.5f * hseGlowColor, hseShine );
		}
		if ( hseOurs + hseGlow + hseClimate > 0.0f )
		{
			return;
		}
		// The sparse grid can miss a thin strip. Before the game turns its
		// filtered read into stripes, check the four texels that read mixes.
		// Water skips the grid above and uses this same check.
		if ( vNormal.y < -4.0f || vColorMask.a > 0.0f )
		{
			float2 hseMap = float2( MAP_SIZE_X, MAP_SIZE_Y );
			float2 hseCorner = floor( vUV * hseMap - 0.5f ) + 0.5f;
			float hseMost = max(
				max( tex2Dlod( TexMaskSampler, float4( hseCorner / hseMap, 0.0f, 0.0f ) ).a,
					tex2Dlod( TexMaskSampler, float4( ( hseCorner + float2( 1.0f, 0.0f ) ) / hseMap, 0.0f, 0.0f ) ).a ),
				max( tex2Dlod( TexMaskSampler, float4( ( hseCorner + float2( 0.0f, 1.0f ) ) / hseMap, 0.0f, 0.0f ) ).a,
					tex2Dlod( TexMaskSampler, float4( ( hseCorner + 1.0f ) / hseMap, 0.0f, 0.0f ) ).a ) );
			if ( hseMost * 255.0f > 237.5f ) return;
		}
"#;

/// Set when the game has read the shader with our lines.
static SOLID: AtomicBool = AtomicBool::new(false);
static WATER_OK: AtomicBool = AtomicBool::new(false);
static WATER_REFUSED: AtomicBool = AtomicBool::new(false);
static CLOCK_OK: AtomicBool = AtomicBool::new(false);
static HEIGHT_OK: AtomicBool = AtomicBool::new(false);

/// Read after shader delivery. Never show packed data as stripes.
pub(crate) fn masks_ready() -> bool {
    SOLID.load(Ordering::SeqCst) && WATER_OK.load(Ordering::SeqCst)
}

pub fn light_ready() -> bool {
    masks_ready() && CLOCK_OK.load(Ordering::SeqCst) && active()
}

pub fn snow_ready() -> bool {
    HEIGHT_OK.load(Ordering::SeqCst) && light_ready()
}

/// The answer for a mod. The game reads the trigger files after the shared shader file but before
/// the water file, so an unread water file is no reason for a "no". Only a refused one is.
pub fn light_offered() -> bool {
    SOLID.load(Ordering::SeqCst) && !WATER_REFUSED.load(Ordering::SeqCst)
        && CLOCK_OK.load(Ordering::SeqCst) && active()
}

pub fn snow_offered() -> bool {
    HEIGHT_OK.load(Ordering::SeqCst) && light_offered()
}

pub fn cursor_offered() -> bool {
    #[cfg(feature = "scene")]
    { cursor::offered() }
    #[cfg(not(feature = "scene"))]
    { false }
}

fn water_delivered(ok: bool) {
    WATER_OK.store(ok, Ordering::SeqCst);
    WATER_REFUSED.store(!ok, Ordering::SeqCst);
    crate::land::water_status(ok);
    crate::water::sea_delivered(ok);
}

fn find(text: &[u8], part: &str) -> Option<usize> {
    text.windows(part.len()).position(|window| window == part.as_bytes())
}

/// The shader with our lines, or `None` when the function is not there exactly once as expected.
pub fn solid_shader(text: &[u8]) -> Option<Vec<u8>> {
    let start = find(text, FUNCTION)?;
    let names = start + FUNCTION.len();
    let body = names + find(&text[names..], ")")?;
    let given: Vec<&[u8]> = text[names..body]
        .split(|&byte| byte == b',')
        .filter_map(|one| one.trim_ascii().rsplit(|byte| byte.is_ascii_whitespace()).next())
        .collect();
    if given != NAMES.map(str::as_bytes) || find(&text[body..], FUNCTION).is_some()
        || find(text, "vGlobalTime").is_none() || find(text, "vCamPos").is_none()
        || find(text, "hse_corner(").is_some() || find(text, "hseAltitude").is_some()
        || find(text, "hse_zoom(").is_some()
    {
        return None;
    }
    // The line must stand right at the start of the function.
    let line = body + find(&text[body..(body + 200).min(text.len())], AFTER)?;
    let at = line + find(&text[line..], ";")? + 1;
    let prefix = &text[..start];
    let height = find(prefix, "float3 ApplySnow(").and_then(|pos| {
        let signature = &prefix[pos..(pos + 400).min(start)];
        let brace = find(signature, "{")?;
        if find(&signature[..brace], "float3 vPos,").is_none()
            || find(&text[pos + 1..], "float3 ApplySnow(").is_some()
        {
            return None;
        }
        Some((pos, pos + brace + 1))
    });
    let mut result = Vec::with_capacity(text.len() + HELPER.len() + INSERTION.len() + 128);
    if let Some((pos, brace)) = height {
        result.extend_from_slice(&text[..pos]);
        result.extend_from_slice(ALTITUDE.as_bytes());
        result.extend_from_slice(&text[pos..brace]);
        result.extend_from_slice(CAPTURE.as_bytes());
        result.extend_from_slice(&text[brace..start]);
    } else {
        result.extend_from_slice(prefix);
        result.extend_from_slice(ALTITUDE.as_bytes());
    }
    result.extend_from_slice(HELPER.as_bytes());
    result.extend_from_slice(&text[start..at]);
    result.extend_from_slice(INSERTION.as_bytes());
    result.extend_from_slice(&text[at..]);
    Some(result)
}

/// The water shader. It passes its normal on, which the game's function does not use.
pub const WATER: &str = "\\gfx\\fx\\pdxwater.shader";
const WATER_CALL: &str = "secondary_color_mask( refractiveColor,";
/// Stands in place of the normal in that call.
pub const WATER_MARK: &str = " float3( 0.0f, -5.0f, 0.0f )";

pub fn water_shader(text: &[u8]) -> Option<Vec<u8>> {
    let at = find(text, WATER_CALL)? + WATER_CALL.len();
    let rest = &text[at..];
    let end = find(rest, ",")?;
    (rest[..end].trim_ascii() == b"normal" && find(rest, WATER_CALL).is_none())
        .then(|| [&text[..at], WATER_MARK.as_bytes(), &rest[end..]].concat())
}

fn change_water(text: &[u8]) -> Option<Vec<u8>> {
    if !active() {
        return None;
    }
    crate::land::water(text).or_else(|| water_shader(text)).map(crate::water::tint_sea)
}

fn change(text: &[u8]) -> Option<Vec<u8>> {
    let changed = solid_shader(text).filter(|_| active());
    HEIGHT_OK.store(changed.as_ref().is_some_and(|s| find(s, CAPTURE).is_some()), Ordering::SeqCst);
    #[cfg(feature = "scene")]
    let changed = changed.map(cursor::include);
    changed
}

const PROLOGUE: usize = 15;
const COUNT: usize = 0xc;
const REPAINT_ALL: usize = 0x44;

type Four = unsafe extern "system" fn(usize, usize, usize, usize) -> usize;

#[derive(Clone, Copy)]
pub struct Places {
    pub sha256: &'static str,
    /// paint(mask, game, tiles, out): draws the list of colours into the picture the shader reads.
    pub paint: Code,
    /// A little further on: its code names the offset of "paint every province".
    pub layout: Code,
}

pub const PLACES: &[Places] = &[Places {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    paint: code(0x84f710, 0xa4e5_becd_f175_6227),
    layout: code(0x84f73d, 0x3ec6_8cda_397a_395b),
}];

#[derive(Default)]
struct State {
    campaign: Option<hour::Campaign>,
    wanted: BTreeMap<usize, u32>,
    /// Province to the colour we wrote and the colour of the game under it.
    mine: HashMap<usize, (u32, u32)>,
    changed: bool,
    /// Only compare this with the live list. Never dereference a remembered address.
    colours: usize,
    /// With a global snow line the whole province list can be ours. Compare
    /// contiguous bytes once per frame before doing any per-province work.
    last_paint: Vec<u32>,
    /// A travelling front can advance while the game's list stays byte-for-byte identical.
    last_water: Option<Arc<BTreeMap<usize, u32>>>,
    first_paint: bool,
    /// State numbers and their last explicit flood/dry requests. No game pointers.
    coast: BTreeMap<usize, (bool, u8)>,
    poll: Option<Instant>,
}

impl State {
    fn new_campaign(&mut self, campaign: Option<hour::Campaign>) {
        // A new campaign can reuse a list containing a river from the previous
        // game. Forget its stripes. Only remove an exact remaining marker.
        let mut mine = std::mem::take(&mut self.mine);
        mine.retain(|_, (ours, game)| {
            *game = 0;
            crate::water::is_entry(*ours)
        });
        *self = Self { campaign, mine, ..Self::default() };
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static HOOK: Mutex<Option<Places>> = Mutex::new(None);
static BASE: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ACTIVE: AtomicBool = AtomicBool::new(false);

pub(crate) fn active() -> bool {
    ACTIVE.load(Ordering::SeqCst) && !crate::native::replaces("ground")
}

fn places(build: &Build) -> Result<&'static Places, String> {
    PLACES.iter().find(|places| places.sha256 == build.sha256).ok_or("unknown game build".into())
}

fn fits(base: usize, places: &Places) -> Result<(), String> {
    if stands(base, &places.paint) && stands(base, &places.layout) {
        Ok(())
    } else {
        Err("the game's code at \"stripe paint\" is not as expected".into())
    }
}

pub fn check(base: usize, build: &Build) -> Result<(), String> {
    fits(base, places(build)?)
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = places(build)?;
    CLOCK_OK.store(CLOCK_LAYOUT.iter().all(|c| stands(base, c)), Ordering::SeqCst);
    unsafe { install_at(base, places)?; }
    #[cfg(feature = "scene")]
    unsafe { cursor::install(base, build); }
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn install_at(base: usize, places: &Places) -> Result<(), String> {
    fits(base, places)?;
    let function = base + places.paint.rva;
    let rest = memory::trampoline(function, PROLOGUE).ok_or("no memory for the hook")?;
    ORIGINAL.store(rest, Ordering::SeqCst);
    BASE.store(base, Ordering::SeqCst);
    *STATE.lock().map_err(|_| "internal lock")? = Some(State::default());
    *HOOK.lock().map_err(|_| "internal lock")? = Some(*places);
    if !unsafe { memory::redirect(function, PROLOGUE, detour as Four as usize) } {
        return Err("the stripe paint could not be hooked".into());
    }
    log::line("hook: ground paint");
    ACTIVE.store(true, Ordering::SeqCst);
    stubs::patch_with_status(SHADER, change, |delivered| SOLID.store(delivered, Ordering::SeqCst));
    stubs::patch_with_status(WATER, change_water, water_delivered);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
    #[cfg(feature = "scene")]
    unsafe { cursor::uninstall(); }
    CLOCK_OK.store(false, Ordering::SeqCst);
    HEIGHT_OK.store(false, Ordering::SeqCst);
    WATER_OK.store(false, Ordering::SeqCst);
    WATER_REFUSED.store(false, Ordering::SeqCst);
    SOLID.store(false, Ordering::SeqCst);
    if let Ok(mut hook) = HOOK.lock()
        && let Some(places) = hook.take()
    {
        let function = BASE.load(Ordering::SeqCst) + places.paint.rva;
        unsafe { memory::restore(function) };
    }
}

fn valid_route(route: &str) -> bool {
    route.len() <= 32 && route.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && route.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The generator also puts a route name in the flag so that stopping one
/// route cannot remove another. Never send text from the mod to the shader.
fn wave(name: &str) -> Option<(&str, u32)> {
    let mut parts = name.splitn(5, '_');
    let colour = parts.next()?;
    let ms = parts.next()?.parse::<u32>().ok()?;
    let count = parts.next()?.parse::<u32>().ok()?;
    let place = parts.next()?.parse::<u32>().ok()?;
    let route = parts.next()?;
    if !valid_route(route) {
        return None;
    }
    if (ms, count, place) == (0, 1, 0) {
        return Some((colour, 0));
    }
    let speed = SPEEDS.iter().position(|&s| s == ms)? as u32;
    if !(2..=32).contains(&count) || place >= count {
        return None;
    }
    Some((colour, (place << 8) | ((count - 1) << 3) | speed))
}

/// Rank, paint, default strength step, and whether a tint drifts.
fn kind_of(name: &str, solid: bool) -> Option<(u8, u32, u32, bool)> {
    let tint = match name {
        "hse_ground_burned" => Some((3, BURNED, 7, false)),
        "hse_ground_frost" => Some((2, FROST, 6, false)),
        "hse_ground_dark" => Some((1, DARK, 7, true)),
        _ => None,
    };
    if tint.is_some() {
        return tint;
    }
    let (style, colour, route) = if let Some(key) = name.strip_prefix("hse_ground_glow_") {
        (0, key, 0)
    } else if let Some(key) = name.strip_prefix("hse_ground_pulse_") {
        (1, key, 0)
    } else {
        let (key, route) = wave(name.strip_prefix("hse_ground_wave_")?)?;
        (2, key, route)
    };
    let index = LIGHTS.iter().position(|&(key, _)| key == colour)?;
    // Keep timed routes off when the game did not accept the shader.
    // The fallback should never leave a whole chain of permanent stripes.
    let paint = match (solid, style) {
        (true, _) => ((192 + 6 * style + index as u32) << 16) | route,
        (false, 2) => return None,
        _ => LIGHTS[index].1,
    };
    // Keep shader indices stable. Within a style prefer red, green, gold,
    // blue, violet, then white, regardless of the order of the flags.
    let priority = [6, 3, 4, 5, 2, 1][index];
    Some((3 + (6 * style) as u8 + priority, paint, 7, false))
}

/// The colour for the flags of one state. A glow wins over burned, burned over frost, frost over dark. `solid`: the
/// shader has our lines.
pub fn colour(flags: &[flags::Flag], solid: bool) -> Option<u32> {
    let ((_, colour, step, drifts), _, value) = flags
        .iter()
        .filter_map(|flag| kind_of(&flag.name, solid).map(|kind| (kind, flag.name.as_ref(), flag.value)))
        .max_by_key(|found| (found.0.0, found.1, found.2))?;
    let percent = (2..=100).contains(&value).then_some(value as u32);
    let strength = if solid {
        let step = percent.map_or(step, |percent| (percent.clamp(20, 90) - 15) / 10);
        if drifts { DRIFTING + step } else { STILL + step }
    } else {
        percent.map_or(colour >> 24, |percent| percent * 255 / 100)
    };
    Some(colour & 0x00ff_ffff | strength << 24)
}

/// Paint from the existing flags. Only a private campaign may use the land plan.
unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    refresh(base, build, single_player, hour::campaign().map(|(id, _)| id), false);
}

pub(crate) fn after_load(base: usize, build: &Build, campaign: hour::Campaign, single_player: bool) {
    refresh(base, build, single_player, Some(campaign), true);
}

#[cfg(feature = "scene")]
pub(crate) fn after_scene_effect(base: usize, build: &Build, campaign: hour::Campaign) {
    if hour::paint_campaign() == Some((campaign, true)) && !hour::loading() && !hour::running() {
        refresh(base, build, true, Some(campaign), false);
    }
}

fn requested_water(flags: &[flags::Flag]) -> Option<bool> {
    let wet = flags.iter().any(|f| &*f.name == crate::land::FLAG);
    let dry = flags.iter().any(|f| &*f.name == crate::land::SURFACED);
    (wet != dry).then_some(wet)
}

fn refresh(
    base: usize,
    build: &Build,
    single_player: bool,
    campaign: Option<hour::Campaign>,
    loaded: bool,
) {
    if !active() {
        return;
    }
    let mut wanted = BTreeMap::new();
    let mut wet = BTreeMap::new();
    let mut coast = BTreeMap::new();
    let mut fronts = Vec::new();
    let plan = if single_player { crate::land::ready() } else { None };
    let states = world::states(base, build);
    let now = if light_ready() { light::clock(base, build) } else { None };
    let height = snow_ready();
    let global_line = if height { light::global_line(base, build, now) } else { None };
    let solid = SOLID.load(Ordering::SeqCst);
    for (id, state) in states {
        let store = read::<usize>(state + build.map.state_flags).unwrap_or(0);
        let flags = flags::ours(base, build, store);
        let store = flags::Store::new(build, store);
        let declared = plan.is_some_and(|p| p.contains(id));
        if declared && let Some(sink) = requested_water(&flags)
            && crate::map::access_mark(build, state) == Some(u8::from(sink))
        {
            coast.insert(id, (sink, u8::from(sink)));
        }
        if declared
            && flags.iter().any(|flag| &*flag.name == crate::land::FLAG)
            && crate::map::closed(build, state)
        {
            let ids = world::provinces(build, state)
                .into_iter()
                .map(|p| world::province_id(build, p))
                .collect::<Vec<_>>();
            if ids.iter().all(|&id| id > 0) {
                wet.insert(id, ids.into_iter().map(|id| id as usize).collect());
            }
        } else if let Some(colour) = light::paint(&flags, store, solid, now, height, global_line) {
            let mut growth = front::Front::for_paint(&flags, store, now, colour);
            for province in world::provinces(build, state) {
                let id = world::province_id(build, province);
                if id > 0 {
                    if let Some(growth) = growth.as_mut() {
                        growth.add(build, province, id as usize);
                    }
                    wanted.insert(id as usize, colour);
                }
            }
            if let Some(growth) = growth {
                fronts.push(growth);
            }
        }
    }
    front::apply(&fronts, &mut wanted);
    if let Some(plan) = plan {
        plan.paint(&wet, &mut wanted);
    }
    let Ok(mut state) = STATE.lock() else { return };
    let Some(state) = state.as_mut() else { return };
    if loaded {
        // Loading in place can leave both the old paint and the list in
        // memory. Keep the original stripes until we see the live list.
        state.campaign = campaign;
        state.first_paint = true;
    } else if state.campaign != campaign {
        state.new_campaign(campaign);
    }
    state.coast = coast;
    state.poll = None;
    if loaded || state.wanted != wanted {
        log::line(&format!("ground: {} provinces have a colour of ours", wanted.len()));
        state.wanted = wanted;
        state.changed = true;
    }
}

/// A decision can change an empty shore without advancing the clock. Read only
/// the declared states and change only their appearance. The next hour owns
/// access, and a load still needs the verified access mark on its first paint.
fn preview(campaign: hour::Campaign) -> Option<()> {
    let plan = crate::land::ready()?;
    let start = Instant::now();
    let due = start + Duration::from_millis(100);
    let previous = {
        let mut slot = STATE.try_lock().ok()?;
        let state = slot.as_mut()?;
        if state.first_paint || state.campaign != Some(campaign) || state.coast.is_empty()
            || state.poll.is_some_and(|due| start < due)
        {
            return None;
        }
        state.poll = Some(due);
        state.coast.clone()
    };
    let (base, build) = hour::paint_source(campaign)?;
    let mut coast = BTreeMap::new();
    let mut shores = Vec::new();
    for (id, state) in world::states(base, &build) {
        if !previous.contains_key(&id) || !plan.contains(id) {
            continue;
        }
        let store = read::<usize>(state.checked_add(build.map.state_flags)?)?;
        let flags = flags::ours(base, &build, store);
        let sink = requested_water(&flags)?;
        let mark = crate::map::access_mark(&build, state)?;
        // A failed access change never enters the watch list. An intervening
        // change to the original mark must wait for the next reconciliation.
        if mark != previous[&id].1 {
            return None;
        }
        coast.insert(id, (sink, mark));
        shores.push((id, state, store, flags, sink));
    }
    if coast.len() != previous.len() || coast == previous || hour::paint_campaign() != Some((campaign, true)) {
        return None;
    }
    // The usual poll ends above. Read province lists and borders only when
    // something has actually surfaced or sunk.
    let now = if light_ready() { light::clock(base, &build) } else { None };
    let height = snow_ready();
    let global_line = if height { light::global_line(base, &build, now) } else { None };
    let mut paint = BTreeMap::new();
    let mut wet = BTreeMap::new();
    let mut dry = Vec::new();
    let mut fronts = Vec::new();
    for (id, state, store, flags, sink) in shores {
        let store = flags::Store::new(&build, store);
        let provinces = world::provinces(&build, state);
        if provinces.is_empty() {
            return None;
        }
        let mut ids = Vec::new();
        for &at in &provinces {
            let number = world::province_id(&build, at);
            if number <= 0 {
                return None;
            }
            ids.push(number as usize);
        }
        if sink {
            wet.insert(id, ids);
        } else {
            if let Some(c) = light::paint(&flags, store, SOLID.load(Ordering::SeqCst), now, height, global_line) {
                if let Some(mut front) = front::Front::for_paint(&flags, store, now, c) {
                    for (&province, &number) in provinces.iter().zip(&ids) {
                        front.add(&build, province, number);
                    }
                    fronts.push(front);
                }
                paint.extend(ids.iter().map(|&p| (p, c)));
            }
            dry.extend(ids);
        }
    }
    if hour::paint_campaign() != Some((campaign, true)) { return None; }
    plan.paint(&wet, &mut paint);
    let mut slot = STATE.try_lock().ok()?;
    let state = slot.as_mut()?;
    if state.campaign != Some(campaign) || state.first_paint || state.coast != previous
        || state.poll != Some(due) || hour::running() || hour::loading()
    {
        return None;
    }
    for id in dry {
        state.wanted.remove(&id);
    }
    state.wanted.extend(paint);
    // Resurfacing on pause must resume the same saved front. The retained
    // inland cells supply its neighbours, just as on an hourly refresh.
    front::apply(&fronts, &mut state.wanted);
    state.changed = true;
    state.coast = coast;
    log::line(&format!("land: coast changed between hours, {} states under water", wet.len()));
    Some(())
}

/// Writes our colours into the game's list. No call into the game.
fn apply(
    mask: usize,
    state: &mut State,
    current: Option<(hour::Campaign, bool)>,
    frame: Option<Arc<BTreeMap<usize, u32>>>,
) {
    if !state.changed && state.wanted.is_empty() && state.mine.is_empty() && frame.is_none() {
        return;
    }
    // A session change outside the observed load operation invalidates the batch.
    // A front-end frame has no live map. Keep the original stripes until
    // we see which list the next map actually uses.
    if current.is_none() {
        return;
    }
    let campaign = current.map(|(id, _)| id);
    if campaign != state.campaign {
        // A river can start before the first hour. Only its new snapshot is valid.
        state.new_campaign(campaign);
        if frame.is_none() && state.mine.is_empty() {
            return;
        }
    }
    paint_list(mask, state, frame);
}

fn paint_list(mask: usize, state: &mut State, frame: Option<Arc<BTreeMap<usize, u32>>>) {
    let count = read::<i32>(mask + COUNT).filter(|&count| (2..=200_000).contains(&count));
    let (Some(count), Some(colours)) = (count, read::<usize>(mask)) else { return };
    // A second paint list can arrive while a loaded game is still paused.
    // Keep only the verified water mask for the same campaign. Ordinary
    // stripes still wait for fresh flags. Never read a previous list.
    let water = |c: u32| matches!(c, crate::land::SUBMERGED | crate::land::ALL_SUBMERGED);
    let replacement = state.colours != 0 && state.colours != colours;
    let same_land = replacement && !state.first_paint && crate::land::ready().is_some();
    if replacement && !state.changed {
        state.wanted.retain(|_, c| same_land && water(*c));
        if state.wanted.is_empty() && frame.is_none() && state.last_water.is_none() {
            *state = State::default();
            return;
        }
    }
    let mut now = vec![0u32; count as usize];
    if !memory::writable(colours, size_of_val(now.as_slice()))
        || !memory::writable(mask + REPAINT_ALL, 1)
        || !memory::read_into(colours, &mut now)
    {
        return;
    }
    let mut repaint = std::mem::take(&mut state.changed);
    let reused = std::mem::replace(&mut state.colours, colours) == colours;
    let same_frame = match (&frame, &state.last_water) {
        (None, None) => true,
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        _ => false,
    };
    if reused && !repaint && !state.first_paint && same_frame && now == state.last_paint {
        return;
    }
    let empty = BTreeMap::new();
    let waters = frame.as_deref().unwrap_or(&empty);
    if !reused {
        // A copy may already carry our exact marker. Retain its original
        // stripe for resurfacing. A clean list supplies its own originals.
        state.mine.retain(|&province, (ours, game)| {
            let river = crate::water::is_entry(*ours);
            if river && state.first_paint {
                *game = 0;
            }
            ((same_land && water(*ours)) || river) && now.get(province) == Some(&*ours)
        });
        repaint = true;
    }
    let put = |now: &mut [u32], province: usize, colour: u32| unsafe {
        ((colours + 4 * province) as *mut u32).write_unaligned(colour);
        now[province] = colour;
    };
    let mut restored = 0;
    state.mine.retain(|&province, &mut (ours, game)| {
        let stays = state.wanted.contains_key(&province) || waters.contains_key(&province);
        // A colour that the game wrote in the meantime stays.
        if !stays && now.get(province) == Some(&ours) {
            put(&mut now, province, game);
            restored += 1;
            repaint = true;
        }
        stays
    });
    // One slot per province. A submerged island keeps its mask. An active
    // river temporarily covers other looks; clearing it reveals the latest one.
    let ground = state.wanted.iter().filter(|&(p, c)| water(*c) || !waters.contains_key(p));
    let rivers = waters.iter().filter(|&(p, _)| !state.wanted.get(p).is_some_and(|c| water(*c)));
    for (&province, &colour) in ground.chain(rivers) {
        let Some(&old) = now.get(province) else { continue };
        let known = state.mine.get(&province).copied();
        let game = match known {
            Some((ours, game)) if ours == old => game,
            _ if crate::water::is_entry(old) => 0,
            _ => old,
        };
        // Neither the snow line nor ice should cover a live game stripe.
        // Keep watching so the effect returns when the stripe goes away.
        let ice = colour & 0xffff_ff00 == crate::water::entry(6, 0);
        if (light::snow_only(colour) || ice) && game >> 24 != 0 {
            if old != game {
                put(&mut now, province, game);
                repaint = true;
            }
            state.mine.remove(&province);
            continue;
        }
        let colour = crate::water::on_map(colour);
        if old != colour {
            put(&mut now, province, colour);
            repaint |= known.is_none() || crate::water::is_entry(old) || crate::water::is_entry(colour);
        }
        state.mine.insert(province, (colour, game));
    }
    state.last_paint = now;
    state.last_water = frame;
    if repaint {
        unsafe { ((mask + REPAINT_ALL) as *mut u8).write(1) };
        if same_frame && crate::land::enabled() {
            let count = state.mine.values().filter(|(ours, _)| water(*ours)).count();
            log::line(&format!("land: {count} submerged provinces in the paint list"));
        }
    }
    if std::mem::take(&mut state.first_paint) {
        let list = if reused { "same" } else { "new" };
        log::line(&format!(
            "ground: first paint after load, {list} list, {restored} restored, {} active",
            state.mine.len()
        ));
    }
}

unsafe extern "system" fn detour(mask: usize, b: usize, c: usize, d: usize) -> usize {
    hour::before_frame();
    if active() && !hour::loading() {
        let generation = hour::generation();
        let current = hour::paint_campaign();
        #[cfg(feature = "scene")]
        if !hour::running() {
            cursor::poll(current);
        }
        if let Some((campaign, true)) = current && !hour::running() {
            preview(campaign);
        }
        let frame = crate::water::frame(current);
        if let Ok(mut state) = STATE.lock()
            && let Some(state) = state.as_mut()
            && !hour::loading() && generation == hour::generation()
        {
            apply(mask, state, current, frame);
        }
    }
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    unsafe { original(mask, b, c, d) }
}

#[test]
fn river_frames_restore_stripes_and_never_hide_a_submerged_island() {
    let mut list = [0u32, 0x8040_1122, 0, 0];
    let mut mask = [0u8; REPAINT_ALL + 1];
    mask[..8].copy_from_slice(&(list.as_mut_ptr() as usize).to_ne_bytes());
    mask[COUNT..COUNT + 4].copy_from_slice(&(list.len() as i32).to_ne_bytes());
    let mut state = State::default();
    state.wanted.insert(1, 0xf610_af38); // Snow alone leaves the occupied province alone.
    state.wanted.insert(2, crate::land::SUBMERGED);
    state.wanted.insert(3, GLOW_RED);
    let wave = |strength| {
        let c = crate::water::entry(0, strength);
        Some(Arc::new(BTreeMap::from([(1, c), (2, c), (3, c)])))
    };
    paint_list(mask.as_mut_ptr() as usize, &mut state, wave(33));
    assert_eq!(list, [0, 0x0082_98a1, crate::land::SUBMERGED, 0x0082_98a1]);
    mask[REPAINT_ALL] = 0;
    paint_list(mask.as_mut_ptr() as usize, &mut state, wave(255));
    assert_eq!(list[1], 0x008f_98af);
    assert_eq!(mask[REPAINT_ALL], 1);
    list[1] = 0x8066_7788;
    paint_list(mask.as_mut_ptr() as usize, &mut state, wave(155));
    let ice = crate::water::entry(6, 242);
    let freeze = Some(Arc::new(BTreeMap::from([(1, ice), (3, ice)])));
    paint_list(mask.as_mut_ptr() as usize, &mut state, freeze);
    assert_eq!(list, [0, 0x8066_7788, crate::land::SUBMERGED, 0x008f_9ea2]);
    paint_list(mask.as_mut_ptr() as usize, &mut state, None);
    assert_eq!(list, [0, 0x8066_7788, crate::land::SUBMERGED, GLOW_RED]);
    paint_list(mask.as_mut_ptr() as usize, &mut state, wave(255));
    state.new_campaign(None);
    list[2] = 0;
    paint_list(mask.as_mut_ptr() as usize, &mut state, None);
    assert_eq!(list, [0; 4], "no river or occupation from the previous campaign");
}
