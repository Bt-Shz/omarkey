use crossterm::{
    event::{
        DisableBracketedPaste, DisableFocusChange, DisableMouseCapture, EnableBracketedPaste,
        EnableFocusChange, EnableMouseCapture, KeyCode, KeyEvent, KeyEventKind, KeyEventState,
        KeyModifiers, KeyboardEnhancementFlags, ModifierKeyCode, PopKeyboardEnhancementFlags,
        PushKeyboardEnhancementFlags,
    },
    execute,
    terminal::supports_keyboard_enhancement,
};
use std::{
    collections::BTreeMap,
    io,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

static EXTRA_MODES: AtomicBool = AtomicBool::new(false);
static KEYBOARD_PUSHED: AtomicBool = AtomicBool::new(false);
static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);

extern "C" fn request_stop(_: libc::c_int) {
    STOP_REQUESTED.store(true, Ordering::Relaxed);
}

/// Translate external termination into an ordinary TUI exit and restore handlers afterward.
pub struct StopSignals {
    previous: Vec<(libc::c_int, libc::sigaction)>,
}

impl StopSignals {
    pub fn install() -> io::Result<Self> {
        STOP_REQUESTED.store(false, Ordering::Relaxed);
        let mut guard = Self {
            previous: Vec::new(),
        };
        for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
            let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
            let mut previous: libc::sigaction = unsafe { std::mem::zeroed() };
            action.sa_sigaction = request_stop as *const () as usize;
            unsafe {
                libc::sigemptyset(&mut action.sa_mask);
            }
            if unsafe { libc::sigaction(signal, &action, &mut previous) } != 0 {
                return Err(io::Error::last_os_error());
            }
            guard.previous.push((signal, previous));
        }
        Ok(guard)
    }

    pub fn requested(&self) -> bool {
        STOP_REQUESTED.load(Ordering::Relaxed)
    }
}

impl Drop for StopSignals {
    fn drop(&mut self) {
        for (signal, action) in self.previous.iter().rev() {
            unsafe {
                libc::sigaction(*signal, action, std::ptr::null_mut());
            }
        }
    }
}

fn cleanup() -> io::Result<()> {
    let mut result = Ok(());
    if KEYBOARD_PUSHED.swap(false, Ordering::SeqCst) {
        result = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
    if EXTRA_MODES.swap(false, Ordering::SeqCst) {
        for operation in [
            execute!(io::stdout(), DisableMouseCapture),
            execute!(io::stdout(), DisableBracketedPaste),
            execute!(io::stdout(), DisableFocusChange),
        ] {
            if result.is_ok() {
                result = operation;
            }
        }
    }
    result
}

pub struct TerminalModes {
    enhanced: bool,
}

impl TerminalModes {
    /// Call after Ratatui initialization, before starting the single event reader.
    pub fn enable() -> io::Result<Self> {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            let _ = cleanup();
            previous(info);
        }));
        let mut modes = Self {
            enhanced: supports_keyboard_enhancement().unwrap_or(false),
        };
        modes.resume()?;
        Ok(modes)
    }

    pub fn enhanced(&self) -> bool {
        self.enhanced
    }

    pub fn pause(&mut self) -> io::Result<()> {
        cleanup()
    }

    pub fn resume(&mut self) -> io::Result<()> {
        EXTRA_MODES.store(true, Ordering::SeqCst);
        let result = (|| {
            execute!(
                io::stdout(),
                EnableMouseCapture,
                EnableBracketedPaste,
                EnableFocusChange
            )?;
            if self.enhanced {
                KEYBOARD_PUSHED.store(true, Ordering::SeqCst);
                execute!(
                    io::stdout(),
                    PushKeyboardEnhancementFlags(
                        KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
                            | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
                            | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES
                    )
                )?;
            }
            Ok(())
        })();
        if result.is_err() {
            let _ = cleanup();
        }
        result
    }
}

impl Drop for TerminalModes {
    fn drop(&mut self) {
        let _ = cleanup();
    }
}

/// A logical terminal key, never an assertion about the originating device.
pub fn canonical_key(event: KeyEvent) -> Option<String> {
    if !matches!(event.code, KeyCode::Modifier(_))
        && event.modifiers.intersects(
            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER | KeyModifiers::META,
        )
    {
        return None;
    }
    if event.state.contains(KeyEventState::KEYPAD) {
        let key = match event.code {
            KeyCode::Char(n @ '0'..='9') => return Some(format!("kp{n}")),
            KeyCode::Char('/') => Some("kpslash"),
            KeyCode::Char('*') => Some("kpasterisk"),
            KeyCode::Char('-') => Some("kpminus"),
            KeyCode::Char('+') => Some("kpplus"),
            KeyCode::Char('.') => Some("kpdot"),
            KeyCode::Enter => Some("kpenter"),
            _ => None,
        };
        if let Some(key) = key {
            return Some(key.into());
        }
    }
    let key = match event.code {
        KeyCode::Char(c) if c.is_ascii_alphanumeric() => {
            return Some(c.to_ascii_lowercase().into());
        }
        KeyCode::Char(' ') => "space",
        KeyCode::Char('-') => "minus",
        KeyCode::Char('=') => "equal",
        KeyCode::Char('[') => "leftbrace",
        KeyCode::Char(']') => "rightbrace",
        KeyCode::Char(';') => "semicolon",
        KeyCode::Char('\'') => "apostrophe",
        KeyCode::Char('`') => "grave",
        KeyCode::Char('\\') => "backslash",
        KeyCode::Char(',') => "comma",
        KeyCode::Char('.') => "dot",
        KeyCode::Char('/') => "slash",
        KeyCode::Backspace => "backspace",
        KeyCode::Enter => "enter",
        KeyCode::Esc => "esc",
        KeyCode::Tab => "tab",
        KeyCode::Left => "left",
        KeyCode::Right => "right",
        KeyCode::Up => "up",
        KeyCode::Down => "down",
        KeyCode::Home => "home",
        KeyCode::End => "end",
        KeyCode::PageUp => "pageup",
        KeyCode::PageDown => "pagedown",
        KeyCode::Delete => "delete",
        KeyCode::Insert => "insert",
        KeyCode::F(n @ 1..=12) => return Some(format!("f{n}")),
        KeyCode::CapsLock => "capslock",
        KeyCode::NumLock => "numlock",
        KeyCode::ScrollLock => "scrolllock",
        KeyCode::PrintScreen => "sysrq",
        KeyCode::Pause => "pause",
        KeyCode::Menu => "compose",
        KeyCode::Modifier(ModifierKeyCode::LeftShift) => "leftshift",
        KeyCode::Modifier(ModifierKeyCode::RightShift) => "rightshift",
        KeyCode::Modifier(ModifierKeyCode::LeftControl) => "leftcontrol",
        KeyCode::Modifier(ModifierKeyCode::RightControl) => "rightcontrol",
        KeyCode::Modifier(ModifierKeyCode::LeftAlt) => "leftalt",
        KeyCode::Modifier(ModifierKeyCode::RightAlt) => "rightalt",
        KeyCode::Modifier(ModifierKeyCode::LeftSuper) => "leftmeta",
        KeyCode::Modifier(ModifierKeyCode::RightSuper) => "rightmeta",
        _ => return None,
    };
    Some(key.into())
}

pub struct Feedback {
    enhanced: bool,
    keys: BTreeMap<String, Instant>,
}

impl Feedback {
    pub fn new(enhanced: bool) -> Self {
        Self {
            enhanced,
            keys: BTreeMap::new(),
        }
    }

    pub fn label(&self) -> &'static str {
        if self.enhanced {
            "Terminal input: press/release (not device-specific)"
        } else {
            "Terminal input: recent keys (not device-specific)"
        }
    }

    pub fn observe(&mut self, event: KeyEvent) -> bool {
        // Feedback shows individual logical keys, including keys in chords.
        let identity = KeyEvent {
            modifiers: KeyModifiers::NONE,
            ..event
        };
        let Some(key) = canonical_key(identity) else {
            return false;
        };
        match event.kind {
            KeyEventKind::Release => self.keys.remove(&key).is_some(),
            KeyEventKind::Press | KeyEventKind::Repeat => {
                self.keys.insert(key, Instant::now());
                true
            }
        }
    }

    pub fn active(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }

    pub fn clear(&mut self) {
        self.keys.clear();
    }

    pub fn expire(&mut self) -> bool {
        let before = self.keys.len();
        let duration = if self.enhanced {
            Duration::from_secs(10)
        } else {
            Duration::from_millis(250)
        };
        self.keys.retain(|_, at| at.elapsed() < duration);
        before != self.keys.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_rejects_unknown_characters_and_chords() {
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Char('ф'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Left, KeyModifiers::CONTROL)),
            None
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Char('!'), KeyModifiers::NONE)),
            None
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Char('Q'), KeyModifiers::SHIFT)).as_deref(),
            Some("q")
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)).as_deref(),
            Some("esc")
        );
        assert_eq!(
            canonical_key(KeyEvent::new(
                KeyCode::Modifier(ModifierKeyCode::RightAlt),
                KeyModifiers::ALT
            ))
            .as_deref(),
            Some("rightalt")
        );
    }

    #[test]
    fn feedback_releases_and_clears_stale_keys() {
        let mut feedback = Feedback::new(true);
        let mut event = KeyEvent::new(KeyCode::Char('f'), KeyModifiers::NONE);
        feedback.observe(event);
        event.kind = KeyEventKind::Repeat;
        feedback.observe(event);
        assert_eq!(feedback.keys.len(), 1);
        event.kind = KeyEventKind::Release;
        event.modifiers = KeyModifiers::CONTROL;
        feedback.observe(event);
        assert!(!feedback.active("f"));
        feedback.observe(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::NONE));
        feedback
            .keys
            .insert("f".into(), Instant::now() - Duration::from_secs(11));
        assert!(feedback.expire());
        assert!(!feedback.active("f"));
        assert!(feedback.active("g"));
        feedback.clear();
        assert!(!feedback.active("g"));
    }

    #[test]
    fn capture_distinguishes_keypad_and_modifier_outputs() {
        let keypad = KeyEvent {
            state: KeyEventState::KEYPAD,
            ..KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE)
        };
        assert_eq!(canonical_key(keypad).as_deref(), Some("kp1"));
        assert_eq!(
            canonical_key(KeyEvent::new(
                KeyCode::Modifier(ModifierKeyCode::LeftControl),
                KeyModifiers::CONTROL
            ))
            .as_deref(),
            Some("leftcontrol")
        );
        assert_eq!(
            canonical_key(KeyEvent::new(KeyCode::PrintScreen, KeyModifiers::NONE)).as_deref(),
            Some("sysrq")
        );
    }
}
