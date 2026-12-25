//! The finished extender goes into the installer. `HSE_DLL` names it, else the release build is taken.
//! `HSE_MODS` names a folder with mods that travel along, each a folder with its `descriptor.mod`, and
//! `HSE_TITLE` what the player reads in the window. Without them it installs only the extender.
use std::fmt::Write;
use std::path::{Path, PathBuf};

fn files(folder: &Path, root: &Path, list: &mut String) {
    let mut entries: Vec<_> = std::fs::read_dir(folder).unwrap().map(|e| e.unwrap().path()).collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            files(&path, root, list);
        } else {
            let name = path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/");
            writeln!(list, "({name:?}, include_bytes!({:?})),", path.display().to_string()).unwrap();
        }
    }
}

include!("../file_details.rs");

fn main() {
    println!("cargo:rerun-if-changed=../file_details.rs");
    if let Some(details) = file_details() {
        println!("cargo:rustc-link-arg-bins={details}");
    }
    println!("cargo:rerun-if-env-changed=HSE_DLL");
    let here = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").unwrap());
    let dll = std::env::var_os("HSE_DLL")
        .map_or_else(|| here.join("../target/release/winmm.dll"), PathBuf::from);
    println!("cargo:rerun-if-changed={}", dll.display());
    assert!(dll.is_file(), "build the extender first: {} is missing", dll.display());
    println!("cargo:rustc-env=HSE_DLL_PATH={}", dll.display());
    terms(&here.join(".."));
    println!("cargo:rerun-if-env-changed=HSE_MODS");
    println!("cargo:rerun-if-env-changed=HSE_TITLE");
    let mut list = String::new();
    if let Some(mods) = std::env::var_os("HSE_MODS").map(PathBuf::from) {
        println!("cargo:rerun-if-changed={}", mods.display());
        files(&mods, &mods, &mut list);
    }
    let target = PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("mods.rs");
    std::fs::write(target, format!("&[{list}]")).unwrap();
}
