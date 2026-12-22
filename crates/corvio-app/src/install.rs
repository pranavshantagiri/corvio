//! Puts Corvio in the Start menu, for this user only. No administrator rights
//! and no installer: the program is one file, so it copies itself.

use std::io::{Error, Result};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

/// Keeps a console window from flashing up.
const NO_WINDOW: u32 = 0x0800_0000;

pub fn shortcut() -> Option<PathBuf> {
    let menu = PathBuf::from(std::env::var_os("APPDATA")?);
    Some(menu.join("Microsoft/Windows/Start Menu/Programs/Corvio.lnk"))
}

fn copy() -> Option<PathBuf> {
    let programs = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(programs.join("Programs/Corvio/Corvio.exe"))
}

pub fn add() -> Result<()> {
    let missing = || Error::other("no user folder");
    let (link, to) = (shortcut().ok_or_else(missing)?, copy().ok_or_else(missing)?);
    let from = std::env::current_exe()?;
    if !same(&from, &to) {
        std::fs::create_dir_all(to.parent().ok_or_else(missing)?)?;
        std::fs::copy(&from, &to)?;
    }
    // Paths go in as variables, so no character in them can be a command.
    let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:CORVIO_LINK); \
                  $s.TargetPath = $env:CORVIO_EXE; $s.Save()";
    let done = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("CORVIO_LINK", tidy(&link))
        .env("CORVIO_EXE", tidy(&to))
        .creation_flags(NO_WINDOW)
        .status()?;
    if done.success() && link.exists() {
        Ok(())
    } else {
        Err(Error::other("Windows did not make the shortcut"))
    }
}

/// Take the shortcut away, and the copy unless it is the one running.
pub fn remove() -> Result<()> {
    if let Some(link) = shortcut() {
        std::fs::remove_file(link)?;
    }
    if let Some(to) = copy().filter(|to| to.exists()) {
        if !std::env::current_exe().is_ok_and(|from| same(&from, &to)) {
            std::fs::remove_file(to)?;
        }
    }
    Ok(())
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

fn tidy(p: &std::path::Path) -> String {
    p.to_string_lossy().replace('/', "\\")
}
