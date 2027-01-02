//! The game's side of the Lua bridge.
//!
//! The game gets a new word, `lua`, next to `log`: the same object with a text, in effects and in
//! triggers. When the game carries out such an object, its text runs as Lua. `log = "lua: ..."` does
//! the same and stays an ordinary log line for players without the extender.
//!
//! Everything that a script asks for goes through the game's own reader of script text, the way
//! `meta_effect` does it, so the game keeps its own checks, scopes and random numbers.

use crate::build_table::{Build, Code, code};
use crate::lua::{Game, Not, Source, Vm};
use crate::memory::read;
use crate::moments;
use crate::script_vars;
use crate::words::{self, Client, Line, TOKEN, Word, text_at};
use crate::{hour, log};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::Mutex;
use std::time::{Instant, SystemTime};

pub const TRIGGER: &str = "hse_feature_lua";
const WORD: &str = "lua";
/// In front of the text of an ordinary `log`.
const PREFIX: &str = "lua:";

/// Offsets inside the game's script objects, the same for effects and triggers.
const BITS: usize = 0x24;
const PLACE: usize = 0x2c;
const PLACE_KNOWN: usize = 0x34;
const FROM_TEXT: u32 = 0x800;
const CHILDREN: usize = 0x8;
const CHILD_COUNT: usize = 0x14;
/// Inside `set_variable`: the variable, the value, and whether that value is a formula.
const TARGET: usize = 0x58;
const VALUE_KIND: usize = 0x1f8;
const SEGMENT: usize = 0x118;

pub struct Places {
    set_variable: Slot,
    text_drop: Code,
    effects: Block,
    triggers: Block,
    /// The table and the number that the game gives a trigger block which it reads from a text.
    trigger_table: usize,
    trigger_token: i32,
    variable_place: Code,
}

/// A virtual function: its table, its position and what must stand there.
struct Slot {
    table: usize,
    slot: usize,
    function: Code,
}

struct Block {
    new: Code,
    carry_out: Code,
    lines: Code,
    drop: Code,
    read: Code,
    name: Code,
}

const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        set_variable: Slot { table: 0x2d253b0, slot: 13, function: code(0x10dedf0, 0xaf5f_1a29_5f68_d493) },
        text_drop: code(0x11c4d0, 0x7cb5_5df3_5426_877c),
        effects: Block {
            new: code(0x107c6d0, 0xa148_d4e8_89c8_9089),
            carry_out: code(0x107d7a0, 0x19a4_6159_72db_9d99),
            lines: code(0x107f5b0, 0x68a8_bc43_5f6a_b58f),
            drop: code(0x107c940, 0x60d3_e0d8_0296_fbf8),
            read: code(0xa47ec0, 0x70cc_faec_dd76_71c8),
            name: code(0x107efb0, 0xa5fd_d571_6ce9_3692),
        },
        triggers: Block {
            new: code(0x1752200, 0x940c_c9d8_fce7_5b9b),
            carry_out: code(0x17525c0, 0x2742_876c_08bc_e1db),
            lines: code(0x1755df0, 0xd93c_b301_2cb9_ad3f),
            drop: code(0x17524b0, 0x60d3_efd8_0297_1575),
            read: code(0xa48420, 0x70cc_faec_dd76_71c8),
            name: code(0x1755c00, 0xa5fd_d571_6ce9_3692),
        },
        trigger_table: 0x2b235f0,
        trigger_token: 0x2968,
        variable_place: code(0xa40540, 0x93e3_8572_d622_a666),
    },
)];

impl Places {
    fn check(&self, base: usize) -> Result<(), String> {
        let blocks = [&self.effects, &self.triggers];
        let blocks = blocks.into_iter().flat_map(|b| [&b.new, &b.carry_out, &b.lines, &b.drop, &b.read, &b.name]);
        let slot = &self.set_variable;
        moments::check(base, blocks.chain([&slot.function, &self.text_drop, &self.variable_place]))?;
        if read::<usize>(base + slot.table + 8 * slot.slot) != Some(base + slot.function.rva) {
            return Err(format!("the table at {:#x} is not as expected", slot.table));
        }
        Ok(())
    }
}

type CarryOut = unsafe extern "system" fn(usize, usize) -> u8;
type Drop1 = unsafe extern "system" fn(usize);

#[derive(Clone, Copy)]
struct At {
    base: usize,
    places: &'static Places,
    build: Build,
}

static AT: Mutex<Option<At>> = Mutex::new(None);
static READY: AtomicBool = AtomicBool::new(false);

static CLIENT: Client = Client {
    name: "lua",
    words: &[Word { name: WORD, effect: true, trigger: true }],
    prefix: PREFIX,
    effect,
    trigger,
    line,
    ready,
};

/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    let places = moments::places(BUILDS, build.sha256)?;
    places.check(base)?;
    script_vars::check(base, build)?;
    *AT.lock().map_err(|_| "internal lock")? = Some(At { base, places, build: *build });
    unsafe { words::attach(base, build, &CLIENT) }
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    READY.store(false, SeqCst);
    if AT.lock().ok().and_then(|mut at| at.take()).is_some() {
        unsafe { words::detach(&CLIENT) };
    }
}

/// The stub trigger says "yes" only when the game really knows the new word.
pub fn enabled() -> bool {
    READY.load(SeqCst)
}

fn ready(known: bool) {
    READY.store(known, SeqCst);
    if known {
        log::line("lua: effects and triggers know the word 'lua'");
    }
}

unsafe fn effect(_: Option<usize>, text: &str, object: usize, scope: usize) -> bool {
    with_vm(|vm, at| vm.effect(scope, text, place_of(object), &|| name_of(at, &at.places.effects, object)));
    true
}

unsafe fn trigger(_: Option<usize>, text: &str, object: usize, scope: usize) -> Option<bool> {
    let name = |at: At| move || name_of(at, &at.places.triggers, object);
    Some(with_vm(|vm, at| vm.trigger(scope, text, place_of(object), &name(at))).unwrap_or(false))
}

/// The lines for a tooltip.
unsafe fn line(_: Option<usize>, text: &str, object: usize, scope: usize, line: Line) -> Option<String> {
    with_vm(|vm, at| match line {
        Line::Effect { indent } => {
            let name = || name_of(at, &at.places.effects, object);
            vm.effect_text(scope, text, place_of(object), &name, indent)
        }
        Line::Trigger { not } => {
            let name = || name_of(at, &at.places.triggers, object);
            vm.trigger_text(scope, text, place_of(object), &name, not)
        }
    })
}

/// The game's own number for the file and line of an object.
fn place_of(object: usize) -> u64 {
    match read::<u8>(object + PLACE_KNOWN) {
        Some(1..) => read(object + PLACE).unwrap_or(0),
        _ => 0,
    }
}

fn name_of(at: At, block: &Block, object: usize) -> String {
    let name = unsafe {
        let mut text = [0usize; 4];
        let function = std::mem::transmute::<usize, unsafe extern "system" fn(usize, *mut usize) -> usize>(at.base + block.name.rva);
        function(object, text.as_mut_ptr());
        let name = text_at(text.as_ptr() as usize).map(str::to_owned);
        at.drop_text(&mut text);
        name.unwrap_or_default()
    };
    let name = name.trim_end_matches(": lua").trim_end_matches(": log");
    if name.is_empty() || name == "lua" || name == "log" { "script".into() } else { format!("{name} lua") }
}

impl At {
    unsafe fn drop_text(self, text: &mut [usize; 4]) {
        unsafe { std::mem::transmute::<usize, Drop1>(self.base + self.places.text_drop.rva)(text.as_mut_ptr() as usize) };
    }
}

thread_local! {
    /// The game answers triggers on several threads. Each has its own Lua with the same files, and
    /// since nothing is remembered between calls, it does not matter which one answers. They are not
    /// freed when a thread ends: the game may be gone by then.
    static VM: Cell<Option<&'static (u64, Rc<Vm>, At)>> = const { Cell::new(None) };
}

pub(crate) fn with_windows<T>(act: impl FnOnce(&Vm, u64, &Build) -> T) -> Option<T> {
    with_vm(|vm, at| act(vm, VERSION.load(SeqCst), &at.build))
}

fn with_vm<T>(act: impl FnOnce(&Vm, At) -> T) -> Option<T> {
    if !hour::is_single_player() {
        return None;
    }
    let ready = VM.get();
    if ready.is_some_and(|(_, vm, _)| vm.busy()) {
        return ready.map(|(_, vm, at)| act(vm, *at));
    }
    reload();
    let version = VERSION.load(SeqCst);
    let ready = match ready.filter(|(known, _, _)| *known == version) {
        Some(ready) => ready,
        None => {
            let at = (*AT.lock().ok()?)?;
            let files = SOURCES.lock().ok()?.clone();
            let vm = match Vm::new(Box::new(Asked::new(at)), &files) {
                Ok((vm, _)) => vm,
                Err(why) => {
                    say(&format!("lua: {why}"));
                    return None;
                }
            };
            let new: &'static _ = Box::leak(Box::new((version, Rc::new(vm), at)));
            VM.set(Some(new));
            new
        }
    };
    Some(act(&ready.1, ready.2))
}

// The files of the mods.

static FOLDERS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static SOURCES: Mutex<Vec<Source>> = Mutex::new(Vec::new());
static VERSION: AtomicU64 = AtomicU64::new(0);
static LOOKED: Mutex<Option<(Instant, Stamps)>> = Mutex::new(None);

type Stamps = BTreeMap<String, (PathBuf, Option<SystemTime>)>;

/// The files of `common/lua` by name. As with every file of the game, a later mod replaces a file of
/// the same name.
fn files(folders: &[PathBuf]) -> Stamps {
    let mut found = Stamps::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder.join("common").join("lua")) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            if path.extension().is_some_and(|end| end.eq_ignore_ascii_case("lua"))
                && let Some(name) = path.file_name()
            {
                let changed = std::fs::metadata(&path).and_then(|data| data.modified()).ok();
                found.insert(name.to_string_lossy().to_lowercase(), (path, changed));
            }
        }
    }
    found
}

fn sources(stamps: &Stamps) -> Vec<Source> {
    let text = |path: &Path| match std::fs::read(path).map(String::from_utf8) {
        Ok(Ok(text)) => text.trim_start_matches('\u{feff}').to_owned(),
        _ => "error('the file cannot be read as UTF-8 text', 0)".into(),
    };
    let name = |path: &Path| format!("common/lua/{}", path.file_name().unwrap_or_default().to_string_lossy());
    stamps.values().map(|(path, _)| Source { name: name(path), text: text(path) }).collect()
}

/// The folders of the active mods, in the order of the game. Called when the game reads its list.
pub fn select(folders: &[PathBuf]) {
    let Some(at) = AT.lock().ok().and_then(|at| *at) else { return };
    if let Ok(mut known) = FOLDERS.lock() {
        if *known == folders {
            return;
        }
        *known = folders.to_vec();
    }
    let stamps = files(folders);
    let new = sources(&stamps);
    for line in problems(at, &new) {
        log::line(&format!("lua: {line}"));
    }
    log::line(&format!("lua: {} files of common/lua", new.len()));
    publish(new, stamps);
}

fn list_fault(why: &str) {
    let (file, line, reason) = crate::faults::split(why);
    crate::faults::add(crate::faults::Kind::Lua, file.unwrap_or("common/lua"), line, reason);
}

fn problems(at: At, files: &[Source]) -> Vec<String> {
    crate::faults::forget("common/lua");
    let wrong = match Vm::new(Box::new(Asked::new(at)), files) {
        Ok((_, wrong)) => wrong,
        Err(why) => vec![why],
    };
    wrong.iter().for_each(|line| list_fault(line));
    wrong
}

fn publish(new: Vec<Source>, stamps: Stamps) {
    if let (Ok(mut sources), Ok(mut looked)) = (SOURCES.lock(), LOOKED.lock()) {
        *sources = new;
        *looked = Some((Instant::now(), stamps));
        VERSION.fetch_add(1, SeqCst);
    }
}

/// With `-debug` a changed file counts at the next call, at most a second later. A version with an
/// error is named in the log and the one before it stays.
fn reload() {
    static DEBUG: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*DEBUG.get_or_init(|| std::env::args().any(|word| matches!(word.as_str(), "-debug" | "--debug"))) {
        return;
    }
    let old = {
        let Ok(mut looked) = LOOKED.try_lock() else { return };
        let Some((when, stamps)) = looked.as_mut() else { return };
        if when.elapsed().as_millis() < 1000 {
            return;
        }
        *when = Instant::now();
        stamps.clone()
    };
    let Ok(folders) = FOLDERS.lock().map(|folders| folders.clone()) else { return };
    let stamps = files(&folders);
    if stamps == old {
        return;
    }
    let Some(at) = AT.lock().ok().and_then(|at| *at) else { return };
    let new = sources(&stamps);
    let wrong = problems(at, &new);
    for line in &wrong {
        log::line(&format!("lua: {line}"));
    }
    if wrong.iter().any(|line| !line.contains("' replaces the one of ")) {
        log::line("lua: the changed files have an error, the version before stays");
        if let Ok(mut looked) = LOOKED.lock() {
            *looked = Some((Instant::now(), stamps));
        }
        return;
    }
    log::line(&format!("lua: {} files read again", new.len()));
    publish(new, stamps);
}

/// A trigger can fail thousands of times a day. The log keeps the first of each.
fn say(text: &str) {
    // A script's own `log` lines name no file and line and are no fault.
    if crate::faults::split(text).1 > 0 {
        list_fault(text);
    }
    const SAME: u32 = 3;
    const ALL: usize = 2000;
    static SAID: Mutex<Option<(HashMap<String, u32>, usize)>> = Mutex::new(None);
    let Ok(mut said) = SAID.lock() else { return };
    let (texts, all) = said.get_or_insert_default();
    let count = texts.entry(text.to_owned()).or_insert(0);
    *count += 1;
    if *count > SAME || *all >= ALL {
        return;
    }
    let more = if *count == SAME { " (not logged again)" } else { "" };
    *all += 1;
    log::line(&format!("lua: {text}{more}"));
}

// What a script asks for.

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    Effect,
    Trigger,
}

/// A block of script that the game read from a text. It stays where it is: the game knows its address.
struct Read {
    block: Box<Room>,
    kind: Kind,
    at: At,
}

#[repr(C, align(16))]
struct Room([usize; 32]);

impl Read {
    fn new(at: At, kind: Kind, text: &str, scope: usize) -> Result<Self, String> {
        let places = if kind == Kind::Effect { &at.places.effects } else { &at.places.triggers };
        let mut block = Box::new(Room([0; 32]));
        let object = block.0.as_mut_ptr() as usize;
        // The game's `meta_effect` holds a list of pieces. Ours is one piece without a placeholder.
        let mut piece = [0usize; SEGMENT / 8];
        let bytes = text.as_bytes();
        if bytes.len() > 15 {
            piece[0] = bytes.as_ptr() as usize;
        } else {
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), piece.as_mut_ptr().cast(), bytes.len()) };
        }
        piece[2] = bytes.len();
        piece[3] = bytes.len().max(15);
        let pieces: [usize; 4] = [0, piece.as_ptr() as usize, 1 | 1 << 32, 0];
        let nothing = [0usize; 8];
        let mut written = [0usize; 4];
        unsafe {
            std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(at.base + places.new.rva)(object);
            if kind == Kind::Trigger {
                (object as *mut usize).write(at.base + at.places.trigger_table);
                ((object + TOKEN) as *mut i32).write(at.places.trigger_token);
            }
            let bits = (object + BITS) as *mut u32;
            bits.write(bits.read() | FROM_TEXT);
            type ReadText = unsafe extern "system" fn(usize, usize, usize, usize, usize) -> usize;
            std::mem::transmute::<usize, ReadText>(at.base + places.read.rva)(
                pieces.as_ptr() as usize,
                written.as_mut_ptr() as usize,
                object,
                scope,
                nothing.as_ptr() as usize,
            );
            at.drop_text(&mut written);
        }
        let read = Self { block, kind, at };
        if read.children() == 0 {
            return Err(format!("the game does not understand: {text} (its error.log says why)"));
        }
        Ok(read)
    }

    fn object(&self) -> usize {
        self.block.0.as_ptr() as usize
    }

    fn children(&self) -> i32 {
        read(self.object() + CHILD_COUNT).unwrap_or(0)
    }

    fn carry_out(&self, scope: usize) -> bool {
        let places = if self.kind == Kind::Effect { &self.at.places.effects } else { &self.at.places.triggers };
        unsafe { std::mem::transmute::<usize, CarryOut>(self.at.base + places.carry_out.rva)(self.object(), scope) != 0 }
    }

    /// The game's own lines for a tooltip.
    fn lines(&self, scope: usize, not: Not, indent: i32) -> String {
        let mut text = [0usize; 4];
        unsafe {
            if self.kind == Kind::Effect {
                type Lines = unsafe extern "system" fn(usize, *mut usize, usize, i32, u32) -> usize;
                let function = self.at.base + self.at.places.effects.lines.rva;
                std::mem::transmute::<usize, Lines>(function)(self.object(), text.as_mut_ptr(), scope, indent, 1);
            } else {
                type Lines = unsafe extern "system" fn(usize, *mut usize, usize, u8, i32, u32) -> usize;
                let function = self.at.base + self.at.places.triggers.lines.rva;
                std::mem::transmute::<usize, Lines>(function)(self.object(), text.as_mut_ptr(), scope, u8::from(not), indent, 0);
            }
            let lines = text_at(text.as_ptr() as usize).map(str::to_owned).unwrap_or_default();
            self.at.drop_text(&mut text);
            lines
        }
    }

    /// The `set_variable` inside. It is never carried out: only its two halves are used.
    fn set_variable(&self, name: &str) -> Result<usize, String> {
        let child = read::<usize>(self.object() + CHILDREN).and_then(read::<usize>);
        let right = |child: &usize| {
            read::<usize>(*child) == Some(self.at.base + self.at.places.set_variable.table)
                && read::<u8>(child + VALUE_KIND) == Some(0)
        };
        child.filter(right).ok_or_else(|| format!("the game does not understand the variable '{name}'"))
    }
}

impl Drop for Read {
    fn drop(&mut self) {
        let places = if self.kind == Kind::Effect { &self.at.places.effects } else { &self.at.places.triggers };
        unsafe { std::mem::transmute::<usize, Drop1>(self.at.base + places.drop.rva)(self.object()) };
    }
}

struct Asked {
    at: At,
    known: RefCell<HashMap<(Kind, String), Result<Rc<Read>, String>>>,
}

impl Asked {
    fn new(at: At) -> Self {
        Self { at, known: RefCell::default() }
    }

    /// Reading a text is the slow part, so each text is read once.
    fn read(&self, kind: Kind, text: String, scope: usize) -> Result<Rc<Read>, String> {
        const MOST: usize = 4096;
        let key = (kind, text);
        if let Some(known) = self.known.borrow().get(&key) {
            return known.clone();
        }
        let read = Read::new(self.at, kind, &key.1, scope).map(Rc::new);
        let old = {
            let mut known = self.known.borrow_mut();
            let old = if known.len() >= MOST { std::mem::take(&mut *known) } else { HashMap::new() };
            known.insert(key, read.clone());
            old
        };
        drop(old);
        read
    }
}

impl Game for Asked {
    fn widget(&self, target: &crate::lua::windows::Target, action: crate::lua::windows::Action) -> crate::lua::windows::Reply {
        crate::lua::windows::game::widget(target, action)
    }

    fn map(&self) -> Option<crate::lua::map::Graph> {
        crate::lua::map::snapshot(self.at.base)
    }

    fn distance(&self, a: usize, b: usize) -> Option<f64> {
        crate::lua::map::distance(self.at.base, a, b)
    }

    fn read(&self, scope: usize, name: &str) -> Result<i64, String> {
        let block = self.read(Kind::Effect, format!("set_variable = {{ hse_lua_value = {name} }}"), scope)?;
        let set = block.set_variable(name)?;
        unsafe { script_vars::value_of(self.at.base, &self.at.build, set, scope) }
            .ok_or_else(|| "no places for this game version".into())
    }

    fn write(&self, scope: usize, name: &str, value: i64) -> Result<(), String> {
        let block = self.read(Kind::Effect, format!("set_variable = {{ {name} = 0 }}"), scope)?;
        let target = block.set_variable(name)? + TARGET;
        // What the game computes itself, such as a number of factories, can only be read.
        if read::<[u8; 3]>(target + 9) != Some([0; 3]) {
            return Err(format!("'{name}' belongs to the game and can only be read"));
        }
        type Place = unsafe extern "system" fn(usize, usize, usize) -> *mut i64;
        let place = unsafe {
            std::mem::transmute::<usize, Place>(self.at.base + self.at.places.variable_place.rva)(target, scope, 0)
        };
        if place.is_null() {
            return Err(format!("'{name}' cannot be set in this scope"));
        }
        unsafe { place.write(value) };
        Ok(())
    }

    fn run(&self, scope: usize, text: &str) -> Result<(), String> {
        self.read(Kind::Effect, text.to_owned(), scope)?.carry_out(scope);
        Ok(())
    }

    fn check(&self, scope: usize, text: &str) -> Result<bool, String> {
        Ok(self.read(Kind::Trigger, text.to_owned(), scope)?.carry_out(scope))
    }

    fn describe(&self, scope: usize, text: &str, as_trigger: Option<Not>, indent: i32) -> Result<String, String> {
        let kind = if as_trigger.is_some() { Kind::Trigger } else { Kind::Effect };
        Ok(self.read(kind, text.to_owned(), scope)?.lines(scope, as_trigger.unwrap_or(false), indent))
    }

    fn log(&self, text: &str) {
        say(text);
    }
}
