//! A short-lived copy of `muelle.exe` that asks the Windows shell what the
//! dock would rather not ask itself: the list of installed apps, and app
//! icons that are not in the icon cache on disk yet.
//!
//! Asking the shell loads its extensions, Store package code and their
//! threads into the asking process, and they stay there after Launchpad or
//! Spotlight close: tens of megabytes and hundreds of handles for the rest
//! of the session. The helper exits as soon as it answers, taking all of
//! that with it; the dock reads only the answer and the files it wrote.

use std::{
    io::{BufRead, Write},
    os::windows::process::CommandExt,
    process::{Command, Stdio},
};

use anyhow::{Context, Result};
use muelle_shell::{apps::App, icon_cache::IconCache};
use windows::Win32::{
    Foundation::{HWND, LPARAM, WPARAM},
    System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
    UI::WindowsAndMessaging::PostMessageW,
};

/// `muelle.exe --helper apps` and `muelle.exe --helper icons <size>`.
pub const FLAG: &str = "--helper";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Runs the helper side and returns once it has answered.
pub fn main(args: &[&str]) -> Result<()> {
    // SAFETY: Paired with CoUninitialize below on this thread.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let result = match args {
        ["apps"] => {
            let mut out = std::io::stdout().lock();
            for app in muelle_shell::apps::installed() {
                // Tabs and line breaks cannot be part of a name or an id.
                writeln!(out, "{}\t{}", app.id, app.name)?;
            }
            out.flush()?;
            Ok(())
        }
        ["icons", size] => {
            let size: u32 = size.parse().context("tamaño no válido")?;
            let cache = IconCache::default();
            for id in std::io::stdin().lock().lines() {
                let id = id?;
                if !id.is_empty() {
                    // Written to the cache on disk; failures only mean a
                    // placeholder in the dock.
                    let _ = cache.get(&id, size);
                }
            }
            Ok(())
        }
        _ => anyhow::bail!("ayudante: argumentos no válidos"),
    };
    if com.is_ok() {
        // SAFETY: Balances the successful CoInitializeEx above.
        unsafe { CoUninitialize() };
    }
    result
}

fn command(args: &[&str]) -> Result<Command> {
    let exe = std::env::current_exe().context("no se pudo localizar muelle.exe")?;
    let mut command = Command::new(exe);
    command
        .arg(FLAG)
        .args(args)
        .creation_flags(CREATE_NO_WINDOW)
        .stderr(Stdio::null());
    Ok(command)
}

/// The installed apps, read by the helper; in this process only if the
/// helper cannot run.
#[must_use]
pub fn installed_apps() -> Vec<App> {
    match read_apps() {
        Ok(apps) if !apps.is_empty() => apps,
        Ok(_) => muelle_shell::apps::installed(),
        Err(error) => {
            muelle_shell::log::line(&format!("ayudante de apps: {error:#}"));
            muelle_shell::apps::installed()
        }
    }
}

fn read_apps() -> Result<Vec<App>> {
    let output = command(&["apps"])?
        .stdin(Stdio::null())
        .output()
        .context("no se pudo iniciar el ayudante")?;
    anyhow::ensure!(output.status.success(), "el ayudante falló");
    Ok(parse(&String::from_utf8_lossy(&output.stdout)))
}

/// The helper's answer: one app per line, its id and name split by a tab.
fn parse(text: &str) -> Vec<App> {
    text.lines()
        .filter_map(|line| {
            let (id, name) = line.split_once('\t')?;
            Some(App {
                id: id.to_owned(),
                name: name.to_owned(),
            })
        })
        .collect()
}

/// Has the helper put the icons of `ids` at `size` pixels in the cache on
/// disk, on a thread of its own, then posts `message` to `window`.
pub fn cache_icons(ids: Vec<String>, size: u32, window: isize, message: u32) {
    if ids.is_empty() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("muelle-icon-helper".into())
        .spawn(move || {
            let ran = (|| -> Result<()> {
                let mut child = command(&["icons", &size.to_string()])?
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .spawn()
                    .context("no se pudo iniciar el ayudante")?;
                if let Some(mut input) = child.stdin.take() {
                    for id in &ids {
                        writeln!(input, "{id}")?;
                    }
                }
                child.wait()?;
                Ok(())
            })();
            if let Err(error) = ran {
                muelle_shell::log::line(&format!("ayudante de iconos: {error:#}"));
            }
            // SAFETY: Posting to a window that may have closed fails harmlessly.
            unsafe {
                let _ = PostMessageW(Some(HWND(window as *mut _)), message, WPARAM(0), LPARAM(0));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_come_one_per_line() {
        let apps = parse("shell:AppsFolder\\a\tNotepad\nbroken line\nC:\\x.lnk\tPaint\n");
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[1].name, "Paint");
    }
}
