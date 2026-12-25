//! The answer "yes", through the same hook that the game gets, here in the test's own import table.
#![cfg(windows)]

use std::fs;
use std::io::Write;
use winmm::{image, memory, stubs};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

#[test]
fn the_stub_reads_yes_while_the_file_on_disk_stays_no() {
    let folder = std::env::temp_dir().join(format!("hse-stub-{}", std::process::id()));
    let triggers = folder.join("common").join("scripted_triggers");
    fs::create_dir_all(&triggers).unwrap();
    let stub = triggers.join("hse_present.txt");
    let other = triggers.join("hse_other.txt");
    for file in [&stub, &other] {
        fs::write(file, "hse_present = { always = no }").unwrap();
    }
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW").unwrap();
    // A previous tool owns the entry. A failed install must leave both the entry
    // and the extender's trigger collection alone.
    let mut foreign = 1usize;
    let other_slot = (&mut foreign as *mut usize) as usize;
    assert!(!unsafe { stubs::install(other_slot, vec!["hse_other"]) });
    assert_eq!(foreign, 1);
    let before = memory::read::<usize>(slot).unwrap();
    assert!(unsafe { stubs::install(slot, vec![stubs::PRESENT]) });
    assert_ne!(memory::read::<usize>(slot), Some(before));

    let prefix = format!("hse-{}-", std::process::id());
    let occupied = std::env::temp_dir().join(format!("{prefix}0.tmp"));
    fs::File::create_new(&occupied).unwrap().write_all(b"someone else's data").unwrap();
    assert_eq!(fs::read_to_string(&stub).unwrap(), stubs::answer("hse_present"));
    assert_eq!(fs::read(&occupied).unwrap(), b"someone else's data");
    fs::remove_file(occupied).unwrap();
    assert!(fs::read_to_string(&other).unwrap().contains("always = no"));
    assert!(fs::read_to_string(triggers.join("missing").join("hse_present.txt")).is_err());
    let on_disk = fs::metadata(&stub).unwrap().len();
    assert_eq!(on_disk, "hse_present = { always = no }".len() as u64);
    let fallback = "\u{feff}# mod\r\nhse_present={hidden_trigger = { always=no }} # end\r\n";
    fs::write(&stub, fallback).unwrap();
    assert_eq!(fs::read_to_string(&stub).unwrap(), stubs::answer("hse_present"));
    for different in [
        "hse_present = { always = no }\nother = { always = no }",
        "hse_other = { always = no }",
        "hse_present = { always = yes }",
    ] {
        fs::write(&stub, different).unwrap();
        assert_eq!(fs::read_to_string(&stub).unwrap(), different);
    }
    let left = fs::read_dir(std::env::temp_dir())
        .unwrap()
        .flatten()
        .any(|entry| entry.file_name().to_string_lossy().starts_with(&prefix));
    fs::remove_dir_all(&folder).unwrap();
    assert!(!left, "a temporary file was left behind");
}
