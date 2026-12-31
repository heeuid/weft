//! What weft has one of for the whole app, whatever window shows it:
//! settings, connections, sessions, caches, records (docs/architecture.md
//! 0.1). A window's own state is its `WindowView` (window.rs).

use crate::app::*;
use crate::host::{Conn, DataDir, Profile, RemoteShell};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::time::Instant;

pub struct AppModel {
    /// The files open in the editor, of every window (each window's tabs
    /// show them: docs/architecture.md 0.1.1).
    pub docs: Docs,
    pub ctx: egui::Context,
    pub data: DataDir,
    pub settings: Settings,
    pub conns: HashMap<String, Conn>,
    pub panes: HashMap<usize, Pane>,
    pub next_pane: usize,
    /// Requests to the agents waiting for their answer, by (host, id).
    pub pending: HashMap<(String, u64), Request>,
    /// Requests failed for want of an answer by their deadline (their late
    /// answer, if it comes, is logged).
    pub overdue: HashSet<(String, u64)>,
    /// The window (its number) the OS last gave the keyboard: app-wide
    /// notices are shown there (docs/architecture.md 0.4).
    pub focused_win: u64,
    /// The last search job numbered: unique across windows, so one
    /// window's stop never stops another's search on the same host.
    pub grep_jobs: u64,
    /// A tab dragged off its bar: its window (number) and the pointer on
    /// the screen, for the other windows to show where it would land.
    pub tab_drag: Option<(u64, egui::Pos2)>,
    pub dir_cache: HashMap<(String, String), DirListing>,
    pub inflight: HashSet<(String, String)>,
    /// The editor's language servers (crate::lsp_app).
    pub lsp: crate::lsp_app::LspServers,
    pub sys: HashMap<String, Value>,
    pub sys_at: HashMap<String, Instant>,
    pub history: HashMap<String, Vec<String>>,
    /// Agent authentication prompt: (host, password being typed).
    pub auth_prompt: Option<(String, String)>,
    /// File filter: name lists per (host, root), and the last result.
    pub find_index: HashMap<(String, String), FindIndex>,
    pub find_inflight: HashSet<(String, String)>,
    /// Memos on disk, read at most once a second.
    pub memo_cache: Option<(Instant, Vec<MemoInfo>)>,
    /// Keys in force per command (see rebuild_keys).
    pub keymap: Vec<(crate::ui_panels::Cmd, Vec<crate::keys::Shortcut>)>,
    /// The keys a terminal's program gets (each command's, see rebuild_keys)
    /// instead of weft: who gets it, by key.
    pub key_pass: Vec<(KeyPass, Vec<crate::keys::Shortcut>)>,
    /// Who gets each command's key in a terminal, when not weft.
    pub key_passes: Vec<(crate::ui_panels::Cmd, crate::keys::Shortcut, KeyPass)>,
    /// Hints said this run (Action::Hint).
    pub hinted: HashSet<&'static str>,
    /// The pane whose ask was refused last, and when.
    pub clip_refused: Option<(usize, Instant)>,
    /// When the oldest unsaved memo change was made (see autosave_memos).
    pub memo_edited: Option<Instant>,
    /// File transfers, running and finished (until cleared).
    pub transfers: Vec<crate::transfer::Transfer>,
    pub next_transfer: u64,
    /// When this weft started, and whether a newer one has appeared since
    /// (see restart.rs).
    pub started_at: std::time::SystemTime,
    pub update_ready: bool,
    pub update_checked: Instant,
    /// The Settings window.
    pub settings_window: Option<crate::settings_ui::SettingsWindow>,
    /// settings.json as found when it was not valid: not written over
    /// until it is fixed (it was overwritten with the defaults).
    pub settings_bad: Option<String>,
    /// settings.json as weft last read or wrote it (its text, its settings
    /// as weft reads them, when it was changed and its size), and when
    /// weft last looked at it (store.rs).
    pub prefs_written: String,
    pub prefs_seen: Option<serde_json::Map<String, serde_json::Value>>,
    pub prefs_stamp: Option<(std::time::SystemTime, u64)>,
    pub prefs_checked: Instant,
    /// This window's place in state.json as weft last wrote it.
    pub state_written: String,
    /// The window this weft is (instances.rs): its name, its lock held
    /// while weft runs, the windows to open besides (main starts them),
    /// and the process a restart started to take it over (kept for it as
    /// weft closes).
    pub window_id: String,
    pub window_lock: Option<std::fs::File>,
    pub windows_to_open: Vec<String>,
    pub handing_over: Option<u32>,
    /// The window asked for (--window) was taken by another weft.
    pub window_missed: bool,
    /// settings.json read empty or not valid once: believed when it reads
    /// the same a second later (an editor may be saving it).
    pub prefs_unsure: Option<(String, Instant)>,
    /// The last failure to save settings.json, said once.
    pub prefs_failed: Option<String>,
    /// When each setting weft changed and has not saved yet was changed
    /// (store.rs: the later of it and the file's change wins).
    pub changed_here: HashMap<String, std::time::SystemTime>,
    /// Profiles made in Connect that have not connected yet: used, not
    /// kept in settings (nor their tabs in the session) until they do.
    pub trial_profiles: Vec<Profile>,
    /// The shells tried on each host in this run (its terminal ended before
    /// the shell started), so a failure goes on to one not tried yet.
    pub shells_tried: HashMap<String, Vec<RemoteShell>>,
    /// The console host this weft's terminals run on (pty::choose_console_host).
    pub console_host: crate::pty::ConsoleHost,
    /// Where a newer weft would appear, when not where `restart` looks by
    /// itself (tests: the environment is one for the whole process).
    pub newer_weft_at: Option<std::path::PathBuf>,
    /// ssh's questions about a host key it has not seen, from the askpass
    /// of a connection weft gave a password to: asked here, one at a time.
    pub host_keys: Vec<weft_core::secret::HostKeyQuestion>,
    /// Git work trees of the folders shown (crate::gitui).
    pub git: crate::gitui::GitData,
    /// This window takes them (a process has one window; tests make many,
    /// and only the one asked of takes them there).
    pub answers_host_keys: bool,
    pub quit_confirmed: bool,
    /// Files on this PC to hand to the system's drag (they left the
    /// window): main starts it, having the window.
    pub drag_out: Option<Vec<std::path::PathBuf>>,
    /// Remote files being fetched to this PC to be dragged out.
    pub drag_fetch: Option<crate::dragout::Fetch>,
    /// Fetched ones, ready to be dragged out again at once: (host, the
    /// paths there, the copies here, when).
    pub drag_ready: Option<crate::dragout::Copies>,
    /// The system's drag can be started from this window (not under
    /// Wayland): else a row leaving the window stays weft's own drag.
    pub drag_out_ok: bool,
    /// What is being dragged out: its host and paths there.
    pub drag_src: Option<(String, Vec<String>)>,
    /// The files last handed to the system's drag, and where they are
    /// from: dropped back on weft itself, the originals are copied (as
    /// weft's own drag would have), not the copies fetched here.
    pub dragged_out: Option<crate::dragout::Copies>,
    /// The system's drag took the button's release: egui is told it.
    pub release_pointer: bool,
    /// ssh passwords for this session only; never written to disk or logs.
    pub secrets: crate::secret::Vault,
    pub auth_prompted: HashSet<String>,
    pub ssh_hosts: Vec<String>,
    pub agent_retried: HashSet<String>,
    /// Hosts it was said of that they do not hold a terminal, and why.
    pub held_not_said: HashSet<(String, String)>,
    /// Closed here while their hosts were opening them: ended once open.
    pub held_closing: HashMap<u64, String>,
    /// Hosts whose held terminals wait for them.
    pub held_retry: HashMap<String, crate::held::Retry>,
    /// The shells each host holds, as last asked, or why none can be.
    pub held_there: HashMap<String, Result<Vec<crate::held::HeldThere>, String>>,
    pub last_save: Instant,
    /// Records for the History panel, loaded when it is first shown.
    pub records: Option<Vec<crate::records::Record>>,
    /// The records settings window is open (with sizes measured on opening).
    pub records_window: Option<Vec<(crate::records::Item, u64)>>,
    /// What was said in toasts, in any window.
    pub notices: crate::notices::Notices,
    /// "Graphics backend…": the choice being made ("auto", "wgpu", "opengl").
    pub graphics_window: Option<String>,
    /// What draws, as weft started: the backend, GPU and driver.
    pub graphics: String,
    /// "Python on remote hosts…": the list being edited, a line each.
    pub python_window: Option<String>,
    /// "Shells…": what weft has in each shell, and the ones to use.
    pub shells_window: Option<ShellsWindow>,
    /// What was said about a host's shell in this run ("host\nshell"): once.
    pub shell_notes: HashSet<String>,
    /// Hosts whose chosen shell did not start in this run: their login
    /// shell is used until another is chosen.
    pub shell_choice_off: HashSet<String>,
    pub last_prune: Option<Instant>,
    pub next_win: u64,
    /// weft's icon, for its other windows (main.rs sets it).
    pub window_icon: Option<std::sync::Arc<egui::IconData>>,
    /// The window weft's own dialogs show in (`weft_dialogs_here`).
    pub dialogs_in: Option<u64>,
}

/// A document's number in `Docs`.
pub type DocId = u64;

/// The files open in the editor, by number.
#[derive(Default)]
pub struct Docs {
    by_id: std::collections::BTreeMap<DocId, Document>,
    next: DocId,
}

impl Docs {
    pub fn add(&mut self, d: Document) -> DocId {
        self.next += 1;
        self.by_id.insert(self.next, d);
        self.next
    }

    /// The file `path` of `host` (`same` telling its path), not a scratch.
    pub fn find(&self, host: &str, same: impl Fn(&str) -> bool) -> Option<DocId> {
        self.by_id.iter().find(|(_, d)| !d.scratch && d.host == host && same(&d.path)).map(|(id, _)| *id)
    }

    pub fn remove(&mut self, id: DocId) -> Option<Document> {
        self.by_id.remove(&id)
    }

    pub fn retain(&mut self, mut keep: impl FnMut(DocId) -> bool) {
        self.by_id.retain(|id, _| keep(*id));
    }

    pub fn iter(&self) -> impl Iterator<Item = (DocId, &Document)> {
        self.by_id.iter().map(|(id, d)| (*id, d))
    }

    pub fn iter_mut(&mut self) -> impl Iterator<Item = (DocId, &mut Document)> {
        self.by_id.iter_mut().map(|(id, d)| (*id, d))
    }
}

impl std::ops::Index<DocId> for Docs {
    type Output = Document;
    fn index(&self, id: DocId) -> &Document {
        &self.by_id[&id]
    }
}

impl std::ops::IndexMut<DocId> for Docs {
    fn index_mut(&mut self, id: DocId) -> &mut Document {
        self.by_id.get_mut(&id).expect("a document of a tab")
    }
}

/// Where a request came from: the window (its number) that made it, its
/// answer handled there (docs/architecture.md 0.3).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Origin {
    pub win: u64,
}

/// A request to an agent waiting for its answer: who asked, and for what.
pub struct Request {
    pub origin: Origin,
    pub what: Pending,
    /// When it was sent: its deadline counts from here (Pending::deadline).
    pub sent: Instant,
}
