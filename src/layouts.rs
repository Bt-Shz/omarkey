use crate::devices::Device;

/// Geometry is in quarter-key units: four units are one ordinary key width.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    pub code: &'static str,
    pub label: &'static str,
    pub x: u16,
    pub y: u16,
    pub w: u16,
    pub h: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    AnsiTkl,
    IsoTkl,
    AnsiFull,
    IsoFull,
    Ansi60,
}

impl LayoutKind {
    pub const ALL: [Self; 5] = [
        Self::AnsiTkl,
        Self::IsoTkl,
        Self::AnsiFull,
        Self::IsoFull,
        Self::Ansi60,
    ];

    pub fn all() -> &'static [Self] {
        &Self::ALL
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::AnsiTkl => "ansi-tkl",
            Self::IsoTkl => "iso-tkl",
            Self::AnsiFull => "ansi-full",
            Self::IsoFull => "iso-full",
            Self::Ansi60 => "ansi-60",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::AnsiTkl => "ANSI TKL",
            Self::IsoTkl => "ISO TKL",
            Self::AnsiFull => "ANSI full-size",
            Self::IsoFull => "ISO full-size",
            Self::Ansi60 => "ANSI 60% (standard)",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.id() == id)
    }

    pub fn keys(self) -> Vec<Key> {
        let mut keys = Vec::new();
        let iso = matches!(self, Self::IsoTkl | Self::IsoFull);
        let compact = self == Self::Ansi60;
        let offset = if compact { 0 } else { 8 };
        row(
            &mut keys,
            0,
            offset,
            &[
                ("grave", "`", 4),
                ("1", "1", 4),
                ("2", "2", 4),
                ("3", "3", 4),
                ("4", "4", 4),
                ("5", "5", 4),
                ("6", "6", 4),
                ("7", "7", 4),
                ("8", "8", 4),
                ("9", "9", 4),
                ("0", "0", 4),
                ("minus", "-", 4),
                ("equal", "=", 4),
                ("backspace", "Bksp", 8),
            ],
        );
        if compact {
            keys[0].code = "esc";
            keys[0].label = "Esc";
        }
        row(
            &mut keys,
            0,
            offset + 4,
            &[
                ("tab", "Tab", 6),
                ("q", "Q", 4),
                ("w", "W", 4),
                ("e", "E", 4),
                ("r", "R", 4),
                ("t", "T", 4),
                ("y", "Y", 4),
                ("u", "U", 4),
                ("i", "I", 4),
                ("o", "O", 4),
                ("p", "P", 4),
                ("leftbrace", "[", 4),
                ("rightbrace", "]", 4),
            ],
        );
        if iso {
            keys.push(Key {
                code: "enter",
                label: "Enter",
                x: 54,
                y: offset + 4,
                w: 6,
                h: 8,
            });
        } else {
            row(&mut keys, 54, offset + 4, &[("backslash", "\\", 6)]);
        }
        row(
            &mut keys,
            0,
            offset + 8,
            &[
                ("capslock", "Caps", 7),
                ("a", "A", 4),
                ("s", "S", 4),
                ("d", "D", 4),
                ("f", "F", 4),
                ("g", "G", 4),
                ("h", "H", 4),
                ("j", "J", 4),
                ("k", "K", 4),
                ("l", "L", 4),
                ("semicolon", ";", 4),
                ("apostrophe", "'", 4),
            ],
        );
        if iso {
            row(&mut keys, 51, offset + 8, &[("backslash", "\\", 3)]);
        } else {
            row(&mut keys, 51, offset + 8, &[("enter", "Enter", 9)]);
        }
        if iso {
            row(
                &mut keys,
                0,
                offset + 12,
                &[("leftshift", "Shift", 5), ("102nd", "<> ", 4)],
            );
        } else {
            row(&mut keys, 0, offset + 12, &[("leftshift", "Shift", 9)]);
        }
        row(
            &mut keys,
            9,
            offset + 12,
            &[
                ("z", "Z", 4),
                ("x", "X", 4),
                ("c", "C", 4),
                ("v", "V", 4),
                ("b", "B", 4),
                ("n", "N", 4),
                ("m", "M", 4),
                ("comma", ",", 4),
                ("dot", ".", 4),
                ("slash", "/", 4),
                ("rightshift", "Shift", 11),
            ],
        );
        row(
            &mut keys,
            0,
            offset + 16,
            &[
                ("leftcontrol", "Ctrl", 5),
                ("leftmeta", "Super", 5),
                ("leftalt", "Alt", 5),
                ("space", "Space", 25),
                ("rightalt", "RAlt", 5),
                ("rightmeta", "Super", 5),
                ("compose", "Menu", 5),
                ("rightcontrol", "Ctrl", 5),
            ],
        );
        if !compact {
            row(&mut keys, 0, 0, &[("esc", "Esc", 4)]);
            for (i, (code, label)) in [
                ("f1", "F1"),
                ("f2", "F2"),
                ("f3", "F3"),
                ("f4", "F4"),
                ("f5", "F5"),
                ("f6", "F6"),
                ("f7", "F7"),
                ("f8", "F8"),
                ("f9", "F9"),
                ("f10", "F10"),
                ("f11", "F11"),
                ("f12", "F12"),
            ]
            .into_iter()
            .enumerate()
            {
                row(
                    &mut keys,
                    8 + i as u16 * 4 + (i as u16 / 4) * 2,
                    0,
                    &[(code, label, 4)],
                );
            }
            row(
                &mut keys,
                62,
                0,
                &[
                    ("sysrq", "Prt", 4),
                    ("scrolllock", "Scr", 4),
                    ("pause", "Pse", 4),
                ],
            );
            row(
                &mut keys,
                62,
                8,
                &[
                    ("insert", "Ins", 4),
                    ("home", "Home", 4),
                    ("pageup", "PgUp", 4),
                ],
            );
            row(
                &mut keys,
                62,
                12,
                &[
                    ("delete", "Del", 4),
                    ("end", "End", 4),
                    ("pagedown", "PgDn", 4),
                ],
            );
            row(&mut keys, 66, 20, &[("up", "Up", 4)]);
            row(
                &mut keys,
                62,
                24,
                &[
                    ("left", "Left", 4),
                    ("down", "Down", 4),
                    ("right", "Right", 4),
                ],
            );
        }
        if matches!(self, Self::AnsiFull | Self::IsoFull) {
            row(
                &mut keys,
                78,
                8,
                &[
                    ("numlock", "Num", 4),
                    ("kpslash", "/", 4),
                    ("kpasterisk", "*", 4),
                    ("kpminus", "-", 4),
                ],
            );
            row(
                &mut keys,
                78,
                12,
                &[("kp7", "7", 4), ("kp8", "8", 4), ("kp9", "9", 4)],
            );
            keys.push(Key {
                code: "kpplus",
                label: "+",
                x: 90,
                y: 12,
                w: 4,
                h: 8,
            });
            row(
                &mut keys,
                78,
                16,
                &[("kp4", "4", 4), ("kp5", "5", 4), ("kp6", "6", 4)],
            );
            row(
                &mut keys,
                78,
                20,
                &[("kp1", "1", 4), ("kp2", "2", 4), ("kp3", "3", 4)],
            );
            keys.push(Key {
                code: "kpenter",
                label: "Enter",
                x: 90,
                y: 20,
                w: 4,
                h: 8,
            });
            row(&mut keys, 78, 24, &[("kp0", "0", 8), ("kpdot", ".", 4)]);
        }
        keys
    }
}

fn row(keys: &mut Vec<Key>, mut x: u16, y: u16, values: &[(&'static str, &'static str, u16)]) {
    for &(code, label, w) in values {
        keys.push(Key {
            code,
            label,
            x,
            y,
            w,
            h: 4,
        });
        x += w;
    }
}

/// Capabilities can suggest a generic form factor, never certify its geometry.
pub fn suggest(device: &Device) -> (LayoutKind, &'static str) {
    let iso = device.keys.contains(&86);
    let numpad = [71, 72, 73, 75, 76, 77, 79, 80, 81, 82]
        .into_iter()
        .all(|key| device.keys.contains(&key));
    let kind = match (iso, numpad) {
        (true, true) => LayoutKind::IsoFull,
        (true, false) => LayoutKind::IsoTkl,
        (false, true) => LayoutKind::AnsiFull,
        (false, false) => LayoutKind::AnsiTkl,
    };
    (kind, "generic approximation")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn templates_have_unique_keys_and_nonoverlapping_rectangles() {
        for kind in LayoutKind::ALL {
            let keys = kind.keys();
            let mut codes = BTreeSet::new();
            for (i, a) in keys.iter().enumerate() {
                assert!(codes.insert(a.code), "duplicate {} in {:?}", a.code, kind);
                assert!(a.w > 0 && a.h > 0 && a.x + a.w <= 94 && a.y + a.h <= 28);
                for b in &keys[i + 1..] {
                    assert!(
                        !(a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h),
                        "overlap {} / {} in {:?}",
                        a.code,
                        b.code,
                        kind
                    );
                }
            }
            assert!(keys.iter().any(|key| key.code == "rightalt"));
            assert_eq!(LayoutKind::from_id(kind.id()), Some(kind));
        }
    }

    #[test]
    fn iso_and_full_size_are_only_approximate_suggestions() {
        let mut device = crate::devices::demo_devices().remove(0);
        device.keys.clear();
        assert_eq!(
            suggest(&device),
            (LayoutKind::AnsiTkl, "generic approximation")
        );
        device
            .keys
            .extend([86, 71, 72, 73, 75, 76, 77, 79, 80, 81, 82]);
        assert_eq!(suggest(&device).0, LayoutKind::IsoFull);
    }
}
