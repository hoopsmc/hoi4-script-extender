//! One small record per declared choice in the local extender profile.
//! Keep the previous value until a complete new copy has reached the file.
use crate::{installation, sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, ErrorKind, Seek, SeekFrom, Write};
use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use windows_sys::Win32::Storage::FileSystem::{
    BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ, FILE_GENERIC_WRITE, FILE_READ_ATTRIBUTES,
    FILE_SHARE_READ, FILE_SHARE_WRITE, GetFileInformationByHandle,
};

const SIZE: usize = 80;
const LENGTH: usize = 2 * SIZE;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Action {
    Recall,
    Remember(i16),
    Forget,
}

fn invalid() -> io::Error {
    io::Error::other("invalid local story record")
}

// Keep both directories open without delete sharing for the length of the operation.
fn directory(path: &Path) -> io::Result<File> {
    let dir = OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
        .open(path)?;
    let meta = dir.metadata()?;
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(invalid());
    }
    Ok(dir)
}

fn record(key: &str, generation: u64, value: i16) -> [u8; SIZE] {
    let mut bytes = [0; SIZE];
    bytes[..4].copy_from_slice(b"HSM1");
    bytes[4..12].copy_from_slice(&generation.to_le_bytes());
    bytes[12..14].copy_from_slice(&value.to_le_bytes());
    let check = sha256(&[key.as_bytes(), &bytes[..16]].concat());
    bytes[16..].copy_from_slice(check.as_bytes());
    bytes
}

fn read_record(key: &str, bytes: &[u8]) -> Option<(u64, i16)> {
    let n = u64::from_le_bytes(bytes.get(4..12)?.try_into().ok()?);
    let value = i16::from_le_bytes(bytes.get(12..14)?.try_into().ok()?);
    (n > 0 && value > 0 && bytes == record(key, n, value)).then_some((n, value))
}

fn missing(action: Action) -> io::Result<Option<i16>> {
    match action {
        Action::Remember(_) => Err(invalid()),
        _ => Ok(None),
    }
}

fn first_writer(path: &Path) -> io::Result<(File, PathBuf)> {
    // Never open a previous draft for writing. The system can reuse an old
    // process ID and another writer can still be finishing the same slot.
    static NEXT: AtomicU64 = AtomicU64::new(0);
    for _ in 0..32 {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let draft = path.with_extension(format!("new-{}-{n}", std::process::id()));
        match OpenOptions::new()
            .access_mode(FILE_GENERIC_WRITE | DELETE)
            .share_mode(0)
            .create_new(true)
            .write(true)
            .open(&draft)
        {
            Ok(file) => return Ok((file, draft)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::from(ErrorKind::AlreadyExists))
}

fn publish_first(mut file: File, draft: &Path, path: &Path, data: &[u8; LENGTH]) -> io::Result<()> {
    if let Err(error) = file.write_all(data).and_then(|_| file.sync_all()) {
        let _ = installation::dispose(&file);
        return Err(error);
    }
    // The two directories stay pinned. Only the complete record can become
    // visible to readers. A concurrent first write wins without replacement.
    drop(file);
    if let Err(error) = installation::move_new(draft, path) {
        if let Ok((guard, bytes)) =
            installation::locked(draft, LENGTH as u64, FILE_GENERIC_READ | DELETE)
            && bytes == data.as_slice()
        {
            let _ = installation::dispose(&guard);
        }
        return Err(error);
    }
    Ok(())
}

/// The key is a digest of the declaring mod folder and slot. The script never names a path.
pub(super) fn apply(root: &Path, key: &str, action: Action) -> io::Result<Option<i16>> {
    if key.len() != 64
        || !key.bytes().all(|c| c.is_ascii_hexdigit())
        || matches!(action, Action::Remember(..=0))
    {
        return Err(invalid());
    }
    let _root = directory(root)?;
    let folder = root.join("memories");
    if matches!(action, Action::Remember(_)) {
        match std::fs::create_dir(&folder) {
            Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    let _dir = match directory(&folder) {
        Err(e) if e.kind() == ErrorKind::NotFound => return missing(action),
        result => result?,
    };
    let path = folder.join(format!("{key}.bin"));
    let access = FILE_GENERIC_READ
        | match action {
            Action::Recall => 0,
            Action::Forget => DELETE,
            Action::Remember(_) => FILE_GENERIC_WRITE,
        };
    let (mut file, bytes) = match installation::locked(&path, LENGTH as u64, access) {
        Err(e) if e.kind() == ErrorKind::NotFound => {
            let Action::Remember(value) = action else {
                return Ok(None);
            };
            let mut first = [0; LENGTH];
            first[..SIZE].copy_from_slice(&record(key, 1, value));
            let (file, draft) = first_writer(&path)?;
            publish_first(file, &draft, &path, &first)?;
            return Ok(Some(value));
        }
        result => result?,
    };
    let mut info = std::mem::MaybeUninit::<BY_HANDLE_FILE_INFORMATION>::uninit();
    if bytes.len() != LENGTH
        || unsafe { GetFileInformationByHandle(file.as_raw_handle(), info.as_mut_ptr()) } == 0
        || unsafe { info.assume_init() }.nNumberOfLinks != 1
    {
        return Err(invalid());
    }
    let (index, (n, current)) = bytes
        .chunks_exact(SIZE)
        .enumerate()
        .filter_map(|(i, part)| Some((i, read_record(key, part)?)))
        .max_by_key(|(_, (n, _))| *n)
        .ok_or_else(invalid)?;
    match action {
        Action::Recall => Ok(Some(current)),
        Action::Forget => {
            installation::dispose(&file)?;
            Ok(None)
        }
        Action::Remember(value) => {
            if current != value {
                let next = record(key, n.checked_add(1).ok_or_else(invalid)?, value);
                file.seek(SeekFrom::Start(((1 - index) * SIZE) as u64))?;
                file.write_all(&next)?;
                file.sync_data()?;
            }
            Ok(Some(value))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn interrupted_first(bytes: usize) {
        let root = std::env::temp_dir().join(format!("first-story-{}-{bytes}", std::process::id()));
        let folder = root.join("memories");
        std::fs::create_dir(&root).unwrap();
        std::fs::create_dir(&folder).unwrap();
        let key = sha256(b"first");
        let path = folder.join(format!("{key}.bin"));
        let (file, unfinished) = first_writer(&path).unwrap();
        file.set_len(bytes as u64).unwrap();
        drop(file); // The process died before the first record reached disk.
        let empty = apply(&root, &key, Recall);
        let written = apply(&root, &key, Remember(2));
        let later = apply(&root, &key, Recall);
        let forgotten = apply(&root, &key, Forget);
        assert_eq!(std::fs::read(&unfinished).unwrap(), vec![0; bytes]);
        std::fs::remove_file(unfinished).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
        assert_eq!(empty.unwrap(), None);
        assert_eq!(written.unwrap(), Some(2));
        assert_eq!(later.unwrap(), Some(2));
        assert_eq!(forgotten.unwrap(), None);
    }

    #[test]
    fn interrupted_first_empty() {
        interrupted_first(0);
    }

    #[test]
    fn interrupted_first_zeroed() {
        interrupted_first(LENGTH);
    }

    #[test]
    fn another_writer_can_finish_first() {
        let root = std::env::temp_dir().join(format!("story-race-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let path = root.join("slot.bin");
        let (file, draft) = first_writer(&path).unwrap();
        std::fs::write(&path, b"already here").unwrap();
        assert!(publish_first(file, &draft, &path, &[1; LENGTH]).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), b"already here");
        assert!(!draft.exists());
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn stories_survive_reopening_and_a_torn_write_but_do_not_follow_links() {
        let root = std::env::temp_dir().join(format!("story-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let key = sha256(b"example");
        let folder = root.join("memories");
        let path = folder.join(format!("{key}.bin"));
        assert_eq!(apply(&root, &key, Recall).unwrap(), None);
        assert!(!folder.exists());
        apply(&root, &key, Remember(2)).unwrap();
        apply(&root, &key, Remember(3)).unwrap();
        assert_eq!(apply(&root, &key, Recall).unwrap(), Some(3));
        let link = root.join("other");
        std::fs::hard_link(&path, &link).unwrap();
        assert!(apply(&root, &key, Remember(1)).is_err());
        assert!(apply(&root, &key, Forget).is_err());
        std::fs::remove_file(link).unwrap();
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[SIZE + 12] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(apply(&root, &key, Recall).unwrap(), Some(2));
        apply(&root, &key, Forget).unwrap();
        assert!(!path.exists());
        std::fs::write(&path, [1; LENGTH]).unwrap();
        assert!(apply(&root, &key, Remember(3)).is_err());
        assert!(apply(&root, &key, Forget).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), [1; LENGTH]);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(folder).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
