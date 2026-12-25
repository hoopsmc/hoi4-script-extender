//! Pieces of mods in a file of the game.
#![cfg(windows)]

use winmm::insertions::{self, apply, parse, put};

const GAME: &str = "a = {\r\n\tname = \"one\"\r\n\tpicture = \"x\"\r\n}\r\nb = {\r\n\tname = \"two\"\r\n\tpicture = \"x\"\r\n}";

fn run(text: &str) -> (String, Vec<bool>) {
    let mut lines: Vec<Vec<u8>> = GAME.split('\n').map(|line| line.as_bytes().to_vec()).collect();
    let done = parse(text, "test").unwrap().iter().map(|piece| apply(&mut lines, piece)).collect();
    (String::from_utf8(lines.join(&b'\n')).unwrap().replace('\r', ""), done)
}

#[test]
fn two_mods_change_the_same_file_and_a_clash_is_known() {
    let (text, done) = run("# first mod\nfile interface/some.gui\nin name = \"two\"\nfind\n  picture = \"x\"\nreplace\n\tpicture = \"y\"\nend\n\
        find\nname = \"one\"\nafter\n\tnew = yes\nend\nappend\nc = { }\nend\n\
        file interface/some.gui\nin name = \"two\"\nfind\npicture = \"x\"\nreplace\n\tpicture = \"z\"\nend\n");
    assert_eq!(done, [true, true, true, false], "the second mod wants a line that is gone");
    assert_eq!(
        text,
        "a = {\n\tname = \"one\"\n\tnew = yes\n\tpicture = \"x\"\n}\nb = {\n\tname = \"two\"\n\tpicture = \"y\"\n}\nc = { }"
    );
}

#[test]
fn a_wrong_line_is_named() {
    assert_eq!(parse("find\n", "m/a.txt").unwrap_err(), "m/a.txt line 1: no file named before");
    assert_eq!(parse("file interface/test.gui\nfoo", "m").unwrap_err(), "m line 2: expected file, in, of, find, append, set, move or add");
    assert_eq!(parse("file interface/test.gui\nfind\na\nend", "m").unwrap_err(), "m line 2: no replace, before or after");
}

#[test]
fn a_twin_is_no_loss_and_together_means_all_or_none() {
    let piece = |name: &str, text: &str| parse(&format!("file interface/some.gui\n{text}"), name).unwrap();
    let twin = "optional\nfind\nname = \"one\"\nreplace\nname = \"new\"\nend\n";
    let (a, b) = (piece("a/x", twin), piece("b/x", twin));
    let (_, lost) = put(GAME.as_bytes(), &[&a[0], &b[0]]);
    assert_eq!(lost, [false, false], "the other mod did the same");
    let (_, lost) = put(b"other = { }", &[&a[0], &b[0]]);
    assert_eq!(lost, [true, true], "the place is not there at all");
    let all = piece("a/x", "together\nfind\nname = \"one\"\nafter\nuses = it\nend\nfind\nname = \"three\"\nafter\nit = { }\nend\n");
    let (lines, lost) = put(GAME.as_bytes(), &all.iter().collect::<Vec<_>>());
    assert_eq!((lines.join(&b'\n').as_slice(), lost), (GAME.as_bytes(), vec![true, true]));
}

#[test]
fn mods_load_by_file_name_and_after_their_dependencies() {
    let order = |mods: &[(&str, &str)]| -> Vec<String> {
        let mods = mods.iter().map(|(file, text)| (file.to_string(), text.to_string())).collect();
        insertions::game_order(mods).into_iter().map(|(file, _)| file).collect()
    };
    let big = ("mod/ugc_1.mod", "name=\"Big\"\nreplace_path=\"events\"");
    assert_eq!(order(&[big, ("mod/a.mod", "name=\"A\"")]), ["mod/a.mod", "mod/ugc_1.mod"]);
    let after = "name=\"A\"\ndependencies={\n\t\"Other\"\n\t\"Big\"\n}";
    assert_eq!(order(&[("mod/a.mod", after), ("mod/b.mod", "name=\"B\""), big]), ["mod/b.mod", "mod/ugc_1.mod", "mod/a.mod"]);
    let ring = [("mod/a.mod", after), ("mod/ugc_1.mod", "name=\"Big\"\ndependencies={ \"A\" }")];
    assert_eq!(order(&ring).len(), 2, "a ring ends too");
}

#[test]
fn an_element_is_found_by_its_name_whatever_else_changed() {
    let gui = "guiTypes = {\n\t# name = \"icon\"\n\tcontainerWindowType = {\n\t\tname = \"window\"\n\
        \t\ticonType = { name=\"other\" position={x=1 y=2} }\n\
        \t\ticonType = {\n\t\t\tname = \"icon\"\n\t\t\tposition = {x=239 y=-3}\n\t\t\tscale = 1.0\n\t\t}\n\t}\n}\n";
    let change = |text: &str| {
        let pieces = insertions::parse(&format!("file interface/a.gui\n{text}"), "t").unwrap();
        let (lines, lost) = insertions::put(gui.as_bytes(), &pieces.iter().collect::<Vec<_>>());
        (String::from_utf8(lines.join(&b'\n')).unwrap(), lost)
    };
    let (new, lost) = change("of icon\nmove 105 0\nof window\nof \"icon\"\nset scale = 0.8\n");
    assert_eq!(lost, [false, false]);
    assert_eq!(new, gui.replace("{x=239 y=-3}", "{ x = 344 y = -3 }").replace("1.0", "0.8"));
    let (new, _) = change("of other\nset scale = 0.5\nof window\nadd\n\t\ticonType = { name = \"mine\" }\nend\n");
    assert!(new.contains("iconType = {\nscale = 0.5\n name=\"other\""), "{new}");
    assert!(new.contains("\t\t}\n\t\n\t\ticonType = { name = \"mine\" }\n}\n}\n"), "{new}");
    let twice = "of window\nadd\n\t\ticonType = { name = \"mine\" }\nend\n".repeat(2);
    assert_eq!(change(&twice).0.matches("mine").count(), 1);
    // The first element is not inside the second one, and a comment is no element.
    let (new, lost) = change("of icon\nof other\nmove 1 1\nof icon\nof other\nadd\nx\nend\n");
    assert_eq!((new.as_str(), lost), (gui, vec![false, true]));
    assert!(change("of other\nof position\nset x = 7\n").0.contains("position={x=7 y=2}"));
    for wrong in ["set a = 1", "of a\nfind", "of a\nmove 1", "of a\nin b"] {
        assert!(insertions::parse(&format!("file interface/test.gui\n{wrong}\n"), "t").is_err(), "{wrong}");
    }
}

#[test]
fn the_exact_line_comes_before_one_with_other_spaces() {
    let pieces = insertions::parse("file interface/test.gui\nfind\nx = 0 y= 0\nreplace\nnew\nend\n", "t").unwrap();
    let put = |text: &str| insertions::put(text.as_bytes(), &[&pieces[0]]).0.join(&b' ');
    assert_eq!(put("x = 0 y = 0\n\tx = 0 y= 0"), b"x = 0 y = 0 new");
    assert_eq!(put("other\nx=0 y=0"), b"other new");
}

fn together(game: &str, a: &str, b: &str) -> (String, Vec<bool>) {
    let make = |name, text| parse(&format!("file interface/a.gui\n{text}"), name).unwrap();
    let a = make("one/pieces.txt", a);
    let b = make("two/pieces.txt", b);
    let pieces = a.iter().chain(&b).collect::<Vec<_>>();
    let (lines, lost) = put(game.as_bytes(), &pieces);
    (String::from_utf8(lines.join(&b'\n')).unwrap(), lost)
}

#[test]
fn a_clash_does_not_change_the_next_window_or_count_as_an_optional_twin() {
    let one = "in name = \"one\"\nfind\npicture = \"x\"\nreplace\npicture = \"y\"\nend\n";
    let two = format!("together\noptional\n{}append\npartial\nend\n", one.replace("\"y\"", "\"z\""));
    let (new, lost) = together(GAME, one, &two);
    assert_eq!(lost, [false, true, true]);
    assert!(new.contains("picture = \"y\""));
    assert_eq!(new.matches("picture = \"x\"").count(), 1);
    assert!(!new.contains("partial"));
    let (new, lost) = together(GAME, one, &format!("optional\n{one}"));
    assert_eq!(lost, [false, false]);
    assert_eq!(new.matches("picture = \"y\"").count(), 1);
    let (new, lost) = together("x", "find\nx\nreplace\ny\nend", "optional\nfind\nx\nreplace\nz\nend");
    assert_eq!((new.as_str(), lost), ("y", vec![false, true]));
}

#[test]
fn named_and_quoted_edits_cannot_redirect_each_other() {
    let named = "of one\nset picture = \"y\"";
    let quoted = "in name = \"one\"\nfind\npicture = \"x\"\nreplace\npicture = \"z\"\nend";
    for (first, second, winner) in [(named, quoted, "y"), (quoted, named, "z")] {
        let (new, lost) = together(GAME, first, second);
        assert_eq!(lost, [false, true]);
        assert!(new.contains(&format!("picture = \"{winner}\"")));
        assert_eq!(new.matches("picture = \"x\"").count(), 1);
    }
}

#[test]
fn assignments_and_new_children_do_not_overwrite_another_mod() {
    let first = "of one\nset scale = 2\nof one\nadd\nicon = { name = \"my_icon\" value = 2 }\nend";
    let second = "of one\nset SCALE = 3\nof one\nadd\nicon = { name = \"my_icon\" value = 3 }\nend";
    let (new, lost) = together(GAME, first, second);
    assert_eq!(lost, [false, false, true, true]);
    assert!(new.contains("scale = 2"));
    assert!(new.contains("value = 2"));
    let (new, lost) = together(GAME, first, &format!("{first}\n"));
    assert_eq!(lost, [false; 4]);
    assert_eq!(new.matches("my_icon").count(), 1);
    let partly = "of one\nadd\nicon = { name = \"my_icon\" value = 2 }\nicon = { name = \"other\" }\nend";
    let (new, _) = together(GAME, first, partly);
    assert_eq!(new.matches("my_icon").count(), 1);
}

#[test]
fn a_bad_move_cannot_wrap_or_abort_the_game() {
    let gui = "window = { name = one position = { x = 2147483647 y = 10 } }";
    let (new, lost) = together(gui, "", "of one\nmove 1 0");
    assert_eq!((new.as_str(), lost), (gui, vec![true]));
    for bad in ["move 1 wrong 2", "move 0 1 2", "set = 1", "set name ="] {
        assert!(parse(&format!("file interface/a.gui\nof one\n{bad}"), "test").is_err(), "{bad}");
    }
}

#[test]
fn only_mod_text_can_be_an_insertion_target() {
    for path in [
        "save games/test.hoi4", "settings.txt", "common/read.dll", "common/x/../y.txt",
        "common/scripted_triggers/hse_feature_map.txt", "common/example:other.txt",
        "C:/interface/a.gui", "//computer/share/interface/a.gui", "/interface/a.gui",
        "common/CON.txt", "common/nul.txt", "common/.. /test.txt", "interface//a.gui",
    ] {
        assert!(parse(&format!("file {path}\nappend\nextra\nend"), "test").is_err(), "{path}");
    }
    for path in ["interface/a.gui", "common/ideas/test.txt", "gfx/FX/a.fxh", "localisation/a.yml"] {
        assert!(parse(&format!("file {path}\nappend\nextra\nend"), "test").is_ok(), "{path}");
    }
}

#[test]
fn an_unrelated_file_with_the_same_suffix_stays_untouched() {
    let exe = std::env::current_exe().unwrap();
    let game = exe.parent().unwrap();
    let user = game.join(format!("insertions-{}", std::process::id()));
    std::fs::create_dir(&user).unwrap();
    let folder = user.join("mod/hse/insertions");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(user.join("dlc_load.json"), r#"{"enabled_mods":["one.mod"]}"#).unwrap();
    std::fs::write(user.join("one.mod"), "path=\"mod\"").unwrap();
    std::fs::write(folder.join("one.txt"), "file interface/a.gui\nappend\nextra\nend").unwrap();
    unsafe { insertions::install(0, &winmm::build_table::BUILDS[0]).unwrap() };
    insertions::look(&user.join("dlc_load.json").to_string_lossy().to_ascii_lowercase());
    let wanted = |root: &std::path::Path| {
        insertions::wanted(&root.join(r"interface\a.gui").to_string_lossy().to_ascii_lowercase())
    };
    let results = [wanted(game), wanted(&user.join("mod")), wanted(&user)];
    unsafe { insertions::uninstall() };
    std::fs::remove_dir_all(user).unwrap();
    assert_eq!(results, [true, true, false]);
}

#[test]
fn a_short_name_and_a_qualified_name_can_select_the_same_property() {
    let gui = "window = { name = main icon = { name = one } }";
    let (new, lost) = together(gui, "of main\nof one\nmove 2 3", "of one\nset Position = { x = 7 y = 8 }");
    assert_eq!(lost, [false, true]);
    assert!(new.contains("x = 2 y = 3"));
}
