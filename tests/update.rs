//! Only a newer copy signed with the right key takes the place of the extender.
#![cfg(all(windows, feature = "general"))]
use minisign::KeyPair;
use std::fs;
use std::io::Cursor;
use std::path::Path;

/// Same extender as the local build, with a different version in its banner.
fn library(version: &str) -> Vec<u8> {
    let exe = std::env::current_exe().unwrap();
    let deps = exe.parent().unwrap();
    let mut bytes = fs::read(deps.join("winmm.dll"))
        .or_else(|_| fs::read(deps.parent().unwrap().join("winmm.dll")))
        .unwrap();
    let mark = concat!(
        "HOI4 Script Extender ",
        env!("CARGO_PKG_VERSION"),
        ", single player only"
    );
    let at = bytes.windows(mark.len()).position(|s| s == mark.as_bytes()).unwrap();
    let next = format!("HOI4 Script Extender {version}, single player only");
    assert!(next.len() <= mark.len());
    bytes[at..at + next.len()].copy_from_slice(next.as_bytes());
    bytes
}

fn offer(mods: &Path, id: &str, bytes: &[u8], key: &KeyPair, comment: &str) {
    let folder = mods.join(id).join("hse").join("extender");
    fs::create_dir_all(&folder).unwrap();
    let signature = minisign::sign(Some(&key.pk), &key.sk, Cursor::new(bytes), Some(comment), None).unwrap();
    fs::write(folder.join("winmm.dll"), bytes).unwrap();
    fs::write(folder.join("winmm.dll.minisig"), signature.into_string()).unwrap();
}

#[test]
fn only_a_newer_signed_copy_is_taken() {
    let root = std::env::temp_dir().join(format!("hse-update-{}", std::process::id()));
    let game = root.join("steamapps/common/Hearts of Iron IV");
    let mods = root.join("steamapps/workshop/content/394360");
    fs::create_dir_all(&game).unwrap();
    fs::create_dir_all(&mods).unwrap();
    let (ours, other) = (
        KeyPair::generate_unencrypted_keypair().unwrap(),
        KeyPair::generate_unencrypted_keypair().unwrap(),
    );
    let key = ours.pk.to_base64();
    let file = game.join("winmm.dll");
    let look = || winmm::update::run(&game, &key, "1.2.0");
    let current = library("1.2.0");
    fs::write(&file, &current).unwrap();

    offer(&mods, "1", &library("1.1.9"), &ours, "hoi4-script-extender 1.1.9");
    offer(&mods, "2", &library("9.0.0"), &other, "hoi4-script-extender 9.0.0");
    offer(&mods, "3", &library("8.0.0"), &ours, "hoi4-script-extender 8.0.0");
    let mut changed = library("8.0.0");
    changed.push(1);
    fs::write(mods.join("3/hse/extender/winmm.dll"), changed).unwrap();
    // A signature with another version written into it.
    offer(&mods, "4", &library("7.0.0"), &ours, "hoi4-script-extender 1.0.0");
    let path = mods.join("4/hse/extender/winmm.dll.minisig");
    fs::write(&path, fs::read_to_string(&path).unwrap().replace("1.0.0", "7.0.0")).unwrap();
    assert_eq!(look(), None);
    assert!(fs::read(&file).unwrap() == current);

    // Signed, but Windows does not load it.
    offer(&mods, "5", b"no library", &ours, "hoi4-script-extender 1.2.1");
    offer(&mods, "8", &current, &ours, "hoi4-script-extender 9.9.9"); // wrong binary
    offer(&mods, "9", &library("1.6.0"), &ours, "hoi4-script-extender 1.6.0");
    fs::write(mods.join("9/hse/extender/winmm.dll.minisig"), vec![b'x'; 8193]).unwrap();
    assert_eq!(look(), None);
    assert!(fs::read(&file).unwrap() == current);
    fs::remove_dir_all(mods.join("5")).unwrap();

    offer(&mods, "6", &library("1.3.0"), &ours, "hoi4-script-extender 1.3.0");
    offer(&mods, "7", &library("2.0.0"), &ours, "hoi4-script-extender 2.0.0");
    fs::remove_file(&file).unwrap();
    assert_eq!(look(), None, "respect removal during play");
    fs::write(&file, "different tool").unwrap();
    assert_eq!(look(), None);
    assert_eq!(fs::read(&file).unwrap(), b"different tool");
    fs::write(&file, &current).unwrap();
    let backup = game.join(winmm::OLD);
    fs::write(&backup, "different tool").unwrap();
    winmm::tidy(&game);
    assert_eq!(look(), None, "do not replace someone else's backup");
    assert_eq!(fs::read(&backup).unwrap(), b"different tool");
    fs::remove_file(&backup).unwrap();
    assert_eq!(look().as_deref(), Some("2.0.0"));
    assert!(fs::read(&file).unwrap() == library("2.0.0"));
    assert!(fs::read(&backup).unwrap() == current);
    // The next start tidies up and finds nothing newer.
    winmm::tidy(&game);
    assert_eq!(winmm::update::run(&game, &key, "2.0.0"), None);
    let left: Vec<_> = fs::read_dir(&game).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["winmm.dll"]);
    fs::remove_dir_all(&root).unwrap();
}
