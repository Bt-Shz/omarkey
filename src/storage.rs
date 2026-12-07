use omarchy_keylayers::{
    Assignment, Config, FORMAT_VERSION, MAX_DRAFT_BYTES, Profile, parse_config, validate_draft,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

const PREFERENCES_VERSION: u32 = 1;
static TEMP_SEQ: AtomicUsize = AtomicUsize::new(0);

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    version: u32,
    layouts: BTreeMap<String, String>,
}

#[derive(Serialize)]
struct PreferencesRef<'a> {
    version: u32,
    layouts: &'a BTreeMap<String, String>,
}

/// Returns the configuration directory, isolating demo data under `demo/`.
pub fn config_dir(demo: bool) -> Result<PathBuf, String> {
    config_dir_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        demo,
    )
}

fn config_dir_from(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    demo: bool,
) -> Result<PathBuf, String> {
    let base = match xdg_config_home.filter(|p| !p.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => {
            let home = home
                .filter(|p| !p.is_empty())
                .ok_or_else(|| "HOME missing".to_string())?;
            PathBuf::from(home).join(".config")
        }
    }
    .join("omarchy-keylayers");
    Ok(if demo { base.join("demo") } else { base })
}

/// Returns the default configuration used for an uninitialized demo session.
pub fn demo_config() -> Config {
    Config {
        version: FORMAT_VERSION,
        assignments: vec![Assignment {
            device: "0001:0001".into(),
            profile: Profile {
                version: FORMAT_VERSION,
                name: "My keyboard".into(),
                mappings: BTreeMap::from([
                    ("capslock".into(), "leftcontrol".into()),
                    ("rightalt".into(), "rightcontrol".into()),
                ]),
                layers: Vec::new(),
            },
        }],
    }
}

/// Loads `config.toml` from the live or demo configuration directory.
pub fn load(demo: bool) -> Result<Config, String> {
    load_at(&config_dir(demo)?.join("config.toml"), demo)
}

fn load_at(path: &Path, demo: bool) -> Result<Config, String> {
    let Some(text) =
        read_bounded_utf8(path, MAX_DRAFT_BYTES, "Configuration exceeds 64 KiB limit")?
    else {
        return Ok(if demo {
            demo_config()
        } else {
            Config::default()
        });
    };
    parse_config(&text)
}

/// Validates and atomically saves `cfg` to `config.toml`, preserving v1/v2 migration backups.
pub fn save(cfg: &Config, demo: bool) -> Result<(), String> {
    save_at(&config_dir(demo)?.join("config.toml"), cfg)
}

fn save_at(path: &Path, cfg: &Config) -> Result<(), String> {
    validate_draft(cfg)?;
    let text = toml::to_string_pretty(cfg).map_err(|e| e.to_string())?;
    if text.len() > MAX_DRAFT_BYTES {
        return Err("Draft exceeds 64 KiB; reduce layers or mappings before saving".into());
    }
    preserve_legacy_backup(path)?;
    write_atomic(
        path,
        &text,
        "Draft exceeds 64 KiB; reduce layers or mappings before saving",
    )
}

/// Loads UI layout preferences from `ui.toml` in the live or demo directory.
pub fn load_preferences(demo: bool) -> Result<BTreeMap<String, String>, String> {
    load_preferences_at(&config_dir(demo)?.join("ui.toml"))
}

fn load_preferences_at(path: &Path) -> Result<BTreeMap<String, String>, String> {
    let Some(text) =
        read_bounded_utf8(path, MAX_DRAFT_BYTES, "UI preferences exceed 64 KiB limit")?
    else {
        return Ok(BTreeMap::new());
    };
    let prefs: Preferences = toml::from_str(&text).map_err(|e| e.to_string())?;
    if prefs.version != PREFERENCES_VERSION {
        return Err("Unsupported UI preferences".into());
    }
    Ok(prefs.layouts)
}

/// Atomically saves UI layout preferences to `ui.toml` in the live or demo directory.
pub fn save_preferences(layouts: &BTreeMap<String, String>, demo: bool) -> Result<(), String> {
    save_preferences_at(&config_dir(demo)?.join("ui.toml"), layouts)
}

fn save_preferences_at(path: &Path, layouts: &BTreeMap<String, String>) -> Result<(), String> {
    let text = toml::to_string_pretty(&PreferencesRef {
        version: PREFERENCES_VERSION,
        layouts,
    })
    .map_err(|e| e.to_string())?;
    write_atomic(path, &text, "UI preferences exceed 64 KiB limit")
}

fn read_bounded_utf8(
    path: &Path,
    limit: usize,
    too_large_msg: &str,
) -> Result<Option<String>, String> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let mut bytes = Vec::new();
    file.take((limit as u64).saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    if bytes.len() > limit {
        return Err(too_large_msg.to_string());
    }
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|e| e.to_string())
}

fn preserve_legacy_backup(path: &Path) -> Result<(), String> {
    let Some(original) =
        read_bounded_utf8(path, MAX_DRAFT_BYTES, "Configuration exceeds 64 KiB limit")?
    else {
        return Ok(());
    };
    let value: toml::Value = toml::from_str(&original).map_err(|e| e.to_string())?;
    let Some(version) = value.get("version").and_then(toml::Value::as_integer) else {
        return Ok(());
    };
    if !(1..i64::from(FORMAT_VERSION)).contains(&version) {
        return Ok(());
    }
    let backup = path.with_file_name(format!("config.v{version}.backup.toml"));
    match OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&backup)
    {
        Ok(mut file) => {
            let result = (|| -> io::Result<()> {
                file.write_all(original.as_bytes())?;
                file.sync_all()?;
                drop(file);
                if let Some(dir) = backup.parent().filter(|p| !p.as_os_str().is_empty()) {
                    sync_dir(dir)?;
                }
                Ok(())
            })();
            if let Err(err) = result {
                let _ = fs::remove_file(&backup);
                return Err(err.to_string());
            }
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            let existing = read_bounded_utf8(
                &backup,
                MAX_DRAFT_BYTES,
                "Existing backup exceeds 64 KiB limit",
            )?
            .ok_or_else(|| format!("Backup disappeared while checking v{version}"))?;
            if existing != original {
                return Err(format!(
                    "A different v{version} backup already exists; preserve it before saving"
                ));
            }
        }
        Err(e) => return Err(e.to_string()),
    }
    Ok(())
}

fn write_atomic(path: &Path, text: &str, too_large_msg: &str) -> Result<(), String> {
    if text.len() > MAX_DRAFT_BYTES {
        return Err(too_large_msg.to_string());
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| "Missing configuration directory".to_string())?;
    fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let name = path
        .file_name()
        .ok_or_else(|| "Missing filename".to_string())?
        .to_string_lossy();
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!("{name}.{}.{seq}.tmp", std::process::id()));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)
        .map_err(|e| e.to_string())?;
    let result = (|| -> io::Result<()> {
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)?;
        sync_dir(dir)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| e.to_string())
}

fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarchy_keylayers::validate;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "keylayers-storage-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn config_dir_resolves_xdg_home_fallback_and_demo_isolation() {
        let dir = TempDir::new("xdg");
        let xdg = dir.path().join("xdg");
        let home = dir.path().join("home");

        assert_eq!(
            config_dir_from(Some(xdg.as_os_str()), Some(home.as_os_str()), false).unwrap(),
            xdg.join("omarchy-keylayers")
        );
        assert_eq!(
            config_dir_from(Some(xdg.as_os_str()), Some(home.as_os_str()), true).unwrap(),
            xdg.join("omarchy-keylayers").join("demo")
        );
        assert_eq!(
            config_dir_from(Some(OsStr::new("")), Some(home.as_os_str()), false).unwrap(),
            home.join(".config").join("omarchy-keylayers")
        );
        assert_eq!(
            config_dir_from(None, Some(home.as_os_str()), true).unwrap(),
            home.join(".config").join("omarchy-keylayers").join("demo")
        );
        assert!(config_dir_from(None, None, false).is_err());
        assert!(config_dir_from(Some(OsStr::new("")), Some(OsStr::new("")), true).is_err());

        if let Ok(live) = config_dir(false) {
            assert_eq!(config_dir(true).unwrap(), live.join("demo"));
        }
    }

    #[test]
    fn missing_configs_return_distinct_live_and_demo_defaults_without_writing() {
        let dir = TempDir::new("defaults");
        let live_cfg = dir.path().join("omarchy-keylayers").join("config.toml");
        let demo_cfg = dir
            .path()
            .join("omarchy-keylayers")
            .join("demo")
            .join("config.toml");

        let live = load_at(&live_cfg, false).unwrap();
        assert_eq!(live, Config::default());
        assert!(!live_cfg.exists());

        let demo = load_at(&demo_cfg, true).unwrap();
        assert_eq!(demo, demo_config());
        assert_eq!(demo.assignments.len(), 1);
        assert!(validate(&demo).is_ok());
        assert!(!demo_cfg.exists());
    }

    #[test]
    fn save_and_load_keep_live_and_demo_isolated() {
        let dir = TempDir::new("isolated");
        let base = config_dir_from(Some(dir.path().as_os_str()), None, false).unwrap();
        let demo_base = config_dir_from(Some(dir.path().as_os_str()), None, true).unwrap();
        let live_path = base.join("config.toml");
        let demo_path = demo_base.join("config.toml");

        let mut custom_demo = demo_config();
        custom_demo.assignments[0].profile.name = "Custom demo".into();
        save_at(&demo_path, &custom_demo).unwrap();

        assert_eq!(load_at(&demo_path, true).unwrap(), custom_demo);
        assert_eq!(load_at(&live_path, false).unwrap(), Config::default());
        assert!(!live_path.exists());

        let live_cfg = Config {
            version: FORMAT_VERSION,
            assignments: vec![Assignment {
                device: "1234:5678".into(),
                profile: Profile {
                    version: FORMAT_VERSION,
                    name: "Work".into(),
                    mappings: BTreeMap::from([("capslock".into(), "esc".into())]),
                    layers: Vec::new(),
                },
            }],
        };
        save_at(&live_path, &live_cfg).unwrap();

        assert_eq!(load_at(&live_path, false).unwrap(), live_cfg);
        assert_eq!(load_at(&demo_path, true).unwrap(), custom_demo);
    }

    #[test]
    fn atomic_writes_clean_up_temps_and_enforce_64kib_limit() {
        let dir = TempDir::new("atomic");
        let path = dir.path().join("config.toml");
        fs::create_dir(&path).unwrap();

        assert!(write_atomic(&path, "first", "too large").is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);

        fs::remove_dir(&path).unwrap();
        let exact_limit = "x".repeat(MAX_DRAFT_BYTES);
        write_atomic(&path, &exact_limit, "too large").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap().len(), MAX_DRAFT_BYTES);

        let oversize = "y".repeat(MAX_DRAFT_BYTES + 1);
        assert!(write_atomic(&path, &oversize, "too large").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), exact_limit);

        fs::write(&path, &oversize).unwrap();
        assert!(load_at(&path, false).is_err());
    }

    #[test]
    fn saving_migrated_v1_and_v2_configs_creates_nonoverwriting_backups() {
        let dir = TempDir::new("migrate");
        let path = dir.path().join("config.toml");

        let v1_original = "version = 1\n[[assignments]]\ndevice = \"0001:0001\"\n[assignments.profile]\nversion = 1\nname = \"Legacy\"\nhold = \"rightalt\"\n[assignments.profile.mappings]\nf = \"right\"\n";
        let v2_original = "version = 2\n[[assignments]]\ndevice = \"0001:0001\"\n[assignments.profile]\nversion = 2\nname = \"Layered\"\n[[assignments.profile.layers]]\nid = \"nav\"\nname = \"Navigation\"\nhold = \"rightalt\"\n[assignments.profile.layers.mappings]\nf = \"right\"\n";

        for (version, original) in [(1, v1_original), (2, v2_original)] {
            fs::write(&path, original).unwrap();
            let migrated = load_at(&path, false).unwrap();
            assert_eq!(migrated.version, FORMAT_VERSION);

            save_at(&path, &migrated).unwrap();
            let backup = dir.path().join(format!("config.v{version}.backup.toml"));
            assert_eq!(fs::read_to_string(&backup).unwrap(), original);
            assert_eq!(load_at(&path, false).unwrap(), migrated);

            // Re-saving when the same original reappears succeeds without altering the backup.
            fs::write(&path, original).unwrap();
            save_at(&path, &migrated).unwrap();
            assert_eq!(fs::read_to_string(&backup).unwrap(), original);

            // Re-saving over a *different* legacy file refuses to overwrite the existing backup.
            let modified_legacy = original.replace("0001:0001", "0002:0002");
            fs::write(&path, &modified_legacy).unwrap();
            let err = save_at(&path, &migrated).unwrap_err();
            assert!(err.contains(&format!("v{version} backup already exists")));
            assert_eq!(fs::read_to_string(&backup).unwrap(), original);
            assert_eq!(fs::read_to_string(&path).unwrap(), modified_legacy);
        }

        // Saving over an existing v3 config does not create any v3 backup.
        let v3_dir = dir.path().join("v3");
        let v3_path = v3_dir.join("config.toml");
        let mut v3_cfg = demo_config();
        save_at(&v3_path, &v3_cfg).unwrap();
        v3_cfg.assignments[0].profile.name = "Updated v3".into();
        save_at(&v3_path, &v3_cfg).unwrap();
        assert!(!v3_dir.join("config.v3.backup.toml").exists());
        assert_eq!(load_at(&v3_path, false).unwrap(), v3_cfg);
    }

    #[test]
    fn save_rejects_oversize_draft_without_replacing_existing_config() {
        let dir = TempDir::new("oversize-cfg");
        let path = dir.path().join("config.toml");

        let baseline = demo_config();
        save_at(&path, &baseline).unwrap();

        let mut oversize = baseline.clone();
        for idx in 0..16 {
            let mut layers = Vec::new();
            for layer_idx in 0..8 {
                let mut mappings = BTreeMap::new();
                for key in 'a'..='z' {
                    mappings.insert(key.to_string(), "space".into());
                }
                layers.push(omarchy_keylayers::Layer {
                    id: format!("layer-{idx}-{layer_idx}"),
                    name: format!("Layer {idx} {layer_idx} with descriptive label"),
                    hold: "rightalt".into(),
                    mappings,
                });
            }
            oversize.assignments.push(Assignment {
                device: format!("0001:{idx:04x}"),
                profile: Profile {
                    version: FORMAT_VERSION,
                    name: format!("Profile {idx}"),
                    mappings: BTreeMap::new(),
                    layers,
                },
            });
        }

        assert!(save_at(&path, &oversize).is_err());
        assert_eq!(load_at(&path, false).unwrap(), baseline);
    }

    #[test]
    fn preferences_roundtrip_defaults_validation_and_64kib_limits() {
        let dir = TempDir::new("prefs");
        let live_ui = dir.path().join("live").join("ui.toml");
        let demo_ui = dir.path().join("demo").join("ui.toml");

        assert!(load_preferences_at(&live_ui).unwrap().is_empty());
        assert!(!live_ui.exists());

        let live_layouts = BTreeMap::from([
            ("0001:0001".to_string(), "ansi-tkl".to_string()),
            ("0002:0002".to_string(), "iso-full".to_string()),
        ]);
        let demo_layouts = BTreeMap::from([("0001:0001".to_string(), "ansi-60".to_string())]);

        save_preferences_at(&live_ui, &live_layouts).unwrap();
        save_preferences_at(&demo_ui, &demo_layouts).unwrap();

        assert_eq!(load_preferences_at(&live_ui).unwrap(), live_layouts);
        assert_eq!(load_preferences_at(&demo_ui).unwrap(), demo_layouts);

        // Reject unsupported version and unknown fields.
        fs::write(&live_ui, "version = 2\n[layouts]\n").unwrap();
        assert!(load_preferences_at(&live_ui).is_err());

        fs::write(&live_ui, "version = 1\nextra = true\n[layouts]\n").unwrap();
        assert!(load_preferences_at(&live_ui).is_err());

        // Reject > 64 KiB on save without clobbering existing file, and reject > 64 KiB on load.
        save_preferences_at(&live_ui, &live_layouts).unwrap();
        let huge_layouts = BTreeMap::from([("0001:0001".to_string(), "a".repeat(MAX_DRAFT_BYTES))]);
        assert!(save_preferences_at(&live_ui, &huge_layouts).is_err());
        assert_eq!(load_preferences_at(&live_ui).unwrap(), live_layouts);

        fs::write(&live_ui, "a".repeat(MAX_DRAFT_BYTES + 1)).unwrap();
        assert!(load_preferences_at(&live_ui).is_err());
    }
}
