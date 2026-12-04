//! Keyboard shortcuts written as text in the settings ("Alt+Space",
//! "Ctrl+Shift+K") and the modifier bits and virtual key Windows registers.

/// `RegisterHotKey`'s modifier bits.
pub const ALT: u32 = 0x1;
pub const CONTROL: u32 = 0x2;
pub const SHIFT: u32 = 0x4;
pub const WIN: u32 = 0x8;

/// A parsed shortcut: modifier bits and a virtual-key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hotkey {
    pub modifiers: u32,
    pub key: u32,
}

/// Reads `text`, case and spaces ignored. A shortcut needs at least one
/// modifier and exactly one key; anything else is `None`.
#[must_use]
pub fn parse(text: &str) -> Option<Hotkey> {
    let mut modifiers = 0;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        let lower = part.to_ascii_lowercase();
        let bit = match lower.as_str() {
            "alt" | "option" | "opt" => Some(ALT),
            "ctrl" | "control" => Some(CONTROL),
            "shift" => Some(SHIFT),
            "win" | "windows" | "super" | "cmd" | "command" => Some(WIN),
            _ => None,
        };
        if let Some(bit) = bit {
            modifiers |= bit;
            continue;
        }
        if key.is_some() {
            return None;
        }
        key = Some(virtual_key(&lower)?);
    }
    (modifiers != 0).then_some(())?;
    Some(Hotkey {
        modifiers,
        key: key?,
    })
}

fn virtual_key(name: &str) -> Option<u32> {
    let single = {
        let mut chars = name.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) => Some(c),
            _ => None,
        }
    };
    if let Some(c) = single {
        return match c {
            'a'..='z' => Some(c.to_ascii_uppercase() as u32),
            '0'..='9' => Some(c as u32),
            _ => None,
        };
    }
    if let Some(number) = name.strip_prefix('f')
        && let Ok(number) = number.parse::<u32>()
        && (1..=24).contains(&number)
    {
        return Some(0x70 + number - 1);
    }
    match name {
        "space" => Some(0x20),
        "enter" | "return" => Some(0x0D),
        "tab" => Some(0x09),
        "esc" | "escape" => Some(0x1B),
        "backspace" => Some(0x08),
        "delete" | "del" => Some(0x2E),
        "home" => Some(0x24),
        "end" => Some(0x23),
        "pageup" => Some(0x21),
        "pagedown" => Some(0x22),
        "left" => Some(0x25),
        "up" => Some(0x26),
        "right" => Some(0x27),
        "down" => Some(0x28),
        "`" | "backquote" | "grave" => Some(0xC0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_default_spotlight_shortcut() {
        assert_eq!(
            parse("Alt+Space"),
            Some(Hotkey {
                modifiers: ALT,
                key: 0x20
            })
        );
    }

    #[test]
    fn ignores_case_and_spaces_and_combines_modifiers() {
        assert_eq!(
            parse(" ctrl + SHIFT + k "),
            Some(Hotkey {
                modifiers: CONTROL | SHIFT,
                key: 'K' as u32
            })
        );
        assert_eq!(parse("Win+F12").map(|k| k.key), Some(0x7B));
        assert_eq!(parse("Cmd+Space").map(|k| k.modifiers), Some(WIN));
    }

    #[test]
    fn refuses_bare_keys_two_keys_and_unknown_names() {
        assert_eq!(parse("Space"), None);
        assert_eq!(parse("Alt"), None);
        assert_eq!(parse("Alt+A+B"), None);
        assert_eq!(parse("Alt+Banana"), None);
        assert_eq!(parse("Alt+F25"), None);
        assert_eq!(parse(""), None);
    }
}
