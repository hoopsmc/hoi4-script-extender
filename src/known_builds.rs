//! The table of known games for the build without the general modules: it needs no place in the game,
//! only to know it.

pub struct Build {
    pub sha256: &'static str,
    pub name: &'static str,
}

pub const BUILDS: &[Build] = &[Build {
    sha256: "63fe9050f21c9a7f2f1c32a75aa456fbe191899883e8d98e2e13180740417c29",
    name: "1.20.3.0.ffbb (02c5), Steam open beta, Windows",
}];

pub fn find(sha256: &str) -> Option<&'static Build> {
    BUILDS.iter().find(|build| build.sha256 == sha256)
}
