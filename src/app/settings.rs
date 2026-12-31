//! What weft is set to (data/settings.json beside the program), and what a window keeps.

use super::*;

pub(super) fn d_font() -> f32 {
    14.0
}

pub(super) fn d_one() -> f32 {
    1.0
}

pub(super) fn d_true() -> bool {
    true
}

/// A Mac's keys: weft's default keys have ⌘ where they have Ctrl
/// elsewhere (keys::Shortcut::on_mac), in memory only: what settings say
/// is read as written. Tests press Ctrl everywhere (on_mac is tested
/// itself).
pub const MAC_KEYS: bool = cfg!(target_os = "macos") && !cfg!(test);

/// A command's keys in settings "keys": a list (each key weft's in a
/// terminal too), or each key with who gets it in a terminal:
/// `["Ctrl+T"]`, `{"Ctrl+V": "program", "Ctrl+Shift+V": "weft"}`.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(untagged)]
pub enum KeyList {
    Keys(Vec<String>),
    Passes(std::collections::BTreeMap<String, KeyPass>),
}

impl KeyList {
    /// The plain list when every key is weft's, else each with its own.
    pub fn of(keys: Vec<(String, KeyPass)>) -> KeyList {
        if keys.iter().all(|(_, p)| *p == KeyPass::Weft) {
            KeyList::Keys(keys.into_iter().map(|(k, _)| k).collect())
        } else {
            KeyList::Passes(keys.into_iter().collect())
        }
    }

    pub fn keys(&self) -> Vec<(String, KeyPass)> {
        match self {
            KeyList::Keys(l) => l.iter().map(|k| (k.clone(), KeyPass::Weft)).collect(),
            KeyList::Passes(m) => m.iter().map(|(k, p)| (k.clone(), *p)).collect(),
        }
    }
}

/// Who gets a key pressed in a terminal: weft (its command, its copy and
/// paste), the program there, or the program only while it is full-screen
/// (vim, less, htop: the other screen) and weft at a prompt.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum KeyPass {
    Weft,
    Program,
    Auto,
}

impl KeyPass {
    pub const ALL: [KeyPass; 3] = [KeyPass::Weft, KeyPass::Program, KeyPass::Auto];

    pub fn to_app(self, full_screen: bool) -> bool {
        match self {
            KeyPass::Weft => false,
            KeyPass::Program => true,
            KeyPass::Auto => full_screen,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            KeyPass::Weft => "weft",
            KeyPass::Program => "program",
            KeyPass::Auto => "auto",
        }
    }
}

pub(super) fn d_font_file() -> String {
    crate::theme::DEFAULT_FONT.into()
}

pub(super) fn d_icon_font() -> String {
    crate::theme::DEFAULT_ICON_FONT.into()
}

pub(super) fn d_palette_mode() -> crate::editfind::MatchMode {
    crate::editfind::MatchMode::Fuzzy
}

pub(super) fn d_theme() -> String {
    crate::theme::DEFAULT_DARK.into()
}

pub(super) fn d_theme_dark() -> String {
    crate::theme::DEFAULT_DARK.into()
}

pub(super) fn d_theme_light() -> String {
    crate::theme::DEFAULT_LIGHT.into()
}

/// How the terminal cursor is drawn (settings "cursor_style").
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum CursorStyle {
    /// A thin bar at the left edge of the cursor cell.
    Bar,
    /// The whole cursor cell (the cell after the text), the character in it
    /// (e.g. PSReadLine's grey prediction) drawn inverted so it stays readable.
    #[default]
    Block,
    /// A line under the cell.
    Underline,
}

/// What a right click in a terminal does (settings "right_click").
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum RightClick {
    /// weft's menu (Copy, Paste, Split…).
    Menu,
    /// Copy what is selected, or paste when nothing is (Windows Terminal,
    /// PuTTY, the Windows console); Shift+right-click opens the menu.
    Paste,
}

/// As the platform's own terminals: paste on Windows, the menu elsewhere.
pub(super) fn d_right_click() -> RightClick {
    if cfg!(windows) {
        RightClick::Paste
    } else {
        RightClick::Menu
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    #[serde(default = "d_font")]
    pub font_size: f32,
    /// Scale of the whole window (icons, tabs, panels and text), 1.0 = 100%.
    #[serde(default = "d_one")]
    pub ui_scale: f32,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    #[serde(default)]
    pub show_hidden: bool,
    /// Files shows what git ignores (.gitignore) too.
    #[serde(default = "d_true")]
    pub show_ignored: bool,
    /// Who draws mermaid diagrams: built-in, mermaid-cli on PATH, or at a path.
    #[serde(default)]
    pub mermaid: crate::mermaid::Renderer,
    /// Shell for local panes: auto (pwsh, else Windows PowerShell), pwsh,
    /// powershell, cmd or nu.
    #[serde(default)]
    pub local_shell: host::LocalShell,
    /// Terminal cursor: block (default), bar or underline.
    #[serde(default)]
    pub cursor_style: CursorStyle,
    /// File panel filter: fuzzy unless changed to text, glob or regex.
    #[serde(default = "d_palette_mode")]
    pub find_mode: crate::find::MatchMode,
    /// How History reads what is typed (None: as the file panel's filter
    /// does, which it shared before it had its own).
    #[serde(default)]
    pub history_mode: Option<crate::find::MatchMode>,
    /// How the command palette reads what is typed: fuzzy (letters in
    /// order) unless changed to text, glob or regex.
    #[serde(default = "d_palette_mode")]
    pub palette_mode: crate::editfind::MatchMode,
    /// The file panel follows the active terminal's directory (OSC 7).
    #[serde(default = "d_true")]
    pub follow_cwd: bool,
    /// A theme id (see theme.rs), or "system" to follow the OS light/dark setting.
    #[serde(default = "d_theme")]
    pub theme: String,
    /// Themes used for "system": the last dark and light theme picked.
    #[serde(default = "d_theme_dark")]
    pub theme_dark: String,
    #[serde(default = "d_theme_light")]
    pub theme_light: String,
    /// Markdown: every newline is a line break (GitHub PR descriptions and
    /// comments). Off (default): a single newline inside a paragraph is a
    /// space, as in CommonMark and rendered .md files.
    #[serde(default)]
    pub markdown_breaks: bool,
    /// Terminal and editor font: "builtin:…" (see theme::BUILTIN_FONTS) or a
    /// .ttf/.otf/.ttc path.
    #[serde(default = "d_font_file")]
    pub term_font: String,
    /// Where icons the terminal font lacks come from (a Nerd Font), same form.
    #[serde(default = "d_icon_font")]
    pub icon_font: String,
    /// What is written to disk (commands, history, logs) and for how long.
    #[serde(default)]
    pub records: crate::records::Records,
    /// How ssh passwords are held in memory (never on disk).
    #[serde(default)]
    pub passwords: crate::secret::VaultSettings,
    /// Keyboard shortcuts that differ from the defaults: command id -> keys
    /// ("Ctrl+Shift+T"), each with who gets it in a terminal if not weft
    /// (KeyList); an empty list leaves the command without a key. Read as
    /// written: Ctrl is Ctrl on a Mac too.
    #[serde(default)]
    pub keys: std::collections::BTreeMap<String, KeyList>,
    /// Ask before closing an editor file with unsaved changes (also when
    /// closing or restarting weft).
    #[serde(default = "d_true")]
    pub confirm_unsaved: bool,
    /// Ask before closing a terminal where a command is still running.
    #[serde(default = "d_true")]
    pub confirm_running: bool,
    /// Ask before a paste that would run line by line (no bracketed
    /// paste) or is large.
    #[serde(default = "d_true")]
    pub confirm_paste: bool,
    /// A right click in a terminal: the menu, or copy / paste.
    #[serde(default = "d_right_click")]
    pub right_click: RightClick,
    /// Windows: the console host terminals run on. Empty: a conpty.dll
    /// beside weft.exe if there is one, else Windows' own. Or the path of a
    /// conpty.dll (or of its folder; OpenConsole.exe beside it). Read when
    /// weft starts.
    #[serde(default)]
    pub console_host: String,
    /// The graphics backend, read as weft starts (main::renderer_choice):
    /// "auto" (or none: the steadiest for the system), "wgpu" or "opengl".
    #[serde(default)]
    pub renderer: String,
    /// How each search was last set, so it is set so when it opens again
    /// (and after a restart): the Search panel, the editor's find bar,
    /// find in a terminal's scrollback.
    #[serde(default)]
    pub search: SearchModes,
    /// How a diff is shown (inline or side by side, …).
    #[serde(default)]
    pub diff: crate::diffview::DiffPrefs,
    /// The most the editor's hover takes, in columns and lines of its font
    /// (bigger with the font), as its edge was dragged; none: 80 by 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hover_size: Option<[f32; 2]>,
    /// Pythons tried on remote hosts, in order (host::DEFAULT_PYTHONS).
    #[serde(default = "d_pythons")]
    pub remote_python: Vec<String>,
    /// The shell to start on a remote host instead of its user's login
    /// shell: host name -> a name on its PATH, or a path ("Shells…").
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub remote_shells: std::collections::BTreeMap<String, String>,
    /// The local shell on macOS and Linux instead of the login shell: a
    /// name or path (empty: the login shell). Windows: "local_shell".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unix_shell: String,
    /// Show command blocks guessed from the output where a shell has no
    /// integration. Off: a guess can be wrong, so none is shown or kept.
    #[serde(default)]
    pub guess_blocks: bool,
    /// Hosts whose terminals end with weft or the connection. Those of the
    /// others go on where they can (held there by tmux: held.rs).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub end_shells: Vec<String>,
    /// The help's language: "ko", "en", or "" for the system's.
    #[serde(default)]
    pub help_language: String,
    /// Language servers for the editor (crate::lsp_app).
    #[serde(default)]
    pub lsp: crate::lsp_app::LspSettings,
    /// As weft starts, the windows left open when weft last closed (all at
    /// once: shut down, crashed): "all" of them, the "last" one, or "none".
    #[serde(default = "d_restore")]
    pub restore_windows: String,
}

/// A window's own part of what weft keeps (state.json, a place per
/// window): its panels, tabs and what was open. Not settings.json.
#[derive(Serialize, Deserialize, Clone)]
pub struct WindowState {
    #[serde(default = "d_true")]
    pub sidebar: bool,
    /// Where the panels are (drag a panel's grip to move it).
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub session: Vec<SavedTab>,
    /// The tab each side panel shows, by panel number (the first one's is
    /// what the side panel showed before there could be several).
    #[serde(default)]
    pub side_tabs: std::collections::BTreeMap<u32, SideTab>,
    /// The panels minimized into the status bar (the terminal too), in the
    /// order they were (their place in `layout` kept).
    #[serde(default)]
    pub minimized: Vec<PanelId>,
    /// What was open besides the terminals when weft closed, to open again.
    #[serde(default)]
    pub open: SavedOpen,
}

impl Default for WindowState {
    fn default() -> Self {
        serde_json::from_value(serde_json::json!({})).expect("every field has a default")
    }
}

pub(super) fn d_restore() -> String {
    "all".into()
}

pub(super) fn d_pythons() -> Vec<String> {
    crate::host::DEFAULT_PYTHONS.iter().map(|s| s.to_string()).collect()
}

/// See `Settings::search`.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
#[serde(default)]
pub struct SearchModes {
    pub files_mode: crate::editfind::MatchMode,
    pub files_icase: bool,
    pub files_hidden: bool,
    /// Search files git ignores too (off: left out, as ripgrep does).
    pub files_ignored: bool,
    pub editor_mode: crate::editfind::MatchMode,
    pub editor_case: bool,
    pub terminal_icase: bool,
    /// The serial log viewer: raw (else plain text), which way, times, and
    /// its search.
    pub serial_raw: bool,
    pub serial_show: weft_core::serial_log::Show,
    pub serial_times: bool,
    pub serial_mode: crate::editfind::MatchMode,
    pub serial_case: bool,
}

impl Default for SearchModes {
    fn default() -> Self {
        SearchModes {
            files_mode: Default::default(),
            files_icase: true,
            files_hidden: false,
            files_ignored: false,
            editor_mode: Default::default(),
            editor_case: false,
            terminal_icase: true,
            serial_raw: false,
            serial_show: Default::default(),
            serial_times: true,
            serial_mode: Default::default(),
            serial_case: false,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let mut profiles = vec![Profile::local()];
        if let Some(git_bash) = host::git_bash().filter(|_| cfg!(windows)).map(|p| p.display().to_string().replace('\\', "/")) {
            // A POSIX "remote" that is really local: exercises exactly the code
            // path an ssh host takes (in-memory rc + stdin-shipped agent).
            profiles.push(Profile {
                name: "posix-loopback".into(),
                kind: HostKind::Custom {
                    pty: vec![git_bash.clone(), "-c".into()],
                    agent: vec![git_bash, "-c".into()],
                    shell: Default::default(),
                    plain: false,
                },
            });
        }
        Settings { font_size: d_font(), ui_scale: 1.0, profiles, show_hidden: false, show_ignored: true, find_mode: d_palette_mode(), history_mode: None, palette_mode: d_palette_mode(), cursor_style: Default::default(), local_shell: Default::default(), mermaid: Default::default(), follow_cwd: true, theme: d_theme(), theme_dark: d_theme_dark(), theme_light: d_theme_light(), markdown_breaks: false, term_font: d_font_file(), icon_font: d_icon_font(), records: Default::default(), passwords: Default::default(), keys: Default::default(), confirm_unsaved: true, confirm_running: true, confirm_paste: true, right_click: d_right_click(), console_host: String::new(), renderer: String::new(), search: Default::default(), diff: Default::default(), hover_size: None, remote_python: d_pythons(), remote_shells: Default::default(), unix_shell: String::new(), guess_blocks: false, end_shells: Vec::new(), help_language: String::new(), lsp: Default::default(), restore_windows: d_restore() }
    }
}
