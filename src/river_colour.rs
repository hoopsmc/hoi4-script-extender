//! Exact named waterways. An indexed course is compiled once from rivers.bmp.
//! Only the river pixel shader sees the mask. No province stripe or ocean
//! texture is ever reserved for this colour.
use crate::build_table::Build;
use crate::{flags, ground, hour, log, water};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::io::Read;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};

pub const TRIGGER: &str = "hse_feature_river_colour";
const MAIN: &str = "float4 main( VS_OUTPUT Input )";
const LAST: &str = "return float4( vOut, waterSideAlpha.y * vAlphaMultiplier * Input.vTransp";
const MAX_TILES: usize = 4096;
const MAX_CHANNELS: usize = 8;
static MAP: OnceLock<Courses> = OnceLock::new();
static READY: AtomicBool = AtomicBool::new(false);
static REFUSED: AtomicBool = AtomicBool::new(false);
static DISPLAY: AtomicU32 = AtomicU32::new(0);

#[derive(Default)]
struct Courses {
    size: [u32; 2],
    paths: BTreeMap<String, BTreeMap<u32, u64>>,
}

impl Courses {
    fn parse(text: &str) -> Option<Self> {
        let mut lines = text
            .trim_start_matches('\u{feff}')
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let mut header = lines.next()?.split_ascii_whitespace();
        if header.next()? != "rivers" || header.next()? != "1" {
            return None;
        }
        let size: [u32; 2] = [header.next()?.parse().ok()?, header.next()?.parse().ok()?];
        if header.next().is_some() || !size.iter().all(|n| (1..=32768).contains(n)) {
            return None;
        }
        let limit = size[0].div_ceil(8) * size[1].div_ceil(8);
        let mut paths = BTreeMap::new();
        let mut total = 0;
        for line in lines {
            let mut fields = line.split_ascii_whitespace();
            if fields.next()? != "channel" || paths.len() >= MAX_CHANNELS {
                return None;
            }
            let name = fields.next()?;
            if !(1..=32).contains(&name.len())
                || !name
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            {
                return None;
            }
            let mut tiles = BTreeMap::new();
            for tile in fields {
                let (index, bits) = tile.split_once('@')?;
                let key = index.parse::<u32>().ok()?;
                if key >= limit || bits.len() != 16 || total >= MAX_TILES {
                    return None;
                }
                let bits = u64::from_str_radix(bits, 16).ok()?;
                if bits == 0 || tiles.insert(key, bits).is_some() {
                    return None;
                }
                total += 1;
            }
            if tiles.is_empty() || paths.insert(name.to_owned(), tiles).is_some() {
                return None;
            }
        }
        (!paths.is_empty()).then_some(Self { size, paths })
    }

    fn shader(&self, bytes: &[u8]) -> Option<Vec<u8>> {
        let text = std::str::from_utf8(bytes).ok()?;
        if !text.contains("\"standardfuncsgfx.fxh\"")
            || text.contains("hseChannelBits")
            || text.matches(MAIN).count() != 1
            || text.matches(LAST).count() != 1
            || !text.contains("Input.vWorldUV")
            || !text.contains("MAP_POW2_X")
        {
            return None;
        }
        let main = text.find(MAIN)?;
        let last = text.find(LAST)?;
        if main >= last {
            return None;
        }
        let [w, h] = self.size;
        let columns = w.div_ceil(8);
        let area = columns * h.div_ceil(8);
        let count = self.paths.values().map(BTreeMap::len).sum::<usize>();
        let mut data =
            String::from("\n#if defined( HSE_CURSOR_AVAILABLE ) && defined( PDX_DIRECTX_11 )\n");
        let (palette, _) = water::HELPER.split_once("// rgb:")?;
        data.push_str(&palette.replace("hse_water_colour", "hseChannelPalette"));
        writeln!(data, "static const uint3 hseChannelBits[{count}] = {{").ok()?;
        let mut n = 0;
        for (i, tiles) in self.paths.values().enumerate() {
            for (&index, &bits) in tiles {
                n += 1;
                writeln!(
                    data,
                    "uint3({}u,{}u,{}u){}",
                    index + i as u32 * area,
                    bits as u32,
                    bits >> 32,
                    if n == count { "" } else { "," }
                )
                .ok()?;
            }
        }
        data.push_str("};\n");
        writeln!(data, "static const uint hseChannelCount = {count}u;\nstatic const uint hseChannelArea = {area}u;\nstatic const uint hseChannelCols = {columns}u;\nstatic const float2 hseChannelSize = float2({w}.0f,{h}.0f);").ok()?;
        data.push_str(LOOKUP);
        Some(
            [
                &bytes[..main],
                data.as_bytes(),
                &bytes[main..last],
                APPLY.as_bytes(),
                &bytes[last..],
            ]
            .concat(),
        )
    }

    fn find(&self, name: &str) -> Option<(usize, usize)> {
        let key = name.strip_prefix("hse_river_")?;
        let (colour, course) = key.split_once('_')?;
        Some((
            self.paths.keys().position(|k| k == course)?,
            water::COLOURS.iter().position(|&s| s == colour)?,
        ))
    }

    fn choice(&self, flags: &[flags::Flag]) -> u32 {
        let mut found = flags.iter().filter_map(|f| {
            let (id, colour) = self.find(&f.name)?;
            if !(1..=100).contains(&f.value) {
                return None;
            }
            let amount = ((f.value as u32 * 63 + 50) / 100).max(1);
            Some(((id as u32) << 9) | ((colour as u32) << 6) | amount)
        });
        let Some(code) = found.next() else { return 0 };
        if found.next().is_some() { 0 } else { code }
    }
}

pub(crate) fn select(folders: &[PathBuf]) {
    if MAP.get().is_some() {
        return;
    }
    let mut all = Courses::default();
    let mut total = 0;
    for root in folders {
        let Ok(file) = std::fs::File::open(root.join("hse/rivers.txt")) else {
            continue;
        };
        let mut text = String::new();
        let Some(map) = file
            .take(256 * 1024 + 1)
            .read_to_string(&mut text)
            .ok()
            .filter(|&n| n <= 256 * 1024)
            .and_then(|_| Courses::parse(&text))
        else {
            log::line("river colour: invalid hse/rivers.txt");
            continue;
        };
        if !all.paths.is_empty() && all.size != map.size {
            log::line("river colour: different map sizes, skipped file");
            continue;
        }
        all.size = map.size;
        for (name, tiles) in map.paths {
            if all.paths.len() >= MAX_CHANNELS
                || total + tiles.len() > MAX_TILES
                || all.paths.contains_key(&name)
            {
                log::line(&format!(
                    "river colour: duplicate name or mask limit, skipped {name}"
                ));
                continue;
            }
            total += tiles.len();
            all.paths.insert(name, tiles);
        }
    }
    if !all.paths.is_empty() {
        let _ = MAP.set(all);
    }
}

pub(crate) fn wants(path: &str) -> bool {
    path.ends_with("\\gfx\\fx\\river.shader") && MAP.get().is_some() && !REFUSED.load(SeqCst)
}

pub(crate) fn shade(bytes: &[u8]) -> Option<Vec<u8>> {
    MAP.get()?.shader(bytes)
}

pub(crate) fn delivered(ok: bool) {
    READY.store(ok, SeqCst);
    if !ok {
        REFUSED.store(true, SeqCst);
        clear();
        log::line("river colour: unexpected river shader");
    }
}

pub(crate) fn offered() -> bool {
    MAP.get().is_some() && !REFUSED.load(SeqCst) && ground::cursor_offered()
}

pub(crate) fn clear() {
    DISPLAY.store(0, SeqCst);
}

pub(crate) fn loaded(base: usize, build: &Build) {
    clear();
    let Some(map) = MAP.get() else { return };
    let store = flags::global_store(base, build);
    for f in flags::ours(base, build, store) {
        if map.find(&f.name).is_some() {
            unsafe { flags::clear(base, build, store, f.token) }
        }
    }
}

pub(crate) fn poll(single: bool, list: &[flags::Flag]) {
    let code = MAP
        .get()
        .filter(|_| single && READY.load(SeqCst) && offered())
        .map_or(0, |map| map.choice(list));
    if DISPLAY.swap(code, SeqCst) != code {
        log::line(&format!("river colour: selection {code}"));
    }
}

// Use the existing three map constants. Position, radius, softness and fade
// stay exact. Only a simultaneous lamp uses four bits per tint.
fn pack([pos, style, tint]: [u32; 3], code: u32) -> [u32; 3] {
    if code == 0 {
        return [pos, style, tint];
    }
    let compact = |shift: u32| (((tint >> shift) & 127) * 15 + 63) / 127;
    [
        (pos & 0x03ff_ffff) | ((16 + (code >> 9)) << 26),
        style | 0x4000_0000,
        0x4000_0000
            | ((code & 511) << 20)
            | (compact(22) << 16)
            | (compact(15) << 12)
            | (compact(8) << 8)
            | (tint & 255),
    ]
}

pub(crate) fn encode(words: [u32; 3]) -> [u32; 3] {
    let code = DISPLAY.load(SeqCst);
    if code == 0 || hour::loading() {
        return words;
    }
    pack(words, code)
}

const LOOKUP: &str = r#"
    float4 hseChannelAt( float2 uv )
    {
        uint tag = asuint( hseLampPos ) >> 26;
        uint tint = asuint( hseLampData.y );
        if ( ( tag & 56u ) != 16u ||
             ( tint >> 29 ) != 2u || ( asuint( hseLampData.x ) >> 29 ) != 2u ||
             any( hseChannelSize != float2( MAP_SIZE_X, MAP_SIZE_Y ) ) )
            return float4( 0, 0, 0, 0 );
        float2 at = uv / float2( MAP_POW2_X, MAP_POW2_Y );
        uint2 p = uint2( floor( float2( frac( at.x ), saturate( at.y ) ) * hseChannelSize ) );
        uint key = ( tag & 7u ) * hseChannelArea + ( p.y >> 3 ) * hseChannelCols + ( p.x >> 3 );
        uint low = 0u;
        uint high = hseChannelCount;
        [loop] for ( int depth = 0; depth < 13 && low < high; ++depth )
        {
            uint mid = ( low + high ) >> 1;
            uint3 tile = hseChannelBits[mid];
            if ( tile.x < key ) low = mid + 1u;
            else if ( tile.x > key ) high = mid;
            else
            {
                uint bit = ( p.y & 7u ) * 8u + ( p.x & 7u );
                uint word = bit < 32u ? tile.y : tile.z;
                if ( ( word & ( 1u << ( bit & 31u ) ) ) == 0u ) break;
                return float4( hseChannelPalette( float( ( tint >> 26 ) & 7u ) ),
                               float( ( tint >> 20 ) & 63u ) / 63.0f );
            }
        }
        return float4( 0, 0, 0, 0 );
    }
    #endif
    "#;

const APPLY: &str = r#"
    #if defined( HSE_CURSOR_AVAILABLE ) && defined( PDX_DIRECTX_11 )
        float4 hseCourse = hseChannelAt( Input.vWorldUV );
        if ( hseCourse.a > 0.0f )
        {
            float hseDistance = smoothstep( 250.0f, 1100.0f, vCamPos.y );
            float hseInside = lerp( saturate( 1.0f - waterSideAlpha.x ), 1.0f, hseDistance );
            float hseLuma = dot( vOut, float3( 0.3f, 0.6f, 0.1f ) );
            vOut = lerp( vOut, saturate( hseCourse.rgb * ( 0.7f + 1.4f * hseLuma ) ), hseInside * hseCourse.a );
        }
    #endif
    "#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_channel_adds_no_sea_mask_and_shares_constants_with_the_lamp() {
        let map =
            Courses::parse("rivers 1 32 16\nchannel turn 1@8000000000000001 3@0000000000000001\n")
                .unwrap();
        let flag = flags::Flag {
            token: 1,
            name: "hse_river_violet_turn".into(),
            value: 100,
        };
        let order = map.choice(std::slice::from_ref(&flag));
        assert_eq!(map.choice(&[flag.clone(), flag]), 0);
        assert_eq!(order, 511);
        let src = [0x3832_1111, 0x4200_0000, 0x5fff_ff06];
        assert_eq!(pack(src, 0), src);
        for id in 0..8 {
            let packed = pack(src, order | (id << 9));
            assert!(packed.iter().all(|&n| f32::from_bits(n).is_normal()));
            assert_eq!(packed[0] >> 26, 16 + id);
            assert_eq!(packed[0] & 0x03ff_ffff, src[0] & 0x03ff_ffff);
            assert_eq!(packed[1], src[1]);
            assert_eq!((packed[2] >> 20) & 511, order);
            assert_eq!(packed[2] & 255, 6);
        }
        assert!(Courses::parse("rivers 1 16 16\nchannel bad 4@0000000000000001").is_none());
        assert!(Courses::parse("rivers 1 16 16\nchannel bad 1@0000000000000000").is_none());
        if let Some(game) = std::env::var_os("HOI4_EXE") {
            let dir = std::path::Path::new(&game).parent().unwrap().join("gfx/FX");
            let river = std::fs::read(dir.join("river.shader")).unwrap();
            let province = water::river_shader(&river).unwrap();
            for source in [river, province] {
                let patched = map.shader(&source).unwrap();
                assert!(map.shader(&patched).is_none());
            }
            assert!(
                map.shader(&std::fs::read(dir.join("pdxwater.shader")).unwrap())
                    .is_none()
            );
        }
    }
}
