use super::*;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryA};

fn file(text: &str) -> File {
    parse(text).unwrap()
}

#[test]
fn a_file_gives_names_hazes_and_a_wrong_line_its_number() {
    let read = file("\u{feff}# x\ncorruption global.my_Corruption\nmana flag:hse_Mana 10 0.5 # y\nfear fear\nhaze mana colour=90,13,115\n");
    assert_eq!(read.values[0], Value { name: "corruption".into(), source: "global.my_Corruption".into(), per: 1, start: 0.0 });
    assert_eq!((read.values[1].source.as_str(), read.values[1].per, read.values[1].start), ("flag:hse_Mana", 10, 0.5));
    assert_eq!(read.values[2].source, "fear");
    assert_eq!(read.hazes, [Haze { name: "mana".into(), colour: [90, 13, 115], strength: 0.6 }]);
    for wrong in [
        "a", "Big x", "a flag:a", "a global.", "a x}", "a global.a.b", "a x 0", "a x 40000", "a x 1 nan", "a x 1 1 1", "a x\na y",
        "haze a", "haze a colour=1,2", "haze a colour=1,2,256", "haze a colour=1,2,3 strength=2",
        "haze a colour=1,2,3 glow=1", "haze a colour=1,2,3\nhaze a colour=1,2,3",
    ] {
        assert!(parse(&format!("# first\n{wrong}")).unwrap_err().starts_with("map_values.txt line "), "{wrong}");
    }
    assert!(parse("haze a colour=1,2,3 states=hse_x").unwrap_err().contains("states= is not possible yet"));
    let many: String = (0..33).map(|n| format!("v{n} v{n}\n")).collect();
    assert!(parse(&many).unwrap_err().contains("line 33: more than 32"));
}

#[test]
fn mods_share_names_and_all_together_stop_at_32() {
    let mut book = Book::default();
    let first: String = (0..31).map(|n| format!("v{n} v{n}\n")).collect();
    let second = "v0 v0\nv1 global.other\nlast global.last 1 3\nover over\nhaze last colour=1,2,3\nhaze none colour=1,2,3";
    let wrong = book.set(&[file(&(first.clone() + "haze v0 colour=9,9,9")), file(second), file("haze v0 colour=1,1,1")]);
    let said: Vec<_> = wrong.iter().map(|w| (w.0, w.1.split('"').nth(1).unwrap())).collect();
    assert_eq!(said, [(1, "v1"), (1, "over"), (1, "none"), (2, "v0")]);
    assert_eq!(book.hazes().iter().map(|h| (h.name.as_str(), h.colour[0])).collect::<Vec<_>>(), [("v0", 9), ("last", 1)]);
    let now = wanted(&book.values(), |source| match source {
        "v1" => Some(70.0),
        "v0" => Some(-150.5),
        "global.other" => Some(9.0),
        _ => None,
    });
    assert_eq!((now[0], now[1], now[31]), (-150.5, 70.0, 3.0));
    // Read again without the other mods: every name keeps its float.
    book.set(&[file("v30 v30 1 2")]);
    assert_eq!(book.names().len(), 32);
    assert!(book.hazes().is_empty());
    let now = wanted(&book.values(), |_| None);
    assert_eq!((now[30], now[31]), (2.0, 0.0));
}

#[test]
fn without_a_campaign_every_value_is_at_its_start_also_for_the_next_one() {
    let wishes = Wishes::new();
    let (mut start, mut script) = ([0.0; MOST], [0.0; MOST]);
    (start[1], script[1]) = (0.25, 0.9);
    Wishes::put(&wishes.start, &start);
    assert_eq!(wishes.take(false), (start, (false, 0)));
    wishes.publish(&script, true);
    assert_eq!(wishes.take(true), (script, (true, 1)));
    // The same campaign glides: its number stays.
    wishes.publish(&script, false);
    assert_eq!(wishes.take(true).1, (true, 1));
    assert_eq!(wishes.take(false), (start, (false, 1)));
    // Back on a map before the game's thread has looked: nothing of the old campaign.
    assert_eq!(wishes.take(true).0, start);
}

#[test]
fn the_haze_follows_the_line_that_finishes_the_land() {
    let stock = "\tMainCode PixelShaderTerrain\n\t\tvOut = DayNightWithBlend( vOut );\n\t\tDebugReturn(vOut);\n\tMainCode PixelShaderTerrainUnlit\n\t\tvOut = DayNightWithBlend( vOut );\n";
    let haze = [Haze { name: "corruption".into(), colour: [255, 0, 51], strength: 0.5 }];
    let text = String::from_utf8(with_haze(stock.as_bytes(), &haze).unwrap()).unwrap();
    let lines = haze_lines(&haze);
    assert!(lines.contains("float3( 1.0000f, 0.0000f, 0.2000f ), saturate( hse_value_corruption ) * 0.5000f"));
    assert_eq!(text, stock.replacen("( vOut );\n", &format!("( vOut );\n{lines}"), 1));
    assert!(with_haze(text.as_bytes(), &haze).is_none());
    assert!(with_haze(stock.as_bytes(), &[]).is_none());
    assert!(with_haze(b"MainCode PixelShaderUnderwater\nvOut = DayNightWithBlend( v );\n", &haze).is_none());
}

/// The installed game's own land shader takes the haze. Without the game there is nothing to check.
#[test]
fn the_installed_land_shader_has_a_place_for_the_haze() {
    let game = std::env::var("HSE_GAME").unwrap_or("C:/Program Files (x86)/Steam/steamapps/common/Hearts of Iron IV".into());
    let Ok(bytes) = std::fs::read(format!("{game}/gfx/FX/pdxmap.shader")) else { return };
    let haze = [Haze { name: "a".into(), colour: [1, 2, 3], strength: 1.0 }];
    let text = String::from_utf8(with_haze(&bytes, &haze).expect("a place")).unwrap();
    let at = text.find(HAZE).unwrap();
    assert!(text[..at].trim_end().ends_with("vBloomAlpha) );"));
    assert!(text[..at].rfind("MainCode PixelShaderTerrain").is_some());
}

#[test]
fn a_value_glides_in_half_a_second_and_jumps_after_a_load() {
    let start = Instant::now();
    let after = |ms| start + Duration::from_millis(ms);
    let mut glide = Glide::new(start);
    let mut to = [0.0; MOST];
    to[0] = 1.0;
    glide.aim(to, start, false);
    assert_eq!(glide.at(after(250))[0], 0.5);
    // The same wish again does not start the way anew.
    glide.aim(to, after(250), false);
    assert_eq!(glide.at(after(500))[0], 1.0);
    glide.aim([0.0; MOST], after(600), true);
    assert_eq!(glide.at(after(600))[0], 0.0);
}

#[test]
fn the_declaration_stands_in_the_first_code_block_once() {
    let stock = b"Includes = {\r\n}\r\nCode\r\n[[\r\n\tfloat f() { return 1.0f; }\r\n]]\r\n";
    let names = ["corruption".to_owned()];
    let text = String::from_utf8(with_declaration(stock, &names).unwrap()).unwrap();
    assert!(text.find("[[").unwrap() < text.find("float hse_value_corruption;").unwrap());
    assert!(text.find("#define HSE_VALUE_corruption 1").unwrap() < text.find("float f()").unwrap());
    assert!(with_declaration(text.as_bytes(), &names).is_none());
    assert!(with_declaration(stock, &[]).is_none());
    assert!(with_declaration(b"Code\n;\n[[\n", &names).is_none());
}

/// A function of a system library.
fn system(library: &[u8], name: &[u8]) -> usize {
    let module = unsafe { LoadLibraryA(library.as_ptr()) };
    unsafe { GetProcAddress(module, name.as_ptr()) }.expect("function") as usize
}

/// The game's own compiler. Returns what it says when it refuses.
fn compile(source: &str) -> Result<(), String> {
    type Compile = unsafe extern "system" fn(
        *const u8, usize, *const u8, usize, usize, *const u8, *const u8, u32, u32, *mut usize, *mut usize,
    ) -> i32;
    let compile: Compile = unsafe { std::mem::transmute(system(b"d3dcompiler_47.dll\0", b"D3DCompile\0")) };
    let (mut code, mut errors) = (0, 0);
    let result = unsafe {
        compile(source.as_ptr(), source.len(), std::ptr::null(), 0, 0, b"main\0".as_ptr(), b"ps_5_0\0".as_ptr(), 0, 0, &mut code, &mut errors)
    };
    if result >= 0 { Ok(()) } else { Err(format!("{result:#x}")) }
}

#[test]
fn a_shader_with_all_32_names_compiles_and_reads_them() {
    let names: Vec<String> = (0..MOST).map(|n| format!("v{n}")).collect();
    let sum = names.iter().map(|n| format!("hse_value_{n}")).collect::<Vec<_>>().join(" + ");
    let source = format!(
        "{}\nfloat4 main() : SV_TARGET {{\n#ifdef HSE_VALUE_v31\n return {sum};\n#else\n broken\n#endif\n}}\n",
        declaration(&names)
    );
    compile(&source).unwrap();
    assert!(compile(&source.replace("#ifdef HSE_VALUE_v31", "#ifdef HSE_VALUE_none")).is_err());
    let hazes: Vec<Haze> = names.iter().map(|n| Haze { name: n.clone(), colour: [90, 13, 115], strength: 0.6 }).collect();
    let land = format!(
        "{}\nfloat4 main() : SV_TARGET {{\n float3 vOut = float3( 1.0f, 1.0f, 1.0f );\n{} return float4( vOut, 1.0f );\n}}\n",
        declaration(&names),
        haze_lines(&hazes)
    );
    compile(&land).unwrap();
}

/// A software device without any window.
#[test]
fn the_buffer_is_bound_to_b13_and_written_only_on_a_change() {
    type Create = unsafe extern "system" fn(usize, u32, usize, u32, usize, u32, u32, *mut usize, *mut u32, *mut usize) -> i32;
    type Get = unsafe extern "system" fn(usize, u32, u32, *mut usize);
    type Make = unsafe extern "system" fn(usize, *const [u32; 6], *const c_void, *mut usize) -> i32;
    type Copy = unsafe extern "system" fn(usize, usize, usize);
    type Map = unsafe extern "system" fn(usize, usize, u32, u32, u32, *mut (usize, u32, u32)) -> i32;
    let create: Create = unsafe { std::mem::transmute(system(b"d3d11.dll\0", b"D3D11CreateDevice\0")) };
    let (mut device, mut context, mut level) = (0, 0, 0);
    // Driver type 5 is WARP, SDK version 7.
    assert!(unsafe { create(0, 5, 0, 0, 0, 0, 7, &mut device, &mut level, &mut context) } >= 0);
    let mut gpu = Gpu::default();
    let mut numbers = [0.0; MOST];
    (numbers[0], numbers[31]) = (0.7, -2.0);
    unsafe {
        assert_eq!(gpu.bind(device, context, &numbers), Some(true));
        assert_eq!(gpu.bind(device, context, &numbers), Some(false));
        let mut bound = [0; 2];
        // PSGetConstantBuffers and VSGetConstantBuffers.
        for (slot, to) in [77, 72].into_iter().zip(&mut bound) {
            std::mem::transmute::<usize, Get>(method(context, slot).unwrap())(context, SLOT, 1, to);
        }
        assert_eq!(bound, [gpu.buffer; 2]);
        // Read it back through a staging copy.
        let mut copy = 0;
        let shape = [128, 3, 0, 0x20000, 0, 0];
        let make: Make = std::mem::transmute(method(device, 3).unwrap());
        assert!(make(device, &shape, std::ptr::null(), &mut copy) >= 0);
        std::mem::transmute::<usize, Copy>(method(context, 47).unwrap())(context, copy, gpu.buffer);
        let mut mapped = (0, 0, 0);
        assert!(std::mem::transmute::<usize, Map>(method(context, 14).unwrap())(context, copy, 0, 1, 0, &mut mapped) >= 0);
        assert_eq!(std::ptr::read(mapped.0 as *const [f32; MOST]), numbers);
        numbers[0] = 0.1;
        assert_eq!(gpu.bind(device, context, &numbers), Some(true));
        gpu.release();
        assert_eq!(gpu.buffer, 0);
    }
}
