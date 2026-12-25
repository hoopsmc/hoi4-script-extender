//! The ground of a state gets a colour: dark, burned, frost, or a pulsing red or blue glow.
//!
//! A mod sets a state flag: `hse_ground_dark`, `hse_ground_burned`, `hse_ground_frost`,
//! `hse_ground_glow_red` or `hse_ground_glow_blue`. A value from 2 to 100 is the strength in percent. Clearing the flag gives the old look back.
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
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// The game's colours are blue, green, red and strength, from the lowest byte up: `0xAARRGGBB`.
pub const DARK: u32 = 0xb000_0000;
pub const BURNED: u32 = 0xd05a_1e08;
pub const FROST: u32 = 0xc8e8_f4ff;
/// Full colours: by them the shader knows a glow.
pub const GLOW_RED: u32 = 0x80ff_0000;
pub const GLOW_BLUE: u32 = 0x8000_30ff;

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

/// Stands before the function: smooth noise from 0 to 1.
pub const HELPER: &str = r#"float hse_corner( float2 vCell )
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

	"#;

/// Our lines. `vGlobalTime` is the shader's own clock. The picture with the colours is read at 16
/// points around, each exactly at one of its cells, so that no value between two cells is taken for
/// one of ours. How many of them are ours, by distance, gives a soft edge on both sides of the border.
pub const INSERTION: &str = r#"
		float2 hseSize = float2( MAP_SIZE_X, MAP_SIZE_Y ) * 0.5f;
		float2 hseAt = vUV * hseSize;
		if ( vNormal.y < -4.0f )
		{
			// The water shader says so. Our looks never go onto the water, and none of our values is read as stripes.
			float2 hseCorner = floor( hseAt - 0.5f ) + 0.5f;
			float hseMost = max(
				max( tex2Dlod( TexMaskSampler, float4( hseCorner / hseSize, 0.0f, 0.0f ) ).a,
					tex2Dlod( TexMaskSampler, float4( ( hseCorner + float2( 1.0f, 0.0f ) ) / hseSize, 0.0f, 0.0f ) ).a ),
				max( tex2Dlod( TexMaskSampler, float4( ( hseCorner + float2( 0.0f, 1.0f ) ) / hseSize, 0.0f, 0.0f ) ).a,
					tex2Dlod( TexMaskSampler, float4( ( hseCorner + 1.0f ) / hseSize, 0.0f, 0.0f ) ).a ) );
			if ( hseMost * 255.0f > 237.5f )
			{
				return;
			}
		}
		float2 hseFirst = floor( hseAt / 3.0f ) * 3.0f + 0.5f;
		float hseAll = 0.0001f;
		float hseOurs = 0.0f;
		float hseSteps = 0.0f;
		float hseDrift = 0.0f;
		float hseGlow = 0.0f;
		float3 hseColor = float3( 0.0f, 0.0f, 0.0f );
		float3 hseGlowColor = float3( 0.0f, 0.0f, 0.0f );
		if ( vNormal.y > -4.0f )
		for ( int hseY = -1; hseY <= 2; ++hseY )
		{
			for ( int hseX = -1; hseX <= 2; ++hseX )
			{
				float2 hsePoint = hseFirst + 3.0f * float2( float( hseX ), float( hseY ) );
				float hseNear = max( 0.0f, 1.0f - length( hsePoint - hseAt ) / 5.0f );
				float4 hseCell = tex2Dlod( TexMaskSampler, float4( hsePoint / hseSize, 0.0f, 0.0f ) );
				float hseStep = floor( hseCell.a * 255.0f + 0.5f ) - 238.0f;
				float hseIs = hseNear * step( 0.0f, hseStep ) * step( hseStep, 15.0f );
				float hseMoves = step( hseStep, 7.5f );
				hseAll += hseNear;
				float hseShines = hseIs * step( 0.85f, abs( hseCell.r - hseCell.b ) );
				hseGlow += hseShines;
				hseGlowColor += hseShines * hseCell.rgb;
				hseIs -= hseShines;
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
			float3 hseFrost = hseColor * saturate( 0.42f + 1.1f * hseLight + 0.06f * hseFine );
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
		if ( hseGlow > 0.0f )
		{
			// Clean border, brightest along it, one pulse in four seconds.
			float hseShare = hseGlow / hseAll;
			float hsePulse = 0.5f - 0.5f * cos( vGlobalTime * 1.57079633f );
			float hseShine = smoothstep( 0.44f, 0.56f, hseShare ) * lerp( 0.30f, 0.62f, hsePulse )
				* lerp( 1.0f, 0.42f, smoothstep( 0.60f, 0.98f, hseShare ) );
			hseGlowColor /= hseGlow;
			vBloomAlpha *= 1.0f - hseShine;
			vColor = lerp( vColor, vColor * ( 0.45f + 0.55f * hseGlowColor ) + 0.5f * hseGlowColor, hseShine );
		}
		if ( hseOurs + hseGlow > 0.0f )
		{
			return;
		}
"#;

/// Set when the game has read the shader with our lines.
static SOLID: AtomicBool = AtomicBool::new(false);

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
    if given != NAMES.map(str::as_bytes) || find(&text[body..], FUNCTION).is_some() || find(text, "vGlobalTime").is_none() {
        return None;
    }
    // The line must stand right at the start of the function.
    let line = body + find(&text[body..(body + 200).min(text.len())], AFTER)?;
    let at = line + find(&text[line..], ";")? + 1;
    Some([&text[..start], HELPER.as_bytes(), &text[start..at], INSERTION.as_bytes(), &text[at..]].concat())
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
    water_shader(text).filter(|_| active())
}

fn change(text: &[u8]) -> Option<Vec<u8>> {
    solid_shader(text).filter(|_| active())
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
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    paint: code(0x1a824b0, 0xdc9e_ccb9_22ea_7a7b),
    layout: code(0x1a824d6, 0xb665_8b65_557d_fe9d),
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
    first_paint: bool,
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
    unsafe { install_at(base, places(build)?) }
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
    stubs::patch(WATER, change_water);
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ACTIVE.store(false, Ordering::SeqCst);
    if let Ok(mut hook) = HOOK.lock()
        && let Some(places) = hook.take()
    {
        let function = BASE.load(Ordering::SeqCst) + places.paint.rva;
        unsafe { memory::restore(function) };
    }
}

/// Rank, colour, the tint step without a value and whether it drifts.
fn kind_of(name: &str) -> Option<(u8, u32, u32, bool)> {
    match name {
        "hse_ground_glow_red" => Some((5, GLOW_RED, 7, false)),
        "hse_ground_glow_blue" => Some((4, GLOW_BLUE, 7, false)),
        "hse_ground_burned" => Some((3, BURNED, 7, false)),
        "hse_ground_frost" => Some((2, FROST, 6, false)),
        "hse_ground_dark" => Some((1, DARK, 7, true)),
        _ => None,
    }
}

/// The colour for the flags of one state. A glow wins over burned, burned over frost, frost over dark. `solid`: the
/// shader has our lines.
pub fn colour(flags: &[flags::Flag], solid: bool) -> Option<u32> {
    let ((_, colour, step, drifts), value) = flags
        .iter()
        .filter_map(|flag| kind_of(&flag.name).map(|kind| (kind, flag.value)))
        .max_by_key(|found| found.0.0)?;
    let percent = (2..=100).contains(&value).then_some(value as u32);
    let strength = if solid {
        let step = percent.map_or(step, |percent| (percent.clamp(20, 90) - 15) / 10);
        if drifts { DRIFTING + step } else { STILL + step }
    } else {
        percent.map_or(colour >> 24, |percent| percent * 255 / 100)
    };
    Some(colour & 0x00ff_ffff | strength << 24)
}

unsafe fn after_hour(base: usize, build: &Build, single_player: bool) {
    refresh(base, build, single_player, hour::campaign().map(|(id, _)| id), false);
}

pub(crate) fn after_load(base: usize, build: &Build, campaign: hour::Campaign) {
    refresh(base, build, true, Some(campaign), true);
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
    let states = if single_player { world::states(base, build) } else { Vec::new() };
    for (_, state) in states {
        let store = read::<usize>(state + build.map.state_flags).unwrap_or(0);
        let solid = SOLID.load(Ordering::SeqCst);
        if let Some(colour) = colour(&flags::ours(base, build, store), solid) {
            for province in world::provinces(build, state) {
                let id = world::province_id(build, province);
                if id > 0 {
                    wanted.insert(id as usize, colour);
                }
            }
        }
    }
    let Ok(mut state) = STATE.lock() else { return };
    let Some(state) = state.as_mut() else { return };
    if loaded {
        // Loading in place can leave both the old paint and the list in
        // memory. Keep the original stripes until we see the live list.
        state.campaign = campaign;
        state.first_paint = true;
    } else if state.campaign != campaign {
        *state = State { campaign, ..State::default() };
    }
    if loaded || state.wanted != wanted {
        log::line(&format!("ground: {} provinces have a colour of ours", wanted.len()));
        state.wanted = wanted;
        state.changed = true;
    }
}

/// Writes our colours into the game's list. No call into the game.
fn apply(mask: usize, state: &mut State, current: Option<(hour::Campaign, bool)>) {
    if !state.changed && state.wanted.is_empty() && state.mine.is_empty() {
        return;
    }
    // A session change outside the observed load operation invalidates the batch.
    // A front-end frame has no live map. Keep the original stripes until
    // we see which list the next single-player map actually uses.
    if current.is_none() {
        return;
    }
    if current.map(|(id, _)| id) != state.campaign {
        *state = State::default();
        return;
    }
    if !current.is_some_and(|(_, single)| single) {
        state.wanted.clear();
    }
    let count = read::<i32>(mask + COUNT).filter(|&count| (2..=200_000).contains(&count));
    let (Some(count), Some(colours)) = (count, read::<usize>(mask)) else { return };
    // A renderer can also replace its list in an otherwise reused session.
    // Wait for fresh flags instead of carrying the previous request across.
    if state.colours != 0 && state.colours != colours && !state.changed {
        *state = State::default();
        return;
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
    if !reused {
        state.mine.clear();
        repaint = true;
    }
    let put = |province: usize, colour: u32| unsafe {
        ((colours + 4 * province) as *mut u32).write_unaligned(colour);
    };
    let mut restored = 0;
    state.mine.retain(|&province, &mut (ours, game)| {
        let stays = state.wanted.contains_key(&province);
        // A colour that the game wrote in the meantime stays.
        if !stays && now.get(province) == Some(&ours) {
            put(province, game);
            restored += 1;
            repaint = true;
        }
        stays
    });
    for (&province, &colour) in &state.wanted {
        let Some(&old) = now.get(province) else { continue };
        let known = state.mine.get(&province).copied();
        let game = match known {
            Some((ours, game)) if ours == old => game,
            _ => old,
        };
        if old != colour {
            put(province, colour);
        }
        state.mine.insert(province, (colour, game));
    }
    if repaint {
        unsafe { ((mask + REPAINT_ALL) as *mut u8).write(1) };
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
        if let Ok(mut state) = STATE.lock()
            && let Some(state) = state.as_mut()
            && !hour::loading() && generation == hour::generation()
        {
            apply(mask, state, current);
        }
    }
    let original = unsafe { std::mem::transmute::<usize, Four>(ORIGINAL.load(Ordering::SeqCst)) };
    unsafe { original(mask, b, c, d) }
}
