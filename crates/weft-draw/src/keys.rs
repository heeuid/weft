//! Keyboard shortcuts: each command has default keys (ui_panels::COMMANDS);
//! settings "keys" replaces them per command, by its id:
//! `"keys": { "new_tab": ["Ctrl+T"], "zoom": [] }` (an empty list: no key).
//! Ctrl and ⌘ (Cmd, macOS) are two keys: on a Mac the defaults' Ctrl is
//! taken as ⌘ (`on_mac`), what settings say is read as it is written.

use egui::{Key, Modifiers};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub ctrl: bool,
    /// ⌘ (macOS; the Windows key is never it).
    pub cmd: bool,
    pub shift: bool,
    pub alt: bool,
    pub key: Key,
}

impl Shortcut {
    /// "Ctrl+Shift+T", "Cmd+T", "Alt+Left", "F1", "Ctrl+=", "Ctrl+Plus" (any case).
    pub fn parse(s: &str) -> Option<Shortcut> {
        let mut sc = Shortcut { ctrl: false, cmd: false, shift: false, alt: false, key: Key::A };
        let mut rest = s.trim();
        loop {
            let lower = rest.to_ascii_lowercase();
            // "Ctrl++" is Ctrl and the + key: stop when only the key is left.
            let take = |p: &str| lower.starts_with(p) && rest.len() > p.len();
            if take("ctrl+") {
                sc.ctrl = true;
                rest = &rest[5..];
            } else if take("cmd+") {
                sc.cmd = true;
                rest = &rest[4..];
            } else if take("command+") {
                sc.cmd = true;
                rest = &rest[8..];
            } else if take("shift+") {
                sc.shift = true;
                rest = &rest[6..];
            } else if take("alt+") {
                sc.alt = true;
                rest = &rest[4..];
            } else {
                break;
            }
        }
        // Names in any case ("pageup", "SPACE", "t"), or egui's own spellings ("=", "ArrowUp").
        sc.key = Key::ALL.iter().copied().find(|k| k.name().eq_ignore_ascii_case(rest)).or_else(|| Key::from_name(rest))?;
        Some(sc)
    }

    pub fn label(&self) -> String {
        let mut s = String::new();
        if self.ctrl {
            s.push_str("Ctrl+");
        }
        if self.cmd {
            s.push_str("Cmd+");
        }
        if self.shift {
            s.push_str("Shift+");
        }
        if self.alt {
            s.push_str("Alt+");
        }
        s.push_str(match self.key {
            Key::Equals => "=",
            Key::Minus => "-",
            Key::Plus => "Plus",
            k => k.name(),
        });
        s
    }

    fn modifiers(&self) -> u8 {
        self.ctrl as u8 + self.cmd as u8 + self.shift as u8 + self.alt as u8
    }

    /// The modifiers held for it, as egui gives them (command: ⌘ on a
    /// Mac, Ctrl elsewhere).
    pub fn modifiers_held(&self) -> Modifiers {
        Modifiers { alt: self.alt, ctrl: self.ctrl, shift: self.shift, mac_cmd: self.cmd, command: if cfg!(target_os = "macos") { self.cmd } else { self.ctrl } }
    }

    /// The key a Mac has for one of weft's defaults: its Ctrl is ⌘ there
    /// (as in every Mac app and terminal; Ctrl stays the program's). Not
    /// with Tab or Space: ⌘Tab and ⌘Space are the system's (switching
    /// apps, Spotlight), so Ctrl+Tab stays Ctrl+Tab.
    pub fn on_mac(self) -> Shortcut {
        if matches!(self.key, Key::Tab | Key::Space) {
            return self;
        }
        Shortcut { ctrl: false, cmd: self.cmd || self.ctrl, ..self }
    }

    /// A key press with these modifiers: Ctrl and ⌘ each as they are. Shift
    /// must match too, except for symbol keys that need Shift to type on
    /// some layouts (Ctrl+Plus is Ctrl+Shift+= on a US keyboard).
    pub fn matches(&self, key: Key, m: Modifiers) -> bool {
        key == self.key && m.ctrl == self.ctrl && m.mac_cmd == self.cmd && m.alt == self.alt && (m.shift == self.shift || (!self.shift && shifted_symbol(key)))
    }
}

fn shifted_symbol(key: Key) -> bool {
    matches!(
        key,
        Key::Plus | Key::Colon | Key::Pipe | Key::Questionmark | Key::Exclamationmark | Key::OpenCurlyBracket | Key::CloseCurlyBracket
    )
}

/// The command bound to a key press: of the shortcuts that match, the one
/// with the most modifiers (Ctrl+Shift+Tab before Ctrl+Tab).
/// The key press behind a clipboard event. egui-winit turns Ctrl+X/C/V
/// (whatever else is held, so Ctrl+Shift+X too), Shift+Delete and
/// Shift+Insert into Cut/Copy/Paste and sends no key event for them.
pub fn clipboard_key(e: &egui::Event, m: Modifiers) -> Option<(Key, Modifiers)> {
    let ctrl = m.ctrl || m.command;
    let key = match e {
        egui::Event::Cut if ctrl => Key::X,
        egui::Event::Cut => Key::Delete,
        egui::Event::Copy => Key::C,
        egui::Event::Paste(_) if ctrl => Key::V,
        egui::Event::Paste(_) => Key::Insert,
        _ => return None,
    };
    Some((key, m))
}

pub fn lookup<T: Copy>(map: &[(T, Vec<Shortcut>)], key: Key, m: Modifiers, usable: impl Fn(T) -> bool) -> Option<T> {
    map.iter()
        .filter(|(c, _)| usable(*c))
        .flat_map(|(c, keys)| keys.iter().filter(|s| s.matches(key, m)).map(move |s| (s.modifiers(), *c)))
        .max_by_key(|(n, _)| *n)
        .map(|(_, c)| c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_events_find_their_bindings() {
        let map = vec![("copy_mode", vec![Shortcut::parse("Ctrl+Shift+X").unwrap()]), ("other", vec![Shortcut::parse("Shift+Delete").unwrap()])];
        let ctrl_shift = Modifiers { ctrl: true, shift: true, ..Default::default() };
        let (k, m) = clipboard_key(&egui::Event::Cut, ctrl_shift).unwrap();
        assert_eq!(lookup(&map, k, m, |_| true), Some("copy_mode"));
        let (k, m) = clipboard_key(&egui::Event::Cut, Modifiers::SHIFT).unwrap();
        assert_eq!(lookup(&map, k, m, |_| true), Some("other"));
        // Plain Ctrl+X is bound to nothing: it stays the terminal's.
        let (k, m) = clipboard_key(&egui::Event::Cut, Modifiers::CTRL).unwrap();
        assert_eq!(lookup(&map, k, m, |_| true), None);
    }

    #[test]
    fn parse_and_label() {
        let p = |s| Shortcut::parse(s).map(|k| k.label());
        assert_eq!(p("Ctrl+Shift+T").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(p("ctrl+shift+t").as_deref(), Some("Ctrl+Shift+T"));
        assert_eq!(p("Alt+Left").as_deref(), Some("Alt+Left"));
        assert_eq!(p("F1").as_deref(), Some("F1"));
        assert_eq!(p("Ctrl+=").as_deref(), Some("Ctrl+="));
        assert_eq!(p("Ctrl++").as_deref(), Some("Ctrl+Plus"));
        assert_eq!(p("Ctrl+Space").as_deref(), Some("Ctrl+Space"));
        assert_eq!(p("ctrl+pageup").as_deref(), Some("Ctrl+PageUp"));
        assert_eq!(p("cmd+shift+t").as_deref(), Some("Cmd+Shift+T"));
        assert_eq!(p("Command+V").as_deref(), Some("Cmd+V"));
        assert_eq!(p("Ctrl+NoSuchKey"), None);
        assert_eq!(p(""), None);
    }

    #[test]
    fn exact_modifiers_most_specific_first() {
        let k = |s: &str| Shortcut::parse(s).unwrap();
        let map = [(1, vec![k("Ctrl+Tab")]), (2, vec![k("Ctrl+Shift+Tab")]), (3, vec![k("Ctrl+=") , k("Ctrl+Plus")])];
        let ctrl = Modifiers::CTRL;
        let cs = Modifiers::CTRL | Modifiers::SHIFT;
        assert_eq!(lookup(&map, Key::Tab, ctrl, |_| true), Some(1));
        assert_eq!(lookup(&map, Key::Tab, cs, |_| true), Some(2));
        assert_eq!(lookup(&map, Key::Tab, Modifiers::NONE, |_| true), None);
        // + typed with Shift still counts as Ctrl+Plus; = with Shift does not.
        assert_eq!(lookup(&map, Key::Plus, cs, |_| true), Some(3));
        assert_eq!(lookup(&map, Key::Equals, cs, |_| true), None);
        assert_eq!(lookup(&map, Key::Tab, ctrl, |c| c != 1), None);
    }

    #[test]
    fn ctrl_and_cmd_are_two_keys() {
        let k = |s: &str| Shortcut::parse(s).unwrap();
        let cmd = Modifiers { mac_cmd: true, command: true, ..Default::default() };
        // Windows and Linux: Ctrl is Ctrl (egui says "command" too).
        let win_ctrl = Modifiers { ctrl: true, command: true, ..Default::default() };
        assert!(k("Ctrl+T").matches(Key::T, win_ctrl) && !k("Ctrl+T").matches(Key::T, cmd));
        assert!(k("Cmd+T").matches(Key::T, cmd) && !k("Cmd+T").matches(Key::T, Modifiers::CTRL));
        // A default on a Mac: its Ctrl is ⌘; what has no Ctrl stays.
        assert_eq!(k("Ctrl+Shift+T").on_mac(), k("Cmd+Shift+T"));
        assert_eq!(k("Alt+Left").on_mac(), k("Alt+Left"));
        assert_eq!(k("F1").on_mac(), k("F1"));
        // ⌘Tab and ⌘Space are the system's: those stay Ctrl.
        assert_eq!(k("Ctrl+Shift+Tab").on_mac(), k("Ctrl+Shift+Tab"));
        assert_eq!(k("Ctrl+Space").on_mac(), k("Ctrl+Space"));
        // ⌘C and ⌘⇧X come as clipboard events: found as ⌘'s.
        let (key, m) = clipboard_key(&egui::Event::Cut, Modifiers { shift: true, ..cmd }).unwrap();
        assert!(k("Ctrl+Shift+X").on_mac().matches(key, m));
    }
}
