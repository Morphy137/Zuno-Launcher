//! Global hotkey accelerators in the format the settings store (`ctrl+alt+z`, the
//! `tauri-plugin-global-shortcut` syntax earlier builds wrote), parsed into the
//! modifier flags and virtual-key code `RegisterHotKey` takes; and recording one from a key press.

use std::{fmt, str::FromStr};

/// `MOD_*` flags of `RegisterHotKey`.
const MOD_ALT: u32 = 0x1;
const MOD_CONTROL: u32 = 0x2;
const MOD_SHIFT: u32 = 0x4;
const MOD_WIN: u32 = 0x8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl Modifiers {
    pub fn is_empty(&self) -> bool {
        !(self.ctrl || self.alt || self.shift || self.win)
    }

    /// `HOT_KEY_MODIFIERS` bits (without `MOD_NOREPEAT`).
    pub fn bits(&self) -> u32 {
        let flag = |on: bool, bit: u32| if on { bit } else { 0 };
        flag(self.alt, MOD_ALT) | flag(self.ctrl, MOD_CONTROL) | flag(self.shift, MOD_SHIFT) | flag(self.win, MOD_WIN)
    }
}

/// A parsed accelerator: modifiers plus one Windows virtual-key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Accelerator {
    pub modifiers: Modifiers,
    pub vk: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    Empty,
    /// A part that is neither a modifier nor a known key.
    UnknownKey(String),
    /// More than one non-modifier key, or a modifier only.
    KeyCount,
    /// A plain key without modifiers would swallow normal typing (function keys are allowed).
    NeedsModifier,
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => write!(f, "empty accelerator"),
            Self::UnknownKey(key) => write!(f, "unknown key `{key}`"),
            Self::KeyCount => write!(f, "an accelerator needs exactly one non-modifier key"),
            Self::NeedsModifier => write!(f, "only function keys work without a modifier"),
        }
    }
}

impl std::error::Error for ParseError {}

const VK_F1: u16 = 0x70;

fn key_code(key: &str) -> Option<u16> {
    let bytes = key.as_bytes();
    if bytes.len() == 1 && (bytes[0].is_ascii_alphabetic() || bytes[0].is_ascii_digit()) {
        return Some(u16::from(bytes[0].to_ascii_uppercase()));
    }
    if let Some(n) = key.strip_prefix('f').and_then(|n| n.parse::<u16>().ok())
        && (1..=24).contains(&n)
    {
        return Some(VK_F1 + n - 1);
    }
    if let Some(d) = key.strip_prefix("numpad").or_else(|| key.strip_prefix("num")).and_then(|d| d.parse::<u16>().ok())
        && d <= 9
    {
        return Some(0x60 + d);
    }
    Some(match key {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "tab" => 0x09,
        "escape" | "esc" => 0x1B,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "up" | "arrowup" => 0x26,
        "down" | "arrowdown" => 0x28,
        "left" | "arrowleft" => 0x25,
        "right" | "arrowright" => 0x27,
        "comma" | "," => 0xBC,
        "period" | "." => 0xBE,
        "minus" | "-" => 0xBD,
        "equal" | "=" => 0xBB,
        "semicolon" | ";" => 0xBA,
        "slash" | "/" => 0xBF,
        "backslash" | "\\" => 0xDC,
        "quote" | "'" => 0xDE,
        "backquote" | "`" => 0xC0,
        "bracketleft" | "[" => 0xDB,
        "bracketright" | "]" => 0xDD,
        _ => return None,
    })
}

impl FromStr for Accelerator {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let s = s.trim();
        if s.is_empty() {
            return Err(ParseError::Empty);
        }
        let mut modifiers = Modifiers::default();
        let mut vk = None;
        for part in s.split('+').map(|p| p.trim().to_ascii_lowercase()) {
            match part.as_str() {
                "ctrl" | "control" | "commandorcontrol" | "cmdorctrl" => modifiers.ctrl = true,
                "alt" | "option" => modifiers.alt = true,
                "shift" => modifiers.shift = true,
                "super" | "win" | "meta" | "cmd" | "command" => modifiers.win = true,
                "" => return Err(ParseError::UnknownKey(part)),
                key => {
                    let code = key_code(key).ok_or_else(|| ParseError::UnknownKey(key.to_string()))?;
                    if vk.replace(code).is_some() {
                        return Err(ParseError::KeyCount);
                    }
                }
            }
        }
        let vk = vk.ok_or(ParseError::KeyCount)?;
        if modifiers.is_empty() && !(VK_F1..VK_F1 + 24).contains(&vk) {
            return Err(ParseError::NeedsModifier);
        }
        Ok(Self { modifiers, vk })
    }
}

/// Builds the stored form (`ctrl+alt+z`) from a recorded key press, like `acceleratorFrom` in
/// `app/src/lib/hotkey.ts`: letters, digits, function keys and the navigation keys, with a
/// modifier unless it is a function key. `None` for anything else (keep recording).
pub fn record(key: &str, modifiers: Modifiers) -> Option<String> {
    let function = key.strip_prefix('f').is_some_and(|n| n.parse::<u8>().is_ok_and(|n| (1..=24).contains(&n)));
    let plain = key.len() == 1 && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let named = matches!(
        key,
        "space"
            | "up"
            | "down"
            | "left"
            | "right"
            | "enter"
            | "tab"
            | "backspace"
            | "delete"
            | "insert"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
    );
    if !(function || plain || named) || (modifiers.is_empty() && !function) {
        return None;
    }
    let mut parts: Vec<&str> =
        [(modifiers.ctrl, "ctrl"), (modifiers.alt, "alt"), (modifiers.shift, "shift"), (modifiers.win, "super")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
    parts.push(key);
    Some(parts.join("+"))
}

/// One label per key chip: `ctrl+alt+z` → `Ctrl`, `Alt`, `Z` (the key names Windows prints).
pub fn labels(accelerator: &str) -> Vec<String> {
    accelerator
        .split('+')
        .filter(|part| !part.is_empty())
        .map(|part| {
            if part.eq_ignore_ascii_case("super") {
                return "Win".to_string();
            }
            let mut chars = part.chars();
            chars.next().map(|first| first.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
        })
        .collect()
}

/// The digit key held down right now and whether Shift is: GPUI reports Shift+digit as the
/// layout's symbol and drops the Shift, so recording reads the physical key. Only meaningful
/// while the key press is being handled.
pub fn held_digit() -> Option<(char, bool)> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT};
    let down = |vk: i32| unsafe { GetKeyState(vk) } < 0;
    ('0'..='9').find(|&digit| down(digit as i32)).map(|digit| (digit, down(i32::from(VK_SHIFT.0))))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<Accelerator, ParseError> {
        s.parse()
    }

    #[test]
    fn settings_defaults() {
        let a = parse("ctrl+alt+z").unwrap();
        assert_eq!(a.vk, u16::from(b'Z'));
        assert_eq!(a.modifiers, Modifiers { ctrl: true, alt: true, ..Default::default() });
        assert_eq!(a.modifiers.bits(), MOD_CONTROL | MOD_ALT);
        assert_eq!(parse("ctrl+alt+d").unwrap().vk, u16::from(b'D'));
    }

    #[test]
    fn case_spacing_and_aliases() {
        assert_eq!(parse(" Ctrl + Shift + F12 ").unwrap(), parse("control+shift+f12").unwrap());
        let a = parse("super+space").unwrap();
        assert_eq!((a.modifiers.bits(), a.vk), (MOD_WIN, 0x20));
        assert_eq!(parse("win+up").unwrap(), parse("meta+arrowup").unwrap());
        assert_eq!(parse("alt+7").unwrap().vk, u16::from(b'7'));
        assert_eq!(parse("ctrl+numpad3").unwrap().vk, 0x63);
        assert_eq!(parse("alt+`").unwrap().vk, 0xC0);
    }

    #[test]
    fn function_keys_need_no_modifier() {
        assert_eq!(parse("f1").unwrap().vk, VK_F1);
        assert_eq!(parse("F24").unwrap().vk, VK_F1 + 23);
        assert_eq!(parse("f25"), Err(ParseError::UnknownKey("f25".into())));
    }

    #[test]
    fn records_what_the_settings_accept() {
        let ctrl_alt = Modifiers { ctrl: true, alt: true, ..Default::default() };
        assert_eq!(record("z", ctrl_alt).as_deref(), Some("ctrl+alt+z"));
        assert_eq!(record("f5", Modifiers::default()).as_deref(), Some("f5"));
        let all = Modifiers { ctrl: true, alt: true, shift: true, win: true };
        assert_eq!(record("pageup", all).as_deref(), Some("ctrl+alt+shift+super+pageup"));
        assert_eq!(record("z", Modifiers::default()), None);
        assert_eq!(record("escape", ctrl_alt), None);
        assert_eq!(record("!", ctrl_alt), None);
        for accelerator in ["ctrl+alt+z", "super+space", "shift+7", "f12"] {
            assert!(parse(accelerator).is_ok(), "{accelerator}");
        }
    }

    #[test]
    fn chip_labels() {
        assert_eq!(labels("ctrl+alt+z"), ["Ctrl", "Alt", "Z"]);
        assert_eq!(labels("super+pageup"), ["Win", "Pageup"]);
    }

    #[test]
    fn rejects_bad_accelerators() {
        assert_eq!(parse(""), Err(ParseError::Empty));
        assert_eq!(parse("z"), Err(ParseError::NeedsModifier));
        assert_eq!(parse("ctrl+alt"), Err(ParseError::KeyCount));
        assert_eq!(parse("ctrl+a+b"), Err(ParseError::KeyCount));
        assert_eq!(parse("ctrl+hyper"), Err(ParseError::UnknownKey("hyper".into())));
        assert_eq!(parse("ctrl++"), Err(ParseError::UnknownKey(String::new())));
    }
}
