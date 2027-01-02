//! A visual launch must leave trigger and gameplay files untouched.
//! A test file of its own, because the switch holds for the whole process.
#![cfg(all(windows, feature = "general"))]

use std::fs;
use winmm::build_table::{BUILDS, Build};
use winmm::modules::{self, Module};
use winmm::{image, stubs};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

unsafe fn works(_: usize, _: &Build) -> Result<(), String> {
    Ok(())
}

unsafe fn nothing() {}

static ALL: [Module; 3] = [
    Module { name: "border", trigger: "hse_feature_border", install: works, uninstall: nothing },
    Module { name: "ground", trigger: "hse_feature_ground", install: works, uninstall: nothing },
    Module { name: "insertions", trigger: "hse_feature_insertions", install: winmm::insertions::install, uninstall: nothing },
];

#[test]
fn a_shared_launch_changes_nothing_that_the_checksum_counts() {
    stubs::only_pictures();
    assert_eq!(modules::PICTURES, ["ground", "water", "map_values", "time", "insertions"]);
    let on: Vec<_> = unsafe { modules::install(&ALL, 0, &BUILDS[0]) }.iter().map(|(m, _)| m.name).collect();
    assert_eq!(on, ["ground", "insertions"], "no rule module is installed");

    let folder = std::env::temp_dir().join(format!("hse-shared-{}", std::process::id()));
    let user = folder.join("user");
    let own = user.join("mod").join("own");
    let triggers = own.join("common").join("scripted_triggers");
    for part in [&triggers, &own.join("interface"), &own.join("hse").join("insertions")] {
        fs::create_dir_all(part).unwrap();
    }
    let path = own.to_string_lossy().replace('\\', "/");
    fs::write(user.join("mod").join("own.mod"), format!("name=\"own\"\npath=\"{path}\"\n")).unwrap();
    fs::write(user.join("dlc_load.json"), r#"{"enabled_mods":["mod/own.mod"]}"#).unwrap();
    let scripts = ["common/ideas/a.txt", "events/a.txt", "history/states/a.txt",
                   "map/definition.csv", "script/a.txt"];
    let mut pieces = String::new();
    for path in scripts.into_iter().chain(["interface/a.gui"]) {
        let file = own.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, "theirs").unwrap();
        pieces.push_str(&format!("file {path}\nappend\nours\nend\n"));
    }
    fs::write(own.join("hse").join("insertions").join("a.txt"), pieces).unwrap();
    let stub = triggers.join("hse_present.txt");
    let text = "hse_present = { always = no }";
    fs::write(&stub, text).unwrap();
    let window = own.join("interface").join("a.gui");

    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW").unwrap();
    assert!(unsafe { stubs::install(slot, vec![stubs::PRESENT]) });
    fs::read(user.join("dlc_load.json")).unwrap();
    assert_eq!(fs::read_to_string(&stub).unwrap(), text, "the trigger still says no");
    for path in scripts {
        assert_eq!(fs::read_to_string(own.join(path)).unwrap(), "theirs", "{path} must be unchanged");
    }
    assert_eq!(fs::read_to_string(&window).unwrap(), "theirs\nours", "a window is a picture");
    fs::remove_dir_all(&folder).unwrap();
}
