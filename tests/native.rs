//! Native parts of mods: how one is read, and where the files of its library go.
#![cfg(windows)]

use std::path::{Path, PathBuf};
use winmm::native;

#[test]
fn a_part_is_read_and_a_wrong_line_is_named() {
    let part = native::parse(
        "native 1\nbuild ab\noff example\ncode 1040 90c3\nunwind 1 2 3\nwrite 10 811c9dc5 90\nchain 1 2 3\n",
        "x",
    )
    .unwrap();
    assert_eq!(part.off, ["example"]);
    assert_eq!(part.code, [(0x1040, vec![0x90, 0xc3])]);
    assert_eq!((part.write.len(), part.chain), (1, Some((1, 2, 3))));
    assert_eq!(native::parse("native 1\ncode zz 90", "x").unwrap_err(), "line 2 is wrong");
    assert!(native::parse("native 2", "x").is_err());
}

#[test]
fn files_of_a_library_stay_out_of_the_games_folder() {
    let root = std::env::temp_dir().join(format!("hse-native-{}", std::process::id()));
    std::fs::create_dir_all(root.join("map")).unwrap();
    std::fs::write(root.join("map/definition.csv"), "x").unwrap();
    let roots = [root.clone()];
    let place = |name: &str, writes| native::better_place(name, writes, Path::new("L"), &roots);
    assert_eq!(place("my.log", true), Some(PathBuf::from("L").join("my.log")));
    assert_eq!(place("map/definition.csv", false), Some(root.join("map/definition.csv")));
    assert_eq!(place("map/other.csv", false), None);
    assert_eq!(place(r"C:\x.log", true), None);
    // The mark changes. A real game is needed to tell whether this affects its checksum.
    let before = native::mark_of(&root);
    assert_eq!(native::mark_of(&root), before);
    std::fs::write(root.join("data.dat"), "1").unwrap();
    assert_ne!(native::mark_of(&root), before);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn an_unrelated_call_cannot_be_chained_and_another_tools_value_survives_removal() {
    let mut slot = Box::new([12usize, 5]);
    let base = slot.as_mut_ptr() as usize;
    let unknown = native::Part {
        write: vec![(0, native::check(&[0; 4]), vec![1; 4])],
        chain: Some((0, 0, 0)),
        ..Default::default()
    };
    let error = unsafe { native::put_in(base, &unknown, &|_| None) }.err().unwrap();
    assert!(error.contains("not as expected"), "{error}");
    assert_eq!(*slot, [12, 5]);

    slot[0] = base + 8;
    let mut named = native::Part {
        pointer: vec![(0, 8, 4), (0, 8, 6)],
        ..Default::default()
    };
    assert!(unsafe { native::put_in(base, &named, &|_| None) }.is_err());
    assert_eq!(slot[0], base + 8, "overlap refused before the first write");
    named.pointer.pop();
    let installed = unsafe { native::put_in(base, &named, &|_| None) }.unwrap();
    assert_eq!(slot[0], base + 4);
    slot[0] = base + 7;
    unsafe { installed.remove() };
    assert_eq!(slot[0], base + 7);
}
