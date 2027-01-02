//! The answer to "is the extender here?".
//!
//! A mod ships small trigger files that say "no". While the extender works, the game reads "yes" in
//! their place. Only the read is answered differently: no file of the mod or the game is changed, and
//! the replacement disappears by itself when the game closes it.
//!
//! A module can also register a [`patch`]: the game then reads that file, whichever mod or folder it
//! comes from, with the module's change. A file inside a zipped mod is not opened by its own name and
//! is left alone.

use crate::{insertions, log, memory};
use std::cell::Cell;
use std::os::windows::ffi::OsStrExt;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, GENERIC_ALL, GENERIC_READ, GENERIC_WRITE,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, SetLastError,
};
use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
use windows_sys::Win32::Storage::FileSystem::{
    CREATE_NEW, DELETE, FILE_APPEND_DATA, FILE_ATTRIBUTE_TEMPORARY, FILE_BEGIN, FILE_FLAG_DELETE_ON_CLOSE,
    FILE_FLAG_OVERLAPPED, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_WRITE_DATA, OPEN_EXISTING, ReadFile,
    SetFilePointerEx, WriteFile,
};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::GetCurrentProcessId;

/// Says that the extender itself works. Every module has a trigger of its own.
pub const PRESENT: &str = "hse_present";

static PICTURES_ONLY: AtomicBool = AtomicBool::new(false);

/// From now on the game reads no changed file that it counts in its checksum. For a shared game,
/// called before anything is installed. It cannot be taken back in this run.
pub fn only_pictures() {
    PICTURES_ONLY.store(true, Ordering::SeqCst);
}

pub fn pictures_only() -> bool {
    PICTURES_ONLY.load(Ordering::SeqCst)
}

pub type CreateFileW =
    unsafe extern "system" fn(*const u16, u32, u32, *const SECURITY_ATTRIBUTES, u32, u32, HANDLE) -> HANDLE;

static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
/// The triggers that get a "yes". The file of each is `common/scripted_triggers/<name>.txt`.
static YES: OnceLock<Vec<&'static str>> = OnceLock::new();
static SERVED: AtomicUsize = AtomicUsize::new(0);

/// The new content of a file, or `None` when the file is not what the change expects.
pub type Change = fn(&[u8]) -> Option<Vec<u8>>;

/// No text file that is patched is larger.
pub(crate) const MOST_PATCHED: usize = 4 << 20;

struct Patch {
    ending: &'static str,
    change: Change,
    status: fn(bool),
    started: AtomicBool,
    said: AtomicBool,
}

static PATCHES: Mutex<Vec<Arc<Patch>>> = Mutex::new(Vec::new());

/// Registers a change for every file whose path ends so, such as `\\gfx\\fx\\some.fxh`, in lower
/// case and with backslashes.
pub fn patch(ending: &'static str, change: Change) {
    patch_with_status(ending, change, |_| {});
}

/// Report success only when the game receives the changed file.
pub fn patch_with_status(ending: &'static str, change: Change, status: fn(bool)) {
    if let Ok(mut patches) = PATCHES.lock() {
        patches.push(Arc::new(Patch {
            ending,
            change,
            status,
            started: AtomicBool::new(false),
            said: AtomicBool::new(false),
        }));
    }
}

/// The open file with the registered change, or the file itself.
unsafe fn patched(create: CreateFileW, file: HANDLE, path: &str) -> HANDLE {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    insertions::look(&path);
    let wanted = insertions::wanted(&path);
    // A loader working on one shader must not hold up unrelated opens.
    // Release the registry before any file I/O, callback or log write.
    let patches: Vec<Arc<Patch>> = {
        let Ok(patches) = PATCHES.lock() else { return file };
        patches.iter().filter(|p| path.ends_with(p.ending)).cloned().collect()
    };
    #[cfg(feature = "scene")]
    let river = crate::river_colour::wants(&path);
    #[cfg(feature = "scene")]
    let shade = river;
    #[cfg(not(feature = "scene"))]
    let shade = false;
    if patches.is_empty() && !wanted && !shade {
        return file;
    }
    for patch in &patches {
        if !patch.started.swap(true, Ordering::Relaxed) {
            log::line(&format!("patch: reading {path}"));
        }
    }
    let content = unsafe { content(file, MOST_PATCHED) };
    // First what the mods put in, then the change of a module.
    let inserted = content
        .as_deref()
        .filter(|_| wanted)
        .and_then(|text| insertions::change(&path, text));
    // Modules that share a file each get the text that the one before left.
    let mut changed: Option<Vec<u8>> = None;
    let mut done = Vec::with_capacity(patches.len());
    for patch in &patches {
        let next = changed
            .as_deref()
            .or(inserted.as_deref())
            .or(content.as_deref())
            .and_then(|text| (patch.change)(text));
        done.push(next.is_some());
        changed = next.or(changed);
    }
    let source = changed.as_deref().or(inserted.as_deref());
    #[cfg(feature = "scene")]
    let course = if river {
        source.or(content.as_deref()).and_then(crate::river_colour::shade)
    } else { None };
    #[cfg(feature = "scene")]
    let source = course.as_deref().or(source);
    let replacement = source.and_then(|new| unsafe { temporary(create, new) });
    #[cfg(feature = "scene")]
    if river {
        crate::river_colour::delivered(course.is_some() && replacement.is_some());
    }
    if content.is_none() || (replacement.is_none() && (changed.is_some() || inserted.is_some())) {
        log::line(&format!(
            "patch: could not deliver changes to {path}, using the original"
        ));
        if wanted {
            insertions::undelivered(&path);
        }
    }
    for (patch, done) in patches.iter().zip(done) {
        let delivered = done && replacement.is_some();
        (patch.status)(delivered);
        if delivered && !patch.said.swap(true, Ordering::Relaxed) {
            log::line(&format!("patch: changed {path}"));
        } else if !delivered {
            log::line(&format!("patch: a module leaves {path} as it is"));
        }
    }
    let Some(replacement) = replacement else {
        return file;
    };
    unsafe { CloseHandle(file) };
    replacement
}

/// Read only seekable files. On refusal the caller still gets the original from the beginning.
unsafe fn content(file: HANDLE, limit: usize) -> Option<Vec<u8>> {
    if unsafe { SetFilePointerEx(file, 0, std::ptr::null_mut(), FILE_BEGIN) } == 0 {
        return None;
    }
    let mut all = Vec::new();
    let mut part = [0u8; 16384];
    let bytes = loop {
        let mut done = 0;
        let size = part.len() as u32;
        let ok = unsafe { ReadFile(file, part.as_mut_ptr(), size, &mut done, std::ptr::null_mut()) };
        if ok == 0 || all.len() + done as usize > limit {
            break None;
        }
        if done == 0 {
            break Some(all);
        }
        all.extend_from_slice(&part[..done as usize]);
    };
    if unsafe { SetFilePointerEx(file, 0, std::ptr::null_mut(), FILE_BEGIN) } == 0 {
        return None;
    }
    bytes
}

/// The one of these triggers whose stub file this path names.
pub fn trigger_of(triggers: &[&'static str], path: &str) -> Option<&'static str> {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    triggers
        .iter()
        .copied()
        .find(|name| path.ends_with(&format!("\\common\\scripted_triggers\\{name}.txt")))
}

/// A namesake with other script must keep all of its contents.
fn is_stub(trigger: &str, content: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(content) else {
        return false;
    };
    let text = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
        .replace('=', " = ")
        .replace('{', " { ")
        .replace('}', " } ")
        .to_ascii_lowercase();
    let words: Vec<_> = text.split_ascii_whitespace().collect();
    words == [trigger, "=", "{", "always", "=", "no", "}"]
        || words
            == [
                trigger,
                "=",
                "{",
                "hidden_trigger",
                "=",
                "{",
                "always",
                "=",
                "no",
                "}",
                "}",
            ]
}

/// Identify this build in the answer. Whether a game checksum includes the comment is unverified.
pub fn answer(trigger: &str) -> String {
    let mark = crate::native::mark(trigger).unwrap_or_else(|| env!("HSE_BUILD").to_owned());
    format!("# {mark}\n{trigger} = {{\n\thidden_trigger = {{ always = yes }}\n}}\n")
}

/// A slot that names the right import can still point to another tool or be unresolved.
pub(crate) fn original_create(slot: usize) -> Option<usize> {
    let library: Vec<u16> = "kernel32.dll\0".encode_utf16().collect();
    let kernel = unsafe { GetModuleHandleW(library.as_ptr()) };
    if kernel.is_null() {
        return None;
    }
    let expected = unsafe { GetProcAddress(kernel, c"CreateFileW".as_ptr().cast()) }? as usize;
    memory::read::<usize>(slot).filter(|&address| address == expected)
}

/// Puts [`detour`] into the game's import table.
///
/// # Safety
/// `slot` must be the import entry of `CreateFileW`, and no other thread may use it yet.
pub unsafe fn install(slot: usize, yes: Vec<&'static str>) -> bool {
    let Some(original) = original_create(slot) else {
        return false;
    };
    if YES.get().is_some() {
        return false;
    }
    ORIGINAL.store(original, Ordering::SeqCst);
    let detour = detour as CreateFileW as usize;
    if !unsafe { memory::replace_pointer(slot, original, detour) } {
        return false;
    }
    // The game cannot open a file until installation finishes.
    let installed = YES.set(yes).is_ok();
    if installed {
        log::line("hook: CreateFileW");
    }
    installed
}

thread_local! {
    /// File checks can themselves read files through this import.
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn detour(
    name: *const u16,
    access: u32,
    share: u32,
    security: *const SECURITY_ATTRIBUTES,
    disposition: u32,
    flags: u32,
    template: HANDLE,
) -> HANDLE {
    let original: CreateFileW =
        unsafe { std::mem::transmute::<usize, CreateFileW>(ORIGINAL.load(Ordering::SeqCst)) };
    let file = unsafe { original(name, access, share, security, disposition, flags, template) };
    let error = unsafe { GetLastError() };
    #[cfg(feature = "general")]
    crate::hour::observe_menu();
    if file == INVALID_HANDLE_VALUE
        || name.is_null()
        || disposition != OPEN_EXISTING
        || access & GENERIC_READ == 0
        || access & (GENERIC_WRITE | GENERIC_ALL | DELETE | FILE_WRITE_DATA | FILE_APPEND_DATA) != 0
        || flags & (FILE_FLAG_OVERLAPPED | FILE_FLAG_DELETE_ON_CLOSE) != 0
    {
        unsafe { SetLastError(error) };
        return file;
    }
    let result = BUSY
        .try_with(|busy| {
            if busy.replace(true) {
                return file;
            }
            let opened = unsafe { serve(original, file, name) };
            busy.set(false);
            opened
        })
        .unwrap_or(file);
    unsafe { SetLastError(error) };
    result
}

unsafe fn serve(original: CreateFileW, file: HANDLE, name: *const u16) -> HANDLE {
    let length = (0..32768).take_while(|&i| unsafe { *name.add(i) } != 0).count();
    let path = String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, length) });
    if pictures_only() {
        return unsafe { patched(original, file, &path) };
    }
    let yes = YES.get().map(Vec::as_slice).unwrap_or_default();
    let trigger = trigger_of(yes, &path).or_else(|| crate::native::trigger_of(&path));
    #[cfg(feature = "general")]
    let trigger = trigger.filter(|name| *name != crate::land::TRIGGER || crate::land::enabled());
    #[cfg(feature = "general")]
    let trigger = trigger.filter(|name| *name != crate::water::TRIGGER || crate::water::enabled());
    // The trigger files are opened after the shared shader file. If a
    // replacement was rejected by then, a mod keeps its ordinary script fallback.
    #[cfg(feature = "general")]
    let trigger = trigger.filter(|name| match *name {
        crate::map_values::TRIGGER => crate::map_values::offered(),
        "hse_feature_ground_spread" | "hse_feature_ground_weather" => crate::ground::light_offered(),
        "hse_feature_ground_snowline" => crate::ground::snow_offered(),
        "hse_feature_cursor_light" => crate::ground::cursor_offered(),
        #[cfg(feature = "scene")]
        "hse_feature_river_colour" => crate::river_colour::offered(),
        _ => true,
    });
    #[cfg(feature = "camera")]
    let trigger = trigger.filter(|name| *name != crate::camera::TRIGGER || crate::camera::enabled());
    #[cfg(feature = "scene")]
    let trigger = trigger.filter(|name| match *name {
        crate::camera::scene::TRIGGER | crate::camera::scene::CUES => crate::camera::scene::enabled(),
        crate::camera::guide_pointer::TRIGGER => crate::camera::guide_pointer::enabled(),
        crate::camera::companions::TRIGGER => crate::camera::companions::enabled(),
        _ => true,
    });
    #[cfg(feature = "campaign-memory")]
    let trigger = trigger.filter(|name| *name != crate::campaign_memory::TRIGGER || crate::campaign_memory::enabled());
    #[cfg(feature = "general")]
    let trigger = trigger.filter(|name| *name != crate::division_mark::TRIGGER || crate::division_mark::enabled());
    #[cfg(feature = "lua")]
    let trigger = trigger.filter(|name| !matches!(*name, crate::lua_game::TRIGGER | crate::lua::map::TRIGGER | crate::lua::windows::game::TRIGGER) || crate::lua_game::enabled());
    let Some(trigger) = trigger
        .map(str::to_owned)
        .or_else(|| insertions::trigger_of(&path))
    else {
        return unsafe { patched(original, file, &path) };
    };
    if !unsafe { content(file, 16 << 10) }.is_some_and(|text| is_stub(&trigger, &text)) {
        log::line(&format!(
            "{trigger}: expected a single fallback trigger, left {path} unchanged"
        ));
        let file_name = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let why = "expected a single fallback trigger, the file is left unchanged";
        crate::faults::add(crate::faults::Kind::Extender, &format!("common/scripted_triggers/{file_name}"), 0, why);
        return file;
    }
    match unsafe { temporary(original, answer(&trigger).as_bytes()) } {
        Some(replacement) => {
            unsafe { CloseHandle(file) };
            log::line(&format!("{trigger}: answered yes for {path}"));
            replacement
        }
        None => {
            log::line(&format!(
                "{trigger}: could not answer, the mod reads its own \"no\""
            ));
            file
        }
    }
}

/// An open file with this content that Windows deletes when it is closed.
unsafe fn temporary(create: CreateFileW, content: &[u8]) -> Option<HANDLE> {
    let size = u32::try_from(content.len()).ok()?;
    let pid = unsafe { GetCurrentProcessId() };
    for _ in 0..8 {
        let number = SERVED.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("hse-{pid}-{number}.tmp"));
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        unsafe {
            let file = create(
                wide.as_ptr(),
                GENERIC_READ | GENERIC_WRITE | DELETE,
                FILE_SHARE_READ | FILE_SHARE_DELETE,
                std::ptr::null(),
                CREATE_NEW,
                FILE_ATTRIBUTE_TEMPORARY | FILE_FLAG_DELETE_ON_CLOSE,
                std::ptr::null_mut(),
            );
            if file == INVALID_HANDLE_VALUE {
                if matches!(GetLastError(), ERROR_FILE_EXISTS | ERROR_ALREADY_EXISTS) {
                    continue;
                }
                return None;
            }
            let mut done = 0;
            let ok = WriteFile(file, content.as_ptr(), size, &mut done, std::ptr::null_mut());
            if ok == 0 || done != size || SetFilePointerEx(file, 0, std::ptr::null_mut(), FILE_BEGIN) == 0 {
                CloseHandle(file);
                return None;
            }
            return Some(file);
        }
    }
    None
}
