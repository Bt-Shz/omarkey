use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::{self, Read},
    os::fd::AsRawFd,
    path::Path,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

pub const FORMAT_VERSION: u32 = 3;
pub const MAX_DRAFT_BYTES: usize = 65_536;
pub const OWNED_PREFIX: &str = "omarchy-keylayers-";
pub const GENERATED_HEADER: &str = "# Managed by omarchy-keylayers v1. Do not edit.\n";
pub const MODIFIER_KEYS: &[&str] = &[
    "leftshift",
    "rightshift",
    "leftcontrol",
    "rightcontrol",
    "leftalt",
    "rightalt",
    "leftmeta",
    "rightmeta",
];
pub const NAMED_KEYS: &[&str] = &[
    "tab",
    "space",
    "minus",
    "equal",
    "leftbrace",
    "rightbrace",
    "semicolon",
    "apostrophe",
    "grave",
    "backslash",
    "comma",
    "dot",
    "slash",
    "left",
    "right",
    "up",
    "down",
    "home",
    "end",
    "pageup",
    "pagedown",
    "insert",
    "delete",
    "esc",
    "enter",
    "backspace",
    "f1",
    "f2",
    "f3",
    "f4",
    "f5",
    "f6",
    "f7",
    "f8",
    "f9",
    "f10",
    "f11",
    "f12",
    "f13",
    "f14",
    "f15",
    "f16",
    "f17",
    "f18",
    "f19",
    "f20",
    "f21",
    "f22",
    "f23",
    "f24",
    "leftshift",
    "rightshift",
    "leftcontrol",
    "rightcontrol",
    "leftalt",
    "rightalt",
    "leftmeta",
    "rightmeta",
    "capslock",
    "numlock",
    "scrolllock",
    "sysrq",
    "pause",
    "compose",
    "102nd",
    "kp0",
    "kp1",
    "kp2",
    "kp3",
    "kp4",
    "kp5",
    "kp6",
    "kp7",
    "kp8",
    "kp9",
    "kpdot",
    "kpenter",
    "kpplus",
    "kpminus",
    "kpasterisk",
    "kpslash",
    "kpequal",
    "mute",
    "volumedown",
    "volumeup",
    "playpause",
    "previoussong",
    "nextsong",
];
// Compatibility export for the UI; letters and numbers may also activate layers.
pub const HOLD_KEYS: &[&str] = NAMED_KEYS;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub version: u32,
    pub name: String,
    pub mappings: BTreeMap<String, String>,
    pub layers: Vec<Layer>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub hold: String,
    pub mappings: BTreeMap<String, String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Assignment {
    pub device: String,
    pub profile: Profile,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u32,
    pub assignments: Vec<Assignment>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: FORMAT_VERSION,
            assignments: Vec::new(),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyProfile {
    version: u32,
    name: String,
    hold: String,
    mappings: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyAssignment {
    device: String,
    profile: LegacyProfile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyConfig {
    version: u32,
    assignments: Vec<LegacyAssignment>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayeredProfile {
    version: u32,
    name: String,
    layers: Vec<Layer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayeredAssignment {
    device: String,
    profile: LayeredProfile,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LayeredConfig {
    version: u32,
    assignments: Vec<LayeredAssignment>,
}

fn migrate_layered(p: LayeredProfile) -> Result<Profile, String> {
    if p.version != 2 {
        return Err("Unsupported legacy profile version".into());
    }
    Ok(Profile {
        version: FORMAT_VERSION,
        name: p.name,
        mappings: BTreeMap::new(),
        layers: p.layers,
    })
}

fn migrate_profile(p: LegacyProfile) -> Result<Profile, String> {
    if p.version != 1 {
        return Err("Unsupported legacy profile version".into());
    }
    Ok(Profile {
        version: FORMAT_VERSION,
        name: p.name,
        mappings: BTreeMap::new(),
        layers: vec![Layer {
            id: "nav".into(),
            name: "Navigation".into(),
            hold: p.hold,
            mappings: p.mappings,
        }],
    })
}

fn version(text: &str) -> Result<u32, String> {
    if text.len() > MAX_DRAFT_BYTES {
        return Err("Configuration exceeds 64 KiB limit".into());
    }
    let value: toml::Value = toml::from_str(text).map_err(|e| e.to_string())?;
    value
        .get("version")
        .and_then(toml::Value::as_integer)
        .and_then(|n| u32::try_from(n).ok())
        .ok_or_else(|| "Missing or invalid format version".into())
}

pub fn parse_profile(text: &str) -> Result<Profile, String> {
    let profile = match version(text)? {
        1 => migrate_profile(toml::from_str(text).map_err(|e| e.to_string())?)?,
        2 => migrate_layered(toml::from_str(text).map_err(|e| e.to_string())?)?,
        FORMAT_VERSION => toml::from_str(text).map_err(|e| e.to_string())?,
        _ => return Err("Unsupported profile version; update the application".into()),
    };
    validate_profile_draft(&profile)?;
    Ok(profile)
}

pub fn parse_config(text: &str) -> Result<Config, String> {
    let config = match version(text)? {
        1 => {
            let legacy: LegacyConfig = toml::from_str(text).map_err(|e| e.to_string())?;
            if legacy.version != 1 {
                return Err("Unsupported legacy configuration version".into());
            }
            Config {
                version: FORMAT_VERSION,
                assignments: legacy
                    .assignments
                    .into_iter()
                    .map(|a| {
                        Ok(Assignment {
                            device: a.device,
                            profile: migrate_profile(a.profile)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            }
        }
        2 => {
            let legacy: LayeredConfig = toml::from_str(text).map_err(|e| e.to_string())?;
            if legacy.version != 2 {
                return Err("Unsupported legacy configuration version".into());
            }
            Config {
                version: FORMAT_VERSION,
                assignments: legacy
                    .assignments
                    .into_iter()
                    .map(|a| {
                        Ok(Assignment {
                            device: a.device,
                            profile: migrate_layered(a.profile)?,
                        })
                    })
                    .collect::<Result<Vec<_>, String>>()?,
            }
        }
        FORMAT_VERSION => toml::from_str(text).map_err(|e| e.to_string())?,
        _ => return Err("Unsupported configuration version; update the application".into()),
    };
    validate_draft(&config)?;
    Ok(config)
}

pub fn presets() -> Vec<Profile> {
    [
        (
            "ESDF",
            vec![
                ("f", "right"),
                ("d", "down"),
                ("s", "left"),
                ("e", "up"),
                ("g", "home"),
                ("h", "end"),
            ],
        ),
        (
            "Vim",
            vec![("h", "left"), ("j", "down"), ("k", "up"), ("l", "right")],
        ),
        (
            "WASD",
            vec![("a", "left"), ("s", "down"), ("w", "up"), ("d", "right")],
        ),
    ]
    .into_iter()
    .map(|(name, mappings)| Profile {
        version: FORMAT_VERSION,
        name: name.into(),
        mappings: BTreeMap::new(),
        layers: vec![Layer {
            id: "nav".into(),
            name: "Navigation".into(),
            hold: "rightalt".into(),
            mappings: mappings
                .into_iter()
                .map(|(a, b)| (a.into(), b.into()))
                .collect(),
        }],
    })
    .collect()
}

pub fn valid_device(id: &str) -> bool {
    let chunks: Vec<_> = id.split(':').collect();
    (chunks.len() == 2 || chunks.len() == 3)
        && chunks.iter().enumerate().all(|(i, c)| {
            c.len() == if i < 2 { 4 } else { 8 }
                && c.bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        })
}

pub fn valid_key(key: &str) -> bool {
    (key.len() == 1
        && key
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()))
        || NAMED_KEYS.contains(&key)
}

pub fn valid_source(key: &str) -> bool {
    valid_key(key) && !["esc", "enter", "backspace"].contains(&key)
}

pub fn valid_hold(key: &str) -> bool {
    valid_source(key)
}

fn validate_mappings(mappings: &BTreeMap<String, String>, limit: usize) -> Result<(), String> {
    if mappings.len() > limit {
        return Err(format!("At most {limit} mappings are supported here"));
    }
    for (source, output) in mappings {
        if !valid_key(source) || !valid_key(output) {
            return Err(format!("Unsupported key mapping: {source:?} → {output:?}"));
        }
        if !valid_source(source) {
            return Err("Escape, Enter, and Backspace are reserved for recovery".into());
        }
    }
    Ok(())
}

pub fn validate_profile_draft(profile: &Profile) -> Result<(), String> {
    if profile.version != FORMAT_VERSION {
        return Err("Unsupported profile version; update the application".into());
    }
    if profile.name.is_empty()
        || profile.name.len() > 64
        || profile.name.chars().any(char::is_control)
    {
        return Err("Profile name must be 1–64 bytes without control characters".into());
    }
    if profile.layers.len() > 8 {
        return Err("At most 8 layers per profile are supported".into());
    }
    validate_mappings(&profile.mappings, 256)?;
    let mut ids = BTreeSet::new();
    let mut holds = BTreeSet::new();
    for layer in &profile.layers {
        if layer.id.is_empty()
            || layer.id.len() > 24
            || !layer
                .id
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
            || !layer.id.as_bytes()[0].is_ascii_lowercase()
            || [
                "main", "shift", "control", "alt", "meta", "altgr", "ids", "global", "aliases",
            ]
            .contains(&layer.id.as_str())
            || !ids.insert(layer.id.as_str())
        {
            return Err("Layer IDs must be unique safe names of 1–24 characters".into());
        }
        if layer.name.is_empty()
            || layer.name.len() > 64
            || layer.name.chars().any(char::is_control)
        {
            return Err("Layer names must be 1–64 bytes without control characters".into());
        }
        if !layer.hold.is_empty()
            && (!valid_hold(&layer.hold) || !holds.insert(layer.hold.as_str()))
        {
            return Err("Layer hold keys must be supported and unique within a profile".into());
        }
        validate_mappings(&layer.mappings, 64)?;
    }
    Ok(())
}

pub fn validate_profile(profile: &Profile) -> Result<(), String> {
    validate_profile_draft(profile)?;
    if profile.layers.is_empty() && profile.mappings.is_empty() {
        return Err("Add a key remap or a layer, or remove this keyboard's assignment".into());
    }
    for layer in &profile.layers {
        if layer.hold.is_empty() {
            return Err(format!("Choose a hold key for {}", layer.name));
        }
        if layer.mappings.is_empty() {
            return Err(format!("Add a mapping to {}", layer.name));
        }
        if profile.mappings.contains_key(&layer.hold) {
            return Err(format!(
                "{} is both remapped and used to hold a layer; choose one action",
                layer.hold
            ));
        }
        if layer
            .mappings
            .keys()
            .any(|key| profile.layers.iter().any(|other| &other.hold == key))
        {
            return Err("Layer activation keys cannot be remapped inside a layer".into());
        }
    }
    Ok(())
}

fn ids_overlap(a: &str, b: &str) -> bool {
    a == b
        || (a.len() == 9 && b.starts_with(&format!("{a}:")))
        || (b.len() == 9 && a.starts_with(&format!("{b}:")))
}

pub fn validate_draft(config: &Config) -> Result<(), String> {
    if config.version != FORMAT_VERSION {
        return Err("Unsupported configuration version".into());
    }
    if config.assignments.len() > 16 {
        return Err("At most 16 device profiles are supported".into());
    }
    for (i, assignment) in config.assignments.iter().enumerate() {
        if !valid_device(&assignment.device) {
            return Err(format!(
                "Invalid explicit device ID: {:?}",
                assignment.device
            ));
        }
        validate_profile_draft(&assignment.profile)?;
        if config.assignments[..i]
            .iter()
            .any(|other| ids_overlap(&assignment.device, &other.device))
        {
            return Err("Device profiles overlap; select only one profile per device".into());
        }
    }
    if toml::to_string(config).map_err(|e| e.to_string())?.len() > MAX_DRAFT_BYTES {
        return Err("Configuration exceeds 64 KiB limit".into());
    }
    Ok(())
}

pub fn validate(config: &Config) -> Result<(), String> {
    validate_draft(config)?;
    for assignment in &config.assignments {
        validate_profile(&assignment.profile)?;
    }
    Ok(())
}

fn keyd_output(key: &str) -> &str {
    match key {
        "leftshift" => "layer(shift)",
        "leftcontrol" => "layer(control)",
        "leftalt" => "layer(alt)",
        "rightalt" => "layer(altgr)",
        "leftmeta" => "layer(meta)",
        other => other,
    }
}

pub fn generate(config: &Config) -> Result<Vec<(String, String)>, String> {
    validate(config)?;
    Ok(config
        .assignments
        .iter()
        .map(|assignment| {
            let mut text = format!("{GENERATED_HEADER}[ids]\n{}\n\n[main]\n", assignment.device);
            for (source, output) in &assignment.profile.mappings {
                text.push_str(&format!("{source} = {}\n", keyd_output(output)));
            }
            for layer in &assignment.profile.layers {
                text.push_str(&format!("{} = layer({})\n", layer.hold, layer.id));
            }
            for layer in &assignment.profile.layers {
                text.push_str(&format!("\n[{}]\n", layer.id));
                for (source, output) in &layer.mappings {
                    text.push_str(&format!("{source} = {}\n", keyd_output(output)));
                }
            }
            (
                format!("{OWNED_PREFIX}{}.conf", assignment.device.replace(':', "-")),
                text,
            )
        })
        .collect())
}

/// Conservative matcher: an unsupported or missing ID declaration is a conflict.
pub fn foreign_conflicts(text: &str, device: &str) -> bool {
    let mut in_ids = false;
    let mut found = false;
    let mut wildcard = false;
    let mut excluded = false;
    let mut explicit_match = false;
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            in_ids = line == "[ids]";
            found |= in_ids;
            continue;
        }
        if !in_ids || line.is_empty() {
            continue;
        }
        if line == "*" {
            wildcard = true;
            continue;
        }
        let (exclude, raw) = match line.strip_prefix('-') {
            Some(s) => (true, s),
            None => (false, line),
        };
        if raw.starts_with("m:") {
            continue;
        }
        let id = raw.strip_prefix("k:").unwrap_or(raw).to_ascii_lowercase();
        if !valid_device(&id) {
            return true;
        }
        if ids_overlap(&id, device) {
            if exclude {
                // A hashed exclusion does not exclude every device of the base ID.
                excluded |= id.len() <= device.len();
            } else {
                explicit_match = true;
            }
        }
    }
    !found || explicit_match || (wildcard && !excluded)
}

pub fn keyd_conflicts(config: &Config, directory: &Path) -> Vec<String> {
    let mut issues = Vec::new();
    let entries = match fs::read_dir(directory) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return issues,
        Err(e) => return vec![format!("Cannot inspect {}: {e}", directory.display())],
    };
    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                issues.push(e.to_string());
                continue;
            }
        };
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "conf") {
            continue;
        }
        if entry.file_type().is_ok_and(|t| t.is_symlink()) {
            issues.push(format!(
                "Resolve symlinked keyd configuration before applying: {}",
                path.display()
            ));
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) => {
                let owned = entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(OWNED_PREFIX)
                    && text.starts_with(GENERATED_HEADER);
                if !owned {
                    if config
                        .assignments
                        .iter()
                        .any(|a| foreign_conflicts(&text, &a.device))
                    {
                        issues.push(format!("Existing keyd profile overlaps the selection: {}. Resolve manually; this tool will not merge it.", path.display()));
                    } else {
                        issues.push(format!("Activation requires no foreign keyd profiles, including disjoint profiles: {}. Disable remains available for tool-owned mappings.",path.display()));
                    }
                }
            }
            Err(e) => issues.push(format!("Cannot inspect {}: {e}", path.display())),
        }
    }
    issues.sort();
    issues
}

fn consumed_keys(config: &Config) -> BTreeSet<&str> {
    config
        .assignments
        .iter()
        .flat_map(|a| {
            a.profile.layers.iter().map(|l| l.hold.as_str()).chain(
                a.profile
                    .mappings
                    .iter()
                    .filter(|(source, output)| source != output)
                    .map(|(source, _)| source.as_str()),
            )
        })
        .collect()
}

fn canonical_bind_key(key: &str) -> String {
    match key {
        "Alt_R" | "ISO_Level3_Shift" => "rightalt",
        "Alt_L" => "leftalt",
        "Caps_Lock" => "capslock",
        "Control_R" => "rightcontrol",
        "Control_L" => "leftcontrol",
        "Shift_L" => "leftshift",
        "Shift_R" => "rightshift",
        "Super_L" => "leftmeta",
        "Super_R" => "rightmeta",
        "Tab" => "tab",
        "space" => "space",
        "Escape" => "esc",
        "Return" => "enter",
        "BackSpace" => "backspace",
        "Left" => "left",
        "Right" => "right",
        "Up" => "up",
        "Down" => "down",
        "Home" => "home",
        "End" => "end",
        "Prior" => "pageup",
        "Next" => "pagedown",
        "Insert" => "insert",
        "Delete" => "delete",
        other => other,
    }
    .to_ascii_lowercase()
}

fn binding_conflicts(config: &Config, binds: &[serde_json::Value]) -> Result<Vec<String>, String> {
    let consumed = consumed_keys(config);
    let mut issues = Vec::new();
    for bind in binds {
        let key = bind["key"].as_str().unwrap_or("");
        let canonical = canonical_bind_key(key);
        if !consumed.contains(canonical.as_str()) {
            continue;
        }
        let mask = bind["modmask"].as_u64().ok_or_else(|| {
            format!("Cannot inspect modifiers for Hyprland binding {key}; activation blocked.")
        })?;
        // A release binding for a modifier can include that modifier's own bit.
        let own_mask = match canonical.as_str() {
            "leftshift" | "rightshift" => 1,
            "leftcontrol" | "rightcontrol" => 4,
            "leftalt" => 8,
            "rightalt" => 8 | 128,
            "leftmeta" | "rightmeta" => 64,
            _ => 0,
        };
        if mask & !own_mask == 0 {
            issues.push(format!(
                "Hyprland binds {key} to {}. Remove or reassign that binding manually first.",
                bind["dispatcher"].as_str().unwrap_or("an action")
            ));
        }
    }
    Ok(issues)
}

// Bound both compositor stalls and responses, including pipes inherited by descendants.
fn diagnostic_output(command: &mut Command, timeout: Duration, limit: usize) -> io::Result<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let result = (|| {
        let mut pipe = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("missing stdout"))?;
        let fd = pipe.as_raw_fd();
        // The owned pipe remains open while its flags are read and updated.
        let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
        if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
            return Err(io::Error::last_os_error());
        }
        let deadline = Instant::now() + timeout;
        let mut stdout = Vec::new();
        let mut eof = false;
        let mut buffer = [0; 4096];
        loop {
            if Instant::now() >= deadline {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "diagnostic command timed out",
                ));
            }
            for _ in 0..16 {
                match pipe.read(&mut buffer) {
                    Ok(0) => {
                        eof = true;
                        break;
                    }
                    Ok(count) => {
                        if count > limit.saturating_sub(stdout.len()) {
                            return Err(io::Error::other("diagnostic response exceeds size limit"));
                        }
                        stdout.extend_from_slice(&buffer[..count]);
                    }
                    Err(error) if error.kind() == io::ErrorKind::WouldBlock => break,
                    Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
                    Err(error) => return Err(error),
                }
            }
            if let Some(status) = child.try_wait()?
                && eof
            {
                return Ok(Output {
                    status,
                    stdout,
                    stderr: Vec::new(),
                });
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    })();
    if result.is_err() {
        let _ = child.kill();
        if !matches!(child.try_wait(), Ok(Some(_))) {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
    result
}

fn hyprctl_output(args: &[&str]) -> io::Result<Output> {
    diagnostic_output(
        Command::new("/usr/bin/hyprctl").args(args),
        Duration::from_secs(5),
        1_048_576,
    )
}

pub fn diagnostics(config: &Config) -> Vec<String> {
    let mut issues = match validate(config) {
        Ok(()) => Vec::new(),
        Err(e) => vec![e],
    };
    issues.extend(keyd_conflicts(config, Path::new("/etc/keyd")));
    if !Path::new("/usr/bin/keyd").is_file() {
        issues.push("keyd is not installed. Install the Arch keyd package before applying.".into());
    }
    if config.assignments.is_empty() {
        return issues;
    }
    match hyprctl_output(&["binds", "-j"]) {
        Ok(out) if out.status.success() => {
            match serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                Ok(serde_json::Value::Array(binds)) => match binding_conflicts(config, &binds) {
                    Ok(conflicts) => issues.extend(conflicts),
                    Err(error) => issues.push(error),
                },
                _ => issues
                    .push("Cannot parse effective Hyprland bindings; activation blocked.".into()),
            }
        }
        _ => issues.push(
            "Cannot inspect effective Hyprland bindings; run from the active Omarchy session."
                .into(),
        ),
    }
    match hyprctl_output(&["devices", "-j"]) {
        Ok(out) if out.status.success() => {
            match serde_json::from_slice::<serde_json::Value>(&out.stdout) {
                Ok(value) if value["keyboards"].is_array() => {
                    let keyboards = value["keyboards"].as_array().unwrap();
                    let names = selected_device_names(config, Path::new("/sys/class/input"));
                    if names.is_empty() {
                        issues.push("Cannot correlate selected device IDs with physical keyboards; activation blocked.".into());
                    }
                    for field in ["layout", "variant", "rules", "model", "options"] {
                        let option = format!("input:kb_{field}");
                        let global = hyprctl_output(&["getoption", &option, "-j"])
                            .ok()
                            .filter(|o| o.status.success())
                            .and_then(|o| {
                                serde_json::from_slice::<serde_json::Value>(&o.stdout).ok()
                            })
                            .and_then(|v| v["str"].as_str().map(str::to_owned));
                        if let Some(global) = global {
                            issues.extend(setting_conflicts(keyboards, &names, field, &global));
                        } else {
                            issues.push(format!(
                                "Cannot inspect global {option}; activation blocked."
                            ));
                        }
                    }
                }
                _ => issues
                    .push("Cannot parse effective keyboard settings; activation blocked.".into()),
            }
        }
        _ => issues.push("Cannot inspect effective keyboard settings; activation blocked.".into()),
    }
    issues.sort();
    issues.dedup();
    issues
}

fn selected_device_names(config: &Config, sysfs: &Path) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let Ok(entries) = fs::read_dir(sysfs) else {
        return names;
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_string_lossy().starts_with("event") {
            continue;
        }
        let dir = entry.path().join("device");
        let (Ok(vendor), Ok(product), Ok(name)) = (
            fs::read_to_string(dir.join("id/vendor")),
            fs::read_to_string(dir.join("id/product")),
            fs::read_to_string(dir.join("name")),
        ) else {
            continue;
        };
        let id = format!("{}:{}", vendor.trim(), product.trim());
        if config
            .assignments
            .iter()
            .any(|a| ids_overlap(&a.device, &id))
        {
            names.insert(name.trim().to_lowercase().replace(' ', "-"));
        }
    }
    names
}

fn setting_conflicts(
    keyboards: &[serde_json::Value],
    names: &BTreeSet<String>,
    field: &str,
    global: &str,
) -> Vec<String> {
    let mut issues = Vec::new();
    for name in names {
        let selected: Vec<_> = keyboards
            .iter()
            .filter(|k| k["name"].as_str() == Some(name))
            .collect();
        if selected.is_empty() {
            issues.push(format!(
                "Cannot find selected keyboard {name} in Hyprland; activation blocked."
            ));
        }
        for keyboard in selected {
            if keyboard[field].as_str() != Some(global) {
                issues.push(format!("Selected keyboard {name} has device-specific {field} settings that keyd would bypass. Preserve these manually for the virtual keyboard before applying."));
            }
        }
        // A pre-existing virtual keyboard override may itself change behavior.
        for keyboard in keyboards
            .iter()
            .filter(|k| k["name"].as_str().is_some_and(|n| n.contains("keyd")))
        {
            if keyboard[field].as_str() != Some(global) {
                issues.push(format!("Existing keyd virtual keyboard has non-default {field} settings; resolve compatibility manually before applying."));
            }
        }
    }
    issues
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_commands_are_bounded_and_preserve_json() {
        let output = diagnostic_output(
            Command::new("/bin/sh").args(["-c", "printf '[{\"key\":\"a\"}]'"]),
            Duration::from_secs(1),
            1024,
        )
        .unwrap();
        assert!(output.status.success());
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()[0]["key"],
            "a"
        );
        let started = Instant::now();
        let error = diagnostic_output(
            Command::new("/bin/sh").args(["-c", "exec sleep 5"]),
            Duration::from_millis(40),
            1024,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
        let error = diagnostic_output(
            Command::new("/bin/sh").args(["-c", "while :; do printf '0123456789'; done"]),
            Duration::from_secs(1),
            32,
        )
        .unwrap_err();
        assert!(error.to_string().contains("size limit"));
    }

    #[test]
    fn diagnostic_timeout_includes_inherited_stdout() {
        let started = Instant::now();
        let error = diagnostic_output(
            Command::new("/bin/sh").args(["-c", "sleep 0.2 & exit 0"]),
            Duration::from_millis(40),
            1024,
        )
        .unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    fn config() -> Config {
        Config {
            version: FORMAT_VERSION,
            assignments: vec![Assignment {
                device: "0001:0001".into(),
                profile: presets().remove(0),
            }],
        }
    }

    #[test]
    fn exact_esdf_and_stable_output() {
        let files = generate(&config()).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].0, "omarchy-keylayers-0001-0001.conf");
        assert_eq!(
            files[0].1,
            format!(
                "{GENERATED_HEADER}[ids]\n0001:0001\n\n[main]\nrightalt = layer(nav)\n\n[nav]\nd = down\ne = up\nf = right\ng = home\nh = end\ns = left\n"
            )
        );
        assert!(!files[0].1.contains("timeout"));
        assert!(!files[0].1.contains("overload"));
    }

    #[test]
    fn rejects_expressions_path_traversal_and_recovery_remaps() {
        let mut c = config();
        for id in [
            "*",
            "../../x",
            "0001:0001\n[main]",
            "0001:0001:abcd",
            "0001:000A",
        ] {
            c.assignments[0].device = id.into();
            assert!(validate(&c).is_err());
        }
        c.assignments[0].device = "0001:0001".into();
        for source in ["esc", "enter", "backspace", "x\ng = left"] {
            c.assignments[0].profile.layers[0]
                .mappings
                .insert(source.into(), "left".into());
            assert!(validate(&c).is_err());
            c.assignments[0].profile.layers[0].mappings.remove(source);
        }
        c.assignments[0].profile.layers[0]
            .mappings
            .insert("f".into(), "command(rm)".into());
        assert!(validate(&c).is_err());
    }

    #[test]
    fn rejects_overlapping_hashed_and_base_ids() {
        let mut c = config();
        let mut second = c.assignments[0].clone();
        second.device = "0001:0001:deadbeef".into();
        c.assignments.push(second);
        assert!(validate(&c).is_err());
        c.assignments[1].device = "0002:0002".into();
        assert!(validate(&c).is_ok());
    }

    #[test]
    fn foreign_ids_and_exclusions() {
        assert!(foreign_conflicts("[ids]\n*\n", "0001:0001"));
        assert!(!foreign_conflicts("[ids]\n*\n-0001:0001\n", "0001:0001"));
        assert!(!foreign_conflicts("[ids]\n0002:0002\n", "0001:0001"));
        assert!(foreign_conflicts(
            "[ids]\nk:0001:0001\n",
            "0001:0001:deadbeef"
        ));
        assert!(!foreign_conflicts("[ids]\nm:0001:0001\n", "0001:0001"));
        assert!(foreign_conflicts(
            "[ids]\n*\n-0001:0001:deadbeef\n",
            "0001:0001"
        ));
        assert!(foreign_conflicts("[main]\na = b\n", "0001:0001"));
        assert!(foreign_conflicts("[ids]\nunsupported\n", "0001:0001"));
    }

    #[test]
    fn versioned_profile_round_trip_and_unknown_field_rejection() {
        for p in presets() {
            assert_eq!(
                toml::from_str::<Profile>(&toml::to_string(&p).unwrap()).unwrap(),
                p
            );
        }
        let text = format!(
            "{}\n[unexpected]\na = 1\n",
            toml::to_string(&presets()[0]).unwrap()
        );
        assert!(toml::from_str::<Profile>(&text).is_err());
        let mut c = config();
        c.version = 99;
        assert!(validate(&c).is_err());
        let mut c = config();
        c.assignments[0].profile.version = 99;
        assert!(validate(&c).is_err());
    }

    #[test]
    fn unrelated_device_override_does_not_block_selected_keyboard() {
        let keyboards = vec![
            serde_json::json!({"name":"laptop", "options":"ctrl:nocaps"}),
            serde_json::json!({"name":"ite", "options":"ctrl:nocaps,rshift:escape"}),
        ];
        let selected = BTreeSet::from(["laptop".to_string()]);
        assert!(setting_conflicts(&keyboards, &selected, "options", "ctrl:nocaps").is_empty());
        let selected = BTreeSet::from(["ite".to_string()]);
        assert_eq!(
            setting_conflicts(&keyboards, &selected, "options", "ctrl:nocaps").len(),
            1
        );
        let selected = BTreeSet::from(["missing".to_string()]);
        assert_eq!(
            setting_conflicts(&keyboards, &selected, "options", "ctrl:nocaps").len(),
            1
        );
    }

    #[test]
    fn consumed_binding_keys_include_changed_base_sources_and_modifier_aliases() {
        let mut c = config();
        c.assignments[0].profile.mappings = BTreeMap::from([
            ("capslock".into(), "leftcontrol".into()),
            ("leftalt".into(), "leftmeta".into()),
            ("rightcontrol".into(), "rightcontrol".into()),
        ]);
        let consumed = consumed_keys(&c);
        assert_eq!(
            consumed,
            BTreeSet::from(["rightalt", "capslock", "leftalt"])
        );
        assert!(!consumed.contains("d"));
        for (input, expected) in [
            ("ISO_Level3_Shift", "rightalt"),
            ("Alt_L", "leftalt"),
            ("Caps_Lock", "capslock"),
            ("Control_L", "leftcontrol"),
            ("Control_R", "rightcontrol"),
            ("Shift_L", "leftshift"),
            ("Shift_R", "rightshift"),
            ("Super_L", "leftmeta"),
            ("Super_R", "rightmeta"),
        ] {
            assert_eq!(canonical_bind_key(input), expected);
        }
    }

    #[test]
    fn modified_shortcuts_do_not_block_normal_remaps_but_lone_keys_do() {
        let mut config = config();
        config.assignments[0].profile.mappings = BTreeMap::from([
            ("f".into(), "g".into()),
            ("leftcontrol".into(), "leftalt".into()),
        ]);
        let binds = vec![
            serde_json::json!({"key":"F", "modmask":64, "dispatcher":"fullscreen"}),
            serde_json::json!({"key":"Control_L", "modmask":64, "dispatcher":"exec"}),
        ];
        assert!(binding_conflicts(&config, &binds).unwrap().is_empty());
        let lone = vec![
            serde_json::json!({"key":"F", "modmask":0, "dispatcher":"exec"}),
            serde_json::json!({"key":"Control_L", "modmask":4, "dispatcher":"exec", "release":true}),
            serde_json::json!({"key":"Alt_R", "modmask":8, "dispatcher":"exec", "release":true}),
        ];
        assert_eq!(binding_conflicts(&config, &lone).unwrap().len(), 3);
        assert!(
            binding_conflicts(&config, &[serde_json::json!({"key":"F", "modmask":"64"})]).is_err()
        );
        assert!(binding_conflicts(&config, &[serde_json::json!({"key":"F"})]).is_err());
    }

    const LEGACY: &str = "version = 1\n[[assignments]]\ndevice = \"0001:0001\"\n[assignments.profile]\nversion = 1\nname = \"ESDF\"\nhold = \"rightalt\"\n[assignments.profile.mappings]\nf = \"right\"\n";

    #[test]
    fn legacy_config_and_portable_profile_migrate_without_behavior_changes() {
        let c = parse_config(LEGACY).unwrap();
        assert_eq!(c.version, FORMAT_VERSION);
        assert_eq!(c.assignments[0].profile.layers[0].id, "nav");
        assert_eq!(
            generate(&c).unwrap()[0].1,
            format!(
                "{GENERATED_HEADER}[ids]\n0001:0001\n\n[main]\nrightalt = layer(nav)\n\n[nav]\nf = right\n"
            )
        );
        let profile = LEGACY
            .split("[assignments.profile]\n")
            .nth(1)
            .unwrap()
            .replace("[assignments.profile.mappings]", "[mappings]");
        assert_eq!(parse_profile(&profile).unwrap(), c.assignments[0].profile);
        assert_eq!(parse_config(&toml::to_string(&c).unwrap()).unwrap(), c);
        assert!(parse_config(&LEGACY.replace("hold =", "unexpected = 3\nhold =")).is_err());
        assert!(parse_config(&LEGACY.replacen("version = 1", "version = 99", 1)).is_err());
        assert!(
            parse_config(&LEGACY.replace("name = \"ESDF\"", "versioned = true\nname = \"ESDF\""))
                .is_err()
        );
    }

    #[test]
    fn v2_layer_profiles_migrate_without_creating_base_remaps() {
        let current = config();
        let mut legacy = toml::Value::try_from(&current).unwrap();
        legacy["version"] = toml::Value::Integer(2);
        legacy["assignments"][0]["profile"]["version"] = toml::Value::Integer(2);
        legacy["assignments"][0]["profile"]
            .as_table_mut()
            .unwrap()
            .remove("mappings");
        let v2 = toml::to_string(&legacy).unwrap();
        let migrated = parse_config(&v2).unwrap();
        assert_eq!(migrated, current);
        let portable = toml::to_string(&legacy["assignments"][0]["profile"]).unwrap();
        assert_eq!(
            parse_profile(&portable).unwrap(),
            current.assignments[0].profile
        );
        assert!(
            parse_config(&v2.replace("name = \"ESDF\"", "mappings = {}\nname = \"ESDF\"")).is_err()
        );
    }

    #[test]
    fn ordinary_and_modifier_remaps_work_without_layers() {
        let mut c = config();
        let profile = &mut c.assignments[0].profile;
        profile.layers.clear();
        profile.mappings = BTreeMap::from([
            ("capslock".into(), "leftcontrol".into()),
            ("leftalt".into(), "leftmeta".into()),
            ("leftmeta".into(), "leftalt".into()),
            ("a".into(), "b".into()),
            ("kp0".into(), "kpenter".into()),
        ]);
        let output = &generate(&c).unwrap()[0].1;
        assert!(output.contains("[main]\na = b\ncapslock = layer(control)\nkp0 = kpenter\nleftalt = layer(meta)\nleftmeta = layer(alt)\n"));
        assert!(!output.contains("layer(nav)"));
        c.assignments[0]
            .profile
            .mappings
            .insert("esc".into(), "leftcontrol".into());
        assert!(validate_draft(&c).is_err());
    }

    #[test]
    fn any_safe_key_can_hold_layer_and_collisions_are_rejected() {
        let mut c = config();
        for hold in ["space", "leftshift", "rightmeta", "f12", "a"] {
            c.assignments[0].profile.layers[0].hold = hold.into();
            assert!(validate(&c).is_ok(), "rejected {hold}");
        }
        c.assignments[0].profile.layers[0].hold = "capslock".into();
        c.assignments[0]
            .profile
            .mappings
            .insert("capslock".into(), "leftcontrol".into());
        assert!(validate(&c).is_err());
        c.assignments[0].profile.mappings.clear();
        for hold in ["esc", "enter", "backspace", "command(echo bad)"] {
            c.assignments[0].profile.layers[0].hold = hold.into();
            assert!(validate_draft(&c).is_err());
        }
    }

    #[test]
    fn multilayer_generation_has_distinct_triggers_and_safe_sections() {
        let mut c = config();
        c.assignments[0].profile.layers.push(Layer {
            id: "symbols".into(),
            name: "Symbols [display only]".into(),
            hold: "capslock".into(),
            mappings: BTreeMap::from([("f".into(), "minus".into())]),
        });
        let text = &generate(&c).unwrap()[0].1;
        assert!(text.contains("rightalt = layer(nav)\ncapslock = layer(symbols)\n"));
        assert!(text.contains("[symbols]\nf = minus\n"));
        assert!(!text.contains("display only"));
        c.assignments[0].profile.layers[1].hold = "rightalt".into();
        assert!(validate(&c).is_err());
        c.assignments[0].profile.layers[1].hold = "capslock".into();
        for id in [
            "main",
            "shift",
            "ids",
            "global",
            "aliases",
            "altgr",
            "a\n[evil]",
            "nav",
            "",
            "9layer",
        ] {
            c.assignments[0].profile.layers[1].id = id.into();
            assert!(validate(&c).is_err(), "accepted {id:?}");
        }
    }

    #[test]
    fn drafts_can_be_incomplete_but_apply_rejects_them() {
        let mut c = config();
        c.assignments[0].profile.layers[0].hold.clear();
        c.assignments[0].profile.layers[0].mappings.clear();
        assert!(validate_draft(&c).is_ok());
        assert!(validate(&c).is_err());
        assert!(parse_config(&toml::to_string(&c).unwrap()).is_ok());
        c.assignments[0].profile.layers.clear();
        assert!(validate_draft(&c).is_ok());
        assert!(validate(&c).is_err());
    }

    #[test]
    fn rejects_layer_and_serialized_draft_size_limits() {
        let mut c = config();
        c.assignments[0].profile.layers = (0..9)
            .map(|i| Layer {
                id: format!("layer{i}"),
                name: format!("Layer {i}"),
                hold: String::new(),
                mappings: BTreeMap::new(),
            })
            .collect();
        assert!(validate_draft(&c).is_err());
        assert!(parse_config(&" ".repeat(MAX_DRAFT_BYTES + 1)).is_err());
        let mappings: BTreeMap<String, String> = (b'a'..=b'z')
            .map(|c| ((c as char).to_string(), "backspace".into()))
            .collect();
        let profile = Profile {
            version: FORMAT_VERSION,
            name: "x".repeat(64),
            mappings: BTreeMap::new(),
            layers: (0..8)
                .map(|i| Layer {
                    id: format!("layer{i}"),
                    name: "x".repeat(64),
                    hold: String::new(),
                    mappings: mappings.clone(),
                })
                .collect(),
        };
        c.assignments = (0..16)
            .map(|i| Assignment {
                device: format!("0001:{i:04x}"),
                profile: profile.clone(),
            })
            .collect();
        assert!(validate_draft(&c).unwrap_err().contains("64 KiB"));
    }

    #[test]
    fn own_generated_files_are_not_foreign_but_unowned_content_is() {
        let dir = std::env::temp_dir().join(format!("keylayers-core-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let c = config();
        let (name, text) = generate(&c).unwrap().remove(0);
        fs::write(dir.join(&name), &text).unwrap();
        assert!(keyd_conflicts(&c, &dir).is_empty());
        fs::write(dir.join(&name), "[ids]\n*\n").unwrap();
        assert_eq!(keyd_conflicts(&c, &dir).len(), 1);
        fs::remove_file(dir.join(name)).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}
