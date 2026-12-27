//! Read the final outputs of cargo build. The test executable is an intermediate
//! artifact and can live in another directory, even on another drive.
use std::path::{Path, PathBuf};

pub fn output(file: &str) -> PathBuf {
    let profile = std::env::var_os("HSE_TEST_PROFILE").map(PathBuf::from).unwrap_or_else(|| {
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).parent().unwrap();
        target.join(if cfg!(debug_assertions) { "debug" } else { "release" })
    });
    let path = profile.join(file);
    assert!(
        path.is_file(),
        "Missing {}. Build the library and examples in the test profile first.",
        path.display()
    );
    path
}
