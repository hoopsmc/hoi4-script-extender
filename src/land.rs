//! Prepared islands. Script owns the saved stage. Only declared states can borrow a
//! province colour, and only the enclosed patch of ocean can respond to that colour.
//! No mesh, map topology, save record or country is allocated by the extender.

use crate::build_table::Build;
use crate::{ground, log, map, sha256, stubs};
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::SeqCst};

pub const TRIGGER: &str = "hse_feature_land";
pub const FLAG: &str = "hse_submerged";
pub const SURFACED: &str = "hse_surfaced";
// Ground tint and glow codes end at 253. Magenta makes red/blue ordering immaterial.
pub const SUBMERGED: u32 = 0xfeff_00ff;
/// Green seals the last coastline only when every declared state is closed.
pub const ALL_SUBMERGED: u32 = 0xfe00_ff00;
const MAX_AREAS: usize = 12;
const MAX_BYTES: u64 = 16 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pass {
    Map = 1,
    Water = 2,
    Border = 4,
    Name = 8,
}
use Pass::*;

const PASSES: [(Pass, &str, &str); 4] = [
    (
        Map,
        "pdxmap.shader",
        "e85def75b55a11ae59d59b6c5faded7ce80db2bfa43981e184c945d016338f4e",
    ),
    (
        Water,
        "pdxwater.shader",
        "312821b4156dbf16cb9054a83ec170a69a29feb98a1e0e61f7eec8d80841f49a",
    ),
    (
        Border,
        "border.shader",
        "1d713271dcd7d588f414b8654c0520164fd9fbbc283ec02f037f1f92efeac701",
    ),
    (
        Name,
        "mapname.shader",
        "084774a6f3264d257b230cf2c81d82bde5132f0f196598441d54c4f08d9c4aa9",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Rectangle {
    left: u16,
    bottom: u16,
    right: u16,
    top: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Area {
    bounds: Rectangle,
    /// There is a permanent core within the bounds. Never close the entire box.
    permanent: bool,
    // Sample the complete-island code at a reliable cell inside the first stage.
    x: u16,
    z: u16,
}

impl Rectangle {
    fn contains(self, other: Self) -> bool {
        self.left <= other.left
            && self.bottom <= other.bottom
            && self.right >= other.right
            && self.top >= other.top
    }

    fn valid(self) -> bool {
        self.left < self.right
            && self.bottom < self.top
            && self.right - self.left <= 512
            && self.top - self.bottom <= 512
    }

    fn overlaps(self, other: Self) -> bool {
        self.left < other.right
            && other.left < self.right
            && self.bottom < other.top
            && other.bottom < self.top
    }

    fn inside(self, pos: &str) -> String {
        let Self {
            left,
            bottom,
            right,
            top,
            ..
        } = self;
        format!(
            "({pos}.x >= {left}.0f && {pos}.x < {right}.0f && {pos}.z >= {bottom}.0f && {pos}.z < {top}.0f)"
        )
    }
}

#[derive(Default, Debug)]
pub struct Plan {
    areas: Vec<Area>,
    quiet: Vec<Rectangle>,
    groups: Vec<Vec<usize>>,
    states: BTreeSet<usize>,
}

impl Plan {
    /// Each active mod contributes at most one hse/land.txt. Only bounded integers
    /// enter the shaders. Two declarations cannot claim the same stage or overlap.
    pub fn parse<'a>(files: impl IntoIterator<Item = &'a str>) -> Result<Self, &'static str> {
        let mut plan = Plan::default();
        let mut names = BTreeSet::new();
        for file in files {
            if file.len() > MAX_BYTES as usize {
                return Err("land file too large");
            }
            let mut rows = file
                .trim_start_matches('\u{feff}')
                .lines()
                .map(|s| s.split('#').next().unwrap_or_default().trim())
                .filter(|s| !s.is_empty());
            if rows.next() != Some("land 1") {
                return Err("expected land 1");
            }
            let count = plan.areas.len();
            let mut quiet_for: Option<Rectangle> = None;
            for row in rows {
                let mut fields = row.split_ascii_whitespace();
                let kind = fields.next();
                if kind == Some("quiet") {
                    let numbers: Vec<u16> = fields
                        .map(str::parse)
                        .collect::<Result<_, _>>()
                        .map_err(|_| "invalid quiet rectangle")?;
                    let [left, bottom, right, top] = numbers[..] else {
                        return Err("expected four quiet rectangle coordinates");
                    };
                    let rect = Rectangle {
                        left,
                        bottom,
                        right,
                        top,
                    };
                    // Like the recipe generator, allow at most one label mask
                    // inside the preceding island in this file. Islands cannot overlap.
                    if !rect.valid() || !quiet_for.take().is_some_and(|b| b.contains(rect)) {
                        return Err("expected one quiet rectangle inside its island");
                    }
                    plan.quiet.push(rect);
                    continue;
                }
                if !matches!(kind, Some("island" | "coast")) || plan.areas.len() >= MAX_AREAS {
                    return Err("expected an island, at most twelve in a playset");
                }
                let key = fields.next().ok_or("missing island name")?;
                if key.len() > 32
                    || !key.as_bytes()[0].is_ascii_lowercase()
                    || !key
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
                    || !names.insert(key)
                {
                    return Err("invalid or repeated island name");
                }
                let numbers: Vec<u16> = fields
                    .map(str::parse)
                    .collect::<Result<_, _>>()
                    .map_err(|_| "expected positive whole numbers")?;
                let [left, bottom, right, top, x, z, ref ids @ ..] = numbers[..] else {
                    return Err("expected a rectangle, a point and ordered state numbers");
                };
                let bounds = Rectangle {
                    left,
                    bottom,
                    right,
                    top,
                };
                let area = Area { bounds, permanent: kind == Some("coast"), x, z };
                if !(left < x && x < right && bottom < z && z < top)
                    || !bounds.valid()
                    || ids.is_empty()
                    || ids.len() > 128
                {
                    return Err("invalid area, anchor or stages");
                }
                if plan.areas.iter().any(|a| a.bounds.overlaps(bounds)) {
                    return Err("two islands share a map area");
                }
                if ids
                    .iter()
                    .any(|&id| id == 0 || id >= 20_000 || !plan.states.insert(id as usize))
                {
                    return Err("invalid or repeated island state");
                }
                plan.areas.push(area);
                quiet_for = Some(bounds);
                plan.groups.push(ids.iter().map(|&id| id as usize).collect());
            }
            if plan.areas.len() == count {
                return Err("no island in land file");
            }
        }
        Ok(plan)
    }

    pub fn contains(&self, id: usize) -> bool {
        self.states.contains(&id)
    }

    /// A hand-edited save or another mod can flood the first stage out of order.
    /// Only a complete set of verified closures may cover the whole rectangle.
    pub fn paint(&self, wet: &BTreeMap<usize, Vec<usize>>, colours: &mut BTreeMap<usize, u32>) {
        for (area, group) in self.areas.iter().zip(&self.groups) {
            let all = !area.permanent && group
                .iter()
                .all(|id| wet.get(id).is_some_and(|land| !land.is_empty()));
            for id in group {
                if let Some(provinces) = wet.get(id) {
                    for &p in provinces {
                        colours.insert(p, if all { ALL_SUBMERGED } else { SUBMERGED });
                    }
                }
            }
        }
    }

    fn required(&self) -> u8 {
        if self.quiet.is_empty() {
            Map as u8 | Water as u8
        } else {
            ALL
        }
    }

    fn area_test(&self, pos: &str) -> String {
        self.areas
            .iter()
            .map(|area| area.bounds.inside(pos))
            .collect::<Vec<_>>()
            .join(" || ")
    }

    /// The map and water use the same world coordinates, before refraction.
    /// Sample the half-size mask at texel centres at mip zero even when zoomed
    /// out. If every stage is flooded, include the whole patch in the sea.
    pub fn mask(&self, water: bool) -> String {
        let (pos, uv) = if water {
            ("Input.pos", "Input.uv")
        } else {
            ("Input.prepos", "Input.uv2")
        };
        let mut body = format!("\n\t\t\tbool hseInArea = {};\n", self.area_test(pos));
        body += "\t\t\tbool hseWet = false;\n\t\t\tbool hseMarker = false;\n\t\t\tif (hseInArea)\n\t\t\t{\n";
        body += "\t\t\t\tfloat2 hseAnchor = float2(0.0f, 0.0f);\n";
        for area in &self.areas {
            body += &format!(
                "\t\t\t\tif ({}) hseAnchor = float2({}.5f, MAP_SIZE_Y - {}.5f);\n",
                area.bounds.inside(pos),
                area.x,
                area.z
            );
        }
        body += &MASK.replace("LOCAL_UV", uv);
        body
    }

    /// Accept only the shader set checked with this game build. Never stack on a
    /// different mod's edit. The water path includes the existing ground change.
    pub fn shader(&self, pass: Pass, bytes: &[u8]) -> Option<Vec<u8>> {
        let (_, _, expected) = PASSES.iter().find(|(kind, _, _)| *kind == pass)?;
        if self.areas.is_empty() || self.required() & pass as u8 == 0 || sha256(bytes) != *expected {
            return None;
        }
        let source = if pass == Water {
            ground::water_shader(bytes)?
        } else {
            bytes.to_vec()
        };
        let mut text = String::from_utf8(source).ok()?;
        match pass {
            Map => {
                let mask = self.mask(false);
                let mut terrain = mask.clone();
                terrain += "\t\t\tclip(hseWet ? -1.0f : 1.0f);\n";
                let start = prepend(&mut text, "PixelShaderTerrain", &terrain)?;
                // Never interpolate a marker into the game's occupation stripes.
                before(&mut text, start, "secondary_color_mask(", "if (!hseMarker) ")?;
                let start = prepend(&mut text, "PixelShaderUnderwater", &mask)?;
                // Keep the normal underwater lighting and fade. A constant
                // fade across the bounding box makes its four edges visible.
                before(&mut text, start, "clip(", "if (!hseWet) ")?;
                after_statement(
                    &mut text,
                    start,
                    "float3 normal =",
                    SEABED,
                )?;
            }
            Water => {
                let start = prepend(&mut text, "PixelShader", &self.mask(true))?;
                after_statement(
                    &mut text,
                    start,
                    "float waterShore =",
                    "\n\t\t\tif (hseWet) waterShore = 0.0f;",
                )?;
                // Water over the reserved patch never inherits a country tint,
                // occupation stripes or naval dominance graphics.
                after_statement(
                    &mut text,
                    start,
                    "float vBloomAlpha =",
                    "\n\t\t\tif (hseInArea) vBloomAlpha = 1.0f;",
                )?;
                for call in [
                    "gradient_border_apply(",
                    "secondary_color_mask(",
                    "dominance_fx_apply(",
                ] {
                    before(&mut text, start, call, "if (!hseInArea) ")?;
                }
            }
            Border | Name => {
                // Both passes run independently of terrain depth and have no
                // province texture. A mod may silence just a small strip or none.
                let pos = if pass == Border { "Input.pos" } else { "v.vPrepos" };
                let inside = self
                    .quiet
                    .iter()
                    .map(|q| q.inside(pos))
                    .collect::<Vec<_>>()
                    .join(" || ");
                let clip = format!("\n\t\t\tclip(({}) ? -1.0f : 1.0f);\n", inside);
                prepend(&mut text, "PixelShader", &clip)?;
            }
        }
        Some(text.into_bytes())
    }
}

// The prepared land replaces a bed at 89 on the stock height map. Its
// normal map stores RGB (128,128,255), sampled in R,B,G order. Only lower
// raised geometry. Leave deeper water and the game's own tint alone.
const SEABED: &str = r#"
            float hseFloor = 89.0f * vBorderLookup_HeightScale_UseMultisample_SeasonLerp.y;
            if (hseWet && Input.prepos.y > hseFloor + 0.0001f)
            {
                Input.prepos.y = hseFloor;
                normal = normalize(float3(1.0f, 255.0f, 1.0f));
            }"#;

// Read four neighbouring codes before interpolating coverage. Interpolating
// the colours first would invent a different code at every edge.
const MASK: &str = r#"                float2 hseScale = float2(MAP_POW2_X, MAP_POW2_Y);
                float2 hseSize = 0.5f * float2(MAP_SIZE_X, MAP_SIZE_Y);
                float2 hsePin = (floor(0.5f * hseAnchor * hseScale) + 0.75f) / hseSize;
                float4 hseKey = float4(255.0f, 0.0f, 255.0f, 254.0f);
                float4 hseFull = float4(0.0f, 255.0f, 0.0f, 254.0f);
                float4 hseCore = tex2Dlod(ProvinceSecondaryColorMap, float4(hsePin, 0.0f, 0.0f));
                float4 hseDiff = abs(hseCore * 255.0f - hseFull);
                hseWet = all(hseDiff < 0.5f);
                hseMarker = hseWet;
                // Three quarters into a cell of two map pixels is a texel centre.
                float2 hseAt = LOCAL_UV * hseSize - 0.75f;
                float2 hsePart = frac(hseAt);
                float2 hseFrom = floor(hseAt) + 0.75f;
                float hseCover = 0.0f;
                for (int hseJ = 0; hseJ < 2; ++hseJ)
                {
                    for (int hseI = 0; hseI < 2; ++hseI)
                    {
                        float2 hseCorner = float2(float(hseI), float(hseJ));
                        float2 hseSample = (hseFrom + hseCorner) / hseSize;
                        float4 hseCell = tex2Dlod(ProvinceSecondaryColorMap, float4(hseSample, 0.0f, 0.0f));
                        float2 hseWeight = 1.0f - abs(hsePart - hseCorner);
                        if (all(abs(hseCell * 255.0f - hseKey) < 0.5f) || all(abs(hseCell * 255.0f - hseFull) < 0.5f))
                        {
                            hseMarker = true;
                            hseCover += hseWeight.x * hseWeight.y;
                        }
                    }
                }
                hseWet = hseWet || hseCover > 0.28f;
            }
"#;

fn prepend(text: &mut String, entry: &str, block: &str) -> Option<usize> {
    let at = text
        .find(&format!("MainCode {entry}\n"))
        .or_else(|| text.find(&format!("MainCode {entry}\r\n")))?;
    let main = at + text[at..].find(" main(")?;
    let body = main + text[main..].find('{')? + 1;
    text.insert_str(body, block);
    Some(body + block.len())
}

fn before(text: &mut String, from: usize, token: &str, code: &str) -> Option<()> {
    let at = from + text[from..].find(token)?;
    text.insert_str(at, code);
    Some(())
}

fn after_statement(text: &mut String, from: usize, token: &str, code: &str) -> Option<()> {
    let at = text[from..].match_indices(token).find_map(|(offset, _)| {
        let index = from + offset;
        let line = text[..index].rsplit_once('\n')?.1;
        line.trim().is_empty().then_some(index)
    })?;
    let end = at + text[at..].find(';')? + 1;
    text.insert_str(end, code);
    Some(())
}

static INSTALLED: AtomicBool = AtomicBool::new(false);
static PLAN: OnceLock<Result<Plan, &'static str>> = OnceLock::new();
static DELIVERED: AtomicU8 = AtomicU8::new(0);
static FAILED: AtomicBool = AtomicBool::new(false);
const ALL: u8 = Map as u8 | Water as u8 | Border as u8 | Name as u8;

fn plan() -> Option<&'static Plan> {
    if !INSTALLED.load(SeqCst) || FAILED.load(SeqCst) {
        return None;
    }
    PLAN.get()?.as_ref().ok().filter(|p| !p.areas.is_empty())
}

pub(crate) fn enabled() -> bool {
    plan().is_some() && map::active() && ground::active()
}

pub(crate) fn ready() -> Option<&'static Plan> {
    let plan = plan()?;
    (DELIVERED.load(SeqCst) == plan.required() && map::active() && ground::active()).then_some(plan)
}

pub(crate) fn claims(id: usize) -> bool {
    ready().is_some_and(|p| p.contains(id))
}

fn read_plan(game: &Path, folders: &[PathBuf]) -> Result<Plan, &'static str> {
    let mut files = Vec::new();
    for folder in folders {
        let path = folder.join("hse/land.txt");
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return Err("unreadable land file"),
        };
        let mut text = String::new();
        file.take(MAX_BYTES + 1)
            .read_to_string(&mut text)
            .map_err(|_| "invalid land file")?;
        files.push(text);
        if files.len() > MAX_AREAS {
            return Err("too many island files");
        }
    }
    let plan = Plan::parse(files.iter().map(String::as_str))?;
    if plan.areas.is_empty() {
        return Ok(plan);
    }
    let fx = game.join("gfx/FX");
    for (pass, name, _) in PASSES {
        if plan.required() & pass as u8 == 0 {
            continue;
        }
        let rel = PathBuf::from("gfx/FX").join(name);
        let file = fx.join(name);
        if folders.iter().any(|folder| folder.join(&rel).exists())
            || crate::insertions::wanted(&file.to_string_lossy().to_ascii_lowercase())
        {
            return Err("an active mod also changes the island shaders");
        }
        let source = std::fs::read(file).map_err(|_| "missing island shader")?;
        plan.shader(pass, &source)
            .ok_or("the island shaders differ from the supported set")?;
    }
    log::line(&format!(
        "land: {} areas, {} states, {} quiet rectangles, {} shaders checked",
        plan.areas.len(),
        plan.states.len(),
        plan.quiet.len(),
        plan.required().count_ones()
    ));
    Ok(plan)
}

/// Read the playset once, before the game's shader and script reads.
pub fn select(game: &Path, folders: &[PathBuf]) {
    if INSTALLED.load(SeqCst) {
        PLAN.get_or_init(|| {
            let result = read_plan(game, folders);
            if let Err(why) = result.as_ref() {
                log::line(&format!("land stays off: {why}"));
            }
            result
        });
    }
}

fn delivered(pass: Pass, ok: bool) {
    let Some(plan) = plan() else { return };
    let required = plan.required();
    if required & pass as u8 == 0 {
        return;
    }
    if !ok {
        FAILED.store(true, SeqCst);
        log::line(&format!("land stays off: {pass:?} shader delivery failed"));
        return;
    }
    let previous = DELIVERED.fetch_or(pass as u8, SeqCst);
    if previous != required && previous | pass as u8 == required {
        log::line(if required == ALL {
            "land: all four shaders delivered"
        } else {
            "land: terrain and water shaders delivered"
        });
    }
}

fn change(pass: Pass, bytes: &[u8]) -> Option<Vec<u8>> {
    let plan = plan()?;
    if plan.required() & pass as u8 == 0 {
        return None;
    }
    let result = plan.shader(pass, bytes);
    if result.is_none() {
        delivered(pass, false);
    }
    result
}

pub(crate) fn water(bytes: &[u8]) -> Option<Vec<u8>> {
    change(Water, bytes)
}

pub(crate) fn water_status(ok: bool) {
    delivered(Water, ok);
}

/// # Safety
/// Called after map and ground install, before the game reads the playset.
pub unsafe fn install(_: usize, _: &Build) -> Result<(), String> {
    if !map::active() || !ground::active() {
        return Err("requires map and ground".into());
    }
    INSTALLED.store(true, SeqCst);
    // Ground owns the existing water callback. Each path gets just one change.
    stubs::patch_with_status(
        "\\gfx\\fx\\pdxmap.shader",
        |b| change(Map, b),
        |ok| delivered(Map, ok),
    );
    stubs::patch_with_status(
        "\\gfx\\fx\\border.shader",
        |b| change(Border, b),
        |ok| delivered(Border, ok),
    );
    stubs::patch_with_status(
        "\\gfx\\fx\\mapname.shader",
        |b| change(Name, b),
        |ok| delivered(Name, ok),
    );
    Ok(())
}

/// # Safety
/// Called before game start when a later installation step fails.
pub unsafe fn uninstall() {
    INSTALLED.store(false, SeqCst);
    DELIVERED.store(0, SeqCst);
}
