//! The first bytes of the game's own functions, for tests that run them in a made-up game. They come
//! from the installed game and stand nowhere in this repository.
#![allow(dead_code)]

use winmm::build_table::Code;

fn game() -> Option<&'static [u8]> {
    static GAME: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    GAME.get_or_init(installed).as_deref()
}

fn installed() -> Option<Vec<u8>> {
    let path = std::env::var_os("HOI4_EXE").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\hoi4.exe".into()
    });
    let bytes = std::fs::read(path).ok()?;
    winmm::build_table::find(&winmm::sha256(&bytes)).map(|_| bytes)
}

/// Says so and answers yes when the known game is not installed here.
pub fn no_game() -> bool {
    let none = game().is_none();
    if none {
        println!("SKIPPED: no known game is installed here");
    }
    none
}

pub fn real(code: &Code) -> [u8; 16] {
    real_more(code, 16).try_into().unwrap()
}

/// More than 16, for a function whose last instruction ends behind them.
pub fn real_more(code: &Code, count: usize) -> Vec<u8> {
    let file = game().unwrap();
    let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap()) as usize;
    let header = number(0x3c);
    let sections = header + 24 + (number(header + 20) & 0xffff);
    let at = (0..number(header + 6) & 0xffff)
        .map(|i| sections + 40 * i)
        .find(|s| (number(s + 12)..number(s + 12) + number(s + 16)).contains(&code.rva))
        .map(|s| code.rva - number(s + 12) + number(s + 20))
        .unwrap();
    let first = file[at..at + 16].try_into().unwrap();
    assert_eq!(Code::of(code.rva, first).print, code.print, "another place");
    file[at..at + count].to_vec()
}
