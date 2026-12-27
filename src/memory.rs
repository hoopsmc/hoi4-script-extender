//! Reading and patching the memory of this process.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use windows_sys::Win32::System::Diagnostics::Debug::{FlushInstructionCache, ReadProcessMemory};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEM_RELEASE, MEM_RESERVE, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE,
    PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS,
    PAGE_READWRITE, PAGE_WRITECOPY, VirtualAlloc, VirtualFree, VirtualProtect, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// One committed region with uniform protection must cover the entire range.
fn region(address: usize, size: usize) -> Option<MEMORY_BASIC_INFORMATION> {
    let end = address.checked_add(size)?;
    if address == 0 || size == 0 {
        return None;
    }
    let mut info = std::mem::MaybeUninit::uninit();
    let length = size_of::<MEMORY_BASIC_INFORMATION>();
    let got = unsafe { VirtualQuery(address as *const _, info.as_mut_ptr(), length) };
    if got != length {
        return None;
    }
    let info = unsafe { info.assume_init() };
    (info.State == MEM_COMMIT
        && info.Protect & (PAGE_GUARD | PAGE_NOACCESS) == 0
        && end <= (info.BaseAddress as usize).checked_add(info.RegionSize)?)
    .then_some(info)
}

/// A custom part may commit only unused pages within the reservation.
pub(crate) fn reserved(address: usize, size: usize) -> bool {
    let Some(end) = address.checked_add(size) else {
        return false;
    };
    let mut info = std::mem::MaybeUninit::<MEMORY_BASIC_INFORMATION>::uninit();
    let length = size_of::<MEMORY_BASIC_INFORMATION>();
    if size == 0 || unsafe { VirtualQuery(address as *const _, info.as_mut_ptr(), length) } != length {
        return false;
    }
    let info = unsafe { info.assume_init() };
    info.State == MEM_RESERVE
        && (info.BaseAddress as usize)
            .checked_add(info.RegionSize)
            .is_some_and(|limit| end <= limit)
}

/// Ordinary data must already be writable. Never change its protection to make it fit.
pub fn writable(address: usize, size: usize) -> bool {
    region(address, size).is_some_and(|info| matches!(info.Protect & 0xff, PAGE_READWRITE | PAGE_WRITECOPY))
}

/// An indirect call must stay in the game's loaded image. A stand-in with base zero
/// may use functions from the test program, still on executable pages.
pub fn in_image_code(base: usize, address: usize) -> bool {
    region(address, 1).is_some_and(|info| {
        (base == 0 || (info.Type == MEM_IMAGE && info.AllocationBase as usize == base))
            && matches!(
                info.Protect & 0xff,
                PAGE_EXECUTE | PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY
            )
    })
}

/// Reads plain data. An address that is not readable gives `None` and never a crash.
pub fn read<T: Copy>(address: usize) -> Option<T> {
    let mut value = std::mem::MaybeUninit::<T>::uninit();
    let size = size_of::<T>();
    let mut done = 0;
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            value.as_mut_ptr().cast(),
            size,
            &mut done,
        )
    };
    (ok != 0 && done == size).then(|| unsafe { value.assume_init() })
}

/// Fills `values` from plain data. False when the address is not readable.
pub fn read_into<T: Copy>(address: usize, values: &mut [T]) -> bool {
    let size = size_of_val(values);
    let mut done = 0;
    let ok = unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            values.as_mut_ptr().cast(),
            size,
            &mut done,
        )
    };
    ok != 0 && done == size
}

/// Overwrites bytes and gives the page its old protection back.
///
/// # Safety
/// No thread may run code in this range, or depend on the data, while it changes.
pub unsafe fn write(address: usize, bytes: &[u8], executable: bool) -> bool {
    if region(address, bytes.len()).is_none() {
        return false;
    }
    let mut before = vec![0; bytes.len()];
    if !read_into(address, &mut before) {
        return false;
    }
    let open = if executable {
        PAGE_EXECUTE_READWRITE
    } else {
        PAGE_READWRITE
    };
    let at = address as *mut c_void;
    let mut old = 0;
    unsafe {
        if VirtualProtect(at, bytes.len(), open, &mut old) == 0 {
            return false;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), at.cast(), bytes.len());
        let mut ignored = 0;
        let flushed = !executable || FlushInstructionCache(GetCurrentProcess(), at, bytes.len()) != 0;
        if flushed && VirtualProtect(at, bytes.len(), old, &mut ignored) != 0 {
            return true;
        }
        // A caller treating this change as failed will not roll it back.
        // The range is still writable because the protection change failed or was skipped.
        std::ptr::copy_nonoverlapping(before.as_ptr(), at.cast(), before.len());
        if executable {
            FlushInstructionCache(GetCurrentProcess(), at, bytes.len());
        }
        if VirtualProtect(at, bytes.len(), old, &mut ignored) == 0 {
            crate::log::line("Windows could not restore page protection after a cancelled change.");
        }
    }
    false
}

/// Change a table entry only if it still belongs to the expected function.
///
/// # Safety
/// As [`write`]. No other thread may change this entry.
pub(crate) unsafe fn replace_pointer(slot: usize, from: usize, to: usize) -> bool {
    from != 0
        && to != 0
        && slot.is_multiple_of(align_of::<usize>())
        && read::<usize>(slot) == Some(from)
        && unsafe { write(slot, &to.to_le_bytes(), false) }
}

struct Redirect {
    original: Vec<u8>,
    patch: Vec<u8>,
}

impl Redirect {
    fn still_ours(&self, function: usize) -> bool {
        let mut current = vec![0; self.patch.len()];
        read_into(function, &mut current) && current == self.patch
    }
}

static REDIRECTED: Mutex<BTreeMap<usize, Redirect>> = Mutex::new(BTreeMap::new());

fn overlaps(active: &BTreeMap<usize, Redirect>, function: usize, end: usize) -> bool {
    active
        .range(..end)
        .next_back()
        .is_some_and(|(at, hook)| at + hook.patch.len() > function)
}

/// The game's own code at an address, also where a module of ours has put its jump.
pub fn code_at(address: usize) -> Option<[u8; 16]> {
    let end = address.checked_add(16)?;
    let redirected = REDIRECTED.lock().ok()?;
    let mut code = read::<[u8; 16]>(address)?;
    for (&start, hook) in redirected.range(..end).rev() {
        let last = (start + hook.original.len()).min(end);
        if last <= address {
            break;
        }
        if !hook.still_ours(start) {
            return None;
        }
        let first = address.max(start);
        code[first - address..last - address].copy_from_slice(&hook.original[first - start..last - start]);
    }
    Some(code)
}

/// Gives a function its original start back.
///
/// # Safety
/// As [`write`].
pub unsafe fn restore(function: usize) {
    if let Ok(mut redirected) = REDIRECTED.lock()
        && let Some(hook) = redirected.get(&function)
        && hook.still_ours(function)
        && unsafe { write(function, &hook.original, true) }
    {
        redirected.remove(&function);
    }
}

/// `jmp [rip]` followed by the target: 14 bytes, no register changed.
fn jump(target: usize) -> [u8; 14] {
    let mut code = [0xff, 0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    code[6..].copy_from_slice(&target.to_le_bytes());
    code
}

/// Copies the first `length` bytes of a function to new memory, followed by a jump to the rest.
/// Calling the result runs the original function. The bytes must be whole instructions that do not
/// depend on their own address.
pub fn trampoline(function: usize, length: usize) -> Option<usize> {
    trampoline_inner(function, length, None)
}

/// The map-name entry loads the current settings pointer relative to the
/// instruction. The slot is stable, but the settings object can change.
#[cfg(feature = "scene")]
pub(crate) fn map_names_fallback(function: usize, settings_slot: usize) -> Option<usize> {
    trampoline_inner(function, 16, Some(settings_slot))
}

fn trampoline_inner(function: usize, length: usize, names_slot: Option<usize>) -> Option<usize> {
    let end = function.checked_add(length)?;
    region(function, length)?;
    let redirected = REDIRECTED.lock().ok()?;
    if overlaps(&redirected, function, end) {
        return None;
    }
    let mut code = vec![0; length];
    if !read_into(function, &mut code) {
        return None;
    }
    drop(redirected);
    if let Some(slot) = names_slot {
        // Only the checked scene entry has this RIP-relative QWORD load at
        // offset six. Encode the equivalent absolute load into RAX so that
        // moving the prefix does not change its source or clobber arguments.
        let disp = i32::from_le_bytes(code.get(9..13)?.try_into().ok()?);
        if code.get(6..9)? != [0x48, 0x8b, 0x05]
            || function.checked_add(13)?.checked_add_signed(disp as isize)? != slot
        {
            return None;
        }
        code.splice(6..13, [0x48, 0xa1].into_iter().chain(slot.to_le_bytes()));
    }
    code.extend(jump(end));
    unsafe {
        let page = VirtualAlloc(
            std::ptr::null(),
            code.len(),
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        );
        if page.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), page.cast(), code.len());
        let mut old = 0;
        if VirtualProtect(page, code.len(), PAGE_EXECUTE_READ, &mut old) == 0
            || FlushInstructionCache(GetCurrentProcess(), page, code.len()) == 0
        {
            VirtualFree(page, 0, MEM_RELEASE);
            return None;
        }
        Some(page as usize)
    }
}

/// Sends every call of `function` to `target`. False when a module of ours is there already.
///
/// # Safety
/// As [`write`]. Cover whole instructions. A 13-byte redirect is valid
/// only at a Windows x64 function entry where R11 is volatile.
pub unsafe fn redirect(function: usize, length: usize, target: usize) -> bool {
    if length < 13 || target == 0 || region(function, length).is_none() {
        return false;
    }
    // The construction entry has exactly 13 bytes before a RIP-relative
    // instruction. Leave it at its original address. The trampoline's jump
    // back still preserves every register.
    let mut code = if length == 13 {
        let mut bytes = vec![0x49, 0xbb]; // mov r11, imm64
        bytes.extend(target.to_le_bytes());
        bytes.extend([0x41, 0xff, 0xe3]); // jmp r11
        bytes
    } else {
        jump(target).to_vec()
    };
    code.resize(length, 0x90);
    let mut original = vec![0u8; length];
    let Ok(mut redirected) = REDIRECTED.lock() else {
        return false;
    };
    let taken = overlaps(&redirected, function, function + length);
    if taken || !read_into(function, &mut original) || !unsafe { write(function, &code, true) } {
        return false;
    }
    redirected.insert(
        function,
        Redirect {
            original,
            patch: code,
        },
    );
    true
}
