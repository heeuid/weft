//! The side panel's state: the folder shown, what is found in it, a search's lines.

use super::*;

#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub dir: bool,
    pub link: bool,
    pub size: u64,
}

pub struct DirListing {
    pub entries: Vec<DirEntry>,
    pub at: Instant,
    pub error: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
pub enum SideTab {
    Files,
    Blocks,
    History,
    Search,
    Procs,
    Git,
    Outline,
}

/// The part of the side state each side panel has of its own.
#[derive(Clone, Default)]
pub struct SideView {
    pub root: Option<(String, String)>,
    pub follow: bool,
    pub selected: Option<String>,
    pub picked: Vec<String>,
    pub picked_in: (String, String),
    pub band: Option<(egui::Pos2, bool, Vec<String>)>,
}

/// The names (and whether each is a folder) found in a folder, or why
/// none could be (a pattern still being typed).
pub type NamesFound = std::sync::Arc<Result<Vec<(String, bool)>, String>>;

pub struct SideState {
    pub tab: SideTab,
    pub root: Option<(String, String)>,
    pub follow: bool,
    pub expanded: HashSet<(String, String)>,
    pub filter: String,
    pub grep_q: String,
    pub grep_icase: bool,
    pub grep_mode: crate::editfind::MatchMode,
    /// Search hidden files and folders too.
    pub grep_hidden: bool,
    /// And files git ignores.
    pub grep_ignored: bool,
    /// What the last search was asked with: the Search tab searches again
    /// when what is set there is no longer that (typed, a mode or box
    /// changed, another folder), a moment after the last change.
    pub grep_key: Option<GrepKey>,
    /// When it will, and for what.
    pub grep_due: Option<(Instant, GrepKey)>,
    /// Why the last search could not be done (a bad pattern, the host
    /// failed): said under its field.
    pub grep_err: Option<String>,
    /// The search's matcher, made once (its results decided and marked by it).
    pub grep_matcher: Option<std::sync::Arc<crate::find::Matcher>>,
    pub grep_busy: bool,
    /// The last search's number: the answer of one before it (stopped,
    /// or slower) is not shown.
    pub grep_job: u64,
    /// The search going on: its host and when it started (Stop, its time).
    pub grep_on: Option<(String, Instant)>,
    pub grep: Option<Value>,
    pub procs: Option<Result<Vec<Value>, String>>,
    pub procs_at: Option<Instant>,
    pub procs_filter: String,
    pub procs_sort: (usize, bool),
    pub procs_host: String,
    /// Path selected in the file tree (single click); opening needs a double-click.
    /// With Shift, the range's other end.
    pub selected: Option<String>,
    /// The paths picked together (Ctrl+click, Shift+click, a box dragged
    /// in the space below the rows): what a drag, Download, Send to,
    /// Copy paths and Delete take. Empty: the selected one alone.
    pub picked: Vec<String>,
    /// The panel they were picked in (host, root): another shows none.
    pub picked_in: (String, String),
    /// A box being dragged to pick rows: where it started (and whether
    /// Ctrl added to what was picked).
    pub band: Option<(egui::Pos2, bool, Vec<String>)>,
    /// A path typed in the filter: what its host says of it.
    pub goto: Option<GoTo>,
    /// The names found in a folder typed, by what was looked for there
    /// (crate::ui_panels::side::files).
    pub typed_found: Vec<(u64, NamesFound)>,
    /// A path to be shown in the tree ("Show in the tree"; its host, since
    /// when): scrolled to once its row is there (its folders may still be
    /// being listed), then forgotten; forgotten too after a while.
    pub reveal: Option<(String, String, Instant)>,
}

/// A path typed in the Files filter (`/home/me/src`, `~/x`, `C:\Users`):
/// gone to (a folder) or opened (a file), not looked for among the names.
pub struct GoTo {
    pub host: String,
    /// As typed (the `~` filled in, no trailing slash).
    pub path: String,
    pub seen: GoToSeen,
    /// Enter pressed before the answer came: done when it comes.
    pub go: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub enum GoToSeen {
    Asking,
    /// There, a folder (true) or a file; the host's full path of it.
    There(bool, String),
    Missing,
    Failed(String),
}

impl SideState {
    /// A side panel as at start: Files, the search's last modes.
    pub fn fresh(searched: &SearchModes) -> SideState {
        SideState {
            tab: SideTab::Files,
            root: None,
            follow: true,
            expanded: HashSet::new(),
            filter: String::new(),
            goto: None,
            typed_found: Vec::new(),
            reveal: None,
            grep_q: String::new(),
            grep_icase: searched.files_icase,
            grep_mode: searched.files_mode,
            grep_hidden: searched.files_hidden,
            grep_ignored: searched.files_ignored,
            grep_key: None,
            grep_due: None,
            grep_err: None,
            grep_matcher: None,
            grep_busy: false,
            grep_job: 0,
            grep_on: None,
            grep: None,
            procs: None,
            procs_at: None,
            procs_filter: String::new(),
            procs_sort: (3, false),
            procs_host: String::new(),
            selected: None,
            picked: Vec::new(),
            picked_in: Default::default(),
            band: None,
        }
    }
}

/// Search tab: the lines shown at most, and the lines a remote grep may
/// return for a glob or fuzzy search (weft decides which match).
pub const GREP_SHOWN: usize = 500;

/// What a search is asked with: host, folder, mode, text, ignore case,
/// hidden, ignored.
pub type GrepKey = (String, String, crate::editfind::MatchMode, String, bool, bool, bool);

pub const GREP_SCAN: usize = 5000;

/// The last filter run: its inputs and the hits (entry index, matched chars).
pub struct FindResult {
    /// Host, root, the filter typed, the mode chosen, the index's.
    pub key: (String, String, String, crate::find::MatchMode, u64),
    /// The mode it was found in (a full path typed: maybe as it is).
    pub mode: crate::find::MatchMode,
    pub hits: Vec<(usize, Vec<usize>)>,
    pub total: usize,
    pub error: Option<String>,
}

/// Every name under a folder (agent `tree`), for the file panel filter.
pub struct FindIndex {
    /// (relative path, is dir), sorted.
    pub entries: Vec<(String, bool)>,
    /// The same, each its full path (what a typed path is matched with).
    pub full: Vec<(String, bool)>,
    pub truncated: bool,
    /// The folders it could not read: the first of them (relative path,
    /// why), and how many.
    pub unread: Vec<(String, String)>,
    pub unread_n: usize,
    pub at: Instant,
    pub generation: u64,
    /// Made with hidden files, git-ignored files shown: another such list
    /// once that changes, not this one for a minute more.
    pub shown: (bool, bool),
}

impl App {
    /// The terminal moved to `host:cwd`: every side panel following it goes
    /// there, whichever was clicked last (only that one used to, so a click
    /// in a second side panel that stays put stopped the first following).
    ///
    /// The focused panel's view is kept twice: in `side`, and in
    /// `side_views` as it was when the frame began, which `side` is set
    /// back to when the panels have been drawn. Both are changed here: a
    /// click on a tab comes while the panels are being drawn, and what was
    /// only put in `side` was undone at the end of that frame (Files stayed
    /// in the folder of the tab before).
    pub fn follow_terminal(&mut self, host: &str, cwd: &str) {
        let new = Some((host.to_string(), cwd.to_string()));
        let mut list = false;
        for v in self.win.side_views.values_mut() {
            if v.follow && v.root != new {
                v.root = new.clone();
                list = true;
            }
        }
        if self.win.side.follow && self.win.side.root != new {
            self.win.side.root = new;
            list = true;
        }
        if list {
            self.list_dir(host, cwd);
        }
    }

    pub fn list_dir(&mut self, host: &str, path: &str) {
        let key = (host.to_string(), path.to_string());
        if self.model.files.listing.contains(&key) {
            return;
        }
        self.model.files.listing.insert(key);
        let (hidden, ignored) = (self.model.settings.show_hidden, self.model.settings.show_ignored);
        self.request(host, Op::List { path: path.into(), hidden, ignored: Some(ignored), mode: false }, Pending::List { path: path.into() });
    }

    /// The path typed in the Files filter, once its host has said what it
    /// is: a folder shown, a file opened (the filter emptied). Asked
    /// still: done when the answer comes.
    pub fn go_to_typed(&mut self) {
        let Some(g) = self.win.side.goto.as_ref().filter(|g| g.go) else { return };
        let GoToSeen::There(dir, full) = g.seen.clone() else {
            // (Not there: nothing to do; it says so.)
            if g.seen != GoToSeen::Asking {
                self.win.side.goto.as_mut().unwrap().go = false;
            }
            return;
        };
        let host = g.host.clone();
        self.win.side.goto = None;
        self.win.side.filter.clear();
        if dir {
            self.win.side.follow = false;
            self.win.side.selected = None;
            self.set_root(&host, &full);
        } else {
            self.open_file(&host, &full, 0);
        }
    }

    pub fn set_root(&mut self, host: &str, dir: &str) {
        let new = (host.to_string(), dir.to_string());
        if self.win.side.root.as_ref() != Some(&new) {
            self.win.side.root = Some(new);
            self.list_dir(host, dir);
        }
    }

    /// A new search's number (any window's).
    /// What the Search tab is set to search for now (None: no folder).
    pub fn grep_key_now(&self) -> Option<GrepKey> {
        let s = &self.win.side;
        let (host, root) = s.root.clone()?;
        Some((host, root, s.grep_mode, s.grep_q.clone(), s.grep_icase, s.grep_hidden, s.grep_ignored))
    }

    pub fn next_grep_job(&mut self) -> u64 {
        self.model.grep_jobs += 1;
        self.model.grep_jobs
    }

    /// Stop the search going on: its host answers it with what it found so
    /// far ("stopped"), shown unless another was asked since.
    pub(crate) fn grep_stop(&mut self) {
        if let Some((host, _)) = self.win.side.grep_on.clone() {
            self.request(&host, Op::GrepStop { job: self.win.side.grep_job }, Pending::GrepStop);
        }
    }

    /// Of the lines a host found, those weft's own matcher takes, as many
    /// as are shown, each with its marks (found once, not every frame): a
    /// host's rg, grep or Python only narrows them down (glob and fuzzy:
    /// lines that may match; text and regex: its own reading of them).
    /// True when some were left out (more than are shown).
    pub(super) fn grep_keep(&self, hits: &mut Vec<Value>) -> bool {
        let Some(m) = self.win.side.grep_matcher.clone() else { return false };
        // A line as long as a host cuts it may go on past what came: kept
        // (its end can't be told).
        let cut = if m.exact_on_grep() { 4000 } else { 400 };
        // (A line's \r kept where asked for: `\r$` found the CRLF lines.)
        let cr = m.asks_cr();
        hits.retain(|h| {
            let t = h[2].as_str().unwrap_or("");
            let t = if cr { t } else { t.strip_suffix('\r').unwrap_or(t) };
            t.chars().count() >= cut || m.regex().map_or_else(|| !m.find_in(t).is_empty(), |re| re.is_match(t))
        });
        // By file and line, whatever order a host's grep went in (the
        // lines found so far are; the answer then puts none elsewhere).
        hits.sort_by(|a, b| (a[0].as_str(), a[1].as_u64()).cmp(&(b[0].as_str(), b[1].as_u64())));
        let more = hits.len() > GREP_SHOWN;
        hits.truncate(GREP_SHOWN);
        for h in hits.iter_mut() {
            let raw = h[2].as_str().unwrap_or("");
            let t = raw.strip_suffix('\r').unwrap_or(raw).to_string();
            // (Where the \r was asked for, found with it: marked up to it.)
            let n = t.len();
            let marks: Vec<[usize; 2]> = m.find_in(if cr { raw } else { &t }).into_iter().filter(|r| r.0 < n).map(|(a, b)| [a, b.min(n)]).collect();
            if let Some(a) = h.as_array_mut() {
                // (Shown without its \r.)
                a[2] = json!(t);
                a.push(json!(marks));
            }
        }
        more
    }

    /// Lines the search `job` found so far (its answer still to come):
    /// added to what is shown, by file and line, up to what is shown.
    pub(super) fn grep_found(&mut self, job: u64, r: Value) {
        if job != self.win.side.grep_job {
            return;
        }
        let mut new = r["hits"].as_array().cloned().unwrap_or_default();
        self.grep_keep(&mut new);
        // (The folder searched: the Files tab's may have changed since.)
        let root = self.win.side.grep_key.as_ref().map(|k| k.1.clone()).unwrap_or_default();
        let shown = self.win.side.grep.get_or_insert_with(|| json!({"root": root, "hits": [], "partial": true}));
        let Some(hits) = shown["hits"].as_array_mut() else { return };
        hits.extend(new);
        hits.sort_by(|a, b| (a[0].as_str(), a[1].as_u64()).cmp(&(b[0].as_str(), b[1].as_u64())));
        hits.truncate(GREP_SHOWN);
    }
}
