//! Finds the game, puts the extender beside it and takes it out again.
#![cfg(windows)]

use std::fs;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
#[path = "../../src/installation.rs"]
mod installation;
pub use installation::move_new;
use installation::{DLL as FILE, MAX_DLL, OLD};

pub static EXTENDER: &[u8] = include_bytes!(env!("HSE_DLL_PATH"));
/// The mods that travel along: path below the game's mod folder, content.
pub static MODS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/mods.rs"));
const GAME: &str = "394360";

#[derive(Debug, PartialEq)]
pub enum Problem {
    NoGame,
    /// The rest is removed, the file beside the game may still be there.
    GameGone,
    Running,
    /// Another tool has a file with this name there. It stays.
    OtherTool(PathBuf),
    /// A mod folder with this name is there that we did not make. It stays.
    OtherMod(PathBuf),
    /// Windows or an antivirus program does not let the file run. It was taken out again.
    Blocked(PathBuf),
    Write(PathBuf, String),
}

impl Problem {
    /// What `--quiet` answers. 0 is done or already current.
    pub fn code(&self) -> u8 {
        match self {
            Problem::NoGame | Problem::GameGone => 1,
            Problem::Running => 2,
            Problem::OtherTool(_) | Problem::OtherMod(_) => 3,
            Problem::Write(..) => 4,
            Problem::Blocked(_) => 5,
        }
    }
}

/// Windows lets nobody write to a program that runs. Nothing is written here.
pub fn running(program: &Path) -> bool {
    const SHARING_VIOLATION: i32 = 32;
    let open = fs::OpenOptions::new().write(true).open(program);
    open.is_err_and(|error| error.raw_os_error() == Some(SHARING_VIOLATION))
}

#[derive(Debug, PartialEq)]
pub enum Done {
    Installed,
    Updated,
    /// The same or a newer version is there already.
    Current,
}

pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// The version of an extender, or `None` for a file that is not ours.
pub fn version(file: &[u8]) -> Option<Vec<u32>> {
    installation::version(file).map(Vec::from)
}

/// Every place where Steam keeps games, from its own list. A drive that is gone is no error.
fn libraries(steam: &Path) -> Vec<PathBuf> {
    let list = fs::read_to_string(steam.join("steamapps/libraryfolders.vdf")).unwrap_or_default();
    let mut found = vec![steam.to_owned()];
    for line in list.lines() {
        let mut parts = line.split('"').skip(1).step_by(2);
        if parts.next() == Some("path")
            && let Some(path) = parts.next()
        {
            found.push(PathBuf::from(path.replace(r"\\", r"\")));
        }
    }
    found
}

/// One path component, also on Windows. Do not let a manifest jump to
/// another drive, name a stream or refer to a parent directory.
fn leaf(name: &str) -> bool {
    !name.is_empty()
        && !name.ends_with(['.', ' '])
        && !name.contains(['/', '\\', ':', '\0', '"', '<', '>', '|', '?', '*'])
}

/// The folder of hoi4.exe.
pub fn game(steam: &[PathBuf]) -> Option<PathBuf> {
    steam.iter().flat_map(|steam| libraries(steam)).find_map(|library| {
        if !library.is_absolute() {
            return None;
        }
        let apps = library.join("steamapps");
        let entry = fs::read_to_string(apps.join(format!("appmanifest_{GAME}.acf"))).ok()?;
        let name = entry.lines().find_map(|line| {
            let mut parts = line.split('"').skip(1).step_by(2);
            (parts.next() == Some("installdir")).then(|| parts.next()).flatten()
        })?;
        leaf(name)
            .then(|| apps.join("common").join(name))
            .filter(|folder| folder.join("hoi4.exe").is_file())
    })
}

pub fn install(folder: &Path, new: &[u8]) -> Result<Done, Problem> {
    install_then(folder, new, || Ok(()))
}

fn install_then(folder: &Path, new: &[u8], finish: impl FnOnce() -> Result<(), Problem>) -> Result<Done, Problem> {
    let file = folder.join(FILE);
    let write = |error: io::Error| match error.raw_os_error() {
        Some(225 | 226) => Problem::Blocked(file.clone()),
        _ if error.kind() == io::ErrorKind::InvalidData => Problem::Blocked(file.clone()),
        _ => Problem::Write(folder.to_owned(), error.to_string()),
    };
    let Some(next) = version(new) else {
        return Err(Problem::Blocked(file));
    };
    let there = match installation::read(&file, MAX_DLL) {
        Ok((_, there)) => Some(there),
        Err(error) if error.kind() == io::ErrorKind::NotFound => None,
        Err(error) => return Err(write(error)),
    };
    if let Some(there) = &there {
        let Some(has) = version(there) else {
            return Err(Problem::OtherTool(file));
        };
        if there == new || has > next {
            finish()?;
            return Ok(Done::Current);
        }
        installation::tidy(folder);
    }
    installation::swap(folder, there.as_deref(), new, false).map_err(write)?;
    let old = folder.join(OLD);
    if let Err(problem) = finish() {
        let restore = || -> io::Result<()> {
            if let Some(previous) = &there {
                let (_, saved) = installation::read(&old, MAX_DLL)?;
                if saved != *previous {
                    return Err(io::Error::other("the backup changed"));
                }
            }
            installation::discard(&file, new)?;
            if there.is_some() {
                move_new(&old, &file)?;
            }
            Ok(())
        };
        if let Err(error) = restore() {
            return Err(Problem::Write(
                folder.to_owned(),
                format!("{problem:?}. Could not restore the previous installation ({error}). Check {FILE} and {OLD}."),
            ));
        }
        return Err(problem);
    }
    if let Some(previous) = &there {
        let _ = installation::discard(&old, previous);
    }
    Ok(if there.is_some() {
        Done::Updated
    } else {
        Done::Installed
    })
}

/// Takes only our own file out.
pub fn remove(folder: &Path) -> Result<bool, Problem> {
    let file = folder.join(FILE);
    let wrong = |error: io::Error| Problem::Write(folder.to_owned(), error.to_string());
    installation::tidy(folder);
    match installation::read(&file, MAX_DLL) {
        Ok((guard, there)) if version(&there).is_some() => {
            drop(guard);
            installation::discard(&file, &there).map(|_| true).map_err(wrong)
        }
        Ok(_) => Ok(false),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(wrong(error)),
    }
}

/// Lies in every mod folder that we put there. Only a folder with it is ever replaced or removed.
const OURS: &str = ".installed-by-helper";

fn mod_names(files: &[(&str, &[u8])]) -> io::Result<Vec<String>> {
    let mut names = std::collections::BTreeSet::new();
    let mut paths = std::collections::BTreeSet::new();
    let invalid = || io::Error::other("invalid bundled mod path or missing descriptor");
    for (path, _) in files {
        let (name, inner) = path.split_once('/').ok_or_else(invalid)?;
        if !path.split('/').all(leaf) || inner.eq_ignore_ascii_case(OURS) || !paths.insert(path.to_lowercase()) {
            return Err(invalid());
        }
        names.insert(name.to_owned());
    }
    for name in &names {
        let descriptor = format!("{name}/descriptor.mod");
        if !files.iter().any(|(path, _)| *path == descriptor) {
            return Err(invalid());
        }
    }
    Ok(names.into_iter().collect())
}

fn plain(path: &Path, directory: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| {
        meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
            && if directory { meta.is_dir() } else { meta.is_file() }
    })
}

fn ours(target: &Path) -> bool {
    plain(target, true) && installation::read(&target.join(OURS), 0).is_ok()
}

fn points_here(descriptor: &Path, target: &Path) -> bool {
    let place = target.display().to_string().replace('\\', "/");
    let Ok((_, bytes)) = installation::read(descriptor, 1 << 20) else {
        return false;
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return false;
    };
    let mut paths = text.lines().filter_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "path").then(|| value.trim().trim_matches('"').replace('\\', "/"))
    });
    paths.next().is_some_and(|path| path.eq_ignore_ascii_case(&place)) && paths.next().is_none()
}

/// Check the launcher file as well as the mod folder before installing the DLL.
pub fn check_mods(user: &Path, files: &[(&str, &[u8])]) -> Result<Vec<String>, Problem> {
    let folder = user.join("mod");
    let wrong = |error: io::Error| Problem::Write(folder.clone(), error.to_string());
    let names = mod_names(files).map_err(wrong)?;
    for name in &names {
        let target = folder.join(name);
        let descriptor = folder.join(format!("{name}.mod"));
        let existing = target.try_exists().map_err(wrong)?;
        if existing && !ours(&target) {
            return Err(Problem::OtherMod(target));
        }
        if descriptor.try_exists().map_err(wrong)? && (!existing || !points_here(&descriptor, &target)) {
            return Err(Problem::OtherMod(descriptor));
        }
    }
    Ok(names)
}

/// What the launcher noted for an upload: the number of the mod on Steam and its picture. Without the
/// number the author would upload a second copy.
fn upload_notes(folder: &Path, name: &str) -> io::Result<String> {
    let files = [
        folder.join(format!("{name}.mod")),
        folder.join(name).join("descriptor.mod"),
    ];
    let mut texts = Vec::new();
    for file in files {
        if file.try_exists()? {
            let (_, bytes) = installation::read(&file, 1 << 20)?;
            texts.push(String::from_utf8(bytes).map_err(io::Error::other)?);
        }
    }
    Ok(["remote_file_id", "picture"]
        .iter()
        .filter_map(|key| {
            let own = |line: &&str| line.split_once('=').is_some_and(|(name, _)| name.trim() == *key);
            texts
                .iter()
                .find_map(|text| text.lines().find(own))
                .map(|line| format!("{}\n", line.trim()))
        })
        .collect())
}

/// Build both the mod folders and their launcher files beside the existing
/// copies. A full drive or an unreadable picture leaves the old mods intact.
fn prepare_mods(folder: &Path, fresh: &Path, names: &[String], files: &[(&str, &[u8])]) -> io::Result<()> {
    for name in names {
        fs::create_dir(fresh.join(name))?;
        fs::write(fresh.join(name).join(OURS), "")?;
    }
    for (path, content) in files {
        let target = fresh.join(path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        if let Some((name, "descriptor.mod")) = path.split_once('/') {
            let place = folder.join(name).display().to_string().replace('\\', "/");
            let note = upload_notes(folder, name)?;
            let text = format!("{}\n{note}", String::from_utf8_lossy(content).trim_end());
            fs::write(&target, &text)?;
            fs::write(fresh.join(format!("{name}.mod")), format!("{text}path=\"{place}\"\n"))?;
            // The launcher adds the picture to the author's copy only.
            let picture = note
                .lines()
                .find_map(|line| line.strip_prefix("picture")?.split('"').nth(1));
            if let Some(path) = picture {
                let path = path.replace('\\', "/");
                if !path.split('/').all(leaf) {
                    return Err(io::Error::other("invalid mod picture path"));
                }
                let mut source = folder.join(name);
                for part in path.split('/') {
                    if !plain(&source, true) && source.try_exists()? {
                        return Err(io::Error::other("invalid mod picture folder"));
                    }
                    source.push(part);
                }
                if source.try_exists()?
                    && !files
                        .iter()
                        .any(|(file, _)| file.eq_ignore_ascii_case(&format!("{name}/{path}")))
                {
                    let picture = fresh.join(name).join(&path);
                    if let Some(parent) = picture.parent() {
                        fs::create_dir_all(parent)?;
                    }
                    let (_, bytes) = installation::read(&source, 32 << 20)?;
                    fs::write(picture, bytes)?;
                }
            }
        } else {
            fs::write(&target, content)?;
        }
    }
    Ok(())
}

pub fn install_mods(user: &Path, files: &[(&str, &[u8])]) -> Result<(), Problem> {
    mods_then(user, files, || Ok(()))
}

pub fn install_package(
    game: &Path,
    user: &Path,
    files: &[(&str, &[u8])],
    register: impl FnOnce() -> Result<(), Problem>,
) -> Result<Done, Problem> {
    check_mods(user, files)?;
    install_then(game, EXTENDER, || mods_then(user, files, register))
}

fn mods_then(
    user: &Path,
    files: &[(&str, &[u8])],
    finish: impl FnOnce() -> Result<(), Problem>,
) -> Result<(), Problem> {
    let names = check_mods(user, files)?;
    if names.is_empty() {
        return finish();
    }
    let folder = user.join("mod");
    let paths = names.iter().flat_map(|name| [format!("{name}.mod"), name.clone()]);
    replace_files(
        &folder,
        paths,
        |fresh| {
            prepare_mods(&folder, fresh, &names, files)
                .map_err(|error| Problem::Write(folder.clone(), error.to_string()))?;
            check_mods(user, files).map(|_| ())
        },
        finish,
    )
}

/// Stage everything before replacing anything. Keep backups for rollback
/// until the last step (the Windows uninstall entry) succeeds.
fn replace_files(
    folder: &Path,
    paths: impl IntoIterator<Item = String>,
    prepare: impl FnOnce(&Path) -> Result<(), Problem>,
    finish: impl FnOnce() -> Result<(), Problem>,
) -> Result<(), Problem> {
    let wrong = |error: io::Error| Problem::Write(folder.to_owned(), error.to_string());
    let stage = folder.join(format!(".hse-install-{}", std::process::id()));
    let (fresh, saved) = (stage.join("new"), stage.join("old"));
    fs::create_dir_all(folder).map_err(wrong)?;
    fs::create_dir(&stage).map_err(wrong)?;
    let mut moves = Vec::new();
    let mut replace = |from: PathBuf, to: PathBuf| {
        installation::move_new(&from, &to)?;
        moves.push((from, to));
        Ok::<_, io::Error>(())
    };
    let result = (|| {
        fs::create_dir(&fresh).map_err(wrong)?;
        fs::create_dir(&saved).map_err(wrong)?;
        prepare(&fresh)?;
        for path in paths {
            let target = folder.join(&path);
            if target.try_exists().map_err(wrong)? {
                replace(target.clone(), saved.join(&path)).map_err(wrong)?;
            }
            replace(fresh.join(&path), target).map_err(wrong)?;
        }
        finish()
    })();
    if let Err(error) = &result {
        for (from, to) in moves.into_iter().rev() {
            if let Err(restore) = installation::move_new(&to, &from) {
                return Err(Problem::Write(
                    stage,
                    format!("{error:?}. Backups kept here ({restore})"),
                ));
            }
        }
    }
    // A locked backup may remain. The live files have already been committed.
    let _ = fs::remove_dir_all(&stage);
    result
}

/// A registry entry can outlive the original installer. Check the files as well.
pub fn check_support_files(folder: &Path) -> Result<(), Problem> {
    let load = |name: &str, limit| {
        let path = folder.join(name);
        match installation::read(&path, limit) {
            Ok((_, bytes)) => Ok(Some(bytes)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Problem::Write(path, error.to_string())),
        }
    };
    let previous = load("setup.exe", 256 << 20)?;
    if let Some(bytes) = &previous {
        let has = |needle: &[u8]| bytes.windows(needle.len()).any(|s| s == needle);
        if !bytes.starts_with(b"MZ") || !has(b"--uninstall") || !has(b"hse_present")
            || !has(b"HOI4 Script Extender ") {
            return Err(Problem::OtherTool(folder.join("setup.exe")));
        }
    }
    if let Some(license) = load("LICENSE.txt", 1 << 20)?
        && license != include_bytes!(env!("HSE_TERMS_PATH"))
        && (license.is_empty() || !previous.is_some_and(|bytes| {
            license.len() >= 128 && bytes.windows(license.len()).any(|s| s == license)
        }))
    {
        return Err(Problem::OtherTool(folder.join("LICENSE.txt")));
    }
    Ok(())
}

pub fn remove_support_files(folder: &Path) {
    let _ = installation::discard(&folder.join("LICENSE.txt"), include_bytes!(env!("HSE_TERMS_PATH")));
    let log = folder.join("hse.log");
    if let Ok((guard, data)) = installation::read(&log, MAX_DLL)
        && data.starts_with(b"HOI4 Script Extender ")
    {
        drop(guard);
        let _ = installation::discard(&log, &data);
    }
}

pub fn install_uninstaller(
    folder: &Path,
    this: &Path,
    register: impl FnOnce() -> Result<(), Problem>,
) -> Result<(), Problem> {
    let mut paths = vec!["LICENSE.txt".to_owned()];
    let copy = folder.join("setup.exe");
    if this != copy {
        paths.push("setup.exe".to_owned());
    }
    for path in &paths {
        let target = folder.join(path);
        if target
            .try_exists()
            .map_err(|e| Problem::Write(folder.to_owned(), e.to_string()))?
            && !plain(&target, false)
        {
            return Err(Problem::OtherTool(target));
        }
    }
    let wrong = |error: io::Error| Problem::Write(folder.to_owned(), error.to_string());
    replace_files(
        folder,
        paths,
        |fresh| {
            if this != copy {
                fs::copy(this, fresh.join("setup.exe")).map_err(wrong)?;
            }
            fs::write(fresh.join("LICENSE.txt"), include_str!(env!("HSE_TERMS_PATH"))).map_err(wrong)
        },
        register,
    )
}

/// Remove only marked mod folders and their corresponding launcher files.
pub fn remove_mods(user: &Path, files: &[(&str, &[u8])]) -> Result<(), Problem> {
    let folder = user.join("mod");
    let wrong = |error: io::Error| Problem::Write(folder.clone(), error.to_string());
    for name in mod_names(files).map_err(wrong)? {
        let target = folder.join(&name);
        if ours(&target) {
            let descriptor = folder.join(format!("{name}.mod"));
            if points_here(&descriptor, &target) {
                fs::remove_file(descriptor).map_err(wrong)?;
            }
            fs::remove_dir_all(&target).map_err(wrong)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod previous_release {
    use super::*;

    fn old_dll(patch: u32) -> Vec<u8> {
        // Release checks supply the original ZIP's DLL. Ordinary source
        // builds only need the current image with the old .rdata record.
        let key = match patch {
            0 => "HSE_TEST_LEGACY_DLL",
            1 => "HSE_TEST_011_DLL",
            _ => unreachable!(),
        };
        let old = if let Some(path) = std::env::var_os(key) {
            fs::read(path).unwrap()
        } else {
            let mut image = EXTENDER.to_vec();
            let new = installation::IDENTITY.as_bytes();
            let at = image.windows(new.len()).position(|s| s == new).unwrap();
            let prefix = format!("HOI4 Script Extender 0.1.{patch}");
            let record = [prefix.as_bytes(), installation::LEGACY_SUFFIX].concat();
            let region = &mut image[at..at + new.len()];
            region.fill(0);
            region[..record.len()].copy_from_slice(&record);
            image
        };
        assert_eq!(version(&old), Some(vec![0, 1, patch]));
        old
    }

    #[test]
    fn upgrades_both_previous_releases_to_the_neutral_build() {
        let game = std::env::temp_dir().join(format!("hse-upgrade-{}", std::process::id()));
        fs::create_dir(&game).unwrap();
        let file = game.join(FILE);
        let banner = installation::IDENTITY;
        assert!(banner.ends_with(", Windows x64 module"));
        assert!(EXTENDER.windows(banner.len()).any(|s| s == banner.as_bytes()));
        for patch in [0, 1] {
            fs::write(&file, old_dll(patch)).unwrap();
            assert_eq!(install(&game, EXTENDER), Ok(Done::Updated));
            assert_eq!(fs::read(&file).unwrap().as_slice(), EXTENDER);
            fs::remove_file(&file).unwrap();
        }
        fs::remove_dir(game).unwrap();
    }

    #[test]
    fn removes_either_previous_release_without_upgrading() {
        let game = std::env::temp_dir().join(format!("hse-remove-old-{}", std::process::id()));
        fs::create_dir(&game).unwrap();
        let file = game.join(FILE);
        for patch in [0, 1] {
            fs::write(&file, old_dll(patch)).unwrap();
            assert_eq!(remove(&game), Ok(true));
            assert!(!file.exists());
        }
        fs::remove_dir(game).unwrap();
    }
}
