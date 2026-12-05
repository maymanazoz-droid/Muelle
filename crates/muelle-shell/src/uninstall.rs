//! "Uninstall…" for a Launchpad app: its entry in Windows' list of installed
//! programs (the registry's Uninstall keys), whose uninstaller then asks the
//! user itself; or, when none can be found (Store apps among them), Windows'
//! Installed apps page. Runs in a shell worker, never in the dock.

use muelle_core::catalog::{Installed, split_command, uninstall_match};
use windows::{
    Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{
            HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_DWORD,
            RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegEnumKeyExW, RegGetValueW,
            RegOpenKeyExW,
        },
        UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, PWSTR, w},
};

const ROOTS: [(HKEY, PCWSTR); 3] = [
    (
        HKEY_LOCAL_MACHINE,
        w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    ),
    (
        HKEY_LOCAL_MACHINE,
        w!(r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    ),
    (
        HKEY_CURRENT_USER,
        w!(r"Software\Microsoft\Windows\CurrentVersion\Uninstall"),
    ),
];

/// Windows' Installed apps page.
const INSTALLED_APPS: &str = "ms-settings:appsfeatures";

/// Starts the uninstaller of the app named `name` whose executable is
/// `program`, or opens Installed apps when none is found.
pub fn run(name: &str, program: Option<&str>) {
    let best = entries()
        .into_iter()
        .map(|entry| (uninstall_match(&entry, name, program), entry))
        .filter(|(score, _)| *score > 0)
        .max_by_key(|(score, _)| *score);
    if let Some((_, entry)) = best {
        let (file, args) = split_command(&entry.uninstall);
        crate::log::line(&format!("desinstalar {name}: {}", entry.display_name));
        if shell_open(&file, &args) {
            return;
        }
    }
    let _ = shell_open(INSTALLED_APPS, "");
}

/// `ShellExecute`: an uninstaller that needs administrator rights asks for
/// them itself (its manifest), as from Installed apps.
fn shell_open(file: &str, args: &str) -> bool {
    let (file, args) = (HSTRING::from(file), HSTRING::from(args));
    // SAFETY: The strings live through the call.
    let done = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &file,
            if args.is_empty() {
                PCWSTR::null()
            } else {
                PCWSTR(args.as_ptr())
            },
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    done.0 as isize > 32
}

/// Every visible entry of the installed programs list.
fn entries() -> Vec<Installed> {
    let mut found = Vec::new();
    for (root, path) in ROOTS {
        let mut key = HKEY::default();
        // SAFETY: Opens a key for reading into a local handle, closed below.
        if unsafe { RegOpenKeyExW(root, path, None, KEY_READ, &mut key) } != ERROR_SUCCESS {
            continue;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            // SAFETY: `name` and `length` describe a valid buffer.
            let status = unsafe {
                RegEnumKeyExW(
                    key,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            let sub = HSTRING::from_wide(&name[..length as usize]);
            // Windows' own components and updates are hidden there too.
            if dword(key, &sub, w!("SystemComponent")) == Some(1) {
                continue;
            }
            let entry = Installed {
                display_name: string(key, &sub, w!("DisplayName")),
                install_location: string(key, &sub, w!("InstallLocation")),
                display_icon: string(key, &sub, w!("DisplayIcon")),
                uninstall: string(key, &sub, w!("UninstallString")),
            };
            if !entry.display_name.is_empty() {
                found.push(entry);
            }
        }
        // SAFETY: Closes the key opened above.
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    found
}

fn string(key: HKEY, sub: &HSTRING, value: PCWSTR) -> String {
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: `buffer` and `size` describe a valid buffer; expandable
    // strings are expanded by the call.
    let status = unsafe {
        RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if status != ERROR_SUCCESS {
        return String::new();
    }
    let length = (size as usize / 2).min(buffer.len());
    let text = &buffer[..length];
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    String::from_utf16_lossy(&text[..end])
}

fn dword(key: HKEY, sub: &HSTRING, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = 4u32;
    // SAFETY: `data` and `size` describe a valid 4-byte buffer.
    let status = unsafe {
        RegGetValueW(
            key,
            sub,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut data).cast()),
            Some(&mut size),
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}
