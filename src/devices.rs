use std::{collections::BTreeSet, fs, io, path::Path};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub fingerprint: String,
    pub connected: bool,
    pub keys: BTreeSet<u16>,
    pub phys: String,
    pub uniq: String,
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(256)
        .collect()
}

// sysfs prints native unsigned-long words, most significant word first.
fn capabilities(text: &str, word_bits: usize) -> BTreeSet<u16> {
    let mut keys = BTreeSet::new();
    for (word, value) in text.split_whitespace().rev().enumerate() {
        let Ok(value) = u64::from_str_radix(value, 16) else {
            return BTreeSet::new();
        };
        for bit in 0..word_bits {
            let code = word * word_bits + bit;
            if value & (1_u64 << bit) != 0 && code <= u16::MAX as usize {
                keys.insert(code as u16);
            }
        }
    }
    keys
}

fn stable_parent(path: &Path) -> String {
    let mut parent = std::path::PathBuf::new();
    for component in path.components() {
        let numbered_input = component.as_os_str().to_str().is_some_and(|part| {
            part.strip_prefix("input")
                .or_else(|| part.strip_prefix("event"))
                .is_some_and(|tail| !tail.is_empty() && tail.bytes().all(|b| b.is_ascii_digit()))
        });
        if !numbered_input {
            parent.push(component);
        }
    }
    parent.to_string_lossy().into_owned()
}

pub fn devices() -> io::Result<Vec<Device>> {
    discover(Path::new("/sys/class/input"))
}

fn discover(root: &Path) -> io::Result<Vec<Device>> {
    let mut result = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(suffix) = name.to_str().and_then(|s| s.strip_prefix("event")) else {
            continue;
        };
        if suffix.is_empty() || !suffix.bytes().all(|b| b.is_ascii_digit()) {
            continue;
        }
        let path = entry.path().join("device");
        let name = read_text(&path.join("name"));
        let keys = capabilities(
            &read_text_unbounded(&path.join("capabilities/key")),
            usize::BITS as usize,
        );
        // A and Z distinguish ordinary keyboards from consumer-control interfaces.
        if !keys.contains(&30) || !keys.contains(&44) || name.to_lowercase().contains("keyd") {
            continue;
        }
        let vendor = read_text(&path.join("id/vendor")).to_lowercase();
        let product = read_text(&path.join("id/product")).to_lowercase();
        let valid_id_part = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_hexdigit());
        if !valid_id_part(&vendor) || !valid_id_part(&product) {
            continue;
        }
        let bus = read_text(&path.join("id/bustype"));
        let phys = read_text(&path.join("phys"));
        let uniq = read_text(&path.join("uniq"));
        let parent = fs::canonicalize(&path)
            .map(|p| stable_parent(&p))
            .unwrap_or_default();
        let attachment = if !phys.is_empty() {
            format!("phys:{phys}")
        } else {
            format!("path:{parent}")
        };
        // Some manufacturers reuse serials; retain attachment scope as well.
        let identity = if uniq.is_empty() {
            attachment
        } else {
            format!("uniq:{uniq}/{attachment}")
        };
        let id = format!("{vendor}:{product}");
        result.push(Device {
            fingerprint: format!("{bus}/{id}/{identity}/{name}"),
            id,
            name: if name.is_empty() {
                "Keyboard".into()
            } else {
                name
            },
            connected: true,
            keys,
            phys,
            uniq,
        });
    }
    result.sort_by(|a, b| (&a.name, &a.fingerprint).cmp(&(&b.name, &b.fingerprint)));
    // Only collapse indistinguishable repeated interfaces, never distinct paths/serials.
    result.dedup_by(|a, b| a.fingerprint == b.fingerprint && a.keys == b.keys);
    Ok(result)
}

fn read_text_unbounded(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

pub fn demo_devices() -> Vec<Device> {
    vec![Device {
        id: "0001:0001".into(),
        name: "Demo keyboard (no system changes)".into(),
        fingerprint: "demo/ansi-tkl".into(),
        connected: true,
        keys: (1..=88)
            .chain([
                96, 97, 100, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 125, 126, 127,
            ])
            .collect(),
        phys: "demo".into(),
        uniq: String::new(),
    }]
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static SEQUENCE: AtomicUsize = AtomicUsize::new(0);

    struct Fixture(std::path::PathBuf);
    impl Fixture {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "keylayers-devices-{}-{}",
                std::process::id(),
                SEQUENCE.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn keyboard(&self, event: &str, phys: &str) {
            let path = self.0.join(event).join("device");
            fs::create_dir_all(path.join("capabilities")).unwrap();
            fs::create_dir(path.join("id")).unwrap();
            fs::write(path.join("name"), "Example keyboard\n").unwrap();
            fs::write(path.join("phys"), phys).unwrap();
            fs::write(path.join("id/vendor"), "1234\n").unwrap();
            fs::write(path.join("id/product"), "abcd\n").unwrap();
            fs::write(path.join("capabilities/key"), "100040000000").unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn capability_words_are_native_width_and_complete() {
        assert_eq!(
            capabilities("8000000000000000 1", 64),
            BTreeSet::from([0, 127])
        );
        assert_eq!(capabilities("80000000 1", 32), BTreeSet::from([0, 63]));
        assert!(capabilities("not hex", 64).is_empty());
    }

    #[test]
    fn missing_metadata_is_skipped_and_duplicate_ids_remain_explicit() {
        let f = Fixture::new();
        f.keyboard("event2", "usb-port1/input0");
        f.keyboard("event1", "usb-port2/input0");
        fs::create_dir(f.0.join("event3")).unwrap();
        let found = discover(&f.0).unwrap();
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].id, found[1].id);
        assert_ne!(found[0].fingerprint, found[1].fingerprint);
        assert!(!found[0].fingerprint.contains("event"));
    }

    #[test]
    fn virtual_keyd_device_is_excluded() {
        let f = Fixture::new();
        f.keyboard("event1", "virtual");
        fs::write(f.0.join("event1/device/name"), "keyd virtual keyboard").unwrap();
        assert!(discover(&f.0).unwrap().is_empty());
    }

    #[test]
    fn stable_parent_omits_numbered_input_nodes() {
        assert_eq!(
            stable_parent(Path::new("/devices/usb/input/input45")),
            "/devices/usb/input"
        );
        assert_eq!(
            stable_parent(Path::new("/devices/usb/input/input45/event6")),
            "/devices/usb/input"
        );
    }

    #[test]
    fn reused_serials_do_not_merge_distinct_attachments() {
        let f = Fixture::new();
        f.keyboard("event1", "usb-port1/input0");
        f.keyboard("event2", "usb-port2/input0");
        for event in ["event1", "event2"] {
            fs::write(f.0.join(event).join("device/uniq"), "same-serial").unwrap();
        }
        let before = discover(&f.0).unwrap();
        assert_eq!(before.len(), 2);
        fs::rename(f.0.join("event1"), f.0.join("event9")).unwrap();
        assert_eq!(discover(&f.0).unwrap(), before);
    }
}
