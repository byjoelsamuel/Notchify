//! Global hotkey: parsing a human-readable combination, and registering it.
//!
//! The parsing is portable and tested because it is the part that goes wrong. A
//! combination arrives from a config file as text the user typed, so every branch here
//! is reachable from a bad string, and a silent failure means a hotkey that simply does
//! not work with nothing to say why.

#[cfg(windows)]
mod win;

#[cfg(windows)]
pub use win::HotkeyBridge;

#[cfg(not(windows))]
mod stub;

#[cfg(not(windows))]
pub use stub::HotkeyBridge;

// Win32 modifier bits, named here so the portable half does not depend on the windows
// crate for four constants.
pub const MOD_ALT: u32 = 0x0001;
pub const MOD_CONTROL: u32 = 0x0002;
pub const MOD_SHIFT: u32 = 0x0004;
pub const MOD_WIN: u32 = 0x0008;
/// Without this a held hotkey repeats at the keyboard's repeat rate, which for a toggle
/// means the panel flickering open and shut.
pub const MOD_NOREPEAT: u32 = 0x4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    /// Win32 modifier bits, without `MOD_NOREPEAT`, which registration adds.
    pub mods: u32,
    /// Virtual key code.
    pub vk: u32,
}

/// Parses a combination such as `Alt+Space` or `Ctrl+Shift+N`.
///
/// Returns None for anything that would not register: no key, two keys, an unknown key
/// name, or modifiers alone. A combination with no modifier at all is also rejected —
/// `RegisterHotKey` accepts it, and it would swallow that key system-wide.
pub fn parse(spec: &str) -> Option<Hotkey> {
    let mut mods = 0u32;
    let mut key: Option<u32> = None;

    for part in spec.split('+') {
        let part = part.trim();
        if part.is_empty() {
            return None;
        }
        match modifier(part) {
            Some(bit) => {
                // A repeated modifier is a typo, not an intent worth guessing at.
                if mods & bit != 0 {
                    return None;
                }
                mods |= bit;
            }
            None => {
                if key.is_some() {
                    return None;
                }
                key = Some(virtual_key(part)?);
            }
        }
    }

    match (mods, key) {
        (0, _) | (_, None) => None,
        (mods, Some(vk)) => Some(Hotkey { mods, vk }),
    }
}

/// The canonical spelling of a combination, for writing back to the config file.
pub fn format(hotkey: Hotkey) -> String {
    let mut parts: Vec<&str> = Vec::new();
    // Fixed order, so the same combination always reads the same way regardless of how
    // it was typed.
    if hotkey.mods & MOD_CONTROL != 0 {
        parts.push("Ctrl");
    }
    if hotkey.mods & MOD_ALT != 0 {
        parts.push("Alt");
    }
    if hotkey.mods & MOD_SHIFT != 0 {
        parts.push("Shift");
    }
    if hotkey.mods & MOD_WIN != 0 {
        parts.push("Win");
    }

    let key = key_name(hotkey.vk);
    let mut out = parts.join("+");
    if !out.is_empty() {
        out.push('+');
    }
    out.push_str(&key);
    out
}

fn modifier(name: &str) -> Option<u32> {
    match name.to_ascii_lowercase().as_str() {
        "ctrl" | "control" => Some(MOD_CONTROL),
        "alt" => Some(MOD_ALT),
        "shift" => Some(MOD_SHIFT),
        "win" | "super" | "meta" => Some(MOD_WIN),
        _ => None,
    }
}

fn virtual_key(name: &str) -> Option<u32> {
    let lower = name.to_ascii_lowercase();

    if lower.len() == 1 {
        let c = lower.as_bytes()[0];
        if c.is_ascii_alphabetic() {
            return Some(u32::from(c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(u32::from(c));
        }
        return None;
    }

    if let Some(digits) = lower.strip_prefix('f') {
        if let Ok(n) = digits.parse::<u32>() {
            // VK_F1 through VK_F24 are contiguous from 0x70.
            if (1..=24).contains(&n) {
                return Some(0x70 + n - 1);
            }
            return None;
        }
    }

    Some(match lower.as_str() {
        "space" => 0x20,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "tab" => 0x09,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "left" => 0x25,
        "up" => 0x26,
        "right" => 0x27,
        "down" => 0x28,
        _ => return None,
    })
}

fn key_name(vk: u32) -> String {
    match vk {
        0x30..=0x39 => ((vk as u8) as char).to_string(),
        0x41..=0x5A => ((vk as u8) as char).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x20 => "Space".into(),
        0x0D => "Enter".into(),
        0x1B => "Esc".into(),
        0x09 => "Tab".into(),
        0x08 => "Backspace".into(),
        0x2E => "Delete".into(),
        0x2D => "Insert".into(),
        0x24 => "Home".into(),
        0x23 => "End".into(),
        0x21 => "PageUp".into(),
        0x22 => "PageDown".into(),
        0x25 => "Left".into(),
        0x26 => "Up".into(),
        0x27 => "Right".into(),
        0x28 => "Down".into(),
        other => format!("0x{other:02X}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_combination_parses() {
        let h = parse("Alt+Space").unwrap();
        assert_eq!(h.mods, MOD_ALT);
        assert_eq!(h.vk, 0x20);
    }

    #[test]
    fn modifiers_combine_in_any_order() {
        let a = parse("Ctrl+Shift+N").unwrap();
        let b = parse("shift+ctrl+n").unwrap();
        assert_eq!(a, b);
        assert_eq!(a.mods, MOD_CONTROL | MOD_SHIFT);
        assert_eq!(a.vk, u32::from(b'N'));
    }

    #[test]
    fn whitespace_around_parts_is_ignored() {
        assert_eq!(parse(" Ctrl + Alt + Delete "), parse("Ctrl+Alt+Delete"));
    }

    #[test]
    fn function_keys_map_to_the_contiguous_block() {
        assert_eq!(parse("Ctrl+F1").unwrap().vk, 0x70);
        assert_eq!(parse("Ctrl+F12").unwrap().vk, 0x7B);
        assert_eq!(parse("Ctrl+F24").unwrap().vk, 0x87);
        // Off the end of the block: VK_F24 is the last one.
        assert_eq!(parse("Ctrl+F25"), None);
        assert_eq!(parse("Ctrl+F0"), None);
    }

    #[test]
    fn a_combination_without_a_modifier_is_rejected() {
        // RegisterHotKey would accept this and then swallow the key system-wide.
        assert_eq!(parse("Space"), None);
        assert_eq!(parse("N"), None);
    }

    #[test]
    fn modifiers_alone_are_rejected() {
        assert_eq!(parse("Ctrl"), None);
        assert_eq!(parse("Ctrl+Alt"), None);
    }

    #[test]
    fn two_keys_are_rejected() {
        assert_eq!(parse("Ctrl+A+B"), None);
    }

    #[test]
    fn a_repeated_modifier_is_rejected() {
        assert_eq!(parse("Ctrl+Ctrl+A"), None);
    }

    #[test]
    fn malformed_input_does_not_panic_or_half_parse() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("+"), None);
        assert_eq!(parse("Alt+"), None);
        assert_eq!(parse("+Space"), None);
        assert_eq!(parse("Alt+NotAKey"), None);
        assert_eq!(parse("Alt+;"), None);
    }

    #[test]
    fn formatting_round_trips() {
        for spec in ["Alt+Space", "Ctrl+Shift+N", "Ctrl+Alt+Delete", "Win+F12", "Ctrl+1"] {
            let parsed = parse(spec).unwrap();
            assert_eq!(format(parsed), spec, "round trip of {spec}");
            assert_eq!(parse(&format(parsed)), Some(parsed));
        }
    }

    #[test]
    fn formatting_normalises_order_and_case() {
        let parsed = parse("shift+win+alt+ctrl+a").unwrap();
        assert_eq!(format(parsed), "Ctrl+Alt+Shift+Win+A");
    }

    #[test]
    fn an_unnamed_key_formats_as_its_code_and_does_not_round_trip() {
        // Not reachable through `parse`, but a config file edited by hand can produce a
        // Hotkey this way, and the formatter must not panic on it.
        assert_eq!(format(Hotkey { mods: MOD_ALT, vk: 0xBA }), "Alt+0xBA");
    }
}
