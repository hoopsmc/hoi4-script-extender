//! One log per game start: `%LOCALAPPDATA%\hoi4-script-extender\hse.log`.

use std::fs::{File, OpenOptions, create_dir_all};
use std::io::{Read, Seek, Write};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::PathBuf;
use std::sync::OnceLock;
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    GetFileInformationByHandle,
};

// One handle for the life of this process. A stalled file operation must
// never leave a Rust mutex held by a game or file-loading thread.
static LOG: OnceLock<File> = OnceLock::new();

pub fn folder() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|base| !base.is_empty())?;
    Some(PathBuf::from(base).join("hoi4-script-extender"))
}

pub fn start() {
    let Some(folder) = folder() else { return };
    let _ = create_dir_all(&folder);
    if let Some(file) = open(folder.join("hse.log"))
        && LOG.set(file).is_ok()
    {
        // The 0.1.0 installer looks for the full identifier in the DLL. Log just the name and version.
        static ID: &str = concat!("HOI4 Script Extender ", env!("CARGO_PKG_VERSION"), ", single player only");
        line(ID.split_once(',').unwrap().0);
        line(&format!("start: pid {}, build {}", std::process::id(), env!("HSE_BUILD")));
    }
}

/// Refuse to truncate a linked file, an unrelated file or another running game's log.
fn open(path: PathBuf) -> Option<File> {
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .ok()?;
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0 {
        return None;
    }
    let info = unsafe { info.assume_init() };
    if info.nNumberOfLinks != 1 || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return None;
    }
    if info.nFileSizeLow != 0 || info.nFileSizeHigh != 0 {
        const MARK: &[u8] = b"HOI4 Script Extender ";
        let mut start = [0; MARK.len()];
        file.read_exact(&mut start).ok()?;
        if start != MARK {
            return None;
        }
        file.rewind().ok()?;
        file.set_len(0).ok()?;
    }
    Some(file)
}

pub fn line(text: &str) {
    if let Some(mut file) = LOG.get() {
        // Submit the complete line in one write to the synchronous handle.
        let _ = file.write_all(format!("{text}\n").as_bytes());
        let _ = file.flush();
    }
}
