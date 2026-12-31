//! Application state and logic (no drawing here; see ui_term.rs / ui_panels.rs).

use crate::host::{self, RemoteShell, Conn, ConnStatus, DataDir, HostKind, Profile};
use crate::pty::Pty;
use crate::term::{BlockState, Term, TermEvent};
use egui::Rect;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use weft_core::agent::Op;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::time::{Duration, Instant};

mod completion;
mod docs;
mod events;
mod hosts;
mod layout;
mod memos;
mod pane;
mod replies;
mod session;
mod settings;
mod side;
mod terminals;
#[cfg(test)]
mod tests;

pub use completion::*;
pub use docs::*;
use events::*;
pub use hosts::*;
pub use layout::*;
pub use memos::*;
pub use pane::*;
pub use replies::*;
pub use session::*;
pub use settings::*;
pub use side::*;
pub use terminals::*;

#[derive(Clone, Copy, PartialEq)]
pub enum ToastKind {
    Info,
    Ok,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub at: Instant,
}

/// The font picker: which setting it edits and the fonts it offers.
pub struct FontMenu {
    /// Editing the icon font (else the terminal font).
    pub icons: bool,
    pub query: String,
    /// A font file path typed in.
    pub path: String,
    /// (name, path, in data/fonts) for each font file found.
    pub files: Vec<(String, String, bool)>,
    /// The font chosen by Up and Down (Enter takes it).
    pub sel: usize,
}

/// The keyboard shortcuts window: the search, and the command (by id)
/// waiting for a key to be pressed.
#[derive(Default)]
pub struct KeysWindow {
    pub query: String,
    pub capture: Option<&'static str>,
    /// Why the key pressed was not taken (it types).
    pub note: Option<String>,
    /// The command chosen by Up and Down (Enter: + for it).
    pub sel: usize,
    /// Show only the commands whose keys were changed / that share a key.
    pub changed_only: bool,
    pub clashes_only: bool,
}

/// The help window: which tab, and the search.
#[derive(Default)]
pub struct HelpState {
    pub features: bool,
    pub query: String,
    /// The command chosen by Up and Down (Enter runs it).
    pub sel: usize,
}

#[derive(Default)]
pub struct PaletteState {
    pub query: String,
    pub sel: usize,
    /// Just opened: the list starts at the top.
    pub fresh: bool,
}

impl PaletteState {
    pub fn new() -> PaletteState {
        PaletteState { fresh: true, ..Default::default() }
    }
}

pub struct ConnectState {
    pub target: String,
    pub split: bool,
    /// Optional ssh password; empty means keys / ssh-agent.
    pub password: String,
}

/// Before weft is gone its terminals are closed for real: a pseudo console
/// still being closed when the process ends leaves its console host
/// running for good (pty::finish_closing).
impl Drop for App {
    fn drop(&mut self) {
        self.model.panes.clear();
        let left = crate::pty::finish_closing(std::time::Duration::from_secs(3));
        if left > 0 {
            self.model.data.log(&format!("exit: {left} pseudo console(s) were still closing"));
        }
    }
}

/// Things UI code asks the app to do once drawing is finished.
pub enum Action {
    Send(usize, Vec<u8>),
    Run(usize, String),
    Paste(usize, String),
    Copy(String),
    /// Text typed in as pasted, never asked about (the composer's own).
    Type(usize, String),
    /// A word to the user (a toast).
    Note(String),
    /// A word said once a run (its name: already said).
    Hint(&'static str, String),
    OpenUrl(String),
    OpenFile(String, String, usize),
    /// A file's blame (host, path).
    Blame(String, String),
    OpenScratch(String, String),
    ListDir(String, String),
    SetRoot(String, String),
    Focus(usize),
    ToggleFold(usize, u64),
    ComposerOpen(usize, String),
    Complete(usize),
    NewTab(String, Option<String>),
    Split(bool),
    ClosePane(usize),
    Restart(usize),
    Grep,
    GrepStop,
    Procs,
    Kill(i64, &'static str),
    Save(usize),
    NewMemo,
    Reconnect(String),
    ToggleZoom,
    /// "Serial console…" on this pane's host.
    SerialHere(String),
    /// The serial log viewer, on this serial tab's log.
    SerialLog(String),
    /// A command run (as from the palette).
    Command(crate::ui_panels::Cmd),
}

/// weft: what it has one of (`model`) and its windows (`win`, the one
/// drawn or handled now, and `others`).
pub struct App {
    /// What there is one of for the whole app (docs/architecture.md 0.1).
    pub model: crate::model::AppModel,
    /// weft's other windows, waiting for their turn (window.rs).
    pub others: Vec<crate::window::WindowView>,
    /// The window being drawn or handled now (window.rs); the others
    /// wait in `others`.
    pub win: crate::window::WindowView,
}

pub fn join(dir: &str, name: &str) -> String {
    if dir.ends_with('/') {
        format!("{dir}{name}")
    } else {
        format!("{dir}/{name}")
    }
}

pub fn parent(path: &str) -> String {
    let t = path.trim_end_matches('/');
    match t.rfind('/') {
        Some(0) => "/".into(),
        Some(i) => {
            let p = &t[..i];
            if p.ends_with(':') {
                format!("{p}/")
            } else {
                p.to_string()
            }
        }
        None => path.to_string(),
    }
}

impl App {
    /// weft started as a window it is told (a restart's, or one main opens
    /// to bring it back).
    pub fn new_window(ctx: egui::Context, wanted: Option<String>, reopen: bool) -> App {
        App::new_in_window(ctx, DataDir::locate(), wanted.as_deref(), reopen)
    }

    /// weft on this data folder (settings, memos, logs).
    #[cfg(test)]
    pub fn new_in(ctx: egui::Context, data: DataDir) -> App {
        App::new_in_window(ctx, data, None, false)
    }

    pub fn new_in_window(ctx: egui::Context, data: DataDir, wanted: Option<&str>, reopen: bool) -> App {
        // settings.json (what a person sets) and state.json (what weft
        // keeps on its own, a place per window); see store.rs, instances.rs.
        let mut loaded = crate::store::load(&data, wanted, reopen);
        let data_prefs = data.path("settings.json");
        let settings_bad = loaded.bad.clone();
        let mut settings: Settings = loaded.settings.clone();
        let window_state = loaded.state.clone();
        // D2Coding became the default after JetBrains Mono. Settings still on
        // the old default for both fonts were never changed by hand: move them on.
        if settings.term_font == "builtin:jetbrains-mono" && settings.icon_font == "builtin:jetbrains-mono" {
            settings.term_font = crate::theme::DEFAULT_FONT.into();
        }
        crate::records::set_switches(&settings.records);
        crate::host::set_pythons(&settings.remote_python);
        // Before any terminal is opened.
        let console_host = crate::pty::choose_console_host(&settings.console_host);
        let settings_passwords = settings.passwords;
        data.log(&format!("start: {}, data dir {}", crate::version::line(), data.root.display()));
        data.log(&format!("console host: {}", crate::pty::choose_console_host("").what));
        let searched = settings.search;
        {
            // A host key question wakes the window to show it.
            let c = ctx.clone();
            weft_core::secret::on_host_key_question(move || c.request_repaint());
        }
        let mut app = App {
            model: crate::model::AppModel {
                docs: Default::default(),
                ctx,
                data,
                settings,
                conns: HashMap::new(),
                panes: HashMap::new(),
                next_pane: 1,
                pending: HashMap::new(),
                overdue: HashSet::new(),
                focused_win: 0,
                grep_jobs: 0,
                tab_drag: None,
                files: Default::default(),
                lsp: Default::default(),
                sys: HashMap::new(),
                sys_at: HashMap::new(),
                history: HashMap::new(),
                ssh_hosts: host::ssh_config_hosts(),
                agent_retried: HashSet::new(),
                held: Default::default(),
                auth: crate::model::AuthData {
                    prompt: None,
                    prompted: HashSet::new(),
                    secrets: crate::secret::Vault::new(settings_passwords),
                    host_keys: Vec::new(),
                    answers_host_keys: !cfg!(test),
                },
                transfers: Vec::new(),
                next_transfer: 0,
                update: crate::model::UpdateData {
                    started_at: std::time::SystemTime::now(),
                    ready: false,
                    checked: Instant::now(),
                    newer_at: None,
                },
                settings_window: None,
                prefs: crate::model::PrefsData {
                    bad: None,
                    written: loaded.prefs_text.clone(),
                    seen: loaded.prefs_seen.clone(),
                    stamp: std::fs::metadata(data_prefs.clone()).ok().and_then(|m| Some((m.modified().ok()?, m.len()))),
                    checked: Instant::now(),
                    state_written: String::new(),
                    unsure: None,
                    failed: None,
                    changed_here: HashMap::new(),
                    last_save: Instant::now(),
                },
                process: crate::model::ProcessData {
                    window_id: loaded.window.id.clone(),
                    lock: loaded.window.lock.take(),
                    windows_to_open: loaded.window.others.clone(),
                    handing_over: None,
                    missed: loaded.window.missed,
                },
                trial_profiles: Vec::new(),
                shells: Default::default(),
                console_host,
                git: Default::default(),
                quit_confirmed: false,
                drag: crate::model::DragData {
                    out: None,
                    fetch: None,
                    ready: None,
                    allowed: true,
                    src: None,
                    handed: None,
                    release_pointer: false,
                },
                records: None,
                records_window: None,
                notices: Default::default(),
                graphics_window: None,
                graphics: String::new(),
                python_window: None,
                last_prune: None,
                next_win: 0,
                window_icon: None,
                dialogs_in: None,
                memos: Default::default(),
                keys: Default::default(),
                hinted: HashSet::new(),
                clip_refused: None,
            },
            win: crate::window::WindowView::new(0, egui::ViewportId::ROOT, window_state, SideState::fresh(&searched)),
            others: Vec::new(),
        };
        app.win.side.follow = app.model.settings.follow_cwd;
        app.restore_tabs();
        // The other windows it had (state.json, kept with this one).
        if let Some(more) = loaded.window.state.as_ref().and_then(|s| s.get("more")).and_then(|m| m.as_array()) {
            app.restore_windows(more);
        }
        // Others were closed before it: shown, to be opened again.
        if loaded.window.closed {
            app.win.closed_windows = Some(Default::default());
        }
        // settings.json not valid: the defaults for now (the tabs come back
        // all the same, from state.json), the file kept as it is.
        if let Some((text, e)) = settings_bad {
            app.toast(format!("settings.json has an error ({e}): weft runs on the defaults and saves nothing to it until it is fixed (Settings… > Advanced)"), ToastKind::Error);
            app.model.prefs.bad = Some(text);
        }
        // weft ended on a panic last time (main's log_panics): said once.
        let crashed = app.model.data.path("crashed");
        if let Ok(what) = std::fs::read_to_string(&crashed) {
            if let Err(e) = std::fs::remove_file(&crashed) {
                app.model.data.log(&format!("{}: not removed: {e}", crashed.display()));
            }
            let what: String = what.lines().next().unwrap_or("").chars().take(200).collect();
            app.toast(format!("weft ended unexpectedly last time: {what} (its log in data/logs says where)"), ToastKind::Error);
        }
        // state.json was not JSON (instances::read): its windows and tabs
        // did not come back; said once, not only in the log.
        let state_bad = app.model.data.path("state-bad");
        if state_bad.exists() {
            if let Err(e) = std::fs::remove_file(&state_bad) {
                app.model.data.log(&format!("{}: not removed: {e}", state_bad.display()));
            }
            app.toast("state.json was damaged: the windows and tabs in it did not come back (it is kept in data as state.json.bad)", ToastKind::Error);
        }
        // From before state.json: weft's part moved out of settings.json.
        if loaded.to_move {
            app.move_state_out();
        }
        // A console host that was asked for and isn't there: said once.
        if let Some(problem) = app.model.console_host.problem.clone() {
            app.toast(problem, ToastKind::Error);
        }
        app
    }

    pub(crate) fn wake(&self) -> impl Fn() + Send + Clone + 'static {
        let ctx = self.model.ctx.clone();
        move || ctx.request_repaint()
    }

    /// Pick a theme; it also becomes the dark/light theme used by "system".
    pub fn pick_theme(&mut self, index: usize) {
        if let Some((_, id, _, light)) = crate::theme::themes().find(|t| t.0 == index) {
            self.model.settings.theme = id.to_string();
            if light {
                self.model.settings.theme_light = id.to_string();
            } else {
                self.model.settings.theme_dark = id.to_string();
            }
        }
    }

    /// Apply the keep times and size limits, on another thread.
    pub fn prune_records(&mut self) {
        let (root, rules, data) = (self.model.data.root.clone(), self.model.settings.records.clone(), self.model.data.clone());
        std::thread::spawn(move || {
            for line in crate::records::prune(&root, &rules) {
                data.log(&line);
            }
        });
    }

    /// The records settings changed: switches, limits and the settings file.
    pub fn records_changed(&mut self) {
        crate::records::set_switches(&self.model.settings.records);
        self.prune_records();
        self.save_settings();
    }

    /// Fonts you download go here (or anywhere: a path can be entered).
    pub fn fonts_dir(&self) -> std::path::PathBuf {
        self.model.data.path("fonts")
    }

    /// Load the fonts in the settings; a font that can't be read is reported
    /// and the built-in default is used in its place.
    pub fn apply_fonts(&mut self) {
        for p in crate::theme::install_fonts(&self.model.ctx, &self.model.settings.term_font, &self.model.settings.icon_font) {
            self.toast(format!("font: {p} — using the built-in font"), ToastKind::Error);
        }
    }

    pub fn open_font_menu(&mut self) {
        let _ = std::fs::create_dir_all(self.fonts_dir());
        let files = crate::theme::font_files(&self.fonts_dir());
        self.win.font_menu = Some(FontMenu { icons: false, query: String::new(), path: String::new(), files, sel: 0 });
    }

    /// Choose a font for the terminal (or for icons): applied and saved now.
    pub fn set_font(&mut self, icons: bool, spec: String) {
        if icons {
            self.model.settings.icon_font = spec;
        } else {
            self.model.settings.term_font = spec;
        }
        self.apply_fonts();
        self.save_settings();
    }

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        let text = text.into();
        self.model.data.log(&format!("toast: {text}"));
        self.model.notices.add(&text, kind, crate::records::now());
        self.win.toasts.push(Toast { text, kind, at: Instant::now() });
        if self.win.toasts.len() > 5 {
            let i = self.win.toasts.iter().position(|t| t.kind != ToastKind::Error).unwrap_or(0);
            self.win.toasts.remove(i);
        }
    }

    /// A window's part of a frame (App's window), before it is drawn: its
    /// host's load, its file looked at on disk, its toasts let go
    /// (docs/architecture.md 0.5).
    pub fn window_tick(&mut self) {
        if self.model.ctx.input(|i| i.focused) {
            self.model.focused_win = self.win.win_no;
        }
        // Periodic remote system stats for the active host.
        let host = self.active_host();
        let ready = self.model.conns.get(&host).map(|c| c.status == ConnStatus::Ready && !c.profile.is_local()).unwrap_or(false);
        if ready && self.model.sys_at.get(&host).map(|t| t.elapsed() > Duration::from_secs(5)).unwrap_or(true) {
            self.model.sys_at.insert(host.clone(), Instant::now());
            let cwd = self.active_pane().and_then(|p| p.term.cwd.clone()).unwrap_or_else(|| "~".into());
            self.request(&host, Op::Sys { path: cwd }, Pending::Sys);
        }
        self.check_editor_on_disk();
        // Long enough to read (4 s, more for a longer one); an error stays
        // until clicked, as VS Code's.
        self.win.toasts.retain(|t| t.kind == ToastKind::Error || t.at.elapsed() < Duration::from_secs((4 + t.text.len() / 30).min(12) as u64));
    }

    /// An app-wide notice (a host's password refused, settings.json
    /// unreadable): shown in the window last focused (docs/architecture.md
    /// 0.4).
    pub fn notify(&mut self, text: impl Into<String>, kind: ToastKind) {
        let text = text.into();
        let no = self.model.focused_win;
        if self.has_window(no) {
            self.in_window(no, |a| a.toast(text, kind));
        } else {
            self.toast(text, kind);
        }
    }

    /// A terminal's notice: in the window it is in (none: as an app-wide
    /// one).
    pub fn pane_toast(&mut self, pane: usize, text: impl Into<String>, kind: ToastKind) {
        let text = text.into();
        match self.window_of_pane(pane) {
            Some(no) => {
                self.in_window(no, |a| a.toast(text, kind));
            }
            None => self.notify(text, kind),
        }
    }

    pub fn apply_actions(&mut self) {
        let actions = std::mem::take(&mut self.win.actions);
        for a in actions {
            match a {
                Action::Send(id, b) => {
                    // (What is put at a prompt is seen there.)
                    if self.model.panes.contains_key(&id) {
                        self.show_region(Region::Terms);
                    }
                    if let Some(p) = self.model.panes.get_mut(&id) {
                        p.send(&b);
                    }
                }
                Action::Run(id, cmd) => self.run_in_pane(id, &cmd),
                Action::Paste(id, t) => self.paste_or_ask(id, t),
                Action::Type(id, t) => self.paste_into(id, &t),
                Action::Copy(t) => {
                    let n = t.chars().count();
                    self.model.ctx.copy_text(t);
                    self.toast(format!("copied {n} chars"), ToastKind::Ok);
                }
                Action::Note(t) => self.toast(t, ToastKind::Info),
                Action::Hint(name, t) => {
                    if self.model.hinted.insert(name) {
                        self.toast(t, ToastKind::Info);
                    }
                }
                Action::OpenUrl(u) => self.model.ctx.open_url(egui::OpenUrl::new_tab(u)),
                Action::OpenFile(h, p, l) => self.open_file(&h, &p, l),
                Action::Blame(h, p) => self.open_blame(&h, &p),
                Action::OpenScratch(t, s) => self.open_scratch(&t, s),
                Action::ListDir(h, p) => self.list_dir(&h, &p),
                Action::SetRoot(h, p) => {
                    self.show_region(Region::Side);
                    self.win.side.tab = SideTab::Files;
                    self.set_root(&h, &p);
                }
                Action::Focus(id) => {
                    self.focus_pane(id);
                    self.win.focus_term = true;
                }
                Action::ToggleFold(id, bid) => {
                    if let Some(p) = self.model.panes.get_mut(&id) {
                        let before = crate::ui_term::visual_rows(&p.term).len();
                        if let Some(b) = p.term.blocks.iter_mut().find(|b| b.id == bid) {
                            b.folded = !b.folded;
                        }
                        // Scrolled back, what is above the fold stays where
                        // it is: the view is counted from the end, which the
                        // fold has just moved (the command clicked on slid
                        // away from under the pointer, or off the screen).
                        if p.scroll > 0 {
                            let after = crate::ui_term::visual_rows(&p.term).len();
                            p.scroll = (p.scroll + after).saturating_sub(before);
                        }
                    }
                }
                Action::ComposerOpen(id, text) => {
                    if let Some(p) = self.model.panes.get_mut(&id) {
                        p.composer = Some(Composer::new(text));
                    }
                }
                Action::Complete(id) => self.start_completion(id),
                Action::NewTab(h, cwd) => self.new_tab(&h, cwd),
                Action::Split(v) => self.split(v),
                Action::ToggleZoom => self.toggle_zoom(),
                Action::SerialHere(host) => self.open_serial_dialog_on(Some(&host)),
                Action::SerialLog(host) => self.open_serial_log(Some(&host)),
                Action::Command(c) => self.run_cmd(c),
                Action::ClosePane(id) => self.ask_close_panes(vec![id]),
                Action::Restart(id) => {
                    if let Some(mut p) = self.model.panes.remove(&id) {
                        p.initial_cwd = p.term.cwd.clone().or(p.initial_cwd.clone());
                        // The old one let go first: a serial port opens once
                        // at a time (Windows refused it, its own tab still
                        // holding it).
                        // A port of this PC still held: its reader and
                        // writer let it go within a tenth of a second.
                        let held_port = p.pty.as_ref().is_some_and(|t| t.is_port());
                        drop(p.pty.take());
                        if held_port {
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                        self.start_pty(&mut p);
                        self.model.panes.insert(id, p);
                    }
                }
                Action::Grep => {
                    let Some((host, root)) = self.win.side.root.clone() else { continue };
                    self.win.side.grep_key = self.grep_key_now();
                    self.win.side.grep_due = None;
                    // The one going on stopped, its answer passed over (a new
                    // number): another is asked for, or none.
                    self.grep_stop();
                    self.win.side.grep_job = self.next_grep_job();
                    self.win.side.grep_on = None;
                    self.win.side.grep_busy = false;
                    self.win.side.grep = None;
                    self.win.side.grep_err = None;
                    // (Spaces alone in fuzzy: nothing to look for, as none; it
                    // read every line and kept none.)
                    let mode = self.win.side.grep_mode;
                    if crate::find::blank(mode, &self.win.side.grep_q) {
                        continue;
                    }
                    // The host's grep is asked for the lines that may match;
                    // the matcher decides (crate::find), as everywhere.
                    let m = match crate::find::Matcher::build(mode, &self.win.side.grep_q, crate::find::Target::Line, Some(!self.win.side.grep_icase)) {
                        Ok(m) => m,
                        Err(e) => {
                            // Said under the field, as typed (a regex half
                            // written is no failure to toast).
                            self.win.side.grep_err = Some(e);
                            continue;
                        }
                    };
                    self.win.side.grep_on = Some((host.clone(), Instant::now()));
                    self.win.side.grep_busy = true;
                    let (pattern, regex, icase) = m.grep();
                    // Glob and fuzzy: a remote grep returns more lines, and
                    // whole ones, for weft to decide (this PC's decides itself:
                    // "match").
                    let wide = m.exact_on_grep();
                    let req = Op::Grep {
                        job: self.win.side.grep_job,
                        pattern,
                        path: root.clone(),
                        icase,
                        regex,
                        hidden: self.win.side.grep_hidden,
                        ignored: self.win.side.grep_ignored,
                        limit: GREP_SHOWN,
                        scan: if wide { GREP_SCAN } else { GREP_SHOWN },
                        line_max: if wide { 4000 } else { 400 },
                        matching: weft_core::agent::GrepMatch { mode, query: self.win.side.grep_q.clone(), case: !self.win.side.grep_icase },
                    };
                    self.win.side.grep_matcher = Some(std::sync::Arc::new(m));
                    self.request(&host, req, Pending::Grep(self.win.side.grep_job));
                }
                Action::GrepStop => self.grep_stop(),
                Action::Procs => {
                    let host = self.active_host();
                    self.win.side.procs_host = host.clone();
                    self.win.side.procs_at = Some(Instant::now());
                    self.request(&host, Op::Procs, Pending::Procs);
                }
                Action::Kill(pid, sig) => {
                    let host = self.win.side.procs_host.clone();
                    self.request(&host, Op::Kill { pid, sig }, Pending::Kill);
                }
                Action::Save(i) => self.save_file(i, false),
                Action::NewMemo => self.new_memo(),
                Action::Reconnect(h) => self.reconnect(&h),
            }
        }
    }
}

