//! The finished library beside a program called hoi4.exe that it does not know.
#![cfg(windows)]

use std::fs;
use std::process::Command;
use winmm::stubs;

#[test]
fn an_unknown_program_runs_normally_and_the_mod_reads_no() {
    // Use the finished library and example, even with a separate Cargo build directory.
    let profile = std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap()
        .join(if cfg!(debug_assertions) { "debug" } else { "release" });
    let folder = std::env::temp_dir().join(format!("hse-test-{}", std::process::id()));
    let stub = folder
        .join("common")
        .join("scripted_triggers")
        .join("hse_present.txt");
    fs::create_dir_all(stub.parent().unwrap()).unwrap();
    fs::write(&stub, "hse_present = { always = no }").unwrap();
    fs::copy(profile.join("examples").join("host.exe"), folder.join("hoi4.exe")).unwrap();
    fs::copy(profile.join("winmm.dll"), folder.join("winmm.dll")).unwrap();
    let backup = folder.join(winmm::OLD);
    fs::copy(profile.join("winmm.dll"), &backup).unwrap();
    let output = Command::new(folder.join("hoi4.exe"))
        .arg(&stub)
        .env("LOCALAPPDATA", &folder)
        .output()
        .unwrap();
    let log = fs::read_to_string(folder.join("hoi4-script-extender").join("hse.log"));
    let current_log = folder.join("hoi4-script-extender").join("hse.log");
    let linked = folder.join("other.txt");
    fs::hard_link(&current_log, &linked).unwrap();
    let previous = b"HOI4 Script Extender a linked log";
    fs::write(&linked, previous).unwrap();
    let trial = Command::new(folder.join("hoi4.exe"))
        .arg(&stub)
        .env("LOCALAPPDATA", &folder)
        .output()
        .unwrap();
    assert!(trial.status.success());
    assert_eq!(fs::read(&linked).unwrap(), previous);
    assert_eq!(
        fs::read(&backup).unwrap(),
        fs::read(folder.join("winmm.dll")).unwrap(),
        "an unknown program may not trigger a file cleanup"
    );
    fs::remove_dir_all(&folder).unwrap();
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.contains("time true") && text.contains("always = no"),
        "{text}"
    );
    let log = log.unwrap();
    assert!(log.contains("OFF: this game version is not known"), "{log}");
}

#[test]
fn only_the_stub_files_are_recognised() {
    let path = r"C:\mods\a\common/scripted_triggers\HSE_present.txt";
    assert_eq!(stubs::trigger_of(&[stubs::PRESENT], path), Some("hse_present"));
    for other in [
        r"C:\mods\a\common\scripted_effects\hse_present.txt",
        r"C:\mods\a\common\scripted_triggers\my_hse_present.txt",
        r"C:\mods\a\common\scripted_triggers\00_scripted_triggers.txt",
    ] {
        assert_eq!(stubs::trigger_of(&[stubs::PRESENT], other), None);
    }
}
