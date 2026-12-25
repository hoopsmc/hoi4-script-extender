//! The whole way on a made-up Steam folder: found, installed, blocked, foreign file, removed.
#![cfg(windows)]
use setup::{Done, EXTENDER, Problem, game, install, install_mods, remove, remove_mods, version};
use std::fs;

#[test]
fn temporary_names_and_a_version_in_foreign_files_do_not_prove_ownership() {
    let game = std::env::temp_dir().join(format!("hse-collision-{}", std::process::id()));
    fs::create_dir(&game).unwrap();
    let file = game.join("winmm.dll");
    let other = game.join("other.txt");
    let backup = game.join("winmm.dll.hse-old");
    let text = b"Another project mentions HOI4 Script Extender 0.1.0, single player only";
    fs::write(&other, text).unwrap();
    fs::hard_link(&other, game.join("winmm.dll.new")).unwrap();
    fs::write(&backup, text).unwrap();
    assert_eq!(install(&game, EXTENDER), Ok(Done::Installed));
    let intact = fs::read(&other).unwrap() == text;
    let kept = fs::read(&backup).is_ok_and(|bytes| bytes == text);
    // Even an x64 proxy DLL carrying a copy of the extender in its payload
    // is not ours if its own data section lacks the extender's trigger.
    let mut foreign = EXTENDER.to_vec();
    while let Some(at) = foreign.windows(11).position(|s| s == b"hse_present") {
        foreign[at] = b'x';
    }
    foreign.extend_from_slice(EXTENDER);
    fs::write(&file, &foreign).unwrap();
    assert_eq!(install(&game, EXTENDER), Err(Problem::OtherTool(file.clone())));
    assert_eq!(remove(&game), Ok(false));
    assert!(fs::read(&file).unwrap() == foreign);
    fs::write(&file, text).unwrap();
    let removed = remove(&game).unwrap();
    fs::remove_dir_all(&game).unwrap();
    assert!(
        intact && kept && !removed,
        "unrelated file intact={intact}, backup kept={kept}, foreign file removed={removed}"
    );
}

#[test]
fn one_click_installs_and_never_leaves_a_file_that_does_not_run() {
    let root = std::env::temp_dir().join(format!("hse-setup-test-{}", std::process::id()));
    let (steam, library) = (root.join("steam"), root.join("other drive"));
    let folder = library.join("steamapps/common/Hearts of Iron IV");
    fs::create_dir_all(steam.join("steamapps")).unwrap();
    fs::create_dir_all(&folder).unwrap();
    let path = library.display().to_string().replace('\\', r"\\");
    fs::write(
        steam.join("steamapps/libraryfolders.vdf"),
        format!("\"0\"\n{{\n\t\"path\"\t\t\"Q:\\\\gone\"\n}}\n\"1\"\n{{\n\t\"path\"\t\t\"{path}\"\n}}\n"),
    )
    .unwrap();
    assert_eq!(game(&[steam.clone()]), None);
    fs::write(
        library.join("steamapps/appmanifest_394360.acf"),
        "\t\"installdir\"\t\t\"Hearts of Iron IV\"\n",
    )
    .unwrap();
    fs::write(folder.join("hoi4.exe"), "").unwrap();
    assert_eq!(game(&[steam]), Some(folder.clone()));

    let file = folder.join("winmm.dll");
    assert_eq!(version(EXTENDER).map(|v| v.len()), Some(3));
    assert_eq!(install(&folder, EXTENDER), Ok(Done::Installed));
    assert_eq!(install(&folder, EXTENDER), Ok(Done::Current));

    // An older one of ours is replaced. If the new one does not run, the old one comes back.
    let mut old = EXTENDER.to_vec();
    let mark = concat!(
        "HOI4 Script Extender ",
        env!("CARGO_PKG_VERSION"),
        ", single player only"
    );
    let at = old.windows(mark.len()).position(|s| s == mark.as_bytes()).unwrap();
    let earlier = b"HOI4 Script Extender 0.0.1, single player only";
    old[at..at + earlier.len()].copy_from_slice(earlier);
    assert_eq!(version(&old), Some(vec![0, 0, 1]));
    fs::write(&file, &old).unwrap();
    assert_eq!(
        install(&folder, b"HOI4 Script Extender 0.0.2, broken"),
        Err(Problem::Blocked(file.clone()))
    );
    assert!(fs::read(&file).unwrap() == old);
    // A genuine-looking header with a broken image alignment passes the
    // identity check but cannot load. The old library must come back.
    let mut broken = EXTENDER.to_vec();
    let pe = u32::from_le_bytes(broken[60..64].try_into().unwrap()) as usize;
    broken[pe + 24 + 32..pe + 24 + 36].fill(0);
    assert_eq!(version(&broken), version(EXTENDER));
    assert_eq!(install(&folder, &broken), Err(Problem::Blocked(file.clone())));
    assert!(fs::read(&file).unwrap() == old);
    assert_eq!(install(&folder, EXTENDER), Ok(Done::Updated));
    assert!(fs::read(&file).unwrap() == EXTENDER);
    assert_eq!(remove(&folder), Ok(true));
    assert_eq!(
        install(&folder, b"HOI4 Script Extender 0.0.2, broken"),
        Err(Problem::Blocked(file.clone()))
    );

    fs::write(folder.join("winmm.dll.old"), "another tool, put aside").unwrap();
    assert_eq!(install(&folder, EXTENDER), Ok(Done::Installed));
    fs::write(&file, &old).unwrap();
    assert_eq!(install(&folder, EXTENDER), Ok(Done::Updated));
    assert_eq!(remove(&folder), Ok(true));
    assert_eq!(
        fs::read(folder.join("winmm.dll.old")).unwrap(),
        b"another tool, put aside"
    );
    fs::remove_file(folder.join("winmm.dll.old")).unwrap();

    fs::write(&file, "of another tool").unwrap();
    assert_eq!(install(&folder, EXTENDER), Err(Problem::OtherTool(file.clone())));
    assert_eq!(remove(&folder), Ok(false));
    fs::remove_file(&file).unwrap();
    let left: Vec<_> = fs::read_dir(&folder).unwrap().map(|f| f.unwrap().file_name()).collect();
    assert_eq!(left, ["hoi4.exe"], "nothing is left over");
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn mods_travel_along_and_a_foreign_folder_stays() {
    let user = std::env::temp_dir().join(format!("hse-setup-mods-{}", std::process::id()));
    let files: &[(&str, &[u8])] = &[
        ("one/descriptor.mod", b"name=\"One\"\n"),
        ("one/common/a.txt", b"a"),
        ("two/descriptor.mod", b"name=\"Two\""),
    ];
    install_mods(&user, files).unwrap();
    fs::write(user.join("mod/one/old.txt"), "from before").unwrap();
    install_mods(&user, files).unwrap();
    assert!(!user.join("mod/one/old.txt").exists(), "an update leaves nothing old");
    let line = fs::read_to_string(user.join("mod/one.mod")).unwrap();
    assert!(
        line.starts_with("name=\"One\"\npath=\"") && line.trim_end().ends_with("/mod/one\"") && !line.contains('\\')
    );
    // The launcher notes the upload in the .mod file. A new version keeps it, and the author's picture.
    let noted =
        fs::read_to_string(user.join("mod/one.mod")).unwrap() + "remote_file_id=\"123\"\npicture=\"thumbnail.png\"\n";
    fs::write(user.join("mod/one.mod"), noted).unwrap();
    fs::write(user.join("mod/one/thumbnail.png"), "own picture").unwrap();
    install_mods(&user, files).unwrap();
    install_mods(&user, files).unwrap();
    for file in ["mod/one.mod", "mod/one/descriptor.mod"] {
        let text = fs::read_to_string(user.join(file)).unwrap();
        assert_eq!(
            (
                text.matches("remote_file_id=\"123\"").count(),
                text.matches("picture=").count()
            ),
            (1, 1),
            "{file}"
        );
    }
    assert_eq!(
        fs::read_to_string(user.join("mod/one/thumbnail.png")).unwrap(),
        "own picture"
    );
    fs::remove_dir_all(user.join("mod/two")).unwrap();
    fs::create_dir_all(user.join("mod/two")).unwrap();
    assert_eq!(install_mods(&user, files), Err(Problem::OtherMod(user.join("mod/two"))));
    remove_mods(&user, files).unwrap();
    assert!(!user.join("mod/one").exists() && !user.join("mod/one.mod").exists() && user.join("mod/two").exists());
    fs::remove_dir_all(&user).unwrap();
}

#[test]
fn failed_registration_restores_the_entire_package() {
    let root = std::env::temp_dir().join(format!("hse-registration-{}", std::process::id()));
    let app = root.join("app");
    let game = root.join("game");
    let user = root.join("user");
    let files: &[(&str, &[u8])] = &[("one/descriptor.mod", b"name=\"One\"")];
    fs::create_dir(&root).unwrap();
    fs::create_dir(&game).unwrap();
    fs::create_dir(&app).unwrap();
    let dll = game.join("winmm.dll");
    let this = root.join("download.exe");
    let setup = app.join("setup.exe");
    let license = app.join("LICENSE.txt");
    fs::write(&this, b"new").unwrap();
    fs::write(&setup, b"old").unwrap();
    fs::write(&license, b"previous terms").unwrap();
    assert_eq!(setup::check_support_files(&app), Err(Problem::OtherTool(setup.clone())));
    let log = app.join("hse.log");
    fs::write(&log, b"unrelated log").unwrap();
    setup::remove_support_files(&app);
    assert_eq!(fs::read(&log).unwrap(), b"unrelated log");
    assert_eq!(fs::read(&license).unwrap(), b"previous terms");
    fs::remove_file(log).unwrap();
    let failed = || {
        setup::install_package(&game, &user, files, || {
            setup::install_uninstaller(&app, &this, || {
                assert_eq!(fs::read(&setup).unwrap(), b"new");
                assert!(user.join("mod/one.mod").is_file() && dll.is_file());
                Err(Problem::Write(app.clone(), "registration failed".into()))
            })
        })
    };
    assert_eq!(failed().unwrap_err().code(), 4);
    assert!(!dll.exists() && !user.join("mod/one.mod").exists() && !user.join("mod/one").exists());
    install_mods(&user, files).unwrap();
    fs::write(user.join("mod/one/old.txt"), "keep").unwrap();
    let mut previous = EXTENDER.to_vec();
    previous.push(0);
    fs::write(&dll, &previous).unwrap();
    assert_eq!(failed().unwrap_err().code(), 4);
    assert!(fs::read(&dll).unwrap() == previous);
    assert_eq!(fs::read(user.join("mod/one/old.txt")).unwrap(), b"keep");
    assert_eq!(fs::read(&setup).unwrap(), b"old");
    assert_eq!(fs::read(&license).unwrap(), b"previous terms");
    assert_eq!(fs::read_dir(&app).unwrap().count(), 2);
    assert_eq!(fs::read_dir(&game).unwrap().count(), 1);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn foreign_launcher_file_and_invalid_picture_path_are_left_alone() {
    let user = std::env::temp_dir().join(format!("hse-descriptor-{}", std::process::id()));
    let files: &[(&str, &[u8])] = &[("one/descriptor.mod", b"name=\"One\"")];
    let descriptor = user.join("mod/one.mod");
    install_mods(&user, files).unwrap();
    let mut text = fs::read_to_string(&descriptor).unwrap();
    text.push_str("picture=\"../outside.png\"\n");
    fs::write(&descriptor, &text).unwrap();
    assert_eq!(install_mods(&user, files).unwrap_err().code(), 4);
    assert_eq!(fs::read_to_string(&descriptor).unwrap(), text);
    fs::write(&descriptor, "path=\"elsewhere\"").unwrap();
    assert_eq!(install_mods(&user, files), Err(Problem::OtherMod(descriptor.clone())));
    remove_mods(&user, files).unwrap();
    assert_eq!(fs::read(&descriptor).unwrap(), b"path=\"elsewhere\"");
    assert_eq!(install_mods(&user, files), Err(Problem::OtherMod(descriptor)));
    fs::remove_dir_all(&user).unwrap();
}

#[test]
fn another_program_gets_a_number() {
    let here = std::path::PathBuf::new;
    let codes = [
        Problem::NoGame,
        Problem::Running,
        Problem::OtherTool(here()),
        Problem::OtherMod(here()),
        Problem::Write(here(), String::new()),
        Problem::Blocked(here()),
    ];
    assert_eq!(codes.map(|problem| problem.code()), [1, 2, 3, 3, 4, 5]);
    assert!(setup::running(&std::env::current_exe().unwrap()), "this test runs");
    let file = std::env::temp_dir().join(format!("hse-setup-idle-{}.exe", std::process::id()));
    fs::write(&file, "idle").unwrap();
    assert!(!setup::running(&file) && !setup::running(&file.with_extension("gone")));
    assert_eq!(fs::read(&file).unwrap(), b"idle", "nothing was written");
    fs::remove_file(file).unwrap();
}
