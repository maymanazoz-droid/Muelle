//! What Quick Look needs from Explorer: whether its file list has the
//! keyboard, and which file is selected in its active tab. Through the
//! shell's public interfaces (the open-windows list and each window's
//! browser and view), with no key sent to Explorer and the clipboard left
//! alone.

use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, IDispatch, IServiceProvider},
            Variant::VARIANT,
        },
        UI::{
            Shell::{
                IFolderView2, IShellBrowser, IShellItem, IShellWindows, SID_STopLevelBrowser,
                SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_FILESYSPATH, ShellWindows,
            },
            WindowsAndMessaging::{
                GUITHREADINFO, GetClassNameW, GetForegroundWindow, GetGUIThreadInfo,
                GetWindowThreadProcessId, IsWindowVisible,
            },
        },
    },
    core::Interface,
};

use crate::icons::IconImage;

fn class(hwnd: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: A buffer of its stated length.
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// The Explorer window whose file list has the keyboard now, if any: not
/// while a name is being edited or the address or search box has it.
#[must_use]
pub fn explorer_list_focused() -> Option<isize> {
    // SAFETY: Read-only queries about the window in front.
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() || class(front) != "CabinetWClass" {
            return None;
        }
        let thread = GetWindowThreadProcessId(front, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        (!info.hwndFocus.is_invalid() && class(info.hwndFocus) == "DirectUIHWND")
            .then_some(front.0 as isize)
    }
}

/// The selected item in `explorer`'s active tab: a file system path, or a
/// shell parsing name for an item without one.
#[must_use]
pub fn selected_in(explorer: isize) -> Option<(String, IShellItem)> {
    // SAFETY: COM calls on interfaces obtained here; the strings they
    // return are freed after copying.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        for index in 0..windows.Count().ok()? {
            let Ok(window) = windows.Item(&VARIANT::from(index)) else {
                continue;
            };
            if let Some(found) = selection_of(&window, explorer) {
                return Some(found);
            }
        }
        None
    }
}

/// The selection of one open shell window, if it is `explorer`'s visible
/// tab.
///
/// # Safety
/// `window` must be a live item of the shell's open-windows list.
unsafe fn selection_of(window: &IDispatch, explorer: isize) -> Option<(String, IShellItem)> {
    // SAFETY: See the caller.
    unsafe {
        let provider: IServiceProvider = window.cast().ok()?;
        let browser: IShellBrowser = provider.QueryService(&SID_STopLevelBrowser).ok()?;
        if browser.GetWindow().ok()?.0 as isize != explorer {
            return None;
        }
        let view = browser.QueryActiveShellView().ok()?;
        // Each tab of the window has its view; only the active one shows.
        if !IsWindowVisible(view.GetWindow().ok()?).as_bool() {
            return None;
        }
        let folder: IFolderView2 = view.cast().ok()?;
        let selection = folder.GetSelection(false).ok()?;
        if selection.GetCount().ok()? == 0 {
            return None;
        }
        let item = selection.GetItemAt(0).ok()?;
        let name = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .or_else(|_| item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING))
            .ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        Some((text?, item))
    }
}

/// A preview of `item` fitting `side` pixels.
#[must_use]
pub fn preview(item: &IShellItem, side: u32) -> Option<IconImage> {
    crate::icons::item_thumbnail(item, side)
}
