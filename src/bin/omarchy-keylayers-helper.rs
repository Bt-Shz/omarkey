//! Root-only, bounded configuration installer. Never invoke this development binary as root.
use omarchy_keylayers::{FORMAT_VERSION, generate, parse_config, validate};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    error::Error,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::{
        fd::AsRawFd,
        unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;
const STATE: &str = "/var/lib/omarchy-keylayers";
const CONFIG: &str = "/etc/keyd";
const HELPER: &str = "/usr/lib/omarchy-keylayers/helper";
const LIMIT: u64 = 262_144;
const WINDOW: u64 = 45;
const GUI_PROTOCOL: u32 = 1;
type Files = BTreeMap<String, String>;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Active {
    owner: u32,
    files: Files,
    #[serde(default)]
    original_enabled: bool,
    #[serde(default)]
    original_running: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Pending {
    id: String,
    deadline: u64,
    before: Active,
    after: Active,
    committed: bool,
    was_running: bool,
}

fn now() -> Result<u64> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

fn secure_dir(path: &Path) -> Result<()> {
    for parent in path.ancestors().collect::<Vec<_>>().into_iter().rev() {
        let meta = fs::symlink_metadata(parent)?;
        if !meta.is_dir() || meta.uid() != 0 || meta.mode() & 0o022 != 0 {
            return Err(format!("unsafe directory: {}", parent.display()).into());
        }
    }
    Ok(())
}

fn create_dir(path: &Path) -> Result<()> {
    if !path.exists() {
        secure_dir(path.parent().ok_or("missing parent")?)?;
        fs::create_dir(path)?;
        let mode = if path == Path::new(CONFIG) {
            0o755
        } else {
            0o700
        };
        fs::set_permissions(path, fs::Permissions::from_mode(mode))?;
    }
    secure_dir(path)
}

fn read_file(path: &Path) -> Result<Option<String>> {
    let file = match OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
    {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    let m = file.metadata()?;
    if !m.is_file() || m.uid() != 0 || m.mode() & 0o022 != 0 || m.len() > LIMIT {
        return Err(format!("unsafe file: {}", path.display()).into());
    }
    let mut text = String::new();
    file.take(LIMIT + 1).read_to_string(&mut text)?;
    if text.len() as u64 > LIMIT {
        return Err("file exceeds limit".into());
    }
    Ok(Some(text))
}

fn atomic(path: &Path, text: &str) -> Result<()> {
    secure_dir(path.parent().ok_or("missing parent")?)?;
    if let Ok(m) = fs::symlink_metadata(path)
        && (!m.is_file() || m.uid() != 0 || m.mode() & 0o022 != 0)
    {
        return Err("refusing unsafe destination".into());
    }
    let temporary = path.with_extension(format!("tmp-{}-{}", std::process::id(), token()?));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(&temporary)?;
    let result = (|| -> Result<()> {
        file.write_all(text.as_bytes())?;
        if path.parent() == Some(Path::new(CONFIG)) {
            file.set_permissions(fs::Permissions::from_mode(0o644))?;
        }
        file.sync_all()?;
        fs::rename(&temporary, path)?;
        File::open(path.parent().ok_or("missing parent")?)?.sync_all()?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn remove(path: &Path) -> Result<()> {
    if read_file(path)?.is_some() {
        fs::remove_file(path)?;
    }
    File::open(path.parent().ok_or("missing parent")?)?.sync_all()?;
    Ok(())
}

fn state_path(name: &str) -> PathBuf {
    Path::new(STATE).join(name)
}
fn active() -> Result<Active> {
    Ok(match read_file(&state_path("active.json"))? {
        Some(s) => serde_json::from_str(&s)?,
        None => Active::default(),
    })
}
fn pending() -> Result<Option<Pending>> {
    read_file(&state_path("pending.json"))?
        .map(|s| serde_json::from_str(&s).map_err(Into::into))
        .transpose()
}
fn save_pending(p: &Pending) -> Result<()> {
    atomic(&state_path("pending.json"), &serde_json::to_string(p)?)
}

fn command(path: &str, args: &[&str]) -> Result<()> {
    let mut child = Command::new(path)
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    loop {
        if child.try_wait()?.is_some() {
            break;
        }
        if started.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("{path} timed out").into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let result = child.wait_with_output()?;
    if !result.status.success() {
        return Err(format!(
            "{} failed: {}",
            path,
            String::from_utf8_lossy(&result.stderr)
        )
        .into());
    }
    Ok(())
}

fn service_state(operation: &str) -> Result<String> {
    let mut child = Command::new("/usr/bin/systemctl")
        .args([operation, "keyd.service"])
        .env_clear()
        .env("LANG", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let started = Instant::now();
    while child.try_wait()?.is_none() {
        if started.elapsed() > Duration::from_secs(5) {
            let _ = child.kill();
            let _ = child.wait();
            return Err(
                format!("systemctl {operation} timed out; service state is unknown").into(),
            );
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output()?;
    let state = String::from_utf8(output.stdout)?.trim().to_owned();
    if !output.stderr.is_empty() || state.is_empty() {
        return Err(format!(
            "Cannot determine keyd service state: {}",
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    if !output.status.success() {
        let known_inactive = operation == "is-active"
            && output.status.code() == Some(3)
            && matches!(state.as_str(), "inactive" | "failed");
        let known_disabled = operation == "is-enabled"
            && output.status.code() == Some(1)
            && matches!(state.as_str(), "disabled" | "masked" | "masked-runtime");
        if !known_inactive && !known_disabled {
            return Err(format!(
                "systemctl {operation} failed; service state is unknown ({state})"
            )
            .into());
        }
    }
    Ok(state)
}

fn running() -> Result<bool> {
    match service_state("is-active")?.as_str() {
        "active" | "reloading" => Ok(true),
        "inactive" | "failed" => Ok(false),
        state => Err(format!("Cannot safely determine whether keyd is running ({state})").into()),
    }
}

fn enabled() -> Result<bool> {
    match service_state("is-enabled")?.as_str() {
        "enabled" | "enabled-runtime" | "linked" | "linked-runtime" | "alias" | "static"
        | "indirect" | "generated" => Ok(true),
        "disabled" | "masked" | "masked-runtime" => Ok(false),
        state => Err(format!("Cannot safely determine whether keyd is enabled ({state})").into()),
    }
}

fn safe_name(name: &str) -> bool {
    name.starts_with("omarchy-keylayers-")
        && name.ends_with(".conf")
        && name.len() < 100
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

fn actual(reject_foreign: bool) -> Result<Files> {
    let mut files = Files::new();
    for entry in fs::read_dir(CONFIG)? {
        let entry = entry?;
        let name = entry
            .file_name()
            .into_string()
            .map_err(|_| "non-UTF8 keyd filename")?;
        if name.ends_with(".conf") {
            if !safe_name(&name) {
                if reject_foreign {
                    return Err(format!(
                        "foreign keyd configuration: {name}; V1 will not merge it"
                    )
                    .into());
                }
                continue;
            }
            files.insert(
                name,
                read_file(&entry.path())?.ok_or("configuration disappeared")?,
            );
        }
    }
    Ok(files)
}

fn verify_owned(expected: &Files) -> Result<()> {
    if actual(false)? != *expected {
        return Err("keyd files changed externally; refusing to overwrite them".into());
    }
    Ok(())
}

fn matches_transaction(current: &Files, before: &Files, after: &Files) -> bool {
    current
        .keys()
        .chain(before.keys())
        .chain(after.keys())
        .all(|name| current.get(name) == before.get(name) || current.get(name) == after.get(name))
}

fn install(current: &Files, desired: &Files) -> Result<()> {
    for (name, content) in desired {
        if !safe_name(name) {
            return Err("invalid managed filename".into());
        }
        atomic(&Path::new(CONFIG).join(name), content)?;
    }
    for name in current.keys().filter(|n| !desired.contains_key(*n)) {
        if !safe_name(name) {
            return Err("invalid managed filename".into());
        }
        remove(&Path::new(CONFIG).join(name))?;
    }
    Ok(())
}

fn finish(p: &Pending) -> Result<()> {
    atomic(
        &state_path("active.json"),
        &serde_json::to_string(&p.after)?,
    )?;
    // Clearing the final mapping releases service ownership just like Disable.
    // Keep the committed journal until cleanup finishes so recovery can retry it.
    if p.after.files.is_empty() && matches!(actual(true), Ok(files) if files.is_empty()) {
        if !p.after.original_enabled && enabled()? {
            command("/usr/bin/systemctl", &["disable", "keyd.service"])?;
        }
        if !p.after.original_running && running()? {
            command("/usr/bin/systemctl", &["stop", "keyd.service"])?;
        }
    }
    remove(&state_path("pending.json"))
}

fn restore(p: &Pending, reload: bool) -> Result<()> {
    if p.committed {
        return finish(p);
    }
    let current = actual(false)?;
    if !matches_transaction(&current, &p.before.files, &p.after.files) {
        return Err(
            "external edits detected during rollback; retained recovery journal for administrator"
                .into(),
        );
    }
    install(&current, &p.before.files)?;
    atomic(
        &state_path("active.json"),
        &serde_json::to_string(&p.before)?,
    )?;
    let no_foreign = actual(true).is_ok();
    if no_foreign && p.before.files.is_empty() && !p.before.original_enabled && enabled()? {
        command("/usr/bin/systemctl", &["disable", "keyd.service"])?;
    }
    if reload && running()? {
        command("/usr/bin/keyd", &["reload"])?;
        if no_foreign && !p.was_running && p.before.files.is_empty() {
            command("/usr/bin/systemctl", &["stop", "keyd.service"])?;
        }
    }
    remove(&state_path("pending.json"))
}

fn parse_uid(raw: &std::ffi::OsStr, name: &str) -> Result<u32> {
    let text = raw.to_str().ok_or_else(|| format!("non-UTF8 {name}"))?;
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(format!("invalid {name}").into());
    }
    let uid: u32 = text.parse().map_err(|_| format!("invalid {name}"))?;
    if uid == u32::MAX {
        return Err(format!("invalid {name}").into());
    }
    Ok(uid)
}

fn caller_from(
    sudo_uid: Option<&std::ffi::OsStr>,
    pkexec_uid: Option<&std::ffi::OsStr>,
) -> Result<u32> {
    match (sudo_uid, pkexec_uid) {
        (None, None) => Ok(0),
        (Some(sudo), None) => parse_uid(sudo, "SUDO_UID"),
        (None, Some(pkexec)) => parse_uid(pkexec, "PKEXEC_UID"),
        (Some(sudo), Some(pkexec)) => {
            let sudo_uid = parse_uid(sudo, "SUDO_UID")?;
            let pkexec_uid = parse_uid(pkexec, "PKEXEC_UID")?;
            if sudo_uid != pkexec_uid {
                return Err("inconsistent SUDO_UID and PKEXEC_UID".into());
            }
            Ok(sudo_uid)
        }
    }
}

fn caller() -> Result<u32> {
    caller_from(
        std::env::var_os("SUDO_UID").as_deref(),
        std::env::var_os("PKEXEC_UID").as_deref(),
    )
}
fn authorize(owner: u32) -> Result<()> {
    let uid = caller()?;
    if uid != 0 && uid != owner {
        return Err("transaction belongs to another user".into());
    }
    Ok(())
}

fn token() -> Result<String> {
    let mut bytes = [0u8; 16];
    File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
fn valid_token(token: &str) -> bool {
    token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn begin(files: Files) -> Result<String> {
    if pending()?.is_some() {
        return Err("unfinished preview: wait for rollback or run recover".into());
    }
    let mut before = active()?;
    if !before.files.is_empty() {
        authorize(before.owner)?;
    }
    verify_owned(&before.files)?;
    if !files.is_empty() {
        actual(true)?;
    }
    if before.files.is_empty() {
        before.original_enabled = enabled()?;
        before.original_running = running()?;
    }
    for (name, content) in &files {
        if !safe_name(name) {
            return Err("invalid managed filename".into());
        }
        let candidate = state_path(name);
        atomic(&candidate, content)?;
        let checked = command(
            "/usr/bin/keyd",
            &["check", candidate.to_str().ok_or("non-UTF8 path")?],
        );
        remove(&candidate)?;
        checked?;
    }
    // Recover is armed independently of the terminal before any keymap is modified.
    command(
        "/usr/bin/systemctl",
        &["enable", "omarchy-keylayers-recover.service"],
    )?;
    let p = Pending {
        id: token()?,
        deadline: now()? + WINDOW,
        before: before.clone(),
        after: Active {
            owner: caller()?,
            files,
            original_enabled: before.original_enabled,
            original_running: before.original_running,
        },
        committed: false,
        was_running: running()?,
    };
    save_pending(&p)?;
    let unit = format!("omarchy-keylayers-rollback-{}", p.id);
    if let Err(e) = command(
        "/usr/bin/systemd-run",
        &[
            "--quiet",
            "--collect",
            "--unit",
            &unit,
            "--property=Type=exec",
            "--property=Restart=on-failure",
            HELPER,
            "worker",
            &p.id,
        ],
    ) {
        remove(&state_path("pending.json"))?;
        return Err(e);
    }
    let result = (|| {
        install(&p.before.files, &p.after.files)?;
        command("/usr/bin/systemctl", &["start", "keyd.service"])?;
        command("/usr/bin/keyd", &["reload"])
    })();
    if let Err(e) = result {
        restore(&p, true)?;
        return Err(e);
    }
    Ok(p.id)
}

fn confirm(id: &str) -> Result<()> {
    let mut p = pending()?.ok_or("no pending preview")?;
    if p.id != id {
        return Err("wrong transaction ID".into());
    }
    authorize(p.after.owner)?;
    if now()? >= p.deadline {
        restore(&p, true)?;
        return Err("preview expired and was reverted".into());
    }
    verify_owned(&p.after.files)?;
    if !running()? {
        return Err("keyd is not running; cannot confirm".into());
    }
    if !p.after.files.is_empty() {
        command("/usr/bin/systemctl", &["enable", "keyd.service"])?;
    }
    if now()? >= p.deadline {
        restore(&p, true)?;
        return Err("preview expired while confirming and was reverted".into());
    }
    p.committed = true;
    save_pending(&p)?;
    finish(&p)
}

fn lock() -> Result<File> {
    let path = Path::new("/run/omarchy-keylayers.lock");
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    let m = file.metadata()?;
    if !m.is_file() || m.uid() != 0 || m.mode() & 0o022 != 0 {
        return Err("unsafe lock file".into());
    }
    // flock's lifetime is exactly the lifetime of the returned file descriptor.
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(file)
}

fn metadata_probe(args: &[String]) -> Option<String> {
    match args {
        [flag] if flag == "--version" => Some(env!("CARGO_PKG_VERSION").to_owned()),
        [flag] if flag == "--format-version" => Some(FORMAT_VERSION.to_string()),
        [flag] if flag == "--gui-protocol" => Some(GUI_PROTOCOL.to_string()),
        _ => None,
    }
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if let Some(output) = metadata_probe(&args) {
        println!("{output}");
        return Ok(());
    }
    // The binary is installed root-owned; it is deliberately not setuid.
    if unsafe { libc::geteuid() } != 0 {
        return Err("run the installed helper through pkexec or sudo".into());
    }
    let op = args
        .first()
        .map(String::as_str)
        .ok_or("missing operation")?;
    let needs_id = matches!(op, "confirm" | "rollback" | "worker" | "status");
    if args.len() != if needs_id { 2 } else { 1 } {
        return Err("wrong argument count".into());
    }
    if needs_id && !valid_token(&args[1]) {
        return Err("invalid transaction ID".into());
    }
    if !matches!(
        op,
        "apply" | "confirm" | "rollback" | "worker" | "recover" | "disable" | "status"
    ) {
        return Err("unknown operation".into());
    }
    // Consume input before taking the transaction lock: a stalled terminal must
    // never prevent an already-armed rollback worker from acquiring that lock.
    let request = if op == "apply" {
        let mut input = String::new();
        std::io::stdin()
            .take(LIMIT + 1)
            .read_to_string(&mut input)?;
        if input.len() as u64 > LIMIT {
            return Err("request exceeds limit".into());
        }
        let config = parse_config(&input)?;
        validate(&config).map_err(|s| -> Box<dyn Error> { s.into() })?;
        let generated = generate(&config).map_err(|s| -> Box<dyn Error> { s.into() })?;
        Some(generated.into_iter().collect::<Files>())
    } else {
        None
    };
    // Starting keyd may start its required boot-recovery unit. Run that unit
    // before we hold the lock or create this preview's journal.
    if matches!(op, "apply" | "disable") {
        command(
            "/usr/bin/systemctl",
            &["start", "omarchy-keylayers-recover.service"],
        )?;
    }
    secure_dir(Path::new("/run"))?;
    let mut guard = Some(lock()?);
    create_dir(Path::new(STATE))?;
    create_dir(Path::new(CONFIG))?;
    match op {
        "status" => {
            let mut state = "unknown";
            let mut deadline = None;
            let mut remaining = 0;
            if let Some(p) = pending()?
                && p.id == args[1]
            {
                authorize(p.after.owner)?;
                remaining = p.deadline.saturating_sub(now()?);
                deadline = Some(p.deadline);
                state = if p.committed {
                    "confirmed"
                } else if remaining == 0 {
                    "expired"
                } else {
                    "pending"
                };
            }
            println!(
                "{}",
                serde_json::json!({"state": state, "deadline": deadline, "remaining": remaining})
            );
        }
        "apply" => {
            println!("{}", begin(request.ok_or("missing request")?)?);
        }
        "confirm" => confirm(&args[1])?,
        "rollback" => {
            let p = pending()?.ok_or("no pending preview")?;
            if p.id != args[1] {
                return Err("wrong transaction ID".into());
            }
            authorize(p.after.owner)?;
            restore(&p, true)?;
        }
        "worker" => {
            let Some(p) = pending()? else {
                return Ok(());
            };
            if p.id != args[1] {
                return Ok(());
            }
            let wait = p.deadline.saturating_sub(now()?).min(WINDOW);
            drop(guard.take());
            std::thread::sleep(Duration::from_secs(wait));
            guard = Some(lock()?);
            if let Some(p) = pending()?
                && p.id == args[1]
            {
                restore(&p, true)?;
            }
        }
        "recover" => {
            if let Some(p) = pending()? {
                restore(&p, false)?;
            }
        }
        "disable" => {
            if let Some(p) = pending()? {
                authorize(p.after.owner)?;
                restore(&p, true)?;
            }
            let before = active()?;
            if before.files.is_empty() {
                return Ok(());
            }
            authorize(before.owner)?;
            let id = begin(Files::new())?;
            confirm(&id)?;
        }
        _ => unreachable!(),
    }
    drop(guard);
    Ok(())
}

fn main() {
    if let Err(error) = run() {
        eprintln!("omarchy-keylayers-helper: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn files(values: &[(&str, &str)]) -> Files {
        values
            .iter()
            .map(|(a, b)| (a.to_string(), b.to_string()))
            .collect()
    }
    #[test]
    fn managed_names_cannot_escape_directory() {
        assert!(safe_name("omarchy-keylayers-0001-0001.conf"));
        for name in [
            "../evil.conf",
            "omarchy-keylayers-/evil.conf",
            "foreign.conf",
            "omarchy-keylayers-a.conf\n",
        ] {
            assert!(!safe_name(name));
        }
    }
    #[test]
    fn partial_apply_can_be_rolled_back() {
        let old = files(&[("a", "old"), ("b", "old")]);
        let new = files(&[("a", "new"), ("c", "new")]);
        assert!(matches_transaction(
            &files(&[("a", "new"), ("b", "old"), ("c", "new")]),
            &old,
            &new
        ));
        assert!(!matches_transaction(
            &files(&[("a", "user edit")]),
            &old,
            &new
        ));
        assert!(!matches_transaction(
            &files(&[("unexpected", "new")]),
            &old,
            &new
        ));
    }
    #[test]
    fn transaction_ids_are_bounded() {
        assert!(valid_token(&"a".repeat(32)));
        assert!(!valid_token("../../pending"));
        assert!(!valid_token(&"f".repeat(33)));
    }
    #[test]
    fn caller_parsing_supports_root_sudo_pkexec_and_rejects_inconsistency() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        assert_eq!(caller_from(None, None).unwrap(), 0);
        assert_eq!(caller_from(Some(OsStr::new("0")), None).unwrap(), 0);
        assert_eq!(caller_from(None, Some(OsStr::new("0"))).unwrap(), 0);
        assert_eq!(caller_from(Some(OsStr::new("1000")), None).unwrap(), 1000);
        assert_eq!(caller_from(None, Some(OsStr::new("1000"))).unwrap(), 1000);
        assert_eq!(
            caller_from(Some(OsStr::new("1000")), Some(OsStr::new("1000"))).unwrap(),
            1000
        );
        assert_eq!(
            caller_from(Some(OsStr::new("0")), Some(OsStr::new("0"))).unwrap(),
            0
        );

        assert!(caller_from(Some(OsStr::new("1000")), Some(OsStr::new("1001"))).is_err());
        assert!(caller_from(Some(OsStr::new("0")), Some(OsStr::new("1000"))).is_err());
        assert!(caller_from(Some(OsStr::new("1000")), Some(OsStr::new("0"))).is_err());

        for bad in [
            OsStr::new(""),
            OsStr::new("-1"),
            OsStr::new("+1000"),
            OsStr::new(" 1000"),
            OsStr::new("1000 "),
            OsStr::new("abc"),
            OsStr::new("4294967295"),
            OsStr::new("4294967296"),
            OsStr::from_bytes(&[0xff]),
        ] {
            assert!(
                caller_from(Some(bad), None).is_err(),
                "accepted SUDO_UID={bad:?}"
            );
            assert!(
                caller_from(None, Some(bad)).is_err(),
                "accepted PKEXEC_UID={bad:?}"
            );
            assert!(
                caller_from(Some(OsStr::new("1000")), Some(bad)).is_err(),
                "accepted inconsistent PKEXEC_UID={bad:?}"
            );
            assert!(
                caller_from(Some(bad), Some(OsStr::new("1000"))).is_err(),
                "accepted inconsistent SUDO_UID={bad:?}"
            );
        }
    }

    #[test]
    fn metadata_probes_report_expected_versions_without_privilege() {
        let probe = |args: &[&str]| -> Option<String> {
            let owned: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
            metadata_probe(&owned)
        };

        assert_eq!(
            probe(&["--version"]).as_deref(),
            Some(env!("CARGO_PKG_VERSION"))
        );
        assert_eq!(
            probe(&["--format-version"]).as_deref(),
            Some(FORMAT_VERSION.to_string().as_str())
        );
        assert_eq!(probe(&["--gui-protocol"]).as_deref(), Some("1"));
        assert_eq!(probe(&["apply"]), None);
        assert_eq!(probe(&["--gui-protocol", "extra"]), None);
        assert_eq!(probe(&[]), None);
    }
}
