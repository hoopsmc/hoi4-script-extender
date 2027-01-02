//! The faults of the active mods, for a modder who plays with `-debug`: one list of file, line and
//! reason. It holds our own messages, the new lines of the game's `error.log` and what changed in the
//! mods' `hse/` folders. `fault_list.rs` draws it. Without `-debug` nothing is kept or read.

use std::collections::BTreeMap;
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Instant, SystemTime};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Extender,
    Insertion,
    Lua,
    Game,
    /// News, such as a file that was read again. Not counted as a fault.
    Note,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Fault {
    pub kind: Kind,
    /// As the modder knows it, such as `my_mod/hse/camera.txt`. Empty for a note.
    pub file: String,
    /// 0 when no line is known.
    pub line: u32,
    pub reason: String,
    pub count: u32,
    /// The game named it, the file changed since and the game has not read it again.
    pub stale: bool,
}

impl Fault {
    pub fn text(&self) -> String {
        let mut text = self.file.clone();
        if self.line > 0 {
            text += &format!(":{}", self.line);
        }
        if !text.is_empty() {
            text += "  ";
        }
        text += &self.reason;
        if self.count > 1 {
            text += &format!("  (x{})", self.count);
        }
        if self.stale {
            text += "  (changed, needs a restart)";
        }
        text
    }
}

pub const MOST: usize = 100;

/// Newest first. A repeat is counted and comes to the front.
#[derive(Default)]
pub struct List(pub Vec<Fault>);

impl List {
    pub fn add(&mut self, kind: Kind, file: &str, line: u32, reason: &str) {
        let same = self.0.iter().position(|f| f.kind == kind && f.file == file && f.line == line && f.reason == reason);
        let mut fault = match same {
            Some(at) => self.0.remove(at),
            None => Fault { kind, file: file.into(), line, reason: reason.into(), count: 0, stale: false },
        };
        fault.count = fault.count.saturating_add(1);
        fault.stale = false;
        self.0.insert(0, fault);
        self.0.truncate(MOST);
    }
}

static LIST: Mutex<List> = Mutex::new(List(Vec::new()));

/// Was the game started with `-debug`?
pub fn debug() -> bool {
    static DEBUG: OnceLock<bool> = OnceLock::new();
    *DEBUG.get_or_init(|| std::env::args().any(|word| matches!(word.as_str(), "-debug" | "--debug")))
}

pub fn add(kind: Kind, file: &str, line: u32, reason: &str) {
    if debug()
        && let Ok(mut list) = LIST.lock()
    {
        list.add(kind, file, line, reason);
    }
}

pub fn note(text: &str) {
    add(Kind::Note, "", 0, text);
}

/// Drops what is known about files whose name starts so, before they are read again.
pub fn forget(start: &str) {
    if let Ok(mut list) = LIST.lock() {
        list.0.retain(|f| f.file.is_empty() || !f.file.starts_with(start));
    }
}

/// What the game said of this file stays. Only the game reading it again can take it back.
fn mark(file: &str) {
    if let Ok(mut list) = LIST.lock() {
        list.0.iter_mut().filter(|f| f.kind == Kind::Game && f.file == file).for_each(|f| f.stale = true);
    }
}

/// Says a note anew, at its place.
fn renote(old: &str, new: &str) {
    if let Ok(mut list) = LIST.lock() {
        list.0.iter_mut().filter(|f| f.kind == Kind::Note && f.reason == old).for_each(|f| f.reason = new.into());
    }
}

pub fn all() -> Vec<Fault> {
    LIST.lock().map(|list| list.0.clone()).unwrap_or_default()
}

/// Takes the line out of our own messages: `line 4: reason`, `line 4, reason` or
/// `common/lua/a.lua:4: reason`.
pub fn split(why: &str) -> (Option<&str>, u32, &str) {
    if let Some(at) = why.find("line ")
        && at <= 200
    {
        let rest = &why[at + 5..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if let Ok(line) = rest[..digits].parse() {
            return (None, line, rest[digits..].trim_start_matches([':', ',', ' ']));
        }
    }
    if let Some(at) = why.find(".lua:") {
        let start = why[..at].rfind([' ', '"', '\'', '[']).map_or(0, |n| n + 1);
        let rest = &why[at + 5..];
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        if let Ok(line) = rest[..digits].parse() {
            return (Some(&why[start..at + 4]), line, rest[digits..].trim_start_matches([':', ' ']));
        }
    }
    (None, 0, why)
}

/// The first line at which a reader without line numbers says `why`.
pub fn line_of<E: PartialEq>(text: &str, why: &E, mut read: impl FnMut(&str) -> Result<(), E>) -> u32 {
    let ends: Vec<usize> = text.match_indices('\n').map(|(at, _)| at + 1).chain([text.len()]).collect();
    if ends.len() > 3000 {
        return 0;
    }
    ends.iter().position(|&end| read(&text[..end]).err().as_ref() == Some(why)).map_or(0, |n| n as u32 + 1)
}

/// The file and line that a line of the game's `error.log` names, and its reason. `None` when it
/// names no file.
pub fn game_line(line: &str) -> Option<(String, u32, String)> {
    // `[12:00:00][reader.cpp:12]: reason`
    let message = line.split_once("]: ").map_or(line, |(_, rest)| rest).trim();
    let at = message.find("file: ").or_else(|| message.find("File: "))?;
    let after = &message[at + 6..];
    let quoted = after.starts_with('"');
    let after = after.trim_start_matches('"');
    let end = if quoted {
        after.find('"')
    } else {
        [" line:", " near line:", "\"", " : ", ", "].iter().filter_map(|mark| after.find(mark)).min()
    }
    .unwrap_or(after.len());
    let file = after[..end].trim().trim_end_matches(['.', ':']).replace('\\', "/");
    if !file.contains('.') {
        return None;
    }
    let number = |mark: &str| -> Option<u32> {
        let rest = &message[message.rfind(mark)? + mark.len()..];
        rest.trim_start().split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()
    };
    let at_line = number("line: ").or_else(|| number("line ")).unwrap_or(0);
    // The reason is what stands before the file, or after it when nothing does.
    let strip = |text: &str| {
        let mut text = text.trim().trim_end_matches([',', ':', ' ']).trim_end_matches(" in").trim();
        text = text.strip_prefix("Error:").unwrap_or(text).trim();
        text.trim_matches('"').trim_end_matches([',', ':', ' ']).to_owned()
    };
    let mut reason = strip(&message[..at]);
    if reason.is_empty() {
        reason = strip(after[end..].trim_start_matches(['"', ',', ':', ' ']));
    }
    if reason.is_empty() {
        reason = strip(message);
    }
    Some((file, at_line, reason))
}

// What is watched.

#[derive(Default)]
struct Watch {
    folders: Vec<PathBuf>,
    /// The game's `logs/error.log` and how far it is read.
    log: Option<PathBuf>,
    read: u64,
    half: Vec<u8>,
    stamps: BTreeMap<PathBuf, SystemTime>,
    /// The files that the game's faults name, as they were when it named them.
    named: BTreeMap<String, Option<SystemTime>>,
    next: Option<Instant>,
    /// Databases the game just read. Its lines about them may still come.
    reloads: Vec<Reloaded>,
}

/// How long after a reload a line of the log still counts for it.
const LATE: std::time::Duration = std::time::Duration::from_secs(5);

/// The words of the note from the database's name, the seconds and the number of faults.
pub type Say = fn(&str, f32, usize) -> String;

struct Reloaded {
    /// Its folder, with the closing slash.
    folder: String,
    name: &'static str,
    seconds: f32,
    faults: usize,
    until: Instant,
    say: Say,
}

static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

fn hse_files(folders: &[PathBuf]) -> BTreeMap<PathBuf, SystemTime> {
    let mut found = BTreeMap::new();
    for folder in folders {
        for folder in [folder.join("hse"), folder.join("hse").join("insertions")] {
            for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
                if entry.path().extension().is_some_and(|end| end.eq_ignore_ascii_case("txt"))
                    && let Ok(changed) = entry.metadata().and_then(|data| data.modified())
                {
                    found.insert(entry.path(), changed);
                }
            }
        }
    }
    found
}

/// `my_mod/hse/camera.txt`
pub fn name(folders: &[PathBuf], file: &Path) -> String {
    let inside = folders.iter().find_map(|folder| {
        let rest = file.strip_prefix(folder).ok()?;
        Some(Path::new(folder.file_name()?).join(rest))
    });
    inside.as_deref().unwrap_or(file).to_string_lossy().replace('\\', "/")
}

/// Every fault that the extender's readers find in one of our files.
fn check(file: &Path, name: &str) -> Vec<(u32, String)> {
    let Ok(text) = std::fs::read_to_string(file) else { return vec![(0, "the file cannot be read as UTF-8 text".into())] };
    let text = text.trim_start_matches('\u{feff}');
    let one = |why: String| {
        let (_, line, reason) = split(&why);
        (line, reason.to_owned())
    };
    let inserted = file.parent().and_then(Path::file_name).is_some_and(|folder| folder.eq_ignore_ascii_case("insertions"));
    if inserted {
        return crate::insertions::parse(text, name).err().map(one).into_iter().collect();
    }
    match file.file_name().and_then(|n| n.to_str()).map(str::to_ascii_lowercase).as_deref() {
        #[cfg(feature = "general")]
        Some("water.txt") => crate::water::parse(text).err().map(one).into_iter().collect(),
        #[cfg(feature = "general")]
        Some(crate::map_values::FILE) => crate::map_values::parse(text).err().map(one).into_iter().collect(),
        #[cfg(feature = "general")]
        Some("land.txt") => match crate::land::Plan::parse([text]) {
            Ok(_) => Vec::new(),
            Err(why) => {
                let line = line_of(text, &why, |part| crate::land::Plan::parse([part]).map(drop));
                vec![(line, why.into())]
            }
        },
        #[cfg(feature = "camera")]
        Some(other) => crate::camera::check(other, text).into_iter().map(one).collect(),
        _ => Vec::new(),
    }
}

/// Reads one of our files again. `None` when the running game needs a restart for it, the reason
/// when the version before stays.
fn apply(folders: &[PathBuf], file: &Path) -> Option<Result<(), String>> {
    match file.file_name().and_then(|n| n.to_str()) {
        #[cfg(feature = "general")]
        Some(crate::map_values::FILE) => crate::map_values::reread(folders),
        #[cfg(feature = "camera")]
        Some(kind) => crate::camera::reread(kind, folders),
        _ => {
            let _ = folders;
            None
        }
    }
}

/// Looks at one of our files and says what it finds. Returns true when the file has no fault.
fn look_at(folders: &[PathBuf], file: &Path) -> bool {
    let name = name(folders, file);
    forget(&name);
    let found = check(file, &name);
    let kind = if name.contains("/insertions/") { Kind::Insertion } else { Kind::Extender };
    // Newest first: the first fault of the file is added last.
    for (line, reason) in found.iter().rev() {
        add(kind, &name, *line, reason);
    }
    found.is_empty()
}

/// The active mods, when the game has read its list. `user` is the folder of that list.
pub fn select(user: &Path, folders: &[PathBuf]) {
    if !debug() {
        return;
    }
    let stamps = hse_files(folders);
    for file in stamps.keys() {
        look_at(folders, file);
    }
    if let Ok(mut watch) = WATCH.lock() {
        let watch = watch.get_or_insert_default();
        watch.folders = folders.to_vec();
        watch.log = Some(user.join("logs").join("error.log"));
        watch.stamps = stamps;
    }
}

/// The new whole lines of the log since the last look.
fn new_lines(watch: &mut Watch) -> Vec<String> {
    const AT_ONCE: u64 = 1 << 20;
    let Some(mut file) = watch.log.as_ref().and_then(|path| std::fs::File::open(path).ok()) else { return Vec::new() };
    let length = file.metadata().map_or(0, |data| data.len());
    if length < watch.read {
        watch.read = 0;
        watch.half.clear();
    }
    if length == watch.read || file.seek(std::io::SeekFrom::Start(watch.read)).is_err() {
        return Vec::new();
    }
    let mut bytes = Vec::new();
    if file.take(AT_ONCE).read_to_end(&mut bytes).is_err() {
        return Vec::new();
    }
    watch.read += bytes.len() as u64;
    watch.half.append(&mut bytes);
    let Some(end) = watch.half.iter().rposition(|&byte| byte == b'\n') else { return Vec::new() };
    let whole: Vec<u8> = watch.half.drain(..=end).collect();
    String::from_utf8_lossy(&whole).lines().map(str::to_owned).collect()
}

/// When the file of the game that the last active mod has under this name was written.
fn changed(folders: &[PathBuf], file: &str) -> Option<SystemTime> {
    let path = folders.iter().rev().map(|folder| folder.join(file)).find(|path| path.is_file())?;
    path.metadata().ok()?.modified().ok()
}

/// A changed file keeps the game's faults and says that they are from before. Only a reload by the
/// game takes them back.
fn drop_old(watch: &mut Watch) {
    let folders = &watch.folders;
    watch.named.retain(|file, time| {
        let same = changed(folders, file) == *time;
        if !same {
            mark(file);
        }
        same
    });
}

/// The game's new messages about files of an active mod. Returns how many there were.
fn read_log(watch: &mut Watch) -> usize {
    let mut found = 0;
    for line in new_lines(watch) {
        if let Some((file, at, reason)) = game_line(&line)
            && watch.folders.iter().any(|folder| folder.join(&file).is_file())
        {
            add(Kind::Game, &file, at, &reason);
            let time = changed(&watch.folders, &file);
            let now = Instant::now();
            for late in watch.reloads.iter_mut().filter(|late| late.until > now && file.starts_with(&late.folder)) {
                let old = (late.say)(late.name, late.seconds, late.faults);
                late.faults += 1;
                renote(&old, &(late.say)(late.name, late.seconds, late.faults));
            }
            watch.named.insert(file, time);
            found += 1;
        }
    }
    found
}

fn forget_loaded(watch: &mut Watch, folder: &str) {
    if let Ok(mut list) = LIST.lock() {
        list.0.retain(|f| f.kind != Kind::Game || !f.file.starts_with(folder));
    }
    watch.named.retain(|file, _| !file.starts_with(folder));
    watch.reloads.retain(|late| late.folder != folder && late.until > Instant::now());
}

/// The game is about to read the database of this folder again.
pub fn reloading(folder: &str) {
    if let Ok(mut watch) = WATCH.lock()
        && let Some(watch) = watch.as_mut()
    {
        // What stands in the log already belongs to the version before.
        read_log(watch);
        forget_loaded(watch, &format!("{folder}/"));
    }
}

/// The game has read it. Says so at once. The number of faults grows while lines still arrive.
pub fn reloaded(folder: &str, name: &'static str, seconds: f32, say: Say) {
    let mut faults = 0;
    if let Ok(mut watch) = WATCH.lock()
        && let Some(watch) = watch.as_mut()
    {
        faults = read_log(watch);
        let until = Instant::now() + LATE;
        watch.reloads.push(Reloaded { folder: format!("{folder}/"), name, seconds, faults, until, say });
    }
    note(&say(name, seconds, faults));
}

/// Once a second, on the game's thread.
pub fn tick() {
    let Ok(mut watch) = WATCH.try_lock() else { return };
    let Some(watch) = watch.as_mut() else { return };
    if watch.next.is_some_and(|next| Instant::now() < next) {
        return;
    }
    watch.next = Some(Instant::now() + std::time::Duration::from_secs(1));
    drop_old(watch);
    read_log(watch);
    let stamps = hse_files(&watch.folders);
    if stamps == watch.stamps {
        return;
    }
    let old = std::mem::replace(&mut watch.stamps, stamps);
    let gone = old.keys().filter(|file| !watch.stamps.contains_key(*file));
    let changed = watch.stamps.iter().filter(|(file, time)| old.get(*file) != Some(*time)).map(|(file, _)| file);
    for file in changed.chain(gone) {
        let name = name(&watch.folders, file);
        if file.exists() && !look_at(&watch.folders, file) {
            note(&format!("{name}: has a fault, the version before stays"));
            continue;
        }
        forget(&name);
        match apply(&watch.folders, file) {
            Some(Ok(())) => note(&format!("{name}: read again")),
            Some(Err(why)) => {
                add(Kind::Extender, &name, 0, &why);
                note(&format!("{name}: has a fault, the version before stays"));
            }
            None => note(&format!("{name}: changed, needs a restart")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_line_of_the_game_gives_file_line_and_reason() {
        let read = |line| game_line(line).map(|(file, at, reason)| format!("{file}|{at}|{reason}"));
        assert_eq!(
            read(r#"[10:00:00][persistent.cpp:40]: Error: "Unexpected token: foo, near line: 3" in file: "common/decisions/a.txt" near line: 3"#),
            Some("common/decisions/a.txt|3|Unexpected token: foo, near line: 3".into())
        );
        assert_eq!(
            read("[10:00:00][trigger.cpp:9]: common/x: Invalid trigger 'no' file: events/b.txt line: 12"),
            Some("events/b.txt|12|common/x: Invalid trigger 'no'".into())
        );
        assert_eq!(read("[10:00:00][a.cpp:1]: nothing to see here"), None);
    }

    #[test]
    fn a_corrected_file_drops_the_games_faults() {
        let folder = std::env::temp_dir().join(format!("hse-faults-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("events")).unwrap();
        std::fs::write(folder.join("events/a.txt"), "x").unwrap();
        let log = folder.join("error.log");
        std::fs::write(&log, "[1][a:1]: bad thing file: events/a.txt line: 2\n[1][a:1]: other file: events/none.txt line: 1\n").unwrap();
        let mut watch = Watch { folders: vec![folder.clone()], log: Some(log), ..Watch::default() };
        // Without `-debug` the list takes nothing, the reading still counts.
        assert_eq!(read_log(&mut watch), 1);
        assert_eq!(read_log(&mut watch), 0);
        drop_old(&mut watch);
        assert_eq!(watch.named.len(), 1);
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(folder.join("events/a.txt"), "y").unwrap();
        drop_old(&mut watch);
        assert!(watch.named.is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    /// Into the list itself: `add` takes nothing without `-debug`.
    fn put(kind: Kind, file: &str, reason: &str) {
        LIST.lock().unwrap().add(kind, file, 0, reason);
    }

    fn listed(file: &str) -> Vec<Fault> {
        all().into_iter().filter(|fault| fault.file == file).collect()
    }

    fn mod_with(tag: &str, file: &str) -> (PathBuf, Watch) {
        let folder = std::env::temp_dir().join(format!("hse-faults-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
        std::fs::write(folder.join(file), "x").unwrap();
        let log = folder.join("error.log");
        std::fs::write(&log, "").unwrap();
        (folder.clone(), Watch { folders: vec![folder], log: Some(log), ..Watch::default() })
    }

    #[test]
    fn a_saved_file_the_game_did_not_read_again_stays_in_the_list() {
        let file = "common/technologies/stays.txt";
        let (folder, mut watch) = mod_with("stays", file);
        put(Kind::Game, file, "bad");
        watch.named.insert(file.into(), changed(&watch.folders, file));
        std::thread::sleep(std::time::Duration::from_millis(30));
        std::fs::write(folder.join(file), "y").unwrap();
        drop_old(&mut watch);
        assert_eq!(listed(file)[0].text(), format!("{file}  bad  (changed, needs a restart)"));
        // The reload of its database does take it back.
        forget_loaded(&mut watch, "common/technologies/");
        assert!(listed(file).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_line_that_comes_after_the_reload_is_counted() {
        let file = "common/ideas/late.txt";
        let (folder, mut watch) = mod_with("late", file);
        let say: Say = |name, _, faults| format!("{name} read, {faults}");
        put(Kind::Note, "", "late ideas read, 0");
        let until = Instant::now() + LATE;
        watch.reloads.push(Reloaded { folder: "common/ideas/".into(), name: "late ideas", seconds: 0.1, faults: 0, until, say });
        std::fs::write(watch.log.as_ref().unwrap(), format!("[1][a:1]: bad file: {file} line: 2\n")).unwrap();
        read_log(&mut watch);
        assert!(listed("").iter().any(|note| note.reason == "late ideas read, 1"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[cfg(feature = "scene")]
    #[test]
    fn a_reread_files_its_fault_under_the_mod_and_a_repair_clears_it() {
        let (folder, _) = mod_with("reread", "hse/scenes.txt");
        let folders = [folder.clone()];
        let mine = name(&folders, &folder.join("hse/scenes.txt"));
        for kind in ["scenes.txt", "guide_targets.txt", "guide_elements.txt"] {
            std::fs::write(folder.join("hse").join(kind), "nonsense").unwrap();
            let why = crate::camera::reread(kind, &folders).unwrap().unwrap_err();
            assert!(why.starts_with(&format!("{}: ", folder.file_name().unwrap().display())), "{why}");
            std::fs::write(folder.join("hse").join(kind), "").unwrap();
        }
        put(Kind::Extender, &mine, "old");
        std::fs::write(folder.join("hse/scenes.txt"), "").unwrap();
        assert_eq!(crate::camera::reread("scenes.txt", &folders), Some(Ok(())));
        assert!(listed(&mine).is_empty());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn repeats_are_counted_the_newest_leads_and_the_list_is_capped() {
        let mut list = List::default();
        list.add(Kind::Lua, "a.lua", 2, "x");
        list.add(Kind::Game, "b.txt", 3, "y");
        list.add(Kind::Lua, "a.lua", 2, "x");
        assert_eq!(list.0.len(), 2);
        assert_eq!(list.0[0].text(), "a.lua:2  x  (x2)");
        for line in 0..200 {
            list.add(Kind::Game, "c.txt", line, "z");
        }
        assert_eq!((list.0.len(), list.0[0].line), (MOST, 199));
    }

    #[test]
    fn our_messages_give_their_line() {
        assert_eq!(split("line 4: bad"), (None, 4, "bad"));
        assert_eq!(split("insertions 1 m/a.txt, line 7: bad"), (None, 7, "bad"));
        assert_eq!(split("common/lua/a.lua:9: oops"), (Some("common/lua/a.lua"), 9, "oops"));
        assert_eq!(split("plain"), (None, 0, "plain"));
        let read = |text: &str| if text.contains("bad") { Err("no") } else { Ok(()) };
        assert_eq!(line_of("a\nb\nbad\nc\n", &"no", read), 3);
    }
}
