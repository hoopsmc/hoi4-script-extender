//! Optional local story choices. The script assigns numbers to a declared slot.
//! Commands, including reads, run only at a single-player campaign hour.
#[path = "story_store.rs"]
mod store;

use crate::build_table::Build;
use crate::events::{self, Who};
use crate::memory::read;
use crate::{flags, hour, log, moments, sha256, war_goals};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use store::Action;

pub const TRIGGER: &str = "hse_feature_campaign_memory";
static ON: AtomicBool = AtomicBool::new(false);
static PLAN: OnceLock<Option<Plan>> = OnceLock::new();
const LIMIT: u64 = 4096;

struct Slot {
    key: String,
    last: i16,
}

type Plan = BTreeMap<String, Slot>;

fn declare(plan: &mut Plan, folder: &Path, text: &str) -> Result<(), &'static str> {
    let mut lines = text
        .trim_start_matches('\u{feff}')
        .lines()
        .filter_map(|line| {
            let row = line.split('#').next()?.trim();
            (!row.is_empty()).then_some(row)
        });
    if lines.next() != Some("memory 1") {
        return Err("expected memory 1");
    }
    let before = plan.len();
    let owner = folder.as_os_str().as_encoded_bytes().to_ascii_lowercase();
    for row in lines {
        let mut words = row.split_ascii_whitespace();
        let (Some("slot"), Some(name), Some(last), None) =
            (words.next(), words.next(), words.next(), words.next())
        else {
            return Err("expected slot <name> <highest choice>");
        };
        if plan.len() >= 16
            || name.len() > 40
            || !name.as_bytes()[0].is_ascii_lowercase()
            || !name
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
            || plan.contains_key(name)
        {
            return Err("too many, duplicate or invalid memory slots");
        }
        let last = last
            .parse::<i16>()
            .ok()
            .filter(|n| *n > 0)
            .ok_or("expected a positive choice limit")?;
        let key = sha256(&[owner.as_slice(), &[0], name.as_bytes()].concat());
        plan.insert(name.to_owned(), Slot { key, last });
    }
    if before == plan.len() {
        return Err("empty memory file");
    }
    Ok(())
}

fn read_plan(folders: &[PathBuf]) -> Result<Plan, &'static str> {
    let mut plan = Plan::new();
    for folder in folders {
        let file = match std::fs::File::open(folder.join("hse/memory.txt")) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(_) => return Err("cannot read memory declaration"),
        };
        let mut text = String::new();
        file.take(LIMIT + 1)
            .read_to_string(&mut text)
            .map_err(|_| "invalid memory file")?;
        if text.len() as u64 > LIMIT {
            return Err("memory file exceeds 4 KiB");
        }
        let root = folder.canonicalize().map_err(|_| "unknown mod folder")?;
        declare(&mut plan, &root, &text)?;
    }
    Ok(plan)
}

pub fn select(folders: &[PathBuf]) {
    PLAN.get_or_init(|| match read_plan(folders) {
        Ok(plan) if !plan.is_empty() => {
            log::line(&format!("campaign memory: {} declared slots", plan.len()));
            Some(plan)
        }
        Ok(_) => None,
        Err(e) => {
            log::line(&format!("campaign memory stays off: {e}"));
            None
        }
    });
}

pub(crate) fn enabled() -> bool {
    ON.load(Ordering::SeqCst) && PLAN.get().is_some_and(Option::is_some)
}

fn command(name: &str, value: i16) -> Option<(&str, Action)> {
    if let Some(slot) = name.strip_prefix("hse_recall_") {
        Some((slot, Action::Recall))
    } else if let Some(slot) = name.strip_prefix("hse_remember_") {
        Some((slot, Action::Remember(value)))
    } else {
        Some((name.strip_prefix("hse_forget_")?, Action::Forget))
    }
}

// A contested slot has no winner, regardless of the order of the country list.
fn dispatch(root: &Path, slot: &Slot, name: &str, requests: &[(i32, Action)]) -> Option<String> {
    let &[(_, action)] = requests else {
        return None;
    };
    if let Action::Remember(value) = action
        && !(1..=slot.last).contains(&value)
    {
        return None;
    }
    let result = store::apply(root, &slot.key, action).ok()?;
    match (action, result) {
        (Action::Recall, Some(n)) if n <= slot.last => Some(format!("hse_on_recall_{name}_{n}")),
        (Action::Recall, None) => Some(format!("hse_on_recall_{name}_empty")),
        (Action::Remember(_), Some(_)) => Some(format!("hse_on_remember_{name}")),
        (Action::Forget, None) => Some(format!("hse_on_forget_{name}")),
        _ => None,
    }
}

unsafe fn after_hour(base: usize, build: &Build, single: bool) {
    if !single || !enabled() {
        return;
    }
    let Some((campaign, true)) = hour::campaign() else {
        return;
    };
    let Some(plan) = PLAN.get().and_then(Option::as_ref) else {
        return;
    };
    let Ok(layout) = moments::places(war_goals::BUILDS, build.sha256) else {
        return;
    };
    let Some(game) = read::<usize>(base + build.game_state).filter(|v| *v != 0) else {
        return;
    };
    let mut pending = BTreeMap::<&str, Vec<(i32, Action)>>::new();
    for country in moments::pointers(game + layout.country_list, game + layout.country_count) {
        let store = read::<usize>(country + layout.country_flags).unwrap_or(0);
        for f in flags::ours(base, build, store) {
            let Some((name, action)) = command(&f.name, f.value) else {
                continue;
            };
            let Some((name, _)) = plan.get_key_value(name) else {
                continue;
            };
            let Some(tag) = read::<i32>(country + layout.country_tag).filter(|n| *n > 0) else {
                continue;
            };
            unsafe { flags::clear(base, build, store, f.token) };
            pending.entry(name).or_default().push((tag, action));
        }
    }
    for (name, requests) in pending {
        if hour::campaign() != Some((campaign, true)) {
            return;
        }
        let message = log::folder()
            .and_then(|root| dispatch(&root, &plan[name], name, &requests))
            .unwrap_or_else(|| format!("hse_on_memory_{name}_unavailable"));
        for tag in requests.iter().map(|r| r.0).collect::<BTreeSet<_>>() {
            events::note_later(&message, &[Who::Country(tag)]);
        }
    }
}

/// # Safety
/// Called at startup on the verified single-player-capable build.
pub unsafe fn install(_: usize, build: &Build) -> Result<(), String> {
    moments::places(war_goals::BUILDS, build.sha256)?;
    if ON.swap(true, Ordering::SeqCst) {
        return Err("already installed".into());
    }
    hour::subscribe(after_hour);
    Ok(())
}

/// # Safety
/// Called only during rollback before the game starts.
pub unsafe fn uninstall() {
    ON.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    #[test]
    fn only_a_declared_unambiguous_choice_crosses_campaigns() {
        let root = std::env::temp_dir().join(format!("memory-{}", std::process::id()));
        std::fs::create_dir(&root).unwrap();
        let text = "memory 1\nslot harbour 3\n";
        let mut plan = Plan::new();
        declare(&mut plan, Path::new("one"), text).unwrap();
        assert!(declare(&mut plan, Path::new("two"), text).is_err());
        assert!(declare(&mut plan, Path::new("one"), "memory 1\nslot ../file 4").is_err());
        let slot = &plan["harbour"];
        let call = |r: &[(i32, Action)]| dispatch(&root, slot, "harbour", r);
        assert!(call(&[(1, Remember(4))]).is_none());
        assert!(call(&[(1, Remember(1)), (2, Remember(2))]).is_none());
        assert_eq!(
            call(&[(1, Recall)]).as_deref(),
            Some("hse_on_recall_harbour_empty")
        );
        assert_eq!(
            call(&[(1, Remember(2))]).as_deref(),
            Some("hse_on_remember_harbour")
        );
        let mut next = Plan::new();
        declare(&mut next, Path::new("one"), text).unwrap();
        let (_, read) = command("hse_recall_harbour", 1).unwrap();
        assert_eq!(
            dispatch(&root, &next["harbour"], "harbour", &[(3, read)]).as_deref(),
            Some("hse_on_recall_harbour_2")
        );
        let mut other = Plan::new();
        declare(&mut other, Path::new("two"), text).unwrap();
        assert_eq!(
            dispatch(&root, &other["harbour"], "harbour", &[(1, read)]).as_deref(),
            Some("hse_on_recall_harbour_empty")
        );
        assert_eq!(
            call(&[(1, Forget)]).as_deref(),
            Some("hse_on_forget_harbour")
        );
        std::fs::remove_dir(root.join("memories")).unwrap();
        std::fs::remove_dir(root).unwrap();
    }
}
