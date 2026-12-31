//! Git, where the files are: the Files tree marks what changed (M A D R ?
//! U, and a dot on a folder with changes in it) and says the branch; the
//! Git tab lists the changes, shows each one's diff, stages and unstages,
//! discards and commits. git runs on the host the files are on (the
//! agent's or this PC's "git" op: no shell, never asking on a terminal,
//! paths taken as they are); what it prints is read here
//! (weft_core::git). Pull, push and fetch, which may ask for a password or
//! a key's passphrase, run in a terminal of that host.

use crate::app::{App, Pending};
use crate::theme;
use egui::{Color32, RichText, ScrollArea, TextEdit, Ui};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};
use weft_core::git::{self, FileStatus, Status, Underway};

mod changes;
mod commit;
mod head;

/// A git command to run: its name, its arguments, its input.
type Act = (String, Vec<String>, Option<String>);

/// The work tree the Git tab shows, as it is this frame.
struct Here<'a> {
    host: &'a str,
    top: &'a str,
    st: &'a Status,
    /// A command of ours running there.
    busy: Option<&'a str>,
    /// A merge, a rebase… in progress.
    underway: Option<Underway>,
}

/// Files that changed alike, under their title.
struct Group {
    title: &'static str,
    staged: bool,
    files: Vec<FileStatus>,
}

fn words(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

/// How often a work tree's state is asked again while it is shown, at the
/// least (a slow one, five times as long as it took).
const FRESH: Duration = Duration::from_secs(3);

/// An answer not come in this long (the agent restarted, its question
/// lost): asked again, and its buttons back.
const LOST: Duration = Duration::from_secs(150);

/// A Discard pressed once waits this long for the second press.
const ARMED: Duration = Duration::from_secs(5);

/// A command of ours running this long: it may be waiting for something
/// (a signing key's passphrase window, a hook); said, and the buttons can
/// be had back.
const SLOW: Duration = Duration::from_secs(10);

/// A key for a list that has the keyboard (the Changes, the Log): as in
/// lazygit and VS Code's lists.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ListKey {
    /// ↑ ↓, PageUp PageDown (by a view's rows), Home End.
    Go(isize),
    First,
    Last,
    /// What a double-click does.
    Enter,
    /// Stage / unstage (the Changes).
    Space,
    /// ← (true) and → (false): what a row has under it folded or opened
    /// (the Log's commit told whole), as a tree's rows are.
    Fold(bool),
}

/// This frame's list key, taken, while `id` has the keyboard (`behind`:
/// a window or a menu is over it, and the keys are theirs). No other key
/// held: Shift+Space is not Space. Esc lets the list go.
pub fn list_key(ui: &Ui, id: egui::Id, page: usize, behind: bool) -> Option<ListKey> {
    use egui::Key;
    if !ui.memory(|m| m.has_focus(id)) || behind || ui.ctx().memory(|m| m.any_popup_open()) {
        return None;
    }
    // The arrows are the list's, as a text field's are (egui moves the
    // keyboard to the next widget on them otherwise).
    ui.memory_mut(|m| m.set_focus_lock_filter(id, egui::EventFilter { vertical_arrows: true, horizontal_arrows: true, ..Default::default() }));
    let page = page.max(1) as isize;
    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
        ui.memory_mut(|m| m.surrender_focus(id));
        return None;
    }
    ui.input_mut(|i| {
        let mut take = |k: Key| {
            let at = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if *key == k && modifiers.is_none()));
            at.map(|p| i.events.remove(p)).is_some()
        };
        Some(if take(Key::ArrowDown) {
            ListKey::Go(1)
        } else if take(Key::ArrowUp) {
            ListKey::Go(-1)
        } else if take(Key::PageDown) {
            ListKey::Go(page)
        } else if take(Key::PageUp) {
            ListKey::Go(-page)
        } else if take(Key::Home) {
            ListKey::First
        } else if take(Key::End) {
            ListKey::Last
        } else if take(Key::Enter) {
            ListKey::Enter
        } else if take(Key::Space) {
            ListKey::Space
        } else if take(Key::ArrowLeft) {
            ListKey::Fold(true)
        } else if take(Key::ArrowRight) {
            ListKey::Fold(false)
        } else {
            return None;
        })
    })
}

/// Where a move goes in a list of `n` from `cur` (none yet: the first).
pub fn list_to(cur: Option<usize>, n: usize, k: ListKey) -> Option<usize> {
    if n == 0 {
        return None;
    }
    Some(match (k, cur) {
        (ListKey::First, _) => 0,
        (ListKey::Last, _) => n - 1,
        (ListKey::Go(_), None) => 0,
        (ListKey::Go(by), Some(c)) => (c as isize + by).clamp(0, n as isize - 1) as usize,
        _ => return None,
    })
}

/// The scroll offset that brings row `to` into a view showing `view`
/// (rows, as last drawn) `view_h` high; None: in view already.
pub fn into_view(to: usize, view: (usize, usize), view_h: f32, row_h: f32) -> Option<f32> {
    if to < view.0 {
        Some(to as f32 * row_h)
    } else if to + 2 >= view.1 {
        Some(((to + 1) as f32 * row_h - view_h + row_h * 0.5).max(0.0))
    } else {
        None
    }
}

#[derive(Default)]
/// What weft knows of git, the same for every window (docs/architecture.md
/// 0.1.1): the work trees of folders, their state, what a command of ours
/// left to do. In `model.git`.
pub struct GitData {
    /// Each work tree's branches, tags and stashes, by (host, top).
    pub refs: HashMap<(String, String), crate::gitrefs_ui::RefsData>,
    /// A folder's work tree, by (host, folder): its top and the folder's
    /// place in it; None, in none.
    roots: HashMap<(String, String), Option<(String, String)>>,
    /// When a folder's work tree is to be asked for (again): asked and
    /// not answered yet, then once its answer could be lost; not to be told
    /// then, a few seconds on. None: not to be asked.
    asked_roots: HashMap<(String, String), Instant>,
    /// Why a folder's work tree could not be told (git missing there, an
    /// ownership it does not trust): said, and asked again later.
    root_errors: HashMap<(String, String), String>,
    /// Each work tree's state, by (host, top).
    repos: HashMap<(String, String), Repo>,
    /// A conflict's file taken from one side: staged (resolved) once that
    /// is done (host, work tree, what, path).
    then_add: Option<(String, String, String, String)>,
}

/// A window's Git tab: what it shows and what is typed and pressed in it.
/// In `win.git`.
#[derive(Default)]
pub struct GitView {
    /// The commit message to be given the keyboard (git_commit from a menu).
    pub focus_message: bool,
    /// The Changes list's row gone to by its keys (path, staged): kept
    /// when its diff no longer is one of the list's (staged since).
    pub files_cursor: Option<(String, bool)>,
    /// The Changes list as last drawn: its rows in view, its height.
    pub files_view: (usize, usize),
    pub files_view_h: f32,
    /// The part of the Git tab shown: the changes or the history.
    pub section: crate::gitlog_ui::Section,
    /// Each work tree's history, by (host, top).
    pub history: HashMap<(String, String), crate::gitlog_ui::History>,
    /// A branch or a tag being named.
    pub naming: Option<crate::gitlog_ui::Naming>,
    /// The Git tab's commit message.
    pub message: String,
    /// A file (its work tree's top, its path) whose changes Discard was
    /// pressed for once, and when: pressed again soon, they go.
    discard: Option<(String, String, Instant)>,
    /// Stage all pressed with conflicts: pressed again, they are taken as
    /// resolved.
    stage_conflicts: Option<Instant>,
    /// Abort (a merge, a rebase…) pressed once, and when.
    abort: Option<Instant>,
    /// The message a commit on its way was given: cleared after it only if
    /// not changed meanwhile.
    committing: Option<String>,
    /// Amend ticked, for this work tree: the next commit changes the last
    /// one. The message typed before (put back when unticked) and the
    /// last commit's, filled in.
    amend: Option<String>,
    amend_saved: String,
    amend_last: Option<String>,
    /// A blame asked for, its work tree not known yet (crate::blame_ui).
    pub blame_wanted: Option<crate::blame_ui::BlameWanted>,
    /// Each work tree's Branches section, by (host, top).
    pub refs: HashMap<(String, String), crate::gitrefs_ui::RefsView>,
}

#[derive(Default)]
struct Repo {
    status: Option<Arc<Status>>,
    at: Option<Instant>,
    /// Asked for, and when (None: not now).
    asking: Option<Instant>,
    /// How long the last asking took.
    took: Duration,
    /// Changed by a command of ours since the asking now on its way began:
    /// its answer is old, and asked again.
    stale: bool,
    error: Option<String>,
    /// A command of ours running there (stage, commit…): its name, since.
    busy: Option<(String, Instant)>,
    /// The state was cut (a huge list): said.
    cut: bool,
    /// Its git folder (where a merge or a rebase in progress shows).
    git_dir: Option<String>,
    /// A merge, a rebase… in progress there.
    underway: Option<Underway>,
}

/// A folder's work tree as Files shows it.
pub struct FolderGit {
    /// The folder Files shows, and its place in the work tree.
    dir: String,
    prefix: String,
    pub top: String,
    pub status: Arc<Status>,
}

impl FolderGit {
    /// The work tree's path for a path under the folder shown.
    pub fn rel(&self, path: &str) -> Option<String> {
        let r = rel_in(&self.dir, path)?;
        Some(format!("{}{}", self.prefix, r))
    }

    pub fn mark(&self, path: &str, dir: bool) -> Option<char> {
        self.status.mark_of(&self.rel(path)?, dir)
    }
}

/// `path` relative to `base` ("" for itself), or None outside it. On
/// Windows' file systems the case of the letters is no matter.
pub fn rel_in(base: &str, path: &str) -> Option<String> {
    let t = base.trim_end_matches('/');
    let p = path.trim_end_matches('/');
    let drive = t.as_bytes().get(1) == Some(&b':');
    let same = |a: &str, b: &str| if drive { a.eq_ignore_ascii_case(b) } else { a == b };
    if same(p, t) {
        return Some(String::new());
    }
    let head = p.get(..t.len() + 1)?;
    (same(&head[..t.len()], t) && head.ends_with('/')).then(|| p[t.len() + 1..].to_string())
}

/// The colour for a file's letter.
pub fn mark_color(m: char) -> Color32 {
    match m {
        'M' | 'T' => theme::warn(),
        'A' | '?' => theme::ansi(2),
        'D' | 'U' => theme::error(),
        'R' | 'C' => theme::ansi(4),
        _ => theme::text_faint(),
    }
}

/// What the letter means, said on hover.
pub fn mark_meaning(m: char) -> &'static str {
    match m {
        'M' => "modified",
        'T' => "type changed",
        'A' => "added",
        '?' => "untracked (new, not added)",
        'D' => "deleted",
        'U' => "in conflict",
        'R' => "renamed",
        'C' => "copied",
        _ => "has changes in it",
    }
}

#[cfg(test)]
impl GitData {
    /// How many work trees have a command of ours running.
    pub fn repos_busy(&self) -> usize {
        self.repos.values().filter(|r| r.busy.is_some()).count()
    }
}

impl App {
    /// The state of `paths` in the work tree `top` as last asked, to tell a
    /// change by (crate::diffview).
    pub fn git_seen(&self, host: &str, top: &str, paths: &[String]) -> String {
        self.model.git.repos.get(&(host.to_string(), top.to_string())).and_then(|r| r.status.as_ref()).map(|s| crate::diffview::seen_of(s, paths)).unwrap_or_default()
    }
}

/// A changed file's diff, as the list it is in shows it: staged, new, or
/// in the work tree (a rename's both paths; a conflict's, both sides').
fn diff_spec_of(f: &FileStatus, staged: bool) -> crate::diffview::DiffSpec {
    use crate::diffview::DiffSpec;
    let paths: Vec<String> = std::iter::once(f.path.clone()).chain(f.from.clone()).collect();
    if f.untracked {
        DiffSpec::Untracked(f.path.clone())
    } else if staged {
        DiffSpec::Staged(paths)
    } else {
        DiffSpec::Work(paths)
    }
}

impl App {
    /// The work tree `dir` on `host` is in, asked once (None meanwhile, and
    /// outside one); asked again when an answer was lost or could not be
    /// had.
    fn git_root(&mut self, host: &str, dir: &str) -> Option<(String, String)> {
        let key = (host.to_string(), dir.trim_end_matches('/').to_string());
        let next = self.model.git.asked_roots.get(&key).copied();
        let known = self.model.git.roots.get(&key).cloned();
        let again = match (next, &known) {
            (None, None) => true,
            (Some(t), _) => Instant::now() >= t,
            _ => false,
        };
        if again {
            self.model.git.asked_roots.insert(key.clone(), Instant::now() + LOST);
            let args: Vec<&str> = git::ROOT_ARGS.to_vec();
            self.request(host, weft_core::agent::Op::Git { dir: dir.to_string(), args: weft_core::agent::strings(args), input: None }, Pending::GitRoot { dir: key.1.clone() });
        }
        known.flatten()
    }

    /// The work tree `dir` is in (and `dir`'s path in it), once git said:
    /// Some(None) outside one; None while asked.
    pub fn git_root_known(&mut self, host: &str, dir: &str) -> Option<Option<(String, String)>> {
        if let Some(r) = self.git_root(host, dir) {
            return Some(Some(r));
        }
        self.model.git.roots.get(&(host.to_string(), dir.trim_end_matches('/').to_string())).cloned()
    }

    /// Amend unticked: the message typed before it put back. The last
    /// commit's, edited, is kept when nothing was typed before; else the
    /// typed one wins (that edit said gone).
    fn amend_off(&mut self) {
        let saved = std::mem::take(&mut self.win.git.amend_saved);
        let edited = self.win.git.amend_last.as_ref().is_some_and(|l| *l != self.win.git.message) && !self.win.git.message.trim().is_empty();
        if !edited || !saved.trim().is_empty() {
            if edited {
                self.toast("Amend off: the message typed before it is back (the last commit's, edited, is not kept)".to_string(), crate::app::ToastKind::Info);
            }
            self.win.git.message = saved;
        }
        (self.win.git.amend, self.win.git.amend_last) = (None, None);
    }

    /// `dir`'s work tree asked of git again now (a blame asked for: an
    /// old error, or "none" from before a git init, not taken as said).
    pub fn git_root_ask_again(&mut self, host: &str, dir: &str) {
        let key = (host.to_string(), dir.trim_end_matches('/').to_string());
        self.model.git.root_errors.remove(&key);
        if self.model.git.roots.get(&key).is_some_and(|r| r.is_none()) {
            self.model.git.roots.remove(&key);
        }
        self.model.git.asked_roots.remove(&key);
    }

    /// Why `dir`'s work tree could not be told, if it could not.
    pub fn git_root_error(&self, host: &str, dir: &str) -> Option<String> {
        self.model.git.root_errors.get(&(host.to_string(), dir.trim_end_matches('/').to_string())).cloned()
    }

    /// The state of the work tree `dir` is in, kept fresh while asked for.
    pub fn git_status_at(&mut self, host: &str, dir: &str) -> Option<FolderGit> {
        let (top, prefix) = self.git_root(host, dir)?;
        let key = (host.to_string(), top.clone());
        let focused = self.model.ctx.input(|i| i.focused);
        let repo = self.model.git.repos.entry(key.clone()).or_default();
        let every = FRESH.max(repo.took * 5);
        let stale = repo.at.is_none_or(|t| t.elapsed() >= every);
        // Lost answers: asked again, buttons back.
        if repo.asking.is_some_and(|t| t.elapsed() > LOST) {
            repo.asking = None;
        }
        if repo.busy.as_ref().is_some_and(|(_, t)| t.elapsed() > LOST) {
            repo.busy = None;
        }
        // Not while the window is not looked at (a remote work tree asked
        // every few seconds for nothing).
        if stale && focused && repo.asking.is_none() && repo.busy.is_none() {
            self.git_refresh(host, &top);
        }
        if focused {
            self.model.ctx.request_repaint_after(every);
        }
        let repo = self.model.git.repos.get(&key)?;
        let status = repo.status.clone()?;
        Some(FolderGit { dir: dir.trim_end_matches('/').to_string(), prefix, top, status })
    }

    pub fn git_refresh(&mut self, host: &str, top: &str) {
        let repo = self.model.git.repos.entry((host.to_string(), top.to_string())).or_default();
        // Not while a command of ours runs there: the state read meanwhile
        // could be from before it ends (shown, and a click landed on a row
        // that moved); its end asks again.
        if repo.asking.is_some() || repo.busy.is_some() {
            return;
        }
        repo.asking = Some(Instant::now());
        repo.stale = false;
        let git_dir = repo.git_dir.clone();
        let args: Vec<&str> = git::STATUS_ARGS.to_vec();
        self.request(host, weft_core::agent::Op::Git { dir: top.into(), args: weft_core::agent::strings(args), input: None }, Pending::GitStatus { top: top.to_string() });
        // A merge, a rebase… in progress: the names in its git folder.
        if let Some(d) = git_dir {
            self.request(host, weft_core::agent::Op::List { path: d.to_string(), hidden: true, ignored: None, mode: false }, Pending::GitUnderway { top: top.to_string() });
        }
    }

    /// Folders listed anew (Files' refresh): their work trees are asked
    /// for again (what was known shown meanwhile).
    pub fn git_forget(&mut self, host: &str) {
        let keys: Vec<_> = self.model.git.roots.keys().filter(|(h, _)| h == host).cloned().collect();
        for k in keys {
            self.model.git.asked_roots.insert(k, Instant::now());
        }
    }

    /// A git command of ours there (stage, commit…), the state asked again
    /// after it.
    /// A command of ours running in that work tree, if one is.
    pub fn git_busy(&self, host: &str, top: &str) -> Option<String> {
        self.model.git.repos.get(&(host.to_string(), top.to_string())).and_then(|r| r.busy.as_ref().map(|b| b.0.clone()))
    }

    /// A command of ours there under way (`what`), or none now: the
    /// buttons that would start another wait meanwhile.
    /// The last commit's message, for Amend: filled in (what was typed
    /// kept to put back when unticked).
    pub fn on_git_last_message(&mut self, host: &str, top: String, ok: bool, r: &Value) {
        let _ = host;
        if self.win.git.amend.as_deref() != Some(top.as_str()) || self.win.git.amend_last.is_some() {
            return;
        }
        if ok && r["code"].as_i64() == Some(0) {
            let last = r["out"].as_str().unwrap_or("").replace("\r\n", "\n").trim_end().to_string();
            // (Typed on meanwhile: theirs kept.)
            if self.win.git.message == self.win.git.amend_saved {
                self.win.git.message = last.clone();
            }
            self.win.git.amend_last = Some(last);
        } else {
            self.win.git.amend = None;
            self.toast("Amend: the last commit's message could not be read".to_string(), crate::app::ToastKind::Error);
        }
    }

    pub fn git_set_busy(&mut self, host: &str, top: &str, what: Option<&str>) {
        let repo = self.model.git.repos.entry((host.to_string(), top.to_string())).or_default();
        repo.busy = what.map(|w| (w.to_string(), Instant::now()));
    }

    /// A git command of ours there with `input` on its stdin (a patch for
    /// git apply), its state and history asked again after it.
    pub fn git_command_input(&mut self, host: &str, top: &str, what: &str, args: Vec<String>, input: String) {
        self.git_run(host, top, what, args, Some(input));
    }

    /// A git command of ours there (the History's menu), its state and
    /// history asked again after it.
    pub fn git_command(&mut self, host: &str, top: &str, what: &str, args: Vec<String>) {
        self.git_run(host, top, what, args, None);
    }

    fn git_run(&mut self, host: &str, top: &str, what: &str, args: Vec<String>, input: Option<String>) {
        let repo = self.model.git.repos.entry((host.to_string(), top.to_string())).or_default();
        repo.busy = Some((what.to_string(), Instant::now()));
        if repo.asking.is_some() {
            repo.stale = true;
        }
        let req = weft_core::agent::Op::Git { dir: top.into(), args, input };
        self.request(host, req, Pending::GitDone { top: top.to_string(), what: what.to_string() });
    }

    /// The agent's answers for these.
    pub fn on_git(&mut self, host: &str, pending: Pending, ok: bool, r: &Value, err: String) {
        let out = r["out"].as_str().unwrap_or("").to_string();
        let code = r["code"].as_i64().unwrap_or(-1);
        let said = r["err"].as_str().unwrap_or("").trim().to_string();
        match pending {
            Pending::GitRoot { dir } => {
                let key = (host.to_string(), dir);
                self.model.git.asked_roots.remove(&key);
                if ok && code == 0 {
                    let root = git::parse_root(&out);
                    if let (Some((top, _)), Some(d)) = (&root, git::git_dir_of(&out)) {
                        self.model.git.repos.entry((host.to_string(), top.clone())).or_default().git_dir = Some(d);
                    }
                    self.model.git.roots.insert(key.clone(), root);
                    self.model.git.root_errors.remove(&key);
                } else if ok && git::not_a_repo(&said) {
                    // Asked again now and then (a git init or a clone in a
                    // terminal there).
                    self.model.git.roots.insert(key.clone(), None);
                    self.model.git.root_errors.remove(&key);
                    self.model.git.asked_roots.insert(key, Instant::now() + Duration::from_secs(30));
                } else {
                    // git missing there, an ownership it does not trust, the
                    // agent not there yet: said, asked again later (not
                    // taken for "in no work tree").
                    let why = if ok { said.lines().last().unwrap_or("git failed").to_string() } else { err };
                    self.model.git.root_errors.insert(key.clone(), why);
                    self.model.git.asked_roots.insert(key, Instant::now() + Duration::from_secs(10));
                }
                self.blame_wanted_now();
            }
            Pending::GitStatus { top } => {
                let key = (host.to_string(), top.clone());
                let repo = self.model.git.repos.entry(key.clone()).or_default();
                repo.took = repo.asking.map(|t| t.elapsed()).unwrap_or_default();
                repo.asking = None;
                repo.at = Some(Instant::now());
                if repo.stale {
                    // A change of ours came between: this answer is old.
                    self.git_refresh(host, &top);
                    return;
                }
                if ok && code == 0 {
                    let st = Arc::new(git::parse_status(&out));
                    // HEAD moved (a commit, pull or checkout in the
                    // terminal): the log shown follows.
                    let moved = repo.status.as_ref().is_some_and(|old| old.oid != st.oid || old.branch != st.branch);
                    repo.status = Some(st.clone());
                    repo.error = None;
                    repo.cut = r["cut"].as_bool().unwrap_or(false);
                    // Its diffs open in tabs follow (asked again when their
                    // files' state changed, or now and then).
                    self.diffs_follow(host, &top, &st);
                    if moved {
                        self.history_moved(host, &top);
                        self.refs_changed(host, &top);
                    }
                } else {
                    repo.error = Some(if ok { said } else { err });
                }
            }
            Pending::GitDone { top, what } => {
                if let Some(repo) = self.model.git.repos.get_mut(&(host.to_string(), top.clone())) {
                    repo.busy = None;
                }
                self.diffs_again(host, &top);
                let sent = if what == "commit" || what == "amend" { self.win.git.committing.take() } else { None };
                if ok && code == 0 {
                    let draft = if what == "amend" {
                        (self.win.git.amend, self.win.git.amend_last) = (None, None);
                        std::mem::take(&mut self.win.git.amend_saved)
                    } else {
                        String::new()
                    };
                    if let Some((_, _, _, path)) = self.model.git.then_add.take_if(|(h, t, w, _)| h == host && *t == top && *w == what) {
                        self.git_run(host, &top, &format!("resolve {path}"), vec!["add".into(), "--".into(), path], None);
                        return;
                    }
                    if sent.is_some_and(|m| m == self.win.git.message) {
                        self.win.git.message = draft;
                    }
                    // Another repository in a folder staged (git adds it as
                    // a bare commit, with a warning only): taken back.
                    let inner: Vec<String> = said.lines().filter_map(|l| l.strip_prefix("warning: adding embedded git repository: ")).map(|p| p.trim().to_string()).collect();
                    if inner.is_empty() {
                        self.toast(format!("git {what}: done"), crate::app::ToastKind::Info);
                    } else {
                        self.toast(format!("git {what}: {} is another git repository, not added (to keep it as a submodule: git submodule add, in a terminal)", inner.join(", ")), crate::app::ToastKind::Error);
                        // (-f: its staged commit differs from the folder and HEAD both;
                        // only the index is touched.)
                        let mut args = vec!["rm".to_string(), "--cached".into(), "-f".into(), "-r".into(), "-q".into(), "--".into()];
                        args.extend(inner);
                        self.git_run(host, &top, "unstage the other repository", args, None);
                    }
                } else {
                    // Its last lines (a hook's, a signing key's say), not one.
                    let why = if ok {
                        let lines: Vec<&str> = said.lines().filter(|l| !l.trim().is_empty()).collect();
                        if lines.is_empty() { "failed".to_string() } else { lines[lines.len().saturating_sub(6)..].join("\n") }
                    } else {
                        err
                    };
                    self.model.git.then_add.take_if(|(h, t, w, _)| h == host && *t == top && *w == what);
                    let hint = if what != "commit" && what != "amend" {
                        ""
                    } else if said.contains("No secret key") || said.contains("secret key not available") || said.contains("no default secret key") {
                        "\n(commits here are signed and git found no key for it: user.signingkey)"
                    } else if said.contains("stopped after") || said.contains("passphrase") || said.contains("pinentry") || said.contains("Inappropriate ioctl") {
                        "\n(a signing key that asks for its passphrase: commit in a terminal)"
                    } else {
                        ""
                    };
                    self.toast(format!("git {what}: {why}{hint}"), crate::app::ToastKind::Error);
                }
                self.git_refresh(host, &top);
                self.history_changed(host, &top);
                self.refs_changed(host, &top);
            }
            Pending::GitUnderway { top } => {
                let names: Vec<String> = r["entries"].as_array().map(|a| a.iter().filter_map(|e| e["n"].as_str().map(String::from)).collect()).unwrap_or_default();
                let key = (host.to_string(), top.clone());
                if !ok {
                    return;
                }
                // rebase-apply: git am's or a rebase's, told by what is in it.
                let git_dir = self.model.git.repos.get(&key).and_then(|r| r.git_dir.clone());
                if let (true, Some(d)) = (names.iter().any(|n| n == "rebase-apply"), git_dir) {
                    self.request(host, weft_core::agent::Op::List { path: format!("{}/rebase-apply", d.trim_end_matches('/')), hidden: true, ignored: None, mode: false }, Pending::GitUnderwayApply { top, names });
                    return;
                }
                if let Some(repo) = self.model.git.repos.get_mut(&key) {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    repo.underway = Underway::of(&names, &[]);
                }
            }
            Pending::GitUnderwayApply { top, names } => {
                let apply: Vec<&str> = r["entries"].as_array().map(|a| a.iter().filter_map(|e| e["n"].as_str()).collect()).unwrap_or_default();
                if let Some(repo) = self.model.git.repos.get_mut(&(host.to_string(), top)) {
                    let names: Vec<&str> = names.iter().map(String::as_str).collect();
                    repo.underway = Underway::of(&names, &apply);
                }
            }
            _ => {}
        }
    }

    /// The Git side tab: the work tree of the folder Files shows.
    pub fn ui_git(&mut self, ui: &mut Ui) {
        let Some((host, dir)) = self.win.side.root.clone() else {
            ui.label(RichText::new("open a folder in Files first").color(theme::text_faint()));
            return;
        };
        let Some(view) = self.git_status_at(&host, &dir) else {
            let none = self.model.git.roots.get(&(host.clone(), dir.trim_end_matches('/').to_string())).is_some_and(|r| r.is_none());
            let msg = match self.git_root_error(&host, &dir) {
                Some(e) => format!("git could not tell: {e}"),
                None if none => format!("{dir} is not in a git work tree"),
                None => "looking…".into(),
            };
            ui.label(RichText::new(msg).color(theme::text_faint()));
            return;
        };
        let (top, st) = (view.top.clone(), view.status.clone());
        let repo = self.model.git.repos.get(&(host.clone(), top.clone()));
        let busy = repo.and_then(|r| r.busy.clone());
        let error = repo.and_then(|r| r.error.clone());
        let cut = repo.is_some_and(|r| r.cut);
        let underway = repo.and_then(|r| r.underway);
        if self.win.git.discard.as_ref().is_some_and(|(_, _, t)| t.elapsed() > ARMED) {
            self.win.git.discard = None;
        }
        if self.win.git.stage_conflicts.is_some_and(|t| t.elapsed() > ARMED) {
            self.win.git.stage_conflicts = None;
        }
        if self.win.git.abort.is_some_and(|t| t.elapsed() > ARMED) {
            self.win.git.abort = None;
        }
        if busy.is_some() || self.win.git.discard.is_some() || self.win.git.stage_conflicts.is_some() || self.win.git.abort.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        let v = Here { host: &host, top: &top, st: &st, busy: busy.as_ref().map(|b| b.0.as_str()), underway };
        self.git_head(ui, &v, busy.as_ref());
        self.git_sections(ui, &host, &top);
        if self.win.git.section == crate::gitlog_ui::Section::History {
            ui.separator();
            self.ui_git_history(ui, &host, &top);
            return;
        }
        if self.win.git.section == crate::gitlog_ui::Section::Refs {
            ui.separator();
            self.ui_git_refs(ui, &host, &top, st.files.is_empty());
            return;
        }
        if let Some(u) = underway {
            self.git_underway(ui, &v, u);
        }
        if let Some(e) = error {
            ui.label(RichText::new(e).size(11.5).color(theme::error()));
        }
        if cut {
            ui.label(RichText::new("git listed more than can be shown: only the first part is here").size(11.5).color(theme::warn()));
        }
        ui.separator();
        let of = |title, staged, is: fn(&FileStatus) -> bool| Group { title, staged, files: st.files.iter().filter(|f| is(f)).cloned().collect() };
        let groups = [of("Conflicts", false, |f| f.conflict), of("Staged", true, |f| f.staged()), of("Changes", false, |f| f.unstaged()), of("Untracked", false, |f| f.untracked)];
        let act = self.git_commit_box(ui, &v, &groups);
        if st.files.is_empty() {
            ui.label(RichText::new("nothing changed").color(theme::text_faint()));
        }
        self.git_changes(ui, &v, &groups, act);
    }

    /// Fetch, pull or push in a terminal of `host` at its prompt (they may
    /// ask for a password or a key's passphrase, and print as they go).
    fn git_in_terminal(&mut self, host: &str, top: &str, cmd: &str) {
        let at_prompt = |a: &App, id: usize| a.model.panes.get(&id).is_some_and(|p| p.host == host && p.term.at_prompt() && !p.exited);
        let id = self.active_pane_id().filter(|id| at_prompt(self, *id)).or_else(|| self.model.panes.keys().copied().find(|id| at_prompt(self, *id)));
        match id {
            Some(id) => {
                let line = format!("git -C {} {cmd}", self.quote_in(id, top));
                self.focus_pane(id);
                self.run_in_pane(id, &line);
            }
            None => self.toast(format!("git {cmd}: open a terminal on {host} at its prompt first (it may ask for a password there)"), crate::app::ToastKind::Info),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list's keys: a move from nothing goes to the first, stays inside
    /// the list; the row gone to is scrolled into view only when out of it.
    #[test]
    fn a_list_moves_by_its_keys() {
        assert_eq!(list_to(None, 5, ListKey::Go(1)), Some(0));
        assert_eq!(list_to(Some(4), 5, ListKey::Go(1)), Some(4), "the last stays");
        assert_eq!(list_to(Some(1), 5, ListKey::Go(-10)), Some(0));
        assert_eq!(list_to(Some(1), 5, ListKey::Last), Some(4));
        assert_eq!(list_to(Some(1), 0, ListKey::First), None);
        assert_eq!(list_to(Some(1), 5, ListKey::Enter), None);
        assert_eq!(into_view(5, (2, 10), 160.0, 20.0), None);
        assert_eq!(into_view(1, (2, 10), 160.0, 20.0), Some(20.0));
        assert!(into_view(12, (2, 10), 160.0, 20.0).is_some_and(|o| o > 100.0));
    }

    /// A path inside a work tree, relative to its top; Windows' drive
    /// paths in any case; outside it, none (a folder that only starts the
    /// same is outside); through the folder's place in the work tree.
    #[test]
    fn a_path_in_a_work_tree() {
        assert_eq!(rel_in("/home/u/proj", "/home/u/proj/src/a.rs").as_deref(), Some("src/a.rs"));
        assert_eq!(rel_in("/home/u/proj/", "/home/u/proj").as_deref(), Some(""));
        assert_eq!(rel_in("/home/u/proj", "/home/u/project/x"), None);
        assert_eq!(rel_in("C:/Work/Proj", "c:/work/proj/src").as_deref(), Some("src"));
        assert_eq!(rel_in("/home/u/proj", "/home/u"), None);
        // Files shows a link into the work tree's src/: its paths are the
        // work tree's.
        let v = FolderGit { dir: "/home/u/link".into(), prefix: "src/".into(), top: "/srv/proj".into(), status: Arc::new(git::parse_status("1 .M N... 100644 100644 100644 a b src/a.rs\0")) };
        assert_eq!(v.rel("/home/u/link/a.rs").as_deref(), Some("src/a.rs"));
        assert_eq!(v.mark("/home/u/link/a.rs", false), Some('M'));
    }
}
