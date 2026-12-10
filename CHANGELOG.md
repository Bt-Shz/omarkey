# Changelog

## 0.1.0

- Renamed the application, native package, binaries, and plugin display name to omarkey; preserved existing draft paths, keyd ownership markers, plugin ID, helper installation path, and recovery units for compatibility.
- Start real-device sessions in Devices with explicit keyboard selection, show the selected editing target across workspaces, and retain that choice without silently switching keyboards after discovery changes.
- Added a Keyboard layer selector with matching diagram and override edits, larger Geist Semibold headings, and a primary icon-led Start testing button with a responsive header.
- Centered the tabs and keyboard workspace, removed header branding and the duplicate device picker, added finite tab transitions with reduced motion, and switched the default appearance to Tokyo Night with Geist typography.
- Bound Hyprland diagnostics by time and output size, reject non-regular/oversized profile imports, and provide actionable errors for outdated installed helpers.
- Reorganized the GUI into focused Keyboard, Layers, Devices, and Test workspaces with Agora-inspired pill navigation, Inter typography, vector icons, light/dark appearances, assignment dialogs, and device details shown on demand.
- Replaced the terminal editor with a native `eframe` 0.38 GUI (`Keyboard`, `Layers`, `Devices`, and `Help` tabs, clickable physical keycaps, right-hand inspector, searchable outputs, undo/restore, separate draft saving and review/apply, logical post-remap key tester, graphical Polkit/`pkexec` authentication, direct GUI launchers, and headless `egui_kittest` tests) while preserving the v3 schema, helper, and independent 45-second rollback.
- Added a practical setup/remapping/testing/recovery walkthrough and reproducible full-size layout previews.
- Keep full-size keyboards bordered at intermediate widths, distinguish numpad keys, prevent compact-layout overlap, and allow returning from expired previews with visible errors.
- Restore terminal modes on external termination, honor XDG-only setups and flag-like filenames, and allow incomplete draft import/export round trips.
- Corrected shortcut diagnostics so modified Hyprland shortcuts do not incorrectly block ordinary key remaps.
- Bound service-state queries and preserve unknown states so stalled systemctl queries cannot indefinitely block independent rollback.
- Made ordinary key and modifier remapping the default, added optional layers with broader activation keys, and redesigned the editor around physical key labels, action cards and a selected-key inspector.
- Added visual keyboard reassignment, named momentary layers, layout preferences, terminal input feedback, version 1 draft migration, and mouse/keyboard editing while preserving independent rollback.
- Added a Rust terminal editor for per-keyboard navigation layers, ESDF/Vim/WASD presets, conservative diagnostics, reversible keyd application, and an Omarchy launcher plugin.
