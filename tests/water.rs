//! The recipe file, the Nile of the demo at known provinces, the front over time and both shaders.
#![cfg(all(windows, feature = "general"))]

use std::fs;
use winmm::flags::Flag;
use winmm::water::{self, Flows, Library};

const NILE: &str = include_str!("../demo-mod/hse_demo/hse/water.txt");
/// Victory point provinces of the game's map, from south to north.
const KHARTOUM: usize = 12806;
const ASWAN: usize = 11999;
const LUXOR: usize = 12071;
const ASYUT: usize = 11974;
const CAIRO: usize = 7011;
const MOUTH: usize = 4076; // Alexandria

fn flag(name: &str, value: i16) -> Flag {
    Flag {
        token: 0,
        name: name.into(),
        value,
    }
}

fn strength(entries: &std::collections::BTreeMap<usize, u32>, province: usize) -> u32 {
    entries.get(&province).map_or(0, |&e| e & 0xff)
}

fn ask(flows: &mut Flows, library: &Library, flags: &[Flag], now: u64, instant: bool) {
    flows.ask(library, &water::wishes(library, flags), now, instant);
}

#[test]
fn a_recipe_file_is_read_and_a_broken_one_is_refused() {
    let library = water::parse("water 1\n# x\nset a_b 5@0 6@1000\nset a_b 7@500\n").unwrap();
    assert_eq!(library["a_b"], [(5, 0.0), (6, 1.0), (7, 0.5)]);
    for bad in [
        "",
        "water 2\nset a 1@0",
        "water 1",
        "water 1\nset A 1@0",
        "water 1\nset a 1",
        "water 1\nset a 0@0",
        "water 1\nset a 1@1001",
        "water 1\nset a",
        "water 1\nriver a 1@0",
    ] {
        assert!(water::parse(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn the_nile_turns_from_the_south_to_the_sea_and_clears_the_same_way() {
    let library = water::parse(NILE).unwrap();
    let places: std::collections::BTreeMap<usize, f32> = library["nile"].iter().copied().collect();
    let course = [KHARTOUM, ASWAN, LUXOR, ASYUT, CAIRO, MOUTH];
    let at: Vec<f32> = course.iter().map(|p| places[p]).collect();
    assert!(at.windows(2).all(|w| w[0] < w[1]), "{at:?}");

    let red = [
        flag("hse_water_spread_nile", 12),
        flag("hse_water_blood_nile", 100),
    ];
    let mut flows = Flows::default();
    ask(&mut flows, &library, &[], 0, true);
    assert!(flows.entries(&library, 0).is_empty());
    ask(&mut flows, &library, &red, 1000, false);
    assert!(
        flows
            .entries(&library, 1000)
            .values()
            .all(|&e| water::is_entry(e))
    );
    let early = flows.entries(&library, 7000);
    assert_eq!(strength(&early, KHARTOUM), 255);
    assert_eq!(strength(&early, CAIRO), 0);
    assert_eq!(strength(&early, MOUTH), 0);
    let done = flows.entries(&library, 13_000);
    assert!(
        course.iter().all(|p| done[p] == water::entry(0, 255)),
        "blood at full strength"
    );
    assert!(!flows.moving(20_000));

    ask(&mut flows, &library, &red[..1], 20_000, false);
    let clearing = flows.entries(&library, 26_000);
    assert_eq!(strength(&clearing, KHARTOUM), 0);
    assert_eq!(strength(&clearing, CAIRO), 255);
    assert!(
        flows.entries(&library, 33_000).is_empty(),
        "off without a trace"
    );
}

#[test]
fn a_loaded_game_shows_the_colour_at_once_and_a_change_of_mind_starts_where_it_stands() {
    let library = water::parse("water 1\nset sea 1@0 2@1000\n").unwrap();
    let blue = [flag("hse_water_blue_sea", 40)];
    let mut flows = Flows::default();
    ask(&mut flows, &library, &blue, 5, true);
    assert_eq!(
        flows.entries(&library, 5),
        [(1, water::entry(5, 102)), (2, water::entry(5, 102))].into()
    );
    // Clearing half way and asking again must not jump.
    ask(&mut flows, &library, &[], 1000, false);
    let half = strength(&flows.entries(&library, 1750), 1);
    assert!((45..=57).contains(&half), "{half}");
    ask(&mut flows, &library, &blue, 1750, false);
    assert_eq!(strength(&flows.entries(&library, 1750), 1), half);
    // An unknown name, an unknown colour and a set nobody asked for show nothing.
    let other = [
        flag("hse_water_blood_lake", 100),
        flag("hse_water_pink_sea", 100),
    ];
    let mut none = Flows::default();
    ask(&mut none, &library, &other, 0, true);
    assert!(none.entries(&library, 0).is_empty());
}

#[test]
fn a_mark_is_never_taken_for_a_colour_of_the_game_or_of_the_ground() {
    assert_eq!(water::entry(0, 255), 0xf6d8_00ff);
    assert_eq!(water::entry(7, 42), 0xf6d8_072a);
    for colour in 0..8 {
        assert!(water::is_entry(water::entry(colour, 255)));
    }
    for other in [
        0,
        winmm::ground::DARK,
        winmm::ground::FROST,
        winmm::land::SUBMERGED,
        winmm::land::ALL_SUBMERGED,
        0xff00_005a,
        0x0100_005a,
        0xf7d8_00ff,
        0xf6d7_00ff,
        0xf6d8_08ff,
        0xf6d8_ffff,
    ] {
        assert!(!water::is_entry(other), "{other:#x}");
    }
}

#[test]
fn a_river_keeps_a_mod_opacity_factor_and_refuses_ambiguous_returns() {
    let base = "ProvinceSecondaryColorMap\nfloat4 main( VS_OUTPUT Input ) {\n\
                vWorldUV vFadeValue\nreturn float4( vOut, waterSideAlpha.y * vAlphaMultiplier * Input.vTransp";
    for suffix in ["", " * iceOpacity"] {
        let source = format!("{base}{suffix} );\n}}");
        let changed = water::river_shader(source.as_bytes()).unwrap();
        let body = String::from_utf8_lossy(&changed);
        assert!(body.ends_with(&format!("Input.vTransp{suffix} );\n}}")));
        assert_eq!(body.matches("return float4( vOut,").count(), 1);
        assert!(water::river_shader(&changed).is_none());
    }
    for bad in [" + iceOpacity", " * ", " * 1.0f", " * side.x", " * a * b", " * fade()"] {
        assert!(water::river_shader(format!("{base}{bad} );\n}}").as_bytes()).is_none());
    }
    if let Some(path) = std::env::var_os("HSE_TEST_RIVER_OVERLAY") {
        let overlay = fs::read_to_string(path).unwrap();
        let (_, tail) = overlay.split_once("return float4( vOut, waterSideAlpha.y").unwrap();
        let patched = water::river_shader(overlay.as_bytes()).expect("mod river shader");
        assert!(patched.ends_with(tail.as_bytes()));
        assert!(String::from_utf8_lossy(&patched).contains(water::RIVER));
    }
}

#[test]
fn the_installed_shaders_take_the_lines_and_only_expected_ones_do() {
    let fx = std::path::PathBuf::from(
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\gfx\FX",
    );
    let (Ok(river), Ok(sea)) = (
        fs::read(fx.join("river.shader")),
        fs::read(fx.join("pdxwater.shader")),
    ) else {
        println!("SKIPPED: the game is not installed here");
        return;
    };
    let new = water::river_shader(&river).expect("river shader");
    assert_eq!(
        new.len(),
        river.len() + water::HELPER.len() + water::RIVER.len()
    );
    assert!(water::river_shader(&sea).is_none() && water::sea_shader(&river).is_none());
    // After the change that the ground module makes to the same file.
    let ground = winmm::ground::water_shader(&sea).expect("ground's change");
    let both = water::sea_shader(&ground).expect("sea shader");
    assert!(water::sea_shader(&both).is_none());
    assert_eq!(
        both.len(),
        ground.len() + water::HELPER.len() + water::ICE.len() + water::SEA.len()
    );
    let plan = winmm::land::Plan::parse(["land 1\nisland shoal 10 10 99 90 32 40 1 2 3\n"]).unwrap();
    let island = plan.shader(winmm::land::Pass::Water, &sea).expect("island water");
    let combined = water::sea_shader(&island).expect("island and sea");
    let text = String::from_utf8_lossy(&combined);
    assert!(text.contains("if (hseWet) waterShore = 0.0f;"));
    assert!(text.contains(winmm::ground::WATER_MARK) && text.contains(water::SEA));
    assert!(text.find(water::ICE).unwrap() < text.find("secondary_color_mask(").unwrap());
    println!("CHECKED: the installed river and water shaders");
}
