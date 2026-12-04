//! The menus at the left of the menu bar: the logo's system menu, the menu
//! under the front app's name, and the app's own menus.
//!
//! An app with a classic Win32 menu bar (`GetMenu`: Notepad++, Paint, many
//! older programs) shows its real menus: their items are read when one
//! opens (after `WM_INITMENUPOPUP`, so the app updates what is enabled and
//! checked) and a choice is posted back as `WM_COMMAND`. Apps that draw their
//! own menus (Chrome, Electron, Store apps) get generic macOS-style menus
//! whose items send the usual keyboard shortcuts. Nothing polls: menus are
//! read when the front window changes and when one opens.

use std::time::Duration;

use muelle_shell::launcher;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, POINT, WPARAM},
        UI::{
            Input::KeyboardAndMouse::{
                INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
                SendInput, VIRTUAL_KEY, VK_CONTROL, VK_F1, VK_F11, VK_MENU, VK_OEM_MINUS,
                VK_OEM_PLUS, VK_SHIFT,
            },
            WindowsAndMessaging::{
                GetMenu, GetMenuItemCount, GetMenuItemInfoW, GetWindowThreadProcessId, HMENU,
                IsWindow, IsZoomed, MB_ICONQUESTION, MB_OKCANCEL, MENUITEMINFOW, MESSAGEBOX_RESULT,
                MFS_CHECKED, MFS_DISABLED, MFT_OWNERDRAW, MFT_SEPARATOR, MIIM_FTYPE, MIIM_ID,
                MIIM_STATE, MIIM_STRING, MIIM_SUBMENU, MessageBoxW, PostMessageW, SC_CLOSE,
                SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
                SetForegroundWindow, WM_COMMAND, WM_INITMENUPOPUP, WM_SYSCOMMAND,
            },
        },
    },
    core::{HSTRING, w},
};

use crate::{
    gfx::Gfx,
    menu::{self, MenuItem},
    menubar::Action,
};

/// What a chosen item does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
    /// The app's own menu command.
    Post(u16),
    /// A keyboard shortcut sent to the app.
    Keys(Vec<VIRTUAL_KEY>),
    Minimize,
    Zoom,
    Quit,
    /// Minimize every window but the front app's.
    HideOthers,
    /// Opens a URI or program.
    Open(&'static str),
    Sleep,
    Restart,
    ShutDown,
    Lock,
    LogOut,
}

/// The titles of `hwnd`'s menus: its real menu bar when it has one,
/// otherwise the generic ones.
#[must_use]
pub fn titles(hwnd: isize) -> Vec<String> {
    if hwnd == 0 {
        return Vec::new();
    }
    let real = real_menu(hwnd)
        .map(|bar| {
            (0..item_count(bar))
                .filter_map(|index| read_item(bar, index))
                .filter(|item| !item.separator)
                .map(|item| clean_title(&item.text))
                .filter(|title| !title.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    if real.is_empty() {
        GENERIC
            .iter()
            .map(|(title, _)| (*title).to_owned())
            .collect()
    } else {
        real
    }
}

/// A row of a menu: its label, what it does, whether it is checked and
/// whether it can be chosen.
type Entry = (String, Option<Command>, bool, bool);
/// Builds one of the generic menus for the front app's name.
type GenericMenu = fn(&str) -> Vec<(String, Option<Command>)>;

/// The generic menus after the app's own, as most Mac apps have them.
const GENERIC: [(&str, GenericMenu); 5] = [
    ("File", file_menu),
    ("Edit", edit_menu),
    ("View", view_menu),
    ("Window", window_menu),
    ("Help", help_menu),
];

fn real_menu(hwnd: isize) -> Option<HMENU> {
    let window = HWND(hwnd as *mut _);
    // SAFETY: Read-only queries on another app's window and menu handles;
    // both are checked before use.
    unsafe {
        if !IsWindow(Some(window)).as_bool() {
            return None;
        }
        let menu = GetMenu(window);
        (!menu.is_invalid() && GetMenuItemCount(Some(menu)) > 0).then_some(menu)
    }
}

fn item_count(menu: HMENU) -> u32 {
    // SAFETY: Read-only query.
    unsafe { GetMenuItemCount(Some(menu)).max(0) as u32 }
}

struct ReadItem {
    text: String,
    id: u32,
    separator: bool,
    enabled: bool,
    checked: bool,
    submenu: Option<HMENU>,
}

fn read_item(menu: HMENU, index: u32) -> Option<ReadItem> {
    let mut buffer = [0u16; 256];
    let mut info = MENUITEMINFOW {
        cbSize: size_of::<MENUITEMINFOW>() as u32,
        fMask: MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_STRING | MIIM_SUBMENU,
        dwTypeData: windows::core::PWSTR(buffer.as_mut_ptr()),
        cch: buffer.len() as u32 - 1,
        ..Default::default()
    };
    // SAFETY: `info` points at a buffer of the size it declares.
    unsafe { GetMenuItemInfoW(menu, index, true, &mut info) }.ok()?;
    let length = (info.cch as usize).min(buffer.len());
    Some(ReadItem {
        text: String::from_utf16_lossy(&buffer[..length]),
        id: info.wID,
        separator: info.fType.contains(MFT_SEPARATOR),
        enabled: !info.fState.contains(MFS_DISABLED),
        checked: info.fState.contains(MFS_CHECKED),
        submenu: (!info.hSubMenu.is_invalid()).then_some(info.hSubMenu),
    })
    .filter(|item| item.separator || !info.fType.contains(MFT_OWNERDRAW) || !item.text.is_empty())
}

/// A menu title without its `&` marker and shortcut.
#[must_use]
pub fn clean_title(text: &str) -> String {
    let text = text.split('\t').next().unwrap_or_default();
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '&' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(c);
        }
    }
    out.trim().to_owned()
}

/// The items of the real menu at `index`, refreshed by the app first.
/// Submenus show as a titled section of their items.
fn real_items(hwnd: isize, index: usize) -> Option<Vec<Entry>> {
    let bar = real_menu(hwnd)?;
    let top: Vec<ReadItem> = (0..item_count(bar))
        .filter_map(|position| read_item(bar, position))
        .filter(|item| !item.separator && !clean_title(&item.text).is_empty())
        .collect();
    let item = top.get(index)?;
    let menu = item.submenu?;
    let refresh = |menu: HMENU, position: u32| {
        let mut result = 0;
        // SAFETY: A message to the app's window, abandoned if it hangs.
        unsafe {
            SendMessageTimeoutW(
                HWND(hwnd as *mut _),
                WM_INITMENUPOPUP,
                WPARAM(menu.0 as usize),
                LPARAM(position as isize),
                SMTO_ABORTIFHUNG,
                250,
                Some(&mut result),
            );
        }
    };
    refresh(menu, index as u32);
    let mut items = Vec::new();
    for position in 0..item_count(menu) {
        let Some(entry) = read_item(menu, position) else {
            continue;
        };
        if entry.separator {
            items.push((String::new(), None, false, false));
            continue;
        }
        if let Some(sub) = entry.submenu {
            refresh(sub, position);
            items.push((clean_title(&entry.text), None, false, false));
            for sub_position in 0..item_count(sub).min(40) {
                let Some(child) = read_item(sub, sub_position) else {
                    continue;
                };
                if child.separator || child.submenu.is_some() {
                    continue;
                }
                items.push((
                    format!("   {}", child.text),
                    Some(Command::Post(child.id as u16)),
                    child.enabled,
                    child.checked,
                ));
            }
            continue;
        }
        items.push((
            entry.text,
            Some(Command::Post(entry.id as u16)),
            entry.enabled,
            entry.checked,
        ));
    }
    Some(items)
}

fn keys(list: &[VIRTUAL_KEY]) -> Option<Command> {
    Some(Command::Keys(list.to_vec()))
}

fn ctrl(key: u8) -> Option<Command> {
    keys(&[VK_CONTROL, VIRTUAL_KEY(u16::from(key))])
}

fn app_menu(app: &str) -> Vec<(String, Option<Command>)> {
    vec![
        (format!("About {app}"), None),
        (String::new(), None),
        ("Settings…\tCtrl+,".into(), ctrl(0xBC)),
        (String::new(), None),
        (format!("Hide {app}"), Some(Command::Minimize)),
        ("Hide Others".into(), Some(Command::HideOthers)),
        (String::new(), None),
        (format!("Quit {app}\tAlt+F4"), Some(Command::Quit)),
    ]
}

fn file_menu(_app: &str) -> Vec<(String, Option<Command>)> {
    vec![
        ("New Window\tCtrl+N".into(), ctrl(b'N')),
        ("New Tab\tCtrl+T".into(), ctrl(b'T')),
        ("Open…\tCtrl+O".into(), ctrl(b'O')),
        (String::new(), None),
        ("Save\tCtrl+S".into(), ctrl(b'S')),
        (
            "Save As…\tCtrl+Shift+S".into(),
            keys(&[VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(u16::from(b'S'))]),
        ),
        (String::new(), None),
        ("Print…\tCtrl+P".into(), ctrl(b'P')),
        (String::new(), None),
        ("Close Window\tCtrl+W".into(), ctrl(b'W')),
    ]
}

fn edit_menu(_app: &str) -> Vec<(String, Option<Command>)> {
    vec![
        ("Undo\tCtrl+Z".into(), ctrl(b'Z')),
        ("Redo\tCtrl+Y".into(), ctrl(b'Y')),
        (String::new(), None),
        ("Cut\tCtrl+X".into(), ctrl(b'X')),
        ("Copy\tCtrl+C".into(), ctrl(b'C')),
        ("Paste\tCtrl+V".into(), ctrl(b'V')),
        ("Select All\tCtrl+A".into(), ctrl(b'A')),
        (String::new(), None),
        ("Find…\tCtrl+F".into(), ctrl(b'F')),
    ]
}

fn view_menu(_app: &str) -> Vec<(String, Option<Command>)> {
    vec![
        ("Zoom In\tCtrl++".into(), keys(&[VK_CONTROL, VK_OEM_PLUS])),
        ("Zoom Out\tCtrl+-".into(), keys(&[VK_CONTROL, VK_OEM_MINUS])),
        ("Actual Size\tCtrl+0".into(), ctrl(b'0')),
        (String::new(), None),
        ("Enter Full Screen\tF11".into(), keys(&[VK_F11])),
    ]
}

fn window_menu(_app: &str) -> Vec<(String, Option<Command>)> {
    vec![
        ("Minimize".into(), Some(Command::Minimize)),
        ("Zoom".into(), Some(Command::Zoom)),
        (String::new(), None),
        ("Bring All to Front".into(), Some(Command::HideOthers)),
    ]
}

fn help_menu(app: &str) -> Vec<(String, Option<Command>)> {
    vec![(format!("{app} Help\tF1"), keys(&[VK_F1]))]
}

fn logo_menu() -> Vec<(String, Option<Command>)> {
    vec![
        (
            "About This PC".into(),
            Some(Command::Open("ms-settings:about")),
        ),
        (String::new(), None),
        (
            "System Settings…".into(),
            Some(Command::Open("ms-settings:")),
        ),
        (
            "App Store…".into(),
            Some(Command::Open("ms-windows-store:")),
        ),
        (String::new(), None),
        (
            "Force Quit…\tCtrl+Shift+Esc".into(),
            Some(Command::Open("taskmgr.exe")),
        ),
        (String::new(), None),
        ("Sleep".into(), Some(Command::Sleep)),
        ("Restart…".into(), Some(Command::Restart)),
        ("Shut Down…".into(), Some(Command::ShutDown)),
        (String::new(), None),
        ("Lock Screen\tWin+L".into(), Some(Command::Lock)),
        ("Log Out…".into(), Some(Command::LogOut)),
    ]
}

/// Shows the menu of the logo or of the front app under the bar, and does
/// what is chosen. Runs a modal loop: call outside the app borrow.
#[allow(clippy::too_many_arguments)]
pub fn show(
    gfx: &Gfx,
    owner: HWND,
    action: Action,
    anchor: POINT,
    front: isize,
    app_name: &str,
    look: crate::appearance::Look,
    windows: &[isize],
) {
    let app = if app_name.is_empty() { "App" } else { app_name };
    let entries: Vec<Entry> = match action {
        Action::Logo => plain(logo_menu()),
        Action::AppMenu(0) => plain(app_menu(app)),
        Action::AppMenu(index) => match real_items(front, index - 1) {
            Some(items) => items,
            None => GENERIC
                .get(index - 1)
                .map(|(_, menu)| plain(menu(app)))
                .unwrap_or_default(),
        },
        _ => return,
    };
    if entries.is_empty() {
        return;
    }
    let items: Vec<MenuItem> = entries
        .iter()
        .enumerate()
        .map(|(index, (label, command, enabled, checked))| {
            if label.is_empty() {
                MenuItem::Separator
            } else if command.is_none() && label.starts_with(char::is_alphanumeric) && *enabled {
                // A submenu's title over its items.
                MenuItem::Header(clean_title(label))
            } else {
                MenuItem::Action {
                    command: index as u32,
                    label: label.clone(),
                    checked: *checked,
                    enabled: *enabled && command.is_some(),
                    icon: None,
                }
            }
        })
        .collect();
    let Some(chosen) = menu::show_below(gfx, owner, &items, anchor, look) else {
        return;
    };
    if let Some((_, Some(command), _, _)) = entries.get(chosen as usize) {
        run(command, front, windows);
    }
}

fn plain(items: Vec<(String, Option<Command>)>) -> Vec<Entry> {
    items
        .into_iter()
        .map(|(label, command)| {
            let enabled = command.is_some() || label.is_empty();
            // "About …" is informative only: shown, but greyed out.
            (label, command, enabled, false)
        })
        .collect()
}

fn run(command: &Command, front: isize, windows: &[isize]) {
    let window = HWND(front as *mut _);
    // SAFETY: Messages and input for the app's window, checked to exist; the
    // power calls are the documented user-level ones.
    unsafe {
        match command {
            Command::Post(id) => {
                let _ = PostMessageW(
                    Some(window),
                    WM_COMMAND,
                    WPARAM(usize::from(*id)),
                    LPARAM(0),
                );
            }
            Command::Keys(list) => {
                if IsWindow(Some(window)).as_bool() {
                    let _ = SetForegroundWindow(window);
                    // Let the app take the focus before the keys arrive.
                    std::thread::sleep(Duration::from_millis(40));
                    send_keys(list);
                }
            }
            Command::Minimize => {
                let _ = PostMessageW(
                    Some(window),
                    WM_SYSCOMMAND,
                    WPARAM(SC_MINIMIZE as usize),
                    LPARAM(0),
                );
            }
            Command::Zoom => {
                let command = if IsZoomed(window).as_bool() {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                let _ = PostMessageW(
                    Some(window),
                    WM_SYSCOMMAND,
                    WPARAM(command as usize),
                    LPARAM(0),
                );
            }
            Command::Quit => {
                let _ = PostMessageW(
                    Some(window),
                    WM_SYSCOMMAND,
                    WPARAM(SC_CLOSE as usize),
                    LPARAM(0),
                );
            }
            Command::HideOthers => {
                let mut process = 0;
                GetWindowThreadProcessId(window, Some(&mut process));
                let others: Vec<isize> = windows
                    .iter()
                    .copied()
                    .filter(|other| {
                        let mut owner = 0;
                        GetWindowThreadProcessId(HWND(*other as *mut _), Some(&mut owner));
                        owner != process
                    })
                    .collect();
                launcher::minimize(&others);
                let _ = SetForegroundWindow(window);
            }
            Command::Open(target) => {
                let _ = launcher::open(target);
            }
            Command::Sleep => {
                run_system("rundll32.exe", &["powrprof.dll,SetSuspendState", "0,1,0"]);
            }
            Command::Restart => {
                if confirm("Are you sure you want to restart your computer now?") {
                    run_system("shutdown.exe", &["/r", "/t", "0"]);
                }
            }
            Command::ShutDown => {
                if confirm("Are you sure you want to shut down your computer now?") {
                    run_system("shutdown.exe", &["/s", "/hybrid", "/t", "0"]);
                }
            }
            Command::Lock => {
                let _ = windows::Win32::System::Shutdown::LockWorkStation();
            }
            Command::LogOut => {
                if confirm("Are you sure you want to quit all apps and log out now?") {
                    run_system("shutdown.exe", &["/l"]);
                }
            }
        }
    }
}

fn confirm(question: &str) -> bool {
    // SAFETY: A modal message box with owned strings.
    let answer = unsafe {
        MessageBoxW(
            None,
            &HSTRING::from(question),
            w!("Muelle"),
            MB_OKCANCEL | MB_ICONQUESTION,
        )
    };
    answer == MESSAGEBOX_RESULT(1)
}

fn run_system(program: &str, arguments: &[&str]) {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let system = std::env::var_os("SystemRoot").map_or_else(
        || std::path::PathBuf::from(r"C:\Windows"),
        std::path::PathBuf::from,
    );
    let _ = std::process::Command::new(system.join("System32").join(program))
        .args(arguments)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}

/// Presses `list` in order and releases it in reverse, as a shortcut.
fn send_keys(list: &[VIRTUAL_KEY]) {
    let key = |vk: VIRTUAL_KEY, up: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                ..Default::default()
            },
        },
    };
    // Alt still held from a menu mnemonic would turn Ctrl+N into Ctrl+Alt+N.
    let mut inputs = vec![key(VK_MENU, true)];
    inputs.extend(list.iter().map(|vk| key(*vk, false)));
    inputs.extend(list.iter().rev().map(|vk| key(*vk, true)));
    // SAFETY: A slice of initialized inputs of the declared size.
    unsafe {
        SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_lose_mnemonics_and_shortcuts() {
        assert_eq!(clean_title("&File"), "File");
        assert_eq!(clean_title("Save &As...\tCtrl+Shift+S"), "Save As...");
        assert_eq!(clean_title("Tom && Jerry"), "Tom & Jerry");
    }

    #[test]
    fn generic_menus_have_shortcuts_for_edit() {
        let edit = edit_menu("App");
        assert!(edit.iter().any(|(label, command)| label.starts_with("Copy")
            && *command
                == Some(Command::Keys(vec![
                    VK_CONTROL,
                    VIRTUAL_KEY(u16::from(b'C'))
                ]))));
    }
}
