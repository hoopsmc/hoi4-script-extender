//! The extender takes a newer version of itself out of the player's mods.
//!
//! A mod may carry a copy in `hse/extender/`: `winmm.dll` and its signature `winmm.dll.minisig`. At the
//! start of the game the extender looks at the subscribed mods. A copy counts only when it is signed
//! with the key of this project and newer. The signed comment names the version, so an old copy can
//! never pass for a new one. It is used from the next start on. Nothing comes over the network.
//!
//! Only a recognised game build starts this check.

use crate::{installation, log};
use minisign_verify::{PublicKey, Signature};
use std::ffi::c_void;
use std::fs;
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::LibraryLoader::GetModuleFileNameW;

/// The project's public key. Without one, nothing updates itself.
pub const KEY: Option<&str> = None;
const COMMENT: &str = "hoi4-script-extender ";
const MAX_SIGNATURE: u64 = 8192;

type Version = [u32; 3];

fn version(text: &str) -> Option<Version> {
    let mut parts = text.split('.').map(|part| part.parse().ok());
    let [a, b, c] = [parts.next()??, parts.next()??, parts.next()??];
    (text == format!("{a}.{b}.{c}")).then_some([a, b, c])
}

/// The copy in this folder when it is signed with `key`, with its version.
fn signed(folder: &Path, key: &PublicKey, newer_than: Version) -> Option<(Version, Vec<u8>)> {
    let (_, text) = installation::read(&folder.join("winmm.dll.minisig"), MAX_SIGNATURE).ok()?;
    let signature = Signature::decode(std::str::from_utf8(&text).ok()?).ok()?;
    let version = version(signature.trusted_comment().strip_prefix(COMMENT)?)?;
    if version <= newer_than {
        return None;
    }
    let (_, bytes) = installation::read(&folder.join(installation::DLL), installation::MAX_DLL).ok()?;
    // Checks the comment too.
    key.verify(&bytes, &signature, false).ok()?;
    (installation::version(&bytes)? == version).then_some((version, bytes))
}

/// The newest signed copy in these mods that is newer than `now`.
fn newest(mods: &[PathBuf], key: &PublicKey, now: Version) -> Option<(Version, Vec<u8>)> {
    mods.iter().fold(None, |best: Option<(Version, Vec<u8>)>, folder| {
        let least = best.as_ref().map_or(now, |best| best.0);
        signed(&folder.join("hse").join("extender"), key, least).or(best)
    })
}

/// False for a copy that is only loaded to try it.
pub fn is_the_one_in_use(module: *mut c_void) -> bool {
    let mut name = [0u16; 1024];
    let length = unsafe { GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32) } as usize;
    String::from_utf16_lossy(&name[..length.min(name.len())])
        .to_ascii_lowercase()
        .ends_with(r"\winmm.dll")
}

/// Looks once. `game` is the folder of hoi4.exe. Gives the version that was put in place.
pub fn run(game: &Path, key: &str, now: &str) -> Option<String> {
    let (key, now) = (PublicKey::from_base64(key).ok()?, version(now)?);
    let mods = game.parent()?.parent()?.join("workshop").join("content").join("394360");
    let mods: Vec<PathBuf> = fs::read_dir(mods).ok()?.flatten().map(|entry| entry.path()).collect();
    let ([a, b, c], bytes) = newest(&mods, &key, now)?;
    let name = format!("{a}.{b}.{c}");
    // The player may have removed it or installed something else since startup.
    let (_, installed) = installation::read(&game.join(installation::DLL), installation::MAX_DLL).ok()?;
    if installation::version(&installed)? != now {
        return None;
    }
    match installation::swap(game, Some(&installed), &bytes, true) {
        Ok(()) => {
            log::line(&format!(
                "update: version {name} is in place and works from the next start on"
            ));
            Some(name)
        }
        Err(error) => {
            log::line(&format!("update: version {name} could not be put in place: {error}"));
            None
        }
    }
}

/// Beside the start of the game, so that it never waits.
pub fn start(program: &Path) {
    let (Some(key), Some(game)) = (KEY, program.parent().map(Path::to_owned)) else {
        return;
    };
    if std::thread::Builder::new()
        .spawn(move || run(&game, key, env!("CARGO_PKG_VERSION")))
        .is_err()
    {
        log::line("update: could not start the background check");
    }
}
