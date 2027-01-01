//! Exercise the same order as the file hook, without a running game or a DLL.
//! HSE_MAP_FIXTURE points at a fresh scratch copy of the three FX files and
//! insertions.txt. Only this mode exports the result for a shader compiler.
use crate::{ground, insertions, water};
use std::{env, fs, path::PathBuf};

const LAND: &str = r"\gfx\fx\pdxmap.shader";

#[test]
fn combined_map_shaders() {
    let fixture = env::var_os("HSE_MAP_FIXTURE").map(PathBuf::from);
    let (dir, pieces) = if let Some(dir) = &fixture {
        let text = fs::read_to_string(dir.join("insertions.txt")).unwrap();
        let pieces = insertions::parse(&text, "overlay/insertions.txt").unwrap();
        assert!(!pieces.is_empty());
        for piece in &pieces {
            assert!(
                matches!(piece.file.as_str(), ground::SHADER | ground::WATER | LAND),
                "untested insertion target: {}",
                piece.file
            );
        }
        (dir.clone(), pieces)
    } else {
        let Some(root) = env::var_os("ProgramFiles(x86)") else {
            return;
        };
        let dir = PathBuf::from(root).join("Steam/steamapps/common/Hearts of Iron IV/gfx/FX");
        if !dir.is_dir() {
            return;
        }
        (dir, Vec::new())
    };

    // A module may fall back to the original shader. A successful compile of
    // that fallback would say nothing about the combined effect.
    let insert = |path: &str| {
        let name = path.rsplit('\\').next().unwrap();
        let bytes = fs::read(dir.join(name)).unwrap();
        let here: Vec<_> = pieces.iter().filter(|piece| piece.file == path).collect();
        let (lines, lost) = insertions::put(&bytes, &here);
        assert!(!lost.contains(&true), "{name} lost insertions: {lost:?}");
        eprintln!("{name}: {} insertions", here.len());
        lines.join(&b'\n')
    };
    let solid = ground::solid_shader(&insert(ground::SHADER)).expect("ground include");
    let shared = super::fx::include(&solid).expect("cursor include");
    let header = std::str::from_utf8(&shared).unwrap();
    for symbol in [
        "HSE_ZOOM_AVAILABLE",
        "HSE_MASK_TEXEL",
        "HSE_CURSOR_AVAILABLE",
    ] {
        assert!(header.contains(&format!("#define {symbol} 1")), "{symbol}");
    }

    let base = ground::water_shader(&insert(ground::WATER)).expect("water normal");
    let tinted = water::sea_shader(&base).expect("sea ice and tint");
    assert!(water::sea_shader(&tinted).is_none());
    let sea = tinted;
    let land = insert(LAND);
    let shader = std::str::from_utf8(&sea).unwrap();
    // A second pass can still compile but would tint the map twice.
    assert_eq!(shader.matches(water::ICE).count(), 1, "ice coverage");
    assert_eq!(shader.matches(water::SEA).count(), 1, "sea tint");
    let (_, after_ice) = shader.split_once(water::ICE).expect("ice");
    assert!(after_ice.contains(water::SEA), "tint after ice");

    if let Some(dir) = fixture {
        let out = dir.join("patched");
        fs::create_dir(&out).unwrap();
        fs::write(out.join("standardfuncsgfx.fxh"), shared).unwrap();
        fs::write(out.join("pdxwater.shader"), sea).unwrap();
        fs::write(out.join("pdxmap.shader"), land).unwrap();
    }
}
