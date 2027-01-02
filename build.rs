//! Every function of the real winmm.dll is forwarded by Windows itself, so the game and every other
//! library that asks for winmm.dll get the system version. Four relics of 16-bit Windows are left out
//! (PlaySound, WOWAppExit, mciExecute, mmsystemGetVersion): the linker does not forward them.
include!("file_details.rs");

/// One number for everything that decides what the library does: its source, the general modules and
/// the native parts it knows. The same source gives the same number on every computer.
fn source_mark(general: bool) -> String {
    println!("cargo:rerun-if-changed=src");
    println!("cargo:rerun-if-env-changed=HSE_NATIVE");
    let mut files: Vec<_> = std::fs::read_dir("src").unwrap().map(|file| file.unwrap().path()).collect();
    files.sort();
    let mut mark = 0xcbf2_9ce4_8422_2325u64;
    let mut take = |bytes: &[u8]| {
        for &byte in bytes.iter().filter(|&&byte| byte != b'\r') {
            mark = (mark ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for file in files {
        take(file.file_name().unwrap().as_encoded_bytes());
        take(&std::fs::read(file).unwrap());
    }
    take(std::env::var("HSE_NATIVE").unwrap_or_default().as_bytes());
    take(&[u8::from(general)]);
    if std::env::var_os("CARGO_FEATURE_CAMERA").is_some() {
        take(b"camera");
    }
    if std::env::var_os("CARGO_FEATURE_CAMPAIGN_MEMORY").is_some() {
        take(b"campaign-memory");
    }
    if std::env::var_os("CARGO_FEATURE_LUA").is_some() {
        take(b"lua");
    }
    if std::env::var_os("CARGO_FEATURE_SCENE").is_some() {
        take(b"scene");
    }
    format!("{mark:016x}")
}

fn main() {
    println!("cargo:rerun-if-changed=file_details.rs");
    terms(std::path::Path::new(&std::env::var_os("CARGO_MANIFEST_DIR").unwrap()));
    let general = std::env::var_os("CARGO_FEATURE_GENERAL").is_some();
    assert!(!general || std::env::var_os("HSE_TERMS").is_none(), "the general modules need our NOTICE");
    println!("cargo:rustc-env=HSE_BUILD={}", source_mark(general));
    if let Some(details) = file_details() {
        println!("cargo:rustc-cdylib-link-arg={details}");
    }
    println!("cargo:rerun-if-changed=src/winmm_exports.txt");
    for name in include_str!("src/winmm_exports.txt").lines() {
        println!(
            r"cargo:rustc-cdylib-link-arg=/EXPORT:{name}=\\.\GLOBALROOT\SystemRoot\System32\winmm.{name}"
        );
    }
}
