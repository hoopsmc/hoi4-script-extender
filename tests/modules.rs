//! One module that cannot be switched on does not stop the others.
#![cfg(all(windows, feature = "general"))]

use std::sync::atomic::{AtomicU32, Ordering};
use winmm::build_table::{BUILDS, Build};
use winmm::modules::{self, Module};

static CHANGED: AtomicU32 = AtomicU32::new(0);

unsafe fn works(_: usize, _: &Build) -> Result<(), String> {
    CHANGED.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

unsafe fn fails(_: usize, _: &Build) -> Result<(), String> {
    Err("another program is there".into())
}

unsafe fn nothing() {}

static TWO: [Module; 2] = [
    Module { name: "a", trigger: "hse_feature_a", install: fails, uninstall: nothing },
    Module { name: "b", trigger: "hse_feature_b", install: works, uninstall: nothing },
];

#[test]
fn a_failed_module_leaves_the_others_on() {
    let results = unsafe { modules::install(&TWO, 0, &BUILDS[0]) };
    let on: Vec<_> = results.iter().filter(|(_, r)| r.is_ok()).map(|(m, _)| m.trigger).collect();
    assert_eq!(on, ["hse_feature_b"]);
    assert_eq!(CHANGED.load(Ordering::SeqCst), 1);
}
