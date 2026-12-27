//! Rivers, lakes and seas take a colour, with a soft front that travels along them.
//!
//! A mod names its waters in `hse/water.txt` (made by `scripts/water.py`): each set is a list of
//! provinces, each with its place from 0 (where the front starts) to 1000. Global flags ask for a
//! colour and a strength, `hse_water_blood_nile value = 100`, and `hse_water_spread_nile value = 12`
//! lets the colour travel along the set over 12 real seconds. Clearing the colour flag takes it away
//! in the same direction.
//!
//! The colours go into the same list of province colours as the ground looks, as a mark that draws
//! nothing on land. The river and water shaders get a few lines that read the mark at their own place
//! on the map. Only what is seen changes. The flags are ordinary script and are kept in saves.

use crate::build_table::Build;
use crate::flags::{self, Flag};
use crate::{hour, log, stubs};
use std::collections::BTreeMap;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

pub const TRIGGER: &str = "hse_feature_water";
pub const PREFIX: &str = "hse_water_";
const SPREAD: &str = "hse_water_spread_";
/// The names of the colours, in the order of the shader's table.
pub const COLOURS: [&str; 8] = [
    "blood", "red", "green", "black", "gold", "blue", "white", "violet",
];

/// How long a colour without a spread takes to appear or go.
const FADE_MS: u64 = 1500;
/// The width of the travelling front, as a share of the whole set.
const SOFT: f32 = 0.15;
const POLL_MS: u64 = 250;
const FRAME_MS: u64 = 60;

/// Logical code returned by hse_mask_texel, also used in the animation map.
const MARK: u32 = (246 << 24) | ((crate::ground::RIVER_RED as u32) << 16);
// The game's stripe pass can filter across a coast at a different LOD.
// Its alpha must stay zero even where a sample misses all our code checks.
// The three disjoint byte ranges identify the channel order in either view.
const CARRIER: u32 = 0x0080_98a0;

pub(crate) const fn on_map(value: u32) -> u32 {
    if value & 0xffff_f800 == MARK {
        CARRIER | ((value & 0xf0) << 12) | (value & 0x070f)
    } else {
        value
    }
}

/// One list entry, `0xAARRGGBB`. Green selects the palette and blue carries strength.
pub const fn entry(colour: u8, strength: u8) -> u32 {
    MARK | (colour as u32) << 8 | strength as u32
}

pub const fn is_entry(value: u32) -> bool {
    value & 0xffff_f800 == MARK || value & 0xfff0_f8f0 == CARRIER
}

#[test]
fn transparent_water_round_trips_every_strength_and_palette() {
    for palette in 0..8 {
        for strength in 0..=255 {
            let code = entry(palette, strength);
            let raw = on_map(code);
            assert!(is_entry(raw) && raw >> 24 == 0);
            assert_eq!(on_map(raw), raw);
            assert_eq!(MARK | (raw & 0x070f) | ((raw >> 12) & 0xf0), code);
        }
    }
}

/// Set name to its provinces and their places from 0 to 1.
pub type Library = BTreeMap<String, Vec<(usize, f32)>>;

/// `water 1`, then `set NAME PROVINCE@PLACE ...` lines. A name may have several lines.
pub fn parse(text: &str) -> Result<Library, String> {
    let mut library = Library::new();
    let mut header = false;
    for (number, raw) in text.lines().enumerate() {
        let fail = |why: &str| format!("water.txt line {}: {why}", number + 1);
        let mut words = raw
            .split('#')
            .next()
            .unwrap_or_default()
            .split_ascii_whitespace();
        let Some(first) = words.next() else { continue };
        if !header {
            if first.trim_start_matches('\u{feff}') != "water" || words.next() != Some("1") {
                return Err(fail("expected water 1"));
            }
            header = true;
            continue;
        }
        let name = words
            .next()
            .filter(|_| first == "set")
            .ok_or_else(|| fail("expected set NAME"))?;
        if name.len() > 32
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        {
            return Err(fail("a name has a to z, 0 to 9 and _, at most 32"));
        }
        let set = library.entry(name.to_owned()).or_default();
        for word in words {
            let (id, place) = word
                .split_once('@')
                .ok_or_else(|| fail("expected PROVINCE@PLACE"))?;
            let id = id
                .parse::<usize>()
                .ok()
                .filter(|id| (1..200_000).contains(id));
            let place = place.parse::<u32>().ok().filter(|&place| place <= 1000);
            let (Some(id), Some(place)) = (id, place) else {
                return Err(fail("province 1 to 199999, place 0 to 1000"));
            };
            set.push((id, place as f32 / 1000.0));
        }
        if set.is_empty() || set.len() > 20_000 {
            return Err(fail("a set has 1 to 20000 provinces"));
        }
    }
    if library.is_empty() || library.len() > 64 {
        return Err("water.txt: 1 to 64 sets".into());
    }
    Ok(library)
}

/// What the flags ask for one set.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Wish {
    pub colour: u8,
    /// 0 to 255, 0 is no colour.
    pub strength: u8,
    /// How long the front takes. 0: the whole set at once.
    pub spread_ms: u64,
}

pub fn wishes(library: &Library, flags: &[Flag]) -> BTreeMap<String, Wish> {
    let mut wishes: BTreeMap<String, Wish> = library
        .keys()
        .map(|name| (name.clone(), Wish::default()))
        .collect();
    for flag in flags {
        if let Some(name) = flag.name.strip_prefix(SPREAD) {
            if let Some(wish) = wishes.get_mut(name) {
                wish.spread_ms = flag.value.clamp(0, 120) as u64 * 1000;
            }
        } else if let Some((colour, name)) = flag
            .name
            .strip_prefix(PREFIX)
            .and_then(|rest| rest.split_once('_'))
            && let Some(colour) = COLOURS.iter().position(|&c| c == colour)
            && let Some(wish) = wishes.get_mut(name)
        {
            // Two colours at once: the later one in the table wins, the same on every run.
            if wish.strength == 0 || colour as u8 > wish.colour {
                let percent = if (2..=100).contains(&flag.value) {
                    flag.value as u32
                } else {
                    100
                };
                wish.colour = colour as u8;
                wish.strength = (percent.max(20) * 255 / 100) as u8;
            }
        }
    }
    wishes
}

/// One set on its way from what each province showed to what the flags ask.
struct Flow {
    wish: Wish,
    start: u64,
    duration: u64,
    from: Vec<(u8, u8)>,
}

impl Flow {
    /// The colour and strength of the province at this place now.
    fn at(&self, index: usize, place: f32, now: u64) -> (u8, u8) {
        let t = if self.duration == 0 {
            1.0
        } else {
            (now.saturating_sub(self.start) as f32 / self.duration as f32).min(1.0)
        };
        let level = if self.wish.spread_ms > 0 {
            ((t * (1.0 + SOFT) - place) / SOFT).clamp(0.0, 1.0)
        } else {
            t
        };
        let (was_colour, was) = self.from[index];
        let (colour, strength) = (self.wish.colour, self.wish.strength);
        let mix = |a: u8, b: u8, l: f32| (a as f32 + (b as f32 - a as f32) * l).round() as u8;
        if strength == 0 {
            (was_colour, mix(was, 0, level))
        } else if was == 0 || was_colour == colour {
            (colour, mix(was, strength, level))
        } else if level < 0.5 {
            // One colour leaves before the other comes, a list entry holds only one.
            (was_colour, mix(was, 0, 2.0 * level))
        } else {
            (colour, mix(0, strength, 2.0 * level - 1.0))
        }
    }
}

/// The colours of all sets over time. Knows nothing about the game, so tests drive it directly.
#[derive(Default)]
pub struct Flows {
    flows: BTreeMap<String, Flow>,
}

impl Flows {
    /// Takes over what the flags ask at `now` milliseconds. With `instant` nothing travels, as in a
    /// loaded game.
    pub fn ask(
        &mut self,
        library: &Library,
        wishes: &BTreeMap<String, Wish>,
        now: u64,
        instant: bool,
    ) -> bool {
        let mut changed = false;
        for (name, set) in library {
            let wish = wishes.get(name).copied().unwrap_or_default();
            let old = self.flows.get(name);
            let same = match old {
                Some(flow) => {
                    (flow.wish.colour, flow.wish.strength) == (wish.colour, wish.strength)
                }
                None => wish.strength == 0,
            };
            if same {
                continue;
            }
            let from = set
                .iter()
                .enumerate()
                .map(|(i, &(_, place))| old.map_or((0, 0), |flow| flow.at(i, place, now)))
                .collect();
            let duration = if instant {
                0
            } else if wish.spread_ms > 0 {
                wish.spread_ms
            } else {
                FADE_MS
            };
            self.flows.insert(
                name.clone(),
                Flow {
                    wish,
                    start: now,
                    duration,
                    from,
                },
            );
            changed = true;
        }
        changed
    }

    /// The list entries at `now`. A set that has gone completely is forgotten.
    pub fn entries(&mut self, library: &Library, now: u64) -> BTreeMap<usize, u32> {
        self.flows.retain(|_, flow| {
            flow.wish.strength > 0 || now.saturating_sub(flow.start) < flow.duration
        });
        let mut entries = BTreeMap::new();
        for (name, flow) in &self.flows {
            let Some(set) = library.get(name) else {
                continue;
            };
            for (i, &(id, place)) in set.iter().enumerate() {
                let (colour, strength) = flow.at(i, place, now);
                if strength > 0 {
                    entries.insert(id, entry(colour, strength));
                }
            }
        }
        entries
    }

    pub fn moving(&self, now: u64) -> bool {
        self.flows
            .values()
            .any(|flow| now.saturating_sub(flow.start) < flow.duration)
    }
}

static LIBRARY: OnceLock<Library> = OnceLock::new();
static INSTALLED: AtomicBool = AtomicBool::new(false);
static RIVER_OK: AtomicBool = AtomicBool::new(false);
static SEA_OK: AtomicBool = AtomicBool::new(false);
static FAILED: AtomicBool = AtomicBool::new(false);

struct Live {
    started: Instant,
    campaign: Option<hour::Campaign>,
    flows: Flows,
    entries: Arc<BTreeMap<usize, u32>>,
    poll: u64,
    frame: u64,
    /// The entries are not yet the last ones of the latest wish.
    stale: bool,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);

pub(crate) fn enabled() -> bool {
    wanted() && RIVER_OK.load(SeqCst) && SEA_OK.load(SeqCst) && crate::ground::masks_ready()
}

/// Reads `hse/water.txt` of the active mods, before the game reads its shaders.
pub fn select(folders: &[PathBuf]) {
    if !INSTALLED.load(SeqCst) || LIBRARY.get().is_some() {
        return;
    }
    let mut library = Library::new();
    for folder in folders {
        let Ok(file) = std::fs::File::open(folder.join("hse/water.txt")) else {
            continue;
        };
        let mut text = String::new();
        let read = file.take(4 << 20).read_to_string(&mut text);
        match read
            .map_err(|_| "water.txt: not readable text".to_owned())
            .and_then(|_| parse(&text))
        {
            Ok(sets) => {
                for (name, set) in sets {
                    library.entry(name).or_default().extend(set);
                }
            }
            Err(why) => log::line(&format!("water: left out, {why}")),
        }
    }
    if !library.is_empty() {
        log::line(&format!("water: {} sets", library.len()));
        let _ = LIBRARY.set(library);
    }
}

/// The entries that belong into the game's list right now. Called when the game paints the list.
pub(crate) fn frame(current: Option<(hour::Campaign, bool)>) -> Option<Arc<BTreeMap<usize, u32>>> {
    // Both session types can draw a local tint from the existing global flags.
    let (campaign, _) = current?;
    if !enabled() {
        return None;
    }
    let library = LIBRARY.get()?;
    let mut live = LIVE.lock().ok()?;
    let live = live.get_or_insert_with(|| Live {
        started: Instant::now(),
        campaign: None,
        flows: Flows::default(),
        entries: Arc::default(),
        poll: 0,
        frame: 0,
        stale: false,
    });
    // Never zero, so that a new campaign is read at once.
    let now = live.started.elapsed().as_millis() as u64 + 1;
    if live.campaign != Some(campaign) {
        *live = Live {
            started: live.started,
            campaign: Some(campaign),
            flows: Flows::default(),
            entries: Arc::default(),
            poll: 0,
            frame: 0,
            stale: false,
        };
    }
    // Between hours too: an event can set the flag while the game is paused.
    if now >= live.poll
        && let Some((base, build)) = hour::paint_source(campaign)
    {
        // The first reading of a campaign, as after loading, shows the colour at once.
        let first = live.poll == 0;
        live.poll = now + POLL_MS;
        let flags = flags::global(base, &build);
        if live
            .flows
            .ask(library, &wishes(library, &flags), now, first)
        {
            live.stale = true;
            live.frame = 0;
        }
    }
    live.advance(library, now);
    (!live.entries.is_empty()).then(|| live.entries.clone())
}

impl Live {
    fn advance(&mut self, library: &Library, now: u64) {
        // A frame may straddle the deadline. Publish the exact end state once,
        // even when a normal animation tick would not be due yet.
        if !self.stale || (now < self.frame && self.flows.moving(now)) {
            return;
        }
        self.frame = now + FRAME_MS;
        self.entries = Arc::new(self.flows.entries(library, now));
        self.stale = self.flows.moving(now);
    }
}

#[test]
fn the_final_frame_is_published_even_between_animation_ticks() {
    let library = parse("water 1\nset lake 1@0").unwrap();
    let mut live = Live {
        started: Instant::now(),
        campaign: None,
        flows: Flows::default(),
        entries: Arc::default(),
        poll: 0,
        frame: 0,
        stale: true,
    };
    let red = [("lake".to_owned(), Wish { colour: 1, strength: 255, spread_ms: 0 })].into();
    live.flows.ask(&library, &red, 0, false);
    live.advance(&library, FADE_MS - 25);
    assert_ne!(live.entries[&1], entry(1, 255));
    live.advance(&library, FADE_MS + 1);
    assert_eq!(live.entries[&1], entry(1, 255));
    assert!(!live.stale);
    live.stale = live.flows.ask(&library, &BTreeMap::new(), 2000, false);
    live.advance(&library, 2000 + FADE_MS - 25);
    assert!(!live.entries.is_empty());
    live.advance(&library, 2000 + FADE_MS + 1);
    assert!(live.entries.is_empty());
    assert!(!live.stale);
}

/// Needs the ground module, which owns the list and the paint hook.
///
/// # Safety
/// As the other modules: before the game reads the playset.
pub unsafe fn install(_: usize, _: &Build) -> Result<(), String> {
    if !crate::ground::active() {
        return Err("requires ground".into());
    }
    RIVER_OK.store(false, SeqCst);
    SEA_OK.store(false, SeqCst);
    FAILED.store(false, SeqCst);
    stubs::patch_with_status(
        "\\gfx\\fx\\river.shader",
        |text| wanted().then(|| river_shader(text)).flatten(),
        |ok| delivered(&RIVER_OK, ok),
    );
    INSTALLED.store(true, SeqCst);
    Ok(())
}

/// # Safety
/// Nothing of ours is in the game's code.
pub unsafe fn uninstall() {
    INSTALLED.store(false, SeqCst);
    if let Ok(mut live) = LIVE.lock() {
        *live = None;
    }
}

/// Without a mod that names waters, no shader changes.
fn wanted() -> bool {
    INSTALLED.load(SeqCst) && LIBRARY.get().is_some() && !FAILED.load(SeqCst)
        && crate::ground::active() && !crate::native::replaces("water")
}

fn delivered(pass: &AtomicBool, ok: bool) {
    if wanted() {
        pass.store(ok, SeqCst);
        if !ok {
            FAILED.store(true, SeqCst);
            log::line("water stays off: shader delivery failed");
        }
    }
}

/// The shared pass must still reach the game if only the extra tint failed.
pub(crate) fn tint_sea(base: Vec<u8>) -> Vec<u8> {
    if wanted() {
        if let Some(tinted) = sea_shader(&base) {
            return tinted;
        }
        delivered(&SEA_OK, false);
    }
    base
}

pub(crate) fn sea_delivered(ok: bool) {
    delivered(&SEA_OK, ok);
}

/// Stands before `main` of both shaders. Reads the four cells around the place, so that the colour
/// ends softly at a province border.
pub const HELPER: &str = r#"float3 hse_water_colour( float index )
		{
			if ( index < 0.5f ) return float3( 0.36f, 0.012f, 0.008f );
			if ( index < 1.5f ) return float3( 0.72f, 0.035f, 0.02f );
			if ( index < 2.5f ) return float3( 0.04f, 0.42f, 0.09f );
			if ( index < 3.5f ) return float3( 0.022f, 0.018f, 0.024f );
			if ( index < 4.5f ) return float3( 0.80f, 0.55f, 0.06f );
			if ( index < 5.5f ) return float3( 0.02f, 0.16f, 0.80f );
			if ( index < 6.5f ) return float3( 0.82f, 0.86f, 0.88f );
			return float3( 0.38f, 0.08f, 0.66f );
		}

		// rgb: our colour, a: its strength here from 0 to 1. vFrom: the share of coloured cells
		// around the place from which the colour begins.
		float4 hse_water_at( float2 vUV, float vFrom )
		{
			float2 hseSize = float2( MAP_SIZE_X, MAP_SIZE_Y ) * 0.5f;
			// The mask has one texel for each map pixel. Three quarters into a
			// cell of two is a texel centre, where no two codes mix.
			float2 hseAt = vUV * hseSize - 0.75f;
			float2 hsePart = frac( hseAt );
			float2 hseFirst = floor( hseAt ) + 0.75f;
			float3 hseColor = float3( 0.0f, 0.0f, 0.0f );
			float hseStrength = 0.0f;
			float hseShare = 0.0f;
			float hseTotal = 0.0f;
			// A river needs its thin banks. A wider, continuous kernel on
			// open water fills small gaps without stepping along the shore.
			int hseBorder = vFrom > 0.0f ? 1 : 0;
			for ( int hseY = -hseBorder; hseY <= 1 + hseBorder; ++hseY )
			{
				for ( int hseX = -hseBorder; hseX <= 1 + hseBorder; ++hseX )
				{
					float2 hsePoint = hseFirst + float2( float( hseX ), float( hseY ) );
					float2 hseDelta = hsePoint - hseAt - 0.75f;
					float hseWeight = saturate( 1.0f - 0.25f * dot( hseDelta, hseDelta ) );
					hseWeight *= hseWeight;
					if ( hseBorder == 0 )
						hseWeight = ( hseX == 0 ? 1.0f - hsePart.x : hsePart.x )
							* ( hseY == 0 ? 1.0f - hsePart.y : hsePart.y ) + 0.001f;
					hseTotal += hseWeight;
					float4 hseCell = floor( hse_mask_texel( tex2Dlod( ProvinceSecondaryColorMap, float4( hsePoint / hseSize, 0.0f, 0.0f ) ) ) * 255.0f + 0.5f );
					if ( hseCell.a == 246.0f && hseCell.r == 216.0f && hseCell.g < 8.0f )
					{
						hseShare += hseWeight;
						hseStrength += hseWeight * hseCell.b / 255.0f;
						hseColor += hseWeight * hseCell.b / 255.0f * hse_water_colour( hseCell.g );
					}
				}
			}
			if ( hseStrength <= 0.0f )
			{
				return float4( 0.0f, 0.0f, 0.0f, 0.0f );
			}
			hseColor /= hseStrength;
			float hseFrom = min( hseColor.r, min( hseColor.g, hseColor.b ) ) > 0.55f ? min( vFrom, 0.06f ) : vFrom;
			return float4( hseColor, hseStrength / hseShare * smoothstep( hseFrom, hseFrom + 0.5f, hseShare / hseTotal ) );
		}

		// The waves and the night stay readable, the colour never goes black by itself.
		float3 hse_water_tint( float3 vColor, float4 vOurs, float vWeight )
		{
			float hseLight = dot( vColor, float3( 0.3f, 0.6f, 0.1f ) );
			float3 hseShade = saturate( vOurs.rgb * ( 0.70f + 1.4f * hseLight ) );
			// White is ice: blue grey, never clipped, the waves of the water stay in it.
			float hseIce = smoothstep( 0.3f, 0.8f, min( vOurs.r, min( vOurs.g, vOurs.b ) ) );
			float3 hseFloe = float3( 0.66f, 0.73f, 0.82f ) + 0.55f * clamp( hseLight - 0.35f, -0.3f, 0.3f );
			return lerp( vColor, lerp( hseShade, hseFloe, hseIce ), saturate( vOurs.a * vWeight ) );
		}

		"#;

/// Freeze the surface before the game adds map markings, lighting, fog and night.
/// The cracks stay on the map when the camera travels over them.
pub const ICE: &str = r#"float4 hseSea = hse_water_at( Input.uv, 0.45f );
			float hseSheet = smoothstep( 0.45f, 0.76f, min( hseSea.r, min( hseSea.g, hseSea.b ) ) );
			float hseCover = hseSheet * hseSea.a;
			hseSea.a *= 1.0f - hseSheet;
			if ( hseCover > 0.0f )
			{
				float2 hsePos = Input.uv * float2( MAP_SIZE_X, MAP_SIZE_Y );
				float hseGrain = hse_noise( hsePos * 1.19f );
				float hseDrift = hse_noise( hsePos * 0.087f + 0.12f * hseGrain );
				float hseSplit = hse_noise( hsePos * 0.31f + 0.65f * hseDrift );
				float hseCrack = 1.0f - smoothstep( 0.008f, 0.062f, abs( hseSplit - 0.49f ) );
				float hseTone = 0.73f + 0.35f * hseDrift + 0.18f * hseGrain - 0.25f * hseCrack;
				#ifndef LOW_END_GFX
				float4 hseSurface = tex2Dlod( IceDiffuse, float4( Input.uv_ice, 0.0f, 0.0f ) );
				normal = normalize( lerp( normal, normalize( hseSurface.rbg - 0.5f ), hseCover ) );
				hseTone *= 0.78f + 0.36f * hseSurface.a;
				#endif
				vRefractionDistortion *= 1.0f - hseCover;
				float3 hseFrozen = float3( 0.38f, 0.48f, 0.60f ) * hseTone;
				refractiveColor = lerp( refractiveColor, hseFrozen, hseCover );
			}
			"#;

/// Other water colours still tint the waves after the normal light pass.
pub const SEA: &str = r#"vOut = hse_water_tint( vOut, hseSea, 0.92f );
			"#;

/// Before the river's last line. Near: only the water turns, the banks stay. Far: the whole strip
/// that the game draws for the river fills, so that a thin river stays visible.
pub const RIVER: &str = r#"float4 hseOurs = hse_water_at( Input.vWorldUV, 0.0f );
			float hseFar = smoothstep( 250.0f, 1100.0f, vCamPos.y );
			vOut = hse_water_tint( vOut, hseOurs, lerp( saturate( 1.0f - waterSideAlpha.x ), 1.0f, hseFar ) );
			float hseRiverAlpha = waterSideAlpha.y * vAlphaMultiplier;
			float hseStrip = ( 1.0f - smoothstep( 0.30f, 0.50f, abs( Input.vUV.y - 0.5f ) ) ) * saturate( 1.0f - vFadeValue );
			hseRiverAlpha = lerp( hseRiverAlpha, max( hseRiverAlpha, hseStrip ), hseOurs.a * hseFar );
			waterSideAlpha.y = hseRiverAlpha;
			vAlphaMultiplier = 1.0f;
			"#;

fn find(text: &[u8], part: &str) -> Option<usize> {
    text.windows(part.len())
        .position(|window| window == part.as_bytes())
}

fn once(text: &[u8], part: &str) -> Option<usize> {
    let at = find(text, part)?;
    find(&text[at + part.len()..], part).is_none().then_some(at)
}

// Earlier overlays sampled the logical water code directly inside their
// ice function. Decode those reads too, before adding our own sampler.
fn water_reads(text: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(at) = find(rest, "tex2Dlod( ProvinceSecondaryColorMap,") {
        let mut depth = 1;
        let start = at + "tex2Dlod(".len();
        let end = start + rest[start..].iter().position(|byte| {
            match byte {
                b'(' => depth += 1,
                b')' => depth -= 1,
                b';' => return true,
                _ => {}
            }
            depth == 0
        })? + 1;
        if depth != 0 { return None }
        out.extend_from_slice(&rest[..at]);
        out.extend_from_slice(b"hse_mask_texel( ");
        out.extend_from_slice(&rest[at..end]);
        out.extend_from_slice(b" )");
        rest = &rest[end..];
    }
    out.extend_from_slice(rest);
    Some(out)
}

/// The sea and lake shader with our lines, or `None` when it is not as expected.
pub fn sea_shader(text: &[u8]) -> Option<Vec<u8>> {
    if find(text, "hse_water_at(").is_some() {
        return None;
    }
    let main = once(text, "float4 main( VS_OUTPUT_WATER")?;
    let end = once(text, "return float4( vOut, 1.0f - waterShore );")?;
    let ice = once(text, ICE_ANCHOR)?;
    let sampled = find(text, "ProvinceSecondaryColorMap")?;
    if !(sampled < main && main < ice && ice < end) { return None }
    for symbol in ["Input.uv_ice", "IceDiffuse", "normal", "refractiveColor", "vRefractionDistortion"] {
        find(&text[..ice], symbol)?;
    }
    let prefix = water_reads(&text[..main])?;
    Some(
        [
            &prefix[..],
            HELPER.as_bytes(),
            &text[main..ice],
            ICE.as_bytes(),
            &text[ice..end],
            SEA.as_bytes(),
            &text[end..],
        ]
        .concat()
    )
}

const ICE_ANCHOR: &str = "float vBloomAlpha = 0.0f;";

#[test]
fn older_overlay_ice_reads_use_the_logical_code() {
    let read = b"float4 c = tex2Dlod( ProvinceSecondaryColorMap, float4( uv, 0, 0 ) );";
    let expected = b"float4 c = hse_mask_texel( tex2Dlod( ProvinceSecondaryColorMap, float4( uv, 0, 0 ) ) );";
    assert_eq!(water_reads(read).unwrap(), expected);
    assert!(water_reads(b"tex2Dlod( ProvinceSecondaryColorMap, st;").is_none());
    let other = b"tex2Dlod( IceDiffuse, p );";
    assert_eq!(water_reads(other).unwrap(), other);
}

const RIVER_RETURN: &str = "return float4( vOut, waterSideAlpha.y * vAlphaMultiplier * Input.vTransp";

/// Keep the original return, including a mod's optional extra opacity factor.
/// Accept only one identifier here. More complex expressions may apply their
/// own blend to the river and need a different insertion point.
pub fn river_shader(text: &[u8]) -> Option<Vec<u8>> {
    if find(text, "hse_water_at(").is_some() {
        return None;
    }
    let main = once(text, "float4 main( VS_OUTPUT Input )")?;
    let end = once(text, RIVER_RETURN)?;
    let tail = &text[end + RIVER_RETURN.len()..];
    if !tail.starts_with(b" );") {
        let factor = tail.strip_prefix(b" * ")?;
        let name = &factor[..find(factor, " );")?];
        if !matches!(name.first().copied(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_'))
            || !name.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_')
        {
            return None;
        }
    }
    let sampled = find(text, "ProvinceSecondaryColorMap")?;
    let names = ["vWorldUV", "vFadeValue", "waterSideAlpha"];
    (sampled < main && main < end && names.iter().all(|name| find(text, name).is_some())).then(
        || {
            [
                &text[..main],
                HELPER.as_bytes(),
                &text[main..end],
                RIVER.as_bytes(),
                &text[end..],
            ]
            .concat()
        },
    )
}
