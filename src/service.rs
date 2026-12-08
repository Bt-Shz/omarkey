use crate::devices::{Device, devices};
use omarchy_keylayers::{
    Config, FORMAT_VERSION, MAX_DRAFT_BYTES, OWNED_PREFIX, diagnostics, generate, validate,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, OpenOptions},
    io::{self, Read, Write},
    os::{fd::AsRawFd, unix::fs::OpenOptionsExt},
    path::Path,
    process::{Child, Command, ExitStatus, Stdio},
    time::{Duration, Instant},
};

const PKEXEC: &str = "/usr/bin/pkexec";
const HELPER: &str = "/usr/lib/omarchy-keylayers/helper";
const KEYD_DIR: &str = "/etc/keyd";
const WINDOW_SECS: u64 = 45;
const MAX_STDOUT_BYTES: usize = 16_384;
const MAX_STDERR_BYTES: usize = 4_096;
const MAX_DRAIN_BYTES: usize = 65_536;
const MAX_KEYD_FILE_BYTES: usize = 262_144;
const GUI_PROTOCOL: &str = "1";
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);
const OPERATION_TIMEOUT: Duration = Duration::from_secs(120);

/// Observed or fallback state of a pending privileged preview transaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    pub token: String,
    pub remaining: Option<u64>,
    pub state: String,
}

/// Validates and summarizes proposed changes, system diagnostics, connection state, and file diffs.
pub fn review(cfg: &Config, demo: bool) -> Result<String, String> {
    validate(cfg)?;
    if !demo {
        let issues = diagnostics(cfg);
        if !issues.is_empty() {
            return Err(issues.join("\n"));
        }
        let connected = devices().map_err(|e| e.to_string())?;
        ensure_connected(cfg, &connected)?;
    }
    render_review(cfg, demo, Path::new(KEYD_DIR))
}

/// Revalidates, saves the live draft, and invokes the privileged helper to apply.
pub fn apply(cfg: &Config) -> Result<Preview, String> {
    validate(cfg)?;
    let issues = diagnostics(cfg);
    if !issues.is_empty() {
        return Err(issues.join("\n"));
    }
    let connected = devices().map_err(|e| e.to_string())?;
    ensure_connected(cfg, &connected)?;
    apply_validated(cfg, |c| crate::storage::save(c, false), privileged)
}

/// Confirms a pending preview transaction identified by its 32-hex token.
pub fn confirm(token: &str) -> Result<(), String> {
    validate_token(token)?;
    privileged(&["confirm", token], None)?;
    Ok(())
}

/// Reverts a pending preview transaction identified by its 32-hex token.
pub fn revert(token: &str) -> Result<(), String> {
    validate_token(token)?;
    privileged(&["rollback", token], None)?;
    Ok(())
}

/// Disables tool-owned mappings via the privileged helper.
pub fn disable() -> Result<(), String> {
    privileged(&["disable"], None)?;
    Ok(())
}

/// Queries the bounded transaction status for a 32-hex token.
pub fn status(token: &str) -> Result<Preview, String> {
    validate_token(token)?;
    let raw = privileged(&["status", token], None)?;
    parse_status(token, &raw)
}

fn apply_validated<Save, Exec>(
    cfg: &Config,
    save_fn: Save,
    mut exec_fn: Exec,
) -> Result<Preview, String>
where
    Save: FnOnce(&Config) -> Result<(), String>,
    Exec: FnMut(&[&str], Option<&str>) -> Result<String, String>,
{
    validate(cfg)?;
    let payload = toml::to_string(cfg).map_err(|e| e.to_string())?;
    if payload.len() > MAX_DRAFT_BYTES {
        return Err("Configuration exceeds 64 KiB limit".into());
    }
    save_fn(cfg)?;
    let raw_token = exec_fn(&["apply"], Some(&payload))?;
    let token = raw_token.trim().to_owned();
    validate_token(&token)?;
    Ok(Preview {
        token,
        remaining: None,
        state: "pending".into(),
    })
}

fn ensure_connected(cfg: &Config, connected: &[Device]) -> Result<(), String> {
    if cfg.assignments.iter().any(|assignment| {
        !connected
            .iter()
            .any(|device| device.connected && device_matches(&device.id, &assignment.device))
    }) {
        return Err(
            "A draft keyboard is disconnected; reconnect or remove its assignment before applying"
                .into(),
        );
    }
    Ok(())
}

fn device_matches(connected_id: &str, assignment_id: &str) -> bool {
    connected_id == assignment_id
}

fn validate_token(token: &str) -> Result<(), String> {
    if token.len() == 32 && token.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err("Invalid transaction token; expected 32 hexadecimal characters".into())
    }
}

fn parse_status(token: &str, raw: &str) -> Result<Preview, String> {
    validate_token(token)?;
    let value: serde_json::Value = serde_json::from_str(raw.trim())
        .map_err(|e| format!("Malformed helper status JSON: {e}"))?;
    let obj = value
        .as_object()
        .ok_or_else(|| "Malformed helper status: expected JSON object".to_string())?;
    let state = obj
        .get("state")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Malformed helper status: missing state".to_string())?;
    if let Some(deadline) = obj.get("deadline")
        && !deadline.is_null()
        && deadline.as_u64().is_none()
    {
        return Err("Malformed helper status: invalid deadline".into());
    }
    let raw_remaining = obj
        .get("remaining")
        .and_then(|v| v.as_u64())
        .ok_or_else(|| "Malformed helper status: missing or invalid remaining".to_string())?;

    let remaining = match state {
        "pending" => {
            if raw_remaining > WINDOW_SECS {
                return Err("Malformed helper status: remaining exceeds preview window".into());
            }
            Some(raw_remaining)
        }
        "expired" => {
            if raw_remaining != 0 {
                return Err(
                    "Malformed helper status: expired transaction has non-zero remaining".into(),
                );
            }
            Some(0)
        }
        "confirmed" | "unknown" => None,
        other => {
            return Err(format!("Malformed helper status: unknown state {other:?}"));
        }
    };

    Ok(Preview {
        token: token.to_owned(),
        remaining,
        state: state.to_owned(),
    })
}

fn render_review(cfg: &Config, demo: bool, keyd_dir: &Path) -> Result<String, String> {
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
                key_name(source),
                key_name(output)
            ));
        }
        for layer in &assignment.profile.layers {
            text.push_str(&format!(
                "  Optional layer: {} (hold {}; consumes its ordinary behavior)\n",
                layer.name,
                key_name(&layer.hold)
            ));
            for (source, output) in &layer.mappings {
                text.push_str(&format!(
                    "    {} -> {}\n",
                    key_name(source),
                    key_name(output)
                ));
            }
        }
    }

    let generated: BTreeMap<String, String> = generate(cfg)?.into_iter().collect();
    let old = if demo {
        BTreeMap::new()
    } else {
        read_managed_keyd_files(keyd_dir)?
    };

    text.push_str("\nGenerated file replacements (- previous / + proposed):\n");
    for name in old.keys().chain(generated.keys()).collect::<BTreeSet<_>>() {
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

fn read_managed_keyd_files(keyd_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut old = BTreeMap::new();
    let entries = match fs::read_dir(keyd_dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(old),
        Err(e) => return Err(e.to_string()),
    };
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(OWNED_PREFIX) && name.ends_with(".conf") {
            if !entry.file_type().map_err(|e| e.to_string())?.is_file() {
                return Err("Cannot review a non-regular managed configuration".into());
            }
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW)
                .open(entry.path())
                .map_err(|e| e.to_string())?;
            let (bytes, truncated) =
                read_bounded(file, MAX_KEYD_FILE_BYTES).map_err(|e| e.to_string())?;
            if truncated {
                return Err(format!(
                    "Existing managed configuration {name} exceeds size limit"
                ));
            }
            let content = String::from_utf8(bytes).map_err(|e| e.to_string())?;
            old.insert(name, content);
        }
    }
    Ok(old)
}

fn key_name(key: &str) -> String {
    match key {
        "leftcontrol" => "Left Ctrl",
        "rightcontrol" => "Right Ctrl",
        "leftalt" => "Left Alt",
        "rightalt" => "Right Alt",
        "leftshift" => "Left Shift",
        "rightshift" => "Right Shift",
        "leftmeta" => "Left Super / Windows",
        "rightmeta" => "Right Super / Windows",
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
        "up" => "Up arrow",
        "down" => "Down arrow",
        "left" => "Left arrow",
        "right" => "Right arrow",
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
        "102nd" => "ISO extra key",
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
        _ => return key.to_uppercase(),
    }
    .into()
}

fn check_helper_compatibility() -> Result<(), String> {
    let version = run_helper_probe("--version")?;
    let format = run_helper_probe("--format-version")?;
    let protocol = run_helper_probe("--gui-protocol").map_err(|e| {
        format!(
            "{e}; rebuild and reinstall the matching native package for GUI protocol {GUI_PROTOCOL}"
        )
    })?;
    validate_helper_metadata(&version, &format, &protocol)
}

fn run_helper_probe(flag: &str) -> Result<String, String> {
    let mut cmd = Command::new(HELPER);
    cmd.arg(flag)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let child = cmd.spawn().map_err(|e| {
        format!(
            "Installed helper at {HELPER} could not be started ({e}); install or reinstall the matching native package"
        )
    })?;
    let bytes = run_child(child, None, "Helper compatibility check", PROBE_TIMEOUT)
        .map_err(|error| format!("Cannot verify installed helper ({flag}). Rebuild and reinstall this checkout with makepkg -fsi. Details: {error}"))?;
    String::from_utf8(bytes)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "Helper version output was not valid UTF-8".into())
}

fn validate_helper_metadata(version: &str, format: &str, protocol: &str) -> Result<(), String> {
    if version.trim() != env!("CARGO_PKG_VERSION") {
        return Err(
            "Installed helper version differs from application; reinstall the matching native package"
                .into(),
        );
    }
    if format.trim() != FORMAT_VERSION.to_string() {
        return Err(
            "The installed keyboard helper format version needs updating. Rebuild and reinstall this project's native package before applying changes."
                .into(),
        );
    }
    if protocol.trim() != GUI_PROTOCOL {
        return Err("Installed helper GUI protocol differs from application; rebuild and reinstall the matching native package".into());
    }
    Ok(())
}

fn pkexec_command(args: &[&str], has_stdin: bool) -> Command {
    let mut cmd = Command::new(PKEXEC);
    cmd.arg("--disable-internal-agent")
        .arg(HELPER)
        .args(args)
        .stdin(if has_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    cmd
}

fn privileged(args: &[&str], toml_payload: Option<&str>) -> Result<String, String> {
    check_helper_compatibility()?;
    if let Some(payload) = toml_payload
        && payload.len() > MAX_DRAFT_BYTES
    {
        return Err("Configuration exceeds 64 KiB limit".into());
    }
    let mut cmd = pkexec_command(args, toml_payload.is_some());
    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke {PKEXEC}: {e}"))?;
    let stdout = run_child(
        child,
        toml_payload.map(str::as_bytes),
        "Privileged operation",
        OPERATION_TIMEOUT,
    )?;
    String::from_utf8(stdout)
        .map(|s| s.trim().to_owned())
        .map_err(|_| "Helper output was not valid UTF-8".into())
}

fn run_child(
    mut child: Child,
    stdin_bytes: Option<&[u8]>,
    context: &str,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let result = run_child_io(&mut child, stdin_bytes, context, timeout);
    if result.is_err() && !matches!(child.try_wait(), Ok(Some(_))) {
        drop(child.stdin.take());
        drop(child.stdout.take());
        drop(child.stderr.take());
        // A privileged child may reject kill; never wait for it on the UI worker.
        let _ = child.kill();
        if !matches!(child.try_wait(), Ok(Some(_))) {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }
    result
}

fn nonblocking(pipe: &impl AsRawFd) -> io::Result<()> {
    let fd = pipe.as_raw_fd();
    // The owned pipe remains open throughout both fcntl calls.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 || unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn drain_pipe<R: Read>(
    pipe: &mut Option<R>,
    captured: &mut Vec<u8>,
    limit: usize,
    truncated: &mut bool,
) -> io::Result<()> {
    let Some(reader) = pipe.as_mut() else {
        return Ok(());
    };
    let mut chunk = [0; 4096];
    // Bound work per turn, so a continuously writing child cannot evade the deadline.
    for _ in 0..16 {
        match reader.read(&mut chunk) {
            Ok(0) => {
                *pipe = None;
                break;
            }
            Ok(n) => {
                let take = n.min(limit - captured.len());
                captured.extend_from_slice(&chunk[..take]);
                *truncated |= take < n;
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn run_child_io(
    child: &mut Child,
    stdin_bytes: Option<&[u8]>,
    context: &str,
    timeout: Duration,
) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + timeout;
    let input = stdin_bytes.unwrap_or_default();
    if input.len() > MAX_DRAFT_BYTES {
        return Err("Configuration exceeds 64 KiB limit".into());
    }
    let mut stdin = child.stdin.take();
    let mut stdout = Some(
        child
            .stdout
            .take()
            .ok_or_else(|| format!("{context}: stdout missing"))?,
    );
    let mut stderr = Some(
        child
            .stderr
            .take()
            .ok_or_else(|| format!("{context}: stderr missing"))?,
    );
    for pipe in [
        stdout.as_ref().map(|p| p.as_raw_fd()),
        stderr.as_ref().map(|p| p.as_raw_fd()),
        stdin.as_ref().map(|p| p.as_raw_fd()),
    ]
    .into_iter()
    .flatten()
    {
        nonblocking(&pipe).map_err(|e| format!("{context}: pipe setup failed: {e}"))?;
    }
    let mut written = 0;
    let mut input_error = None;
    let mut stdout_bytes = Vec::new();
    let mut stderr_bytes = Vec::new();
    let mut stdout_truncated = false;
    let mut stderr_truncated = false;
    let status = loop {
        if Instant::now() >= deadline {
            return Err(format!(
                "{context} timed out; check transaction status before retrying"
            ));
        }
        if written == input.len() {
            stdin = None;
        } else if let Some(pipe) = stdin.as_mut() {
            match pipe.write(&input[written..]) {
                Ok(0) => {
                    input_error = Some(io::Error::new(io::ErrorKind::WriteZero, "stdin closed"));
                    stdin = None;
                }
                Ok(n) => written += n,
                Err(e)
                    if matches!(
                        e.kind(),
                        io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
                    ) => {}
                Err(e) => {
                    input_error = Some(e);
                    stdin = None;
                }
            }
        } else if input_error.is_none() {
            input_error = Some(io::Error::other("stdin missing"));
        }
        drain_pipe(
            &mut stdout,
            &mut stdout_bytes,
            MAX_STDOUT_BYTES,
            &mut stdout_truncated,
        )
        .and_then(|()| {
            drain_pipe(
                &mut stderr,
                &mut stderr_bytes,
                MAX_STDERR_BYTES,
                &mut stderr_truncated,
            )
        })
        .map_err(|e| format!("{context}: failed to read helper output: {e}"))?;
        if let Some(status) = child
            .try_wait()
            .map_err(|e| format!("{context} wait failed: {e}"))?
            && stdout.is_none()
            && stderr.is_none()
        {
            break status;
        }
        std::thread::sleep(Duration::from_millis(5));
    };

    if !status.success() {
        return Err(format_command_error(
            status,
            &stderr_bytes,
            stderr_truncated,
        ));
    }

    if written < input.len() && input_error.is_none() {
        input_error = Some(io::Error::other(
            "helper exited before reading configuration",
        ));
    }
    if let Some(err) = input_error {
        return Err(format!("Failed to send configuration to helper: {err}"));
    }

    if stdout_truncated {
        return Err("Helper response exceeded size limit".into());
    }
    Ok(stdout_bytes)
}

fn read_bounded<R: Read>(mut reader: R, limit: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 1024];
    let mut truncated = false;
    let mut total_read: usize = 0;
    let drain_cap = limit.saturating_add(MAX_DRAIN_BYTES);

    loop {
        let n = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        };
        if buf.len() < limit {
            let take = n.min(limit - buf.len());
            buf.extend_from_slice(&chunk[..take]);
            if take < n {
                truncated = true;
            }
        } else {
            truncated = true;
        }
        total_read = total_read.saturating_add(n);
        if total_read >= drain_cap {
            break;
        }
    }
    Ok((buf, truncated))
}

fn sanitize_stderr(bytes: &[u8], truncated: bool) -> String {
    let text = String::from_utf8_lossy(bytes);
    let mut cleaned = String::new();
    for ch in text.trim().chars() {
        if ch == '\n' || ch == '\t' || !ch.is_control() {
            cleaned.push(ch);
        }
    }
    let cleaned = cleaned.trim().to_owned();
    if truncated && !cleaned.is_empty() {
        format!("{cleaned}... (truncated)")
    } else {
        cleaned
    }
}

fn format_command_error(status: ExitStatus, stderr_bytes: &[u8], stderr_truncated: bool) -> String {
    let stderr = sanitize_stderr(stderr_bytes, stderr_truncated);
    match status.code() {
        Some(126) => {
            if stderr.is_empty() {
                "Authentication was cancelled or dismissed.".into()
            } else {
                format!("Authentication was cancelled: {stderr}")
            }
        }
        Some(127) => {
            if stderr.is_empty() {
                "Authentication failed or the helper could not be executed.".into()
            } else {
                format!("Authentication or execution failed: {stderr}")
            }
        }
        Some(code) => {
            if stderr.is_empty() {
                format!("Privileged operation failed (exit code {code}).")
            } else {
                stderr
            }
        }
        None => {
            if stderr.is_empty() {
                "Privileged operation was terminated by a signal.".into()
            } else {
                format!("Privileged operation terminated by a signal: {stderr}")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use omarchy_keylayers::{Assignment, Layer, Profile};
    use std::{
        collections::BTreeSet,
        os::unix::process::ExitStatusExt,
        path::PathBuf,
        sync::atomic::{AtomicUsize, Ordering},
    };

    static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);

    struct TempDir(PathBuf);
    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "keylayers-service-{label}-{}-{}",
                std::process::id(),
                TEST_SEQ.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample_config() -> Config {
        Config {
            version: FORMAT_VERSION,
            assignments: vec![Assignment {
                device: "0001:0001".into(),
                profile: Profile {
                    version: FORMAT_VERSION,
                    name: "Work".into(),
                    mappings: BTreeMap::from([("capslock".into(), "leftcontrol".into())]),
                    layers: vec![Layer {
                        id: "nav".into(),
                        name: "Navigation".into(),
                        hold: "rightalt".into(),
                        mappings: BTreeMap::from([("f".into(), "right".into())]),
                    }],
                },
            }],
        }
    }

    fn device(id: &str, connected: bool) -> Device {
        Device {
            id: id.into(),
            name: "Keyboard".into(),
            fingerprint: format!("0003/{id}/phys:usb0/Keyboard"),
            connected,
            keys: BTreeSet::from([30, 44]),
            phys: "usb0".into(),
            uniq: String::new(),
        }
    }

    #[test]
    fn token_validation_enforces_exact_32_hex_across_operations() {
        let valid_lower = "0123456789abcdef0123456789abcdef";
        let valid_upper = "0123456789ABCDEF0123456789ABCDEF";
        assert!(validate_token(valid_lower).is_ok());
        assert!(validate_token(valid_upper).is_ok());

        for bad in [
            "",
            "0",
            &"a".repeat(31),
            &"a".repeat(33),
            &"g".repeat(32),
            "../../var/lib/omarchy-keylayers/0",
            "0123456789abcdef0123456789abcde\n",
            "0123456789abcdef 123456789abcdef",
        ] {
            assert!(validate_token(bad).is_err(), "accepted bad token {bad:?}");
            assert!(confirm(bad).is_err(), "confirm accepted bad token {bad:?}");
            assert!(revert(bad).is_err(), "revert accepted bad token {bad:?}");
            assert!(status(bad).is_err(), "status accepted bad token {bad:?}");
        }
    }

    #[test]
    fn status_parsing_accepts_valid_payloads_and_rejects_malformed_json() {
        let token = "a".repeat(32);

        let pending = parse_status(
            &token,
            r#"{"state":"pending","deadline":1700000045,"remaining":37}"#,
        )
        .unwrap();
        assert_eq!(
            pending,
            Preview {
                token: token.clone(),
                remaining: Some(37),
                state: "pending".into(),
            }
        );

        let expired = parse_status(
            &token,
            r#"{"state":"expired","deadline":1700000000,"remaining":0}"#,
        )
        .unwrap();
        assert_eq!(
            expired,
            Preview {
                token: token.clone(),
                remaining: Some(0),
                state: "expired".into(),
            }
        );

        let confirmed = parse_status(
            &token,
            r#"{"state":"confirmed","deadline":1700000045,"remaining":12}"#,
        )
        .unwrap();
        assert_eq!(
            confirmed,
            Preview {
                token: token.clone(),
                remaining: None,
                state: "confirmed".into(),
            }
        );

        let unknown = parse_status(
            &token,
            r#"{"state":"unknown","deadline":null,"remaining":0}"#,
        )
        .unwrap();
        assert_eq!(
            unknown,
            Preview {
                token: token.clone(),
                remaining: None,
                state: "unknown".into(),
            }
        );

        for malformed in [
            "",
            "not json",
            "[]",
            "\"pending\"",
            "{}",
            r#"{"state":123,"remaining":10}"#,
            r#"{"state":"rolling_back","remaining":10}"#,
            r#"{"state":"pending"}"#,
            r#"{"state":"pending","remaining":null}"#,
            r#"{"state":"pending","remaining":"10"}"#,
            r#"{"state":"pending","remaining":-1}"#,
            r#"{"state":"pending","remaining":46}"#,
            r#"{"state":"expired","remaining":5}"#,
            r#"{"state":"pending","deadline":"soon","remaining":10}"#,
        ] {
            assert!(
                parse_status(&token, malformed).is_err(),
                "accepted malformed status {malformed}"
            );
        }
    }

    #[test]
    fn apply_preserves_token_without_automatic_status_authentication() {
        let cfg = sample_config();
        let token = "b".repeat(32);
        let mut saved = false;
        let mut calls = Vec::new();

        let preview = apply_validated(
            &cfg,
            |c| {
                assert_eq!(c, &cfg);
                saved = true;
                Ok(())
            },
            |args, payload| {
                calls.push((
                    args.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>(),
                    payload.is_some(),
                ));
                match args {
                    ["apply"] => Ok(token.clone()),
                    other => panic!("unexpected helper args: {other:?}"),
                }
            },
        )
        .unwrap();

        assert!(saved);
        assert_eq!(calls, vec![(vec!["apply".into()], true)]);
        assert_eq!(
            preview,
            Preview {
                token,
                remaining: None,
                state: "pending".into(),
            }
        );
    }

    #[test]
    fn apply_trims_token_without_querying_status() {
        let cfg = sample_config();
        let token = "c".repeat(32);

        let preview = apply_validated(
            &cfg,
            |_| Ok(()),
            |args, _| match args {
                ["apply"] => Ok(format!("{token}\n")),
                other => panic!("unexpected helper args: {other:?}"),
            },
        )
        .unwrap();

        assert_eq!(
            preview,
            Preview {
                token,
                remaining: None,
                state: "pending".into(),
            }
        );
    }

    #[test]
    fn apply_rejects_oversize_or_invalid_config_before_saving() {
        let mut invalid = sample_config();
        invalid.assignments[0].profile.layers[0].hold.clear();
        let mut save_called = false;
        let err = apply_validated(
            &invalid,
            |_| {
                save_called = true;
                Ok(())
            },
            |_, _| panic!("helper must not run on invalid config"),
        )
        .unwrap_err();
        assert!(!save_called);
        assert!(err.contains("hold key"));

        assert!(review(&invalid, true).is_err());
    }

    #[test]
    fn connection_check_covers_empty_connected_hashed_disconnected_and_multi() {
        let empty = Config::default();
        assert!(ensure_connected(&empty, &[]).is_ok());

        let single = sample_config();
        assert!(ensure_connected(&single, &[device("0001:0001", true)]).is_ok());
        assert!(ensure_connected(&single, &[device("0001:0001", false)]).is_err());
        assert!(ensure_connected(&single, &[device("0002:0002", true)]).is_err());
        assert!(ensure_connected(&single, &[]).is_err());

        let mut hashed = sample_config();
        hashed.assignments[0].device = "0001:0001:deadbeef".into();
        assert!(ensure_connected(&hashed, &[device("0001:0001", true)]).is_err());
        assert!(ensure_connected(&hashed, &[device("0001:0001:deadbeef", true)]).is_ok());
        assert!(ensure_connected(&hashed, &[device("0001:0001", false)]).is_err());
        assert!(ensure_connected(&hashed, &[device("0001:0002", true)]).is_err());

        let mut multi = sample_config();
        let mut second = multi.assignments[0].clone();
        second.device = "0002:0002".into();
        multi.assignments.push(second);
        assert!(ensure_connected(&multi, &[device("0001:0001", true)]).is_err());
        assert!(
            ensure_connected(
                &multi,
                &[device("0001:0001", true), device("0002:0002", false)]
            )
            .is_err()
        );
        assert!(
            ensure_connected(
                &multi,
                &[device("0001:0001", true), device("0002:0002", true)]
            )
            .is_ok()
        );
    }

    #[test]
    fn review_renders_human_descriptions_and_keyd_file_diffs() {
        let cfg = sample_config();
        let demo_text = review(&cfg, true).unwrap();
        assert!(demo_text.contains("Device 0001:0001 · Work"));
        assert!(demo_text.contains("Caps Lock -> Left Ctrl"));
        assert!(demo_text.contains(
            "Optional layer: Navigation (hold Right Alt; consumes its ordinary behavior)"
        ));
        assert!(demo_text.contains("F -> Right arrow"));
        assert!(demo_text.contains("/etc/keyd/omarchy-keylayers-0001-0001.conf"));
        assert!(demo_text.contains("+ capslock = layer(control)"));

        let dir = TempDir::new("review-diff");
        let managed = dir.0.join("omarchy-keylayers-0001-0001.conf");
        fs::write(&managed, "[ids]\n0001:0001\n\n[main]\na = b\n").unwrap();
        let diff_text = render_review(&cfg, false, &dir.0).unwrap();
        assert!(diff_text.contains("- a = b"));
        assert!(diff_text.contains("+ capslock = layer(control)"));

        // Symlinked managed files must be rejected during review.
        fs::remove_file(&managed).unwrap();
        std::os::unix::fs::symlink("/etc/passwd", &managed).unwrap();
        assert!(render_review(&cfg, false, &dir.0).is_err());
    }

    #[test]
    fn pkexec_command_uses_fixed_paths_and_bounded_stderr_and_metadata_checks() {
        let cmd = pkexec_command(&["apply"], true);
        assert_eq!(cmd.get_program(), PKEXEC);
        let args: Vec<_> = cmd.get_args().collect();
        assert_eq!(args, ["--disable-internal-agent", HELPER, "apply"]);

        assert!(
            validate_helper_metadata(env!("CARGO_PKG_VERSION"), &FORMAT_VERSION.to_string(), "1")
                .is_ok()
        );
        assert!(
            validate_helper_metadata("0.0.0-mismatch", &FORMAT_VERSION.to_string(), "1").is_err()
        );
        assert!(validate_helper_metadata(env!("CARGO_PKG_VERSION"), "999", "1").is_err());
        for protocol in ["", "0", "2", "garbage"] {
            let error = validate_helper_metadata(
                env!("CARGO_PKG_VERSION"),
                &FORMAT_VERSION.to_string(),
                protocol,
            )
            .unwrap_err();
            assert!(error.contains("reinstall"));
            assert!(error.contains("GUI protocol"));
        }

        let big = vec![b'x'; MAX_STDERR_BYTES + 512];
        let (captured, truncated) = read_bounded(&big[..], MAX_STDERR_BYTES).unwrap();
        assert_eq!(captured.len(), MAX_STDERR_BYTES);
        assert!(truncated);

        let err = format_command_error(
            ExitStatus::from_raw(126 << 8),
            b"polkit dismissed\x07\r\n",
            false,
        );
        assert!(!err.contains('\x07'));
        assert!(err.contains("Authentication was cancelled"));

        let empty_126 = format_command_error(ExitStatus::from_raw(126 << 8), b"", false);
        assert!(empty_126.contains("cancelled"));

        let truncated_err =
            format_command_error(ExitStatus::from_raw(1 << 8), b"helper error", true);
        assert!(truncated_err.ends_with("... (truncated)"));
    }

    fn fake_helper(script: &str) -> Child {
        Command::new("/bin/sh")
            .args(["-c", script])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    #[test]
    fn child_deadline_bounds_blocked_stdin_and_process_wait() {
        let child = fake_helper("exec sleep 2");
        let pid = child.id();
        let start = Instant::now();
        let error = run_child(
            child,
            Some(&vec![b'x'; MAX_DRAFT_BYTES]),
            "Fake helper",
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.contains("timed out"));
        assert!(start.elapsed() < Duration::from_secs(1));
        // Allow the detached reaper to collect the killed unprivileged process.
        for _ in 0..100 {
            if unsafe { libc::kill(pid as libc::pid_t, 0) } == -1 {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("timed-out child was not reaped");
    }

    #[test]
    fn child_deadline_bounds_pipes_retained_after_parent_exit() {
        let start = Instant::now();
        let error = run_child(
            fake_helper("sleep 0.4 & exit 0"),
            None,
            "Fake helper",
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.contains("timed out"));
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn child_drains_oversize_output_while_writing_input() {
        let script = "head -c 262144 /dev/zero; head -c 262144 /dev/zero >&2; cat >/dev/null";
        let error = run_child(
            fake_helper(script),
            Some(&vec![b'x'; MAX_DRAFT_BYTES]),
            "Fake helper",
            Duration::from_secs(2),
        )
        .unwrap_err();
        assert_eq!(error, "Helper response exceeded size limit");
    }

    #[test]
    fn child_caps_stderr_and_returns_small_stdout() {
        let output = run_child(
            fake_helper("head -c 262144 /dev/zero >&2; cat >/dev/null; printf token"),
            Some(b"draft"),
            "Fake helper",
            Duration::from_secs(2),
        )
        .unwrap();
        assert_eq!(output, b"token");

        let error = run_child(
            fake_helper("head -c 262144 /dev/zero | tr '\\000' x >&2; exit 1"),
            None,
            "Fake helper",
            Duration::from_secs(2),
        )
        .unwrap_err();
        assert_eq!(
            error,
            format!("{}... (truncated)", "x".repeat(MAX_STDERR_BYTES))
        );
    }

    #[test]
    fn child_rejects_oversize_input() {
        let error = run_child(
            fake_helper("exec sleep 2"),
            Some(&vec![b'x'; MAX_DRAFT_BYTES + 1]),
            "Fake helper",
            Duration::from_millis(100),
        )
        .unwrap_err();
        assert!(error.contains("64 KiB"));
    }
}
