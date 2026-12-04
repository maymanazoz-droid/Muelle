//! Windows' virtual desktops, read from where Explorer records them, watched
//! for changes without polling, and switched with the keyboard shortcuts
//! Task View answers.

use muelle_core::desktops as parse;
use windows::{
    Win32::{
        System::Registry::{
            HKEY_CURRENT_USER, REG_VALUE_TYPE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW,
        },
        UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
            KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_D, VK_LEFT, VK_LWIN, VK_RIGHT,
        },
    },
    core::{HSTRING, PCWSTR, w},
};

use crate::watch::RegistryWatch;

const DESKTOPS: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops");

/// The desktops and the one in front.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Desktops {
    pub names: Vec<String>,
    pub current: usize,
}

impl Desktops {
    #[must_use]
    pub fn count(&self) -> usize {
        self.names.len()
    }
}

/// The desktops now, or `None` before Explorer has recorded any (a single
/// desktop that was never switched).
#[must_use]
pub fn read() -> Option<Desktops> {
    let ids = parse::ids(&binary(DESKTOPS, w!("VirtualDesktopIDs"))?);
    let current = binary(DESKTOPS, w!("CurrentVirtualDesktop"))
        .and_then(|current| parse::current(&ids, &current))
        .unwrap_or(0);
    let names = ids
        .iter()
        .enumerate()
        .map(|(index, id)| {
            let key = HSTRING::from(format!(
                r"Software\Microsoft\Windows\CurrentVersion\Explorer\VirtualDesktops\Desktops\{}",
                parse::key_name(id)
            ));
            parse::name(text(PCWSTR(key.as_ptr()), w!("Name")).as_deref(), index)
        })
        .collect();
    Some(Desktops { names, current })
}

/// Posts `message` to `hwnd` when a desktop is added, removed, renamed or
/// switched to.
#[must_use]
pub fn watch(hwnd: isize, message: u32) -> Option<RegistryWatch> {
    RegistryWatch::new(DESKTOPS, true, hwnd, message)
}

/// Goes from desktop `from` to `to`, as Ctrl+Win+Arrow does.
pub fn switch(from: usize, to: usize) {
    let (right, count) = parse::moves(from, to);
    let arrow = if right { VK_RIGHT } else { VK_LEFT };
    for _ in 0..count {
        chord(arrow, true);
    }
}

/// Adds a desktop and goes to it, as Ctrl+Win+D does.
pub fn add() {
    chord(VK_D, false);
}

/// Ctrl+Win+`key`, pressed and released.
fn chord(key: VIRTUAL_KEY, extended: bool) {
    let input = |key: VIRTUAL_KEY, up: bool, extended: bool| {
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: key,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        }
    };
    let inputs = [
        input(VK_CONTROL, false, false),
        input(VK_LWIN, false, true),
        input(key, false, extended),
        input(key, true, extended),
        input(VK_LWIN, true, true),
        input(VK_CONTROL, true, false),
    ];
    // SAFETY: Well-formed keyboard inputs.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn binary(key: PCWSTR, value: PCWSTR) -> Option<Vec<u8>> {
    read_value(key, value, RRF_RT_REG_BINARY)
}

fn text(key: PCWSTR, value: PCWSTR) -> Option<String> {
    let bytes = read_value(key, value, RRF_RT_REG_SZ)?;
    let wide: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|&unit| unit != 0)
        .collect();
    Some(String::from_utf16_lossy(&wide))
}

fn read_value(
    key: PCWSTR,
    value: PCWSTR,
    kind: windows::Win32::System::Registry::REG_ROUTINE_FLAGS,
) -> Option<Vec<u8>> {
    let mut size = 0u32;
    let mut found = REG_VALUE_TYPE::default();
    // SAFETY: The first call asks for the size; the second fills a buffer
    // of that size.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            kind,
            Some(&mut found),
            None,
            Some(&mut size),
        )
        .ok()
        .ok()?;
        let mut data = vec![0u8; size as usize];
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            kind,
            None,
            Some(data.as_mut_ptr().cast()),
            Some(&mut size),
        )
        .ok()
        .ok()?;
        data.truncate(size as usize);
        Some(data)
    }
}
