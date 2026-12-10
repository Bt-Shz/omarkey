mod devices;
mod gui;
mod layouts;
mod service;
mod storage;

use omarchy_keylayers::{
    Assignment, Config, FORMAT_VERSION, MAX_DRAFT_BYTES, diagnostics, parse_profile, presets,
    validate_draft,
};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::OpenOptionsExt,
    process::Command,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("--plugin-version") {
        if args.get(1).map(String::as_str) != Some(env!("CARGO_PKG_VERSION")) {
            return Err(
                "Plugin version differs from native package; update both installations".into(),
            );
        }
        args.drain(..2);
    }
    match args.first().map(String::as_str) {
        None => gui::launch(false).map_err(Into::into),
        Some("--demo") if args.len() == 1 => gui::launch(true).map_err(Into::into),
        Some("--help" | "-h") if args.len() == 1 => {
            println!(
                "omarkey — native keyboard remapping\n\nUsage: omarkey [COMMAND]\n\n  (no command)              Open the graphical editor\n  --demo                    Explore an isolated demo; cannot apply\n  doctor                    Inspect configuration conflicts\n  status                    Show keyd service status\n  disable                   Remove this tool's active mappings\n  export <name> <file>       Export a portable profile\n  import <file>             Import a profile as a draft\n\nSelect a key in the Keyboard tab, choose what it sends, then Review changes.\nSaving a draft does not activate it. Layers are optional."
            );
            Ok(())
        }
        Some("--version") if args.len() == 1 => {
            println!("{}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        Some("doctor") if args.len() == 1 => {
            let cfg = storage::load(false)?;
            println!("{}", diagnostics(&cfg).join("\n"));
            for device in devices::devices()? {
                println!("{} {}", device.id, device.name);
            }
            Ok(())
        }
        Some("status") if args.len() == 1 => {
            let status = Command::new("/usr/bin/systemctl")
                .args(["is-active", "keyd"])
                .output()?;
            print!("keyd: {}", String::from_utf8_lossy(&status.stdout));
            for entry in fs::read_dir("/etc/keyd").into_iter().flatten().flatten() {
                if entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with(omarchy_keylayers::OWNED_PREFIX)
                {
                    println!("{}", entry.path().display());
                }
            }
            Ok(())
        }
        Some("disable") if args.len() == 1 => service::disable().map_err(Into::into),
        Some("export") if args.len() == 3 => {
            let profile = storage::load(false)?
                .assignments
                .into_iter()
                .map(|a| a.profile)
                .chain(presets())
                .find(|p| p.name.eq_ignore_ascii_case(&args[1]))
                .ok_or("Profile not found")?;
            let text = toml::to_string_pretty(&profile)?;
            if text.len() > MAX_DRAFT_BYTES {
                return Err("Export exceeds import limit".into());
            }
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&args[2])?;
            file.write_all(text.as_bytes())?;
            Ok(())
        }
        Some("import") if args.len() == 2 => {
            let file = fs::OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NONBLOCK)
                .open(&args[1])?;
            if !file.metadata()?.is_file() {
                return Err("Import must be a regular file".into());
            }
            let mut raw = Vec::new();
            file.take(MAX_DRAFT_BYTES as u64 + 1)
                .read_to_end(&mut raw)?;
            if raw.len() > MAX_DRAFT_BYTES {
                return Err("Import too large".into());
            }
            let profile = parse_profile(std::str::from_utf8(&raw)?)?;
            validate_draft(&Config {
                version: FORMAT_VERSION,
                assignments: vec![Assignment {
                    device: "0001:0001".into(),
                    profile: profile.clone(),
                }],
            })?;
            let mut cfg = storage::load(false)?;
            let devices = devices::devices()?;
            println!(
                "Choose keyboard ID for imported profile ({}):",
                devices
                    .iter()
                    .map(|d| d.id.as_str())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
            let mut id = String::new();
            io::stdin().read_line(&mut id)?;
            let id = id.trim();
            if !devices.iter().any(|d| d.id == id) {
                return Err("Unknown keyboard".into());
            }
            cfg.assignments.retain(|a| a.device != id);
            cfg.assignments.push(Assignment {
                device: id.into(),
                profile,
            });
            storage::save(&cfg, false).map_err(Into::into)
        }
        _ => Err(
            "Usage: omarkey [--demo|doctor|status|disable|export <name> <file>|import <file>]"
                .into(),
        ),
    }
}
