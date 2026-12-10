# omarkey

Native Rust desktop editor for keyboard remapping on Omarchy. Remap ordinary keys and sided modifiers, or add optional momentary hold layers. The GUI edits drafts; keyd handles input after an authenticated, reversible test. The editor can close after confirmation.

Source: [Bt-Shz/omarkey](https://github.com/Bt-Shz/omarkey). MIT license; bundled fonts retain their OFL notices.

**Development version 0.1.0.** Targets Omarchy 4.5.0, Linux/systemd, keyd ≥2.6.0, Polkit, and Wayland/X11 with Vulkan. Automated checks cover GUI interactions, drafts, isolated helper transactions, and rendering. Live Polkit dialogs, physical keyboard behavior, reboot/power-loss recovery, suspend/resume, and touchpad interaction still require release validation. Repository publication does not establish hardware readiness.

## Features

- Keyboard, Layers, Devices, and Test workspaces.
- Clickable ANSI/ISO diagrams, searchable outputs, sided modifiers, Undo/Redo, and restore actions.
- Explicit device selection and saved diagram preferences: ANSI/ISO TKL, full-size, and ANSI 60%.
- Named hold layers with ESDF, Vim (HJKL), WASD, or custom mappings; ordinary remaps need no layer.
- Separate draft saving and activation; 45-second test, explicit Keep/Revert, independent rollback, and boot recovery.
- Versioned TOML import/export, conflict diagnostics, isolated demo, light/dark appearance, and reduced motion.
- Logical tester showing post-remap input delivered to the focused window.

## Build and install

Build as an ordinary user. Rust ≥1.95 and Cargo required. Runtime dependencies are declared in PKGBUILD: keyd ≥2.6.0, Polkit with a running desktop authentication agent, systemd, Wayland/X11 libraries, Vulkan runtime/driver, and fontconfig. Authentication uses the desktop agent; terminal password fallback is disabled.

```bash
git clone https://github.com/Bt-Shz/omarkey.git
cd omarkey
cargo build --release --locked
cargo test --locked
makepkg -fsi
omarkey
```

The package installs the GUI, matching privileged helper, Polkit policy, recovery service, and desktop launcher. Installation activates no mappings. Launch **omarkey** from the application launcher or terminal. Reinstall after GUI/plugin updates: an older development helper may share version 0.1.0 while lacking required format/protocol probes.

Explore without installing or changing mappings:

```bash
cargo run --locked --bin omarkey -- --demo
```

Without `--demo`, source builds can edit real-device drafts; activation requires the matching installed helper. Demo drafts are isolated and cannot apply changes.

### Existing Keylayers / Keyboard Studio installations

The public package/command is now `omarkey`; the helper build artifact is `omarkey-helper`. Before replacing an installed `omarchy-keylayers` package, disable its mappings through its existing GUI or `omarchy-keylayers disable`. Install omarkey, then review/test the draft again. The packages conflict because they share recovery resources; inspect the package manager's replacement prompt.

Storage and recovery identifiers deliberately remain stable:

| Resource | Retained identifier |
| --- | --- |
| Draft directory | `$XDG_CONFIG_HOME/omarchy-keylayers/` (default `~/.config/omarchy-keylayers/`) |
| Demo drafts | `demo/` under that directory |
| Helper / Polkit action | `/usr/lib/omarchy-keylayers/helper` / `org.omarchy.keylayers.manage` |
| Managed keyd files | `/etc/keyd/omarchy-keylayers-*.conf` |
| Transaction journal | `/var/lib/omarchy-keylayers/` |
| Recovery / rollback units | `omarchy-keylayers-recover.service` / `omarchy-keylayers-rollback-*` |
| Plugin / Wayland app ID | `shz.keylayers` / `omarchy-keylayers` |

Do not manually rename these resources. Retaining them preserves drafts, ownership records, and recovery state without migration. The internal Rust library crate also retains its original name.

### Optional Omarchy menu plugin

Install the native package first:

```bash
omarchy plugin add https://github.com/Bt-Shz/omarkey --enable
omarchy-shell shell summon shz.keylayers '{}'
```

The plugin opens the GUI without a terminal; installing it does not build/install the native package. Its version handshake rejects mismatched plugin/native versions. The existing plugin identity remains `shz.keylayers`.

## Remap a keyboard

1. Open **Devices**, find your keyboard, and click **Select keyboard**. This target carries across workspaces. Choose the closest diagram; geometry changes only the drawing. A laptop keyboard may appear as **AT Translated Set 2 keyboard**.
2. Open **Keyboard**, keep **View layer → Normal keys**, click **Caps Lock**, search `ctrl`, and select **Left Ctrl**. For F→Up, click F and select Up. No layer needed.
3. Use **Ctrl+Z** / **Ctrl+Y** for Undo/Redo. A remap's trash icon restores the original key. **More options → Save draft** or **Ctrl+S** saves without activation.
4. Click **Review changes**, resolve conflicts, inspect every affected device, and start the **45s test**. Authenticate, then test in another application.
5. Return and choose **Keep changes** before expiry, or **Revert now**. The helper owns the deadline; the countdown is an estimate. Closing the GUI leaves rollback armed. **Refresh status** explicitly authenticates without recurring prompts.

In **Layers**, add a preset/custom layer, choose a distinct safe hold key, then assign outputs. **View layer** previews a draft; it does not activate a physical hold. Hold keys are consumed, with no tap action. ESDF uses Right Alt: F→Right, D→Down, S→Left, E→Up, G→Home, H→End. Right Alt then stops acting as Alt/AltGr or dictation. Shift/Ctrl combine with navigation. Multiple held layers use keyd's most recently activated matching binding, falling through other active layers and the base map.

**Test → Start testing** observes post-remap input received by this window; Escape stops testing. It cannot identify a physical keyboard or simulate drafts.

## CLI and saved data

```text
omarkey [--demo|--help|--version]
omarkey doctor
omarkey status
omarkey disable
omarkey export <name> <file>
omarkey import <file>
```

`doctor` reports conflicts and detected IDs/names. `status` reports keyd activity and managed files. `disable` authenticates and removes this tool's mappings. `export` searches saved assignments before built-in presets, writes a portable profile without device IDs, and refuses overwrite. `import` validates a profile, asks for an attached keyboard ID in the terminal, and saves a draft without applying it.

Drafts use `config.toml`; diagram preferences use `ui.toml` in the retained config directory. V1/V2 drafts migrate in memory; the first explicit save backs up the original as `config.v1.backup.toml` or `config.v2.backup.toml`. Drafts/imports are limited to 64 KiB; the helper independently limits requests to 256 KiB and revalidates them.

Example portable v3 profile; import it and choose your keyboard:

```toml
version = 3
name = "My keyboard"
layers = []

[mappings]
capslock = "leftcontrol"
```

## Limits and recovery

- Up to 16 assignments, 256 normal remaps per keyboard, eight layers, and 64 mappings per layer. Incomplete layers can be saved; activation needs a hold key and at least one mapping.
- Escape, Enter, and Backspace remain protected source keys. Holds must be distinct and cannot overlap normal remaps or mappings inside layers. Commands, macros, app-specific mappings, tap/hold actions, chord outputs, and wildcard selectors are excluded.
- Linux capabilities do not reveal exact geometry. Identical vendor/product selectors receive the same mappings. Full hashed selectors are accepted by the backend but conservatively shown as disconnected until interface correlation is supported.
- Activation refuses any foreign `.conf` in `/etc/keyd/`, including disjoint profiles. It never merges unrelated files. Consumed keys can conflict with Hyprland bindings; virtual input may bypass physical-device settings. Confirmed mappings apply system-wide, including consoles and login sessions.
- The ordinary-user GUI delegates writes through graphical pkexec. The helper arms independent rollback before writes and recovers unfinished transactions before keyd starts at boot. External edits to managed files block rollback and require manual resolution.
- Disable via **More options → Help & recovery → Disable active mappings**, or `omarkey disable`. The helper restores recorded keyd state unless another configuration adopted the service. Emergency sequence: **Backspace + Escape + Enter** stops keyd.
- Disable before uninstalling the native package. Removing the plugin leaves mappings active. If cleanup fails and package removal continues, reinstall to regain the helper, resolve conflicts, then disable cleanly. Verify laptop touchpad disable-while-typing.

## Development checks

```bash
bash scripts/check.sh
python scripts/cli_smoke.py
python scripts/integration.py --require
cargo test --locked --bin omarkey gui::visual_tests::render_for_review -- --ignored --nocapture
makepkg -f
```

`check.sh` checks formatting, Rust/headless GUI tests, strict Clippy, release compilation, and plugin validation. CLI tests use isolated drafts. Integration tests run in unprivileged user/mount namespaces and a chroot with mocked keyd/systemd boundaries; `--require` fails when isolation is unavailable. Optional real keyd parser and pinned 2.6.0 in-memory engine fixtures test generated configs without host devices; see scripts/integration.py.

The ignored render test writes light/dark, small/full-size, dialog, and 150% zoom PNGs under `target/gui-review-tokyo/` for inspection. `makepkg -f` builds without installing. Use an isolated VM or disposable keyboard for remaining live authentication, modifier release ordering, typing layouts, repeat, suspend/reboot, power-loss, removal, and touchpad checks. General-distribution release validation remains incomplete.
