//! A side panel's and an editor's own state: the tab it shows, what its
//! Files tab browses, the file an editor shows.
//!
//! The side panels share one `side`, the editors one list of open files
//! with one `editor.active`: what is drawn and what a command acts on.
//! Each panel's own state is put away by its number (`side_tabs`,
//! `side_views`, `editor_shows`) and brought into the shared one while the
//! panel is drawn; between frames the shared state is the focused panel's.
//! `side_held` / `editor_held` say whose it is at any moment.
//!
//! So a panel's state is read and changed through here, whoever's turn it
//! is: `side_tab_of` / `set_side_tab` and the like reach the shared state
//! for the panel it holds and what is put away for another. (Written to
//! one of the two by hand, a change was undone when the panel was next
//! put away or brought in.)

use crate::app::{App, PanelId, Region, SideTab, SideView};

impl App {
    /// The shared side state becomes side panel `n`'s: its own tab and view
    /// brought in.
    pub(crate) fn hold_side(&mut self, n: u32) {
        self.win.side_held = n;
        if let Some(&tab) = self.win.state.side_tabs.get(&n) {
            self.win.side.tab = tab;
        }
        if let Some(v) = self.win.side_views.get(&n).cloned() {
            self.set_side_view(v);
        }
    }

    /// The shared side state put away as the panel's whose it is.
    pub(in crate::ui_panels) fn keep_side(&mut self) {
        let n = self.win.side_held;
        self.win.state.side_tabs.insert(n, self.win.side.tab);
        let view = self.side_view();
        self.win.side_views.insert(n, view);
    }

    /// `editor.active` becomes editor `n`'s: the file it shows (still open).
    pub(crate) fn hold_editor(&mut self, n: u32) {
        self.win.editor_held = n;
        if let Some(i) = self.win.editor_shows.get(&n).and_then(|k| self.tab_of_file(k)) {
            self.win.editor.active = i;
        }
    }

    /// The file `editor.active` is, put away as the editor's whose it is.
    pub(in crate::ui_panels) fn keep_editor(&mut self) {
        if let Some(f) = self.tab_doc(self.win.editor.active) {
            self.win.editor_shows.insert(self.win.editor_held, (f.host.clone(), f.path.clone()));
        }
    }

    /// The tab at `i` in front, in the editor commands go to: a file opened
    /// or gone to. Whoever is drawn: opened from a side panel while the
    /// panels were drawn, it was `editor.active` only, and the editor was
    /// put back on the file it showed (the file got a tab, out of sight).
    pub fn front_tab(&mut self, i: usize) {
        self.win.editor.active = i;
        if let Some(f) = self.tab_doc(i) {
            self.win.editor_shows.insert(self.win.editor_focus, (f.host.clone(), f.path.clone()));
        }
    }

    /// The editor tab of file `key` (host, path).
    fn tab_of_file(&self, key: &(String, String)) -> Option<usize> {
        self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| f.host == key.0 && f.path == key.1)
    }

    /// Make side panel or editor `p` the one commands go to. Between frames
    /// the shared state becomes its own at once; while the panels are drawn
    /// (the shared state is the drawn one's) at the end of the frame.
    pub fn focus_panel(&mut self, p: PanelId) {
        let drawn = self.win.drawing.region == p.region;
        match p.region {
            Region::Side => {
                self.win.side_focus = p.n;
                if !drawn && self.win.side_held != p.n {
                    self.hold_side(p.n);
                }
            }
            Region::Editor => {
                self.win.editor_focus = p.n;
                if !drawn && self.win.editor_held != p.n {
                    self.hold_editor(p.n);
                }
            }
            Region::Terms => {}
        }
    }

    /// The tab side panel `n` shows.
    pub fn side_tab_of(&self, n: u32) -> Option<SideTab> {
        if n == self.win.side_held {
            Some(self.win.side.tab)
        } else {
            self.win.state.side_tabs.get(&n).copied()
        }
    }

    /// Side panel `n` shows `tab`.
    pub fn set_side_tab(&mut self, n: u32, tab: SideTab) {
        self.win.state.side_tabs.insert(n, tab);
        if n == self.win.side_held {
            self.win.side.tab = tab;
        }
    }

    /// What side panel `n`'s Files tab browses.
    pub fn side_view_of(&self, n: u32) -> Option<SideView> {
        if n == self.win.side_held {
            Some(self.side_view())
        } else {
            self.win.side_views.get(&n).cloned()
        }
    }

    pub fn set_side_view_of(&mut self, n: u32, view: SideView) {
        if n == self.win.side_held {
            self.set_side_view(view.clone());
        }
        self.win.side_views.insert(n, view);
    }

    /// The file (host, path) editor `n` shows.
    pub fn editor_file_of(&self, n: u32) -> Option<(String, String)> {
        let held = (n == self.win.editor_held).then(|| self.tab_doc(self.win.editor.active)).flatten().map(|f| (f.host.clone(), f.path.clone()));
        held.or_else(|| self.win.editor_shows.get(&n).cloned())
    }

    /// Editor `n` shows the file `key` (one of the open ones).
    pub fn set_editor_file(&mut self, n: u32, key: (String, String)) {
        if n == self.win.editor_held {
            if let Some(i) = self.tab_of_file(&key) {
                self.win.editor.active = i;
            }
        }
        self.win.editor_shows.insert(n, key);
    }
}
