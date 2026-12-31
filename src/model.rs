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
    /// The hosts' folders, as last listed.
    pub files: FilesData,
    /// The editor's language servers (crate::lsp_app).
    pub lsp: crate::lsp_app::LspServers,
    pub sys: HashMap<String, Value>,
    pub sys_at: HashMap<String, Instant>,
    pub history: HashMap<String, Vec<String>>,
    /// What ssh asks: passwords, host keys.
    pub auth: AuthData,
    /// Memos (app/memos.rs).
    pub memos: MemoData,
    /// The keys in force (see rebuild_keys).
    pub keys: KeyData,
    /// Hints said this run (Action::Hint).
    pub hinted: HashSet<&'static str>,
    /// The pane whose ask was refused last, and when.
    pub clip_refused: Option<(usize, Instant)>,
    /// File transfers, running and finished (until cleared).
    pub transfers: Vec<crate::transfer::Transfer>,
    pub next_transfer: u64,
    /// Has a newer weft appeared since this one started (restart.rs)?
    pub update: UpdateData,
    /// The Settings window.
    pub settings_window: Option<crate::settings_ui::SettingsWindow>,
    /// settings.json and state.json as weft last read or wrote them (store.rs).
    pub prefs: PrefsData,
    /// This weft among the others running (instances.rs).
    pub process: ProcessData,
    /// Profiles made in Connect that have not connected yet: used, not
    /// kept in settings (nor their tabs in the session) until they do.
    pub trial_profiles: Vec<Profile>,
    /// The shells of the hosts: tried, chosen, what was said of them.
    pub shells: ShellData,
    /// The console host this weft's terminals run on (pty::choose_console_host).
    pub console_host: crate::pty::ConsoleHost,
    /// Git work trees of the folders shown (crate::gitui).
    pub git: crate::gitui::GitData,
    pub quit_confirmed: bool,
    /// Files dragged out of the window and back (crate::dragout).
    pub drag: DragData,
    pub ssh_hosts: Vec<String>,
    pub agent_retried: HashSet<String>,
    /// Terminals held on their hosts (crate::held).
    pub held: HeldData,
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
    pub last_prune: Option<Instant>,
    pub next_win: u64,
    /// weft's icon, for its other windows (main.rs sets it).
    pub window_icon: Option<std::sync::Arc<egui::IconData>>,
    /// The window weft's own dialogs show in (`weft_dialogs_here`).
    pub dialogs_in: Option<u64>,
}

/// Terminals held on their hosts (crate::held).
#[derive(Default)]
pub struct HeldData {
    /// Hosts it was said of that they do not hold a terminal, and why.
    pub not_said: HashSet<(String, String)>,
    /// Closed here while their hosts were opening them: let go of once
    /// open, and ended or not.
    pub closing: HashMap<u64, (String, bool)>,
    /// Hosts whose held terminals wait for them.
    pub retry: HashMap<String, crate::held::Retry>,
    /// The shells each host holds, as last asked, or why none can be.
    pub there: HashMap<String, Result<Vec<crate::held::HeldThere>, String>>,
    /// weft closes once these are ended there.
    pub quitting: Option<crate::held::Quitting>,
    /// Hosts whose agent was waited for in vain: not again for each tab.
    pub slow: HashSet<String>,
    /// How long a new terminal waits for the agent (tests; else held.rs's).
    pub patience: Option<std::time::Duration>,
}

/// Files dragged out of the window and back (crate::dragout).
pub struct DragData {
    /// Files on this PC to hand to the system's drag (they left the
    /// window): main starts it, having the window.
    pub out: Option<Vec<std::path::PathBuf>>,
    /// Remote files being fetched to this PC to be dragged out.
    pub fetch: Option<crate::dragout::Fetch>,
    /// Fetched ones, ready to be dragged out again at once: (host, the
    /// paths there, the copies here, when).
    pub ready: Option<crate::dragout::Copies>,
    /// The system's drag can be started from this window (not under
    /// Wayland): else a row leaving the window stays weft's own drag.
    pub allowed: bool,
    /// What is being dragged out: its host and paths there.
    pub src: Option<(String, Vec<String>)>,
    /// The files last handed to the system's drag, and where they are
    /// from: dropped back on weft itself, the originals are copied (as
    /// weft's own drag would have), not the copies fetched here.
    pub handed: Option<crate::dragout::Copies>,
    /// The system's drag took the button's release: egui is told it.
    pub release_pointer: bool,
}

/// settings.json and state.json as weft last read or wrote them (store.rs).
pub struct PrefsData {
    /// settings.json as found when it was not valid: not written over
    /// until it is fixed (it was overwritten with the defaults).
    pub bad: Option<String>,
    /// settings.json as weft last read or wrote it (its text, its settings
    /// as weft reads them, when it was changed and its size), and when
    /// weft last looked at it (store.rs).
    pub written: String,
    pub seen: Option<serde_json::Map<String, serde_json::Value>>,
    pub stamp: Option<(std::time::SystemTime, u64)>,
    pub checked: Instant,
    /// This window's place in state.json as weft last wrote it.
    pub state_written: String,
    /// settings.json read empty or not valid once: believed when it reads
    /// the same a second later (an editor may be saving it).
    pub unsure: Option<(String, Instant)>,
    /// The last failure to save settings.json, said once.
    pub failed: Option<String>,
    /// When each setting weft changed and has not saved yet was changed
    /// (store.rs: the later of it and the file's change wins).
    pub changed_here: HashMap<String, std::time::SystemTime>,
    pub last_save: Instant,
}

/// This weft among the others running (instances.rs).
pub struct ProcessData {
    /// The window this weft is (instances.rs): its name, its lock held
    /// while weft runs, the windows to open besides (main starts them),
    /// and the process a restart started to take it over (kept for it as
    /// weft closes).
    pub window_id: String,
    pub lock: Option<std::fs::File>,
    pub windows_to_open: Vec<String>,
    pub handing_over: Option<u32>,
    /// The window asked for (--window) was taken by another weft.
    pub missed: bool,
}

/// Has a newer weft appeared since this one started (restart.rs)?
pub struct UpdateData {
    pub started_at: std::time::SystemTime,
    pub ready: bool,
    pub checked: Instant,
    /// Where a newer weft would appear, when not where `restart` looks by
    /// itself (tests: the environment is one for the whole process).
    pub newer_at: Option<std::path::PathBuf>,
}

/// The keys in force (see rebuild_keys).
#[derive(Default)]
pub struct KeyData {
    /// Each command's.
    pub map: Vec<(crate::ui_panels::Cmd, Vec<crate::keys::Shortcut>)>,
    /// The keys a terminal's program gets (each command's, see rebuild_keys)
    /// instead of weft: who gets it, by key.
    pub pass: Vec<(KeyPass, Vec<crate::keys::Shortcut>)>,
    /// Who gets each command's key in a terminal, when not weft.
    pub passes: Vec<(crate::ui_panels::Cmd, crate::keys::Shortcut, KeyPass)>,
}

/// What ssh asks: passwords, host keys.
pub struct AuthData {
    /// Agent authentication prompt: (host, password being typed).
    pub prompt: Option<(String, String)>,
    pub prompted: HashSet<String>,
    /// ssh passwords for this session only; never written to disk or logs.
    pub secrets: crate::secret::Vault,
    /// ssh's questions about a host key it has not seen, from the askpass
    /// of a connection weft gave a password to: asked here, one at a time.
    pub host_keys: Vec<weft_core::secret::HostKeyQuestion>,
    /// This window takes them (a process has one window; tests make many,
    /// and only the one asked of takes them there).
    pub answers_host_keys: bool,
}

/// The shells of the hosts: tried, chosen, what was said of them.
#[derive(Default)]
pub struct ShellData {
    /// The shells tried on each host in this run (its terminal ended before
    /// the shell started), so a failure goes on to one not tried yet.
    pub tried: HashMap<String, Vec<RemoteShell>>,
    /// "Shells…": what weft has in each shell, and the ones to use.
    pub window: Option<ShellsWindow>,
    /// What was said about a host's shell in this run ("host\nshell"): once.
    pub notes: HashSet<String>,
    /// Hosts whose chosen shell did not start in this run: their login
    /// shell is used until another is chosen.
    pub choice_off: HashSet<String>,
}

/// The hosts' folders, as last listed.
#[derive(Default)]
pub struct FilesData {
    /// What is in each (host, folder), and those being asked for.
    pub listed: HashMap<(String, String), DirListing>,
    pub listing: HashSet<(String, String)>,
    /// File filter: every name under each (host, root), and those being
    /// asked for.
    pub names: HashMap<(String, String), FindIndex>,
    pub naming: HashSet<(String, String)>,
}

/// Memos (app/memos.rs).
#[derive(Default)]
pub struct MemoData {
    /// Memos on disk, read at most once a second.
    pub cache: Option<(Instant, Vec<MemoInfo>)>,
    /// When the oldest unsaved memo change was made (see autosave_memos).
    pub edited: Option<Instant>,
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
