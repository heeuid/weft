//! Commands: every one weft has (COMMANDS, their groups and keys), run from a key, the palette or the ☰ menu; keys bound and read.

use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Cmd {
    LocalShell(crate::host::LocalShell),
    /// Git: the Git tab; the next / previous change in the diff shown; a
    /// commit of the message being written (taken in its field only).
    GitView,
    NextChange,
    PrevChange,
    /// The editor's file's language server: the definition of the word at
    /// the cursor, its references, the next / previous problem.
    Definition,
    References,
    Outline,
    NextProblem,
    PrevProblem,
    /// Back to where Go to definition was asked from, and forward again.
    GoBack,
    GoForward,
    GitCommit,
    CursorStyle,
    MarkdownBreaks,
    NewWindow,
    /// "Closed windows…": those kept, to be opened again.
    ClosedWindows,
    TabToNewWindow,
    RenameTab,
    NewTab,
    TabList,
    CloseTab,
    Connect,
    SplitRight,
    SplitDown,
    ClosePane,
    Zoom,
    Sidebar,
    Editor,
    TerminalPanel,
    Find,
    Composer,
    About,
    DisplayTest,
    Trace,
    ConfirmUnsaved,
    ConfirmRunning,
    PrevBlock,
    NextBlock,
    FoldAll,
    UnfoldAll,
    ClearScrollback,
    Reconnect,
    FontUp,
    FontReset,
    UiUp,
    UiDown,
    UiReset,
    FontDown,
    Theme(usize),
    ThemeSystem,
    ThemePicker,
    Hidden,
    Settings,
    SettingsWindow,
    /// "Python on remote hosts…": the Pythons tried there.
    RemotePython,
    /// "Shells…": what weft has in each shell, and the ones to use.
    Shells,
    AgentLog,
    NewMemo,
    Memos,
    OpenMemo,
    Fonts,
    History,
    Records,
    Help,
    Features,
    Palette,
    Keys,
    NextTab,
    PrevTab,
    /// Tab n (0-based); `usize::MAX` is the last tab.
    GoTab(usize),
    /// Another side panel or editor beside the focused one (true: to the right).
    PanelSplit(Region, bool),
    /// Start the newest weft (a new build or install) with the same tabs and settings.
    Restart,
    /// "Notifications…": what was said in toasts.
    Notices,
    /// "Graphics backend…": how weft draws, from the next start.
    Graphics,
    /// Open a serial port (UART) of this PC or a remote host in a tab.
    Serial,
    /// Read the serial consoles' logs.
    SerialLog,
    /// X11 forwarding on/off for the active tab's ssh host (new tabs).
    X11,
    KeepShells,
    EndShellsAndQuit,
    /// Move the active pane's border: (panes side by side, toward the
    /// right or down).
    Resize(bool, bool),
    FocusLeft,
    FocusRight,
    FocusUp,
    FocusDown,
    CopyMode,
    /// Copy the terminal's selection; paste into the terminal.
    Copy,
    Paste,
    FocusMode,
    /// The open dialogs (Help, Settings…) into the status bar, and back.
    MinimizeWindows,
    RestoreWindows,
}

/// Every command: (command, id for settings "keys", label, default keys).
pub(in crate::ui_panels) const COMMANDS: &[(Cmd, &str, &str, &[&str])] = &[
    (Cmd::NewTab, "new_tab", "New tab (same host)", &["Ctrl+Shift+T"]),
    (Cmd::NewWindow, "new_window", "New window (a terminal of this PC)", &[]),
    (Cmd::ClosedWindows, "closed_windows", "Closed windows\u{2026} (open one again, with its tabs)", &[]),
    (Cmd::TabToNewWindow, "tab_to_new_window", "Move this tab to a new window", &[]),
    (Cmd::RenameTab, "rename_tab", "Rename this tab (empty: its host and folder again)", &[]),
    (Cmd::Connect, "connect", "Connect to host…", &["Ctrl+Shift+N"]),
    (Cmd::Serial, "serial", "Serial console… (UART: a COM port here or a /dev/tty port on the session's host)", &[]),
    (Cmd::SerialLog, "serial_log", "Serial console log (what each serial console sent and was sent, with times: text or raw, search)", &[]),
    (Cmd::KeepShells, "keep_shells", "Keep this host's terminals going: on / off (when weft or the connection ends; tmux there; new tabs)", &[]),
    (Cmd::EndShellsAndQuit, "end_shells_and_quit", "Close weft and end its remote terminals (closed as usual, they go on there)", &[]),
    (Cmd::X11, "x11", "X11 forwarding for this host: on / off (GUI programs there show here; new tabs)", &[]),
    (Cmd::SplitRight, "split_right", "Split right", &["Ctrl+Shift+D"]),
    (Cmd::SplitDown, "split_down", "Split down", &["Ctrl+Shift+E"]),
    (Cmd::ClosePane, "close_pane", "Close pane", &["Ctrl+Shift+W"]),
    (Cmd::CloseTab, "close_tab", "Close this tab (in the panel with the keyboard: the terminal, an editor)", &["Ctrl+F4"]),
    (Cmd::Zoom, "zoom", "Zoom / restore pane", &["Ctrl+Shift+Z"]),
    (Cmd::FocusMode, "focus_mode", "Focus mode (terminals only; again to leave)", &["Ctrl+Shift+Enter"]),
    (Cmd::NextTab, "next_tab", "Next tab", &["Ctrl+Tab"]),
    (Cmd::PrevTab, "prev_tab", "Previous tab", &["Ctrl+Shift+Tab"]),
    (Cmd::MinimizeWindows, "minimize_windows", "Minimize the open popups (Help, Settings…) into the status bar", &[]),
    (Cmd::RestoreWindows, "restore_windows", "Bring back the minimized popups (from the status bar)", &[]),
    (Cmd::TabList, "tab_list", "Search tabs (every tab in a list, to switch to or close: the count at the tab bar's end, N tabs ▾)", &["Ctrl+Shift+A"]),
    (Cmd::GoTab(0), "tab_1", "Go to tab 1", &["Alt+1"]),
    (Cmd::GoTab(1), "tab_2", "Go to tab 2", &["Alt+2"]),
    (Cmd::GoTab(2), "tab_3", "Go to tab 3", &["Alt+3"]),
    (Cmd::GoTab(3), "tab_4", "Go to tab 4", &["Alt+4"]),
    (Cmd::GoTab(4), "tab_5", "Go to tab 5", &["Alt+5"]),
    (Cmd::GoTab(5), "tab_6", "Go to tab 6", &["Alt+6"]),
    (Cmd::GoTab(6), "tab_7", "Go to tab 7", &["Alt+7"]),
    (Cmd::GoTab(7), "tab_8", "Go to tab 8", &["Alt+8"]),
    (Cmd::GoTab(usize::MAX), "tab_last", "Go to the last tab", &["Alt+9"]),
    (Cmd::Resize(true, false), "resize_left", "Resize: move the pane border left (split)", &["Alt+Shift+Left"]),
    (Cmd::Resize(true, true), "resize_right", "Resize: move the pane border right (split)", &["Alt+Shift+Right"]),
    (Cmd::Resize(false, false), "resize_up", "Resize: move the pane border up (split)", &["Alt+Shift+Up"]),
    (Cmd::Resize(false, true), "resize_down", "Resize: move the pane border down (split)", &["Alt+Shift+Down"]),
    (Cmd::FocusLeft, "focus_left", "Focus the pane on the left (split)", &["Alt+Left"]),
    (Cmd::FocusRight, "focus_right", "Focus the pane on the right (split)", &["Alt+Right"]),
    (Cmd::FocusUp, "focus_up", "Focus the pane above (split)", &["Alt+Up"]),
    (Cmd::FocusDown, "focus_down", "Focus the pane below (split)", &["Alt+Down"]),
    (Cmd::Composer, "composer", "Open composer (GUI command line)", &["Ctrl+Space"]),
    (Cmd::Find, "find", "Find in scrollback", &["Ctrl+Shift+F"]),
    (Cmd::GitView, "git", "Git (the changes, to stage and commit: the Git tab)", &["Ctrl+Shift+G"]),
    (Cmd::NextChange, "next_change", "Git: the next change in the diff shown", &["F7", "Alt+F5"]),
    (Cmd::PrevChange, "prev_change", "Git: the previous change in the diff shown", &["Shift+F7", "Shift+Alt+F5"]),
    (Cmd::Definition, "definition", "Editor: go to the definition of the word at the cursor (language server; Ctrl+click a word too)", &["F12"]),
    (Cmd::References, "references", "Editor: the references of the word at the cursor, in Search (language server)", &["Shift+F12"]),
    (Cmd::Outline, "outline", "Outline (the symbols of the editor's file, to go to one: language server)", &[]),
    (Cmd::NextProblem, "next_problem", "Editor: the next problem the language server found", &["F8"]),
    (Cmd::PrevProblem, "prev_problem", "Editor: the previous problem the language server found", &["Shift+F8"]),
    (Cmd::GoBack, "go_back", "Editor: back to where Go to definition was asked from (the mouse's back button too)", &["Ctrl+Alt+-"]),
    (Cmd::GoForward, "go_forward", "Editor: forward again after Go back (the mouse's forward button too)", &["Ctrl+Shift+-"]),
    (Cmd::GitCommit, "git_commit", "Git: commit what is staged (in the commit message)", &["Ctrl+Enter"]),
    (Cmd::Copy, "copy", "Copy the selection (in a terminal; nothing selected, Ctrl+C is ^C there)", &["Ctrl+C", "Ctrl+Shift+C"]),
    (Cmd::Paste, "paste", "Paste into the terminal (bracketed paste)", &["Ctrl+V", "Ctrl+Shift+V", "Shift+Insert"]),
    (Cmd::CopyMode, "copy_mode", "Copy mode (select with the keyboard: vim keys; again to leave)", &["Ctrl+Shift+X"]),
    (Cmd::PrevBlock, "prev_command", "Jump to previous command", &["Ctrl+Shift+Up"]),
    (Cmd::NextBlock, "next_command", "Jump to next command", &["Ctrl+Shift+Down"]),
    (Cmd::FoldAll, "fold_all", "Fold all command outputs", &[]),
    (Cmd::UnfoldAll, "unfold_all", "Unfold all command outputs", &[]),
    (Cmd::ClearScrollback, "clear_scrollback", "Clear scrollback", &[]),
    (Cmd::Sidebar, "side_panel", "Toggle side panel", &["Ctrl+Shift+B"]),
    (Cmd::PanelSplit(Region::Side, false), "split_side_down", "Side panel: another one below", &[]),
    (Cmd::PanelSplit(Region::Side, true), "split_side_right", "Side panel: another one to the right", &[]),
    (Cmd::PanelSplit(Region::Editor, false), "split_editor_down", "Editor: another one below (shows the same file)", &[]),
    (Cmd::PanelSplit(Region::Editor, true), "split_editor_right", "Editor: another one to the right (shows the same file)", &[]),
    (Cmd::Editor, "editor", "Toggle editor", &["Ctrl+Shift+J"]),
    (Cmd::TerminalPanel, "terminal_panel", "Toggle terminal (minimized into the status bar)", &[]),
    (Cmd::NewMemo, "new_memo", "New memo (markdown, saved automatically)", &["Ctrl+Shift+M"]),
    (Cmd::OpenMemo, "open_memo", "Open memo… (list, search)", &[]),
    (Cmd::Memos, "memos", "Show memos in Files", &[]),
    (Cmd::Hidden, "hidden_files", "Toggle hidden files", &[]),
    (Cmd::Reconnect, "reconnect", "Reconnect agent for this host", &[]),
    (Cmd::FontUp, "font_bigger", "Bigger font", &["Ctrl+=", "Ctrl+Plus"]),
    (Cmd::FontDown, "font_smaller", "Smaller font", &["Ctrl+-"]),
    (Cmd::FontReset, "font_default", "Default font size", &["Ctrl+0"]),
    (Cmd::UiUp, "ui_bigger", "Bigger UI (icons, tabs, panels)", &[]),
    (Cmd::UiDown, "ui_smaller", "Smaller UI (icons, tabs, panels)", &[]),
    (Cmd::UiReset, "ui_default", "UI scale 100%", &[]),
    (Cmd::ThemePicker, "theme", "Theme…", &[]),
    (Cmd::Fonts, "fonts", "Fonts… (terminal font, icon font)", &[]),
    (Cmd::History, "history", "History (search every command and its output)", &["Ctrl+Shift+H"]),
    (Cmd::Notices, "notifications", "Notifications… (the messages weft showed in the corner, to read again)", &[]),
    (Cmd::Records, "privacy", "Privacy… (records, logs, passwords in memory)", &[]),
    (Cmd::Help, "help", "Help (all commands and keys)", &["F1"]),
    (Cmd::Features, "features", "Help on features (what each one does)", &[]),
    (Cmd::Palette, "palette", "Command palette", &["Ctrl+Shift+P"]),
    (Cmd::Keys, "keys", "Keyboard shortcuts… (bind keys to commands)", &[]),
    (Cmd::Restart, "restart", "Restart weft (the newest build or install; same tabs, folders and settings)", &[]),
    (Cmd::Graphics, "graphics_backend", "Graphics backend… (how weft draws: the system's steadiest, wgpu or OpenGL; from the next start)", &[]),
    (Cmd::ThemeSystem, "theme_system", "Theme: follow system (dark/light)", &[]),
    (Cmd::CursorStyle, "cursor_style", "Terminal cursor: block / bar / underline", &[]),
    (Cmd::LocalShell(crate::host::LocalShell::Auto), "shell_auto", "Local shell: auto (pwsh, else Windows PowerShell)", &[]),
    (Cmd::LocalShell(crate::host::LocalShell::Pwsh), "shell_pwsh", "Local shell: PowerShell 7 (pwsh)", &[]),
    (Cmd::LocalShell(crate::host::LocalShell::Powershell), "shell_powershell", "Local shell: Windows PowerShell 5.1", &[]),
    (Cmd::LocalShell(crate::host::LocalShell::Cmd), "shell_cmd", "Local shell: cmd", &[]),
    (Cmd::LocalShell(crate::host::LocalShell::Nu), "shell_nu", "Local shell: nushell", &[]),
    (Cmd::MarkdownBreaks, "markdown_breaks", "Markdown: toggle line breaks (GitHub PR style / CommonMark)", &[]),
    (Cmd::About, "about", "About weft (which version this is, and which console host)", &[]),
    (Cmd::DisplayTest, "display_test", "Display test (how blocks, colours, columns and boxes are drawn)", &[]),
    (Cmd::Trace, "record_terminal", "Record this terminal (what the program sends, what you type, where the cursor is drawn: to a file in data/logs; again to stop)", &[]),
    (Cmd::ConfirmUnsaved, "confirm_unsaved", "Ask before closing unsaved files: on / off", &[]),
    (Cmd::ConfirmRunning, "confirm_running", "Ask before ending running commands: on / off", &[]),
    (Cmd::SettingsWindow, "settings", "Settings… (look, terminal, files, help, hosts kept; settings.json)", &["Ctrl+,"]),
    (Cmd::Settings, "settings_file", "Open settings.json in the editor (saved, it is applied)", &[]),
    (Cmd::RemotePython, "remote_python", "Python on remote hosts… (the names and paths tried for the Files agent and serial consoles)", &[]),
    (Cmd::Shells, "shells", "Shells… (what weft supports in each shell; the shell to use here and on this host)", &[]),
    (Cmd::AgentLog, "agent_log", "Open agent log for this host", &[]),
];

/// What a key does in a terminal, said for who gets it there.
pub(in crate::ui_panels) fn pass_said(c: Cmd, p: KeyPass, what: &str) -> String {
    let what = what.split(" (").next().unwrap_or(what);
    let one_pane = if matches!(c, Cmd::FocusLeft | Cmd::FocusRight | Cmd::FocusUp | Cmd::FocusDown | Cmd::Resize(..)) { " (with one pane only, nothing to do: the program gets it)" } else { "" };
    match p {
        KeyPass::Weft => format!("in a terminal: weft ({what}){one_pane} · click: program"),
        KeyPass::Program => "in a terminal: the program there gets it (the shell, vim…), weft does nothing · click: auto".to_string(),
        KeyPass::Auto => format!("in a terminal: a full-screen program (vim, less, htop) gets it; at a prompt, weft ({what}) · click: weft"),
    }
}

/// A default key as it is on a Mac (None: the same): Ctrl is ⌘
/// (Shortcut::on_mac: ⌃Tab stays); the tabs' Alt+digit is ⌘+digit, as in
/// Terminal and iTerm2 (Option+digit types a character there); the
/// composer's Ctrl+Space, the Mac's input source switch, is ⌘⇧. as
/// iTerm2's composer; closing a tab (Ctrl+F4, Windows') is ⌘W, as in
/// Terminal, iTerm2, Safari.
pub fn mac_default(id: &str, s: crate::keys::Shortcut) -> Option<crate::keys::Shortcut> {
    use crate::keys::Shortcut;
    if id == "composer" && s.key == Key::Space {
        return Shortcut::parse("Cmd+Shift+Period");
    }
    if id == "close_tab" && s.key == Key::F4 {
        return Shortcut::parse("Cmd+W");
    }
    let digit = matches!(s.key, Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 | Key::Num9);
    if s.alt && digit && !s.ctrl && !s.shift {
        return Some(Shortcut { alt: false, cmd: true, ..s });
    }
    s.ctrl.then(|| s.on_mac())
}

/// A key bound with no Ctrl, Alt or ⌘ would be taken from typing: a
/// character (Shift+letter too), or alone Enter, an arrow, Backspace. The
/// F keys and Insert can be alone; Shift with a key that types no
/// character can be too (Shift+PageUp scrolls in kitty, xterm, WezTerm;
/// Shift+Enter).
pub fn bindable(key: Key, m: Modifiers) -> bool {
    let name = key.name();
    let f_key = name.len() > 1 && name.starts_with('F') && name[1..].bytes().all(|b| b.is_ascii_digit());
    let character = name.chars().count() == 1
        || matches!(
            key,
            Key::Space | Key::Colon | Key::Comma | Key::Backslash | Key::Slash | Key::Pipe | Key::Questionmark | Key::Exclamationmark | Key::OpenBracket | Key::CloseBracket | Key::OpenCurlyBracket | Key::CloseCurlyBracket | Key::Backtick | Key::Minus | Key::Period | Key::Plus | Key::Equals | Key::Semicolon | Key::Quote
        );
    m.ctrl || m.alt || m.mac_cmd || f_key || key == Key::Insert || (m.shift && !character)
}

/// What no setting changes, under the keyboard window's commands.
pub(in crate::ui_panels) const TERM_KEYS_ALWAYS: &str = "Always as they are: the keys the system takes first (Alt+Tab, the Windows key), a key while a syllable is being composed (IME), \
every key in copy mode (Esc leaves it), Enter in a terminal whose program ended (starts it again). Outside a terminal (the editor, a search box) weft's keys are weft's. \
A key not listed is the program's.";

/// A command's key settings "keys" give (read: App::key_pass) to the
/// program in a terminal. Never with ⌘ held: a terminal has no ⌘ key (⌘V
/// pastes in vim too).
pub fn key_to_app(pass: &[(crate::app::KeyPass, Vec<crate::keys::Shortcut>)], key: Key, m: Modifiers, full_screen: bool) -> bool {
    !m.mac_cmd && crate::keys::lookup(pass, key, m, |_| true).is_some_and(|p| p.to_app(full_screen))
}

/// A command's keys, each with who gets it in a terminal.
pub(in crate::ui_panels) type Binds = Vec<(String, KeyPass)>;

/// Who gets a default key in a terminal: weft, but Ctrl+V's paste is a
/// full-screen program's there (vim's block selection; 0.13.1).
pub(in crate::ui_panels) fn default_pass(id: &str, key: &str) -> KeyPass {
    match id {
        "paste" if key == "Ctrl+V" => KeyPass::Auto,
        // A diff's keys are the program's in a terminal: F7 is mc's new
        // folder, Alt+F5 another's.
        "next_change" | "prev_change" => KeyPass::Program,
        // The editor's (VS Code's keys): F12 and F8 are a program's in a
        // terminal (mc's F8 deletes).
        "definition" | "references" | "next_problem" | "prev_problem" | "go_back" | "go_forward" => KeyPass::Program,
        // Taken in the commit message only (Ctrl+Enter is the program's).
        "git_commit" => KeyPass::Program,
        _ => KeyPass::Weft,
    }
}

/// Command groups, in the order the palette, the menu and help show them:
/// each about one thing, and short enough to look through.
pub(in crate::ui_panels) const GROUPS: [&str; 10] = [
    "Tabs and windows",
    "Panes",
    "Terminal",
    "Hosts and connections",
    "Panels, files and memos",
    "Editor",
    "Git",
    "Look",
    "Settings and privacy",
    "Help",
];

pub(in crate::ui_panels) fn group(c: Cmd) -> &'static str {
    match c {
        Cmd::NewTab
        | Cmd::NewWindow
        | Cmd::ClosedWindows
        | Cmd::TabToNewWindow
        | Cmd::RenameTab
        | Cmd::CloseTab
        | Cmd::NextTab
        | Cmd::PrevTab
        | Cmd::TabList
        | Cmd::MinimizeWindows
        | Cmd::RestoreWindows
        | Cmd::GoTab(_) => "Tabs and windows",
        Cmd::SplitRight
        | Cmd::SplitDown
        | Cmd::ClosePane
        | Cmd::Zoom
        | Cmd::FocusMode
        | Cmd::FocusLeft
        | Cmd::FocusRight
        | Cmd::FocusUp
        | Cmd::FocusDown
        | Cmd::Resize(..) => "Panes",
        Cmd::Composer
        | Cmd::Find
        | Cmd::CopyMode
        | Cmd::Copy
        | Cmd::Paste
        | Cmd::PrevBlock
        | Cmd::NextBlock
        | Cmd::FoldAll
        | Cmd::UnfoldAll
        | Cmd::ClearScrollback
        | Cmd::CursorStyle
        | Cmd::LocalShell(_)
        | Cmd::Trace => "Terminal",
        Cmd::Connect | Cmd::Reconnect | Cmd::Shells | Cmd::KeepShells | Cmd::EndShellsAndQuit | Cmd::X11 | Cmd::Serial | Cmd::SerialLog | Cmd::RemotePython | Cmd::AgentLog => "Hosts and connections",
        Cmd::Sidebar | Cmd::PanelSplit(Region::Side, _) | Cmd::TerminalPanel | Cmd::Hidden | Cmd::History | Cmd::NewMemo | Cmd::Memos | Cmd::OpenMemo => "Panels, files and memos",
        Cmd::Editor | Cmd::PanelSplit(..) | Cmd::Definition | Cmd::References | Cmd::Outline | Cmd::NextProblem | Cmd::PrevProblem | Cmd::GoBack | Cmd::GoForward | Cmd::MarkdownBreaks => "Editor",
        Cmd::GitView | Cmd::NextChange | Cmd::PrevChange | Cmd::GitCommit => "Git",
        Cmd::FontUp | Cmd::FontDown | Cmd::FontReset | Cmd::UiUp | Cmd::UiDown | Cmd::UiReset | Cmd::ThemePicker | Cmd::ThemeSystem | Cmd::Theme(_) | Cmd::Fonts => "Look",
        Cmd::Records | Cmd::Settings | Cmd::SettingsWindow | Cmd::Graphics | Cmd::Keys | Cmd::Restart | Cmd::ConfirmUnsaved | Cmd::ConfirmRunning => "Settings and privacy",
        Cmd::Help | Cmd::Features | Cmd::Palette | Cmd::About | Cmd::Notices | Cmd::DisplayTest => "Help",
    }
}

/// A command's label in two: its name, and what is said of it (from its
/// " (" on).
pub(in crate::ui_panels) fn label_parts(label: &str) -> (&str, &str) {
    match label.find(" (") {
        Some(i) if label.ends_with(')') => label.split_at(i),
        _ => (label, ""),
    }
}

/// Whether what `c` does is seen in the terminal (in the active pane, or
/// among the panes): run with the terminal minimized, it is brought back
/// first, not done out of sight. Every command says which it is (no `_`
/// arm: a new one does not compile until it is put in one of the two).
pub(in crate::ui_panels) fn seen_in_terminal(c: Cmd) -> bool {
    match c {
        Cmd::NewTab
        | Cmd::RenameTab
        | Cmd::SplitRight
        | Cmd::SplitDown
        | Cmd::ClosePane
        | Cmd::Zoom
        | Cmd::FocusMode
        | Cmd::FocusLeft
        | Cmd::FocusRight
        | Cmd::FocusUp
        | Cmd::FocusDown
        | Cmd::Resize(..)
        | Cmd::Find
        | Cmd::Composer
        | Cmd::CopyMode
        | Cmd::Paste
        | Cmd::PrevBlock
        | Cmd::NextBlock
        | Cmd::FoldAll
        | Cmd::UnfoldAll
        | Cmd::ClearScrollback
        | Cmd::Reconnect => true,
        // The terminal's own toggle; the tab keys (the panel's with the
        // keyboard: another one while the terminal is minimized); what
        // opens a dialog or a window, or changes a setting.
        Cmd::TerminalPanel
        | Cmd::NextTab
        | Cmd::PrevTab
        | Cmd::GoTab(_)
        | Cmd::TabList
        | Cmd::CloseTab
        | Cmd::NewWindow
        | Cmd::ClosedWindows
        | Cmd::TabToNewWindow
        | Cmd::Connect
        | Cmd::Serial
        | Cmd::SerialLog
        | Cmd::X11
        | Cmd::KeepShells
        | Cmd::EndShellsAndQuit
        | Cmd::MinimizeWindows
        | Cmd::RestoreWindows
        | Cmd::Copy
        | Cmd::CursorStyle
        | Cmd::LocalShell(_)
        | Cmd::Sidebar
        | Cmd::Editor
        | Cmd::PanelSplit(..)
        | Cmd::Hidden
        | Cmd::History
        | Cmd::NewMemo
        | Cmd::Memos
        | Cmd::OpenMemo
        | Cmd::Definition
        | Cmd::References
        | Cmd::Outline
        | Cmd::NextProblem
        | Cmd::PrevProblem
        | Cmd::GoBack
        | Cmd::GoForward
        | Cmd::GitView
        | Cmd::NextChange
        | Cmd::PrevChange
        | Cmd::GitCommit
        | Cmd::FontUp
        | Cmd::FontDown
        | Cmd::FontReset
        | Cmd::UiUp
        | Cmd::UiDown
        | Cmd::UiReset
        | Cmd::ThemePicker
        | Cmd::ThemeSystem
        | Cmd::Theme(_)
        | Cmd::Fonts
        | Cmd::MarkdownBreaks
        | Cmd::Records
        | Cmd::Settings
        | Cmd::SettingsWindow
        | Cmd::RemotePython
        | Cmd::Shells
        | Cmd::Graphics
        | Cmd::AgentLog
        | Cmd::Keys
        | Cmd::Restart
        | Cmd::ConfirmUnsaved
        | Cmd::ConfirmRunning
        | Cmd::Help
        | Cmd::Features
        | Cmd::Palette
        | Cmd::About
        | Cmd::Notices
        | Cmd::DisplayTest
        | Cmd::Trace => false,
    }
}

impl App {
    /// Run a command by its settings id ("new_tab", "palette"…), for tests.
    #[cfg(test)]
    pub fn run_command_id(&mut self, id: &str) {
        let c = COMMANDS.iter().find(|c| c.1 == id).unwrap_or_else(|| panic!("no command {id}")).0;
        self.run_cmd(c);
    }

    /// To a tab of the panel with the keyboard (`key_panel`): `pick` given
    /// how many there are and the one shown says which, if any.
    fn go_tab(&mut self, pick: impl Fn(usize, usize) -> Option<usize>) {
        if self.key_in_popup() {
            return;
        }
        let p = self.key_panel();
        self.focus_panel(p);
        match p.region {
            Region::Terms => {
                if let Some(to) = pick(self.win.tabs.len(), self.win.active_tab) {
                    self.win.active_tab = to;
                    self.win.focus_term = true;
                    self.on_active_changed();
                }
            }
            Region::Editor => {
                if let Some(to) = pick(self.win.editor.tabs.len(), self.win.editor.active) {
                    self.win.editor.active = to;
                    self.win.editor_tab_reveal = true;
                }
            }
            Region::Side => {
                let at = SIDE_TABS.iter().position(|t| t.0 == self.win.side.tab).unwrap_or(0);
                if let Some(to) = pick(SIDE_TABS.len(), at) {
                    self.win.side.tab = SIDE_TABS[to].0;
                }
            }
        }
    }

    pub(crate) fn run_cmd(&mut self, c: Cmd) {
        let pane = self.active_pane_id();
        // A tool's command with that tool minimized brings it back (to the
        // front), as a taskbar's button does.
        if let Some(t) = Tool::of(c).filter(|t| self.win.tools_min.contains(t)) {
            self.set_tool_minimized(t, false);
        }
        // One in the editor: its tab shown (what the command sets, in it).
        if let Some(t) = Tool::of(c) {
            self.reveal_tool_tab(t);
        }
        // One seen in the terminal: a minimized terminal comes back to show
        // it (a find bar, a composer, a paste, a name being typed, the pane
        // the keyboard moved to).
        if seen_in_terminal(c) {
            self.show_region(Region::Terms);
        }
        match c {
            Cmd::NewTab => {
                let host = self.active_host();
                let cwd = self.active_pane().and_then(|p| p.term.cwd.clone());
                self.new_tab(&host, cwd);
            }
            Cmd::NewWindow => self.open_window(),
            Cmd::ClosedWindows => {
                self.win.closed_windows.get_or_insert_default();
            }
            // (Focus mode has no tab bar: nothing, not a list that opens
            // by itself once it is left.)
            Cmd::TabList => self.open_tab_list(),
            Cmd::CloseTab => self.close_key_tab(),
            // (Its name is typed on the tab: not in focus mode, no tab bar.)
            Cmd::RenameTab => {
                if self.win.focus_mode.is_none() {
                    self.win.tabbar.start_rename = Some(self.win.active_tab);
                }
            }
            Cmd::TabToNewWindow => {
                if self.win.tabs.len() > 1 {
                    self.move_tab(self.win.active_tab, None);
                }
            }
            Cmd::Connect => self.win.connect = Some(ConnectState { target: String::new(), split: false, password: String::new() }),
            Cmd::SplitRight => self.split(true),
            Cmd::SplitDown => self.split(false),
            Cmd::ClosePane => {
                if let Some(id) = pane {
                    self.ask_close_panes(vec![id])
                }
            }
            Cmd::About => {
                let about = if cfg!(windows) { format!("{}\nconsole host: {}", crate::version::line(), self.model.console_host.what) } else { crate::version::line() };
                self.toast(about, crate::app::ToastKind::Info)
            }
            Cmd::DisplayTest => self.win.display_test = Some(0),
            Cmd::MinimizeWindows | Cmd::RestoreWindows => self.minimize_windows(c == Cmd::MinimizeWindows),
            Cmd::Trace => self.toggle_trace(pane),
            Cmd::ConfirmUnsaved => {
                self.model.settings.confirm_unsaved = !self.model.settings.confirm_unsaved;
                let how = if self.model.settings.confirm_unsaved { "weft asks before closing a file with unsaved changes" } else { "files close without asking, unsaved changes are dropped" };
                self.toast(how, crate::app::ToastKind::Info);
                self.save_settings();
            }
            Cmd::ConfirmRunning => {
                self.model.settings.confirm_running = !self.model.settings.confirm_running;
                let how = if self.model.settings.confirm_running { "weft asks before closing a terminal where a command is running" } else { "terminals close without asking, running commands are ended" };
                self.toast(how, crate::app::ToastKind::Info);
                self.save_settings();
            }
            Cmd::Zoom => self.toggle_zoom(),
            Cmd::Sidebar => self.toggle_region(Region::Side),
            Cmd::GitView => {
                self.show_region(Region::Side);
                self.win.side.tab = SideTab::Git;
            }
            Cmd::NextChange => self.step_change(1),
            Cmd::PrevChange => self.step_change(-1),
            Cmd::Definition => self.lsp_key(crate::lsp_app::LspDo::Definition(None)),
            Cmd::References => self.lsp_key(crate::lsp_app::LspDo::References),
            Cmd::Outline => {
                self.show_outline();
                crate::widgets::focus_later(&self.model.ctx, self.win.side_id("outline-filter"));
            }
            Cmd::NextProblem => self.lsp_key(crate::lsp_app::LspDo::Problem(true)),
            Cmd::PrevProblem => self.lsp_key(crate::lsp_app::LspDo::Problem(false)),
            Cmd::GoBack => self.nav(true),
            Cmd::GoForward => self.nav(false),
            // Its key is taken in the commit message (gitui); from a menu,
            // the message to write it in.
            Cmd::GitCommit => {
                self.show_region(Region::Side);
                self.win.side.tab = SideTab::Git;
                self.win.git.section = crate::gitlog_ui::Section::Changes;
                self.win.git.focus_message = true;
            }
            Cmd::Restart => self.restart(),
            Cmd::Graphics => self.model.graphics_window = Some(if self.model.settings.renderer.is_empty() { "auto".into() } else { self.model.settings.renderer.clone() }),
            Cmd::Serial => self.open_serial_dialog(),
            Cmd::SerialLog => {
                let host = pane.and_then(|id| self.model.panes.get(&id)).map(|p| p.host.clone()).filter(|h| matches!(self.profile(h).kind, HostKind::Serial { .. }));
                self.open_serial_log(host.as_deref())
            }
            Cmd::KeepShells => self.toggle_keep_shells(),
            Cmd::EndShellsAndQuit => self.end_held_and_quit(),
            Cmd::X11 => self.toggle_x11(),
            Cmd::PanelSplit(region, right) => {
                let focus = if region == Region::Side { self.win.side_focus } else { self.win.editor_focus };
                let all = self.panels_of(region);
                if let Some(&at) = all.iter().find(|p| p.n == focus).or(all.first()) {
                    self.split_panel(at, if right { Dock::Right } else { Dock::Bottom });
                }
            }
            Cmd::Editor => self.toggle_region(Region::Editor),
            Cmd::TerminalPanel => self.toggle_region(Region::Terms),
            Cmd::Find => self.open_find(pane),
            Cmd::Composer => {
                if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
                    if p.composer.is_some() {
                        p.composer = None;
                        self.win.focus_term = true;
                    } else {
                        p.composer = Some(Composer::new(String::new()));
                    }
                }
            }
            Cmd::PrevBlock => self.jump_block(-1),
            Cmd::NextBlock => self.jump_block(1),
            Cmd::FoldAll | Cmd::UnfoldAll => {
                if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
                    for b in p.term.blocks.iter_mut() {
                        if b.state() == BlockState::Done {
                            b.folded = c == Cmd::FoldAll;
                        }
                    }
                }
            }
            Cmd::ClearScrollback => {
                if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
                    p.term.clear_history();
                    p.scroll = 0;
                }
            }
            Cmd::Reconnect => {
                let h = self.active_host();
                self.reconnect(&h);
            }
            Cmd::FontUp => self.model.settings.font_size = (self.model.settings.font_size + 1.0).min(32.0),
            Cmd::FontDown => self.model.settings.font_size = (self.model.settings.font_size - 1.0).max(8.0),
            Cmd::FontReset => self.model.settings.font_size = 14.0,
            Cmd::UiUp => self.model.settings.ui_scale = ((self.model.settings.ui_scale * 10.0).round() + 1.0).min(25.0) / 10.0,
            Cmd::UiDown => self.model.settings.ui_scale = ((self.model.settings.ui_scale * 10.0).round() - 1.0).max(6.0) / 10.0,
            Cmd::UiReset => self.model.settings.ui_scale = 1.0,
            Cmd::Theme(i) => self.pick_theme(i),
            Cmd::ThemeSystem => self.model.settings.theme = "system".into(),
            Cmd::LocalShell(sh) => {
                self.model.settings.local_shell = sh;
                self.toast(format!("local shell: {} (new tabs)", sh.label()), crate::app::ToastKind::Info);
                self.save_settings();
            }
            Cmd::CursorStyle => {
                self.model.settings.cursor_style = match self.model.settings.cursor_style {
                    CursorStyle::Block => CursorStyle::Bar,
                    CursorStyle::Bar => CursorStyle::Underline,
                    CursorStyle::Underline => CursorStyle::Block,
                };
                self.toast(format!("cursor: {:?}", self.model.settings.cursor_style).to_lowercase(), crate::app::ToastKind::Info);
            }
            Cmd::MarkdownBreaks => {
                self.model.settings.markdown_breaks = !self.model.settings.markdown_breaks;
                let mode = if self.model.settings.markdown_breaks { "every newline breaks the line (GitHub PR style)" } else { "a single newline is a space (CommonMark)" };
                self.toast(format!("Markdown: {mode}"), crate::app::ToastKind::Info);
            }
            Cmd::ThemePicker => self.win.theme_menu = Some(egui::Rect::from_min_size(pos2(f32::MAX, 34.0), vec2(0.0, 0.0))),
            Cmd::Hidden => {
                self.model.settings.show_hidden = !self.model.settings.show_hidden;
                self.model.files.listed.clear();
            }
            Cmd::RemotePython => self.model.python_window = Some(self.model.settings.remote_python.join("\n")),
            Cmd::Shells => self.open_shells_window(),
            Cmd::Notices => {
                self.win.notices_window.get_or_insert_default();
            }
            Cmd::SettingsWindow => self.open_settings_window(crate::settings_ui::Page::General),
            Cmd::Settings => {
                // None yet (nothing changed since weft was installed): made.
                if !self.model.data.path("settings.json").exists() && self.model.prefs.bad.is_none() {
                    self.settings_take_over();
                }
                self.save_settings();
                let p = self.model.data.path("settings.json").display().to_string().replace('\\', "/");
                self.open_file("local", &p, 1);
            }
            Cmd::NewMemo => self.new_memo(),
            Cmd::OpenMemo => {
                self.win.memo_query.clear();
                self.win.memo_picker = true;
            }
            Cmd::Fonts => self.open_font_menu(),
            Cmd::History => {
                self.show_region(Region::Side);
                self.win.side.tab = SideTab::History;
                crate::widgets::focus_later(&self.model.ctx, self.win.side_id("records-q"));
            }
            Cmd::Records => self.open_records_window(),
            Cmd::Palette => self.win.palette = if self.win.palette.is_some() { None } else { Some(PaletteState::new()) },
            Cmd::Keys => self.win.keys_window = Some(KeysWindow::default()),
            // Alt+9 is the last tab, as in browsers; a number past the end does nothing.
            Cmd::GoTab(n) => self.go_tab(|len, _| if n == usize::MAX { len.checked_sub(1) } else { Some(n).filter(|&n| n < len) }),
            Cmd::NextTab | Cmd::PrevTab => {
                let step = if c == Cmd::NextTab { 1 } else { -1 };
                self.go_tab(|len, at| (len > 0).then(|| (at as i64 + step).rem_euclid(len as i64) as usize));
            }
            // From the palette (a key of theirs is the terminal's to
            // handle: ui_term).
            Cmd::Copy => {
                if let Some(t) = pane.and_then(|id| self.model.panes.get(&id)).and_then(|p| p.sel.map(|s| crate::ui_term::selection_text(&p.term, s))) {
                    let n = t.chars().count();
                    self.model.ctx.copy_text(t);
                    self.toast(format!("copied {n} chars"), ToastKind::Ok);
                }
            }
            Cmd::Paste => {
                if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
                    p.paste_asked = Some(std::time::Instant::now());
                    p.paste_asked_pass = self.model.ctx.cumulative_pass_nr();
                    self.model.ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
                    self.model.ctx.request_repaint();
                }
                self.win.focus_term = true;
            }
            Cmd::CopyMode => {
                if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
                    p.copy = match p.copy {
                        Some(_) => None,
                        None => Some(crate::copymode::CopyMode { cur: (p.term.cursor_abs(), p.term.cx), g: false }),
                    };
                    p.sel = None;
                }
                self.win.focus_term = true;
            }
            Cmd::FocusMode => self.toggle_focus_mode(),
            Cmd::FocusLeft => self.focus_dir(-1.0, 0.0),
            Cmd::FocusRight => self.focus_dir(1.0, 0.0),
            Cmd::FocusUp => self.focus_dir(0.0, -1.0),
            Cmd::FocusDown => self.focus_dir(0.0, 1.0),
            Cmd::Resize(side_by_side, forward) => self.resize_pane(side_by_side, if forward { 0.05 } else { -0.05 }),
            Cmd::Help | Cmd::Features => self.win.help = Some(HelpState { features: c == Cmd::Features, ..Default::default() }),
            Cmd::Memos => {
                let dir = self.memo_dir();
                let _ = std::fs::create_dir_all(&dir);
                self.show_region(Region::Side);
                self.win.side.tab = SideTab::Files;
                self.set_root("local", &dir);
            }
            Cmd::AgentLog => {
                let h = self.active_host();
                let p = self.model.data.path(&format!("logs/{}", crate::host::agent_log_name(&h, &crate::records::today()))).display().to_string().replace('\\', "/");
                self.open_file("local", &p, 1);
            }
        }
    }

    /// The list of the tabs of the panel with the keyboard.
    fn open_tab_list(&mut self) {
        if self.win.focus_mode.is_none() && !self.key_in_popup() {
            let p = self.key_panel();
            self.focus_panel(p);
            match p.region {
                Region::Terms => self.win.tabbar.open_list = true,
                _ => self.win.panel_bars.entry(p).or_default().open_list = true,
            }
        }
    }

    /// The tab in sight of the panel with the keyboard closed.
    fn close_key_tab(&mut self) {
        // (In a popup: no tab of a panel's; its × or Esc is its.)
        if self.key_in_popup() {
            return;
        }
        let p = self.key_panel();
        self.focus_panel(p);
        match p.region {
            Region::Terms => self.ask_close_tabs(self.win.active_tab, CloseWhich::This),
            Region::Editor if !self.win.editor.tabs.is_empty() => self.ask_close_files(self.win.editor.active, CloseWhich::This),
            // (The side panel's views do not close.)
            _ => {}
        }
    }

    /// Every tool window minimized, or brought back.
    fn minimize_windows(&mut self, min: bool) {
        let ctx = self.model.ctx.clone();
        for t in crate::widgets::open_popups(&ctx).into_iter().filter(|p| p.minimized != min).filter_map(|p| Tool::of_title(&p.title)) {
            self.set_tool_minimized(t, min);
        }
        if min {
            self.win.focus_term = true;
        }
        ctx.request_repaint();
    }

    /// What the terminal prints recorded to a file, or no longer.
    fn toggle_trace(&mut self, pane: Option<usize>) {
        let Some(id) = pane else { return };
        let stopped = self.model.panes.get_mut(&id).and_then(|p| p.trace.take());
        match stopped {
            Some(t) => {
                let msg = format!("recording stopped: {} ({} KB)", t.path.display(), t.size() / 1024);
                self.model.data.log(&msg);
                self.toast(msg, ToastKind::Info);
            }
            None => {
                let host = self.model.panes[&id].host.clone();
                let stamp = crate::records::stamp();
                let name: String = host.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '_' }).collect();
                let path = self.model.data.path(&format!("logs/terminal-{name}-{stamp}.log"));
                match crate::app::OutputTrace::start(path) {
                    Ok(t) => {
                        let msg = format!("recording this terminal to {} (run the command again to stop)", t.path.display());
                        self.model.data.log(&msg);
                        self.toast(msg, ToastKind::Info);
                        if let Some(p) = self.model.panes.get_mut(&id) {
                            p.trace = Some(t);
                        }
                    }
                    Err(e) => self.toast(format!("can't record: {e}"), ToastKind::Error),
                }
            }
        }
    }

    /// The host's terminals go on without weft, or end with it.
    fn toggle_keep_shells(&mut self) {
        let host = self.active_host();
        if !self.can_hold(&host) {
            self.toast(format!("{host}: only a remote Linux or macOS host's terminals can go on without weft"), ToastKind::Info);
            return;
        }
        let on = !self.holds(&host);
        self.set_holds(&host, on);
        self.save_settings();
        self.toast(if on && self.x11_not_held(&host) { format!("{host}: X11 forwarding is on for it, and a terminal with it ends with weft; turn it off for them to go on") } else if on { format!("{host}: terminals opened from now on go on when weft or the connection ends (it needs tmux there)") } else { format!("{host}: terminals opened from now on end with weft") }, ToastKind::Info);
    }

    /// X11 forwarding for the host, on or off.
    fn toggle_x11(&mut self) {
        let host = self.active_host();
        let now = match self.model.settings.profiles.iter_mut().find(|p| p.name == host).map(|p| &mut p.kind) {
            Some(HostKind::Ssh { x11, .. }) => {
                *x11 = !*x11;
                Some(*x11)
            }
            _ => None,
        };
        match now {
            Some(on) => {
                self.save_settings();
                let what = if on { "on: GUI programs started there show here (new tabs; an X server runs here, VcXsrv or X410)" } else { "off (new tabs)" };
                self.toast(format!("X11 forwarding for {host} {what}"), ToastKind::Info);
                if on {
                    if let Err(e) = crate::x11::ensure_server() {
                        self.toast(e, ToastKind::Error);
                    }
                }
            }
            None => self.toast(format!("{host}: X11 forwarding is for ssh hosts"), ToastKind::Info),
        }
    }

    /// The terminal's find bar: opened with the text selected (one line of it),
    /// or the last looked for; open already, the field taken again (it was
    /// closed), the selection then looked for, as VS Code.
    fn open_find(&mut self, pane: Option<usize>) {
        if let Some(p) = pane.and_then(|id| self.model.panes.get_mut(&id)) {
            let picked = p.sel.map(|s| crate::ui_term::selection_text(&p.term, s)).filter(|t| !t.trim().is_empty() && !t.contains('\n'));
            match p.search.as_mut() {
                Some(s) => {
                    if let Some(t) = picked {
                        s.query = t;
                        s.fresh = true;
                    }
                    s.focus = true;
                }
                None => {
                    let query = picked.unwrap_or_default();
                    p.search = Some(SearchState { fresh: !query.is_empty(), query, icase: self.model.settings.search.terminal_icase, hits: Vec::new(), cur: 0, seen_generation: u64::MAX, focus: true });
                }
            }
        }
    }

    /// Only the terminal shown, or all as it was.
    fn toggle_focus_mode(&mut self) {
        match self.win.focus_mode.take() {
            Some((side, editor)) => {
                self.win.state.sidebar = side;
                self.win.editor.visible = editor;
            }
            None => {
                // (Focus mode is the terminal's: a minimized one comes back.)
                self.show_region(Region::Terms);
                self.win.focus_mode = Some((self.win.state.sidebar, self.win.editor.visible));
                self.win.state.sidebar = false;
                self.win.editor.visible = false;
            }
        }
        self.win.focus_term = true;
    }

    /// Esc closes the window on top that has no way of its own to take it:
    /// Help, Keyboard shortcuts, Privacy, Serial console, the memo picker
    /// and Fonts only had their ×. Before the terminal sees the key: the
    /// shell gets no Esc for it. (A key being bound has taken its Esc by
    /// now: that cancels the binding, not the window.)
    pub fn escape_closes_windows(&mut self, ctx: &egui::Context) {
        // (Settings, Privacy and the like are drawn in one window: Esc in
        // another is not theirs; tool_open says so.)
        let open: Vec<Tool> = Tool::ALL.into_iter().filter(|t| self.tool_open(*t)).collect();
        // A minimized one is not there for Esc: it stays in the status bar.
        let up: Vec<Tool> = open.iter().copied().filter(|t| !self.tool_minimized(*t)).collect();
        // (Naming a branch or tag is a question: never minimized.)
        let naming = self.win.git.naming.is_some();
        let bits = |ts: &mut dyn Iterator<Item = Tool>| ts.fold(0u32, |m, t| m | (1 << t as u32));
        let now = bits(&mut up.iter().copied()) | ((naming as u32) << 31);
        // One that was up has just been minimized: the keyboard goes back
        // to the terminal, as when it is closed.
        let minimized_now = bits(&mut open.iter().copied().filter(|t| self.tool_minimized(*t)));
        if self.win.esc_windows & minimized_now != 0 {
            self.win.focus_term = true;
        }
        // One that has just opened takes the keyboard from the terminal;
        // a click in a terminal gives it back, and Esc is then the shell's
        // again (vim beside an open Help keeps its Esc).
        // Who has the keyboard: as it was before this frame when Esc is in
        // it (egui has already taken the focus from a text field for Esc).
        let focused = if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.win.focus_before
        } else {
            self.win.focus_before = ctx.memory(|m| m.focused());
            self.win.focus_before
        };
        let in_terminal = focused.is_some_and(|f| self.model.panes.keys().any(|id| f == Id::new(("pane", *id))));
        if now & !self.win.esc_windows != 0 {
            self.win.focus_term = false;
            if let (true, Some(f)) = (in_terminal, focused) {
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
            self.win.esc_windows = now;
            return;
        }
        self.win.esc_windows = now;
        if now == 0 || in_terminal || self.win.focus_term {
            return;
        }
        // What is on top and takes Esc itself goes first: the palette, the
        // connect box, a question, a file dialog; a composer, a search or
        // the editor's find bar that has the keyboard.
        if self.win.palette.is_some() || self.win.connect.is_some() || self.win.confirm.is_some() || self.win.file_op.is_some() || self.win.paste_ask.is_some() || self.win.clip_read.is_some() {
            return;
        }
        if let Some(f) = focused {
            if f == self.win.id("editor-find-q") || f == self.win.id("tab-rename") || self.model.panes.keys().any(|id| f == Id::new(("composer", *id)) || f == Id::new(("search", *id))) || self.win.editor.tabs.iter().any(|e| e.diff.as_ref().is_some_and(|d| f == crate::diffview::find_field(d.id) || (d.find.is_some() && f == crate::diffview::view_field(d.id)))) {
                return;
            }
        }
        // settings.json being edited and not applied stays (Esc is not
        // Apply, nor throwing it away).
        let editing = self.model.settings_window.as_ref().is_some_and(|w| w.text != w.shown);
        // A menu open (a key's, in Keyboard shortcuts): Esc is its.
        if ctx.memory(|m| m.any_popup_open()) {
            return;
        }
        if !ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return;
        }
        // One at a time, the smaller ones (opened from the others) first
        // (Tool::ALL's order), a branch being named before Settings and Help.
        match up.iter().copied().find(|t| !matches!(t, Tool::Settings | Tool::Help)) {
            Some(t) => self.close_tool(t),
            None if naming => self.win.git.naming = None,
            None if up.contains(&Tool::Settings) => {
                if !editing {
                    self.close_tool(Tool::Settings);
                }
            }
            None => self.close_tool(Tool::Help),
        }
        self.win.focus_term = true;
    }

    pub fn handle_global_keys(&mut self, ctx: &egui::Context) {
        if self.win.keys_window.as_ref().map(|w| w.capture.is_some()).unwrap_or(false) {
            // Minimized while it waited for a key (or its tab not shown):
            // the keys are the terminal's again, not bound out of sight.
            let unseen = self.win.tools_min.contains(&Tool::Keys) || (self.tool_docked(Tool::Keys) && !self.win.tools_drawn.contains(&Tool::Keys));
            if unseen {
                if let Some(w) = self.win.keys_window.as_mut() {
                    w.capture = None;
                }
                return;
            }
            self.capture_key(ctx);
            return;
        }
        if self.model.keys.map.is_empty() {
            self.rebuild_keys();
        }
        // Moving between split panes only takes its keys while there is a
        // split; otherwise Alt+arrows stay the shell's.
        let multi = self.win.pane_rects.len() > 1;
        // Copy and paste are done by the terminal with the keyboard (its
        // selection, the text pasted: ui_term), elsewhere by the field.
        let usable = |c: Cmd| !matches!(c, Cmd::Copy | Cmd::Paste | Cmd::GitCommit) && (multi || !matches!(c, Cmd::FocusLeft | Cmd::FocusRight | Cmd::FocusUp | Cmd::FocusDown | Cmd::Resize(..)));
        // A bound key runs its command and never reaches the terminal.
        let keymap = &self.model.keys.map;
        // In a text field (the editor, a search box) its own keys win: Ctrl+
        // Shift+Z is redo there, not the Zoom command. A field keeps a text
        // state; the terminal, which also takes the keyboard, does not.
        let in_text = ctx.memory(|m| m.focused()).is_some_and(|id| egui::TextEdit::load_state(ctx, id).is_some());
        let text_key = |key: Key, m: egui::Modifiers| in_text && key == Key::Z && m.shift && (m.ctrl || m.command);
        // A key settings "keys" give the program in the terminal
        // with the keyboard goes on to it: its command does not run.
        let term_full = ctx.memory(|m| m.focused()).and_then(|f| self.model.panes.iter().find(|(id, _)| f == Id::new(("pane", **id)))).map(|(_, p)| p.term.alt_active);
        let to_app = |key: Key, m: egui::Modifiers| term_full.is_some_and(|full| self.key_to_app(key, m, full));
        let mut cmds: Vec<Cmd> = ctx.input_mut(|i| {
            let mut out = Vec::new();
            let mods = i.modifiers;
            i.events.retain(|e| {
                let pressed = match e {
                    egui::Event::Key { key, pressed: true, modifiers, .. } if !text_key(*key, *modifiers) => Some((*key, *modifiers)),
                    egui::Event::Key { .. } => None,
                    // Ctrl+Shift+X and the like arrive as clipboard events only.
                    _ => crate::keys::clipboard_key(e, mods),
                };
                match pressed.filter(|(key, m)| !to_app(*key, *m)).and_then(|(key, m)| crate::keys::lookup(keymap, key, m, usable)) {
                    Some(c) => {
                        out.push(c);
                        false
                    }
                    None => true,
                }
            });
            out
        });
        // Ctrl+wheel: text size; Ctrl+Shift+wheel: the whole UI. With Shift
        // held egui turns the wheel into horizontal scrolling, so its zoom
        // delta stays 1: read those wheel events directly (one notch = one step).
        let (zoom, ui_wheel) = ctx.input(|i| {
            let notches: f32 = i
                .events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, modifiers } if modifiers.ctrl && modifiers.shift => Some(match unit {
                        egui::MouseWheelUnit::Point => (delta.x + delta.y) / 50.0,
                        _ => delta.x + delta.y,
                    }),
                    _ => None,
                })
                .sum();
            (i.zoom_delta(), notches)
        });
        if zoom != 1.0 {
            self.win.zoom_acc *= zoom;
            while self.win.zoom_acc > 1.1 {
                self.win.zoom_acc /= 1.1;
                cmds.push(Cmd::FontUp);
            }
            while self.win.zoom_acc < 1.0 / 1.1 {
                self.win.zoom_acc *= 1.1;
                cmds.push(Cmd::FontDown);
            }
        }
        if ui_wheel != 0.0 {
            self.win.ui_wheel_acc += ui_wheel;
            while self.win.ui_wheel_acc >= 1.0 {
                self.win.ui_wheel_acc -= 1.0;
                cmds.push(Cmd::UiUp);
            }
            while self.win.ui_wheel_acc <= -1.0 {
                self.win.ui_wheel_acc += 1.0;
                cmds.push(Cmd::UiDown);
            }
        }
        for c in cmds {
            self.run_cmd(c);
        }
    }

    // ---- keyboard shortcuts --------------------------------------------------------

    /// The keys in force: the defaults (on a Mac with ⌘ for their Ctrl),
    /// with settings "keys" replacing them per command, read as written.
    pub fn rebuild_keys(&mut self) {
        let parse = |k: &str| crate::keys::Shortcut::parse(k);
        self.model.keys.map.clear();
        self.model.keys.passes.clear();
        for (c, id, _, defaults) in COMMANDS {
            let binds: Vec<(crate::keys::Shortcut, KeyPass)> = match self.model.settings.keys.get(*id) {
                Some(l) => l.keys().iter().filter_map(|(k, p)| parse(k).map(|s| (s, *p))).collect(),
                None => defaults
                    .iter()
                    .filter_map(|d| parse(d).map(|s| (s, default_pass(id, d))))
                    .map(|(s, p)| match mac_default(id, s) {
                        Some(m) if crate::app::MAC_KEYS => (m, KeyPass::Weft),
                        _ => (s, p),
                    })
                    .collect(),
            };
            self.model.keys.passes.extend(binds.iter().filter(|(_, p)| *p != KeyPass::Weft).map(|(s, p)| (*c, *s, *p)));
            self.model.keys.map.push((*c, binds.into_iter().map(|(s, _)| s).collect()));
        }
        self.model.keys.pass = self.model.keys.passes.iter().map(|(_, s, p)| (*p, vec![*s])).collect();
    }

    /// Who gets this key press in a terminal, by the command it is a key of.
    pub fn key_to_app(&self, key: Key, m: Modifiers, full_screen: bool) -> bool {
        key_to_app(&self.model.keys.pass, key, m, full_screen)
    }

    /// Who gets a command's key in a terminal (weft unless said).
    pub fn pass_of(&self, c: Cmd, k: &crate::keys::Shortcut) -> KeyPass {
        self.model.keys.passes.iter().find(|(x, s, _)| *x == c && s == k).map(|(_, _, p)| *p).unwrap_or(KeyPass::Weft)
    }

    /// A command's keys as shown in menus: "Ctrl+= / Ctrl+Plus".
    /// The keys bound to a command now, as labels ("Ctrl+Shift+T").
    pub(in crate::ui_panels) fn keymap_labels(&self, c: Cmd) -> Vec<String> {
        self.model.keys.map.iter().find(|k| k.0 == c).map(|k| k.1.iter().map(|s| s.label()).collect()).unwrap_or_default()
    }

    /// A button's tip, with its command's keys as set (none: without).
    pub(in crate::ui_panels) fn with_keys(&self, c: Cmd, what: &str) -> String {
        match self.keys_label(c) {
            k if k.is_empty() => what.to_string(),
            k => format!("{what} ({k})"),
        }
    }

    pub(in crate::ui_panels) fn keys_label(&self, c: Cmd) -> String {
        let keys = self.keymap_labels(c);
        let mut s = keys.join(" / ");
        if matches!(c, Cmd::UiUp | Cmd::UiDown) {
            s = if s.is_empty() { "Ctrl+Shift+wheel".into() } else { s + " / Ctrl+Shift+wheel" };
        }
        s
    }

    /// The next key press becomes a binding of the command being set
    /// (Esc cancels). Nothing typed meanwhile reaches the terminal.
    pub(in crate::ui_panels) fn capture_key(&mut self, ctx: &egui::Context) {
        let got = ctx.input_mut(|i| {
            let mods = i.modifiers;
            let got = i.events.iter().find_map(|e| match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                _ => crate::keys::clipboard_key(e, mods),
            });
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
            got
        });
        let Some((key, m)) = got else { return };
        let Some(id) = self.win.keys_window.as_mut().and_then(|w| w.capture.take()) else { return };
        if key == Key::Escape && !m.any() {
            return;
        }
        if !bindable(key, m) {
            if let Some(w) = self.win.keys_window.as_mut() {
                w.capture = Some(id);
                w.note = Some(format!("{} types: add Ctrl or Alt (F keys can be alone)", crate::keys::Shortcut { ctrl: false, cmd: false, shift: m.shift, alt: false, key }.label()));
            }
            return;
        }
        if let Some(w) = self.win.keys_window.as_mut() {
            w.note = None;
        }
        let sc = crate::keys::Shortcut { ctrl: m.ctrl, cmd: m.mac_cmd, shift: m.shift, alt: m.alt, key };
        let mut list = self.bindings_of(id);
        if !list.iter().any(|(k, _)| *k == sc.label()) {
            list.push((sc.label(), KeyPass::Weft));
        }
        self.set_bindings(id, Some(list));
    }

    #[cfg(test)]
    pub fn bindings_of_pub(&self, id: &str) -> Vec<(String, KeyPass)> {
        self.bindings_of(id)
    }

    /// A command's keys now, each with who gets it in a terminal.
    pub(in crate::ui_panels) fn bindings_of(&self, id: &str) -> Vec<(String, KeyPass)> {
        let Some(c) = COMMANDS.iter().find(|c| c.1 == id).map(|c| c.0) else { return Vec::new() };
        self.model.keys.map.iter().find(|k| k.0 == c).map(|k| k.1.iter().map(|s| (s.label(), self.pass_of(c, s))).collect()).unwrap_or_default()
    }

    /// New keys for a command (None: back to its defaults), kept in settings.
    pub(in crate::ui_panels) fn set_bindings(&mut self, id: &str, keys: Option<Vec<(String, KeyPass)>>) {
        match keys {
            Some(k) => self.model.settings.keys.insert(id.to_string(), crate::app::KeyList::of(k)),
            None => self.model.settings.keys.remove(id),
        };
        self.rebuild_keys();
        self.save_settings();
    }

    // ---- tab bar -----------------------------------------------------------------

    /// The ☰ menu: every command under its group's heading, one level only
    /// (submenus opened on hover and switched while moving to them).
    pub(in crate::ui_panels) fn commands_menu(&mut self, ui: &mut Ui) {
        let mut run = None;
        let key_labels: Vec<String> = COMMANDS.iter().map(|c| self.keys_label(c.0)).collect();
        let button = ui.add(egui::Button::new(RichText::new("☰").size(14.0).color(theme::text_dim())).frame(false)).on_hover_text("all commands");
        let id = self.win.id("commands-menu");
        if button.clicked() {
            ui.memory_mut(|m| m.toggle_popup(id));
        }
        // (Above its button: the status bar is at the bottom.)
        egui::popup_above_or_below_widget(ui, id, &button, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(340.0);
            let height = (button.rect.top() - 16.0).max(200.0);
            ScrollArea::vertical().max_height(height).show(ui, |ui| {
                for (gi, g) in GROUPS.iter().enumerate() {
                    if gi > 0 {
                        ui.separator();
                    }
                    ui.label(RichText::new(*g).size(11.5).strong().color(theme::text_dim()));
                    for ((cmd, _, label, _), keys) in COMMANDS.iter().zip(&key_labels).filter(|(c, _)| group(c.0) == *g) {
                        if ui.add(egui::Button::new(*label).shortcut_text(keys.as_str()).min_size(vec2(ui.available_width(), 0.0))).clicked() {
                            run = Some(*cmd);
                            ui.memory_mut(|m| m.close_popup());
                        }
                    }
                }
            });
        });
        if let Some(c) = run {
            self.run_cmd(c);
        }
    }
}

#[cfg(test)]
mod tests {

    /// Each command is in one of the menu's groups, and no group is empty
    /// (a group added once moved another's commands under it).
    #[test]
    fn every_command_has_its_group() {
        for c in super::COMMANDS {
            assert!(super::GROUPS.contains(&super::group(c.0)), "{}: {}", c.1, super::group(c.0));
        }
        for g in super::GROUPS {
            assert!(super::COMMANDS.iter().any(|c| super::group(c.0) == g), "{g} is empty");
        }
        assert_eq!(super::group(super::Cmd::FontUp), "Look");
    }

    #[test]
    fn a_mac_gets_its_own_keys() {
        use crate::keys::Shortcut;
        let mac = |id: &str, k: &str| super::mac_default(id, Shortcut::parse(k).unwrap()).map(|s| s.label());
        assert_eq!(mac("tab_1", "Alt+1").as_deref(), Some("Cmd+1"), "Option+digit types there");
        assert_eq!(mac("composer", "Ctrl+Space").as_deref(), Some("Cmd+Shift+Period"), "Ctrl+Space switches the input source");
        assert_eq!(mac("new_tab", "Ctrl+Shift+T").as_deref(), Some("Cmd+Shift+T"));
        assert_eq!(mac("close_tab", "Ctrl+F4").as_deref(), Some("Cmd+W"), "a Mac closes a tab with Cmd+W");
        assert_eq!(mac("next_tab", "Ctrl+Tab").as_deref(), Some("Ctrl+Tab"), "Cmd+Tab is the system's");
        assert_eq!(mac("focus_left", "Alt+Left"), None);
    }

    #[test]
    fn a_key_that_types_is_not_bound_alone() {
        use egui::{Key, Modifiers};
        assert!(!super::bindable(Key::A, Modifiers::NONE) && !super::bindable(Key::A, Modifiers::SHIFT) && !super::bindable(Key::Enter, Modifiers::NONE));
        assert!(super::bindable(Key::PageUp, Modifiers::SHIFT) && super::bindable(Key::Enter, Modifiers::SHIFT) && !super::bindable(Key::Comma, Modifiers::SHIFT) && !super::bindable(Key::ArrowUp, Modifiers::NONE));
        assert!(super::bindable(Key::A, Modifiers::CTRL) && super::bindable(Key::F5, Modifiers::NONE) && super::bindable(Key::Insert, Modifiers::SHIFT) && super::bindable(Key::F12, Modifiers::SHIFT));
    }

    #[test]
    fn default_keys_are_valid_and_distinct() {
        let mut ids = std::collections::HashSet::new();
        let mut keys = std::collections::HashMap::new();
        for (cmd, id, label, defaults) in super::COMMANDS {
            assert!(ids.insert(*id), "id {id} used twice");
            for d in *defaults {
                let k = crate::keys::Shortcut::parse(d).unwrap_or_else(|| panic!("{label}: {d} doesn't parse"));
                if let Some(other) = keys.insert(k.label(), *cmd) {
                    panic!("{d} is the default of both {other:?} and {cmd:?}");
                }
            }
        }
    }

    /// Ctrl+Shift+Z is redo in a text field, the Zoom command elsewhere.
    #[test]
    fn redo_key_stays_with_a_text_field() {
        let dir = std::env::temp_dir().join(format!("weft-redo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        let mut app = crate::app::App::new_in(ctx.clone(), crate::host::DataDir::at(&dir));
        let mut text = String::from("abc");
        let field = egui::Id::new("a text field");
        let key = egui::Event::Key { key: egui::Key::Z, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers { ctrl: true, shift: true, ..Default::default() } };
        // Returns whether the key was left for the widgets.
        let mut frame = |events: Vec<egui::Event>, focus: bool| {
            let mut kept = false;
            let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
                app.handle_global_keys(ctx);
                kept = ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { key: egui::Key::Z, .. })));
                egui::CentralPanel::default().show(ctx, |ui| {
                    let r = crate::widgets::field(ui, egui::TextEdit::singleline(&mut text).id(field));
                    if focus {
                        r.request_focus();
                    } else {
                        r.surrender_focus();
                    }
                });
            });
            kept
        };
        frame(vec![], true);
        frame(vec![], true);
        assert!(frame(vec![key.clone()], true), "redo reaches the focused text field");
        frame(vec![], false);
        frame(vec![], false);
        assert!(!frame(vec![key], false), "elsewhere the Zoom command takes it");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
