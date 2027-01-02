//! Reads the Lua files of a mod without the game and names their errors:
//! `cargo run --features lua --example lua_try -- path/to/mod/common/lua "function_to_call"`.
//! Set `CARGO_PROFILE_DEV_PANIC=unwind` first. The game around them is made up, so a call only shows whether the code itself runs.

#[path = "../tests/lua_world.rs"]
mod lua_world;

use lua_world::{World, effect};

fn main() {
    let mut words = std::env::args().skip(1);
    let Some(folder) = words.next() else {
        eprintln!("usage: lua_try <folder with .lua files> [text to run]...");
        std::process::exit(2);
    };
    let mut files: Vec<(String, String)> = std::fs::read_dir(&folder)
        .expect("the folder cannot be read")
        .flatten()
        .filter(|file| file.path().extension().is_some_and(|end| end == "lua"))
        .map(|file| {
            let text = std::fs::read_to_string(file.path()).expect("a file cannot be read");
            (file.file_name().to_string_lossy().into_owned(), text)
        })
        .collect();
    files.sort();
    let files: Vec<(&str, &str)> = files.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let (world, vm) = World::new(&files);
    let mut wrong = world.log();
    for text in words {
        effect(&vm, &text);
        wrong += &world.log();
    }
    // An error, an endless loop and a full memory must come back here as text in this build too.
    effect(&vm, "local t return t.x");
    effect(&vm, "while true do end");
    effect(&vm, "local t = {} for i = 1, 100 do t[i] = ('x'):rep(1000000) .. i end");
    effect(&vm, "hoi4.each('owned_state', function() hoi4.get('no?') end)");
    let own = world.log();
    assert_eq!(own.lines().count(), 4, "{own}");
    println!("{} files, {}", files.len(), if wrong.is_empty() { "no errors" } else { &wrong });
    std::process::exit(i32::from(!wrong.is_empty()));
}
