//! What was open, kept from one start to the next: the tabs, their panes, the files.

use super::*;

/// What was open besides the terminals, kept with the session: the
/// editor's files, the folders opened in Files, each panel's own view.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SavedOpen {
    /// The editor's files (memos too; not scratch buffers), in tab order.
    pub files: Vec<SavedFile>,
    /// Which of them was in front.
    pub active: usize,
    /// The editor was showing.
    pub editor: bool,
    /// What the further editor panels show (panel number: host, path).
    pub editor_shows: std::collections::BTreeMap<u32, (String, String)>,
    /// Folders opened in Files (host, path).
    pub expanded: Vec<(String, String)>,
    /// Each further side panel's folder, and whether it follows the terminal.
    pub side_views: std::collections::BTreeMap<u32, SavedView>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SavedFile {
    pub host: String,
    pub path: String,
    /// Markdown shown rendered, an SVG as a picture (else its source).
    pub rich: bool,
    pub read: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct SavedView {
    pub root: Option<(String, String)>,
    pub follow: bool,
}

/// A saved tab without the terminals whose host is not kept: a split
/// left with one side is that side; nothing left is no tab.
pub(super) fn keep_panes(n: SavedNode, kept: &dyn Fn(&str) -> bool) -> Option<SavedNode> {
    match n {
        SavedNode::Pane { ref host, .. } => kept(host).then_some(n),
        SavedNode::Split { vertical, ratio, a, b } => match (keep_panes(*a, kept), keep_panes(*b, kept)) {
            (Some(a), Some(b)) => Some(SavedNode::Split { vertical, ratio, a: Box::new(a), b: Box::new(b) }),
            (one, None) | (None, one) => one,
        },
    }
}

/// A tab kept with the session: its panes, and the name given it (beside
/// them: a state.json of before reads as tabs with none, and one of now
/// as before by an older weft).
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct SavedTab {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(flatten)]
    pub root: SavedNode,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "t")]
pub enum SavedNode {
    Pane {
        host: String,
        cwd: Option<String>,
        /// The name of the shell its host holds (held.rs).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        held: Option<String>,
    },
    Split { vertical: bool, ratio: f32, a: Box<SavedNode>, b: Box<SavedNode> },
}

impl App {
    /// App's window's tabs and what was open in it, from its settings
    /// (state.json); a terminal of this PC when it had none.
    pub(crate) fn restore_tabs(&mut self) {
        let session = std::mem::take(&mut self.win.state.session);
        for saved in &session {
            let root = self.restore_node(&saved.root);
            let mut leaves = Vec::new();
            root.leaves(&mut leaves);
            self.win.tabs.push(Tab { root, active: leaves[0], zoomed: false, name: saved.name.clone() });
        }
        self.win.state.session = session;
        if self.win.tabs.is_empty() {
            self.new_tab("local", None);
        }
        self.restore_open();
    }

    /// What is open besides the terminals, to keep with the session.
    pub(super) fn saved_open(&self) -> SavedOpen {
        let kept: Vec<usize> = (0..self.win.editor.tabs.len()).filter(|&i| !self.model.docs[self.win.editor.tabs[i].doc].scratch).collect();
        let mut expanded: Vec<(String, String)> = self.win.side.expanded.iter().cloned().collect();
        expanded.sort();
        SavedOpen {
            files: kept.iter().map(|&i| &self.win.editor.tabs[i]).map(|t| (t, &self.model.docs[t.doc])).map(|(t, f)| SavedFile { host: f.host.clone(), path: f.path.clone(), rich: t.rich, read: t.read }).collect(),
            active: kept.iter().position(|&i| i == self.win.editor.active).unwrap_or(0),
            editor: self.win.editor.visible,
            editor_shows: self.win.editor_shows.iter().map(|(n, v)| (*n, v.clone())).collect(),
            expanded,
            side_views: self.win.side_views.iter().map(|(n, v)| (*n, SavedView { root: v.root.clone(), follow: v.follow })).collect(),
        }
    }

    /// Open again what was open when weft closed: the editor's files (each
    /// as it was shown: rendered or source, read mode), the one in front,
    /// the folders opened in Files and each panel's view. A file that is
    /// gone says so in its tab.
    pub(super) fn restore_open(&mut self) {
        let saved = self.win.state.open.clone();
        for f in &saved.files {
            self.open_file(&f.host, &f.path, 0);
            // (Opened, it is the tab in front.)
            if let Some(e) = self.win.editor.tabs.get_mut(self.win.editor.active) {
                e.rich = f.rich;
                e.read = f.read;
                // Where it was is not kept: no jump to the first line either.
                e.goto = None;
            }
        }
        self.win.editor.active = saved.active.min(self.win.editor.tabs.len().saturating_sub(1));
        self.win.editor.visible = saved.editor && !self.win.editor.tabs.is_empty();
        self.win.editor_shows = saved.editor_shows.into_iter().collect();
        self.win.side.expanded = saved.expanded.into_iter().collect();
        for (n, v) in saved.side_views {
            self.win.side_views.insert(n, SideView { root: v.root, follow: v.follow, ..Default::default() });
        }
        // The focused panels' own state is the shared one from the start
        // (left a new window's, it was put away over what was saved: the
        // first side panel back on Files, the first editor on the file
        // another one showed).
        self.hold_side(self.win.side_focus);
        self.hold_editor(self.win.editor_focus);
    }

    pub(super) fn restore_node(&mut self, n: &SavedNode) -> Node {
        match n {
            // A serial console is not opened again by itself: opening one
            // resets many boards (Arduino, ESP32), as the port list never
            // opens a port to look.
            SavedNode::Pane { host, cwd, .. } if matches!(self.profile(host).kind, HostKind::Serial { .. }) => Node::Leaf(self.spawn_pane_held(host, cwd.clone())),
            SavedNode::Pane { host, cwd, held: Some(name) } if self.can_hold(host) => Node::Leaf(self.spawn_pane_as(host, cwd.clone(), Some(name.clone()))),
            SavedNode::Pane { host, cwd, .. } => Node::Leaf(self.spawn_pane(host, cwd.clone())),
            SavedNode::Split { vertical, ratio, a, b } => Node::Split {
                vertical: *vertical,
                ratio: *ratio,
                a: Box::new(self.restore_node(a)),
                b: Box::new(self.restore_node(b)),
            },
        }
    }

    pub(super) fn save_node(&self, n: &Node) -> SavedNode {
        match n {
            Node::Leaf(id) => {
                let p = &self.model.panes[id];
                SavedNode::Pane { host: p.host.clone(), cwd: p.term.cwd.clone().or(p.initial_cwd.clone()), held: p.hold.as_ref().filter(|h| h.is_kept()).map(|h| h.name.clone()) }
            }
            Node::Split { vertical, ratio, a, b } => SavedNode::Split {
                vertical: *vertical,
                ratio: *ratio,
                a: Box::new(self.save_node(a)),
                b: Box::new(self.save_node(b)),
            },
        }
    }

    pub fn save_settings(&mut self) {
        self.write_settings(true);
    }

    /// The save every few seconds (a terminal's folder, a tab, a file
    /// opened: the session as it is now). Written only when it differs from
    /// what is on disk: it runs inside a frame, and a file written every
    /// ten seconds for nothing is a frame held up every ten seconds where
    /// writes are slow (an antivirus reading each one).
    pub fn autosave_settings(&mut self) {
        self.write_settings(false);
    }

    pub(super) fn write_settings(&mut self, always: bool) {
        self.snapshot_window();
        // What weft keeps on its own (state.json), and the settings a
        // person sets that changed (settings.json): store.rs.
        self.save_state(always);
        self.save_prefs();
        self.write_held(always);
        self.model.prefs.last_save = Instant::now();
    }

    /// App's window's tabs and what is open in it, into its settings (to
    /// be kept in state.json).
    pub(crate) fn snapshot_window(&mut self) {
        // Not what is on a profile that has not connected yet (it is not
        // kept: another start would take its name for a host).
        let trial: Vec<String> = self.model.trial_profiles.iter().map(|p| p.name.clone()).collect();
        let kept = |h: &str| !trial.iter().any(|t| t == h);
        self.win.state.session = self.win.tabs.iter().filter_map(|t| keep_panes(self.save_node(&t.root), &kept).map(|root| SavedTab { name: t.name.clone(), root })).collect();
        let mut open = self.saved_open();
        open.files.retain(|f| kept(&f.host));
        open.expanded.retain(|(h, _)| kept(h));
        open.editor_shows.retain(|_, (h, _)| kept(h));
        for v in open.side_views.values_mut() {
            if v.root.as_ref().is_some_and(|(h, _)| !kept(h)) {
                v.root = None;
            }
        }
        self.win.state.open = open;
    }
}
