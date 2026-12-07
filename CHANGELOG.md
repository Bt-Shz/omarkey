# Changelog

## 0.1.0

- Added a practical setup/remapping/testing/recovery walkthrough and reproducible full-size layout previews.
- Keep full-size keyboards bordered at intermediate widths, distinguish numpad keys, prevent compact-layout overlap, and allow returning from expired previews with visible errors.
- Restore terminal modes on external termination, honor XDG-only setups and flag-like filenames, and allow incomplete draft import/export round trips.
- Corrected shortcut diagnostics so modified Hyprland shortcuts do not incorrectly block ordinary key remaps.
- Bound service-state queries and preserve unknown states so stalled systemctl queries cannot indefinitely block independent rollback.
- Made ordinary key and modifier remapping the default, added optional layers with broader activation keys, and redesigned the editor around physical key labels, action cards and a selected-key inspector.
- Added visual keyboard reassignment, named momentary layers, layout preferences, terminal input feedback, version 1 draft migration, and mouse/keyboard editing while preserving independent rollback.
- Added a Rust terminal editor for per-keyboard navigation layers, ESDF/Vim/WASD presets, conservative diagnostics, reversible keyd application, and an Omarchy launcher plugin.
