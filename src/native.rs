//! Native parts of mods: a mod that brings program code of its own ships `hse/native/<name>.hsn`,
//! and beside it the library that the file names, if any. The extender puts the part into the running
//! game. No file of the game is changed, and several parts work side by side.
//!
//! A part is program code with every right of the player, so only parts whose SHA-256 is known to this
//! build of the extender are loaded. The public build knows none.
//!
//! The file is text, one entry per line, all places relative to the start of the game:
//!
//! ```text
//! native 1
//! build <SHA-256 of hoi4.exe>
//! library <file name> <SHA-256>        a library beside this file
//! off <module>                         a module of the extender that does the same work
//! code <place> <bytes>                 code of the part, at exactly this place behind the game
//! unwind <begin> <end> <data>          its entry for Windows' exception handling
//! write <place> <check> <bytes>        bytes of the game that change
//! pointer <place> <old> <new>          an address in a table of the game
//! call <place> <check> <function>      the 4 byte distance of a call that goes to the library
//! entry <place> <old> <function>       an address in a table that goes to the library
//! chain <field> <from> <place>         where another part sits at <place>, <field> leads on to it
//! ```

use crate::{build_table::Build, image, log, memory, sha256};
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use windows_sys::Win32::Foundation::{GENERIC_WRITE, HANDLE};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::System::Diagnostics::Debug::{
    FlushInstructionCache, IMAGE_RUNTIME_FUNCTION_ENTRY, IMAGE_RUNTIME_FUNCTION_ENTRY_0,
    RtlAddFunctionTable,
};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc,
    VirtualFree, VirtualProtect,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// SHA-256 of every `.hsn` file that may be loaded, given when the extender is built.
const KNOWN: &str = match option_env!("HSE_NATIVE") {
    Some(known) => known,
    None => "",
};

#[derive(Default, Debug)]
pub struct Part {
    pub name: String,
    pub build: String,
    pub library: Option<(String, String)>,
    pub off: Vec<String>,
    pub code: Vec<(usize, Vec<u8>)>,
    pub unwind: Vec<[u32; 3]>,
    pub write: Vec<(usize, u32, Vec<u8>)>,
    pub pointer: Vec<(usize, usize, usize)>,
    pub call: Vec<(usize, u32, String)>,
    pub entry: Vec<(usize, usize, String)>,
    pub chain: Option<(usize, usize, usize)>,
}

fn bytes(text: &str) -> Option<Vec<u8>> {
    if !text.is_ascii() || text.len() % 2 != 0 {
        return None;
    }
    (0..text.len()).step_by(2).map(|i| u8::from_str_radix(&text[i..i + 2], 16).ok()).collect()
}

/// FNV-1a. It says whether the game's bytes stand, without the bytes themselves in the file.
pub fn check(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c_9dc5, |sum, &byte| (sum ^ u32::from(byte)).wrapping_mul(0x0100_0193))
}

pub fn parse(text: &str, name: &str) -> Result<Part, String> {
    let mut part = Part { name: name.to_owned(), ..Part::default() };
    let mut lines = text.lines().enumerate();
    if lines.next().map(|(_, line)| line.trim()) != Some("native 1") {
        return Err("not a native part of a kind that this extender knows".into());
    }
    for (number, line) in lines {
        let words: Vec<&str> = line.split_whitespace().collect();
        let read = || -> Option<()> {
            let hex = |i: usize| usize::from_str_radix(words.get(i)?, 16).ok().filter(|&n| n < 1 << 31);
            let sum = |i: usize| u32::from_str_radix(words.get(i)?, 16).ok();
            let word = |i: usize| words.get(i).map(|word| (*word).to_owned());
            match *words.first()? {
                "build" => part.build = word(1)?,
                "library" => part.library = Some((word(1)?, word(2)?)),
                "off" => part.off.push(word(1)?),
                "code" => part.code.push((hex(1)?, bytes(words.get(2)?)?)),
                "unwind" => part.unwind.push([sum(1)?, sum(2)?, sum(3)?]),
                "write" => part.write.push((hex(1)?, sum(2)?, bytes(words.get(3)?)?)),
                "pointer" => part.pointer.push((hex(1)?, hex(2)?, hex(3)?)),
                "call" => part.call.push((hex(1)?, sum(2)?, word(3)?)),
                "entry" => part.entry.push((hex(1)?, hex(2)?, word(3)?)),
                "chain" => part.chain = Some((hex(1)?, hex(2)?, hex(3)?)),
                _ => return None,
            }
            Some(())
        };
        let mut read = read;
        if !words.is_empty() && read().is_none() {
            return Err(format!("line {} is wrong", number + 1));
        }
    }
    Ok(part)
}

struct Change {
    at: usize,
    before: Vec<u8>,
    new: Vec<u8>,
    executable: bool,
}

// Only a four-byte call that a verified part of this run actually installed
// can be the previous link. A difference alone is never permission to chain.
static CALLS: Mutex<BTreeMap<usize, (u32, [u8; 4])>> = Mutex::new(BTreeMap::new());

/// What a part changed, in order, so that it can go again.
#[derive(Default)]
pub struct Installed {
    applied: Vec<Change>,
}

impl Installed {
    /// # Safety
    /// As [`memory::write`].
    pub unsafe fn remove(self) {
        for change in self.applied.into_iter().rev() {
            if game_bytes(change.at, change.new.len()).as_ref() == Some(&change.new)
                && unsafe { memory::write(change.at, &change.before, change.executable) }
                && let Ok(mut calls) = CALLS.lock()
                && calls.get(&change.at).is_some_and(|(_, installed)| *installed == change.new.as_slice())
            {
                calls.remove(&change.at);
            }
        }
    }
}

fn game_bytes(at: usize, length: usize) -> Option<Vec<u8>> {
    let mut now = vec![0u8; length];
    memory::read_into(at, &mut now).then_some(now)
}

/// Memory near the game, close enough for a 4 byte distance.
unsafe fn near(base: usize, size: usize) -> Option<usize> {
    // Far enough behind the game to leave the exact places of other parts free.
    (1..1024usize).find_map(|step| {
        let wish = (base & !0xffff) + 0x0800_0000 + step * 0x10_0000;
        let page = unsafe {
            VirtualAlloc(wish as *const c_void, size, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE)
        };
        (!page.is_null()).then_some(page as usize)
    })
}

unsafe fn make_code(at: usize, size: usize) -> bool {
    let mut old = 0;
    unsafe {
        VirtualProtect(at as *const c_void, size, PAGE_EXECUTE_READ, &mut old) != 0
            && FlushInstructionCache(GetCurrentProcess(), at as *const c_void, size) != 0
    }
}

/// Puts one part into the game, all of it or nothing. `function` gives the address of a function of
/// its library.
///
/// # Safety
/// The game at `base` must be the build the part was made for, and must not use the changed places yet.
pub unsafe fn put_in(
    base: usize,
    part: &Part,
    function: &dyn Fn(&str) -> Option<usize>,
) -> Result<Installed, String> {
    let mut changes = Vec::new();
    let mut register = Vec::new();
    let mut onward = None;
    for (at, sum, new) in &part.write {
        let before = game_bytes(base + at, new.len()).ok_or("a place cannot be read")?;
        if check(&before) != *sum {
            match part.chain {
                Some((field, from, place)) if place == *at && new.len() == 4
                    && CALLS.lock().is_ok_and(|calls| calls.get(&(base + at))
                        .is_some_and(|(original, prior)| original == sum && prior.as_slice() == before)) => {
                    let step = i32::from_le_bytes(before[..].try_into().map_err(|_| "invalid call")?);
                    let other = (base + at + 4).wrapping_add_signed(step as isize);
                    onward = Some((field, other.wrapping_sub(base + from) as i64));
                }
                _ => return Err(format!("the place {at:x} is not as expected")),
            }
        }
        changes.push(Change { at: base + at, before, new: new.clone(), executable: true });
    }
    for (at, old, new) in &part.pointer {
        if memory::read::<usize>(base + at) != Some(base + old) {
            return Err(format!("the table at {at:x} is not as expected"));
        }
        let new = (base + new).to_le_bytes().to_vec();
        changes.push(Change { at: base + at, before: (base + old).to_le_bytes().into(), new, executable: false });
    }
    // A short jump to every function of the library, near enough for the game's calls.
    let used = part.call.len() + part.entry.len();
    if used > 0 {
        let size = used * 16;
        let block = unsafe { near(base, size) }.ok_or("no free memory near the game")?;
        let mut jumps = Vec::with_capacity(size);
        let mut jump = |name: &str| -> Result<usize, String> {
            let target = function(name).ok_or(format!("the library has no {name}"))?;
            let at = block + jumps.len();
            jumps.extend([0xff, 0x25, 2, 0, 0, 0, 0x90, 0x90]);
            jumps.extend(target.to_le_bytes());
            Ok(at)
        };
        for (at, sum, name) in &part.call {
            let before = game_bytes(base + at, 4).ok_or("a call cannot be read")?;
            if check(&before) != *sum {
                return Err(format!("the call at {at:x} is not as expected"));
            }
            let step = jump(name)?.wrapping_sub(base + at + 4) as i64;
            let step = i32::try_from(step).map_err(|_| "the free memory is too far away")?;
            register.push((base + at, (*sum, step.to_le_bytes())));
            changes.push(Change { at: base + at, before, new: step.to_le_bytes().into(), executable: true });
        }
        for (at, old, name) in &part.entry {
            if memory::read::<usize>(base + at) != Some(base + old) {
                return Err(format!("the table at {at:x} is not as expected"));
            }
            let new = jump(name)?.to_le_bytes().to_vec();
            changes.push(Change { at: base + at, before: (base + old).to_le_bytes().into(), new, executable: false });
        }
        unsafe { std::ptr::copy_nonoverlapping(jumps.as_ptr(), block as *mut u8, jumps.len()) };
        if !unsafe { make_code(block, size) } {
            return Err("the memory for the jumps stays without rights".into());
        }
    }
    changes.sort_by_key(|change| change.at);
    if changes.windows(2).any(|pair| pair[0].at + pair[0].new.len() > pair[1].at) {
        return Err("two changes overlap".into());
    }
    if onward.is_some() && part.code.is_empty() {
        return Err("the chain has no code".into());
    }
    if let (Some(first), Some(last)) = (
        part.code.iter().map(|(at, _)| at & !0xffff).min(),
        part.code.iter().map(|(at, code)| at + code.len()).max(),
    ) {
        let mut pieces = part.code.clone();
        if let Some((field, distance)) = onward {
            let distance = i32::try_from(distance).map_err(|_| "the other part is too far away")?;
            let place = pieces
                .iter_mut()
                .find(|(at, code)| *at <= field && field + 4 <= at + code.len())
                .ok_or("the chain leads out of the code")?;
            place.1[field - place.0..][..4].copy_from_slice(&distance.to_le_bytes());
        }
        let wish = (base + first) as *const c_void;
        let size = last - first;
        unsafe {
            let held = BEHIND.lock().is_ok_and(|b| b.0 <= base + first && base + last <= b.0 + b.1);
            if held && !memory::reserved(base + first, size) {
                return Err("another part has taken this code range".into());
            }
            let how = if held { MEM_COMMIT } else { MEM_RESERVE | MEM_COMMIT };
            let block = VirtualAlloc(wish, size, how, PAGE_READWRITE);
            if block as usize != base + first {
                if !block.is_null() && !held {
                    VirtualFree(block, 0, MEM_RELEASE);
                }
                return Err("the memory behind the game is taken, starting the game again helps".into());
            }
            for (at, code) in &pieces {
                std::ptr::copy_nonoverlapping(code.as_ptr(), (base + at) as *mut u8, code.len());
            }
            if !make_code(base + first, size) {
                return Err("the code of the part stays without rights".into());
            }
        }
        if !part.unwind.is_empty() {
            let mut table: Vec<IMAGE_RUNTIME_FUNCTION_ENTRY> = part
                .unwind
                .iter()
                .map(|&[begin, end, data]| IMAGE_RUNTIME_FUNCTION_ENTRY {
                    BeginAddress: begin,
                    EndAddress: end,
                    Anonymous: IMAGE_RUNTIME_FUNCTION_ENTRY_0 { UnwindInfoAddress: data },
                })
                .collect();
            table.sort_by_key(|entry| entry.BeginAddress);
            let table = table.leak();
            unsafe { RtlAddFunctionTable(table.as_ptr(), table.len() as u32, base as u64) };
        }
    }
    let mut installed = Installed::default();
    for change in changes {
        let done = game_bytes(change.at, change.new.len()).as_ref() == Some(&change.before)
            && unsafe { memory::write(change.at, &change.new, change.executable) };
        if !done {
            unsafe { installed.remove() };
            return Err("a place of the game could not be changed".into());
        }
        installed.applied.push(change);
    }
    if let Ok(mut calls) = CALLS.lock() {
        calls.extend(register);
    }
    Ok(installed)
}

static ON: AtomicBool = AtomicBool::new(false);
static BASE: AtomicUsize = AtomicUsize::new(0);
static GAME: OnceLock<&'static str> = OnceLock::new();
static ONCE: AtomicBool = AtomicBool::new(false);
/// The triggers of the parts that work, each with the mark of all its files.
static WORKING: Mutex<Vec<(&'static str, String)>> = Mutex::new(Vec::new());
static OFF: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The free memory right behind the game, taken before anything else can lie there: start and size.
static BEHIND: Mutex<(usize, usize)> = Mutex::new((0, 0));

/// Holds the memory behind the game for code that must lie at an exact place there.
unsafe fn hold(base: usize) {
    let Some(size) = memory::read::<u32>(base + 0x3c)
        .and_then(|header| memory::read::<u32>(base + header as usize + 0x50))
    else {
        return;
    };
    let start = (base + size as usize + 0xffff) & !0xffff;
    for size in [0x100_0000, 0x40_0000, 0x20_0000] {
        let block = unsafe { VirtualAlloc(start as *const c_void, size, MEM_RESERVE, PAGE_READWRITE) };
        if block as usize == start {
            if let Ok(mut behind) = BEHIND.lock() {
                *behind = (start, size);
            }
            return;
        }
        if !block.is_null() {
            unsafe { VirtualFree(block, 0, MEM_RELEASE) };
        }
    }
    log::line("native: the memory right behind the game is taken this time");
}

/// # Safety
/// The game at `base` must be this build. Nothing of it changes before it names its active mods.
pub unsafe fn install(base: usize, build: &Build) -> Result<(), String> {
    if KNOWN.is_empty() {
        return Err("this build knows no native part".into());
    }
    unsafe { hold(base) };
    BASE.store(base, Ordering::SeqCst);
    let _ = GAME.set(build.sha256);
    ON.store(true, Ordering::SeqCst);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ON.store(false, Ordering::SeqCst);
}

/// Has a native part taken over the work of this module?
pub fn replaces(module: &str) -> bool {
    OFF.lock().is_ok_and(|off| off.iter().any(|name| name == module))
}

/// The trigger `hse_native_<name>` of a part that works, when this path is its stub file.
pub fn trigger_of(path: &str) -> Option<&'static str> {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let working = WORKING.lock().ok()?;
    working
        .iter()
        .map(|&(name, _)| name)
        .find(|name| path.ends_with(&format!("\\common\\scripted_triggers\\{name}.txt")))
}

/// The mark of a part that works, by its trigger.
pub fn mark(trigger: &str) -> Option<String> {
    let working = WORKING.lock().ok()?;
    working.iter().find(|(name, _)| *name == trigger).map(|(_, mark)| mark.clone())
}

/// One number for all files of a folder with native parts: the part, its library and its data.
pub fn mark_of(folder: &Path) -> String {
    let Ok(entries) = std::fs::read_dir(folder) else { return String::new() };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.sort();
    let one = |file: &PathBuf| {
        let name = file.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        format!("{name} {}\n", sha256(&std::fs::read(file).unwrap_or_default()))
    };
    sha256(files.iter().map(one).collect::<String>().as_bytes())
}

/// Called once, when the game reads which mods are active. `folders` in their order.
pub fn start(user: &Path, folders: &[PathBuf]) {
    if !ON.load(Ordering::SeqCst) || ONCE.swap(true, Ordering::SeqCst) {
        return;
    }
    let mut parts = Vec::new();
    for folder in folders {
        let Ok(entries) = std::fs::read_dir(folder.join("hse").join("native")) else { continue };
        for path in entries.flatten().map(|entry| entry.path()) {
            if !path.extension().is_some_and(|end| end.eq_ignore_ascii_case("hsn")) {
                continue;
            }
            let name = path.file_stem().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
            let content = std::fs::read(&path).unwrap_or_default();
            if !KNOWN.split(',').any(|known| known == sha256(&content)) {
                log::line(&format!("native {name}: stays off, this extender does not know it"));
                continue;
            }
            match parse(&String::from_utf8_lossy(&content), &name) {
                Ok(part) if GAME.get().is_some_and(|game| *game == part.build) => {
                    parts.push((path, part));
                }
                Ok(_) => log::line(&format!("native {name}: stays off, made for another version of the game")),
                Err(reason) => log::line(&format!("native {name}: stays off, {reason}")),
            }
        }
    }
    // A part that can lead on to another one comes after it.
    parts.sort_by_key(|(_, part)| part.chain.is_some());
    for (path, part) in &parts {
        match unsafe { load(path, part, user, folders) } {
            Ok(()) => log::line(&format!("native {}: ON", part.name)),
            Err(reason) => log::line(&format!("native {}: stays off, {reason}", part.name)),
        }
    }
}

unsafe fn load(path: &Path, part: &Part, user: &Path, folders: &[PathBuf]) -> Result<(), String> {
    let base = BASE.load(Ordering::SeqCst);
    let mut library = 0usize;
    if let Some((name, hash)) = &part.library {
        if name.contains(['/', '\\', ':']) {
            return Err("its library must lie beside it".into());
        }
        let file = path.with_file_name(name);
        let (_guard, data) = crate::installation::read(&file, crate::installation::MAX_DLL)
            .map_err(|_| format!("{name} cannot be read"))?;
        if sha256(&data) != *hash {
            return Err(format!("{name} is missing or not the right one"));
        }
        library = unsafe { LoadLibraryW(wide(&file).as_ptr()) } as usize;
        if library == 0 {
            return Err(format!("Windows does not load {name}"));
        }
        if let (Some(slot), Some(own)) =
            (image::import_slot(library, "KERNEL32.dll", "CreateFileW"), path.parent())
        {
            let mut roots = vec![own.to_owned()];
            roots.extend(folders.iter().rev().cloned());
            let _ = ROOTS.set((user.join("logs"), roots));
            let original = crate::stubs::original_create(slot)
                .ok_or("another tool changed the library's file access")?;
            CREATE.store(original, Ordering::SeqCst);
            if !unsafe { memory::replace_pointer(slot, original, open as CreateFileW as usize) } {
                return Err("the library's file access could not be changed".into());
            }
        }
    }
    let function = |name: &str| {
        let name: Vec<u8> = name.bytes().chain([0]).collect();
        unsafe { GetProcAddress(library as _, name.as_ptr()) }.map(|address| address as usize)
    };
    std::mem::drop(unsafe { put_in(base, part, &function)? });
    if let Ok(mut off) = OFF.lock() {
        off.extend(part.off.iter().cloned());
    }
    if let Ok(mut working) = WORKING.lock() {
        let mark = path.parent().map_or_else(String::new, mark_of);
        working.push((Box::leak(format!("hse_native_{}", part.name).into_boxed_str()), mark));
    }
    Ok(())
}

use crate::stubs::CreateFileW;

static CREATE: AtomicUsize = AtomicUsize::new(0);
/// Where a library's own files go, and where files without a folder are looked for.
static ROOTS: OnceLock<(PathBuf, Vec<PathBuf>)> = OnceLock::new();

fn wide(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// The better place of a file that a library names without a folder: what it writes goes to the
/// player's logs, what it reads comes from beside the library or from the active mods.
pub fn better_place(name: &str, writes: bool, logs: &Path, roots: &[PathBuf]) -> Option<PathBuf> {
    if name.contains(':') || name.starts_with(['\\', '/']) || name.contains("..") {
        return None;
    }
    if writes {
        return Some(logs.join(Path::new(name).file_name()?));
    }
    roots.iter().map(|root| root.join(name)).find(|path| path.is_file())
}

/// `CreateFileW` for the libraries of native parts.
unsafe extern "system" fn open(
    name: *const u16,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    const APPEND: u32 = 4;
    let create: CreateFileW =
        unsafe { std::mem::transmute::<usize, CreateFileW>(CREATE.load(Ordering::SeqCst)) };
    if name.is_null() {
        return unsafe { create(name, access, share, security, disposition, flags, template) };
    }
    let length = (0..32768).take_while(|&i| unsafe { *name.add(i) } != 0).count();
    let text = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, length) });
    let better = ROOTS.get().and_then(|(logs, roots)| {
        better_place(&text, access & (GENERIC_WRITE | APPEND) != 0, logs, roots)
    });
    let path = better.map(|path| wide(&path));
    let name = path.as_ref().map_or(name, |path| path.as_ptr());
    unsafe { create(name, access, share, security, disposition, flags, template) }
}
