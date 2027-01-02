//! Shader insertions that call a function of a newer extender.
//!
//! One unknown function stops the whole shader: the game then draws no ground at all and says so only
//! in its own `error.log`. Such a mod's pieces for that file stay out and the log names the word.
//! A mod can also ask first: `#ifdef HSE_CURSOR_AVAILABLE`.
use super::Piece;

/// Every function of ours that a shader of the game can call. A test compares them with the sources.
const OURS: [&str; 4] =
    ["hseChannelAt", "hseLampAmount", "hseLampRestore", "hseLampScene"];
/// What a shader can ask for with `#ifdef`.
const SIGNS: [&str; 4] =
    ["HSE_BYTE_EPSILON", "HSE_CURSOR_AVAILABLE", "HSE_MASK_TEXEL", "HSE_ZOOM_AVAILABLE"];

fn words(line: &str) -> impl Iterator<Item = (&str, bool)> {
    let code = line.split("//").next().unwrap_or_default();
    let mut rest = code;
    std::iter::from_fn(move || {
        let from = rest.find(|c: char| c.is_ascii_alphabetic() || c == '_')?;
        let text = &rest[from..];
        let end = text.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(text.len());
        rest = &text[end..];
        Some((&text[..end], rest.trim_start().starts_with('(')))
    })
}

/// `hseName(`. Names such as `hse_my_mod` belong to the mods.
fn called(line: &str) -> impl Iterator<Item = &str> {
    words(line)
        .filter(|(word, call)| *call && word.strip_prefix("hse").is_some_and(|end| end.starts_with(|c: char| c.is_ascii_uppercase())))
        .map(|(word, _)| word)
}

fn declares(line: &str, name: &str) -> bool {
    let mut before = "";
    words(line).any(|(word, _)| {
        let found = word == name && (before == "define" || before == "void" || ["float", "int", "uint", "bool", "half"].iter().any(|kind| before.starts_with(kind)));
        before = word;
        found
    })
}

/// The first function that neither the extender, the file nor any piece knows.
fn unknown<'a>(piece: &'a Piece, all: &[Piece], content: &str) -> Option<&'a str> {
    // One entry for each open `#if`: whether the lines under it count.
    let mut open: Vec<bool> = Vec::new();
    for line in &piece.lines {
        let text = line.trim_start();
        if let Some(sign) = text.strip_prefix("#ifdef") {
            let sign = sign.trim();
            open.push(!sign.starts_with("HSE_") || sign.starts_with("HSE_VALUE_") || SIGNS.contains(&sign));
        } else if text.starts_with("#if") {
            open.push(true);
        } else if text.starts_with("#else") || text.starts_with("#elif") {
            if let Some(last) = open.last_mut() {
                *last = true;
            }
        } else if text.starts_with("#endif") {
            open.pop();
        } else if open.iter().all(|counts| *counts)
            && let Some(name) = called(line).find(|name| {
                !OURS.contains(name)
                    && !content.lines().any(|line| declares(line, name))
                    && !all.iter().flat_map(|piece| &piece.lines).any(|line| declares(line, name))
            })
        {
            return Some(name);
        }
    }
    None
}

/// For the pieces `here` of one file: the function that keeps the mod's pieces out.
pub(super) fn held_back<'a>(path: &str, content: &[u8], all: &'a [Piece], here: &[usize]) -> Vec<Option<&'a str>> {
    if !path.ends_with(".shader") && !path.ends_with(".fxh") {
        return vec![None; here.len()];
    }
    let content = String::from_utf8_lossy(content);
    let found: Vec<_> = here.iter().map(|&at| unknown(&all[at], all, &content)).collect();
    here.iter()
        .map(|&at| here.iter().zip(&found).find_map(|(&other, name)| name.filter(|_| all[other].owner() == all[at].owner())))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(text: &str, content: &str) -> Vec<Option<String>> {
        let all = super::super::parse(text, "1 my_mod/a.txt").unwrap();
        let here: Vec<usize> = (0..all.len()).collect();
        held_back("c:\\gfx\\fx\\pdxmap.shader", content.as_bytes(), &all, &here).into_iter().map(|name| name.map(str::to_owned)).collect()
    }

    const PIECE: &str = "file gfx/FX/pdxmap.shader\nfind\nold\nafter\n";

    #[test]
    fn a_function_of_a_newer_extender_keeps_the_mod_out_of_this_file() {
        let bad = format!("{PIECE}x = hseFromTheFuture( uv );\nend\n");
        assert_eq!(look(&bad, "old"), [Some("hseFromTheFuture".to_owned())]);
        let asked = format!("{PIECE}#ifdef HSE_MASK_TEXEL\nx = hseFromTheFuture( uv );\n#endif\nend\n");
        assert_eq!(look(&asked, "old"), [Some("hseFromTheFuture".to_owned())]);
        for good in [
            "x = hseLampScene( g, uv ); // hseFromTheFuture( uv )",
            "x = hse_my_mod( uv ) + hseFromTheFuture;",
            "#ifdef HSE_FUTURE_AVAILABLE\nx = hseFromTheFuture( uv );\n#endif",
            "float2 hseFromTheFuture( float2 uv ) { return uv; }\nx = hseFromTheFuture( uv );",
        ] {
            assert_eq!(look(&format!("{PIECE}{good}\nend\n"), "old"), [None], "{good}");
        }
        assert_eq!(look(&bad, "float2 hseFromTheFuture( float2 uv )"), [None]);
    }

    #[test]
    fn the_list_of_our_functions_is_complete() {
        let mut found = std::collections::BTreeSet::new();
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().flatten().map(|file| file.path()) {
            if file.ends_with("insertions_names.rs") || file.to_string_lossy().contains("_tests") || file.is_dir() {
                continue;
            }
            for line in std::fs::read_to_string(&file).unwrap().lines() {
                found.extend(called(line).filter(|name| line.trim_start().starts_with("float") && declares(line, name)).map(str::to_owned));
                for sign in line.split("#define ").skip(1).filter_map(|rest| rest.split([' ', '\\', '"']).next()) {
                    assert!(!sign.starts_with("HSE_") || sign.starts_with("HSE_VALUE_") || SIGNS.contains(&sign), "{sign} is missing in SIGNS");
                }
            }
        }
        assert_eq!(found.iter().map(String::as_str).collect::<Vec<_>>(), OURS);
    }
}
