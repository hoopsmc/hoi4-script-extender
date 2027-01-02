//! Up to 32 named numbers from script for the map shaders.
//!
//! A mod names its values in `hse/map_values.txt`: a variable of the script or the number of a
//! global flag. The shared shader file gets one constant buffer of ours in slot b13 with a float for
//! every name. The buffer is bound right after the game has shown a frame: the game clears all
//! bindings there, and it uses no slot above b4. Values glide to a new number in half a second.
//!
//! Script is read only on the game's own thread, at the input of a picture, also while the game is
//! paused. Only numbers go to the thread that draws. A `haze` line gets a finished effect: our
//! lines in the land shader blend a colour over the land by the value.

use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::{events, flags, frame, hour, log, map_view, moments, script_vars, stubs};
use std::ffi::c_void;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering::SeqCst};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub const TRIGGER: &str = "hse_feature_map_values";
pub const FILE: &str = "map_values.txt";
pub const MOST: usize = 32;
const MOST_BYTES: u64 = 16 << 10;
const GLIDE: Duration = Duration::from_millis(500);
const LOOK: Duration = Duration::from_millis(50);
/// The shader that draws the land, and the line that our haze follows.
const LAND: &str = "\\gfx\\fx\\pdxmap.shader";
const LAND_CODE: &str = "MainCode PixelShaderTerrain";
const LAND_LINE: &str = "vOut = DayNightWithBlend(";
const HAZE: &str = "// hse haze";
/// The slot of our buffer in the shaders. The game's own shaders end at b4.
const SLOT: u32 = 13;

#[derive(Clone, Copy)]
struct Places {
    /// present(renderer): shows the frame, clears every binding and starts the next one.
    present: Code,
    /// Reads the swap chain at +0x4f8, so the renderer is laid out as expected.
    swapchain: Code,
    /// Reads the device at +0x520.
    device: Code,
    /// Keeps the new Direct3D 11 renderer. Its first instruction names the place.
    renderer: Code,
    global: usize,
}

const LAYOUTS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        present: code(0x24caed0, 0xc2c0_e85d_8cbf_b6b4),
        swapchain: code(0x24caf30, 0x4a24_3f97_c04b_4352),
        device: code(0x24ca6c3, 0x127c_a4e6_e467_c217),
        renderer: code(0x24ca2c4, 0x5a5a_c5d2_fbcd_77cd),
        global: 0x38435c0,
    },
)];

const PROLOGUE: usize = 16;
const DEVICE: usize = 0x520;

#[derive(Clone, PartialEq, Debug)]
pub struct Value {
    pub name: String,
    /// `global.x`, `x` of the player's country, or `flag:hse_x`.
    pub source: String,
    /// The number that means 1.0.
    pub per: i16,
    /// The value while there is no number.
    pub start: f32,
}

/// A ready-made colour over the land that grows with a value.
#[derive(Clone, PartialEq, Debug)]
pub struct Haze {
    pub name: String,
    pub colour: [u8; 3],
    pub strength: f32,
}

#[derive(Default, Debug)]
pub struct File {
    pub values: Vec<Value>,
    pub hazes: Vec<Haze>,
}

fn word(text: &str, most: usize) -> bool {
    !text.is_empty() && text.len() <= most && text.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

fn source(text: &str) -> bool {
    match text.strip_prefix("flag:") {
        Some(flag) => flag.starts_with("hse_") && flag.len() <= 64 && word(&flag.to_ascii_lowercase(), 64),
        None => script_vars::is_name(text),
    }
}

/// The words after `haze`.
fn haze(words: &[&str]) -> Result<Haze, &'static str> {
    const FORM: &str = "expected: haze name colour=r,g,b [strength=0.6]";
    let [name, options @ ..] = words else { return Err(FORM) };
    if !word(name, 32) {
        return Err(FORM);
    }
    let (mut colour, mut strength) = (None, 0.6);
    for option in options {
        if let Some(text) = option.strip_prefix("colour=") {
            let parts: Result<Vec<u8>, _> = text.split(',').map(str::parse).collect();
            let parts = parts.ok().and_then(|p| <[u8; 3]>::try_from(p).ok());
            colour = Some(parts.ok_or("colour is three numbers from 0 to 255, as 90,13,115")?);
        } else if let Some(text) = option.strip_prefix("strength=") {
            let number = text.parse().ok().filter(|n: &f32| (0.0..=1.0).contains(n));
            strength = number.ok_or("strength is a number from 0 to 1")?;
        } else if option.starts_with("states=") {
            return Err("states= is not possible yet, a haze covers all land: remove it");
        } else {
            return Err(FORM);
        }
    }
    Ok(Haze { name: (*name).into(), colour: colour.ok_or(FORM)?, strength })
}

/// One file. A line is `name source [per] [start]` or `haze name colour=r,g,b [strength=0.6]`,
/// `#` starts a comment.
pub fn parse(text: &str) -> Result<File, String> {
    let mut all = File::default();
    for (number, raw) in text.trim_start_matches('\u{feff}').lines().enumerate() {
        let fail = |why: &str| format!("{FILE} line {}: {why}", number + 1);
        let words: Vec<&str> = raw.split('#').next().unwrap_or_default().split_ascii_whitespace().collect();
        let (name, from) = match words[..] {
            [] => continue,
            ["haze", ..] => {
                let haze = haze(&words[1..]).map_err(fail)?;
                if all.hazes.iter().any(|h| h.name == haze.name) {
                    return Err(fail("this value has two haze lines"));
                }
                all.hazes.push(haze);
                continue;
            }
            [name, from] | [name, from, _] | [name, from, _, _] => (name, from),
            _ => return Err(fail("expected: name source [per] [start]")),
        };
        if !word(name, 32) {
            return Err(fail("a name is up to 32 of a-z, 0-9 and _"));
        }
        if !source(from) {
            return Err(fail("the source is global.x, x or flag:hse_x"));
        }
        let per = match words.get(2) {
            None if from.starts_with("flag:") => 100,
            // A variable keeps its fractions, a flag has none.
            None => 1,
            Some(text) => text.parse().ok().filter(|per| *per > 0).ok_or_else(|| fail("per is a whole number from 1 to 32767"))?,
        };
        let start = match words.get(3) {
            None => 0.0,
            Some(text) => text.parse().ok().filter(|n: &f32| n.is_finite()).ok_or_else(|| fail("start is a number"))?,
        };
        if all.values.iter().any(|v| v.name == name) {
            return Err(fail("this name stands twice"));
        }
        if all.values.len() == MOST {
            return Err(fail("more than 32 values"));
        }
        all.values.push(Value { name: name.into(), source: from.into(), per, start });
    }
    Ok(all)
}

/// Which name has which float. A name keeps its place while the game runs, because the shader that
/// the game compiled knows it there.
#[derive(Default)]
pub struct Book {
    slots: Vec<(String, Option<Value>)>,
    hazes: Vec<Haze>,
}

impl Book {
    /// Takes the files of all mods in load order. The first line with a name counts for all.
    /// Returns what was wrong, each with the number of its mod.
    pub fn set(&mut self, mods: &[File]) -> Vec<(usize, String)> {
        let mut wrong = Vec::new();
        self.slots.iter_mut().for_each(|slot| slot.1 = None);
        self.hazes.clear();
        for (from, file) in mods.iter().enumerate() {
            for value in &file.values {
                let at = match self.slots.iter().position(|slot| slot.0 == value.name) {
                    Some(at) => at,
                    None if self.slots.len() < MOST => {
                        self.slots.push((value.name.clone(), None));
                        self.slots.len() - 1
                    }
                    None => {
                        wrong.push((from, format!("\"{}\" is one value too many, all mods share 32", value.name)));
                        continue;
                    }
                };
                match &self.slots[at].1 {
                    None => self.slots[at].1 = Some(value.clone()),
                    Some(first) if first != value => {
                        wrong.push((from, format!("\"{}\" is defined otherwise by a mod before, which counts", value.name)));
                    }
                    Some(_) => {}
                }
            }
        }
        // After all values, so that a haze may use the value of any mod.
        for (from, file) in mods.iter().enumerate() {
            for haze in &file.hazes {
                if !self.slots.iter().any(|slot| slot.0 == haze.name && slot.1.is_some()) {
                    wrong.push((from, format!("haze: no mod has a value \"{}\"", haze.name)));
                    continue;
                }
                match self.hazes.iter().find(|h| h.name == haze.name) {
                    None => self.hazes.push(haze.clone()),
                    Some(first) if first != haze => {
                        wrong.push((from, format!("haze \"{}\" is defined otherwise by a mod before, which counts", haze.name)));
                    }
                    Some(_) => {}
                }
            }
        }
        wrong
    }

    pub fn names(&self) -> Vec<String> {
        self.slots.iter().map(|slot| slot.0.clone()).collect()
    }

    pub fn hazes(&self) -> Vec<Haze> {
        self.hazes.clone()
    }

    fn values(&self) -> Vec<Option<Value>> {
        self.slots.iter().map(|slot| slot.1.clone()).collect()
    }
}

/// The numbers for the floats. `read` gives the number of a source, `None` for the start.
fn wanted(values: &[Option<Value>], mut read: impl FnMut(&str) -> Option<f64>) -> [f32; MOST] {
    let mut all = [0.0; MOST];
    for (to, value) in all.iter_mut().zip(values) {
        let Some(value) = value else { continue };
        *to = read(&value.source).map_or(value.start, |number| (number / f64::from(value.per)) as f32);
    }
    all
}

/// What the game's thread tells the thread that draws.
struct Wishes {
    target: [AtomicU32; MOST],
    start: [AtomicU32; MOST],
    /// Counts the campaigns and loads.
    campaign: AtomicUsize,
}

impl Wishes {
    const fn new() -> Self {
        Self { target: [const { AtomicU32::new(0) }; MOST], start: [const { AtomicU32::new(0) }; MOST], campaign: AtomicUsize::new(0) }
    }

    fn put(to: &[AtomicU32; MOST], values: &[f32; MOST]) {
        to.iter().zip(values).for_each(|(to, value)| to.store(value.to_bits(), SeqCst));
    }

    /// The numbers of a campaign. `new`: another campaign or load than before.
    fn publish(&self, values: &[f32; MOST], new: bool) {
        Self::put(&self.target, values);
        if new {
            self.campaign.fetch_add(1, SeqCst);
        }
    }

    /// What to show and for which campaign. Without a campaign every value is at its start, and
    /// the next campaign begins there.
    fn take(&self, in_campaign: bool) -> ([f32; MOST], (bool, usize)) {
        let campaign = (in_campaign, self.campaign.load(SeqCst));
        if !in_campaign {
            self.target.iter().zip(&self.start).for_each(|(to, from)| to.store(from.load(SeqCst), SeqCst));
        }
        (std::array::from_fn(|i| f32::from_bits(self.target[i].load(SeqCst))), campaign)
    }
}

/// The text for the shaders: one float for every name, and a define by which a shader asks for it.
pub fn declaration(names: &[String]) -> String {
    let mut text = String::from("\n\tcbuffer HseMapValues : register( b13 )\n\t{\n");
    names.iter().for_each(|name| text += &format!("\t\tfloat hse_value_{name};\n"));
    text += "\t};\n";
    names.iter().for_each(|name| text += &format!("\t#define HSE_VALUE_{name} 1\n"));
    text
}

/// The shared shader file with the declaration at the start of its first `Code` block.
pub fn with_declaration(bytes: &[u8], names: &[String]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if names.is_empty() || text.contains("HseMapValues") {
        return None;
    }
    let mut at = 0;
    let mut code = false;
    for line in text.split_inclusive('\n') {
        at += line.len();
        match line.trim() {
            "Code" => code = true,
            "[[" if code => {
                return Some([&bytes[..at], declaration(names).as_bytes(), &bytes[at..]].concat());
            }
            "" => {}
            _ => code = false,
        }
    }
    None
}

/// Our lines for the land shader.
pub fn haze_lines(hazes: &[Haze]) -> String {
    let mut text = format!("\t\t{HAZE}\n");
    for Haze { name, colour, strength } in hazes {
        let [r, g, b] = colour.map(|c| f32::from(c) / 255.0);
        text += &format!(
            "\t\t#ifdef HSE_VALUE_{name}\n\t\t\tvOut = lerp( vOut, float3( {r:.4}f, {g:.4}f, {b:.4}f ), saturate( hse_value_{name} ) * {strength:.4}f );\n\t\t#endif\n"
        );
    }
    text
}

/// The land shader with the haze lines after the one that finishes the colour of the land.
pub fn with_haze(bytes: &[u8], hazes: &[Haze]) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(bytes).ok()?;
    if hazes.is_empty() || text.contains(HAZE) {
        return None;
    }
    let mut at = 0;
    let mut land = false;
    for line in text.split_inclusive('\n') {
        at += line.len();
        let line = line.trim();
        if line.starts_with("MainCode ") {
            land = line == LAND_CODE;
        } else if land && line.starts_with(LAND_LINE) {
            return Some([&bytes[..at], haze_lines(hazes).as_bytes(), &bytes[at..]].concat());
        }
    }
    None
}

/// The way from the shown numbers to new ones.
pub struct Glide {
    from: [f32; MOST],
    to: [f32; MOST],
    since: Instant,
}

impl Glide {
    pub fn new(now: Instant) -> Self {
        Self { from: [0.0; MOST], to: [0.0; MOST], since: now }
    }

    pub fn at(&self, now: Instant) -> [f32; MOST] {
        let t = (now.saturating_duration_since(self.since).as_secs_f32() / GLIDE.as_secs_f32()).min(1.0);
        if t >= 1.0 {
            return self.to;
        }
        let t = t * t * (3.0 - 2.0 * t);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }

    /// New numbers. `jump`: at once, as after a load.
    pub fn aim(&mut self, to: [f32; MOST], now: Instant, jump: bool) {
        if jump {
            (self.from, self.to) = (to, to);
        } else if to != self.to {
            self.from = self.at(now);
            (self.to, self.since) = (to, now);
        }
    }
}

/// Our buffer on the game's device.
#[derive(Default)]
pub struct Gpu {
    device: usize,
    buffer: usize,
    sent: [f32; MOST],
}

/// The function at `slot` of a COM object's table.
unsafe fn method(object: usize, slot: usize) -> Option<usize> {
    let table = read::<usize>(object)?;
    read::<usize>(table.checked_add(slot * 8)?).filter(|&f| f != 0)
}

impl Gpu {
    /// Makes the buffer on this device if needed, writes it only when the numbers differ and binds
    /// it for pixel and vertex shaders. Returns true when it wrote.
    ///
    /// # Safety
    /// `context` is the immediate context of `device`, both alive, and no other thread uses it now.
    pub unsafe fn bind(&mut self, device: usize, context: usize, values: &[f32; MOST]) -> Option<bool> {
        type CreateBuffer = unsafe extern "system" fn(usize, *const [u32; 6], *const c_void, *mut usize) -> i32;
        type Update = unsafe extern "system" fn(usize, usize, u32, *const c_void, *const c_void, u32, u32);
        type Set = unsafe extern "system" fn(usize, u32, u32, *const usize);
        if device == 0 || context == 0 {
            return None;
        }
        let mut wrote = false;
        if self.device != device {
            unsafe { self.release() };
            // ByteWidth, default usage, constant buffer, no access, no flags, no stride.
            let shape = [(MOST * 4) as u32, 0, 4, 0, 0, 0];
            let create = unsafe { std::mem::transmute::<usize, CreateBuffer>(method(device, 3)?) };
            let mut buffer = 0;
            if unsafe { create(device, &shape, std::ptr::null(), &mut buffer) } < 0 || buffer == 0 {
                return None;
            }
            (self.device, self.buffer) = (device, buffer);
            wrote = true;
        }
        if wrote || self.sent != *values {
            let update = unsafe { std::mem::transmute::<usize, Update>(method(context, 48)?) };
            unsafe { update(context, self.buffer, 0, std::ptr::null(), values.as_ptr().cast(), 0, 0) };
            self.sent = *values;
            wrote = true;
        }
        for slot in [16, 7] {
            let set = unsafe { std::mem::transmute::<usize, Set>(method(context, slot)?) };
            unsafe { set(context, SLOT, 1, &self.buffer) };
        }
        Some(wrote)
    }

    /// The buffer keeps its device alive, so a new device never has the old one's address.
    unsafe fn release(&mut self) {
        if self.buffer != 0 {
            type Release = unsafe extern "system" fn(usize) -> u32;
            if let Some(function) = unsafe { method(self.buffer, 2) } {
                unsafe { std::mem::transmute::<usize, Release>(function)(self.buffer) };
            }
        }
        *self = Self::default();
    }
}

struct Screen {
    /// A change jumps to the new numbers.
    campaign: (bool, usize),
    glide: Glide,
    gpu: Gpu,
}

static BOOK: Mutex<Book> = Mutex::new(Book { slots: Vec::new(), hazes: Vec::new() });
static SCREEN: Mutex<Option<Screen>> = Mutex::new(None);
static WISHES: Wishes = Wishes::new();
/// When the game's thread looked last, and at which campaign.
static LOOKED: Mutex<Option<(Instant, hour::Campaign)>> = Mutex::new(None);
/// The names and the haze lines that the game's shaders have.
static SHADER: Mutex<(Vec<String>, Vec<Haze>)> = Mutex::new((Vec::new(), Vec::new()));
static OFFERED: AtomicBool = AtomicBool::new(false);
static GLOBAL: AtomicUsize = AtomicUsize::new(0);
static IN_GAME_SCREEN: AtomicUsize = AtomicUsize::new(0);
static ENTRY: AtomicUsize = AtomicUsize::new(0);
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The answer for a mod: the game took the shader with its names.
pub fn offered() -> bool {
    OFFERED.load(SeqCst)
}

fn read_file(folder: &std::path::Path) -> Option<Result<File, String>> {
    use std::io::Read;
    let file = match std::fs::File::open(folder.join("hse").join(FILE)) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return Some(Err("unreadable file".into())),
    };
    let mut text = String::new();
    Some(match file.take(MOST_BYTES + 1).read_to_string(&mut text) {
        Ok(n) if n as u64 <= MOST_BYTES => parse(&text),
        _ => Err("the file is too large or not UTF-8 text".into()),
    })
}

fn load(folders: &[PathBuf]) {
    let mut broken = Vec::new();
    let mods: Vec<File> = folders
        .iter()
        .enumerate()
        .map(|(at, folder)| match read_file(folder) {
            Some(Ok(file)) => file,
            Some(Err(why)) => {
                broken.push((at, why));
                File::default()
            }
            None => File::default(),
        })
        .collect();
    let mut book = lock(&BOOK);
    broken.extend(book.set(&mods));
    let count = book.names().len();
    Wishes::put(&WISHES.start, &wanted(&book.values(), |_| None));
    drop(book);

    for (at, why) in broken {
        let file = crate::faults::name(folders, &folders[at].join("hse").join(FILE));
        let (_, line, reason) = crate::faults::split(&why);
        log::line(&format!("map values: {file}, {why}"));
        crate::faults::add(crate::faults::Kind::Extender, &file, line, reason);
    }
    if count > 0 {
        log::line(&format!("map values: {count} values"));
    }
}

/// The active mods, when the game has read its list. That is before it reads a shader.
pub fn select(folders: &[PathBuf]) {
    if ENTRY.load(SeqCst) != 0 {
        load(folders);
    }
}

/// A saved file, read again. `None`: it has a name or a haze that the shaders lack, so the game must
/// restart. Sources, `per` and `start` count at once.
pub fn reread(folders: &[PathBuf]) -> Option<Result<(), String>> {
    if ENTRY.load(SeqCst) == 0 {
        return None;
    }
    folders.iter().for_each(|folder| crate::faults::forget(&crate::faults::name(folders, &folder.join("hse").join(FILE))));
    load(folders);
    let shader = lock(&SHADER);
    let book = lock(&BOOK);
    let known = book.names().iter().all(|name| shader.0.contains(name));
    (known && book.hazes() == shader.1).then_some(Ok(()))
}

fn change(text: &[u8]) -> Option<Vec<u8>> {
    let names = lock(&BOOK).names();
    if names.is_empty() {
        return None;
    }
    // Under Vulkan the game never makes this renderer.
    if read::<usize>(GLOBAL.load(SeqCst)).is_none_or(|renderer| renderer == 0) {
        log::line("map values off: the game does not draw with Direct3D 11");
        return None;
    }
    let changed = with_declaration(text, &names);
    match &changed {
        Some(_) => lock(&SHADER).0 = names,
        None => log::line("map values off: the shared shader file has no place for them"),
    }
    changed
}

fn change_land(text: &[u8]) -> Option<Vec<u8>> {
    let hazes = lock(&BOOK).hazes();
    if hazes.is_empty() || read::<usize>(GLOBAL.load(SeqCst)).is_none_or(|renderer| renderer == 0) {
        return None;
    }
    let changed = with_haze(text, &hazes);
    match &changed {
        Some(_) => lock(&SHADER).1 = hazes,
        None => log::line("map values: haze off, the land shader has no place for it"),
    }
    changed
}

/// At the input of every picture of a campaign, on the game's own thread, also while paused.
unsafe fn look(base: usize, build: &Build, _screen: usize) {
    if !offered() || hour::running() || hour::loading() {
        return;
    }
    let Some((campaign, _)) = hour::paint_campaign() else { return };
    let now = Instant::now();
    let last = *lock(&LOOKED);
    let new = last.is_none_or(|(_, seen)| seen != campaign);
    if !new && last.is_some_and(|(at, _)| now < at + LOOK) {
        return;
    }
    let values = lock(&BOOK).values();
    let flags = flags::global(base, build);
    let flag = |name: &str| flags.iter().find(|f| f.name.as_ref() == name).map(|f| f64::from(f.value));
    let numbers = match map_view::player(base, build) {
        Some(country) => unsafe {
            events::with_country(base, build, country, |scope| {
                wanted(&values, |source| match source.strip_prefix("flag:") {
                    Some(name) => flag(name),
                    None => script_vars::read_variable(base, build, scope, source)
                        .map(|number| number as f64 / script_vars::ONE as f64),
                })
            })
        },
        None => wanted(&values, |source| source.strip_prefix("flag:").and_then(flag)),
    };
    WISHES.publish(&numbers, new);
    *lock(&LOOKED) = Some((now, campaign));
}

/// Once per frame, on the thread that draws. It reads no script.
fn draw(renderer: usize) {
    if !offered() {
        return;
    }
    let Some(context) = read::<usize>(renderer) else { return };
    let Some(device) = read::<usize>(renderer + DEVICE) else { return };
    let now = Instant::now();
    let Ok(mut screen) = SCREEN.try_lock() else { return };
    let screen = screen.get_or_insert_with(|| Screen {
        campaign: (false, 0),
        glide: Glide::new(now),
        gpu: Gpu::default(),
    });
    let in_campaign = read::<usize>(IN_GAME_SCREEN.load(SeqCst)).is_some_and(|at| at != 0);
    let (to, campaign) = WISHES.take(in_campaign);
    screen.glide.aim(to, now, campaign != screen.campaign);
    screen.campaign = campaign;
    let values = screen.glide.at(now);
    unsafe { screen.gpu.bind(device, context, &values) };
}

type Present = unsafe extern "system" fn(usize) -> usize;

unsafe extern "system" fn present(renderer: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, Present>(ORIGINAL.load(SeqCst)) };
    let shown = unsafe { original(renderer) };
    draw(renderer);
    shown
}

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(LAYOUTS, build.sha256)?;
    let checks = [places.present, places.swapchain, places.device, places.renderer];
    if !checks.iter().all(|c| memory::in_image_code(base, base + c.rva) && hour::stands(base, c)) {
        return Err("the game's Direct3D renderer is not as expected".into());
    }
    script_vars::check(base, build)?;
    let at = base + places.present.rva;
    let rest = memory::trampoline(at, PROLOGUE).ok_or("no memory for the hook")?;
    ORIGINAL.store(rest, SeqCst);
    GLOBAL.store(base + places.global, SeqCst);
    IN_GAME_SCREEN.store(base + build.in_game_screen, SeqCst);
    if !unsafe { memory::redirect(at, PROLOGUE, present as Present as usize) } {
        return Err("the frame could not be hooked".into());
    }
    let step = frame::Step { name: "map_values", before: Some(look), after: None };
    if let Err(reason) = unsafe { frame::add(base, build, step) } {
        unsafe { memory::restore(at) };
        return Err(reason);
    }
    ENTRY.store(at, SeqCst);
    stubs::patch(LAND, change_land);
    stubs::patch_with_status(crate::ground::SHADER, change, |delivered| OFFERED.store(delivered, SeqCst));
    log::line("hook: map values");
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    OFFERED.store(false, SeqCst);
    let at = ENTRY.swap(0, SeqCst);
    if at != 0 {
        unsafe {
            frame::remove("map_values");
            memory::restore(at);
        }
    }
    if let Some(mut screen) = lock(&SCREEN).take() {
        unsafe { screen.gpu.release() };
    }
    *lock(&BOOK) = Book::default();
    *lock(&SHADER) = Default::default();
    *lock(&LOOKED) = None;
}

#[cfg(test)]
#[path = "map_values_tests.rs"]
mod tests;
