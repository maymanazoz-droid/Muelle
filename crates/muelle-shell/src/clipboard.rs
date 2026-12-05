//! Puts text on the clipboard (Spotlight's calculator result).

use windows::Win32::{
    Foundation::{GlobalFree, HANDLE, HGLOBAL},
    System::{
        DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData},
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
    },
};

/// `CF_UNICODETEXT`.
const UNICODE_TEXT: u32 = 13;

/// Replaces the clipboard's content with `text`. `false` when another
/// process holds the clipboard or memory runs out.
pub fn set_text(text: &str) -> bool {
    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: The block is allocated, filled within its size and unlocked
    // before the clipboard takes it; it is freed only when the clipboard
    // did not take it.
    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let stored = (|| {
            EmptyClipboard().ok()?;
            let block: HGLOBAL = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).ok()?;
            let target = GlobalLock(block).cast::<u16>();
            if target.is_null() {
                let _ = GlobalFree(Some(block));
                return None;
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), target, wide.len());
            let _ = GlobalUnlock(block);
            if SetClipboardData(UNICODE_TEXT, Some(HANDLE(block.0))).is_err() {
                let _ = GlobalFree(Some(block));
                return None;
            }
            Some(())
        })()
        .is_some();
        let _ = CloseClipboard();
        stored
    }
}
