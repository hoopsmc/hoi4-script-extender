//! Shared by the installer and the optional signed updater.
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Foundation::FreeLibrary;
use windows_sys::Win32::Storage::FileSystem::{
    DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_INFO, FILE_FLAG_OPEN_REPARSE_POINT,
    FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_SHARE_READ, FileDispositionInfo, MoveFileW,
    SetFileInformationByHandle,
};
use windows_sys::Win32::System::LibraryLoader::LoadLibraryW;

pub const DLL: &str = "winmm.dll";
pub const OLD: &str = "winmm.dll.hse-old";
pub const MAX_DLL: u64 = 32 << 20;

// The startup line doubles as the DLL identifier in .rdata.
pub(crate) const IDENTITY: &str =
    concat!("HOI4 Script Extender ", env!("CARGO_PKG_VERSION"), ", Windows x64 module");

// Read-only compatibility with the two 0.1 releases. Never log this suffix.
pub(crate) const LEGACY_SUFFIX: &[u8] = b", single player only";

/// Identify old builds as well as current ones. A mention of the project and
/// a version number in a different tool's text does not make that file ours.
/// This identifies a file. It does not authenticate downloads.
pub fn version(bytes: &[u8]) -> Option<[u32; 3]> {
    const MARK: &[u8] = b"HOI4 Script Extender ";
    let suffix = &IDENTITY.as_bytes()[IDENTITY.find(',')?..];
    let pe = u32::from_le_bytes(bytes.get(60..64)?.try_into().ok()?) as usize;
    let header = bytes.get(pe..)?.get(..26)?;
    if !bytes.starts_with(b"MZ")
        || !header.starts_with(b"PE\0\0\x64\x86")
        || header[23] & 0x20 == 0 // IMAGE_FILE_DLL
        || header[24..26] != [0x0b, 0x02]
    // PE32+
    {
        return None;
    }
    // Both builds put the trigger name, banner and system export forwarding
    // strings in .rdata. Ignore appended data, e.g. a bundled copy of us.
    let count = u16::from_le_bytes(header[6..8].try_into().ok()?) as usize;
    let optional = u16::from_le_bytes(header[20..22].try_into().ok()?) as usize;
    let sections = bytes.get(pe + 24 + optional..)?.get(..count * 40)?;
    let section = sections.chunks_exact(40).find(|s| s.starts_with(b".rdata\0\0"))?;
    let size = u32::from_le_bytes(section[16..20].try_into().ok()?) as usize;
    let offset = u32::from_le_bytes(section[20..24].try_into().ok()?) as usize;
    let bytes = bytes.get(offset..)?.get(..size)?;
    const FORWARD: &[u8] = br"\\.\GLOBALROOT\SystemRoot\System32\winmm.timeGetTime";
    if !bytes.windows(11).any(|s| s == b"hse_present") || !bytes.windows(FORWARD.len()).any(|s| s == FORWARD)
    {
        return None;
    }
    bytes.windows(MARK.len()).enumerate().find_map(|(at, part)| {
        if part != MARK {
            return None;
        }
        let rest = &bytes[at + MARK.len()..];
        let end = rest
            .iter()
            .take(33)
            .position(|&c| !c.is_ascii_digit() && c != b'.')?;
        let legacy = matches!(&rest[..end], b"0.1.0" | b"0.1.1") && rest[end..].starts_with(LEGACY_SUFFIX);
        if !legacy && !rest[end..].starts_with(suffix) {
            return None;
        }
        let mut parts = std::str::from_utf8(&rest[..end])
            .ok()?
            .split('.')
            .map(|s| s.parse().ok());
        let found = [parts.next()??, parts.next()??, parts.next()??];
        parts.next().is_none().then_some(found)
    })
}

/// Keep the file closed to writes and renames while comparing or trying it.
/// Limit the read itself, including when a Workshop item changes on disk.
pub fn read(path: &Path, limit: u64) -> io::Result<(File, Vec<u8>)> {
    locked(path, limit, FILE_GENERIC_READ)
}

pub(crate) fn locked(path: &Path, limit: u64, access: u32) -> io::Result<(File, Vec<u8>)> {
    let file = OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)?;
    let meta = file.metadata()?;
    let invalid = || io::Error::other("expected a regular file within the size limit");
    if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 || meta.len() > limit {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    (&file).take(limit + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > limit {
        return Err(invalid());
    }
    Ok((file, bytes))
}

// Delete through the handle we checked. A path can change between closing
// a file and deleting it, especially while another installer is running.
pub(crate) fn dispose(file: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: 1 };
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn discard(path: &Path, expected: &[u8]) -> io::Result<()> {
    let (guard, bytes) = locked(path, MAX_DLL, FILE_GENERIC_READ | DELETE)?;
    if bytes != expected {
        return Err(io::Error::other("the file changed during installation"));
    }
    dispose(&guard)
}

/// A failed installation with only a backup left must stay recoverable.
pub fn tidy(game: &Path) {
    let old = game.join(OLD);
    if let Ok((guard, data)) = locked(&old, MAX_DLL, FILE_GENERIC_READ | DELETE)
        && let Some(previous) = version(&data)
        && let Ok((_current, installed)) = read(&game.join(DLL), MAX_DLL)
        && let Some(current) = version(&installed)
        && previous <= current
    {
        let _ = dispose(&guard);
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

/// Rust rename can overwrite an unrelated file on Windows.
pub fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    if unsafe { MoveFileW(wide(from).as_ptr(), wide(to).as_ptr()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn check(path: &Path, expected: &[u8], probe: bool) -> io::Result<()> {
    let (_guard, data) = read(path, MAX_DLL)?;
    if data != expected {
        return Err(io::Error::other("the file changed during installation"));
    }
    if probe {
        let library = unsafe { LoadLibraryW(wide(path).as_ptr()) };
        if library.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Windows cannot load this library",
            ));
        }
        unsafe { FreeLibrary(library) };
    }
    Ok(())
}

/// Only an embedded or signature-verified file may be tried. The running game
/// must try a different name to avoid reusing its already loaded module.
pub fn swap(game: &Path, previous: Option<&[u8]>, bytes: &[u8], in_game: bool) -> io::Result<()> {
    let file = game.join(DLL);
    let old = game.join(OLD);
    let stage = game.join(format!("{DLL}.hse-new-{}", std::process::id()));
    let mut output = OpenOptions::new()
        .create_new(true)
        .write(true)
        .access_mode(FILE_GENERIC_WRITE | DELETE)
        .share_mode(0)
        .open(&stage)?;
    if let Err(error) = output.write_all(bytes).and_then(|_| output.sync_all()) {
        let _ = dispose(&output);
        return Err(error);
    }
    drop(output);
    let mut staged = true;
    let result = (|| {
        check(&stage, bytes, in_game)?;
        if previous.is_some() {
            move_new(&file, &old)?;
        }
        let placed = (|| {
            if let Some(expected) = previous {
                check(&old, expected, false)?;
            }
            move_new(&stage, &file)?;
            staged = false;
            if let Err(error) = check(&file, bytes, !in_game) {
                // Never delete a replacement if another tool won the race.
                match discard(&file, bytes) {
                    Ok(()) => (),
                    Err(e) if e.kind() == io::ErrorKind::NotFound => (),
                    _ => return Err(io::Error::other("could not safely remove the changed library")),
                }
                return Err(error);
            }
            Ok(())
        })();
        if let Err(error) = placed {
            if previous.is_some()
                && let Err(restore) = move_new(&old, &file)
            {
                return Err(io::Error::other(format!(
                    "{error}. Restore {OLD} manually ({restore})"
                )));
            }
            return Err(error);
        }
        // The installer keeps the backup until Windows registration succeeds.
        // A running game keeps it until the next start.
        Ok(())
    })();
    if staged {
        let _ = discard(&stage, bytes);
    }
    result
}
