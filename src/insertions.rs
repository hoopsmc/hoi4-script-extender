//! Changes in files of the game without replacing them. A mod ships `hse/insertions/<any name>.txt`.
//! While the game reads the file, whichever mod it comes from, the pieces of all active mods are put
//! in, in the order of the mods. So two mods can change the same window. A piece that does not find
//! its place is left out and named in the log. A syntax error skips the whole insertion file.
//!
//! ```text
//! file interface/alerts.gui
//! in name = "global_alerticon_window"
//! find
//! 	spriteType = "GFX_global_alert_icons"
//! replace
//! 	spriteType = "GFX_global_alert_icons_no_backgrounds"
//! end
//! ```
//!
//! A line `optional` before it says that another mod may have made the same change already.
//! `together` after `file` puts all pieces of this file in or none, as a shader needs it.
//! Part names are shared across mods. Use a prefix as in `part signal_alerts`. If a piece is lost,
//! the trigger `hse_missing_signal_alerts`, which the mod ships with "no", says yes.
//! `in` is optional and can come several times: each one is a line to go to first. In place of
//! `replace` stand `before` and `after`, which keep what was found. `append` with its lines goes to
//! the end of the file and needs no `find`.
//!
//! In interface files it is better to name the element than to quote lines, see `elements.rs`:
//!
//! ```text
//! file interface/alerts.gui
//! of global_alerticon_window
//! of red_alert_glow
//! move 4 3
//! of global_alerticon_window
//! of red_alert_glow
//! set scale = 0.8
//! of global_alerticon_window
//! add
//! 	iconType = {
//! 		name = "signal_stack"
//! 		spriteType = "GFX_global_alert_stack"
//! 		position = { x = -3 y = -2 }
//! 		alwaystransparent = yes
//! 	}
//! end
//! ```
//!
//! Repeat the `of` lines for each change. They lead from an element to one inside it.
//! Use the key for an unnamed last step such as `background = { ... }`.
//! If an element is absent, `set` and `move` skip it. Only `add` counts it as missing. `add` puts
//! nothing in twice: a group with conflicting or partly repeated names is left out. A line that is
//! exactly the same comes first. If there is none, spaces do not count, because mods format the game's
//! files anew.

use crate::build_table::Build;
use crate::{elements, log};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

#[path = "insertions_names.rs"]
mod names;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Replace,
    Before,
    After,
    Append,
    /// These three belong to the element that `within` names.
    Set(String, String),
    Move(i32, i32),
    Add,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    /// Lower case with backslashes, begins with one.
    pub file: String,
    pub within: Vec<String>,
    pub find: Vec<String>,
    pub kind: Kind,
    pub lines: Vec<String>,
    /// Another mod may have made this same change already.
    pub optional: bool,
    /// All pieces of this mod for this file or none.
    pub together: bool,
    pub part: String,
    /// Known once the game has read the file.
    pub lost: Option<bool>,
    /// Where it stands, for the log.
    pub place: String,
}

impl Piece {
    fn owner(&self) -> &str {
        self.place.split('/').next().unwrap_or_default()
    }
}

static ON: AtomicBool = AtomicBool::new(false);
static PIECES: Mutex<Vec<Piece>> = Mutex::new(Vec::new());
static MODS: Mutex<Vec<(PathBuf, Vec<String>)>> = Mutex::new(Vec::new());

/// # Safety
/// None needed, as for every module: it changes no code of the game.
pub unsafe fn install(_: usize, _: &Build) -> Result<(), String> {
    ON.store(true, Ordering::SeqCst);
    Ok(())
}

/// # Safety
/// As [`install`].
pub unsafe fn uninstall() {
    ON.store(false, Ordering::SeqCst);
}

/// Only relative game data paths. Exclude Windows device names, streams and the extender's triggers.
fn target(path: &str) -> bool {
    let Some((root, _)) = path.split_once('\\') else { return false };
    let Some((_, ext)) = path.rsplit_once('.') else { return false };
    matches!(root, "common" | "events" | "history" | "interface" | "gfx" | "localisation" |
        "map" | "music" | "sound" | "tutorial" | "portraits" | "script" | "country_metadata")
        && matches!(ext, "txt" | "gui" | "gfx" | "asset" | "fx" | "fxh" | "shader" | "yml" |
            "csv" | "lua" | "sfx" | "music" | "font" | "settings")
        && !path.starts_with("common\\scripted_triggers\\hse_")
        && path.split('\\').all(|part| {
            let stem = part.split('.').next().unwrap_or("").trim_end();
            !stem.is_empty() && !part.ends_with([' ', '.'])
                && !part.contains([':', '*', '?', '"', '<', '>', '|']) && !part.contains(char::is_control)
                && !matches!(stem, "con" | "prn" | "aux" | "nul")
                && !["com", "lpt"].iter().any(|prefix| stem.strip_prefix(prefix).is_some_and(|n|
                    n.chars().count() == 1 && n.chars().all(char::is_numeric)))
        })
}

/// Reads the pieces of one file. `Err` names the line that is wrong.
pub fn parse(text: &str, name: &str) -> Result<Vec<Piece>, String> {
    let mut pieces = Vec::new();
    let mut file = String::new();
    let mut within = Vec::new();
    let mut named = false;
    let mut find = Vec::new();
    let mut optional = false;
    let mut together = false;
    let mut part = String::new();
    let mut lines = text.trim_start_matches('\u{feff}').lines().enumerate();
    while let Some((number, line)) = lines.next() {
        let wrong = |what: &str| format!("{name} line {}: {what}", number + 1);
        let line = line.trim();
        let (word, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let kind = match word {
            "" => continue,
            _ if word.starts_with('#') => continue,
            "file" => {
                let path = rest.trim().replace('/', "\\").to_ascii_lowercase();
                if !target(&path) {
                    return Err(wrong("expected a relative game data file"));
                }
                file = format!("\\{path}");
                within.clear();
                named = false;
                together = false;
                continue;
            }
            "in" | "of" if !within.is_empty() && named != (word == "of") => {
                return Err(wrong("in and of do not go together"));
            }
            "in" | "of" => {
                named = word == "of";
                let rest = rest.trim();
                let step = if named { rest.trim_matches('"') } else { rest };
                if step.is_empty() {
                    return Err(wrong("empty search step"));
                }
                within.push(step.to_owned());
                continue;
            }
            "optional" => {
                optional = true;
                continue;
            }
            "together" => {
                together = true;
                continue;
            }
            "part" => {
                part = rest.trim().to_ascii_lowercase();
                continue;
            }
            "set" | "move" | "add" if !named || within.is_empty() => {
                return Err(wrong("no element named before, with of"));
            }
            "find" | "append" if named && !within.is_empty() => {
                return Err(wrong("after of comes set, move or add"));
            }
            "find" => None,
            "append" => Some(Kind::Append),
            "add" => Some(Kind::Add),
            "set" => {
                let (key, value) = rest.split_once('=').ok_or_else(|| wrong("expected set key = value"))?;
                if key.trim().is_empty() || value.trim().is_empty() {
                    return Err(wrong("expected set key = value"));
                }
                Some(Kind::Set(key.trim().to_owned(), value.trim().to_owned()))
            }
            "move" => {
                let mut by = rest.split_whitespace();
                let (Some(x), Some(y), None) = (by.next().and_then(|n| n.parse().ok()),
                    by.next().and_then(|n| n.parse().ok()), by.next())
                else { return Err(wrong("expected move and two whole numbers")) };
                Some(Kind::Move(x, y))
            }
            _ => return Err(wrong("expected file, in, of, find, append, set, move or add")),
        };
        if file.is_empty() {
            return Err(wrong("no file named before"));
        }
        let mut kind = kind;
        let mut new = Vec::new();
        let one_line = matches!(kind, Some(Kind::Set(..) | Kind::Move(..)));
        while !one_line {
            let Some((_, line)) = lines.next() else { return Err(wrong("no end")) };
            match (line.trim(), &kind) {
                ("end", Some(_)) => break,
                ("end", None) => return Err(wrong("no replace, before or after")),
                ("replace", None) => kind = Some(Kind::Replace),
                ("before", None) => kind = Some(Kind::Before),
                ("after", None) => kind = Some(Kind::After),
                (_, None) => find.push(line.trim().to_owned()),
                (_, Some(_)) => new.push(line.to_owned()),
            }
        }
        let kind = kind.unwrap_or(Kind::Append);
        if matches!(kind, Kind::Replace | Kind::Before | Kind::After) && find.iter().all(String::is_empty) {
            return Err(wrong("nothing to find"));
        }
        pieces.push(Piece {
            file: file.clone(),
            within: std::mem::take(&mut within),
            find: std::mem::take(&mut find),
            kind,
            lines: new,
            optional: std::mem::take(&mut optional),
            together,
            part: part.clone(),
            lost: None,
            place: format!("{name} line {}", number + 1),
        });
    }
    Ok(pieces)
}

/// The first line of the place that a piece looks for. Not `exact`: spaces do not count.
fn place(content: &[Vec<u8>], piece: &Piece, exact: bool) -> Option<usize> {
    let same = |line: &[u8], wanted: &str| {
        let bare = |byte: &&u8| !byte.is_ascii_whitespace();
        let (line, wanted) = (line.trim_ascii(), wanted.trim().as_bytes());
        line == wanted || !exact && line.iter().filter(bare).eq(wanted.iter().filter(bare))
    };
    let mut from = 0;
    for step in &piece.within {
        from += content[from..].iter().position(|line| same(line, step))? + 1;
    }
    let found = content[from..].windows(piece.find.len()).position(|part| {
        part.iter().zip(&piece.find).all(|(line, wanted)| same(line, wanted))
    });
    found.map(|at| from + at)
}

/// Puts one piece into the lines of a file. False when its place is not there.
pub fn apply(content: &mut Vec<Vec<u8>>, piece: &Piece) -> bool {
    let whole = || content.join(&b'\n');
    let changed = match &piece.kind {
        Kind::Set(key, value) => Some(elements::set(&whole(), &piece.within, key, value)),
        Kind::Move(x, y) => Some(elements::shift(&whole(), &piece.within, (*x, *y))),
        Kind::Add => Some(elements::add(&whole(), &piece.within, &piece.lines)),
        _ => None,
    };
    if let Some(changed) = changed {
        let Some(changed) = changed else { return false };
        *content = changed.split(|&byte| byte == b'\n').map(<[u8]>::to_vec).collect();
        return true;
    }
    let new = piece.lines.iter().map(|line| line.as_bytes().to_vec());
    if piece.kind == Kind::Append {
        content.extend(new);
        return true;
    }
    // The very line first: two places of a file can differ only in their spaces.
    let Some(at) = place(content, piece, true).or_else(|| place(content, piece, false)) else {
        return false;
    };
    let length = piece.find.len();
    match piece.kind {
        Kind::Before => drop(content.splice(at..at, new)),
        Kind::After => drop(content.splice(at + length..at + length, new)),
        _ => drop(content.splice(at..at + length, new)),
    }
    true
}

/// The value of `key = "value"` in a `.mod` file, for every line that has it.
fn values<'a>(descriptor: &'a str, key: &'a str) -> impl Iterator<Item = &'a str> {
    descriptor.lines().filter_map(move |line| {
        let (name, value) = line.split_once('=')?;
        (name.trim() == key).then(|| value.trim().trim_matches('"'))
    })
}

/// The names in `dependencies = { "..." }`.
fn dependencies(descriptor: &str) -> Vec<&str> {
    let Some((_, rest)) = descriptor.split_once("dependencies") else { return Vec::new() };
    let inside = rest.split_once('{').and_then(|(_, rest)| rest.split_once('}'));
    inside.map_or_else(Vec::new, |(names, _)| names.split('"').skip(1).step_by(2).collect())
}

/// The order in which the game loads mods: by the name of the `.mod` file, whatever the launcher's list
/// says, and a mod after those that it names as dependencies. `mods` holds file names with contents.
pub fn game_order(mut mods: Vec<(String, String)>) -> Vec<(String, String)> {
    mods.sort_by_key(|(file, _)| file.to_ascii_lowercase());
    let mut sorted: Vec<(String, String)> = Vec::new();
    while !mods.is_empty() {
        let free = mods.iter().position(|(_, text)| {
            let names = dependencies(text);
            !mods.iter().any(|(_, other)| {
                other != text && values(other, "name").any(|name| names.contains(&name))
            })
        });
        // Two mods that name each other: the first one goes on.
        sorted.push(mods.remove(free.unwrap_or(0)));
    }
    sorted
}

/// The active mods in the game's order: folder and the folders of the game it switches off. `list` is
/// the game's `dlc_load.json`.
fn active_mods(list: &Path) -> Option<Vec<(PathBuf, Vec<String>)>> {
    let user = list.parent()?;
    let text = std::fs::read_to_string(list).ok()?;
    let mods = text.split_once("\"enabled_mods\"")?.1.split_once('[')?.1.split_once(']')?.0;
    let mods = mods.split('"').skip(1).step_by(2).filter_map(|name| {
        let text = std::fs::read(user.join(name)).ok()?;
        let text = String::from_utf8_lossy(&text).trim_start_matches('\u{feff}').to_owned();
        Some((name.to_owned(), text))
    });
    let folders = game_order(mods.collect()).into_iter().filter_map(|(_, text)| {
        let folder = user.join(values(&text, "path").next()?);
        let off = values(&text, "replace_path").map(|path| path.replace('/', "\\").to_ascii_lowercase());
        Some((folder, off.collect()))
    });
    Some(folders.collect())
}

/// Reads the pieces of one mod, once.
fn read_mod(folder: &Path, off: &[String]) {
    let index = {
        let Ok(mut mods) = MODS.lock() else { return };
        if mods.iter().any(|(known, _)| known == folder) {
            return;
        }
        mods.push((folder.to_owned(), off.to_owned()));
        mods.len()
    };
    let Ok(entries) = std::fs::read_dir(folder.join("hse").join("insertions")) else { return };
    let mut files: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    files.retain(|file| file.extension().is_some_and(|end| end.eq_ignore_ascii_case("txt")));
    files.sort();
    for file in files {
        let mod_name = folder.file_name().unwrap_or_default().to_string_lossy();
        let name = format!("{index} {mod_name}/{}", file.file_name().unwrap_or_default().to_string_lossy());
        let text = std::fs::read(&file).unwrap_or_default();
        match parse(&String::from_utf8_lossy(&text), &name) {
            Ok(new) => {
                log::line(&format!("insertions: {} pieces of {name}", new.len()));
                if let Ok(mut pieces) = PIECES.lock() {
                    pieces.extend(new);
                }
            }
            Err(reason) => log::line(&format!("insertions: left out, {reason}")),
        }
    }
}

/// Called for each file that the game opens, with its path in lower case.
pub fn look(path: &str) {
    if ON.load(Ordering::SeqCst)
        && path.ends_with("\\dlc_load.json")
        && let Some(mods) = active_mods(Path::new(path))
    {
        mods.iter().for_each(|(folder, off)| read_mod(folder, off));
        let folders: Vec<PathBuf> = mods.into_iter().map(|(folder, _)| folder).collect();
        if let Some(user) = Path::new(path).parent() {
            crate::faults::select(user, &folders);
        }
        #[cfg(feature = "general")]
        crate::water::select(&folders);
        #[cfg(feature = "general")]
        crate::map_values::select(&folders);
        if crate::stubs::pictures_only() {
            return;
        }
        #[cfg(feature = "camera")]
        crate::camera::select(&folders);
        #[cfg(feature = "campaign-memory")]
        crate::campaign_memory::select(&folders);
        #[cfg(feature = "lua")]
        crate::lua_game::select(&folders);
        #[cfg(feature = "general")]
        if let Ok(exe) = std::env::current_exe()
            && let Some(game) = exe.parent()
        {
            crate::land::select(game, &folders);
        }
        if let Some(user) = Path::new(path).parent() {
            crate::native::start(user, &folders);
        }
    }
}

/// The same suffix may occur in another application's data or under a different game folder.
/// Only inspect roots after a suffix match, since this runs on every file opened by the game.
fn matches_file(path: &str, piece: &Piece) -> bool {
    // A visual launch excludes scripts, including any new target added in the future.
    if crate::stubs::pictures_only()
        && !["\\interface\\", "\\gfx\\", "\\localisation\\"].iter().any(|f| piece.file.starts_with(f))
    {
        return false;
    }
    if !path.ends_with(&piece.file) && path != &piece.file[1..] {
        return false;
    }
    let Ok(opened) = std::path::absolute(path) else { return false };
    let normal = |p: &Path| p.to_string_lossy().trim_start_matches(r"\\?\").replace('/', "\\").to_ascii_lowercase();
    let opened = normal(&opened);
    let Some(root) = opened.strip_suffix(&piece.file) else { return false };
    let same = |p: &Path| std::path::absolute(p).is_ok_and(|p| normal(&p).trim_end_matches('\\') == root);
    std::env::current_exe().is_ok_and(|exe| exe.parent().is_some_and(same))
        || MODS.lock().is_ok_and(|mods| mods.iter().any(|(folder, _)| same(folder)))
}

/// Is there a piece for this file?
pub fn wanted(path: &str) -> bool {
    ON.load(Ordering::SeqCst)
        && PIECES.lock().is_ok_and(|all| all.iter().any(|piece| matches_file(path, piece)))
}

/// Reading the original or preparing its replacement failed. The game saw none of the pieces.
pub(crate) fn undelivered(path: &str) {
    if let Ok(mut all) = PIECES.lock() {
        for piece in all.iter_mut().filter(|piece| matches_file(path, piece)) {
            piece.lost = Some(true);
            log::line(&format!("insertions: {} could not be delivered in {path}", piece.place));
        }
    }
}

/// A value or a place for an element that this file does not have: nothing to change, nothing is lost.
fn nothing_there(lines: &[Vec<u8>], piece: &Piece) -> bool {
    matches!(piece.kind, Kind::Set(..) | Kind::Move(..))
        && !elements::exists(&lines.join(&b'\n'), &piece.within)
}

/// Record the original lines claimed by a mod. Searching again after another mod has replaced
/// those lines could silently change a different window with the same text.
fn span(original: &[Vec<u8>], piece: &Piece) -> Option<std::ops::Range<usize>> {
    if piece.find.is_empty() {
        return None;
    }
    let at = place(original, piece, true).or_else(|| place(original, piece, false))?;
    Some(at..at + piece.find.len())
}

fn property(kind: &Kind) -> Option<&str> {
    match kind {
        Kind::Set(key, _) => Some(key),
        Kind::Move(..) => Some("position"),
        _ => None,
    }
}

fn put_one(
    lines: &mut Vec<Vec<u8>>,
    original: &[Vec<u8>],
    before: &[Vec<u8>],
    piece: &Piece,
    earlier: &[(&Piece, Option<std::ops::Range<usize>>)],
) -> bool {
    if !earlier.is_empty() && let Some(key) = property(&piece.kind) {
        let bytes = lines.join(&b'\n');
        for (other, _) in earlier.iter().rev() {
            if property(&other.kind).is_some_and(|k| key.eq_ignore_ascii_case(k))
                && elements::same_element(&bytes, &other.within, &piece.within)
            {
                return match (&piece.kind, &other.kind) {
                    (Kind::Set(_, value), Kind::Set(_, old)) => value == old,
                    (Kind::Move(..), Kind::Move(..)) => piece.kind == other.kind,
                    _ => false,
                };
            }
        }
        if earlier.iter().any(|(p, _)| p.kind == Kind::Replace)
            && elements::property(&original.join(&b'\n'), &piece.within, key)
                != elements::property(&before.join(&b'\n'), &piece.within, key)
        {
            return false;
        }
    }
    if let Some(range) = span(original, piece) {
        for (other, previous) in earlier {
            let Some(previous) = previous else { continue };
            if piece.optional && range == *previous && piece.kind == other.kind && piece.lines == other.lines {
                return true;
            }
            if other.kind == Kind::Replace && previous.start < range.end && range.start < previous.end {
                return false;
            }
        }
        if !earlier.is_empty() && piece.file.ends_with(".gui")
            && let Some(now) = span(lines, piece)
            && elements::parents(original, range.start) != elements::parents(lines, now.start)
        {
            return false;
        }
    }
    apply(lines, piece) || (nothing_there(lines, piece) && !elements::exists(&original.join(&b'\n'), &piece.within))
}

/// Puts the pieces for one file in. Returns its lines and, for each piece, whether something is lost.
pub fn put(content: &[u8], pieces: &[&Piece]) -> (Vec<Vec<u8>>, Vec<bool>) {
    let mut lines: Vec<Vec<u8>> = content.split(|&byte| byte == b'\n').map(<[u8]>::to_vec).collect();
    let original = lines.clone();
    let mut lost = vec![false; pieces.len()];
    let mut earlier = Vec::new();
    let mut from = 0;
    while from < pieces.len() {
        // The pieces of one mod follow each other.
        let same = pieces[from..].iter().take_while(|piece| piece.owner() == pieces[from].owner());
        let to = from + same.count();
        let before = lines.clone();
        for at in from..to {
            lost[at] = !put_one(&mut lines, &original, &before, pieces[at], &earlier);
        }
        if (from..to).any(|at| lost[at] && pieces[at].together) {
            lines.clone_from(&before);
            for at in from..to {
                lost[at] = pieces[at].together || !put_one(&mut lines, &original, &before, pieces[at], &earlier);
            }
        }
        for at in from..to {
            if !lost[at] && !nothing_there(&lines, pieces[at]) {
                earlier.push((pieces[at], span(&original, pieces[at])));
            }
        }
        from = to;
    }
    (lines, lost)
}

/// For the list of faults of `-debug`. `place` of a piece is `1 my_mod/a.txt, line 7`.
fn list_fault(piece: &Piece, why: &str, path: &str) {
    let place = piece.place.split_once(' ').map_or(piece.place.as_str(), |(_, rest)| rest);
    let line = crate::faults::split(&piece.place).1;
    let name = place.rsplit_once(" line ").map_or(place, |(name, _)| name);
    let name = name.replacen('/', "/hse/insertions/", 1);
    let why = why.replace(path, path.rsplit('\\').next().unwrap_or(path));
    crate::faults::add(crate::faults::Kind::Insertion, &name, line, &why);
}

/// The file with all pieces that found their place, or `None` when none did.
pub fn change(path: &str, content: &[u8]) -> Option<Vec<u8>> {
    let mut all = PIECES.lock().ok()?;
    let here: Vec<usize> = (0..all.len()).filter(|&at| matches_file(path, &all[at])).collect();
    let held: Vec<_> = names::held_back(path, content, &all, &here).into_iter().map(|name| name.map(str::to_owned)).collect();
    for (&at, name) in here.iter().zip(&held) {
        if let Some(name) = name {
            let why = format!("left out of {path}: this extender has no shader function {name}, a newer version may have it");
            log::line(&format!("insertions: {} {why}", all[at].place));
            list_fault(&all[at], &why, path);
            all[at].lost = Some(true);
        }
    }
    let here: Vec<usize> = here.into_iter().zip(held).filter(|(_, name)| name.is_none()).map(|(at, _)| at).collect();
    let (lines, lost) = put(content, &here.iter().map(|&at| &all[at]).collect::<Vec<_>>());
    for (&at, &lost) in here.iter().zip(&lost) {
        all[at].lost = Some(lost);
        if lost {
            let piece = &all[at];
            let target = match property(&piece.kind) {
                Some(key) => format!(" ({} / {key})", piece.within.join("/")),
                None => String::new(),
            };
            log::line(&format!("insertions: {}{target} conflicts or finds no place in {path}", piece.place));
            list_fault(piece, &format!("{}conflicts or finds no place in {path}", target.trim_start()), path);
        } else if nothing_there(&lines, &all[at]) {
            let (piece, name) = (&all[at], all[at].within.join("/"));
            log::line(&format!("insertions: {}: there is no {name} in {path}, nothing to change", piece.place));
        }
    }
    let done = lost.iter().filter(|&&lost| !lost).count();
    log::line(&format!("insertions: {done} pieces in {path}"));
    (done > 0).then(|| lines.join(&b'\n'))
}

/// The file that the game will read: of the last mod that has it, otherwise its own. A mod that
/// switches a folder off does so for the game and for every mod before it.
fn source(file: &str, mods: &[(PathBuf, Vec<String>)], game: &Path) -> Option<PathBuf> {
    let file = file.trim_start_matches('\\');
    let folder = file.rsplit_once('\\').map_or("", |(folder, _)| folder);
    for (path, off) in mods.iter().rev() {
        if path.join(file).is_file() {
            return Some(path.join(file));
        }
        if off.iter().any(|off| off == folder) {
            return None;
        }
    }
    Some(game.join(file)).filter(|path| path.is_file())
}

/// Is something of this part missing? A file that the game has read already is known. The others are
/// looked at now, because the game reads its triggers before some of them.
pub fn missing(part: &str, game: &Path) -> bool {
    let (Ok(all), Ok(mods)) = (PIECES.lock(), MODS.lock()) else { return false };
    all.iter().filter(|piece| piece.part == part).any(|piece| {
        piece.lost.unwrap_or_else(|| {
            let here: Vec<&Piece> = all.iter().filter(|other| other.file == piece.file).collect();
            let content = source(&piece.file, &mods, game).and_then(|path| std::fs::read(path).ok());
            let Some(content) = content else { return true };
            let (_, lost) = put(&content, &here);
            here.iter().zip(lost).any(|(other, lost)| lost && other.part == part)
        })
    })
}

/// The trigger `hse_missing_<part>` that gets a "yes", when this path is its stub file.
pub fn trigger_of(path: &str) -> Option<String> {
    let path = path.replace('/', "\\").to_ascii_lowercase();
    let name = path.rsplit_once("\\common\\scripted_triggers\\")?.1.strip_suffix(".txt")?;
    let part = name.strip_prefix("hse_missing_")?;
    let program = std::env::current_exe().ok()?;
    (ON.load(Ordering::SeqCst) && missing(part, program.parent()?)).then(|| name.to_owned())
}
