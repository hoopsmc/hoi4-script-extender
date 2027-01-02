//! New script words. A word is the game's own `log` under another name, so it keeps the text after
//! `=`. Abilities that need words share this file: it adds them when the game reads its list, and
//! takes over the two `log` objects once for all of them.
//!
//! Each ability also takes `log = "<prefix> ..."`, which stays an ordinary log line for players
//! without the extender.

use crate::build_table::{Build, Code, code};
use crate::memory::{self, read};
use crate::moments::{self, Hook, Placed};
use crate::{flags, log};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

/// Offsets inside the game's script objects, the same for effects and triggers.
pub const TOKEN: usize = 0x20;
pub const TEXT: usize = 0x58;
/// Inside a scope: the division, as the two numbers that the save writes for it.
pub const SCOPE_UNIT: usize = 0x70;

pub struct Word {
    pub name: &'static str,
    pub effect: bool,
    pub trigger: bool,
}

/// Which tooltip the game is writing.
#[derive(Clone, Copy)]
pub enum Line {
    Effect { indent: i32 },
    Trigger { not: bool },
}

/// One ability with words of its own.
pub struct Client {
    pub name: &'static str,
    pub words: &'static [Word],
    /// In front of the text of an ordinary `log`, such as `lua:`.
    pub prefix: &'static str,
    /// `word` is the place in `words`, or none for a `log` with the prefix. False: not ours, the
    /// game carries it out as usual.
    pub effect: unsafe fn(word: Option<usize>, text: &str, object: usize, scope: usize) -> bool,
    /// As `effect`. None: not ours.
    pub trigger: unsafe fn(word: Option<usize>, text: &str, object: usize, scope: usize) -> Option<bool>,
    /// What the object says in a tooltip. None: what `log` says there, which is nothing.
    pub line: unsafe fn(word: Option<usize>, text: &str, object: usize, scope: usize, line: Line) -> Option<String>,
    /// Called once, when the game knows the words or cannot take them.
    pub ready: fn(bool),
}

/// A virtual function: its table, its position and what must stand there.
struct Slot {
    table: usize,
    slot: usize,
    function: Code,
}

/// The game's list from a script word to the thing that makes its object.
struct Words {
    list: usize,
    add: Code,
    maker: usize,
    help: usize,
    size: usize,
}

struct Places {
    log_effect: Slot,
    log_trigger: Slot,
    /// What the two write into a tooltip. For `log` that is nothing.
    effect_line: Slot,
    trigger_line: Slot,
    /// The start of the game reads its own lists of script words here, before any script.
    words: Code,
    words_length: usize,
    new: Code,
    effect_words: Words,
    trigger_words: Words,
}

const BUILDS: &[(&str, Places)] = &[(
    "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    Places {
        log_effect: Slot { table: 0x2d19de0, slot: 13, function: code(0x108a610, 0x3095_4355_aba0_d98b) },
        log_trigger: Slot { table: 0x2dbc0d0, slot: 22, function: code(0x175e900, 0x70d1_7662_9f54_2acf) },
        effect_line: Slot { table: 0x2d19de0, slot: 8, function: code(0x108a930, 0xae2d_c937_2ffa_b375) },
        trigger_line: Slot { table: 0x2dbc0d0, slot: 21, function: code(0x108a930, 0xae2d_c937_2ffa_b375) },
        words: code(0x677ad0, 0xa4e5_a1cd_f175_30e0),
        words_length: 15,
        new: code(0x2860a6c, 0x1aa2_0848_3c74_00ee),
        effect_words: Words {
            list: 0x36f4730,
            add: code(0x107bf70, 0x1fcf_84d7_6629_0c32),
            maker: 0x2d1a018,
            help: 0x2d19500,
            size: 0x10,
        },
        trigger_words: Words {
            list: 0x36f4780,
            add: code(0x1751230, 0x60d3_e0d8_0296_fbf8),
            maker: 0x2dbc1a8,
            help: 0x2dbb948,
            size: 0x18,
        },
    },
)];

impl Places {
    fn check(&self, base: usize) -> Result<(), String> {
        let slots = [&self.log_effect, &self.log_trigger, &self.effect_line, &self.trigger_line];
        moments::check(base, slots.iter().map(|slot| &slot.function).chain([
            &self.words, &self.new, &self.effect_words.add, &self.trigger_words.add,
        ]))?;
        for slot in slots {
            if read::<usize>(base + slot.table + 8 * slot.slot) != Some(base + slot.function.rva) {
                return Err(format!("the table at {:#x} is not as expected", slot.table));
            }
        }
        Ok(())
    }

    fn slots(&self) -> [(&Slot, usize); 4] {
        [
            (&self.log_effect, effect as *const () as usize),
            (&self.log_trigger, trigger as *const () as usize),
            (&self.effect_line, effect_line as *const () as usize),
            (&self.trigger_line, trigger_line as *const () as usize),
        ]
    }
}

#[derive(Clone, Copy)]
struct At {
    base: usize,
    build: &'static Build,
    places: &'static Places,
}

struct Known {
    client: &'static Client,
    /// The game's numbers for the words, in their order. Empty until the game knows them.
    tokens: Vec<i32>,
}

struct State {
    at: Option<At>,
    clients: Vec<Known>,
}

static STATE: Mutex<State> = Mutex::new(State { at: None, clients: Vec::new() });
static PLACED: Placed = Placed::new();
static WORDS: AtomicUsize = AtomicUsize::new(0);
static EFFECT: AtomicUsize = AtomicUsize::new(0);
static TRIGGER: AtomicUsize = AtomicUsize::new(0);
static EFFECT_LINE: AtomicUsize = AtomicUsize::new(0);
static TRIGGER_LINE: AtomicUsize = AtomicUsize::new(0);

/// Takes the two `log` objects for the first client, and only notes the next ones.
///
/// # Safety
/// The game at `base` must be this build, and must not run yet.
pub unsafe fn attach(base: usize, build: &Build, client: &'static Client) -> Result<(), String> {
    let mut state = STATE.lock().map_err(|_| "internal lock")?;
    if state.at.is_none() {
        let places = moments::places(BUILDS, build.sha256)?;
        let build = crate::build_table::find(build.sha256).ok_or("an unknown build")?;
        places.check(base)?;
        let hook = Hook {
            name: "script words",
            place: places.words,
            length: places.words_length,
            detour: after_words as *const () as usize,
            original: &WORDS,
        };
        EFFECT.store(base + places.log_effect.function.rva, SeqCst);
        TRIGGER.store(base + places.log_trigger.function.rva, SeqCst);
        EFFECT_LINE.store(base + places.effect_line.function.rva, SeqCst);
        TRIGGER_LINE.store(base + places.trigger_line.function.rva, SeqCst);
        unsafe { PLACED.install(base, &[hook])? };
        for (slot, ours) in places.slots() {
            let place = base + slot.table + 8 * slot.slot;
            if !unsafe { memory::replace_pointer(place, base + slot.function.rva, ours) } {
                unsafe { restore(At { base, build, places }) };
                return Err("the log objects could not be changed".into());
            }
        }
        state.at = Some(At { base, build, places });
    }
    state.clients.retain(|known| known.client.name != client.name);
    state.clients.push(Known { client, tokens: Vec::new() });
    Ok(())
}

/// # Safety
/// As [`attach`].
pub unsafe fn detach(client: &'static Client) {
    let Ok(mut state) = STATE.lock() else { return };
    state.clients.retain(|known| known.client.name != client.name);
    if state.clients.is_empty()
        && let Some(at) = state.at.take()
    {
        unsafe { restore(at) };
    }
}

unsafe fn restore(At { base, places, .. }: At) {
    for (slot, ours) in places.slots() {
        let place = base + slot.table + 8 * slot.slot;
        unsafe { memory::replace_pointer(place, ours, base + slot.function.rva) };
    }
    unsafe { PLACED.uninstall() };
}

unsafe extern "system" fn after_words(a: usize, b: usize, c: usize, d: usize) -> usize {
    let original = unsafe { std::mem::transmute::<usize, moments::Four>(WORDS.load(SeqCst)) };
    let result = unsafe { original(a, b, c, d) };
    let mut told = Vec::new();
    if let Ok(mut state) = STATE.lock()
        && let Some(at) = state.at
    {
        for known in state.clients.iter_mut().filter(|known| known.tokens.is_empty()) {
            match unsafe { add(at, known.client.words) } {
                Ok(tokens) => {
                    known.tokens = tokens;
                    told.push((known.client, true));
                }
                Err(why) => {
                    log::line(&format!("{} stays off: {why}", known.client.name));
                    told.push((known.client, false));
                }
            }
        }
    }
    for (client, ok) in told {
        (client.ready)(ok);
    }
    result
}

unsafe fn add(At { base, build, places }: At, words: &[Word]) -> Result<Vec<i32>, String> {
    let lists = [&places.effect_words, &places.trigger_words];
    let mut found = [0; 2];
    for (found, list) in found.iter_mut().zip(lists) {
        *found = read::<usize>(base + list.list).filter(|&list| list != 0).ok_or("the game has no list of words yet")?;
    }
    let new = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(base + places.new.rva) };
    let mut tokens = Vec::new();
    for word in words {
        let token = unsafe { flags::token_of(base, build, word.name) };
        if token <= 0 {
            return Err(format!("the game did not take the word {}", word.name));
        }
        for ((found, list), wanted) in found.into_iter().zip(lists).zip([word.effect, word.trigger]) {
            if !wanted {
                continue;
            }
            // The same three fields that the game writes for `log`. The game frees them with its list.
            unsafe {
                let entry = new(list.size);
                let field = entry as *mut usize;
                field.write(base + list.maker);
                field.add(1).write(base + list.help);
                if list.size > 0x10 {
                    field.add(2).write(1);
                }
                let add = std::mem::transmute::<usize, unsafe extern "system" fn(usize, i32, usize)>(base + list.add.rva);
                add(found, token, entry);
            }
        }
        tokens.push(token);
    }
    Ok(tokens)
}

/// A text of one of the game's script objects. Valid as long as the object.
///
/// # Safety
/// `place` must be a text object of the game.
pub unsafe fn text_at<'a>(place: usize) -> Option<&'a str> {
    unsafe {
        let field = place as *const usize;
        let (length, room) = (field.add(2).read(), field.add(3).read());
        let start = if room > 15 { field.read() } else { place };
        if length == 0 || length > 1 << 20 || start == 0 {
            return None;
        }
        std::str::from_utf8(std::slice::from_raw_parts(start as *const u8, length)).ok()
    }
}

/// Who a `log` object with this word and text belongs to: the client, the word and its text.
fn owner(clients: &[Known], token: i32, text: &'static str) -> Option<(&'static Client, Option<usize>, &'static str)> {
    for known in clients {
        if let Some(word) = known.tokens.iter().position(|&t| t == token) {
            return Some((known.client, Some(word), text));
        }
    }
    clients.iter().find_map(|known| {
        text.strip_prefix(known.client.prefix).map(|rest| (known.client, None, rest.trim_start()))
    })
}

unsafe fn found(object: usize) -> Option<(&'static Client, Option<usize>, &'static str)> {
    // The text lives as long as the object, which outlives the call.
    let text: &'static str = unsafe { text_at(object + TEXT) }?;
    let token = unsafe { *((object + TOKEN) as *const i32) };
    owner(&STATE.lock().ok()?.clients, token, text)
}

unsafe extern "system" fn effect(object: usize, scope: usize) -> usize {
    if let Some((client, word, text)) = unsafe { found(object) }
        && unsafe { (client.effect)(word, text, object, scope) }
    {
        return 0;
    }
    let original = unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize) -> usize>(EFFECT.load(SeqCst)) };
    unsafe { original(object, scope) }
}

unsafe extern "system" fn trigger(object: usize, scope: usize) -> u8 {
    if let Some((client, word, text)) = unsafe { found(object) }
        && let Some(answer) = unsafe { (client.trigger)(word, text, object, scope) }
    {
        return u8::from(answer);
    }
    unsafe { std::mem::transmute::<usize, unsafe extern "system" fn(usize, usize) -> u8>(TRIGGER.load(SeqCst))(object, scope) }
}

/// `out` is a place for a text of the game, not yet written.
unsafe extern "system" fn effect_line(object: usize, out: *mut usize, scope: usize, indent: i32) -> *mut usize {
    if let Some((client, word, text)) = unsafe { found(object) }
        && let Some(lines) = unsafe { (client.line)(word, text, object, scope, Line::Effect { indent }) }
    {
        return unsafe { give_text(out, &lines) };
    }
    type Lines = unsafe extern "system" fn(usize, *mut usize, usize, i32) -> *mut usize;
    unsafe { std::mem::transmute::<usize, Lines>(EFFECT_LINE.load(SeqCst))(object, out, scope, indent) }
}

unsafe extern "system" fn trigger_line(object: usize, out: *mut usize, scope: usize, not: u8) -> *mut usize {
    if let Some((client, word, text)) = unsafe { found(object) }
        && let Some(lines) = unsafe { (client.line)(word, text, object, scope, Line::Trigger { not: not != 0 }) }
    {
        return unsafe { give_text(out, &lines) };
    }
    type Lines = unsafe extern "system" fn(usize, *mut usize, usize, u8) -> *mut usize;
    unsafe { std::mem::transmute::<usize, Lines>(TRIGGER_LINE.load(SeqCst))(object, out, scope, not) }
}

/// Writes a text the way the game keeps one, in memory that the game can free.
pub(crate) unsafe fn give_text(out: *mut usize, text: &str) -> *mut usize {
    /// From this size on the game's texts lie on a multiple of 32, with the real start in front.
    const LARGE: usize = 0x1000;
    unsafe {
        std::ptr::write_bytes(out, 0, 4);
        out.add(3).write(15);
        let at = STATE.lock().ok().and_then(|state| state.at);
        let Some(At { base, places, .. }) = at.filter(|_| !text.is_empty()) else { return out };
        let start = if text.len() > 15 {
            let new = std::mem::transmute::<usize, unsafe extern "system" fn(usize) -> usize>(base + places.new.rva);
            let room = text.len() + 1;
            let start = if room >= LARGE {
                let whole = new(room + 39);
                let start = (whole + 39) & !31;
                ((start - 8) as *mut usize).write(whole);
                start
            } else {
                new(room)
            };
            out.write(start);
            out.add(3).write(text.len());
            start
        } else {
            out as usize
        };
        std::ptr::copy_nonoverlapping(text.as_ptr(), start as *mut u8, text.len());
        ((start + text.len()) as *mut u8).write(0);
        out.add(2).write(text.len());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no(_: bool) {}
    unsafe fn effect(_: Option<usize>, _: &str, _: usize, _: usize) -> bool { false }
    unsafe fn trigger(_: Option<usize>, _: &str, _: usize, _: usize) -> Option<bool> { None }

    unsafe fn line(_: Option<usize>, _: &str, _: usize, _: usize, _: Line) -> Option<String> { None }

    static ONE: Client = Client { name: "one", words: &[], prefix: "lua:", effect, trigger, line, ready: no };
    static TWO: Client = Client { name: "two", words: &[], prefix: "hse:", effect, trigger, line, ready: no };

    #[test]
    fn a_word_or_a_prefix_finds_its_own_ability() {
        let clients = [Known { client: &ONE, tokens: vec![5] }, Known { client: &TWO, tokens: vec![8, 9] }];
        let answer = |token, text| owner(&clients, token, text).map(|(c, w, t)| (c.name, w, t));
        assert_eq!(answer(9, "chained"), Some(("two", Some(1), "chained")));
        assert_eq!(answer(5, "x = 1"), Some(("one", Some(0), "x = 1")));
        assert_eq!(answer(1, "hse: mark a"), Some(("two", None, "mark a")));
        assert_eq!(answer(1, "lua: y"), Some(("one", None, "y")));
        assert_eq!(answer(1, "hello"), None);
    }
}
