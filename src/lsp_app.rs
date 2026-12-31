//! Language servers in the editor (weft_core::lsp): one per host, language
//! and project folder, started as a file of its language is shown, told
//! its text as it changes, asked for hover, definitions and references;
//! what it finds wrong is drawn under the text. On this PC a server is a
//! process of weft's; on a remote host the agent runs it.

use crate::app::{App, Pending, SideTab, ToastKind};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use weft_core::lsp::{self, Encoding, Event, Incoming, Language, Lines, LocalServer, Session, Severity};

/// `settings.lsp`: on or off, and per language (for all hosts, or one) the
/// server's program, arguments and settings, over weft's own table.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct LspSettings {
    pub enabled: bool,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub langs: BTreeMap<String, LspConf>,
    /// Host name -> language -> what differs on that host.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub hosts: BTreeMap<String, BTreeMap<String, LspConf>>,
}

impl Default for LspSettings {
    fn default() -> Self {
        LspSettings { enabled: true, langs: BTreeMap::new(), hosts: BTreeMap::new() }
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
#[serde(default)]
pub struct LspConf {
    /// None: as the level above says (on, for a language).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// A program's name or path; empty: weft's servers for the language,
    /// the first one found.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub command: String,
    /// None: the arguments weft knows for the program.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<Vec<String>>,
    /// What the server gets when it asks for its settings (as its docs
    /// name them: {"rust-analyzer": {...}}); "initializationOptions" in it
    /// goes with the first request.
    #[serde(skip_serializing_if = "Value::is_null")]
    pub settings: Value,
}

impl LspConf {
    pub fn is_empty(&self) -> bool {
        *self == LspConf::default()
    }
}

/// A language's server on a host, as the settings make it.
#[derive(Clone, Debug, PartialEq)]
pub struct Resolved {
    pub enabled: bool,
    /// The programs tried in order, each with its arguments.
    pub cmds: Vec<Vec<String>>,
    pub settings: Value,
}

impl LspSettings {
    pub fn resolve(&self, host: &str, lang: &Language) -> Resolved {
        let none = LspConf::default();
        let all = self.langs.get(lang.id).unwrap_or(&none);
        let mine = self.hosts.get(host).and_then(|m| m.get(lang.id)).unwrap_or(&none);
        let enabled = self.enabled && mine.enabled.or(all.enabled).unwrap_or(true);
        let command = if mine.command.trim().is_empty() { all.command.trim() } else { mine.command.trim() };
        let args = mine.args.as_ref().or(all.args.as_ref());
        let settings = if mine.settings.is_null() { all.settings.clone() } else { mine.settings.clone() };
        let cmds = if command.is_empty() {
            lang.servers.iter().map(|(p, a)| std::iter::once(p.to_string()).chain(args.cloned().unwrap_or_else(|| a.iter().map(|s| s.to_string()).collect())).collect()).collect()
        } else {
            // A path to one of the known servers: its arguments go with it.
            let stem = command.rsplit(['/', '\\']).next().unwrap_or(command);
            let stem = stem.strip_suffix(".exe").or_else(|| stem.strip_suffix(".cmd")).unwrap_or(stem);
            let known = known_args(stem);
            vec![std::iter::once(command.to_string()).chain(args.cloned().unwrap_or(known)).collect()]
        };
        Resolved { enabled, cmds, settings }
    }
}

/// The arguments weft knows for a server's program (any language's).
fn known_args(program: &str) -> Vec<String> {
    lsp::LANGUAGES.iter().flat_map(|l| l.servers.iter()).find(|(p, _)| *p == program).map(|(_, a)| a.iter().map(|s| s.to_string()).collect()).unwrap_or_default()
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    Starting,
    Ready,
    Ended(String),
}

/// What a request of ours was for.
enum Want {
    Hover { host: String, path: String, at: usize },
    Definition,
    References { word: String },
    /// The Outline's: a file's symbols, for its text (its hash) as sent;
    /// asked while the server was busy (indexing: it may list too few).
    Symbols { host: String, path: String, hash: u64, busy: bool },
}

pub struct Server {
    pub sid: u64,
    pub host: String,
    pub lang: &'static Language,
    pub root: String,
    /// The program and its arguments, as started (empty until it is).
    pub command: Vec<String>,
    pub session: Session,
    local: Option<LocalServer>,
    pub state: State,
    /// What it said: its stderr, its log messages, what weft could not read.
    pub log: VecDeque<String>,
    /// Sent once it has answered initialize.
    outbox: Vec<Value>,
    /// What each request is for, and the window that asked (its number).
    wants: HashMap<i64, (Want, crate::model::Origin)>,
    started: Instant,
    /// What it is busy with ($/progress): token -> its words.
    pub progress: BTreeMap<String, String>,
    windows: bool,
    /// The agent it was started by (another after a reconnect has none).
    agent: Option<u64>,
    /// Since when no file of it is open.
    idle: Option<Instant>,
    slow_said: bool,
    /// The settings it was started with (a change of others leaves it be).
    conf: Resolved,
}

impl Server {
    fn say(&mut self, line: impl Into<String>) {
        if self.log.len() >= 2000 {
            self.log.pop_front();
        }
        self.log.push_back(line.into());
    }

    /// The server's name as shown: its own (from initialize), else its program's.
    pub fn name(&self) -> String {
        if !self.session.server.is_empty() {
            return self.session.server.clone();
        }
        let p = self.command.first().map(String::as_str).unwrap_or(self.lang.servers[0].0);
        p.rsplit(['/', '\\']).next().unwrap_or(p).to_string()
    }
}

/// A diagnostic as the editor draws it: its pieces (one per line, char
/// offsets in the text it came for), how bad, and its words.
#[derive(Clone, Debug, PartialEq)]
pub struct DiagMark {
    pub pieces: Vec<(usize, usize)>,
    pub line: u32,
    pub severity: Severity,
    pub message: String,
}

pub struct Hover {
    pub host: String,
    pub path: String,
    pub at: usize,
    pub text: String,
}

/// A request of the agent's for the LSP (Pending::Lsp).
pub enum Asked {
    Root { path: String, lang: &'static str },
    Start { sid: u64 },
    Lines { ask: u64 },
}

/// Lines' text by (path, line from 0).
type LineTexts = HashMap<(String, u32), String>;

/// References or definitions waiting for their lines' text from a host.
struct Listing {
    ask: u64,
    host: String,
    root: String,
    note: String,
    places: Vec<lsp::Place>,
    enc: Encoding,
    lines: LineTexts,
}

/// The pointer resting on a word of the editor's: since when, and
/// whether its hover was asked for.
struct Probe {
    /// The editor panel it is in (another, split, has its own pointer).
    panel: egui::Id,
    host: String,
    path: String,
    at: usize,
    word: (usize, usize),
    since: Instant,
    asked: bool,
    /// Its hover closed by Esc: not shown again till another word.
    dismissed: bool,
}

/// What the editor asks of its file's server.
pub enum LspDo {
    /// At a character, or the cursor.
    Definition(Option<usize>),
    References,
    /// The next problem after the cursor (true), or the one before.
    Problem(bool),
    /// Go back (true) or forward again (no server needed).
    Nav(bool),
    Restart(u64),
    Settings,
    /// The file's symbols, in the side panel's Outline.
    Outline,
}

/// The language servers and what they know, for every window (`model.lsp`).
#[derive(Default)]
pub struct LspServers {
    pub servers: Vec<Server>,
    next_sid: u64,
    /// The editor's files that are open in a server: (host, path) -> its
    /// server, the hash of the text it has, when last looked at.
    docs: HashMap<(String, String), (u64, u64, Instant)>,
    /// Files looked at already (started, attached, or no server for them):
    /// not again until the settings change or a server is restarted.
    tried: HashSet<(String, String)>,
    pub diags: HashMap<(String, String), Arc<Vec<DiagMark>>>,
    next_ask: u64,
    /// When the servers of a language in a folder (host, language, root)
    /// ended unasked lately: started again 4 times in 3 minutes at most.
    pub(crate) crashes: HashMap<(String, &'static str, String), Vec<Instant>>,
    /// The text each open file's server has: its problems follow the
    /// edits made since.
    sent: HashMap<(String, String), String>,
    /// Each host's agent (its pid) as last seen ready.
    agents: HashMap<String, u64>,
}

/// A window's view of the language servers: its hover, where its pointer
/// rests, where its cursor goes once a file is read, its listing
/// (`win.lsp`; docs/architecture.md 0.1.1).
#[derive(Default)]
pub struct LspView {
    pub hover: Option<Hover>,
    /// Where the pointer rests in the editor.
    probe: Option<Probe>,
    /// A place to put the cursor once its file is read.
    jump: Option<(String, String, u32, u32, Encoding)>,
    /// Where a definition was asked from (pushed on `back` once it is
    /// gone to); the places to go back to, and forward to again.
    from: Option<Spot>,
    pub back: Vec<Spot>,
    pub forward: Vec<Spot>,
    /// What is shown for a word, where: it stays while the pointer is on
    /// the word or over it (to read, scroll and copy it), a moment after.
    pub shown: Option<Shown>,
    /// Its edge being dragged: the sides that follow the pointer (1 or 0).
    pub sizing: Option<egui::Vec2>,
    /// Its top being dragged (it follows the pointer).
    pub moving: bool,
    listing: Option<Listing>,
    pub outline: Outline,
    /// Lines of this PC's files for a listing, read on a thread.
    local_lines: Option<std::sync::mpsc::Receiver<(u64, LineTexts)>>,
}

/// The side panel's Outline: the symbols listed last, what was asked,
/// how it is shown.
/// (The window's: two side panels on Outline show the same, its filter
/// and its chosen row.)
#[derive(Default)]
pub struct Outline {
    got: Option<Listed>,
    /// Asked of which server, the request's id, when, of which text (one
    /// ask at a time: the next once it is answered; the server or the
    /// text changed, or no answer in a minute, it is cancelled and asked
    /// again: a slow server is waited for).
    asking: Option<(u64, i64, Instant, u64)>,
    /// Asked again then (the server was too busy).
    retry: Option<Instant>,
    pub filter: String,
    /// The row chosen with the keys in the filter (Enter goes to it).
    pub sel: usize,
    /// The symbols folded, of each file: by their keys from the top (a
    /// name, and which of the same name among its siblings).
    pub folded: HashMap<(String, String), HashSet<Vec<String>>>,
    /// The symbol the cursor is in, by its names from the top; the row
    /// shown as it last moved (scrolled to as it changes).
    pub here: Vec<String>,
    pub followed: Option<Vec<usize>>,
    /// The line the editor's cursor is on, and what for (its file, the
    /// text's hash and length, the cursor): counted again only when one
    /// of them changes.
    line_at: Option<(LineFor, u32)>,
}

impl Outline {
    /// How long the symbols have been asked for (none asked: zero).
    pub fn waited(&self) -> Duration {
        self.asking.map_or(Duration::ZERO, |a| a.2.elapsed())
    }
}

/// What the editor's cursor line was counted for: its file (host, path),
/// the text's hash and length, the cursor.
type LineFor = (String, String, u64, usize, usize);

impl LspView {
    /// The Outline's symbols as listed last, as "A(b c) d" (for tests).
    #[cfg(test)]
    pub fn outline_tree(&self) -> Option<String> {
        fn names(l: &[lsp::Symbol]) -> String {
            l.iter().map(|s| if s.children.is_empty() { s.name.clone() } else { format!("{}({})", s.name, names(&s.children)) }).collect::<Vec<_>>().join(" ")
        }
        self.outline.got.as_ref().and_then(|g| g.symbols.as_ref().as_ref().ok().map(|l| names(l)))
    }

    /// By which server they were listed (for tests).
    #[cfg(test)]
    pub fn outline_by(&self) -> Option<u64> {
        self.outline.got.as_ref().map(|g| g.sid)
    }
}

/// A file's symbols as its server listed them: for which text (its hash),
/// their columns in which units; or what it said instead.
struct Listed {
    host: String,
    path: String,
    hash: u64,
    /// By which server; while it was busy.
    sid: u64,
    busy: bool,
    enc: Encoding,
    symbols: Arc<Result<Vec<lsp::Symbol>, String>>,
}

/// What the Outline shows: why there is nothing, its server being asked,
/// or the symbols of the editor's file (its tab) with the line its cursor
/// is on.
pub enum OutlineNow {
    Says(String),
    Asking(String),
    Symbols { idx: usize, name: String, symbols: Arc<Result<Vec<lsp::Symbol>, String>>, line: u32 },
}

/// The hover shown: fixed where it came, kept while the pointer is on its
/// word or over it, gone a moment after it is on neither (or with Esc);
/// moved (by its top), it stays there, no other word's shown meanwhile,
/// till Esc, a click off it or another file (and when not drawn: its
/// editor on a file with no server, or none).
pub struct Shown {
    panel: egui::Id,
    host: String,
    path: String,
    word: (usize, usize),
    anchor: egui::Pos2,
    /// Moved by its top: it stays where it was put.
    pub moved: bool,
    /// The pass it was drawn in last.
    drawn: u64,
    problems: Vec<(Severity, String)>,
    hover: Option<String>,
    /// Where it was drawn last (the pointer over it keeps it).
    pub rect: egui::Rect,
    /// When the pointer left both.
    left: Option<Instant>,
    /// The sides dragged while it is shown (1 or 0): those keep the size
    /// they were given (not back to what its text takes).
    sized: egui::Vec2,
    /// Its text laid out, colored, and what for (its text, the font's
    /// size, the theme, the grammars there or not): coloring it every
    /// frame it is drawn took long for a long one.
    laid: Option<(HoverKey, Vec<HoverPart>)>,
    /// Its own right-click menu open (Copy): it stays, as the pointer
    /// goes to the menu.
    menu: bool,
}

/// A place in a file, for Go back / Go forward: its line and column in
/// characters (kept as such: the file may be closed, or changed, by then).
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub host: String,
    pub path: String,
    pub line: u32,
    pub col: u32,
}

/// How many places Go back keeps (the oldest let go of).
const NAV_KEPT: usize = 50;

fn norm(path: &str, windows: bool) -> String {
    let p = path.replace('\\', "/");
    if windows { p.to_lowercase() } else { p }
}

/// A file the editor has that a server could take: its language.
fn eligible(f: &crate::app::Document) -> Option<(&'static Language, &'static str)> {
    // (A diff tab's document is a scratch.)
    if f.binary || f.scratch || f.loading || f.error.is_some() || f.bytes.is_some() {
        return None;
    }
    lsp::language_of(&f.path)
}

/// A Windows path with its drive letter as Windows writes it ("C:/…"):
/// the same file as the editor and Files name it.
fn drive_upper(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_lowercase() {
        format!("{}{}", (b[0] as char).to_ascii_uppercase(), &p[1..])
    } else {
        p.to_string()
    }
}

/// Problems kept on their text as it is edited, until the server says
/// anew: those after the edit moved with it, those in it cut to it.
fn follow_edit(diags: &mut [DiagMark], old: &str, new: &str) {
    let (ol, nl) = (old.chars().count(), new.chars().count());
    let pre = old.chars().zip(new.chars()).take_while(|(a, b)| a == b).count();
    let suf = old.chars().rev().zip(new.chars().rev()).take(ol.min(nl) - pre).take_while(|(a, b)| a == b).count();
    let (old_end, new_end) = (ol - suf, nl - suf);
    if pre == old_end && pre == new_end {
        return;
    }
    let map = |i: usize| if i <= pre { i } else if i >= old_end { i - old_end + new_end } else { i.min(new_end) };
    let breaks: Vec<usize> = new.chars().enumerate().filter(|c| c.1 == '\n').map(|c| c.0).collect();
    for d in diags {
        for p in &mut d.pieces {
            *p = (map(p.0), map(p.1));
        }
        if let Some(&(a, _)) = d.pieces.first() {
            d.line = breaks.partition_point(|&b| b < a) as u32;
        }
    }
}

impl App {
    pub(crate) fn host_windows(&self, host: &str) -> bool {
        if self.profile(host).is_local() {
            cfg!(windows)
        } else {
            self.model.conns.get(host).is_some_and(|c| c.info["platform"].as_str() == Some("win32"))
        }
    }

    fn server_mut(&mut self, sid: u64) -> Option<&mut Server> {
        self.model.lsp.servers.iter_mut().find(|s| s.sid == sid)
    }

    /// Every frame: what servers said, the editor's files given to them
    /// (opened, changed, closed), servers no file needs stopped.
    pub fn lsp_tick(&mut self) {
        // What local servers said.
        let mut events = Vec::new();
        for s in &self.model.lsp.servers {
            if let Some(l) = &s.local {
                events.extend(l.poll().into_iter().map(|e| (s.sid, e)));
            }
        }
        for (sid, e) in events {
            self.lsp_event(sid, e);
        }
        // A host's agent new (back after it went): its files with no
        // server looked at anew (a folder asked of the old one may never
        // have come).
        let agents: Vec<(String, u64)> = self.model.conns.iter().filter(|(_, c)| c.status == weft_core::host::ConnStatus::Ready).filter_map(|(h, c)| c.info["pid"].as_u64().map(|p| (h.clone(), p))).collect();
        for (host, pid) in agents {
            if self.model.lsp.agents.insert(host.clone(), pid).is_some_and(|old| old != pid) {
                let docs = &self.model.lsp.docs;
                self.model.lsp.tried.retain(|k| k.0 != host || docs.contains_key(k));
            }
        }
        // A remote server whose agent is gone (offline, or another since a
        // reconnect) is gone with it.
        let gone: Vec<(u64, String)> = self
            .model.lsp
            .servers
            .iter()
            .filter(|s| s.local.is_none() && s.agent.is_some() && !matches!(s.state, State::Ended(_)))
            .filter(|s| {
                let c = self.model.conns.get(&s.host);
                let failed = c.is_none_or(|c| matches!(c.status, weft_core::host::ConnStatus::Failed(_)));
                failed || (s.agent.is_some() && c.and_then(|c| c.info["pid"].as_u64()) != s.agent)
            })
            .map(|s| (s.sid, s.host.clone()))
            .collect();
        for (sid, host) in gone {
            // Started again once the host is back: its files looked at anew
            // (until then the editor says it waits for the host).
            self.lsp_ended(sid, format!("the connection to {host} ended"));
            self.model.lsp.servers.retain(|s| s.sid != sid);
            self.model.lsp.tried.retain(|k| k.0 != host);
        }
        if !self.model.settings.lsp.enabled {
            if !self.model.lsp.servers.is_empty() || !self.model.lsp.docs.is_empty() {
                let sids: Vec<u64> = self.model.lsp.servers.iter().map(|s| s.sid).collect();
                for sid in sids {
                    self.lsp_stop(sid);
                }
                self.model.lsp.servers.clear();
                self.model.lsp.docs.clear();
                self.model.lsp.diags.clear();
                self.model.lsp.sent.clear();
                self.model.lsp.crashes.clear();
                self.model.lsp.tried.clear();
            }
            return;
        }
        // The editor's files: opened in their server, their changes sent
        // (a quarter second apart at most), closed when their tab is.
        // (Every window's: a file open in any of them stays in its server.)
        let open: Vec<(String, String)> = self.all_files().filter(|f| eligible(f).is_some()).map(|f| (f.host.clone(), f.path.clone())).collect();
        self.lsp_sync_files();
        let closed: Vec<(String, String)> = self.model.lsp.docs.keys().filter(|k| !open.contains(k)).cloned().collect();
        self.lsp_close_docs(closed, &open);
        // A server no file needs for a minute is stopped; one that ended is
        // forgotten once nothing of it is shown (a file of its language
        // with no server shows why it ended).
        let used: HashSet<u64> = self.model.lsp.docs.values().map(|d| d.0).collect();
        let waiting: HashSet<(String, &'static str)> =
            self.all_files().filter(|f| !self.model.lsp.docs.contains_key(&(f.host.clone(), f.path.clone()))).filter_map(|f| eligible(f).map(|(l, _)| (f.host.clone(), l.id))).collect();
        self.lsp_idle(used, waiting);
        self.lsp_window_tick();
        for i in 0..self.others.len() {
            self.with_win(i, |a| a.lsp_window_tick());
        }
    }

    /// Every frame, for App's window: its listing's lines read from this
    /// PC's disk; a definition's file, now read: the cursor put on it.
    fn lsp_window_tick(&mut self) {
        if let Some(rx) = &self.win.lsp.local_lines {
            match rx.try_recv() {
                Ok((ask, got)) => {
                    self.win.lsp.local_lines = None;
                    if self.win.lsp.listing.as_ref().is_some_and(|l| l.ask == ask) {
                        let mut l = self.win.lsp.listing.take().unwrap();
                        l.lines.extend(got);
                        self.lsp_show_listing(l);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                Err(_) => self.win.lsp.local_lines = None,
            }
        }
        self.lsp_jump_here();
        // Its file closed meanwhile: no jump.
        if self.win.lsp.jump.as_ref().is_some_and(|j| !self.all_files().any(|f| f.host == j.0 && f.path == j.1)) {
            self.win.lsp.jump = None;
        }
    }

    /// The editor files of every window.
    fn all_files(&self) -> impl Iterator<Item = &crate::app::Document> {
        self.model.docs.iter().map(|(_, d)| d)
    }

    /// The editor's files (every window's): opened in their server, their
    /// changes sent (a quarter second apart at most).
    fn lsp_sync_files(&mut self) {
        let ids: Vec<crate::model::DocId> = self.model.docs.iter().map(|(id, _)| id).collect();
        for id in ids {
            let f = &self.model.docs[id];
            let Some((lang, lang_id)) = eligible(f) else { continue };
            let key = (f.host.clone(), f.path.clone());
            if let Some(&(sid, hash, at)) = self.model.lsp.docs.get(&key) {
                if at.elapsed() < Duration::from_millis(250) {
                    continue;
                }
                let now = crate::app::text_hash(&f.text);
                // (Over a slow link the text waits while a megabyte is still
                // to be written: the latest goes once it is.)
                let behind = self.model.conns.get(&key.0).is_some_and(|c| c.backlog() > 1 << 20);
                if now == hash || behind {
                    self.model.lsp.docs.insert(key, (sid, hash, Instant::now()));
                } else {
                    let text = f.text.clone();
                    self.lsp_give(key, sid, now, text);
                }
                continue;
            }
            if self.model.lsp.tried.contains(&key) {
                continue;
            }
            self.lsp_attach(&key.0, &key.1, lang, lang_id);
        }
    }

    /// Files no window has open any more: closed in their server.
    fn lsp_close_docs(&mut self, closed: Vec<(String, String)>, open: &[(String, String)]) {
        for key in closed {
            let (sid, _, _) = self.model.lsp.docs.remove(&key).unwrap();
            self.model.lsp.diags.remove(&key);
            self.model.lsp.sent.remove(&key);
            self.model.lsp.tried.remove(&key);
            if let Some(m) = self.server_mut(sid).and_then(|s| s.session.close(&key.1)) {
                self.lsp_post(sid, m);
            }
        }
        self.model.lsp.tried.retain(|k| open.contains(k));
    }

    /// Servers no file needs for a minute stopped; one slow to start said so.
    fn lsp_idle(&mut self, used: HashSet<u64>, waiting: HashSet<(String, &'static str)>) {
        let mut stop = Vec::new();
        for s in &mut self.model.lsp.servers {
            let shown = matches!(s.state, State::Ended(_)) && waiting.contains(&(s.host.clone(), s.lang.id));
            if shown || used.contains(&s.sid) || s.state == State::Starting && s.started.elapsed() < Duration::from_secs(60) {
                s.idle = None;
            } else if s.idle.get_or_insert_with(Instant::now).elapsed() > Duration::from_secs(60) {
                stop.push(s.sid);
            }
            if s.state == State::Starting && !s.slow_said && !s.command.is_empty() && s.started.elapsed() > Duration::from_secs(20) {
                s.slow_said = true;
                s.say("weft: no answer to initialize in 20 s. A server must speak LSP on its stdin/stdout: check its arguments (Settings > Language servers), and what it wrote above.");
            }
        }
        for sid in stop {
            self.lsp_stop(sid);
            self.model.lsp.servers.retain(|s| s.sid != sid);
        }
        if self.model.lsp.servers.iter().any(|s| s.state == State::Starting || s.idle.is_some()) {
            self.model.ctx.request_repaint_after(Duration::from_millis(500));
        }
    }

    /// The definition App's window jumped to, its file read: the cursor
    /// put on it.
    fn lsp_jump_here(&mut self) {
        let Some((host, path, line, col, enc)) = self.win.lsp.jump.clone() else { return };
        let Some(i) = self.win.editor.tabs.iter().position(|t| self.model.docs[t.doc].host == host && self.model.docs[t.doc].path == path) else { return };
        if self.model.docs[self.win.editor.tabs[i].doc].loading {
            return;
        }
        self.win.lsp.jump = None;
        let at = Lines::new(&self.tab_doc(i).unwrap().text).offset(line, col, enc);
        self.win.editor.tabs[i].goto = Some(line as usize + 1);
        self.win.editor.active = i;
        self.win.editor.select = Some((at, at));
    }

    /// A file into the server for its language and folder, started if
    /// none is there yet; on a remote host its folder is asked first.
    fn lsp_attach(&mut self, host: &str, path: &str, lang: &'static Language, lang_id: &str) {
        let key = (host.to_string(), path.to_string());
        if self.profile(host).is_local() {
            // (Programs are looked for on the login shell's PATH too: read
            // first, off this thread.)
            if !lsp::login_path_ready() {
                self.model.ctx.request_repaint_after(Duration::from_millis(100));
                return;
            }
            let sep = if path.contains('\\') { '\\' } else { '/' };
            let root = lsp::root_of(path, lang.roots, sep, |p| std::path::Path::new(p).exists());
            self.model.lsp.tried.insert(key);
            self.lsp_open_in(host, path, lang, lang_id, &root);
        } else {
            let ready = self.model.conns.get(host).is_some_and(|c| c.status == weft_core::host::ConnStatus::Ready);
            if !ready {
                return;
            }
            self.model.lsp.tried.insert(key);
            self.request(host, weft_core::agent::Op::LspRoot { path: path.into(), markers: lang.roots }, Pending::Lsp(Asked::Root { path: path.to_string(), lang: lang.id }));
            let _ = lang_id;
        }
    }

    fn lsp_open_in(&mut self, host: &str, path: &str, lang: &'static Language, lang_id: &str, root: &str) {
        // (Closed while its folder was asked for: nothing to start; asked
        // twice, its second answer: open already.)
        if !self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).any(|f| f.host == host && f.path == path) || self.model.lsp.docs.contains_key(&(host.to_string(), path.to_string())) {
            return;
        }
        let windows = self.host_windows(host);
        let found = self.model.lsp.servers.iter().find(|s| s.host == host && s.lang.id == lang.id && norm(&s.root, windows) == norm(root, windows)).map(|s| (s.sid, s.state.clone()));
        let sid = match found {
            Some((_, State::Ended(_))) => return,
            Some((sid, _)) => sid,
            None => match self.lsp_start(host, lang, root) {
                Some(sid) => sid,
                None => return,
            },
        };
        let Some(f) = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).find(|f| f.host == host && f.path == path) else { return };
        let (text, hash) = (f.text.clone(), crate::app::text_hash(&f.text));
        let Some(s) = self.server_mut(sid) else { return };
        let m = s.session.open(path, lang_id, &text);
        self.model.lsp.docs.insert((host.to_string(), path.to_string()), (sid, hash, Instant::now()));
        self.model.lsp.sent.insert((host.to_string(), path.to_string()), text);
        self.lsp_post(sid, m);
    }

    /// A server for a language in a folder: on this PC the first of its
    /// programs found, started; on a remote host asked of the agent. None:
    /// not to be (turned off). One not found is kept as ended, to say why.
    fn lsp_start(&mut self, host: &str, lang: &'static Language, root: &str) -> Option<u64> {
        let r = self.model.settings.lsp.resolve(host, lang);
        if !r.enabled {
            return None;
        }
        self.model.lsp.next_sid += 1;
        let sid = self.model.lsp.next_sid;
        let windows = self.host_windows(host);
        let mut s = Server {
            sid,
            host: host.to_string(),
            lang,
            root: root.to_string(),
            command: Vec::new(),
            session: Session::new(r.settings.clone()),
            local: None,
            state: State::Starting,
            log: VecDeque::new(),
            outbox: Vec::new(),
            wants: HashMap::new(),
            started: Instant::now(),
            progress: BTreeMap::new(),
            windows,
            agent: None,
            idle: None,
            slow_said: false,
            conf: r.clone(),
        };
        if self.profile(host).is_local() {
            let found = r.cmds.iter().find_map(|c| lsp::find_program(&c[0]).map(|p| (p, c[1..].to_vec())));
            match found {
                None => {
                    let names: Vec<&str> = r.cmds.iter().map(|c| c[0].as_str()).collect();
                    s.state = State::Ended(format!("not found: {} — to install: {}", names.join(", "), lang.install));
                }
                Some((prog, args)) => match LocalServer::start(&prog, &args, root, self.wake()) {
                    Ok(l) => {
                        s.command = std::iter::once(prog.display().to_string()).chain(args).collect();
                        s.say(format!("weft: started {} in {root}", s.command.join(" ")));
                        let (_, init) = s.session.initialize(root, std::process::id());
                        l.send(&init);
                        s.local = Some(l);
                    }
                    Err(e) => s.state = State::Ended(format!("could not start: {e}")),
                },
            }
        } else {
            // (Its agent from now: one gone before answering ends it too.)
            s.agent = self.model.conns.get(host).and_then(|c| c.info["pid"].as_u64());
            self.request(host, weft_core::agent::Op::LspStart { sid, root: root.to_string(), cmds: r.cmds.clone() }, Pending::Lsp(Asked::Start { sid }));
        }
        if let State::Ended(why) = &s.state {
            self.model.data.log(&format!("lsp {} [{host}] {root}: {why}", lang.id));
            let why = format!("weft: {why}");
            s.say(why);
        }
        self.model.lsp.servers.push(s);
        Some(sid)
    }

    /// A file's text, changed, given to its server (its problems moved
    /// with the edit until it says anew).
    fn lsp_give(&mut self, key: (String, String), sid: u64, hash: u64, text: String) {
        self.model.lsp.docs.insert(key.clone(), (sid, hash, Instant::now()));
        if let Some(old) = self.model.lsp.sent.insert(key.clone(), text.clone()) {
            if let Some(d) = self.model.lsp.diags.get_mut(&key) {
                follow_edit(Arc::make_mut(d).as_mut_slice(), &old, &text);
            }
        }
        if let Some(m) = self.server_mut(sid).and_then(|s| s.session.change(&key.1, &text)) {
            self.lsp_post(sid, m);
        }
    }

    /// The file's text given to its server now if changed since (a
    /// request's position is in the text as it is).
    fn lsp_sync(&mut self, idx: usize) {
        let Some(f) = self.tab_doc(idx) else { return };
        let key = (f.host.clone(), f.path.clone());
        let Some(&(sid, hash, _)) = self.model.lsp.docs.get(&key) else { return };
        let now = crate::app::text_hash(&f.text);
        if now != hash {
            let text = f.text.clone();
            self.lsp_give(key, sid, now, text);
        }
    }

    /// A message to a server: at once, or once it has answered initialize.
    fn lsp_post(&mut self, sid: u64, msg: Value) {
        let Some(s) = self.server_mut(sid) else { return };
        match s.state {
            State::Ready => self.lsp_send(sid, &msg),
            State::Starting => s.outbox.push(msg),
            State::Ended(_) => {}
        }
    }

    fn lsp_send(&mut self, sid: u64, msg: &Value) {
        let Some(s) = self.model.lsp.servers.iter().find(|s| s.sid == sid) else { return };
        if let Some(l) = &s.local {
            l.send(msg);
        } else if let Some(c) = self.model.conns.get_mut(&s.host) {
            c.request(weft_core::agent::Op::LspSend { sid, msg: msg.clone() });
        }
    }

    /// Asked to end: shutdown, exit, then its input closed (and ended if
    /// it does not go).
    fn lsp_stop(&mut self, sid: u64) {
        let Some(s) = self.server_mut(sid) else { return };
        let running = s.state == State::Ready;
        let (_, bye) = s.session.request("shutdown", Value::Null);
        if running {
            self.lsp_send(sid, &bye);
            self.lsp_send(sid, &Session::notify("exit", Value::Null));
        }
        let Some(s) = self.server_mut(sid) else { return };
        s.state = State::Ended("stopped".into());
        if s.local.take().is_none() {
            let host = s.host.clone();
            if self.model.conns.get(&host).is_some_and(|c| c.status == weft_core::host::ConnStatus::Ready) {
                self.model.conns.get_mut(&host).unwrap().request(weft_core::agent::Op::LspStop { sid });
            }
        }
        self.lsp_forget_docs(sid);
    }

    fn lsp_forget_docs(&mut self, sid: u64) {
        let keys: Vec<(String, String)> = self.model.lsp.docs.iter().filter(|(_, d)| d.0 == sid).map(|(k, _)| k.clone()).collect();
        for k in keys {
            self.model.lsp.docs.remove(&k);
            self.model.lsp.diags.remove(&k);
            self.model.lsp.sent.remove(&k);
        }
    }

    fn lsp_ended(&mut self, sid: u64, why: String) {
        let Some(s) = self.server_mut(sid) else { return };
        if matches!(s.state, State::Ended(_)) {
            return;
        }
        s.local = None;
        s.say(format!("weft: ended: {why}"));
        // Its last words say why, more often than its exit does.
        let last: Vec<String> = s.log.iter().rev().filter(|l| !l.starts_with("weft:")).take(3).cloned().collect();
        let mut why = why;
        if !last.is_empty() {
            why = format!("{why}: {}", last.into_iter().rev().collect::<Vec<_>>().join(" / "));
        }
        let said = format!("lsp {} [{}] {}: ended: {why}", s.lang.id, s.host, s.root);
        s.state = State::Ended(why);
        self.model.data.log(&said);
        self.lsp_forget_docs(sid);
    }

    /// Starts a server again (Settings, the editor's menu): its files are
    /// given to the new one.
    pub fn lsp_restart(&mut self, sid: u64) {
        self.lsp_stop(sid);
        let Some(s) = self.model.lsp.servers.iter().position(|s| s.sid == sid) else { return };
        let s = self.model.lsp.servers.remove(s);
        let host = s.host.clone();
        self.model.lsp.crashes.remove(&(host.clone(), s.lang.id, s.root.clone()));
        self.model.lsp.tried.retain(|k| k.0 != host);
    }

    /// A server that ended unasked: started again (its files given to the
    /// new one), unless it has ended 5 times in 3 minutes; then it stays
    /// ended, saying so, until restarted.
    fn lsp_crashed(&mut self, sid: u64) {
        let Some(s) = self.model.lsp.servers.iter_mut().find(|s| s.sid == sid) else { return };
        let times = self.model.lsp.crashes.entry((s.host.clone(), s.lang.id, s.root.clone())).or_default();
        times.retain(|t| t.elapsed() < Duration::from_secs(180));
        times.push(Instant::now());
        let n = times.len();
        let name = s.name();
        let State::Ended(why) = &mut s.state else { return };
        if n >= 5 {
            *why = format!("ended {n} times in 3 minutes, not started again (Restart to try again): {why}");
            return;
        }
        let line = format!("lsp [{}]: {name} ended ({why}); started again", s.host);
        let host = s.host.clone();
        self.model.data.log(&line);
        self.model.lsp.servers.retain(|s| s.sid != sid);
        self.model.lsp.tried.retain(|k| k.0 != host);
    }

    /// The settings changed: the servers whose settings they change started
    /// again as they say (the others go on); files with none looked at anew.
    pub fn lsp_settings_changed(&mut self) {
        let changed: Vec<(u64, String)> = self.model.lsp.servers.iter().filter(|s| self.model.settings.lsp.resolve(&s.host, s.lang) != s.conf).map(|s| (s.sid, s.host.clone())).collect();
        for (sid, host) in changed {
            self.lsp_stop(sid);
            self.model.lsp.servers.retain(|s| s.sid != sid);
            self.model.lsp.tried.retain(|k| k.0 != host);
            self.model.lsp.crashes.retain(|k, _| k.0 != host);
        }
        let docs = &self.model.lsp.docs;
        self.model.lsp.tried.retain(|k| docs.contains_key(k));
    }

    /// A file saved: its server told (some check only then: rust-analyzer's cargo check).
    pub fn lsp_saved(&mut self, host: &str, path: &str) {
        let Some(&(sid, _, _)) = self.model.lsp.docs.get(&(host.to_string(), path.to_string())) else { return };
        if let Some(m) = self.server_mut(sid).and_then(|s| s.session.saved(path)) {
            self.lsp_post(sid, m);
        }
    }

    /// What a remote host's agent says of a server (its "lsp" events).
    pub fn lsp_remote_event(&mut self, host: &str, r: Value) {
        let Some(sid) = r["sid"].as_u64() else { return };
        if !self.model.lsp.servers.iter().any(|s| s.sid == sid && s.host == host) {
            return;
        }
        let e = if let Some(m) = r.get("msg") {
            Event::Msg(m.clone())
        } else if let Some(l) = r["log"].as_str() {
            Event::Log(l.to_string())
        } else if let Some(b) = r["bad"].as_str() {
            Event::Bad(b.to_string())
        } else if let Some(e) = r["end"].as_str() {
            Event::End(e.to_string())
        } else {
            return;
        };
        self.lsp_event(sid, e);
    }

    fn lsp_event(&mut self, sid: u64, e: Event) {
        match e {
            Event::Log(l) => {
                if let Some(s) = self.server_mut(sid) {
                    s.say(l);
                }
            }
            Event::Bad(b) => {
                if let Some(s) = self.server_mut(sid) {
                    s.say(format!("weft: could not read: {b}"));
                }
            }
            Event::End(why) => {
                let unasked = self.model.lsp.servers.iter().any(|s| s.sid == sid && !matches!(s.state, State::Ended(_)));
                self.lsp_ended(sid, why);
                if unasked {
                    self.lsp_crashed(sid);
                }
            }
            Event::Msg(m) => self.lsp_message(sid, m),
        }
    }

    fn lsp_message(&mut self, sid: u64, m: Value) {
        let Some(s) = self.server_mut(sid) else { return };
        let root = s.root.clone();
        let Some(inc) = s.session.take(m) else { return };
        match inc {
            Incoming::Ask { id, method, params } => {
                let a = s.session.answer(id, &method, &params, &root);
                if method == "window/showMessageRequest" {
                    s.say(format!("asked: {}", params["message"].as_str().unwrap_or("")));
                }
                self.lsp_send(sid, &a);
            }
            Incoming::Note { method, params } => self.lsp_note(sid, &method, params),
            Incoming::Reply { id, method, result } => {
                if method == "initialize" {
                    match result {
                        Ok(_) => {
                            s.state = State::Ready;
                            let name = s.name();
                            s.say(format!("weft: ready: {name} ({}), columns in {:?}", s.session.server_said, s.session.encoding));
                            let settings = s.session.settings.clone();
                            let outbox = std::mem::take(&mut s.outbox);
                            self.lsp_send(sid, &Session::notify("initialized", json!({})));
                            if !settings.is_null() {
                                self.lsp_send(sid, &Session::notify("workspace/didChangeConfiguration", json!({"settings": settings})));
                            }
                            for m in outbox {
                                self.lsp_send(sid, &m);
                            }
                        }
                        Err(e) => {
                            self.lsp_stop(sid);
                            if let Some(s) = self.server_mut(sid) {
                                s.state = State::Ended(format!("it refused to start: {e}"));
                            }
                        }
                    }
                    return;
                }
                let windows = s.windows;
                let enc = s.session.encoding;
                let host = s.host.clone();
                let name = s.name();
                let Some((want, win)) = s.wants.remove(&id) else { return };
                // Answered in the window that asked (its hover, its jump,
                // its Search panel); none if it is gone.
                self.in_window(win.win, |a| a.lsp_answered(sid, host, name, windows, enc, want, result));
            }
        }
    }

    /// What a server answered, in the window that asked.
    #[allow(clippy::too_many_arguments)]
    fn lsp_answered(&mut self, sid: u64, host: String, name: String, windows: bool, enc: Encoding, want: Want, result: Result<Value, String>) {
        {
            {
                let r = match result {
                    Ok(r) => r,
                    Err(e) => {
                        if let Want::Symbols { host, path, hash, busy } = want {
                            // Too busy ("content modified"): asked again in a
                            // second; anything else said in the Outline, asked
                            // again once the text changes.
                            let o = &mut self.win.lsp.outline;
                            o.asking = None;
                            if e.is_empty() {
                                o.retry = Some(Instant::now() + Duration::from_secs(1));
                                self.model.ctx.request_repaint_after(Duration::from_secs(1));
                            } else {
                                o.got = Some(Listed { host, path, hash, sid, busy, enc, symbols: Arc::new(Err(format!("{name}: {e}"))) });
                            }
                        } else if !e.is_empty() && !matches!(want, Want::Hover { .. }) {
                            self.toast(format!("{name}: {e}"), ToastKind::Error);
                        }
                        return;
                    }
                };
                match want {
                    Want::Hover { host, path, at } => {
                        let text = lsp::hover_text(&r);
                        self.win.lsp.hover = (!text.is_empty()).then_some(Hover { host, path, at, text });
                    }
                    Want::Definition => {
                        let places = lsp::places(&r, windows);
                        // Gone from here: Go back comes back to it.
                        if let Some(from) = self.win.lsp.from.take().filter(|_| !places.is_empty()) {
                            self.nav_push(from);
                        }
                        match places.len() {
                            0 => self.toast(format!("{name}: no definition found here"), ToastKind::Info),
                            1 => self.lsp_jump(&host, &places[0], enc),
                            n => self.lsp_list(sid, &host, places, enc, format!("{n} definitions ({name})")),
                        }
                    }
                    Want::Symbols { host, path, hash, busy } => {
                        let o = &mut self.win.lsp.outline;
                        o.asking = None;
                        o.got = Some(Listed { host, path, hash, sid, busy, enc, symbols: Arc::new(Ok(lsp::symbols(&r))) });
                    }
                    Want::References { word } => {
                        let places = lsp::places(&r, windows);
                        if places.is_empty() {
                            self.toast(format!("{name}: no references to {word}"), ToastKind::Info);
                        } else {
                            let n = places.len();
                            self.lsp_list(sid, &host, places, enc, format!("{n} references to {word} ({name})"));
                        }
                    }
                }
            }
        }
    }

    fn lsp_note(&mut self, sid: u64, method: &str, params: Value) {
        let Some(s) = self.server_mut(sid) else { return };
        match method {
            "textDocument/publishDiagnostics" => {
                let (windows, host) = (s.windows, s.host.clone());
                let enc = s.session.encoding;
                let Some((path, version, list)) = lsp::diagnostics(&params, windows) else { return };
                let want = norm(&path, windows);
                let Some(f) = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).find(|f| f.host == host && norm(&f.path, windows) == want) else { return };
                let key = (host, f.path.clone());
                if self.model.lsp.docs.get(&key).map(|d| d.0) != Some(sid) {
                    return;
                }
                // For an older text than it has: it says again for this one.
                let now = self.model.lsp.servers.iter().find(|s| s.sid == sid).and_then(|s| s.session.version(&key.1));
                if version.zip(now).is_some_and(|(v, now)| v < now) {
                    return;
                }
                // Placed in the text it has (moved with edits since as they
                // are given to it).
                let lines = Lines::new(self.model.lsp.sent.get(&key).unwrap_or(&f.text));
                let mut marks: Vec<DiagMark> = list
                    .into_iter()
                    .map(|d| {
                        let a = lines.offset(d.line, d.col, enc);
                        let b = lines.offset(d.end_line, d.end_col, enc).max(a);
                        let mut pieces = Vec::new();
                        for l in d.line..=d.end_line.max(d.line) {
                            let from = if l == d.line { a } else { lines.offset(l, 0, enc) };
                            let to = if l == d.end_line { b } else { lines.offset(l, u32::MAX, enc) };
                            pieces.push((from, to.max(from)));
                            if l as usize + 1 >= lines.count() {
                                break;
                            }
                        }
                        let message = if d.source.is_empty() { d.message } else { format!("{} ({})", d.message, d.source) };
                        DiagMark { pieces, line: d.line, severity: d.severity, message }
                    })
                    .collect();
                marks.sort_by_key(|d| (d.pieces.first().map(|p| p.0), d.severity));
                self.model.lsp.diags.insert(key, Arc::new(marks));
                self.model.ctx.request_repaint();
            }
            "window/logMessage" | "window/showMessage" => {
                let kind = match params["type"].as_u64() {
                    Some(1) => "error",
                    Some(2) => "warning",
                    Some(3) => "info",
                    _ => "log",
                };
                let text = params["message"].as_str().unwrap_or("").to_string();
                s.say(format!("[{kind}] {text}"));
                if method == "window/showMessage" && kind == "error" {
                    let name = s.name();
                    self.notify(format!("{name}: {text}"), ToastKind::Error);
                }
            }
            "$/progress" => {
                let token = match &params["token"] {
                    Value::String(t) => t.clone(),
                    t => t.to_string(),
                };
                let v = &params["value"];
                match v["kind"].as_str() {
                    Some("end") => {
                        s.progress.remove(&token);
                    }
                    Some(kind) => {
                        let title = if kind == "begin" { v["title"].as_str().unwrap_or("").to_string() } else { s.progress.get(&token).map(|t| t.split(" — ").next().unwrap_or("").to_string()).unwrap_or_default() };
                        let mut words = title;
                        if let Some(m) = v["message"].as_str() {
                            words = format!("{words} — {m}");
                        }
                        if let Some(p) = v["percentage"].as_u64() {
                            words = format!("{words} {p}%");
                        }
                        s.progress.insert(token, words);
                    }
                    None => {}
                }
            }
            _ => {}
        }
    }

    /// The answer to an agent's request for the LSP.
    pub fn on_lsp_reply(&mut self, host: &str, asked: Asked, ok: bool, r: &Value, err: String) {
        match asked {
            Asked::Root { path, lang } => {
                if !ok {
                    self.model.data.log(&format!("lsp [{host}]: the folder of {path}: {err}"));
                    return;
                }
                let Some(l) = lsp::language(lang) else { return };
                let Some(lang_id) = lsp::language_of(&path).map(|x| x.1) else { return };
                let root = r["root"].as_str().unwrap_or("").to_string();
                self.lsp_open_in(host, &path, l, lang_id, &root);
            }
            Asked::Start { sid } => {
                let agent = self.model.conns.get(host).and_then(|c| c.info["pid"].as_u64());
                let online = self.model.conns.get(host).is_some_and(|c| c.status == weft_core::host::ConnStatus::Ready);
                if !self.model.lsp.servers.iter().any(|s| s.sid == sid && s.state == State::Starting) {
                    // Stopped (or forgotten) while being started: not left
                    // running.
                    if ok && online {
                        self.model.conns.get_mut(host).unwrap().request(weft_core::agent::Op::LspStop { sid });
                    }
                    return;
                }
                if !ok && !online {
                    // The host went: tried again once it is back.
                    self.lsp_forget_docs(sid);
                    self.model.lsp.servers.retain(|s| s.sid != sid);
                    self.model.lsp.tried.retain(|k| k.0 != host);
                    return;
                }
                let Some(s) = self.server_mut(sid) else { return };
                if !ok {
                    let mut why = err.trim_start_matches("OSError: ").to_string();
                    if why.starts_with("not found") {
                        why = format!("{why} — to install: {}", s.lang.install);
                    }
                    s.say(format!("weft: {why}"));
                    s.state = State::Ended(why);
                    self.lsp_forget_docs(sid);
                    return;
                }
                s.agent = agent;
                s.command = std::iter::once(r["path"].as_str().unwrap_or("").to_string()).chain(r["args"].as_array().into_iter().flatten().filter_map(|a| a.as_str().map(String::from))).collect();
                let root = s.root.clone();
                s.say(format!("weft: started {} in {root} (pid {})", s.command.join(" "), r["pid"]));
                let (_, init) = s.session.initialize(&root, r["pid"].as_u64().unwrap_or(0) as u32);
                // Its process id is the agent's, which it is a child of.
                let mut init = init;
                init["params"]["processId"] = agent.map(Value::from).unwrap_or(Value::Null);
                self.lsp_send(sid, &init);
            }
            Asked::Lines { ask } => {
                // (An older listing's answer leaves the newer one be.)
                if self.win.lsp.listing.as_ref().is_none_or(|l| l.ask != ask) {
                    return;
                }
                let mut l = self.win.lsp.listing.take().unwrap();
                if ok {
                    for (path, got) in r["files"].as_object().into_iter().flatten() {
                        for (n, text) in got.as_object().into_iter().flatten() {
                            if let (Ok(n), Some(t)) = (n.parse::<u32>(), text.as_str()) {
                                l.lines.insert((path.clone(), n - 1), t.to_string());
                            }
                        }
                    }
                }
                self.lsp_show_listing(l);
            }
        }
    }

    /// The server for the editor's active file, and where its cursor is
    /// (or `at`): None when it has none ready.
    fn lsp_at(&self, idx: usize, at: Option<usize>) -> Option<(u64, Value, String)> {
        let f = self.tab_doc(idx)?;
        let &(sid, _, _) = self.model.lsp.docs.get(&(f.host.clone(), f.path.clone()))?;
        let s = self.model.lsp.servers.iter().find(|s| s.sid == sid && s.state == State::Ready)?;
        let edit_id = crate::app::editor_id(self.win.win_no, idx, &f.path);
        let at = at.or_else(|| egui::TextEdit::load_state(&self.model.ctx, edit_id).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index))?;
        let (line, col) = Lines::new(&f.text).position(at, s.session.encoding);
        let (a, b) = crate::widgets::word_at(&f.text, at);
        let word: String = f.text.chars().skip(a).take(b - a).collect();
        Some((sid, json!({"textDocument": {"uri": lsp::uri_of(&f.path)}, "position": {"line": line, "character": col}}), word))
    }

    /// Whether the active file's server says it does this.
    pub fn lsp_can(&self, idx: usize, provider: &str) -> bool {
        let Some(f) = self.tab_doc(idx) else { return false };
        let Some(&(sid, _, _)) = self.model.lsp.docs.get(&(f.host.clone(), f.path.clone())) else { return false };
        self.model.lsp.servers.iter().any(|s| s.sid == sid && s.state == State::Ready && s.session.can(provider))
    }

    /// A request to a server, what it is for kept till it answers: its id.
    fn lsp_ask(&mut self, sid: u64, method: &str, mut params: Value, want: Want) -> Option<i64> {
        if method == "textDocument/references" {
            params["context"] = json!({"includeDeclaration": true});
        }
        let win = crate::model::Origin { win: self.win.win_no };
        let s = self.server_mut(sid)?;
        let (id, req) = s.session.request(method, params);
        s.wants.insert(id, (want, win));
        self.lsp_send(sid, &req);
        Some(id)
    }

    /// F12 / Ctrl+click: to where the word at the cursor (or `at`) is defined.
    pub fn lsp_definition(&mut self, idx: usize, at: Option<usize>) {
        if !self.lsp_can(idx, "definitionProvider") {
            self.lsp_not_here(idx, "go to definition");
            return;
        }
        self.lsp_sync(idx);
        let Some((sid, p, _)) = self.lsp_at(idx, at) else { return };
        self.win.lsp.from = self.spot_at(idx, at);
        self.lsp_ask(sid, "textDocument/definition", p, Want::Definition);
    }

    /// Shift+F12: every place the word at the cursor is used, in Search.
    pub fn lsp_references(&mut self, idx: usize) {
        if !self.lsp_can(idx, "referencesProvider") {
            self.lsp_not_here(idx, "find references");
            return;
        }
        self.lsp_sync(idx);
        let Some((sid, p, word)) = self.lsp_at(idx, None) else { return };
        self.lsp_ask(sid, "textDocument/references", p, Want::References { word });
    }

    /// The pointer rested on a character: what the server says of it.
    pub fn lsp_hover(&mut self, idx: usize, at: usize) {
        if !self.lsp_can(idx, "hoverProvider") {
            return;
        }
        self.lsp_sync(idx);
        let Some((sid, p, _)) = self.lsp_at(idx, Some(at)) else { return };
        let f = self.tab_doc(idx).unwrap();
        let want = Want::Hover { host: f.host.clone(), path: f.path.clone(), at };
        self.lsp_ask(sid, "textDocument/hover", p, want);
    }

    fn lsp_not_here(&mut self, idx: usize, what: &str) {
        let why = match self.lsp_status(idx) {
            Some(st) if st.ready => format!("{}: it does not {what}", st.name),
            Some(st) => format!("{what}: {}", st.words),
            None => format!("{what}: no language server for this file"),
        };
        self.toast(why, ToastKind::Info);
    }

    fn lsp_jump(&mut self, host: &str, p: &lsp::Place, enc: Encoding) {
        let windows = self.host_windows(host);
        let want = norm(&p.path, windows);
        let path = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).find(|f| f.host == host && norm(&f.path, windows) == want).map(|f| f.path.clone()).unwrap_or_else(|| if windows { drive_upper(&p.path.replace('\\', "/")) } else { p.path.clone() });
        self.open_file(host, &path, p.line as usize + 1);
        self.win.lsp.jump = Some((host.to_string(), path, p.line, p.col, enc));
    }

    /// Places in the Search tab, each with its line's text: from the
    /// editor, or (read once for all, off this thread) this PC's disk or a
    /// remote host's.
    fn lsp_list(&mut self, sid: u64, host: &str, places: Vec<lsp::Place>, enc: Encoding, note: String) {
        let root = self.server_mut(sid).map(|s| s.root.clone()).unwrap_or_default();
        self.model.lsp.next_ask += 1;
        let mut l = Listing { ask: self.model.lsp.next_ask, host: host.to_string(), root, note, places, enc, lines: HashMap::new() };
        let windows = self.host_windows(host);
        let local = self.profile(host).is_local();
        let mut missing: BTreeMap<String, Vec<u32>> = BTreeMap::new();
        for p in &l.places {
            let want = norm(&p.path, windows);
            let text = if let Some(f) = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).find(|f| f.host == host && norm(&f.path, windows) == want) {
                f.text.split('\n').nth(p.line as usize).map(String::from)
            } else {
                missing.entry(p.path.clone()).or_default().push(p.line + 1);
                None
            };
            if let Some(t) = text {
                l.lines.insert((p.path.clone(), p.line), t);
            }
        }
        if missing.is_empty() {
            self.lsp_show_listing(l);
        } else {
            let ask = l.ask;
            self.win.lsp.listing = Some(l);
            self.grep_stop();
            self.win.side.grep_job = self.next_grep_job();
            self.win.side.grep_on = None;
            self.win.side.grep_busy = true;
            if local {
                let (tx, rx) = std::sync::mpsc::channel();
                let wake = self.wake();
                std::thread::spawn(move || {
                    let mut got = HashMap::new();
                    for (path, ns) in missing {
                        let Some(text) = std::fs::metadata(&path).ok().filter(|m| m.len() < 32 << 20).and_then(|_| std::fs::read(&path).ok()) else { continue };
                        let text = String::from_utf8_lossy(&text);
                        let lines: Vec<&str> = text.split('\n').collect();
                        for n in ns {
                            if let Some(t) = lines.get(n as usize - 1) {
                                got.insert((path.clone(), n - 1), t.to_string());
                            }
                        }
                    }
                    let _ = tx.send((ask, got));
                    wake();
                });
                self.win.lsp.local_lines = Some(rx);
            } else {
                self.request(host, weft_core::agent::Op::Lines { files: missing }, Pending::Lsp(Asked::Lines { ask }));
            }
        }
    }

    fn lsp_show_listing(&mut self, l: Listing) {
        let hits: Vec<Value> = l
            .places
            .iter()
            .map(|p| {
                let text = l.lines.get(&(p.path.clone(), p.line)).cloned().unwrap_or_default();
                let text = text.strip_suffix('\r').unwrap_or(&text).to_string();
                let one = Lines::new(&text);
                let a = one.offset(0, p.col, l.enc);
                let b = if p.end_line == p.line { one.offset(0, p.end_col, l.enc) } else { text.chars().count() };
                let byte = |c: usize| text.char_indices().nth(c).map_or(text.len(), |(i, _)| i);
                json!([p.path.replace('\\', "/"), p.line + 1, text, [[byte(a), byte(b.max(a))]]])
            })
            .collect();
        self.grep_stop();
        self.win.side.grep_job = self.next_grep_job();
        self.win.side.grep_on = None;
        self.win.side.grep_busy = false;
        self.show_region(crate::app::Region::Side);
        self.win.side.tab = SideTab::Search;
        self.set_root(&l.host, &l.root);
        self.win.side.grep = Some(json!({"root": l.root.replace('\\', "/"), "hits": hits, "note": l.note}));
        // Kept until something is typed or set there (the folder it set is
        // no change to search again for).
        self.win.side.grep_key = self.grep_key_now();
        self.win.side.grep_due = None;
        self.win.side.grep_err = None;
    }

    /// What the editor's toolbar says of a file's server.
    pub fn lsp_status(&self, idx: usize) -> Option<LspStatus> {
        let f = self.tab_doc(idx)?;
        let (lang, _) = eligible(f)?;
        let key = (f.host.clone(), f.path.clone());
        let s = match self.model.lsp.docs.get(&key) {
            Some(&(sid, _, _)) => self.model.lsp.servers.iter().find(|s| s.sid == sid),
            None => self.model.lsp.servers.iter().filter(|s| s.host == f.host && s.lang.id == lang.id).find(|s| matches!(s.state, State::Ended(_))),
        };
        let diags = self.model.lsp.diags.get(&key).cloned().unwrap_or_default();
        let count = |sev: Severity| diags.iter().filter(|d| d.severity == sev).count();
        let (errors, warnings) = (count(Severity::Error), count(Severity::Warning));
        let Some(s) = s else {
            let offline = !self.profile(&f.host).is_local() && !self.model.conns.get(&f.host).is_some_and(|c| c.status == weft_core::host::ConnStatus::Ready);
            let words = if !self.model.settings.lsp.enabled {
                "language servers are off (Settings)".to_string()
            } else if !self.model.settings.lsp.resolve(&f.host, lang).enabled {
                format!("off for {} (Settings)", lang.name)
            } else if offline {
                format!("waiting for {}", f.host)
            } else {
                "starting…".into()
            };
            return Some(LspStatus { sid: None, name: lang.name.to_string(), words, ready: false, ended: false, busy: false, errors, warnings, diags });
        };
        let (words, busy) = match &s.state {
            State::Starting => ("starting…".to_string(), true),
            State::Ready if !s.progress.is_empty() => (s.progress.values().next().cloned().unwrap_or_default(), true),
            State::Ready => ("ready".to_string(), false),
            State::Ended(why) => (why.clone(), false),
        };
        Some(LspStatus { sid: Some(s.sid), name: s.name(), words, ready: s.state == State::Ready, ended: matches!(s.state, State::Ended(_)), busy, errors, warnings, diags })
    }
}

impl App {
    /// Where the cursor of the editor's tab `idx` is (or `at`), as a Spot.
    fn spot_at(&self, idx: usize, at: Option<usize>) -> Option<Spot> {
        let f = self.tab_doc(idx)?;
        let at = at.or_else(|| egui::TextEdit::load_state(&self.model.ctx, crate::app::editor_id(self.win.win_no, idx, &f.path)).and_then(|st| st.cursor.char_range()).map(|r| r.primary.index)).unwrap_or(0);
        let before: Vec<char> = f.text.chars().take(at).collect();
        let line = before.iter().filter(|&&c| c == '\n').count() as u32;
        let col = before.iter().rev().take_while(|&&c| c != '\n').count() as u32;
        Some(Spot { host: f.host.clone(), path: f.path.clone(), line, col })
    }

    /// What the Outline shows: the symbols of the file the editor shows,
    /// asked of its server once it has the text as it is now (so they
    /// follow edits); or why there are none.
    pub fn outline_now(&mut self) -> OutlineNow {
        let Some(idx) = self.shown_tab() else {
            return OutlineNow::Says("No file in the editor. The symbols of the file it shows are listed here, as its language server finds them.".into());
        };
        let Some(st) = self.lsp_status(idx) else {
            return OutlineNow::Says("No language server for this file: the symbols are listed by one (Settings \u{2192} Language servers).".into());
        };
        if !st.ready {
            return OutlineNow::Says(format!("{}: {}", st.name, st.words));
        }
        if !self.lsp_can(idx, "documentSymbolProvider") {
            return OutlineNow::Says(format!("{} does not list a file's symbols.", st.name));
        }
        let f = self.tab_doc(idx).unwrap();
        let (host, path) = (f.host.clone(), f.path.clone());
        let Some(&(sid, hash, _)) = self.model.lsp.docs.get(&(host.clone(), path.clone())) else {
            return OutlineNow::Asking(st.name);
        };
        let edit_id = crate::app::editor_id(self.win.win_no, idx, &path);
        let at = egui::TextEdit::load_state(&self.model.ctx, edit_id).and_then(|s| s.cursor.char_range()).map_or(0, |r| r.primary.index);
        let for_line = (host.clone(), path.clone(), hash, f.text.len(), at);
        let line = match &self.win.lsp.outline.line_at {
            Some((k, line)) if *k == for_line => *line,
            _ => {
                let line = f.text.chars().take(at).filter(|&c| c == '\n').count() as u32;
                self.win.lsp.outline.line_at = Some((for_line, line));
                line
            }
        };
        let o = &mut self.win.lsp.outline;
        // Listed for this text by this server (not one since restarted or
        // another), not while it was busy indexing and now done.
        let fresh = o.got.as_ref().is_some_and(|g| g.host == host && g.path == path && g.hash == hash && g.sid == sid && (!g.busy || st.busy));
        let stuck = o.asking.is_some_and(|(s, _, t, h)| s != sid || h != hash || t.elapsed() > Duration::from_secs(60));
        let free = (o.asking.is_none() || stuck) && o.retry.is_none_or(|t| Instant::now() >= t);
        if !fresh && free {
            // One not answered: cancelled, forgotten.
            if let Some((old, id, ..)) = o.asking.take() {
                if let Some(s) = self.server_mut(old) {
                    s.wants.remove(&id);
                    self.lsp_send(old, &Session::notify("$/cancelRequest", json!({"id": id})));
                }
            }
            let p = json!({"textDocument": {"uri": lsp::uri_of(&path)}});
            let id = self.lsp_ask(sid, "textDocument/documentSymbol", p, Want::Symbols { host: host.clone(), path: path.clone(), hash, busy: st.busy });
            let o = &mut self.win.lsp.outline;
            o.asking = id.map(|id| (sid, id, Instant::now(), hash));
            o.retry = None;
        }
        // (Those of the text before an edit shown till the new ones come.)
        match &self.win.lsp.outline.got {
            Some(g) if g.host == host && g.path == path => OutlineNow::Symbols { idx, name: st.name, symbols: g.symbols.clone(), line },
            _ => OutlineNow::Asking(st.name),
        }
    }

    /// A symbol picked in the Outline: the editor's cursor on its name (Go
    /// back comes back), the keyboard to the editor.
    pub fn outline_go(&mut self, idx: usize, line: u32, col: u32) {
        let Some(enc) = self.win.lsp.outline.got.as_ref().map(|g| g.enc) else { return };
        let Some(f) = self.tab_doc(idx) else { return };
        let at = Lines::new(&f.text).offset(line, col, enc);
        let edit_id = crate::app::editor_id(self.win.win_no, idx, &f.path);
        let now = egui::TextEdit::load_state(&self.model.ctx, edit_id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index);
        // (Already there: no place to come back to.)
        if now != Some(at) {
            if let Some(from) = self.spot_at(idx, None) {
                self.nav_push(from);
            }
        }
        self.win.editor.tabs[idx].goto = Some(line as usize + 1);
        self.win.editor.active = idx;
        self.win.editor.select = Some((at, at));
        self.model.ctx.memory_mut(|m| m.request_focus(edit_id));
    }

    /// The side panel shown, on its Outline.
    pub fn show_outline(&mut self) {
        self.show_region(crate::app::Region::Side);
        self.win.side.tab = SideTab::Outline;
    }

    /// The editor's tab shown (and focused) in this window.
    fn shown_tab(&self) -> Option<usize> {
        let shown = self.win.editor.visible.then(|| self.editor_file_of(self.win.editor_focus)).flatten()?;
        self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| f.host == shown.0 && f.path == shown.1)
    }

    /// A place gone from: Go back comes back to it (and forward is
    /// forgotten, as in a browser).
    fn nav_push(&mut self, s: Spot) {
        let v = &mut self.win.lsp;
        if v.back.last() != Some(&s) {
            v.back.push(s);
        }
        if v.back.len() > NAV_KEPT {
            v.back.remove(0);
        }
        v.forward.clear();
    }

    /// Go back (or forward again) to where a definition was asked from;
    /// where the cursor is now kept for the other way.
    pub fn nav(&mut self, back: bool) {
        let to = if back { self.win.lsp.back.pop() } else { self.win.lsp.forward.pop() };
        let Some(to) = to else {
            self.toast(if back { "nothing to go back to (Go to definition leaves a place to come back to)" } else { "nothing to go forward to" }, crate::app::ToastKind::Info);
            return;
        };
        if let Some(here) = self.shown_tab().and_then(|i| self.spot_at(i, None)) {
            let other = if back { &mut self.win.lsp.forward } else { &mut self.win.lsp.back };
            other.push(here);
            if other.len() > NAV_KEPT {
                other.remove(0);
            }
        }
        self.open_file(&to.host, &to.path, to.line as usize + 1);
        self.win.lsp.jump = Some((to.host, to.path, to.line, to.col, Encoding::Utf32));
    }

    /// A key (or the palette) asking the server of the file the editor
    /// shows; said when that file has none.
    pub fn lsp_key(&mut self, d: LspDo) {
        let Some(idx) = self.shown_tab() else {
            self.toast("no file in the editor to ask a language server about", crate::app::ToastKind::Info);
            return;
        };
        if self.lsp_status(idx).is_none() {
            self.toast("no language server for this file (Settings \u{2192} Language servers)", crate::app::ToastKind::Info);
            return;
        }
        self.lsp_do(idx, d);
    }

    pub fn lsp_do(&mut self, idx: usize, d: LspDo) {
        match d {
            LspDo::Definition(at) => self.lsp_definition(idx, at),
            LspDo::References => self.lsp_references(idx),
            LspDo::Restart(sid) => self.lsp_restart(sid),
            LspDo::Nav(back) => self.nav(back),
            LspDo::Settings => self.open_settings_window(crate::settings_ui::Page::Lsp),
            LspDo::Outline => self.show_outline(),
            LspDo::Problem(next) => {
                let Some(f) = self.tab_doc(idx) else { return };
                let Some(diags) = self.model.lsp.diags.get(&(f.host.clone(), f.path.clone())).cloned() else { return };
                let edit_id = crate::app::editor_id(self.win.win_no, idx, &f.path);
                let cur = egui::TextEdit::load_state(&self.model.ctx, edit_id).and_then(|st| st.cursor.char_range()).map_or(0, |r| r.primary.index);
                let starts: Vec<(usize, u32)> = diags.iter().filter_map(|d| d.pieces.first().map(|p| (p.0, d.line))).collect();
                // Around the end: from the first again (or the last).
                let pick = if next { starts.iter().find(|s| s.0 > cur).or(starts.first()) } else { starts.iter().rev().find(|s| s.0 < cur).or(starts.last()) };
                let Some(&(at, line)) = pick else { return };
                let f = &mut self.win.editor.tabs[idx];
                f.goto = Some(line as usize + 1);
                self.win.editor.select = Some((at, at));
                // Its words shown where it is, as the pointer would.
                self.win.lsp.probe = None;
            }
        }
    }

    /// The pointer in the editor: what is wrong and what the server says of
    /// the word under it, once it has rested there (a moment for the
    /// problems, a little longer before the server is asked); a word
    /// Ctrl+clicked: its definition.
    pub fn lsp_pointer(&mut self, ui: &egui::Ui, idx: usize, at: Option<usize>, click: Option<usize>) {
        self.end_sizing(ui);
        if let Some(c) = click {
            self.win.lsp.probe = None;
            self.win.lsp.hover = None;
            self.win.lsp.shown = None;
            self.lsp_definition(idx, Some(c));
            return;
        }
        let Some(f) = self.win.editor.tabs.get(idx).map(|t| &self.model.docs[t.doc]) else { return };
        let panel = ui.id();
        // Not drawn on the last pass (its editor was on a file with no
        // server, or none, or closed): not back where it was, and (moved)
        // not keeping another editor's from showing. (Its own editor draws
        // it on every pass, whichever comes first.)
        let pass = ui.ctx().cumulative_pass_nr();
        if self.win.lsp.shown.as_ref().is_some_and(|s| s.drawn + 1 < pass) {
            self.win.lsp.shown = None;
        }
        // A menu open (the right click's): the hover out of its way, and
        // not back till the pointer is on another word (as VS Code). Not
        // for its own (opened from its text, for Copy).
        if ui.ctx().is_context_menu_open() && !self.win.lsp.shown.as_ref().is_some_and(|s| s.menu) {
            self.win.lsp.shown = None;
            if let Some(p) = self.win.lsp.probe.as_mut() {
                p.dismissed = true;
            }
            return;
        }
        // A hover moved stays (to be read beside what it covered): a click
        // off it, or another file in this editor, sends it away.
        if let Some(s) = self.win.lsp.shown.as_ref().filter(|s| s.moved && s.panel == panel) {
            let off = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !s.rect.expand(6.0).contains(p)));
            if off || s.host != f.host || s.path != f.path {
                self.win.lsp.shown = None;
                if let Some(p) = self.win.lsp.probe.as_mut() {
                    p.dismissed = true;
                }
            }
        }
        // Esc: the hover shown goes (till the pointer is on another word).
        if self.win.lsp.shown.is_some() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.win.lsp.shown = None;
            if let Some(p) = self.win.lsp.probe.as_mut() {
                p.dismissed = true;
            }
        }
        let Some(at) = at else {
            if self.win.lsp.probe.as_ref().is_some_and(|p| p.panel == panel) {
                self.win.lsp.probe = None;
            }
            self.keep_shown(ui, panel, None);
            return;
        };
        let mine = |p: &Probe| p.panel == panel && p.host == f.host && p.path == f.path;
        // (The word looked for only when the pointer moves.)
        let still = self.win.lsp.probe.as_ref().filter(|p| mine(p) && p.at == at).map(|p| p.word);
        let word = still.unwrap_or_else(|| crate::widgets::word_at(&f.text, at));
        let same = still.is_some() || self.win.lsp.probe.as_ref().is_some_and(|p| mine(p) && p.word == word && word.0 < word.1);
        if !same {
            self.win.lsp.probe = Some(Probe { panel, host: f.host.clone(), path: f.path.clone(), at, word, since: Instant::now(), asked: false, dismissed: false });
            self.win.lsp.hover = None;
        }
        if ui.input(|i| i.modifiers.command) && word.0 < word.1 {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        // A hover moved: no other word's meanwhile (it would cover what is
        // read beside it).
        if self.win.lsp.shown.as_ref().is_some_and(|s| s.moved) {
            self.keep_shown(ui, panel, Some(word));
            return;
        }
        let p = self.win.lsp.probe.as_mut().unwrap();
        let rested = p.since.elapsed();
        if rested < Duration::from_millis(500) {
            ui.ctx().request_repaint_after(Duration::from_millis(500) - rested);
        }
        let dismissed = p.dismissed;
        let ask = !p.asked && !dismissed && rested >= Duration::from_millis(500) && word.0 < word.1;
        if ask {
            p.asked = true;
        }
        let (host, path) = (f.host.clone(), f.path.clone());
        if ask {
            self.lsp_hover(idx, at);
        }
        if rested < Duration::from_millis(300) || dismissed {
            self.keep_shown(ui, panel, Some(word));
            return;
        }
        let problems: Vec<(Severity, String)> = self
            .model.lsp
            .diags
            .get(&(host.clone(), path.clone()))
            .map(|d| d.iter().filter(|d| d.pieces.iter().any(|&(a, b)| a <= at && (at < b || a == b && at == a))).map(|d| (d.severity, d.message.clone())).collect())
            .unwrap_or_default();
        let hover = self.win.lsp.hover.as_ref().filter(|h| h.host == host && h.path == path && (h.at == at || word.0 <= h.at && h.at < word.1)).map(|h| h.text.clone());
        if problems.is_empty() && hover.is_none() {
            self.keep_shown(ui, panel, Some(word));
            return;
        }
        // This word's: shown where it first came (not following the
        // pointer, so it can be gone to), with what is known now.
        let same = self.win.lsp.shown.as_ref().is_some_and(|s| s.panel == panel && s.host == host && s.path == path && s.word == word);
        let anchor = match &self.win.lsp.shown {
            Some(s) if same => s.anchor,
            _ => ui.input(|i| i.pointer.hover_pos()).unwrap_or_default() + vec2(4.0, 18.0),
        };
        let (rect, sized) = self.win.lsp.shown.as_ref().filter(|_| same).map_or((egui::Rect::NOTHING, egui::Vec2::ZERO), |s| (s.rect, s.sized));
        self.win.lsp.shown = Some(Shown { panel, host, path, word, anchor, moved: false, drawn: pass, problems, hover, rect, left: None, sized, laid: None, menu: false });
        let id = self.win.id("lsp-hover");
        self.draw_shown(ui, id);
    }

    /// The hover's edge or top let go (wherever, the hover gone meanwhile
    /// or not): its size saved.
    fn end_sizing(&mut self, ui: &egui::Ui) {
        if ui.input(|i| i.pointer.primary_down()) {
            return;
        }
        self.win.lsp.moving = false;
        if self.win.lsp.sizing.is_some() {
            self.win.lsp.sizing = None;
            self.save_settings();
        }
    }

    /// The pointer is not on the shown hover's word (on another, or off
    /// the text): it stays while the pointer is over it, or for a moment
    /// (on its way there); then it goes. Moved, it stays.
    fn keep_shown(&mut self, ui: &egui::Ui, panel: egui::Id, word: Option<(usize, usize)>) {
        let Some(s) = self.win.lsp.shown.as_mut() else { return };
        if s.panel != panel {
            return;
        }
        let on_word = word.is_some_and(|w| w == s.word);
        let over = s.menu || self.win.lsp.sizing.is_some() || self.win.lsp.moving || ui.input(|i| i.pointer.hover_pos()).is_some_and(|p| s.rect.expand(6.0).contains(p));
        if on_word || over || s.moved {
            s.left = None;
        } else {
            let left = *s.left.get_or_insert_with(Instant::now);
            if left.elapsed() > Duration::from_millis(400) {
                self.win.lsp.shown = None;
                return;
            }
            ui.ctx().request_repaint_after(Duration::from_millis(100));
        }
        let id = self.win.id("lsp-hover");
        self.draw_shown(ui, id);
    }

    /// The hover shown: problems, then what the server said, in a box
    /// that scrolls and whose text can be selected and copied, in the
    /// editor's font size. Its right or bottom edge or its corner dragged:
    /// the most it takes, kept (settings); a double click on the corner:
    /// back to `HOVER_SIZE`. Its top dragged: moved.
    fn draw_shown(&mut self, ui: &egui::Ui, id: egui::Id) {
        self.end_sizing(ui);
        let mono = egui::FontId::monospace(self.model.settings.font_size - 1.0);
        let cell = ui.fonts(|f| vec2(f.glyph_width(&mono, 'x'), f.row_height(&mono)));
        let popup = egui::Frame::popup(ui.style());
        let margin = popup.total_margin().sum();
        let screen = ui.ctx().screen_rect();
        // In columns and lines (bigger with the font), within the screen.
        let kept = self.model.settings.hover_size.unwrap_or(HOVER_SIZE);
        let most = (vec2(kept[0], kept[1]) * cell).min(screen.size() - margin);
        let (sizing, moving) = (self.win.lsp.sizing, self.win.lsp.moving);
        let Some(s) = self.win.lsp.shown.as_mut() else { return };
        enum Grip {
            Start(egui::Vec2, egui::Vec2, egui::Vec2),
            By(egui::Vec2, egui::Vec2),
            Reset,
            Move(egui::Vec2),
        }
        let mut grip = None;
        if let Some(d) = sizing {
            s.sized = s.sized.max(d);
        }
        let follow = s.sized;
        s.drawn = ui.ctx().cumulative_pass_nr();
        // Above the text, under any menu opened after it (a tooltip would
        // be over them all).
        let r = egui::Area::new(id).order(egui::Order::Foreground).fixed_pos(s.anchor).constrain(true).show(ui.ctx(), |ui| {
            let frame = popup.show(ui, |ui| {
                // The sides dragged take the most, not what the text takes.
                // (Its height as its width: the area would keep it to the
                // size it had, at first egui's 600 by 400, so a long
                // hover stayed short, and one after a short one, shorter.)
                ui.set_max_width(most.x);
                ui.set_max_height(most.y);
                // (The area is as big as it was: made bigger.)
                if follow.x > 0.0 {
                    ui.set_min_width(most.x);
                }
                if follow.y > 0.0 {
                    ui.set_min_height(most.y);
                }
                // Room above the text for its top's grip (not the text's
                // own drag, which selects).
                ui.add_space(4.0);
                let mut menu = false;
                // Its markdown as read; code blocks colored as in the editor.
                if let Some(h) = &s.hover {
                    let key = (h.clone(), mono.size.to_bits(), theme::active(), crate::highlight::ready());
                    if s.laid.as_ref().is_none_or(|(k, _)| *k != key) {
                        s.laid = Some((key, hover_parts(h, &crate::highlight::ext_of(&s.path), mono.clone())));
                    }
                }
                egui::ScrollArea::vertical().max_height(most.y).min_scrolled_height(0.0).auto_shrink([follow.x == 0.0, follow.y == 0.0]).show(ui, |ui| {
                    let all = || s.problems.iter().map(|p| p.1.clone()).chain(s.laid.as_ref().map(|(_, p)| hover_plain(p))).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("\n\n");
                    for (n, (sev, msg)) in s.problems.iter().enumerate() {
                        let job = egui::text::LayoutJob::simple(msg.clone(), egui::FontId::proportional(mono.size), severity_color(*sev), f32::INFINITY);
                        menu |= hover_text(ui, id.with(("problem", n)), &job, &all);
                    }
                    if s.hover.is_some() {
                        if !s.problems.is_empty() {
                            ui.separator();
                        }
                        let parts = s.laid.as_ref().map_or(&[][..], |(_, p)| p);
                        for (n, part) in parts.iter().enumerate() {
                            match part {
                                HoverPart::Text(job) => {
                                    menu |= hover_text(ui, id.with(("part", n)), job, &all);
                                }
                                HoverPart::Rule => {
                                    ui.separator();
                                }
                            }
                        }
                    }
                });
                s.menu = menu;
            });
            // Its top, above the text (as a title bar, without a title):
            // dragged, it moves; a short bar drawn there shows it.
            let o = frame.response.rect;
            let top = egui::Rect::from_min_max(o.min, egui::pos2(o.right() - 5.0, o.top() + 10.0));
            let g = ui.interact(top, id.with("move"), egui::Sense::click_and_drag());
            if g.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if g.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            let bar = egui::Rect::from_center_size(egui::pos2(o.center().x, o.top() + 5.0), vec2(24.0, 3.0));
            ui.painter().rect_filled(bar, 1.5, ui.style().interact(&g).fg_stroke.color.gamma_multiply(0.6));
            if g.drag_started() {
                // (From where it was pressed, as the edges'.)
                grip = Some(Grip::Move(ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(egui::Vec2::ZERO, |(a, b)| b - a))));
            } else if g.dragged() && moving {
                grip = Some(Grip::Move(g.drag_delta()));
            }
            // Its right edge, its bottom edge, its corner (apart: where
            // they would meet, the corner).
            let grips = [
                (egui::Rect::from_min_max(egui::pos2(o.right() - 5.0, o.top()), egui::pos2(o.right(), o.bottom() - 14.0)), vec2(1.0, 0.0), egui::CursorIcon::ResizeHorizontal),
                (egui::Rect::from_min_max(egui::pos2(o.left(), o.bottom() - 5.0), egui::pos2(o.right() - 14.0, o.bottom())), vec2(0.0, 1.0), egui::CursorIcon::ResizeVertical),
                (egui::Rect::from_min_max(o.max - vec2(14.0, 14.0), o.max), vec2(1.0, 1.0), egui::CursorIcon::ResizeNwSe),
            ];
            for (n, (rect, sides, icon)) in grips.into_iter().enumerate() {
                let g = ui.interact(rect, id.with(("grip", n)), egui::Sense::click_and_drag());
                if g.hovered() || g.dragged() {
                    ui.ctx().set_cursor_icon(icon);
                }
                if n == 2 {
                    // Its lines, as a window's resize corner.
                    let stroke = egui::Stroke::new(1.0_f32, ui.style().interact(&g).fg_stroke.color);
                    let mut w = 2.0;
                    while w <= rect.width() {
                        ui.painter().line_segment([egui::pos2(o.right() - w, o.bottom() - 1.0), egui::pos2(o.right() - 1.0, o.bottom() - w)], stroke);
                        w += 4.0;
                    }
                    if g.double_clicked() {
                        grip = Some(Grip::Reset);
                    }
                }
                if g.drag_started() {
                    // (From where it was pressed: the few points moved before
                    // a drag is one counted too.)
                    let moved = ui.input(|i| i.pointer.press_origin().zip(i.pointer.interact_pos()).map_or(egui::Vec2::ZERO, |(a, b)| b - a));
                    grip = Some(Grip::Start(sides, o.size() - margin, moved * sides));
                } else if g.dragged() && sizing.is_some() {
                    grip = Some(Grip::By(sides, g.drag_delta() * sides));
                }
            }
        });
        s.rect = r.response.rect;
        // Kept in columns and lines; a side dragged no smaller than a few
        // and not past the screen's edge (it stops there, as a window's);
        // the other as it was kept (not made smaller by where this one is).
        let room = screen.max - s.rect.min - margin;
        let keep = |sides: egui::Vec2, m: egui::Vec2| {
            let side = |on: f32, v: f32, room: f32, least: f32, cell: f32, was: f32| if on > 0.0 { v.max(least).min(room) / cell } else { was };
            Some([side(sides.x, m.x, room.x, 48.0, cell.x, kept[0]), side(sides.y, m.y, room.y, 16.0, cell.y, kept[1])])
        };
        match grip {
            // From the size it has (no jump), the other side's most kept.
            Some(Grip::Start(sides, now, d)) => {
                self.win.lsp.sizing = Some(sides);
                self.model.settings.hover_size = keep(sides, vec2(if sides.x > 0.0 { now.x } else { most.x }, if sides.y > 0.0 { now.y } else { most.y }) + d);
            }
            Some(Grip::By(sides, d)) => {
                self.model.settings.hover_size = keep(sides, most + d);
                ui.ctx().request_repaint();
            }
            Some(Grip::Reset) => {
                self.win.lsp.sizing = None;
                if let Some(s) = self.win.lsp.shown.as_mut() {
                    s.sized = egui::Vec2::ZERO;
                }
                self.model.settings.hover_size = None;
                self.save_settings();
            }
            // From where it is (kept within the screen: no drift past it);
            // moved once it has gone somewhere (not by a press held still).
            Some(Grip::Move(d)) => {
                self.win.lsp.moving = true;
                if let Some(s) = self.win.lsp.shown.as_mut() {
                    s.anchor = s.rect.min + d;
                    s.moved |= d != egui::Vec2::ZERO;
                }
                ui.ctx().request_repaint();
            }
            None => {}
        }
    }
}

use crate::theme;
use egui::{vec2, RichText, TextEdit};

/// A part of a hover (a problem, a paragraph of what the server said),
/// as text that can be selected but not typed in: a text field's, for
/// its menu's Copy of what is dragged over (a label's selection is gone
/// with the right button's press), and Copy all, all of it as shown. As
/// wide as its text, as a label is. Its menu open: true.
fn hover_text(ui: &mut egui::Ui, id: egui::Id, job: &egui::text::LayoutJob, all: &dyn Fn() -> String) -> bool {
    let lay = |ui: &egui::Ui, wrap: f32| {
        let mut j = job.clone();
        j.wrap.max_width = wrap;
        ui.fonts(|f| f.layout_job(j))
    };
    let wide = lay(ui, ui.available_width()).size().x.ceil() + 1.0;
    let mut text: &str = job.text.as_str();
    let mut layouter = |ui: &egui::Ui, _: &str, wrap: f32| lay(ui, wrap);
    let out = TextEdit::multiline(&mut text).id(id).frame(false).margin(egui::Margin::ZERO).desired_rows(1).desired_width(wide).layouter(&mut layouter).show(ui);
    crate::widgets::keep_selection(ui, &out, false);
    out.response.context_menu(|ui| {
            ui.set_min_width(180.0);
            crate::widgets::edit_items(ui, &out, false, false);
            ui.separator();
            if ui.button("Copy all").clicked() {
                ui.ctx().copy_text(all());
                ui.close_menu();
            }
        });
    out.response.context_menu_opened()
}

fn severity_color(s: Severity) -> egui::Color32 {
    match s {
        Severity::Error => theme::error(),
        Severity::Warning => theme::warn(),
        _ => theme::text_dim(),
    }
}

/// The character under the pointer in a text field (not the boundary
/// nearest it): None past a line's end, or off the text.
pub fn char_at_pointer(ui: &egui::Ui, out: &egui::text_edit::TextEditOutput) -> Option<usize> {
    if !out.response.hovered() {
        return None;
    }
    let p = ui.input(|i| i.pointer.hover_pos())?;
    let rel = p - out.galley_pos;
    let g = &out.galley;
    let c = g.cursor_from_pos(rel).ccursor.index;
    let at = |i: usize| g.pos_from_ccursor(egui::text::CCursor::new(i));
    let ch = if rel.x < at(c).left() { c.checked_sub(1)? } else { c };
    let (r0, r1) = (at(ch), at(ch + 1));
    let inside = rel.y >= r0.top() && rel.y < r0.bottom() && rel.x >= r0.left() && (r1.top() - r0.top()).abs() < 1.0 && rel.x < r1.left();
    inside.then_some(ch)
}

/// Problems drawn under their text: a wavy line, red for an error, amber
/// for a warning, faint for the rest (a short one where a problem has no
/// width).
pub fn underline(ui: &egui::Ui, galley: &egui::Galley, origin: egui::Pos2, font: &egui::FontId, diags: &[DiagMark]) {
    let painter = ui.painter();
    let clip = painter.clip_rect();
    let w = ui.fonts(|f| f.glyph_width(font, 'x'));
    // The characters in view: the others not placed at all.
    let first = galley.cursor_from_pos(egui::vec2(0.0, clip.top() - origin.y)).ccursor.index;
    let last = galley.cursor_from_pos(egui::vec2(f32::MAX, clip.bottom() - origin.y)).ccursor.index;
    // The worst on top.
    for d in diags.iter().rev() {
        let color = severity_color(d.severity);
        for &(a, b) in &d.pieces {
            if b < first || a > last {
                continue;
            }
            let pa = galley.pos_from_ccursor(egui::text::CCursor::new(a)).translate(origin.to_vec2());
            if pa.bottom() < clip.top() || pa.top() > clip.bottom() {
                continue;
            }
            let pb = galley.pos_from_ccursor(egui::text::CCursor::new(b)).translate(origin.to_vec2());
            let x1 = if b > a && (pb.top() - pa.top()).abs() < 1.0 { pb.left() } else { pa.left() + w };
            let y = pa.bottom() - 1.5;
            let mut pts = Vec::new();
            let mut x = pa.left();
            let mut up = true;
            while x < x1 {
                pts.push(egui::pos2(x, if up { y - 1.2 } else { y + 1.2 }));
                x += 2.0;
                up = !up;
            }
            pts.push(egui::pos2(x1, if up { y - 1.2 } else { y + 1.2 }));
            painter.add(egui::Shape::line(pts, egui::Stroke::new(1.0_f32, color)));
        }
    }
}

/// The editor's toolbar entry: the server's name and state, its menu, and
/// the file's problems (a click: the next one).
pub fn toolbar(ui: &mut egui::Ui, st: &LspStatus, can_back: bool, act: &mut Option<LspDo>) {
    let (dot, color) = if st.ended {
        ("\u{25cb}", theme::text_faint())
    } else if st.busy || !st.ready {
        ("\u{25d4}", theme::text_dim())
    } else {
        ("\u{25cf}", theme::success())
    };
    // Ended: why, in short, where it is seen (the whole in its menu).
    let label = if st.ended {
        let short: String = st.words.split(" — ").next().unwrap_or("").chars().take(60).collect();
        format!("{dot} {}: {short}", st.name)
    } else {
        format!("{dot} {}", st.name)
    };
    let r = ui.menu_button(RichText::new(label).size(12.0).color(if st.ended { theme::warn() } else { color }), |ui| {
        ui.set_max_width(420.0);
        ui.label(RichText::new(&st.words).size(11.5).color(if st.ended { theme::warn() } else { theme::text_dim() }));
        ui.separator();
        if ui.add_enabled(st.ready, egui::Button::new("Go to definition").shortcut_text("F12, Ctrl+click")).clicked() {
            *act = Some(LspDo::Definition(None));
            ui.close_menu();
        }
        if ui.add_enabled(st.ready, egui::Button::new("Find references").shortcut_text("Shift+F12")).clicked() {
            *act = Some(LspDo::References);
            ui.close_menu();
        }
        if ui.button("Outline").on_hover_text("the file's symbols, in the side panel").clicked() {
            *act = Some(LspDo::Outline);
            ui.close_menu();
        }
        if ui.add_enabled(can_back, egui::Button::new("Go back").shortcut_text("Ctrl+Alt+-")).clicked() {
            *act = Some(LspDo::Nav(true));
            ui.close_menu();
        }
        if ui.add_enabled(st.errors + st.warnings > 0 || !st.diags.is_empty(), egui::Button::new("Next problem").shortcut_text("F8")).clicked() {
            *act = Some(LspDo::Problem(true));
            ui.close_menu();
        }
        ui.separator();
        if let Some(sid) = st.sid {
            if ui.button(if st.ended { "Start again" } else { "Restart the server" }).clicked() {
                *act = Some(LspDo::Restart(sid));
                ui.close_menu();
            }
        }
        if ui.button("Language servers…").on_hover_text("which server each language uses, its arguments and settings, and what servers said").clicked() {
            *act = Some(LspDo::Settings);
            ui.close_menu();
        }
    });
    r.response.on_hover_text(format!("language server: {}", st.words));
    if !st.diags.is_empty() {
        let mut job = egui::text::LayoutJob::default();
        let fmt = |c| egui::TextFormat { font_id: egui::FontId::proportional(12.0), color: c, ..Default::default() };
        job.append(&format!("\u{2716} {}", st.errors), 0.0, fmt(if st.errors > 0 { theme::error() } else { theme::text_faint() }));
        job.append(&format!("  \u{26a0} {}", st.warnings), 0.0, fmt(if st.warnings > 0 { theme::warn() } else { theme::text_faint() }));
        let others = st.diags.len() - st.errors - st.warnings;
        if others > 0 {
            job.append(&format!("  \u{2139} {others}"), 0.0, fmt(theme::text_dim()));
        }
        if ui.add(egui::Button::new(job).frame(false)).on_hover_text("errors, warnings and notes the server found · click: the next one (F8; Shift+F8 the one before)").clicked() {
            *act = Some(LspDo::Problem(true));
        }
    }
}

/// The Language servers page of Settings: whose settings are shown (all
/// hosts, or one), the language being edited, a server's log shown, a
/// program's --help.
#[derive(Default)]
pub struct LspPage {
    host: String,
    edit: Option<LspEdit>,
    log: Option<u64>,
    /// A program's --help: what it said, once it has (run on a thread).
    help: Option<(String, Arc<std::sync::Mutex<Option<String>>>)>,
}

struct LspEdit {
    lang: &'static str,
    command: String,
    args: String,
    settings: String,
    error: Option<String>,
}

/// Arguments as typed: split at spaces, "quoted" ones kept whole.
pub fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in s.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    out.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if any {
        out.push(cur);
    }
    out
}

pub fn join_args(a: &[String]) -> String {
    a.iter().map(|x| if x.is_empty() || x.contains(char::is_whitespace) { format!("\"{x}\"") } else { x.clone() }).collect::<Vec<_>>().join(" ")
}

/// A program's `--help` on this PC, five seconds at most.
fn program_help(program: &str) -> String {
    let Some(path) = lsp::find_program(program) else { return format!("{program}: not found on this PC") };
    let mut cmd = std::process::Command::new(&path);
    cmd.arg("--help").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    // (A group of its own: kill_tree ends it, not weft's.)
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let Ok(child) = cmd.spawn() else { return format!("{}: could not be run", path.display()) };
    let (tx, rx) = std::sync::mpsc::channel();
    let pid = child.id();
    std::thread::spawn(move || {
        let _ = tx.send(child.wait_with_output());
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(o)) => {
            let mut t = String::from_utf8_lossy(&o.stdout).into_owned();
            t.push_str(&String::from_utf8_lossy(&o.stderr));
            let t = t.trim().to_string();
            if t.is_empty() { format!("{} --help said nothing", path.display()) } else { t }
        }
        _ => {
            // Asked, then made to (not yet waited for: its number is its own).
            weft_core::pty::kill_tree(pid);
            if rx.recv_timeout(Duration::from_secs(2)).is_err() {
                weft_core::pty::kill_tree_now(pid);
            }
            format!("{} --help gave no answer in 5 s (it may be waiting for LSP on its input: such a server takes no --help)", path.display())
        }
    }
}

impl App {
    pub fn settings_lsp(&mut self, ui: &mut egui::Ui, page: &mut LspPage) {
        let note = |ui: &mut egui::Ui, s: &str| {
            ui.label(RichText::new(s).size(11.5).color(theme::text_faint()));
        };
        let mut restart: Option<u64> = None;
        let mut stop: Option<u64> = None;
        let hosts: Vec<String> = self.model.settings.profiles.iter().map(|p| p.name.clone()).collect();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.checkbox(&mut self.model.settings.lsp.enabled, "Use language servers in the editor");
            note(ui, "A language server is a program that knows a language: where a name is defined, where it is used, what is wrong. weft starts the one for a file's language when the file is opened, in its project's folder, on the host the file is on (a remote host's runs there, through weft's connection). weft installs none: each is found on PATH, the login shell's PATH and the usual install folders.");
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Settings for");
                let shown = if page.host.is_empty() { "all hosts".to_string() } else { page.host.clone() };
                egui::ComboBox::from_id_salt("lsp-host").selected_text(shown).show_ui(ui, |ui| {
                    if ui.selectable_label(page.host.is_empty(), "all hosts").clicked() {
                        page.host.clear();
                        page.edit = None;
                    }
                    for h in &hosts {
                        if ui.selectable_label(&page.host == h, h).clicked() {
                            page.host = h.clone();
                            page.edit = None;
                        }
                    }
                });
            });
            if !page.host.is_empty() {
                note(ui, "What is set here for this host goes over what is set for all hosts.");
            }
            ui.add_space(4.0);
            let host_local = page.host.is_empty() || self.profile(&page.host).is_local();
            let ls = &mut self.model.settings.lsp;
            // (The checkbox before each name, the button after the command.)
            let names_w = crate::widgets::widest(ui, lsp::LANGUAGES.iter().map(|l| l.name), 14.0) + 30.0;
            let command_w = (ui.available_width() - names_w - 60.0 - 2.0 * 12.0 - 8.0).max(80.0);
            egui::Grid::new("lsp-langs").num_columns(3).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                for lang in lsp::LANGUAGES {
                    let host = if page.host.is_empty() { "\u{0}" } else { page.host.as_str() };
                    let r = ls.resolve(host, lang);
                    let conf = if page.host.is_empty() { ls.langs.get(lang.id) } else { ls.hosts.get(&page.host).and_then(|m| m.get(lang.id)) }.cloned().unwrap_or_default();
                    let mut on = conf.enabled.unwrap_or(r.enabled || !ls.enabled);
                    if ui.checkbox(&mut on, lang.name).changed() {
                        let map = if page.host.is_empty() { &mut ls.langs } else { ls.hosts.entry(page.host.clone()).or_default() };
                        let c = map.entry(lang.id.to_string()).or_default();
                        c.enabled = if on && page.host.is_empty() { None } else { Some(on) };
                        if c.is_empty() {
                            map.remove(lang.id);
                        }
                        ls.hosts.retain(|_, m| !m.is_empty());
                    }
                    let set = !conf.command.is_empty() || conf.args.is_some() || !conf.settings.is_null();
                    let shown = if conf.command.is_empty() {
                        let alts: Vec<String> = r.cmds.iter().map(|c| join_args(c)).collect();
                        format!("auto: {}", alts.join("  |  "))
                    } else {
                        join_args(&r.cmds[0])
                    };
                    crate::widgets::cell(ui, command_w, egui::Label::new(RichText::new(shown).monospace().size(11.5).color(if set { theme::text() } else { theme::text_faint() })).truncate())
                        .on_hover_text("the programs tried in order, each with its arguments: the first found is started");
                    if ui.button(if set { "Edit…" } else { "Set…" }).clicked() {
                        page.edit = Some(LspEdit {
                            lang: lang.id,
                            command: conf.command.clone(),
                            args: conf.args.as_ref().map(|a| join_args(a)).unwrap_or_default(),
                            settings: if conf.settings.is_null() { String::new() } else { serde_json::to_string_pretty(&conf.settings).unwrap_or_default() },
                            error: None,
                        });
                        page.help = None;
                    }
                    ui.end_row();
                }
            });
            if let Some(e) = &mut page.edit {
                let lang = lsp::language(e.lang).unwrap();
                ui.add_space(8.0);
                egui::Frame::group(ui.style()).show(ui, |ui| {
                    ui.label(RichText::new(format!("{} on {}", lang.name, if page.host.is_empty() { "all hosts" } else { &page.host })).strong());
                    let default_cmd = lang.servers[0].0;
                    let known = |p: &str| {
                        let stem = p.rsplit(['/', '\\']).next().unwrap_or(p);
                        known_args(stem.strip_suffix(".exe").or_else(|| stem.strip_suffix(".cmd")).unwrap_or(stem))
                    };
                    egui::Grid::new("lsp-edit").num_columns(2).spacing(vec2(10.0, 6.0)).show(ui, |ui| {
                        ui.label("Program");
                        crate::widgets::field(ui, TextEdit::singleline(&mut e.command).hint_text(format!("auto: {}", lang.servers.iter().map(|s| s.0).collect::<Vec<_>>().join(", "))).desired_width(340.0));
                        ui.end_row();
                        ui.label("Arguments");
                        let program = if e.command.trim().is_empty() { default_cmd.to_string() } else { e.command.trim().to_string() };
                        let hint = join_args(&known(&program));
                        crate::widgets::field(ui, TextEdit::singleline(&mut e.args).hint_text(if hint.is_empty() { "(none)".to_string() } else { hint }).desired_width(340.0));
                        ui.end_row();
                    });
                    note(ui, "Empty: as weft knows it. A server talks to weft on its standard input and output; the arguments weft knows for each make it do that (\"--stdio\", \"start\", or none for those that always do). Change them for options of the server's own, or for a server weft does not know.");
                    ui.label("Its settings (JSON)");
                    crate::widgets::field(ui, TextEdit::multiline(&mut e.settings).code_editor().desired_rows(4).desired_width(f32::INFINITY).hint_text("{\"rust-analyzer\": {\"cargo\": {\"features\": \"all\"}}}"));
                    note(ui, "As the server's documentation names them: given when it asks for them. \"initializationOptions\" in them is sent as it starts.");
                    if let Some(err) = &e.error {
                        ui.colored_label(theme::error(), err);
                    }
                    ui.horizontal(|ui| {
                        let mut apply = ui.button("Apply").on_hover_text("the servers of this language start again with it").clicked();
                        if ui.button("As weft has it").on_hover_text("clear what is set here").clicked() {
                            e.command.clear();
                            e.args.clear();
                            e.settings.clear();
                            apply = true;
                        }
                        if ui.button("Close").clicked() {
                            page.help = None;
                            e.error = Some(String::new());
                        }
                        let program = if e.command.trim().is_empty() { default_cmd.to_string() } else { e.command.trim().to_string() };
                        let local = page.host.is_empty() || host_local;
                        if ui.add_enabled(local, egui::Button::new(format!("{program} --help"))).on_hover_text("what the program takes, as it says (run on this PC); on a remote host run it in a terminal there").clicked() {
                            let said = Arc::new(std::sync::Mutex::new(None));
                            let (out, p, ctx) = (said.clone(), program.clone(), ui.ctx().clone());
                            std::thread::spawn(move || {
                                let h = program_help(&p);
                                if let Ok(mut o) = out.lock() {
                                    *o = Some(h);
                                }
                                ctx.request_repaint();
                            });
                            page.help = Some((program.clone(), said));
                        }
                        if apply {
                            let settings = if e.settings.trim().is_empty() { Ok(Value::Null) } else { serde_json::from_str::<Value>(&e.settings) };
                            match settings {
                                Err(err) => e.error = Some(format!("its settings are not valid JSON: {err}")),
                                Ok(v) if !v.is_null() && !v.is_object() => e.error = Some("its settings are to be a JSON object: { … }".into()),
                                Ok(v) => {
                                    let map = if page.host.is_empty() { &mut ls.langs } else { ls.hosts.entry(page.host.clone()).or_default() };
                                    let c = map.entry(lang.id.to_string()).or_default();
                                    c.command = e.command.trim().to_string();
                                    c.args = (!e.args.trim().is_empty()).then(|| split_args(&e.args));
                                    c.settings = v;
                                    if c.is_empty() {
                                        map.remove(lang.id);
                                    }
                                    ls.hosts.retain(|_, m| !m.is_empty());
                                    e.error = None;
                                }
                            }
                        }
                    });
                    note(ui, &format!("Not installed? {}", lang.install));
                    if let Some((p, h)) = &page.help {
                        ui.label(RichText::new(format!("{p} --help")).strong());
                        let h = h.lock().ok().and_then(|h| h.clone()).unwrap_or_else(|| "running…".into());
                        egui::ScrollArea::vertical().id_salt("lsp-help").max_height(200.0).show(ui, |ui| {
                            let mut t = h.as_str();
                            crate::widgets::field(ui, TextEdit::multiline(&mut t).code_editor().desired_width(f32::INFINITY));
                        });
                    }
                });
                if e.error.as_deref() == Some("") {
                    page.edit = None;
                }
            }
            ui.add_space(10.0);
            ui.label(RichText::new("Running").strong());
            if self.model.lsp.servers.is_empty() {
                note(ui, "None: a server starts when a file of its language is opened.");
            }
            for s in &self.model.lsp.servers {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let (dot, color) = match &s.state {
                        State::Ready if s.progress.is_empty() => ("\u{25cf}", theme::success()),
                        State::Ready | State::Starting => ("\u{25d4}", theme::text_dim()),
                        State::Ended(_) => ("\u{25cb}", theme::text_faint()),
                    };
                    ui.label(RichText::new(format!("{dot} {}", s.name())).color(color));
                    ui.label(RichText::new(format!("{} · {}:{}", s.lang.name, s.host, weft_core::shown(&s.root))).size(11.5).color(theme::text_dim()));
                    let words = match &s.state {
                        State::Starting => "starting…".to_string(),
                        State::Ready => s.progress.values().next().cloned().unwrap_or_else(|| "ready".into()),
                        State::Ended(why) => why.clone(),
                    };
                    ui.label(RichText::new(words).size(11.5).color(if matches!(s.state, State::Ended(_)) { theme::warn() } else { theme::text_faint() }));
                });
                if !s.command.is_empty() {
                    ui.label(RichText::new(join_args(&s.command)).monospace().size(11.0).color(theme::text_faint()));
                }
                ui.horizontal(|ui| {
                    let ended = matches!(s.state, State::Ended(_));
                    if ui.small_button(if ended { "Start again" } else { "Restart" }).clicked() {
                        restart = Some(s.sid);
                    }
                    if !ended && ui.small_button("Stop").on_hover_text("until a file of its is opened again, or it is started again here").clicked() {
                        stop = Some(s.sid);
                    }
                    let showing = page.log == Some(s.sid);
                    if ui.small_button(if showing { "Hide what it said".to_string() } else { format!("What it said ({})", s.log.len()) }).clicked() {
                        page.log = if showing { None } else { Some(s.sid) };
                    }
                });
                if page.log == Some(s.sid) {
                    let text: String = s.log.iter().rev().take(500).rev().cloned().collect::<Vec<_>>().join("\n");
                    egui::ScrollArea::vertical().id_salt(("lsp-log", s.sid)).max_height(220.0).stick_to_bottom(true).show(ui, |ui| {
                        let mut t = text.as_str();
                        crate::widgets::field(ui, TextEdit::multiline(&mut t).code_editor().desired_width(f32::INFINITY));
                    });
                }
            }
        });
        if let Some(sid) = restart {
            self.lsp_restart(sid);
        }
        if let Some(sid) = stop {
            self.lsp_stop(sid);
            // Not started again for its files until they are opened again.
        }
    }
}

pub struct LspStatus {
    pub sid: Option<u64>,
    pub name: String,
    pub words: String,
    pub ready: bool,
    pub ended: bool,
    pub busy: bool,
    pub errors: usize,
    pub warnings: usize,
    pub diags: Arc<Vec<DiagMark>>,
}

/// The most a hover takes until it is made another size, in columns and
/// lines of the editor's font: a library's documentation read without
/// first making the box bigger (80 by 20 was small on a big screen).
pub const HOVER_SIZE: [f32; 2] = [120.0, 36.0];

/// What a hover was laid out for: its text, the font's size, the theme,
/// the grammars there or not.
type HoverKey = (String, u32, usize, bool);

/// A hover's part: words or code laid out, or a rule across it.
#[derive(Clone, Debug)]
enum HoverPart {
    Text(egui::text::LayoutJob),
    Rule,
}

/// A hover's markdown laid out as read (as VS Code's): headings bold and
/// bigger, a paragraph's lines run together (two spaces or `\` at a
/// line's end break it), list items each on its line with a bullet or its
/// number, `---` a rule, inline code, bold, italic and links as the
/// editor's markdown draws them, their marks left out, `\_` escapes as
/// `_`. Code blocks colored as the editor colors them (by the fence's
/// language, else the file's, `ext`: rustdoc's "ignore", "no_run" are the
/// file's), paired as the editor's markdown pairs them (``` or ~~~,
/// closed by a bare one of the same kind), one not closed going on to the
/// end. Code in `mono`, words at its size.
fn hover_parts(text: &str, ext: &str, mono: egui::FontId) -> Vec<HoverPart> {
    use egui::text::LayoutJob;
    let size = mono.size;
    let all: Vec<&str> = text.lines().collect();
    let mut blocks = crate::md::fence_blocks(&all, None);
    let fence = |l: &str| l.trim().starts_with("```") || l.trim().starts_with("~~~");
    if let Some(open) = (blocks.last().map_or(0, |b| b.1 + 1)..all.len()).find(|&i| fence(all[i])) {
        blocks.push((open, all.len()));
    }
    // The words between code blocks, line by line as they will be shown:
    // a heading (its level), a list item (its depth and mark) or a
    // paragraph; None a gap (a blank line).
    enum Line {
        Heading(usize, String),
        Item(usize, String, String),
        Para(String),
    }
    let mut parts = Vec::new();
    let mut words: Vec<Option<Line>> = Vec::new();
    let flush = |words: &mut Vec<Option<Line>>, parts: &mut Vec<HoverPart>| {
        let mut job = LayoutJob::default();
        let plain = |size: f32| egui::TextFormat { font_id: egui::FontId::proportional(size), color: theme::text(), ..Default::default() };
        let mut gap = false;
        for line in words.drain(..) {
            let Some(line) = line else {
                gap = !job.is_empty();
                continue;
            };
            if !job.is_empty() {
                job.append("\n", 0.0, plain(size));
                // (A blank line: a short gap, not a whole line.)
                if gap {
                    job.append("\n", 0.0, plain(size * 0.4));
                }
            }
            gap = false;
            match line {
                Line::Heading(level, t) => crate::md::inline_rendered(&mut job, &t, size * [1.3, 1.2, 1.1].get(level - 1).copied().unwrap_or(1.0), true),
                Line::Item(depth, mark, t) => {
                    job.append(&format!("{mark} "), size * 1.2 * depth as f32, egui::TextFormat { color: theme::text_dim(), ..plain(size) });
                    crate::md::inline_rendered(&mut job, &t, size, false);
                }
                Line::Para(t) => crate::md::inline_rendered(&mut job, &t, size, false),
            }
        }
        if !job.is_empty() {
            parts.push(HoverPart::Text(job));
        }
    };
    let mut code: Option<(crate::highlight::Lines, Vec<&str>)> = None;
    // (The line before ended its paragraph; it was quoted.)
    let (mut broken, mut was_quoted) = (true, false);
    for (i, raw) in all.iter().enumerate() {
        if let Some(&(open, _)) = blocks.iter().find(|b| b.0 == i) {
            flush(&mut words, &mut parts);
            let lang = crate::highlight::ext_of_lang(all[open].trim().trim_start_matches(['`', '~']));
            code = Some((crate::highlight::Lines::new(if crate::highlight::knows(&lang) { &lang } else { ext }, ""), Vec::new()));
            continue;
        }
        if blocks.iter().any(|b| b.1 == i) {
            if let Some((hl, lines)) = code.take() {
                parts.extend(code_job(hl, &lines, &mono).map(HoverPart::Text));
            }
            continue;
        }
        if let Some((_, lines)) = code.as_mut() {
            lines.push(raw);
            continue;
        }
        let t = raw.trim();
        let hard = raw.ends_with("  ") || raw.ends_with('\\');
        let t = t.strip_suffix('\\').unwrap_or(t).trim_end();
        // A quote's lines, their marks left out, a paragraph of their own.
        let quoted = t.starts_with('>');
        let t = t.strip_prefix('>').map_or(t, str::trim_start);
        if quoted != was_quoted {
            broken = true;
        }
        was_quoted = quoted;
        let rule = t.len() >= 3 && ['-', '*', '_'].iter().any(|&c| t.chars().all(|x| x == c || x == ' ') && t.chars().filter(|&x| x == c).count() >= 3);
        let heading = t.find(|c| c != '#').filter(|&n| (1..=6).contains(&n) && t[n..].starts_with(' ')).map(|n| (n, t[n..].trim().trim_end_matches('#').trim_end()));
        let indent = raw.len() - raw.trim_start().len();
        let bullet = ["- ", "* ", "+ "].iter().find(|m| t.starts_with(**m)).map(|_| ("\u{2022}".to_string(), &t[2..]));
        let number = t.find(|c: char| !c.is_ascii_digit()).filter(|&n| n > 0 && n <= 9 && (t[n..].starts_with(". ") || t[n..].starts_with(") "))).map(|n| (format!("{}.", &t[..n]), &t[n + 2..]));
        if t.is_empty() {
            if !matches!(words.last(), Some(None)) {
                words.push(None);
            }
            broken = true;
        } else if rule {
            flush(&mut words, &mut parts);
            parts.push(HoverPart::Rule);
            broken = true;
        } else if let Some((level, h)) = heading {
            words.push(Some(Line::Heading(level, h.to_string())));
            broken = true;
        } else if let Some((mark, rest)) = bullet.or(number) {
            words.push(Some(Line::Item(indent / 2, mark, rest.trim().to_string())));
            broken = hard;
        } else {
            match words.last_mut() {
                Some(Some(Line::Para(p) | Line::Item(_, _, p))) if !broken => {
                    p.push(' ');
                    p.push_str(t);
                }
                _ => words.push(Some(Line::Para(t.to_string()))),
            }
            broken = hard;
        }
    }
    flush(&mut words, &mut parts);
    if let Some((hl, lines)) = code.take() {
        parts.extend(code_job(hl, &lines, &mono).map(HoverPart::Text));
    }
    // (No rule at either end: nothing to part.)
    while matches!(parts.last(), Some(HoverPart::Rule)) {
        parts.pop();
    }
    while matches!(parts.first(), Some(HoverPart::Rule)) {
        parts.remove(0);
    }
    parts
}

/// A hover's text as shown, its parts a blank line apart (what Copy all
/// gives).
fn hover_plain(parts: &[HoverPart]) -> String {
    parts.iter().filter_map(|p| if let HoverPart::Text(j) = p { Some(j.text.replace('\u{a0}', " ")) } else { None }).collect::<Vec<_>>().join("\n\n")
}

/// A code block's lines colored by `hl`, the blank ones at its ends left
/// out (none left: no block).
fn code_job(mut hl: crate::highlight::Lines, lines: &[&str], font: &egui::FontId) -> Option<egui::text::LayoutJob> {
    let mut job = egui::text::LayoutJob::default();
    let format = |color: egui::Color32, italics: bool| egui::TextFormat { font_id: font.clone(), color, italics, ..Default::default() };
    let spans: Vec<_> = lines.iter().map(|l| hl.line(l)).collect();
    let first = lines.iter().position(|l| !l.trim().is_empty())?;
    let last = lines.iter().rposition(|l| !l.trim().is_empty()).map_or(first, |i| i + 1);
    for (n, (line, spans)) in lines[first..last].iter().zip(&spans[first..last]).enumerate() {
        if n > 0 {
            job.append("\n", 0.0, format(theme::text(), false));
        }
        let mut at = 0;
        for &(a, b, color, italics) in spans {
            if a > at {
                job.append(&line[at..a], 0.0, format(theme::text(), false));
            }
            job.append(&line[a..b], 0.0, format(color, italics));
            at = b;
        }
        if at < line.len() {
            job.append(&line[at..], 0.0, format(theme::text(), false));
        }
    }
    Some(job)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of a hover's parts (a rule as "---") and the format at a
    /// word.
    fn shown(parts: &[HoverPart]) -> String {
        parts.iter().map(|p| if let HoverPart::Text(j) = p { j.text.clone() } else { "---".into() }).collect::<Vec<_>>().join("\n|")
    }
    fn format_at<'a>(parts: &'a [HoverPart], word: &str) -> &'a egui::TextFormat {
        parts
            .iter()
            .find_map(|p| match p {
                HoverPart::Text(j) => j.text.find(word).map(|at| &j.sections.iter().find(|s| s.byte_range.contains(&at)).unwrap().format),
                HoverPart::Rule => None,
            })
            .unwrap_or_else(|| panic!("{word} not shown"))
    }

    /// A hover's code is colored as the editor's (by the fence's language,
    /// else the file's), its fences and the blank lines at its ends left
    /// out; the words after it in the text's color.
    #[test]
    fn a_hover_colors_its_code() {
        let font = egui::FontId::monospace(13.0);
        for (text, ext) in [("\n```python\ndef f(x): return 1\n```\nDoc words\n\n", "txt"), ("```\ndef f(x): return 1\n```\nDoc words", "py")] {
            let parts = hover_parts(text, ext, font.clone());
            assert_eq!(shown(&parts), "def f(x): return 1\n|Doc words", "{text:?}");
            assert_ne!(format_at(&parts, "def").color, theme::text(), "{text:?}: the keyword colored");
            assert_eq!(format_at(&parts, "def").font_id, font, "{text:?}: code in the code's font");
            assert_eq!(format_at(&parts, "Doc").color, theme::text(), "{text:?}: the words in the text's color");
        }
        // No fence: words, not code.
        let parts = hover_parts("def f", "py", font.clone());
        assert_eq!(format_at(&parts, "def").color, theme::text());
        // rustdoc's "ignore" (no language): the file's; ~~~ as ```; a
        // fence with a language inside a block is its text; one not
        // closed goes on to the end.
        let parts = hover_parts("```ignore\nfn f() {}\n```\nwords\n~~~\nlet x = 1;\n~~~\nmore\n````md\n```rust\n````\n```\nfn g", "rs", font.clone());
        assert_eq!(shown(&parts), "fn f() {}\n|words\n|let x = 1;\n|more\n|```rust\n|fn g");
        for word in ["fn f", "let", "fn g"] {
            assert_ne!(format_at(&parts, word).color, theme::text(), "{word} colored");
        }
        for word in ["words", "more"] {
            assert_eq!(format_at(&parts, word).color, theme::text(), "{word} in the text's color");
        }
        // Non-ASCII text and a server's CRLF lines.
        let parts = hover_parts("  설명 é\r\n```python\r\ns = \"한\"\r\n```\r\n", "txt", font);
        assert_eq!(shown(&parts), "설명 é\n|s = \"한\"");
    }

    /// A hover's markdown as read (clangd's, rust-analyzer's): a heading
    /// bold and bigger, inline code in the code's font without its marks,
    /// `---` a rule, list items with bullets, a paragraph's lines run
    /// together, escapes as what they escape, bold and italic.
    #[test]
    fn a_hover_reads_as_markdown() {
        let font = egui::FontId::monospace(13.0);
        let clangd = "### function `dnrt_coro_release`  \nprovided by `\"include/dnrt/coro.h\"`  \n\n---\n→ `void`  \nParameters:  \n- `dnrt_coro_t * coro (aka struct __dnrt_coro *)`\n\nFrees the locals of @coro, which has ended\nor been dropped, and the memory of its children  \n\n---\n```cpp\nvoid dnrt_coro_release(dnrt_coro_t *coro)\n```";
        let parts = hover_parts(clangd, "c", font.clone());
        let text = shown(&parts);
        assert_eq!(
            text,
            "function dnrt_coro_release\nprovided by \"include/dnrt/coro.h\"\n|---\n|→ void\nParameters:\n• dnrt_coro_t * coro (aka struct __dnrt_coro *)\n\nFrees the locals of @coro, which has ended or been dropped, and the memory of its children\n|---\n|void dnrt_coro_release(dnrt_coro_t *coro)"
        );
        assert!(!text.contains('`') && !text.contains("###"), "no marks left: {text}");
        let heading = format_at(&parts, "function");
        assert!(heading.font_id.size > 13.0 && heading.font_id.family == egui::FontFamily::Name(crate::md::BOLD_FONT.into()), "the heading bold and bigger: {heading:?}");
        assert_eq!(format_at(&parts, "dnrt_coro_t").font_id.family, egui::FontFamily::Monospace, "inline code in the code's font");
        assert_eq!(format_at(&parts, "Frees").font_id.family, egui::FontFamily::Proportional, "words in the words' font");
        assert_eq!(format_at(&parts, "• ").color, theme::text_dim(), "the bullet");
        // A blank line: a short gap (a line in a small font), not a whole line.
        let gap = format_at(&parts, "\n\nFrees");
        let gap_at = parts.iter().find_map(|p| if let HoverPart::Text(j) = p { j.text.find("\n\nFrees").map(|at| (j, at + 1)) } else { None }).unwrap();
        let small = &gap_at.0.sections.iter().find(|s| s.byte_range.contains(&gap_at.1)).unwrap().format;
        assert!(gap.font_id.size == 13.0 && small.font_id.size < 13.0, "{gap:?} {small:?}");
        // Escapes, bold, italic, a numbered item nested, a quote's mark.
        let parts = hover_parts("a\\_b \\*c\\* **strong** *soft* x_y_z\n1. one\n  - two\n> quoted", "rs", font);
        assert_eq!(shown(&parts), "a_b *c* strong soft x_y_z\n1. one\n• two\nquoted");
        assert_eq!(format_at(&parts, "strong").font_id.family, egui::FontFamily::Name(crate::md::BOLD_FONT.into()));
        assert!(format_at(&parts, "soft").italics && !format_at(&parts, "x_y_z").italics, "italic, not within a word");
        // Copy all: the text as shown, its parts a blank line apart.
        let parts = hover_parts("### f\n---\n```rust\nfn f() {}\n```", "rs", egui::FontId::monospace(13.0));
        assert_eq!(hover_plain(&parts), "f\n\nfn f() {}");
        // A plain-text hover's indent kept (its spaces as &nbsp;).
        let text = lsp::hover_text(&serde_json::json!({"contents": {"kind": "plaintext", "value": "func f()\n    x := 1"}}));
        let parts = hover_parts(&text, "go", egui::FontId::monospace(13.0));
        assert_eq!(hover_plain(&parts), "func f()\n    x := 1");
    }

    /// Problems follow edits made after the server said them: moved by
    /// text put before them (their line too), left be by an edit after
    /// them, cut to an edit over them.
    #[test]
    fn problems_follow_the_text_as_it_is_edited() {
        let mark = |a: usize, b: usize, line: u32| DiagMark { pieces: vec![(a, b)], line, severity: Severity::Error, message: String::new() };
        let mut d = vec![mark(5, 8, 0), mark(14, 18, 1)];
        follow_edit(&mut d, "word bad\nmore word\n", "x\nword bad\nmore word\n");
        assert_eq!(d, vec![mark(7, 10, 1), mark(16, 20, 2)]);
        follow_edit(&mut d, "x\nword bad\nmore word\n", "x\nword bad\nmore word!\n");
        assert_eq!(d, vec![mark(7, 10, 1), mark(16, 20, 2)]);
        follow_edit(&mut d, "x\nword bad\nmore word!\n", "x\nword ok\nmore word!\n");
        assert_eq!(d, vec![mark(7, 9, 1), mark(15, 19, 2)]);
        follow_edit(&mut d, "same", "same");
        assert_eq!(d, vec![mark(7, 9, 1), mark(15, 19, 2)]);
    }

    /// A definition's file on Windows named as Windows (and weft's Files)
    /// writes it: its drive letter in capitals, the rest as it is.
    #[test]
    fn a_windows_drive_letter_is_in_capitals() {
        assert_eq!(drive_upper("c:/Users/a/b.rs"), "C:/Users/a/b.rs");
        assert_eq!(drive_upper("D:/x"), "D:/x");
        assert_eq!(drive_upper("/home/c:x"), "/home/c:x");
        assert_eq!(drive_upper(""), "");
    }

    /// A language's server as the settings make it: weft's programs with
    /// their arguments; arguments set for all of them; one program set
    /// (a known one's arguments go with it, a path's too); a host's own
    /// over the all-hosts one; off for a language, a host, or all.
    #[test]
    fn a_languages_server_is_as_the_settings_say() {
        let py = lsp::language("python").unwrap();
        let mut s = LspSettings::default();
        let r = s.resolve("h", py);
        assert!(r.enabled);
        assert_eq!(r.cmds[0], ["pyright-langserver", "--stdio"]);
        assert_eq!(r.cmds[2], ["pylsp"]);
        s.langs.insert("python".into(), LspConf { args: Some(vec!["-v".into()]), settings: json!({"python": {"x": 1}}), ..Default::default() });
        let r = s.resolve("h", py);
        assert_eq!((r.cmds[0].clone(), r.settings.clone()), (vec!["pyright-langserver".to_string(), "-v".into()], json!({"python": {"x": 1}})));
        s.langs.insert("python".into(), LspConf { command: r"C:\tools\basedpyright-langserver.cmd".into(), ..Default::default() });
        assert_eq!(s.resolve("h", py).cmds, [[r"C:\tools\basedpyright-langserver.cmd", "--stdio"]]);
        s.hosts.entry("box".into()).or_default().insert("python".into(), LspConf { command: "pylsp".into(), settings: json!({"pylsp": {}}), ..Default::default() });
        let r = s.resolve("box", py);
        assert_eq!((r.cmds, r.settings), (vec![vec!["pylsp".to_string()]], json!({"pylsp": {}})));
        assert_eq!(s.resolve("other", py).cmds[0][0], r"C:\tools\basedpyright-langserver.cmd");
        s.hosts.get_mut("box").unwrap().get_mut("python").unwrap().enabled = Some(false);
        assert!(!s.resolve("box", py).enabled && s.resolve("other", py).enabled);
        s.enabled = false;
        assert!(!s.resolve("other", py).enabled);
        // Saved with only what was set.
        let v = serde_json::to_value(LspSettings::default()).unwrap();
        assert_eq!(v, json!({"enabled": true}));
        let back: LspSettings = serde_json::from_value(json!({"langs": {"rust": {"command": "ra"}}})).unwrap();
        assert!(back.enabled && back.langs["rust"].command == "ra" && back.langs["rust"].args.is_none());
    }
}
