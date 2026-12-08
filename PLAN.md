# Keyboard Studio GUI roadmap

Updated 2026-12-07. Native Rust GUI and Agora-inspired redesign implemented. Live Polkit and physical keyboard release validation remain outstanding; development has not changed host keyboard mappings.

## Product and interaction

Normal key and modifier remapping is the primary task. Layers are optional. Four focused workspaces keep unrelated controls separate:

- **Keyboard**: device picker, physical diagram, and compact existing-remap rows. Click a key or pencil to open its assignment dialog. Pick a source, search outputs, and select a key or modifier; successful assignment closes the dialog. Trash restores an override, with undo available.
- **Layers**: overview rows with trigger and binding counts. Add layer opens a custom/preset dialog. Editing stays within Layers. The gear opens naming and trigger settings. Triggers can use any supported safe key; incompatible triggers or preset mappings are rejected.
- **Devices**: keyboard names, connection status, per-device geometry selector, and shared-selector warnings. Technical identity and attachment data stay under Details. Explicit device IDs remain an advanced option.
- **Test**: dedicated Start/Stop controls, held-key chips, and live input highlighting. Escape stops capture. It observes post-remap window input, cannot identify the originating keyboard, and never simulates draft edits.

The header contains centered icon-and-label pill tabs, **Review changes**, and **More options** (`⋯`), with no branding or duplicate device picker. The keyboard workspace is centered within a bounded column. The menu contains Save draft, Undo, appearance, Reduce motion, and Help & recovery. Ctrl+S and Ctrl+Z/Ctrl+Y remain available. Draft and worker status stay in the footer; failures remain visible.

**Review changes** validates and explains the proposed mappings. Generated files are available under Configuration details. The explicit 45-second test uses graphical authentication and an independent rollback worker; Keep changes and Revert now remain distinct from saving a draft. Status refresh is explicit to avoid recurring authentication prompts.

## Visual direction

Reference: supplied Agora screenshots and [Agora Product](https://www.agora.xyz/#Product).

| Role | Default Tokyo Night token |
| --- | --- |
| Canvas | `#1A1B26` |
| Surface | `#24283B` |
| Border | `#3B4261` |
| Foreground | `#C0CAF5` |
| Secondary text | `#9AA5CE` |
| Selection / remaps / layers | `#7AA2F7` / `#7DCFFF` / `#BB9AF7` |

Geist provides modern proportional interface text, with clear headings and restrained supporting copy. Thin vector icons replace repeated labels and backend codes; icon controls retain accessible names, hover descriptions, and keyboard focus. Keycaps keep physical legends and small output badges. Protected keys use lock icons. Light appearance remains optional.

Motion is limited to a 160 ms sliding tab pill and a finite workspace fade. It repaints only while transitioning; Reduce motion skips the fade and snaps the pill. Transition tests use a 60 fps input clock so they verify intermediate frames and termination.

The initial page shows the diagram and current mappings. Assignment, creation, trigger selection, and technical details appear on demand. Layouts wrap or scroll at 800×600, 150% zoom, and HiDPI without reducing keycaps below a readable minimum. Render and inspect real UI output after layout changes.

## Implementation boundaries

- `src/gui.rs`: app state, validated edit actions, undo/redo, background workers, close guards, and modal coordination.
- `src/gui/workspace_views.rs`: shell navigation, Keyboard, Test, assignment picker, and status.
- `src/gui/layer_views.rs`: layer overview, editor, creation, and settings.
- `src/gui/device_views.rs`: device management and layout preferences.
- `src/gui/theme.rs`, `icons.rs`, `keyboard_canvas.rs`: shared typography, palette, icons, geometry, and interaction states.
- `src/storage.rs`: bounded, atomic draft/preference persistence and non-overwriting migration backups.
- `src/service.rs`: bounded helper communication, compatibility probes, diagnostics, and graphical authentication on worker threads.
- `src/lib.rs`: UI-independent schema, validation, compiler, presets, and conflict checks.
- `src/bin/omarchy-keylayers-helper.rs`: privileged ownership checks, transactions, systemd recovery, and independent rollback.

Retain Rust ≥1.95, egui/eframe 0.38, Wayland/X11, Vulkan, keyd ≥2.6.0, and Polkit. No new UI framework or icon dependency is needed. Geist is embedded from its official Vercel release; its OFL notice ships in the source and native package. Desktop and Omarchy launchers open the GUI directly.

## Invariants

- V3 config, 16 assignments, 256 normal remaps per device, eight optional layers with 64 mappings each; 64 KiB draft/import limit and 256 KiB helper request limit.
- V1/v2 migrate in memory; originals are backed up on explicit save. Demo data stays isolated and cannot apply system changes.
- Escape, Enter, and Backspace remain protected sources. Hold triggers cannot overlap normal remaps, other triggers, or layer mappings. No arbitrary commands, macros, chords, tap/hold overload, or wildcard selectors.
- Attachment fingerprint, keyd selector, and diagram geometry remain separate. Geometry is approximate; manual layout choices persist per fingerprint. Identical VID:PID devices share mappings. Full hashed selectors are treated conservatively until discovery can correlate them exactly.
- Generated ownership markers, transaction journals, service-state restoration, foreign-config refusal, and independent rollback are preserved.
- File I/O, discovery, validation, and authentication run outside the UI frame. Serialize preference writes and privileged transaction actions. Preserve tokens after errors; do not infer completed rollback from an estimated countdown.

## Skills and delegation

Use `egui`, `egui-ui-design`, `egui-kittest`, `eframe-project`, and `frontend-design` under `~/.codex/skills`. The egui skills originate from [gregorycarnegie/egui-agent-skills](https://github.com/gregorycarnegie/egui-agent-skills); their examples target 0.36, so verify APIs against the locked 0.38 source. Independent visual, layer, device, and test work is delegated through the user-requested Antigravity CLI and verified locally.

## Verification

```bash
bash scripts/check.sh
python scripts/cli_smoke.py
cargo test --bin omarchy-keylayers gui::visual_tests::render_for_review -- --ignored --nocapture
python scripts/integration.py --require
```

The check script covers formatting, Rust and headless interaction tests, strict Clippy, optimized build, and plugin validation. CLI smoke uses isolated drafts, including oversized files and FIFOs. Hyprland probes are bounded to five seconds and 1 MiB of stdout. The ignored render test produces 29 PNGs in `target/gui-review-tokyo/`: light/dark, full-size and small diagrams, assignment and layer dialogs, Keyboard layer preview, tester controls, separate workspaces, and 150% zoom/HiDPI. Inspect these images; accessibility checks stay enabled. Backend integration uses isolated user/mount namespaces and mocked service boundaries, with a pinned real keyd parser/engine fixture.

Readiness checkpoint: 71 Rust tests, 32 isolated integration tests, strict Clippy, CLI smoke, rendering, and native packaging passed locally. Verify the packaged helper reports package `0.1.0`, format `3`, GUI protocol `1`. The currently installed legacy helper lacks the latter probes; real activation requires reinstalling the freshly built package. Live hardware/authentication release gates below remain outstanding.

## Remaining release gates

- Live graphical authentication: prompt, cancel, timeout, Keep/Revert/expiry, and window loss during apply.
- Disposable VM/physical keyboard: emitted events, sided-modifier release order, multiple layer holds, typing layouts, suspend/reboot recovery, power failure, touchpad interaction, and package-removal cleanup.
- Additional desktop/GPU environments, scaling, and keyboard focus checks.
- Publish aligned plugin/package versions only after release validation. Current development tags are checkpoints, not hardware-validated releases.
