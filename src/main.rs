mod devices;
mod input;
mod layouts;
mod ui;

use crossterm::{
    event::{self, Event, KeyCode, KeyModifiers},
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use devices::devices;
use input::{StopSignals, TerminalModes};
use omarchy_keylayers::{
    Assignment, Config, FORMAT_VERSION, diagnostics, generate, parse_config, parse_profile,
    presets, validate, validate_draft,
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};
use ui::{App, Effect};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const HELPER: &str = "/usr/lib/omarchy-keylayers/helper";
const DRAFT_LIMIT: usize = 65536;

fn config_dir(demo: bool) -> Result<PathBuf> {
    let path = match std::env::var_os("XDG_CONFIG_HOME") {
        Some(path) => PathBuf::from(path),
        None => PathBuf::from(std::env::var_os("HOME").ok_or("HOME missing")?).join(".config"),
    }
    .join("omarchy-keylayers");
    Ok(if demo { path.join("demo") } else { path })
}
fn load(demo: bool) -> Result<Config> {
    let path = config_dir(demo)?.join("config.toml");
    if !path.exists() {
        return Ok(Config {
            version: FORMAT_VERSION,
            assignments: vec![],
        });
    }
    let bytes = fs::read(path)?;
    if bytes.len() > DRAFT_LIMIT {
        return Err("Configuration too large".into());
    }
    parse_config(std::str::from_utf8(&bytes)?).map_err(|e| io::Error::other(e).into())
}
fn write_atomic(path: &Path, text: &str) -> Result<()> {
    if text.len() > DRAFT_LIMIT {
        return Err("Draft exceeds 64 KiB; reduce layers or mappings before saving".into());
    }
    let dir = path.parent().ok_or("Missing configuration directory")?;
    fs::create_dir_all(dir)?;
    let temp = dir.join(format!(
        "{}.{}.tmp",
        path.file_name()
            .ok_or("Missing filename")?
            .to_string_lossy(),
        std::process::id()
    ));
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    let result = (|| -> Result<()> {
        f.write_all(text.as_bytes())?;
        f.sync_all()?;
        fs::rename(&temp, path)?;
        fs::File::open(dir)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}
fn save(cfg: &Config, demo: bool) -> Result<()> {
    save_at(&config_dir(demo)?.join("config.toml"), cfg)
}
fn save_at(path: &Path, cfg: &Config) -> Result<()> {
    validate_draft(cfg).map_err(io::Error::other)?;
    let text = toml::to_string_pretty(cfg)?;
    if text.len() > DRAFT_LIMIT {
        return Err("Draft exceeds 64 KiB".into());
    }
    if let Ok(original) = fs::read_to_string(path)
        && let Some(version) = toml::from_str::<toml::Value>(&original)?
            .get("version")
            .and_then(|v| v.as_integer())
        && (1..i64::from(FORMAT_VERSION)).contains(&version)
    {
        let backup = path.with_file_name(format!("config.v{version}.backup.toml"));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&backup)
        {
            Ok(mut file) => {
                file.write_all(original.as_bytes())?;
                file.sync_all()?;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read_to_string(&backup)? != original {
                    return Err(format!(
                        "A different v{version} backup already exists; preserve it before saving"
                    )
                    .into());
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    write_atomic(path, &text)
}

#[derive(Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Preferences {
    version: u32,
    layouts: BTreeMap<String, String>,
}
fn preferences(demo: bool) -> Result<Preferences> {
    let path = config_dir(demo)?.join("ui.toml");
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Ok(Preferences {
                version: 1,
                layouts: BTreeMap::new(),
            });
        }
        Err(e) => return Err(e.into()),
    };
    if text.len() > DRAFT_LIMIT {
        return Err("UI preferences too large".into());
    }
    let p: Preferences = toml::from_str(&text)?;
    if p.version != 1 {
        return Err("Unsupported UI preferences".into());
    }
    Ok(p)
}
fn changes(cfg: &Config, demo: bool) -> Result<String> {
    let mut text = String::from(
        "Review your keyboard changes.\nChanges apply to every keyboard matching the selected device ID.\n",
    );
    if cfg.assignments.is_empty() {
        text.push_str(
            "\nRemove this tool's active remaps and restore original keyboard behavior.\n",
        );
    }
    for assignment in &cfg.assignments {
        text.push_str(&format!(
            "\nDevice {} · {}\n",
            assignment.device, assignment.profile.name
        ));
        text.push_str("  Normal keys (no layer key needed):\n");
        if assignment.profile.mappings.is_empty() {
            text.push_str("    No ordinary keys changed.\n");
        }
        for (source, output) in &assignment.profile.mappings {
            text.push_str(&format!(
                "    {} -> {}\n",
                ui::key_name(source),
                ui::key_name(output)
            ));
        }
        for layer in &assignment.profile.layers {
            text.push_str(&format!(
                "  Optional layer: {} (hold {}; consumes its ordinary behavior)\n",
                layer.name,
                ui::key_name(&layer.hold)
            ));
            for (source, output) in &layer.mappings {
                text.push_str(&format!(
                    "    {} -> {}\n",
                    ui::key_name(source),
                    ui::key_name(output)
                ));
            }
        }
    }
    let generated: BTreeMap<_, _> = generate(cfg)
        .map_err(io::Error::other)?
        .into_iter()
        .collect();
    let mut old = BTreeMap::new();
    if !demo {
        match fs::read_dir("/etc/keyd") {
            Ok(entries) => {
                for entry in entries {
                    let entry = entry?;
                    let name = entry.file_name().to_string_lossy().into_owned();
                    if name.starts_with(omarchy_keylayers::OWNED_PREFIX) && name.ends_with(".conf")
                    {
                        if !entry.file_type()?.is_file() {
                            return Err("Cannot review a non-regular managed configuration".into());
                        }
                        old.insert(name, fs::read_to_string(entry.path())?);
                    }
                }
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e.into()),
        }
    }
    text.push_str("\nGenerated file replacements (- previous / + proposed):\n");
    for name in old
        .keys()
        .chain(generated.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if old.get(name) == generated.get(name) {
            continue;
        }
        text.push_str(&format!("\n/etc/keyd/{name}\n"));
        if let Some(content) = old.get(name) {
            for line in content.lines() {
                text.push_str(&format!("- {line}\n"));
            }
        }
        if let Some(content) = generated.get(name) {
            for line in content.lines() {
                text.push_str(&format!("+ {line}\n"));
            }
        }
    }
    Ok(text)
}
fn privileged(args: &[&str], cfg: Option<&Config>) -> Result<String> {
    let version = Command::new(HELPER).arg("--version").output()?;
    if !version.status.success()
        || String::from_utf8_lossy(&version.stdout).trim() != env!("CARGO_PKG_VERSION")
    {
        return Err(
            "Installed helper version differs from TUI; reinstall the matching native package"
                .into(),
        );
    }
    if cfg.is_some() {
        let format = Command::new(HELPER).arg("--format-version").output()?;
        if !format.status.success()
            || String::from_utf8_lossy(&format.stdout).trim() != FORMAT_VERSION.to_string()
        {
            return Err("The installed keyboard helper needs updating. Rebuild and reinstall this project's native package before applying changes (makepkg -si).".into());
        }
    }
    let mut child = Command::new("/usr/bin/sudo")
        .arg(HELPER)
        .args(args)
        .stdin(if cfg.is_some() {
            Stdio::piped()
        } else {
            Stdio::inherit()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()?;
    if let Some(c) = cfg {
        child
            .stdin
            .take()
            .ok_or("stdin missing")?
            .write_all(toml::to_string(c)?.as_bytes())?;
    }
    let output = child.wait_with_output()?;
    if !output.status.success() {
        return Err("Privileged operation failed; see diagnostic above".into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}
#[derive(Debug)]
struct TerminalFailure(String);
impl std::fmt::Display for TerminalFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for TerminalFailure {}

fn outside<T>(
    t: &mut ratatui::DefaultTerminal,
    modes: &mut TerminalModes,
    action: impl FnOnce() -> Result<T>,
) -> Result<T> {
    let preparation = [
        modes.pause(),
        terminal::disable_raw_mode(),
        execute!(io::stdout(), LeaveAlternateScreen),
    ];
    let result = match preparation.into_iter().find_map(std::result::Result::err) {
        Some(error) => Err(error.into()),
        None => action(),
    };
    let restoration = [
        execute!(io::stdout(), EnterAlternateScreen),
        terminal::enable_raw_mode(),
        modes.resume(),
        t.clear(),
    ];
    if let Some(error) = restoration.into_iter().find_map(std::result::Result::err) {
        return Err(Box::new(TerminalFailure(format!(
            "Terminal restoration failed: {error}; action result: {}",
            result
                .as_ref()
                .err()
                .map(|e| e.to_string())
                .unwrap_or_else(|| "completed".into())
        ))));
    }
    result
}
fn tui(demo: bool) -> Result<()> {
    let prefs = preferences(demo)?;
    let cfg = if demo && !config_dir(demo)?.join("config.toml").exists() {
        demo_config()
    } else {
        load(demo)?
    };
    let ds = if demo {
        devices::demo_devices()
    } else {
        devices()?
    };
    let stop = StopSignals::install()?;
    let mut t = ratatui::init();
    let result = (|| -> Result<()> {
        let mut modes = TerminalModes::enable()?;
        let mut app = App::new(cfg, ds, prefs.layouts, demo, modes.enhanced());
        let mut refreshed = Instant::now();
        let mut dirty = true;
        let mut preview_second = None;
        loop {
            if stop.requested() {
                break;
            }
            dirty |= app.feedback.expire();
            if !demo && refreshed.elapsed() > Duration::from_secs(3) {
                if let Ok(ds) = devices() {
                    app.refresh_devices(ds);
                    dirty = true;
                }
                refreshed = Instant::now();
            }
            let current_second = app
                .preview
                .as_ref()
                .map(|(_, start)| start.elapsed().as_secs());
            if current_second != preview_second {
                dirty = true;
                preview_second = current_second;
            }
            if stop.requested() {
                break;
            }
            if dirty {
                t.draw(|f| app.draw(f))?;
                dirty = false;
            }
            let polled = event::poll(Duration::from_millis(100));
            if stop.requested() {
                break;
            }
            if !polled? {
                continue;
            }
            let received = event::read();
            if stop.requested() {
                break;
            }
            let event = received?;
            dirty = true;
            if let Event::Key(k) = event {
                app.feedback.observe(k);
                if k.kind == crossterm::event::KeyEventKind::Press
                    && k.code == KeyCode::Char('z')
                    && k.modifiers.contains(KeyModifiers::CONTROL)
                {
                    app.feedback.clear();
                    outside(&mut t, &mut modes, || {
                        unsafe {
                            libc::raise(libc::SIGTSTP);
                        }
                        Ok(())
                    })?;
                    continue;
                }
            }
            let effect = app.event(event);
            let action = (|| -> Result<bool> {
                match effect {
                    Effect::None => {}
                    Effect::Quit => return Ok(true),
                    Effect::Save => {
                        save(&app.cfg, demo)?;
                        app.saved();
                        if app.take_saved_quit() {
                            return Ok(true);
                        }
                    }
                    Effect::SaveLayout => {
                        write_atomic(
                            &config_dir(demo)?.join("ui.toml"),
                            &toml::to_string_pretty(&Preferences {
                                version: 1,
                                layouts: app.layout_choices.clone(),
                            })?,
                        )?;
                        app.message = "Layout preference saved; mappings unchanged.".into();
                    }
                    Effect::Review => {
                        validate(&app.cfg).map_err(io::Error::other)?;
                        if !demo {
                            let issues = diagnostics(&app.cfg);
                            if !issues.is_empty() {
                                return Err(issues.join("\n").into());
                            }
                            if app.cfg.assignments.iter().any(|a| {
                                !app.devices.iter().any(|d| d.id == a.device && d.connected)
                            }) {
                                return Err("A draft keyboard is disconnected; reconnect or remove its assignment before applying".into());
                            }
                        }
                        app.show_review(changes(&app.cfg, demo)?);
                    }
                    Effect::Apply => {
                        if demo {
                            app.message = "Demo: system changes are disabled.".into();
                        } else {
                            validate(&app.cfg).map_err(io::Error::other)?;
                            let issues = diagnostics(&app.cfg);
                            if !issues.is_empty() {
                                return Err(issues.join("\n").into());
                            }
                            ensure_connected(&app.cfg, &devices()?)?;
                            save(&app.cfg, false)?;
                            app.saved();
                            app.feedback.clear();
                            let (token, elapsed, observed, state) =
                                outside(&mut t, &mut modes, || {
                                    let token = privileged(&["apply"], Some(&app.cfg))?;
                                    let status =
                                        privileged(&["status", &token], None).ok().and_then(|s| {
                                            serde_json::from_str::<serde_json::Value>(&s).ok()
                                        });
                                    let remaining = status
                                        .as_ref()
                                        .filter(|s| {
                                            s["state"] == "pending" || s["state"] == "expired"
                                        })
                                        .and_then(|s| s["remaining"].as_u64())
                                        .filter(|n| *n <= 45);
                                    let state = status
                                        .as_ref()
                                        .and_then(|s| s["state"].as_str())
                                        .unwrap_or("unknown")
                                        .to_owned();
                                    Ok((
                                        token,
                                        45 - remaining.unwrap_or(45),
                                        remaining.is_some(),
                                        state,
                                    ))
                                })?;
                            if state == "confirmed" {
                                app.preview = None;
                                app.message = "Helper reports this transaction confirmed.".into();
                            } else {
                                app.preview =
                                    Some((token, Instant::now() - Duration::from_secs(elapsed)));
                                app.message = if state == "expired" { "Helper reports test expired; independent recovery restores previous mappings." } else if observed { "Test outside this editor. Helper deadline observed; countdown is approximate." } else { "Test outside this editor. Deadline unavailable; countdown is estimated. Helper owns rollback." }.into();
                            }
                        }
                    }
                    Effect::Confirm | Effect::Revert => {
                        if let Some((token, _)) = app.preview.clone() {
                            let operation = if effect == Effect::Confirm {
                                "confirm"
                            } else {
                                "rollback"
                            };
                            app.feedback.clear();
                            outside(&mut t, &mut modes, || {
                                privileged(&[operation, &token], None)
                            })?;
                            app.preview = None;
                            app.message = format!("{operation} completed by helper.");
                        }
                    }
                    Effect::Disable => {
                        if demo {
                            app.message = "Demo: system changes are disabled.".into();
                        } else {
                            app.feedback.clear();
                            outside(&mut t, &mut modes, || privileged(&["disable"], None))?;
                            app.preview = None;
                            app.message = "Tool-owned mappings disabled.".into();
                        }
                    }
                }
                Ok(false)
            })();
            match action {
                Ok(true) => break,
                Ok(false) => {}
                Err(e) if e.is::<TerminalFailure>() => return Err(e),
                Err(e) => app.show_error(e.to_string()),
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
fn demo_config() -> Config {
    Config {
        version: FORMAT_VERSION,
        assignments: vec![Assignment {
            device: "0001:0001".into(),
            profile: omarchy_keylayers::Profile {
                version: FORMAT_VERSION,
                name: "My keyboard".into(),
                mappings: BTreeMap::from([
                    ("capslock".into(), "leftcontrol".into()),
                    ("rightalt".into(), "rightcontrol".into()),
                ]),
                layers: vec![],
            },
        }],
    }
}
fn ensure_connected(cfg: &Config, devices: &[devices::Device]) -> Result<()> {
    if cfg
        .assignments
        .iter()
        .any(|a| !devices.iter().any(|d| d.id == a.device && d.connected))
    {
        return Err(
            "A draft keyboard is disconnected; reconnect or remove its assignment before applying"
                .into(),
        );
    }
    Ok(())
}
fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    while args.first().is_some_and(|arg| arg == "--ascii") {
        args.remove(0);
    }
    if args.first().map(String::as_str) == Some("--plugin-version") {
        if args.get(1).map(String::as_str) != Some(env!("CARGO_PKG_VERSION")) {
            return Err(
                "Plugin version differs from native package; update both installations".into(),
            );
        }
        args.drain(..2);
    }
    while args.first().is_some_and(|arg| arg == "--ascii") {
        args.remove(0);
    }
    match args.first().map(String::as_str) {
        Some("--help" | "-h") if args.len() == 1 => {
            println!("Keyboard Studio — visual keyboard remapping\n\nUsage: omarchy-keylayers [--ascii] [COMMAND]\n\n  (no command)              Edit your real keyboard\n  --demo                    Explore an isolated demo\n  doctor                    Inspect configuration conflicts\n  status                    Show keyd service status\n  disable                   Remove this tool's active mappings\n  export <name> <file>      Export a portable profile\n  import <file>             Import a profile as a draft\n\nIn the editor: select a key, choose Change key, then Review & apply.\nF1 opens help. Saving a draft does not activate it.");
            Ok(())
        }
        Some("--version") if args.len() == 1 => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        None => tui(false),
        Some("--demo") if args[1..].iter().all(|arg| arg == "--ascii") => tui(true),
        Some("--render-demo") if args.len() == 3 => {
            let width: u16 = args[1].parse()?;
            let height: u16 = args[2].parse()?;
            if width > 300 || height > 150 {
                return Err("Render size must be at most 300x150".into());
            }
            let mut terminal =
                ratatui::Terminal::new(ratatui::backend::TestBackend::new(width, height))?;
            let mut app = App::new(
                demo_config(),
                devices::demo_devices(),
                BTreeMap::new(),
                true,
                false,
            );
            terminal.draw(|f| app.draw(f))?;
            for row in terminal
                .backend()
                .buffer()
                .content
                .chunks(width.max(1) as usize)
            {
                println!("{}", row.iter().map(|c| c.symbol()).collect::<String>());
            }
            Ok(())
        }
        Some("doctor") if args.len() == 1 => {
            let c = load(false)?;
            println!("{}", diagnostics(&c).join("\n"));
            for d in devices()? {
                println!("{} {}", d.id, d.name);
            }
            Ok(())
        }
        Some("status") if args.len() == 1 => {
            let status = Command::new("/usr/bin/systemctl")
                .args(["is-active", "keyd"])
                .output()?;
            print!("keyd: {}", String::from_utf8_lossy(&status.stdout));
            for p in fs::read_dir("/etc/keyd").into_iter().flatten().flatten() {
                if p.file_name()
                    .to_string_lossy()
                    .starts_with("omarchy-keylayers-")
                {
                    println!("{}", p.path().display());
                }
            }
            Ok(())
        }
        Some("disable") if args.len() == 1 => {
            privileged(&["disable"], None)?;
            Ok(())
        }
        Some("export") if args.len() == 3 => {
            let p = load(false)?
                .assignments
                .into_iter()
                .map(|a| a.profile)
                .chain(presets())
                .find(|p| p.name.eq_ignore_ascii_case(&args[1]))
                .ok_or("Profile not found")?;
            let text = toml::to_string_pretty(&p)?;
            if text.len() > DRAFT_LIMIT {
                return Err("Export exceeds import limit".into());
            }
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&args[2])?;
            f.write_all(text.as_bytes())?;
            Ok(())
        }
        Some("import") if args.len() == 2 => {
            let raw = fs::read(&args[1])?;
            if raw.len() > DRAFT_LIMIT {
                return Err("Import too large".into());
            }
            let profile = parse_profile(std::str::from_utf8(&raw)?).map_err(io::Error::other)?;
            validate_draft(&Config {
                version: FORMAT_VERSION,
                assignments: vec![Assignment {
                    device: "0001:0001".into(),
                    profile: profile.clone(),
                }],
            })
            .map_err(io::Error::other)?;
            let mut c = load(false)?;
            let ds = devices()?;
            println!(
                "Choose keyboard ID for imported profile ({}):",
                ds.iter()
                    .map(|d| d.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let mut id = String::new();
            io::stdin().read_line(&mut id)?;
            let id = id.trim();
            if !ds.iter().any(|d| d.id == id) {
                return Err("Unknown keyboard".into());
            }
            c.assignments.retain(|a| a.device != id);
            c.assignments.push(Assignment {
                device: id.into(),
                profile,
            });
            save(&c, false)
        }
        _ => {
            Err("Usage: omarchy-keylayers [--ascii] [--demo|doctor|status|disable|export <name> <file>|import <file>]".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(0);

    #[test]
    fn atomic_save_failure_can_be_retried_and_oversize_never_replaces_draft() {
        let directory = std::env::temp_dir().join(format!(
            "keylayers-save-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        fs::create_dir(&path).unwrap();
        assert!(write_atomic(&path, "first").is_err());
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_dir(&path).unwrap();
        write_atomic(&path, "saved").unwrap();
        assert!(write_atomic(&path, &"x".repeat(DRAFT_LIMIT + 1)).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "saved");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn every_assignment_must_still_have_a_connected_device() {
        let mut cfg = demo_config();
        let mut other = cfg.assignments[0].clone();
        other.device = "0002:0002".into();
        cfg.assignments.push(other);
        assert!(ensure_connected(&cfg, &devices::demo_devices()).is_err());
        cfg.assignments.pop();
        assert!(ensure_connected(&cfg, &devices::demo_devices()).is_ok());
    }

    #[test]
    fn saving_migrated_drafts_preserves_each_original_format() {
        let directory = std::env::temp_dir().join(format!(
            "keylayers-migrate-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        let path = directory.join("config.toml");
        let originals = [
            (
                1,
                "version=1\n[[assignments]]\ndevice=\"0001:0001\"\n[assignments.profile]\nversion=1\nname=\"Legacy\"\nhold=\"rightalt\"\n[assignments.profile.mappings]\nf=\"right\"\n",
            ),
            (
                2,
                "version=2\n[[assignments]]\ndevice=\"0001:0001\"\n[assignments.profile]\nversion=2\nname=\"Legacy\"\n[[assignments.profile.layers]]\nid=\"nav\"\nname=\"Navigation\"\nhold=\"rightalt\"\n[assignments.profile.layers.mappings]\nf=\"right\"\n",
            ),
        ];
        for (version, original) in originals {
            fs::write(&path, original).unwrap();
            let config = parse_config(original).unwrap();
            save_at(&path, &config).unwrap();
            assert_eq!(
                fs::read_to_string(directory.join(format!("config.v{version}.backup.toml")))
                    .unwrap(),
                original
            );
            assert_eq!(
                parse_config(&fs::read_to_string(&path).unwrap()).unwrap(),
                config
            );
        }
        fs::remove_dir_all(directory).unwrap();
    }
}
