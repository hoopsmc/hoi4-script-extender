//! A stand-in for the game in the tests: it uses winmm.dll and reads one file, nothing else.
#[link(name = "winmm", kind = "raw-dylib")]
unsafe extern "system" {
    fn timeGetTime() -> u32;
}

fn main() {
    let time = unsafe { timeGetTime() };
    let text = std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();
    println!("time {}\n{text}", time > 0);
}
