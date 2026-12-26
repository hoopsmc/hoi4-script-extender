//! The table of known games for the build without the general modules: it needs no place in the game,
//! only to know it.

pub struct Build {
    pub sha256: &'static str,
    pub name: &'static str,
}

pub const BUILDS: &[Build] = &[Build {
    sha256: "9b242be14c99d92ab30b23ecea3e0bc0eb6d60f1bf7ae8514dc1d7482215f1b1",
    name: "1.20.3.0.bb4c (9926), Steam open beta, Windows",
}];

pub fn find(sha256: &str) -> Option<&'static Build> {
    BUILDS.iter().find(|build| build.sha256 == sha256)
}
