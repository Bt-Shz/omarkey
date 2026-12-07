use crate::{
    devices::Device,
    layouts::{self, LayoutKind},
};
use omarchy_keylayers::{MODIFIER_KEYS, NAMED_KEYS, valid_hold};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyCategory {
    All,
    Modifiers,
    AlphaNum,
    Navigation,
    Punctuation,
    Function,
    NumpadMedia,
}

impl KeyCategory {
    pub const ALL: [Self; 7] = [
        Self::All,
        Self::Modifiers,
        Self::AlphaNum,
        Self::Navigation,
        Self::Punctuation,
        Self::Function,
        Self::NumpadMedia,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Modifiers => "Modifiers",
            Self::AlphaNum => "Letters & 0-9",
            Self::Navigation => "Navigation",
            Self::Punctuation => "Symbols & Control",
            Self::Function => "F-Keys",
            Self::NumpadMedia => "Numpad & Media",
        }
    }
}

#[derive(Clone, Debug)]
pub struct KeyChoice {
    pub code: String,
    pub name: String,
    pub is_modifier: bool,
    pub category: KeyCategory,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutSource {
    UserSelected,
    GenericSuggestion,
    DemoTemplate,
}

impl LayoutSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::UserSelected => "Saved preference",
            Self::GenericSuggestion => "Generic approximation",
            Self::DemoTemplate => "Demo template",
        }
    }
}

pub fn effective_layout(
    device: Option<&Device>,
    preferences: &BTreeMap<String, String>,
    demo: bool,
) -> (LayoutKind, LayoutSource) {
    let Some(device) = device else {
        return (LayoutKind::AnsiTkl, LayoutSource::GenericSuggestion);
    };
    if let Some(kind) = preferences
        .get(&device.fingerprint)
        .and_then(|id| LayoutKind::from_id(id))
    {
        return (kind, LayoutSource::UserSelected);
    }
    if demo {
        return (LayoutKind::AnsiTkl, LayoutSource::DemoTemplate);
    }
    let (kind, _) = layouts::suggest(device);
    (kind, LayoutSource::GenericSuggestion)
}

pub fn is_modifier(key: &str) -> bool {
    MODIFIER_KEYS.contains(&key)
}

pub fn key_name(key: &str) -> String {
    match key {
        "leftcontrol" => "Left Ctrl",
        "rightcontrol" => "Right Ctrl",
        "leftalt" => "Left Alt",
        "rightalt" => "Right Alt",
        "leftshift" => "Left Shift",
        "rightshift" => "Right Shift",
        "leftmeta" => "Left Super",
        "rightmeta" => "Right Super",
        "capslock" => "Caps Lock",
        "numlock" => "Num Lock",
        "scrolllock" => "Scroll Lock",
        "sysrq" | "printscreen" => "Print Screen",
        "pause" => "Pause",
        "space" => "Space",
        "enter" => "Enter",
        "esc" => "Escape",
        "backspace" => "Backspace",
        "tab" => "Tab",
        "pageup" => "Page Up",
        "pagedown" => "Page Down",
        "home" => "Home",
        "end" => "End",
        "insert" => "Insert",
        "delete" => "Delete",
        "up" => "Up Arrow",
        "down" => "Down Arrow",
        "left" => "Left Arrow",
        "right" => "Right Arrow",
        "minus" => "Minus (-)",
        "equal" => "Equal (=)",
        "leftbrace" => "Left Bracket ([)",
        "rightbrace" => "Right Bracket (])",
        "semicolon" => "Semicolon (;)",
        "apostrophe" => "Apostrophe (')",
        "grave" => "Grave (`)",
        "backslash" => "Backslash (\\)",
        "comma" => "Comma (,)",
        "dot" => "Period (.)",
        "slash" => "Slash (/)",
        "102nd" => "ISO Extra Key (<>)",
        "compose" => "Menu / Compose",
        "kpenter" => "Numpad Enter",
        "kpplus" => "Numpad +",
        "kpminus" => "Numpad -",
        "kpslash" => "Numpad /",
        "kpasterisk" => "Numpad *",
        "kpdot" => "Numpad .",
        "kpequal" => "Numpad =",
        "kp0" => "Numpad 0",
        "kp1" => "Numpad 1",
        "kp2" => "Numpad 2",
        "kp3" => "Numpad 3",
        "kp4" => "Numpad 4",
        "kp5" => "Numpad 5",
        "kp6" => "Numpad 6",
        "kp7" => "Numpad 7",
        "kp8" => "Numpad 8",
        "kp9" => "Numpad 9",
        "mute" => "Mute",
        "volumedown" => "Volume Down",
        "volumeup" => "Volume Up",
        "playpause" => "Play / Pause",
        "previoussong" => "Previous Track",
        "nextsong" => "Next Track",
        other => return other.to_uppercase(),
    }
    .into()
}

pub fn short_cap_label(key: &str) -> String {
    match key {
        "leftcontrol" => "LCtrl",
        "rightcontrol" => "RCtrl",
        "leftalt" => "LAlt",
        "rightalt" => "RAlt",
        "leftshift" => "LShft",
        "rightshift" => "RShft",
        "leftmeta" => "LSupr",
        "rightmeta" => "RSupr",
        "capslock" => "Caps",
        "numlock" => "NumLk",
        "scrolllock" => "ScrLk",
        "sysrq" => "PrtSc",
        "pause" => "Pause",
        "space" => "Space",
        "enter" => "Enter",
        "esc" => "Esc",
        "backspace" => "Bksp",
        "tab" => "Tab",
        "pageup" => "PgUp",
        "pagedown" => "PgDn",
        "home" => "Home",
        "end" => "End",
        "insert" => "Ins",
        "delete" => "Del",
        "up" => "Up",
        "down" => "Down",
        "left" => "Left",
        "right" => "Right",
        "minus" => "-",
        "equal" => "=",
        "leftbrace" => "[",
        "rightbrace" => "]",
        "semicolon" => ";",
        "apostrophe" => "'",
        "grave" => "`",
        "backslash" => "\\",
        "comma" => ",",
        "dot" => ".",
        "slash" => "/",
        "102nd" => "<>",
        "compose" => "Menu",
        "kpenter" => "NEnt",
        "kpplus" => "N+",
        "kpminus" => "N-",
        "kpslash" => "N/",
        "kpasterisk" => "N*",
        "kpdot" => "N.",
        "kpequal" => "N=",
        "kp0" => "N0",
        "kp1" => "N1",
        "kp2" => "N2",
        "kp3" => "N3",
        "kp4" => "N4",
        "kp5" => "N5",
        "kp6" => "N6",
        "kp7" => "N7",
        "kp8" => "N8",
        "kp9" => "N9",
        "mute" => "Mute",
        "volumedown" => "Vol-",
        "volumeup" => "Vol+",
        "playpause" => "Play",
        "previoussong" => "Prev",
        "nextsong" => "Next",
        other => return other.to_uppercase(),
    }
    .into()
}

fn categorize(key: &str) -> KeyCategory {
    if is_modifier(key) {
        KeyCategory::Modifiers
    } else if key.len() == 1
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    {
        KeyCategory::AlphaNum
    } else if matches!(
        key,
        "left"
            | "right"
            | "up"
            | "down"
            | "home"
            | "end"
            | "pageup"
            | "pagedown"
            | "insert"
            | "delete"
    ) {
        KeyCategory::Navigation
    } else if key.starts_with('f') && key[1..].bytes().all(|b| b.is_ascii_digit()) {
        KeyCategory::Function
    } else if key.starts_with("kp")
        || matches!(
            key,
            "numlock"
                | "mute"
                | "volumedown"
                | "volumeup"
                | "playpause"
                | "previoussong"
                | "nextsong"
        )
    {
        KeyCategory::NumpadMedia
    } else {
        KeyCategory::Punctuation
    }
}

pub fn all_key_choices() -> Vec<KeyChoice> {
    let mut codes: Vec<String> = Vec::new();
    for &k in MODIFIER_KEYS {
        codes.push(k.to_string());
    }
    for c in 'a'..='z' {
        codes.push(c.to_string());
    }
    for c in '0'..='9' {
        codes.push(c.to_string());
    }
    for &k in NAMED_KEYS {
        if !MODIFIER_KEYS.contains(&k) {
            codes.push(k.to_string());
        }
    }
    codes
        .into_iter()
        .map(|code| {
            let category = categorize(&code);
            let is_mod = is_modifier(&code);
            let name = key_name(&code);
            KeyChoice {
                code,
                name,
                is_modifier: is_mod,
                category,
            }
        })
        .collect()
}

pub fn hold_key_choices() -> Vec<KeyChoice> {
    all_key_choices()
        .into_iter()
        .filter(|c| valid_hold(&c.code))
        .collect()
}

pub fn egui_key_to_keyd(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::A => "a",
        Key::B => "b",
        Key::C => "c",
        Key::D => "d",
        Key::E => "e",
        Key::F => "f",
        Key::G => "g",
        Key::H => "h",
        Key::I => "i",
        Key::J => "j",
        Key::K => "k",
        Key::L => "l",
        Key::M => "m",
        Key::N => "n",
        Key::O => "o",
        Key::P => "p",
        Key::Q => "q",
        Key::R => "r",
        Key::S => "s",
        Key::T => "t",
        Key::U => "u",
        Key::V => "v",
        Key::W => "w",
        Key::X => "x",
        Key::Y => "y",
        Key::Z => "z",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::Escape => "esc",
        Key::Tab => "tab",
        Key::Backspace => "backspace",
        Key::Enter => "enter",
        Key::Space => "space",
        Key::Insert => "insert",
        Key::Delete => "delete",
        Key::Home => "home",
        Key::End => "end",
        Key::PageUp => "pageup",
        Key::PageDown => "pagedown",
        Key::ArrowLeft => "left",
        Key::ArrowRight => "right",
        Key::ArrowUp => "up",
        Key::ArrowDown => "down",
        Key::Minus => "minus",
        Key::Equals => "equal",
        Key::OpenBracket => "leftbrace",
        Key::CloseBracket => "rightbrace",
        Key::Semicolon => "semicolon",
        Key::Quote => "apostrophe",
        Key::Backtick => "grave",
        Key::Backslash => "backslash",
        Key::Comma => "comma",
        Key::Period => "dot",
        Key::Slash => "slash",
        Key::F1 => "f1",
        Key::F2 => "f2",
        Key::F3 => "f3",
        Key::F4 => "f4",
        Key::F5 => "f5",
        Key::F6 => "f6",
        Key::F7 => "f7",
        Key::F8 => "f8",
        Key::F9 => "f9",
        Key::F10 => "f10",
        Key::F11 => "f11",
        Key::F12 => "f12",
        Key::F13 => "f13",
        Key::F14 => "f14",
        Key::F15 => "f15",
        Key::F16 => "f16",
        Key::F17 => "f17",
        Key::F18 => "f18",
        Key::F19 => "f19",
        Key::F20 => "f20",
        Key::F21 => "f21",
        Key::F22 => "f22",
        Key::F23 => "f23",
        Key::F24 => "f24",
        Key::ShiftLeft => "leftshift",
        Key::ShiftRight => "rightshift",
        Key::ControlLeft => "leftcontrol",
        Key::ControlRight => "rightcontrol",
        Key::AltLeft => "leftalt",
        Key::AltRight => "rightalt",
        Key::SuperLeft => "leftmeta",
        Key::SuperRight => "rightmeta",
        Key::CapsLock => "capslock",
        Key::NumLock => "numlock",
        Key::ScrollLock => "scrolllock",
        Key::PrintScreen => "sysrq",
        Key::Pause => "pause",
        Key::Menu => "compose",
        Key::IntlBackslash => "102nd",
        Key::MediaPlayPause => "playpause",
        Key::MediaTrackNext => "nextsong",
        Key::MediaTrackPrevious => "previoussong",
        Key::AudioVolumeMute => "mute",
        Key::AudioVolumeDown => "volumedown",
        Key::AudioVolumeUp => "volumeup",
        _ => return None,
    })
}
