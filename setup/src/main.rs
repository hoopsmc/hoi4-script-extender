//! One double click installs or updates. `--uninstall` is what "Installed apps" in Windows calls.
//! For other programs: `--quiet`, alone or with `--uninstall`, shows no window and answers by its exit
//! code. 0 done or already current, 1 no game found, 2 the game runs, 3 another tool or a foreign mod
//! folder is in the way, 4 not writable, 5 blocked by Windows. `--version` prints the version. The
//! file may have any name.
#![windows_subsystem = "windows"]

use setup::{Done, EXTENDER, MODS, Problem, wide};
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TITLE: &str = match option_env!("HSE_TITLE") {
    Some(title) => title,
    None => "HOI4 Script Extender",
};
const APPS: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\hoi4-script-extender";

fn read(root: HKEY, key: &str, name: &str) -> io::Result<Option<String>> {
    let mut text = [0u16; 1024];
    let mut size = size_of_val(&text) as u32;
    let (key, name) = (wide(key), wide(name));
    let result = unsafe {
        RegGetValueW(
            root,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            text.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match result {
        0 => {
            let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
            String::from_utf16(&text[..end]).map(Some).map_err(io::Error::other)
        }
        2 => Ok(None),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

fn write(name: &str, value: Option<&str>) -> io::Result<()> {
    let (key, name) = (wide(APPS), wide(name));
    let code = if let Some(value) = value {
        let value = wide(value);
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_SZ,
                value.as_ptr().cast(),
                2 * value.len() as u32,
            )
        }
    } else {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) }
    };
    if code != 0 {
        return Err(io::Error::from_raw_os_error(code as i32));
    }
    Ok(())
}

fn say(text: &str, icon: MESSAGEBOX_STYLE) {
    let (text, title) = (wide(text), wide(TITLE));
    unsafe {
        MessageBoxW(
            null_mut(),
            text.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_SETFOREGROUND | icon,
        )
    };
}

fn own_folder() -> Result<PathBuf, Problem> {
    std::env::var_os("LOCALAPPDATA")
        .map(|base| PathBuf::from(base).join("hoi4-script-extender"))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| Problem::Write("Local AppData".into(), "Windows did not provide the app folder.".into()))
}

/// The game's folder in Documents, also when Documents lies in OneDrive.
fn user_folder() -> Option<PathBuf> {
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath};
    let mut text = null_mut();
    unsafe {
        let result = SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &mut text);
        let path = (result == 0).then(|| {
            let end = (0..).take_while(|&i| *text.add(i) != 0).count();
            PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(text, end)))
        });
        CoTaskMemFree(text.cast());
        path.map(|path| path.join("Paradox Interactive").join("Hearts of Iron IV"))
    }
}

/// So that Windows lists it and can remove it.
fn register() -> Result<(), Problem> {
    let folder = own_folder()?;
    let wrong = |error: io::Error| Problem::Write(folder.clone(), error.to_string());
    let this = std::env::current_exe().map_err(wrong)?;
    let copy = folder.join("setup.exe");
    let version = setup::version(EXTENDER).unwrap_or_default();
    let version = version.iter().map(u32::to_string).collect::<Vec<_>>().join(".");
    let command = format!("\"{}\" --uninstall", copy.display());
    let entries = [
        ("UninstallString", command.as_str()),
        ("DisplayVersion", version.as_str()),
        (
            "Publisher",
            option_env!("HSE_COMPANY").unwrap_or("HOI4 Script Extender project"),
        ),
        ("DisplayName", TITLE),
    ];
    let previous = entries
        .iter()
        .map(|(name, _)| read(HKEY_CURRENT_USER, APPS, name))
        .collect::<io::Result<Vec<_>>>()
        .map_err(wrong)?;
    if previous[0]
        .as_ref()
        .is_some_and(|old| !old.eq_ignore_ascii_case(&command))
        || (previous[0].is_none() && copy.try_exists().map_err(wrong)? && this != copy)
    {
        return Err(Problem::OtherTool(copy));
    }
    setup::check_support_files(&folder)?;
    setup::install_uninstaller(&folder, &this, || {
        for (index, (name, value)) in entries.iter().enumerate() {
            if let Err(error) = write(name, Some(value)) {
                let mut reason = format!("Windows could not register the uninstaller ({error}).");
                for i in (0..index).rev() {
                    if let Err(restore) = write(entries[i].0, previous[i].as_deref()) {
                        reason.push_str(&format!(" Could not restore {} ({restore}).", entries[i].0));
                    }
                }
                return Err(Problem::Write(folder.clone(), reason));
            }
        }
        Ok(())
    })
}

fn unregister() -> Result<(), Problem> {
    let folder = own_folder()?;
    let wrong = |error: io::Error| Problem::Write(folder.clone(), error.to_string());
    let copy = folder.join("setup.exe");
    let Some(command) = read(HKEY_CURRENT_USER, APPS, "UninstallString").map_err(wrong)? else {
        return Ok(());
    };
    if !command.eq_ignore_ascii_case(&format!("\"{}\" --uninstall", copy.display())) {
        return Err(Problem::OtherTool(copy));
    }
    setup::check_support_files(&folder)?;
    let key = wide(APPS);
    // A program cannot delete itself while it runs, but it can move away.
    let away = std::env::temp_dir().join(format!("hse-setup-{}.old", std::process::id()));
    let moved = copy.try_exists().map_err(wrong)?;
    if moved {
        setup::move_new(&copy, &away).map_err(wrong)?;
    }
    let code = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, key.as_ptr()) };
    if code != 0 && code != 2 {
        if moved {
            setup::move_new(&away, &copy).map_err(wrong)?;
        }
        return Err(wrong(io::Error::from_raw_os_error(code as i32)));
    }
    if moved {
        let _ = std::fs::remove_file(away);
    }
    setup::remove_support_files(&folder);
    let _ = std::fs::remove_dir(folder);
    Ok(())
}

/// A player on another game build sees no change, so the last message says where to look.
macro_rules! finished {
    ($text:literal) => {
        concat!(
            $text,
            "\n\nThe extender runs on Hearts of Iron IV 1.20.3.0.bb4c. If mods miss it, \
             look at %LOCALAPPDATA%\\hoi4-script-extender\\hse.log."
        )
    };
}

/// Installs or removes. The text is for the player.
fn work(uninstall: bool) -> Result<&'static str, Problem> {
    let steam: Vec<PathBuf> = [
        read(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
        read(HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
    ]
    .into_iter()
    .flatten()
    .flatten()
    .map(PathBuf::from)
    .collect();
    let game = setup::game(&steam);
    let runs = game
        .as_deref()
        .is_some_and(|folder| setup::running(&folder.join("hoi4.exe")));
    // Never replace live mod folders or remove the running library.
    if runs {
        return Err(Problem::Running);
    }
    let user = if MODS.is_empty() {
        PathBuf::new()
    } else {
        user_folder().ok_or_else(|| {
            Problem::Write(
                "Documents".into(),
                "Windows did not provide the Documents folder.".into(),
            )
        })?
    };
    if uninstall {
        if let Some(folder) = &game {
            setup::remove(folder)?;
        }
        setup::remove_mods(&user, MODS)?;
        unregister()?;
        // Gone from Steam, or on a drive that is not connected.
        return game
            .map(|_| "It is removed. Your saves and all other mods stay as they are.")
            .ok_or(Problem::GameGone);
    }
    let done = setup::install_package(game.as_deref().ok_or(Problem::NoGame)?, &user, MODS, register)?;
    Ok(match done {
        _ if !MODS.is_empty() => {
            finished!("Finished.\n\nStart Hearts of Iron IV, tick the new mods once in the launcher under \"All installed mods\" and play.")
        }
        Done::Installed => finished!("Finished. Start Hearts of Iron IV as usual."),
        Done::Updated => finished!("Updated. Start Hearts of Iron IV as usual."),
        Done::Current => finished!("Everything is up to date. Start Hearts of Iron IV as usual."),
    })
}

fn explain(problem: &Problem) -> String {
    match problem {
        Problem::NoGame => "Hearts of Iron IV was not found in Steam on this computer. Nothing was changed.".into(),
        Problem::GameGone => "Hearts of Iron IV was not found in Steam on this computer. Everything else is removed. \
             If the game is on a disconnected drive, reconnect it and run the downloaded installer with --uninstall."
            .into(),
        Problem::Running => "Close Hearts of Iron IV first, then try it again.".into(),
        Problem::OtherMod(folder) => format!(
            "A different mod already uses this path:\n{}\n\nIt was left as it is. Check the mod before trying again.",
            folder.display()
        ),
        Problem::OtherTool(file) => format!(
            "Another tool already uses this file:\n{}\n\nThe file was left as it is. Check which tool uses it before trying again.",
            file.display()
        ),
        Problem::Blocked(_) => "Windows could not load the new extender. The new version was not installed.".into(),
        Problem::Write(folder, why) => format!(
            "The folder could not be written:\n{}\n\n{why}\n\nClose the game and try it again.",
            folder.display()
        ),
    }
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|word| word.to_string_lossy().into_owned())
        .collect();
    let has = |wanted: &str| words.iter().any(|word| word == wanted);
    if has("--version") {
        let version = setup::version(EXTENDER).unwrap_or_default();
        println!("{}", version.iter().map(u32::to_string).collect::<Vec<_>>().join("."));
        return ExitCode::SUCCESS;
    }
    let quiet = has("--quiet");
    let result = work(has("--uninstall"));
    if !quiet {
        match &result {
            Ok(text) => say(text, MB_ICONINFORMATION),
            Err(problem) => say(&explain(problem), MB_ICONWARNING),
        }
    }
    ExitCode::from(result.map_or_else(|problem| problem.code(), |_| 0))
}
