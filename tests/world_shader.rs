//! Our lines go into the ground shader as it is read, and the file on disk stays.
#![cfg(all(windows, feature = "general"))]

mod common;

use std::fs;
use std::sync::{OnceLock, mpsc};
use std::time::Duration;
use winmm::flags::Flag;
use winmm::{ground, image, stubs};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;

/// A shader of our own with only what our change looks for.
fn stand_in() -> String {
    let given = ground::NAMES.map(|name| format!("a {name}")).join(", ");
    format!("float vGlobalTime; float3 vCamPos;\n{}{given})\n{{\n{} 1;\n}}\n", ground::FUNCTION, ground::AFTER)
}

#[test]
fn installed_flag_date_writer_and_reader_match_the_clock_layout() {
    if common::no_game() {
        return;
    }
    for code in &ground::CLOCK_LAYOUT {
        let _ = common::real(code);
    }
    println!("CHECKED: campaign clock and province neighbour fingerprints");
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
            assert!(ground::solid_shader(&new).is_none());
            assert_eq!(new.len(), text.len() + ground::HELPER.len() + ground::INSERTION.len()
                + ground::ALTITUDE.len() + ground::CAPTURE.len());
            let patched = String::from_utf8_lossy(&new);
            assert_eq!(patched.matches(ground::CAPTURE).count(), 1);
            assert!(patched.find(ground::CAPTURE).unwrap() < patched.find(ground::FUNCTION).unwrap());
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
    assert!(ground::solid_shader(stand_in().replace("vCamPos", "other").as_bytes()).is_none());
    let plain = ground::solid_shader(stand_in().as_bytes()).unwrap();
    assert!(!String::from_utf8_lossy(&plain).contains(ground::CAPTURE));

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
    let winter = ground::colour(&[flag("hse_ground_frost", 90)], true).unwrap().to_le_bytes();
    assert_eq!(winter[0], winter[1], "neutral frost in either channel order");
    assert_eq!(winter[1], winter[2]);
    assert!(winter[0] >= 240);
}

#[test]
fn texel_precision_separates_linear_samples_from_packed_bytes() {
    let epsilon = ground::HELPER
        .split_once("#define HSE_BYTE_EPSILON ").unwrap().1
        .split_once('f').unwrap().0.parse::<f32>().unwrap();
    assert!(ground::HELPER.contains(" > HSE_BYTE_EPSILON )"));
    // Both ends of the channel are invariant. Every other red code in a
    // province marker must still reveal the texture's transfer function.
    for code in (16..=80).chain([90]).chain(192..=216).chain([245]) {
        let channel = code as f32 / 255.0;
        let linear = ((channel + 0.055) / 1.055).powf(2.4) * 255.0;
        assert!((linear - linear.round()).abs() > epsilon, "linearised code {code}");
        assert!((channel * 255.0 - code as f32).abs() <= epsilon, "plain code {code}");
    }
}

#[test]
fn lights_keep_their_strength_colour_and_route_in_distinct_bytes() {
    assert_eq!(ground::RIVER_RED, 216);
    assert!(ground::INSERTION.contains("hseCode.r == 216.0f"));
    let paint = |name: &str, value, shader| {
        ground::colour(&[Flag { token: 0, name: name.into(), value }], shader)
    };
    for (i, colour) in ["red", "blue", "gold", "green", "violet", "white"].iter().enumerate() {
        for (mode, style) in ["glow", "pulse", "wave"].iter().enumerate() {
            let mut name = format!("hse_ground_{style}_{colour}");
            if mode == 2 {
                name += "_0_1_0_bells";
                assert_eq!(paint(&name, 20, false), None);
            }
            for step in 0..8 {
                let expected = 0xf600_0000 + ((step as u32) << 24) + ((192 + mode as u32 * 6 + i as u32) << 16);
                assert_eq!(paint(&name, 20 + step * 10, true), Some(expected), "{name}");
            }
        }
    }
    assert_eq!(paint("hse_ground_wave_green_750_3_1_beacon", 60, true), Some(0xfacf_0112));
    assert_eq!(paint("hse_ground_wave_white_4000_32_31_last", 90, true), Some(0xfdd1_1fff));
    for invalid in ["green_750_3_3_b", "blue_0_3_1_a", "red_750_33_0_x", "gold_750_3_2_", "white_251_2_0_a"] {
        assert_eq!(paint(&format!("hse_ground_wave_{invalid}"), 60, true), None);
    }
}
