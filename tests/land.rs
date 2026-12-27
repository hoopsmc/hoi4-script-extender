//! No game process. Test the declaration, shader contracts and both graphics paths.
#![cfg(all(windows, feature = "general"))]

use std::fs;
use std::path::PathBuf;
use winmm::ground::WATER_MARK;
use winmm::land::{Pass, Plan, SUBMERGED};

const SAMPLE: &str = "land 1\nisland first 32 64 100 120 52 78 1 4 9\nquiet 34 66 64 118";
const SECOND: &str = "land 1\nisland second 106 64 192 106 152 80 21 22";

#[test]
fn plans_are_bounded_and_do_not_let_two_mods_claim_one_stage() {
    let plan = Plan::parse([SAMPLE, SECOND]).unwrap();
    assert!(plan.contains(1) && plan.contains(9) && plan.contains(22));
    assert!(!plan.contains(2));
    assert_eq!(SUBMERGED >> 24, 254);
    for bad in [
        SAMPLE,
        "land 1\nisland first 150 45 189 99 155 82 10",
        "land 1\nisland 150 45 189 99 155 82 11",
        "land 1\nisland bad 50 50 99 100 77 80 23",
        "land 1\nisland bad 150 45 189 99 155 82 9",
        "land 1\nisland bad 125 45 122 90 102 70 11",
        "land 1\nisland bad 112 45 700 90 155 78 11",
        "land 1\nisland bad 112 45 130 90 155 78 11",
        "land 1\nisland bad 130 10 150 60 140 30 0",
        "land 1\nisland bad 130 10 150 60 140 30 11 11",
        "land 1\nisland bad 130 10 150 60 140 30",
        "land 1\nisland bad 130 10 150 60 140 30 11;discard",
        "land 1\nisland bad 112 45 150 90 125 70 11\nquiet 50 76 48 88",
        "land 1\nisland bad 112 45 150 90 125 70 11\nquiet 45 65 67 85",
        "land 1\nisland bad 112 45 150 90 125 70 11\nquiet 1 1 5000 2000",
        "land 1\nisland bad 112 45 150 90 125 70 11\nquiet 1 1 10",
        "land 1\nquiet 60 80 90 110",
        "land 2",
        "land 1",
    ] {
        assert!(Plan::parse([SAMPLE, bad]).is_err(), "{bad}");
    }
    assert!(Plan::parse([&*format!("\u{feff}{SAMPLE} # first\r\n")]).is_ok());
    assert!(Plan::parse([&*"x".repeat(16385)]).is_err());
    // Test a single declaration too. A second file must not extend an
    // earlier mod's mask, even if neither quiet rectangle overlaps the other.
    for bad in [
        "land 1\nisland a 10 10 30 30 15 15 1\nquiet 100 100 200 200",
        "land 1\nisland a 10 10 30 30 15 15 1\nquiet 10 10 31 30",
        "land 1\nisland a 10 10 30 30 15 15 1\nquiet 11 11 15 15\nquiet 16 16 20 20",
        "land 1\nquiet 10 10 30 30\nisland a 10 10 30 30 15 15 1",
    ] {
        assert!(Plan::parse([bad]).is_err(), "{bad}");
    }
    let cross = "land 1\nquiet 107 65 190 104\nisland a 10 10 30 30 15 15 1";
    assert!(Plan::parse([SECOND, cross]).is_err());
    assert!(Plan::parse(["land 1\nisland a 10 10 30 30 15 15 1\nquiet 10 10 30 30"]).is_ok());
    let map = plan.mask(false);
    let sea = plan.mask(true);
    assert_eq!(
        map.replace("Input.prepos", "Input.pos")
            .replace("Input.uv2", "Input.uv"),
        sea
    );
    assert!(map.contains("152.5f") && sea.contains("52.5f"));
}

#[test]
fn all_outer_stages_wet_never_covers_a_permanent_capital() {
    use std::collections::BTreeMap;
    let plan = Plan::parse(["land 1\ncoast bay 10 10 30 30 15 15 102 103\n"]).unwrap();
    let wet = BTreeMap::from([(102, vec![2]), (103, vec![3])]);
    let mut paint = BTreeMap::from([(1, 0xfea0_0101)]);
    plan.paint(&wet, &mut paint);
    assert_eq!(paint, BTreeMap::from([(1, 0xfea0_0101), (2, SUBMERGED), (3, SUBMERGED)]));
}

#[test]
fn four_installed_shaders_or_no_patch() {
    let root = PathBuf::from(std::env::var_os("HOI4_SHADER").unwrap_or_else(|| {
        r"C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV\gfx\FX\standardfuncsgfx.fxh".into()
    }));
    if !root.is_file() {
        println!("SKIPPED: no installed shader files");
        return;
    }
    let plan = Plan::parse([SAMPLE, SECOND]).unwrap();
    for (pass, name) in [
        (Pass::Map, "pdxmap.shader"),
        (Pass::Water, "pdxwater.shader"),
        (Pass::Border, "border.shader"),
        (Pass::Name, "mapname.shader"),
    ] {
        let path = root.with_file_name(name);
        let mut bytes = fs::read(&path).unwrap();
        if matches!(pass, Pass::Name | Pass::Border) {
            assert!(Plan::parse([SECOND]).unwrap().shader(pass, &bytes).is_none());
        }
        let patched = plan
            .shader(pass, &bytes)
            .unwrap_or_else(|| panic!("wrong {name}"));
        assert!(plan.shader(pass, &patched).is_none());
        assert_eq!(fs::read(&path).unwrap(), bytes);
        bytes[0] ^= 1;
        assert!(
            plan.shader(pass, &bytes).is_none(),
            "{name} changed by another mod"
        );
        let text = String::from_utf8(patched).unwrap();
        match pass {
            Pass::Map => {
                assert_eq!(text.matches("bool hseWet").count(), 2);
                assert!(text.contains("if (!hseMarker) secondary_color_mask("));
                assert!(text.contains("hseMarker = hseWet;") && text.contains("hseMarker = true;"));
                assert!(!text.contains("if (!hseInArea) secondary_color_mask("));
                assert!(text.contains("if (!hseWet) clip("));
                let under = text.split_once("MainCode PixelShaderUnderwater").unwrap().1;
                let height = under.find("Input.prepos.y = hseFloor;").unwrap();
                assert!(under.find("float3 normal =").unwrap() < height);
                assert!(height < under.find("float vWaterAlpha =").unwrap());
                assert!(under.contains("if (hseWet && Input.prepos.y > hseFloor"));
                assert!(!under.contains("if (hseWet) vWaterAlpha"));
                assert!(text.find("clip(hseWet").unwrap() < text.find("Out.Depth").unwrap());
            }
            Pass::Water => {
                assert!(text.contains(WATER_MARK));
                assert_eq!(text.matches("if (!hseInArea)").count(), 3);
                assert!(text.contains("if (hseWet) waterShore = 0.0f;"));
                assert!(text.find("bool hseWet").unwrap() < text.find("float waterShore").unwrap());
            }
            Pass::Border => assert!(text.contains("clip(((Input.pos.x >= 34.0f")),
            Pass::Name => assert!(text.contains("clip(((v.vPrepos.x >= 34.0f")),
        }
    }
    println!("CHECKED: terrain, underwater, water, border, map name and modified-file refusal");
}

#[test]
fn mask_compiles_with_the_windows_shader_compiler_when_available() {
    let Some(compiler) = std::env::var_os("HSE_FXC") else {
        println!("SKIPPED: set HSE_FXC to the Windows SDK fxc.exe for the HLSL check");
        return;
    };
    let root = std::env::temp_dir().join(format!("hse-shaders-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let plan = Plan::parse([SAMPLE, SECOND]).unwrap();
    for water in [false, true] {
        let mask = plan.mask(water);
        let source = format!(
            r#"
#define MAP_SIZE_X 5632.0f
#define MAP_SIZE_Y 2048.0f
#define MAP_POW2_X 1.0f
#define MAP_POW2_Y 1.0f
sampler2D ProvinceSecondaryColorMap;
struct V {{ float3 prepos : TEXCOORD0; float2 uv2 : TEXCOORD1;
             float3 pos : TEXCOORD2; float2 uv : TEXCOORD3; }};
float4 main(V Input) : SV_TARGET {{
{mask}
    clip(hseWet ? -1.0f : 1.0f);
    return float4(hseInArea ? 0.0f : 1.0f, 0.0f, 0.0f, 1.0f);
}}
"#
        );
        fs::write(root.join("mask.hlsl"), source).unwrap();
        let output = std::process::Command::new(&compiler)
            .current_dir(&root)
            .args([
                "/nologo",
                "/Gec",
                "/T",
                "ps_4_0",
                "/E",
                "main",
                "/Fo",
                "mask.cso",
                "mask.hlsl",
            ])
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(fs::metadata(root.join("mask.cso")).unwrap().len() > 0);
    }
    fs::remove_dir_all(root).unwrap();
    println!("CHECKED: both HLSL masks compiled to ps_4_0");
}
