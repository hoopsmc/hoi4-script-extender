//! Our lines go into the ground shader as it is read, and the file on disk stays.
#![cfg(all(windows, feature = "general"))]

use std::fs;
use std::sync::{OnceLock, mpsc};
use std::time::Duration;
use winmm::flags::Flag;
use winmm::{ground, image, stubs};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// A shader of our own with only what our change looks for.
fn stand_in() -> String {
    let given = ground::NAMES.map(|name| format!("a {name}")).join(", ");
    format!("float vGlobalTime;\n{}{given})\n{{\n{} 1;\n}}\n", ground::FUNCTION, ground::AFTER)
}

// The shader reader waits until another thread has read an ordinary file.
// Refuse the patch on timeout so a regression fails instead of hanging.
static PAUSED: OnceLock<mpsc::Sender<mpsc::Sender<()>>> = OnceLock::new();

fn slow_shader(_: &[u8]) -> Option<Vec<u8>> {
    let (resume, wait) = mpsc::channel();
    PAUSED.get()?.send(resume).ok()?;
    wait.recv_timeout(Duration::from_secs(5)).ok()?;
    Some(b"delivered".to_vec())
}

#[test]
fn the_installed_shader_takes_our_lines_and_only_an_expected_one_does() {
    let path = std::env::var_os("HOI4_SHADER").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\gfx\FX\standardfuncsgfx.fxh"
            .into()
    });
    match fs::read(&path) {
        Ok(text) => {
            let new = ground::solid_shader(&text).expect("the installed shader does not fit");
            assert_eq!(new.len(), text.len() + ground::HELPER.len() + ground::INSERTION.len());
            let water = std::path::PathBuf::from(&path).with_file_name("pdxwater.shader");
            let new = ground::water_shader(&fs::read(water).unwrap()).expect("the water shader does not fit");
            assert!(String::from_utf8_lossy(&new).contains(ground::WATER_MARK));
            println!("CHECKED: the installed shaders");
        }
        Err(_) => println!("SKIPPED: the game is not installed here"),
    }
    let changed = stand_in().replace("vBloomAlpha)", "vOther)");
    assert!(ground::solid_shader(changed.as_bytes()).is_none());
    assert!(ground::solid_shader(stand_in().repeat(2).as_bytes()).is_none());

    // Through the same hook that the game gets, here in the test's own import table.
    let folder = std::env::temp_dir().join(format!("hse-shader-{}", std::process::id()));
    let fx = folder.join("gfx").join("FX");
    fs::create_dir_all(&fx).unwrap();
    let file = fx.join("standardfuncsgfx.fxh");
    fs::write(&file, stand_in()).unwrap();
    stubs::patch(ground::SHADER, ground::solid_shader);
    let base = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
    let slot = image::import_slot(base, "KERNEL32.dll", "CreateFileW").unwrap();
    assert!(unsafe { stubs::install(slot, vec![stubs::PRESENT]) });
    let read = fs::read_to_string(&file).unwrap();
    assert!(read.contains(ground::INSERTION) && read.len() > stand_in().len());
    fs::write(&file, &changed).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), changed, "an unexpected file stays");
    assert_eq!(fs::metadata(&file).unwrap().len(), changed.len() as u64);
    let slow = fx.join("slow.shader");
    let other = folder.join("ordinary.txt");
    fs::write(&slow, "original").unwrap();
    fs::write(&other, "ordinary").unwrap();
    let (entered, ready) = mpsc::channel();
    PAUSED.set(entered).unwrap();
    stubs::patch(r"\gfx\fx\slow.shader", slow_shader);
    let worker = std::thread::spawn(move || fs::read_to_string(slow).unwrap());
    let resume = ready.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(fs::read_to_string(other).unwrap(), "ordinary");
    let _ = resume.send(());
    let result = worker.join().unwrap();
    fs::remove_dir_all(&folder).unwrap();
    assert_eq!(result, "delivered", "a shader blocked an unrelated file open");
}

#[test]
fn flags_choose_colour_and_strength() {
    let flag = |name: &str, value| Flag { token: 0, name: name.into(), value };
    let dark = [flag("hse_ground_dark", 1)];
    assert_eq!(ground::colour(&dark, false), Some(ground::DARK));
    assert_eq!(ground::colour(&dark, true).unwrap() >> 24, 245);
    let both = [flag("hse_ground_dark", 1), flag("hse_ground_burned", 90)];
    assert_eq!(ground::colour(&both, true), Some(ground::BURNED & 0x00ff_ffff | 253 << 24));
    assert_eq!(ground::colour(&[flag("hse_ground_frost", 2)], true).unwrap() >> 24, 246);
    assert_eq!(ground::colour(&[], true), None);
}
