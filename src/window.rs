//! weft's windows: one process, many OS windows (egui viewports), each a
//! whole weft (its layout, panels, terminal tabs, editor, dialogs): a
//! `WindowView`. App's `win` is the window being drawn or handled now; the
//! others wait in `App::others`. What is shared (settings, hosts, sessions,
//! caches) is App's alone.
//!
//! In state.json the other windows are kept in the main one's place
//! ("more": each window's tabs, files, layout and where it was), so they
//! go and come back with it (a restart, the windows restored).

use crate::app::*;
use egui::{Rect, ViewportId};
use std::collections::HashMap;

/// One window: what it shows and how (its layout, tabs, panels' views,
/// editor, dialogs). What all windows share is App's (docs/architecture.md
/// 0.1).
/// A window's terminal tab bar between frames: in the window, not in egui's
/// memory (that is every window's; docs/architecture.md 0.6).
#[derive(Default)]
pub struct TabBar {
    /// The tab list's search box, and the row chosen by Up and Down.
    pub list_query: String,
    pub list_sel: usize,
    /// Its command given: the list opened (or closed) where it is drawn.
    pub open_list: bool,
    /// Tabs out of sight on the left and the right (overflowing).
    pub hidden: (usize, usize),
    /// A tab to scroll into sight.
    pub reveal_to: Option<usize>,
    /// Where the strip comes to rest (a tab's edge).
    pub snap: Option<f32>,
    /// The strip's area, its scroll offset and its most.
    pub strip: Option<(egui::Rect, f32, f32)>,
    /// A wheel's small turns (a touchpad's), added up to a tab.
    pub wheel: f32,
    /// The tab being dragged.
    pub drag: Option<usize>,
    /// The tab active when last drawn: another now, it is brought into sight.
    pub last_active: Option<usize>,
    /// Where on the dragged tab it was picked up (from its top left).
    pub grab: Option<egui::Vec2>,
    /// The dragged tab is off the bar (out of the window, or far enough
    /// above or below it): it follows the pointer anywhere, and lands in
    /// another window or a new one (as in Chrome, Windows Terminal).
    pub torn: bool,
    /// The pointer as last seen while dragging.
    pub drag_at: Option<egui::Pos2>,
    /// The tab open when the drag began (a drag opens the tab dragged):
    /// the one its panel goes back to when it goes off to a panel of its own.
    pub drag_was: Option<usize>,
    /// A tab being renamed: a pane of it (the tab wherever it goes), the
    /// name being typed, whether its field has had the focus.
    pub rename: Option<(usize, String, bool)>,
    /// Its command given (the palette, the tab list): the tab to rename,
    /// where the strip is drawn.
    pub start_rename: Option<usize>,
}

/// Where a tab dragged off its bar lands.
#[derive(Debug, PartialEq)]
pub enum TabLanding {
    /// Another window's tab bar: there, before its tab `index`.
    Window { no: u64, index: usize },
    /// Anywhere else: a new window, where it was let go of.
    NewWindow,
    /// Its window's only tab: it stays (the window moves by its title bar).
    Stays,
}

/// Is a point (on the screen) on a window's tab bar (its strip, a little
/// above and below too), for a tab dragged there from another window?
pub fn on_strip(strip: &egui::Rect, screen: egui::Pos2) -> bool {
    strip.expand2(egui::vec2(0.0, 12.0)).contains(screen)
}

pub struct WindowView {
    /// What is kept of it in state.json (its layout, tabs, what was open).
    pub state: WindowState,
    /// Its Git tab (crate::gitui).
    pub git: crate::gitui::GitView,
    /// Its hover, listing and jumps of the language servers (crate::lsp_app).
    pub lsp: crate::lsp_app::LspView,
    /// The OS window (egui viewport) App's window fields are now of.
    pub viewport: egui::ViewportId,
    /// This window's number among weft's (0: the main one), the one after
    /// the last made, it closed when its last tab goes.
    pub win_no: u64,
    pub window_closed: bool,
    pub tabs: Vec<Tab>,
    pub active_tab: usize,
    /// Focus mode (terminals only): whether the side panel and the editor
    /// were shown before, to bring them back.
    pub focus_mode: Option<(bool, bool)>,
    pub focus_term: bool,
    pub side: SideState,
    pub editor: EditorState,
    pub find_result: Option<FindResult>,
    /// The side panel and the editor last clicked: where a command (History,
    /// opening a file) lands.
    pub side_focus: u32,
    pub editor_focus: u32,
    /// The side panel and the editor whose own state `side` and
    /// `editor.active` hold now: the one being drawn, else the focused one
    /// (`App::hold_side`, `keep_side` and the editor's; panel_state.rs).
    pub side_held: u32,
    pub editor_held: u32,
    /// The file each editor panel shows (host, path), by panel number.
    pub editor_shows: HashMap<u32, (String, String)>,
    /// What each side panel's Files tab browses, by panel number: two side
    /// panels can show two hosts, and files dragged between them are copied.
    pub side_views: HashMap<u32, SideView>,
    /// The panel being drawn (its grip, split and close buttons act on it).
    pub drawing: PanelId,
    /// The tool panels minimized into the status bar (Help, Settings…), in
    /// the order they were (tools.rs).
    pub tools_min: Vec<crate::tools::Tool>,
    /// The tool panels open in the editor, as tabs, instead of popups
    /// (tools.rs: each has its tab, `EditorTab::tool`).
    pub tools_docked: Vec<crate::tools::Tool>,
    /// The docked ones drawn this frame (two editor panels showing one:
    /// the second says where it is).
    pub tools_drawn: Vec<crate::tools::Tool>,
    /// The panel last clicked in: the tab commands' when no field of a
    /// panel has the keyboard (App::key_panel).
    pub last_panel: PanelId,
    /// Where each panel was drawn this frame (drop targets).
    pub panel_rects: HashMap<PanelId, egui::Rect>,
    pub pane_rects: Vec<(usize, Rect)>,
    /// The area the panels share (window minus the status bar).
    pub layout_rect: egui::Rect,
    /// Folder rows drawn this frame (rect, host, path): drop targets.
    pub drop_dirs: Vec<(egui::Rect, String, String)>,
    /// A panel being dragged by its grip to another window edge.
    pub dock_drag: Option<PanelId>,
    /// A terminal pane being dragged by its header to another place in its tab.
    pub pane_drag: Option<usize>,
    pub actions: Vec<Action>,
    pub toasts: Vec<Toast>,
    /// "Notifications…", while open.
    pub notices_window: Option<crate::notices::NoticesView>,
    pub closed_windows: Option<crate::closed_windows::ClosedView>,
    pub palette: Option<PaletteState>,
    pub connect: Option<ConnectState>,
    /// Theme picker popup, anchored below the button (rect) that opened it.
    pub theme_menu: Option<egui::Rect>,
    /// The font picker, while open.
    pub font_menu: Option<FontMenu>,
    /// The help window, while open.
    pub help: Option<HelpState>,
    /// The keyboard shortcuts window, while open.
    pub keys_window: Option<KeysWindow>,
    /// The Memos window's search, and its chosen row.
    pub memo_query: String,
    pub memo_sel: usize,
    /// The memos found and the line each was found in, by what was typed
    /// (with when the memos were read).
    #[allow(clippy::type_complexity)]
    pub memo_found: HashMap<String, (Option<crate::Instant>, Vec<(crate::app::MemoInfo, Option<String>)>)>,
    /// The "Open memo…" window is open.
    pub memo_picker: bool,
    pub records_query: String,
    /// History's chosen row (Up, Down, Enter), in the rows found.
    pub records_sel: usize,
    /// Search the output too (else commands only).
    pub records_in_output: bool,
    pub records_host: Option<String>,
    /// The "Serial console…" dialog, while open.
    pub serial_dialog: Option<crate::serial_ui::SerialDialog>,
    pub serial_log: Option<crate::serial_ui::SerialLogView>,
    /// The Display test window's page, while it is open (display_test.rs).
    pub display_test: Option<usize>,
    /// New folder / new file / rename / delete, while its dialog is open.
    pub file_op: Option<crate::fileops::FileOp>,
    /// A question before something is lost (confirm.rs), while it is asked;
    /// what goes on once the files it saves are saved; and weft may close
    /// (it was answered).
    pub confirm: Option<crate::confirm::Confirm>,
    pub after_save: Option<crate::confirm::AfterSave>,
    /// A program asking for the clipboard, waiting for the user's word; and
    /// one allowed, waiting for the clipboard's text (crate::clipread).
    pub clip_read: Option<crate::clipread::ClipRead>,
    /// A paste that would run or flood, asked about first.
    pub paste_ask: Option<crate::paste_ask::PasteAsk>,
    pub clip_reply: Option<crate::clipread::ClipRead>,
    /// Which of the windows Esc closes were open last frame (a bit each),
    /// and what had the keyboard then.
    pub esc_windows: u32,
    pub focus_before: Option<egui::Id>,
    /// Ctrl+wheel zoom not yet turned into a size step (touchpads send small steps).
    pub zoom_acc: f32,
    /// Ctrl+Shift+wheel notches not yet turned into a UI scale step.
    pub ui_wheel_acc: f32,
    /// The tab bar and its tabs on the screen, last frame (`drop_tab_at`).
    pub strip_at: Option<(egui::Rect, Vec<egui::Rect>)>,
    /// Its terminal tab bar between frames (crate::ui_panels::tab_strip).
    pub tabbar: TabBar,
    /// The tab bars of the editor and side panels (the terminal's is `tabbar`).
    pub panel_bars: HashMap<crate::app::PanelId, TabBar>,
    /// The editor's tab strip to bring its active tab into sight.
    pub editor_tab_reveal: bool,
    /// What the editor's find bar's buttons took beside the field, last
    /// frame.
    pub find_rest: Option<f32>,
    /// Where a window made by a tab dragged out opens (screen points).
    pub window_place: Option<egui::Pos2>,
    /// Its size as it was (restored); None: the size a new one has.
    pub window_size: Option<egui::Vec2>,
    /// Files being dragged from a Files panel: their host and paths.
    pub file_drag: Option<(String, Vec<String>)>,
}

impl WindowView {
    /// An egui id of this window's own (egui's memory is every window's):
    /// the only way to name one (docs/architecture.md 0.6).
    pub fn id(&self, name: impl std::hash::Hash) -> egui::Id {
        egui::Id::new(("window", self.win_no, name))
    }

    /// A widget's own id in the panel being drawn (a side panel's tab may
    /// show in two panels): a field keeps the keyboard whatever is shown
    /// above it (an id made from the widgets before it changed with them).
    pub fn panel_id(&self, name: impl std::hash::Hash) -> egui::Id {
        egui::Id::new(("window", self.win_no, self.drawing, name))
    }

    /// `panel_id` in the side panel commands go to (to give its field the
    /// keyboard from a command).
    pub fn side_id(&self, name: impl std::hash::Hash) -> egui::Id {
        egui::Id::new(("window", self.win_no, crate::app::PanelId { region: crate::app::Region::Side, n: self.side_focus }, name))
    }

    /// Window number `no`: as weft starts, nothing open in it yet.
    pub fn new(no: u64, viewport: ViewportId, state: WindowState, side: SideState) -> WindowView {
        WindowView {
            state,
            git: Default::default(),
            lsp: Default::default(),
            viewport,
            win_no: no,
            window_closed: false,
            tabs: Vec::new(),
            active_tab: 0,
            focus_mode: None,
            focus_term: true,
            side,
            editor: EditorState { tabs: Vec::new(), active: 0, visible: false, find: None, select: None },
            find_result: None,
            side_focus: 0,
            editor_focus: 0,
            side_held: 0,
            editor_held: 0,
            editor_shows: HashMap::new(),
            side_views: HashMap::new(),
            drawing: PanelId::TERMS,
            last_panel: PanelId::TERMS,
            tools_min: Vec::new(),
            tools_docked: Vec::new(),
            tools_drawn: Vec::new(),
            panel_rects: HashMap::new(),
            pane_rects: Vec::new(),
            layout_rect: Rect::NOTHING,
            drop_dirs: Vec::new(),
            dock_drag: None,
            pane_drag: None,
            actions: Vec::new(),
            toasts: Vec::new(),
            notices_window: None,
            closed_windows: None,
            palette: None,
            connect: None,
            theme_menu: None,
            font_menu: None,
            help: None,
            keys_window: None,
            memo_query: String::new(),
            memo_sel: 0,
            memo_found: HashMap::new(),
            memo_picker: false,
            records_query: String::new(),
            records_sel: 0,
            records_in_output: false,
            records_host: None,
            serial_dialog: None,
            serial_log: None,
            display_test: None,
            file_op: None,
            confirm: None,
            after_save: None,
            clip_read: None,
            paste_ask: None,
            clip_reply: None,
            esc_windows: 0,
            focus_before: None,
            zoom_acc: 1.0,
            ui_wheel_acc: 0.0,
            strip_at: None,
            tabbar: TabBar::default(),
            panel_bars: HashMap::new(),
            editor_tab_reveal: false,
            find_rest: None,
            window_place: None,
            window_size: None,
            file_drag: None,
        }
    }
}

impl App {
    /// `f` run with window `i` of `others` as App's `win`, then put back.
    /// While it runs, slot `i` holds the window App had: `others` is still
    /// every window but App's (a window is found by its `win_no`, not its
    /// slot). Windows may be added meanwhile, not taken away.
    pub fn with_win<R>(&mut self, i: usize, f: impl FnOnce(&mut App) -> R) -> R {
        std::mem::swap(&mut self.win, &mut self.others[i]);
        let r = f(self);
        std::mem::swap(&mut self.win, &mut self.others[i]);
        r
    }

    /// A window as App's would be at start: this one's layout and panels,
    /// no tabs, no files.
    fn fresh_window(&mut self) -> WindowView {
        self.model.next_win += 1;
        let no = self.model.next_win;
        let mut side = SideState::fresh(&self.model.settings.search);
        side.follow = self.model.settings.follow_cwd;
        let state = WindowState { session: Vec::new(), open: SavedOpen::default(), minimized: Vec::new(), ..self.win.state.clone() };
        WindowView::new(no, ViewportId::from_hash_of(("weft-window", no)), state, side)
    }

    /// A new window with a terminal of this PC (as a new window of Windows
    /// Terminal or WezTerm: the default shell).
    pub fn open_window(&mut self) {
        let w = self.fresh_window();
        self.others.push(w);
        let i = self.others.len() - 1;
        self.with_win(i, |a| a.new_tab("local", None));
    }

    /// The panes of App's window, tab by tab.
    pub fn window_panes(&self) -> Vec<usize> {
        let mut ids = Vec::new();
        for t in &self.win.tabs {
            t.root.leaves(&mut ids);
        }
        ids
    }

    /// The window (its number) pane `id` is in; None: no window's.
    pub fn window_of_pane(&self, id: usize) -> Option<u64> {
        let mut ids = Vec::new();
        std::iter::once(&self.win).chain(&self.others).find_map(|w| {
            ids.clear();
            for t in &w.tabs {
                t.root.leaves(&mut ids);
            }
            ids.contains(&id).then_some(w.win_no)
        })
    }

    /// Is window `no` open (App's or another)?
    pub fn has_window(&self, no: u64) -> bool {
        self.win.win_no == no || self.others.iter().any(|w| w.win_no == no)
    }

    /// `f` run in window `no` (App's own, or another as App's for its
    /// turn); None: no such window.
    pub fn in_window<R>(&mut self, no: u64, f: impl FnOnce(&mut App) -> R) -> Option<R> {
        if self.win.win_no == no {
            return Some(f(self));
        }
        let i = self.others.iter().position(|w| w.win_no == no)?;
        Some(self.with_win(i, f))
    }

    /// The other windows, for a menu: their number and what they show.
    pub fn window_names(&self) -> Vec<(u64, String)> {
        let mut out: Vec<(u64, String)> = self
            .others
            .iter()
            .map(|w| {
                let shows = w.tabs.get(w.active_tab).map(|t| t.title(self.model.panes.get(&t.active))).unwrap_or_default();
                (w.win_no, format!("Window {} \u{2014} {shows}", w.win_no + 1))
            })
            .collect();
        out.sort_by_key(|w| w.0);
        out
    }

    /// Terminal tab `at` moved to window `to` (its number), or a new one;
    /// its sessions go on as they were. A window left with no tab closes,
    /// the first (main) one opens a new one instead.
    pub fn move_tab(&mut self, at: usize, to: Option<u64>) {
        if at >= self.win.tabs.len() {
            return;
        }
        let i = match to {
            Some(no) => match self.others.iter().position(|w| w.win_no == no) {
                Some(i) => i,
                None => return,
            },
            None => {
                let w = self.fresh_window();
                self.others.push(w);
                self.others.len() - 1
            }
        };
        let tab = self.win.tabs.remove(at);
        if self.win.active_tab > at || self.win.active_tab >= self.win.tabs.len() {
            self.win.active_tab = self.win.active_tab.saturating_sub(1);
        }
        let w = &mut self.others[i];
        w.tabs.push(tab);
        w.active_tab = w.tabs.len() - 1;
        w.focus_term = true;
        // (Its terminal minimized there: back, to show the tab.)
        w.state.minimized.retain(|p| *p != crate::app::PanelId::TERMS);
        self.model.ctx.send_viewport_cmd_to(w.viewport, egui::ViewportCommand::Focus);
        if self.win.tabs.is_empty() {
            self.last_tab_gone();
        } else {
            self.on_active_changed();
        }
    }

    /// The other windows' places in state.json: App's window's own fields
    /// (as `write_settings` keeps them) for each, and where it is.
    pub fn more_windows_state(&mut self) -> Vec<serde_json::Value> {
        let mut out: Vec<(u64, serde_json::Value)> = Vec::new();
        let me = self.win.win_no;
        for i in 0..self.others.len() {
            if self.others[i].win_no == 0 || self.others[i].window_closed {
                continue;
            }
            let v = self.with_win(i, |a| a.window_state());
            out.push((self.others[i].win_no, v));
        }
        if me != 0 && !self.win.window_closed {
            out.push((me, self.window_state()));
        }
        out.sort_by_key(|o| o.0);
        out.into_iter().map(|o| o.1).collect()
    }

    /// App's window (another than the main one) as kept in state.json.
    pub(crate) fn window_state(&mut self) -> serde_json::Value {
        self.snapshot_window();
        let mut m = serde_json::from_str::<serde_json::Value>(&crate::store::state_text(&self.model.settings, &self.win.state)).unwrap_or_default();
        let (outer, inner) = self.model.ctx.input_for(self.win.viewport, |i| (i.viewport().outer_rect, i.viewport().inner_rect));
        if let (Some(o), Some(r), Some(m)) = (outer, inner, m.as_object_mut()) {
            m.insert("place".into(), serde_json::json!([o.left(), o.top(), r.width(), r.height()]));
        }
        m
    }

    /// The other windows kept with the main one (`more`), opened again.
    pub fn restore_windows(&mut self, more: &[serde_json::Value]) {
        for v in more {
            let Some(st) = v.as_object() else { continue };
            let mut w = self.fresh_window();
            w.state = crate::store::window_state(st);
            if let Some([x, y, wd, ht]) = st.get("place").and_then(|p| serde_json::from_value::<[f32; 4]>(p.clone()).ok()) {
                w.window_place = Some(egui::pos2(x, y));
                w.window_size = Some(egui::vec2(wd, ht).max(egui::vec2(720.0, 420.0)));
            }
            self.others.push(w);
            let i = self.others.len() - 1;
            self.with_win(i, |a| a.restore_tabs());
        }
    }

    /// Tab `at` let go of at `screen` (a point on the screen), out of App's
    /// window: onto another window's tab bar, it goes there between the
    /// tabs it was dropped between; elsewhere a new window opens there
    /// with it, `held` from its top left corner (the only tab of a window
    /// stays: its window is moved by its title bar).
    pub fn drop_tab_at(&mut self, at: usize, screen: egui::Pos2, held: egui::Vec2) {
        match self.tab_landing(screen) {
            TabLanding::Window { no, index } => {
                self.move_tab(at, Some(no));
                if let Some(w) = self.others.iter_mut().find(|w| w.win_no == no) {
                    let index = index.min(w.tabs.len() - 1);
                    let tab = w.tabs.pop().unwrap();
                    w.tabs.insert(index, tab);
                    w.active_tab = index;
                }
            }
            TabLanding::NewWindow => {
                self.move_tab(at, None);
                if let Some(w) = self.others.last_mut() {
                    w.window_place = Some(screen - held);
                }
            }
            TabLanding::Stays => {}
        }
    }

    /// Where a tab of App's window dragged off its bar would land, let go
    /// of at `screen` (said under the tab as it is dragged).
    pub fn tab_landing(&self, screen: egui::Pos2) -> TabLanding {
        let onto = self.others.iter().find_map(|w| {
            let (strip, tabs) = w.strip_at.as_ref()?;
            on_strip(strip, screen).then(|| (w.win_no, crate::ui_panels::tab_drop_index(tabs, screen.x)))
        });
        match onto {
            Some((no, index)) => TabLanding::Window { no, index },
            None if self.win.tabs.len() > 1 => TabLanding::NewWindow,
            None => TabLanding::Stays,
        }
    }

    /// App's window has no terminal tab left: the main window opens one
    /// (as it always did), another closes, as its × would: unsaved files
    /// only it shows are asked about first, and meanwhile (or after a
    /// Cancel) it keeps a terminal as the main window does.
    pub fn last_tab_gone(&mut self) {
        if self.win.viewport == ViewportId::ROOT {
            self.new_tab("local", None);
        } else if self.may_quit(false) {
            self.win.window_closed = true;
        } else {
            self.new_tab("local", None);
        }
    }

    /// Each other window drawn in its own OS window (an egui viewport
    /// drawn with the main one), then those closed let go of with their
    /// sessions.
    pub fn draw_windows(&mut self, ctx: &egui::Context) {
        let mut i = 0;
        while i < self.others.len() {
            let w = &self.others[i];
            let title = w.tabs.get(w.active_tab).map(|t| format!("weft \u{2014} {}", t.title(self.model.panes.get(&t.active)))).unwrap_or_else(|| "weft".into());
            let size = w.window_size.unwrap_or(egui::vec2(1100.0, 700.0));
            let mut b = egui::ViewportBuilder::default().with_title(title).with_inner_size(size).with_min_inner_size([720.0, 420.0]);
            if let Some(icon) = &self.model.window_icon {
                b = b.with_icon(icon.clone());
            }
            if let Some(p) = w.window_place {
                b = b.with_position(p);
            }
            let vp = w.viewport;
            ctx.show_viewport_immediate(vp, b, |ctx, _| self.with_win(i, |a| a.frame_window(ctx)));
            i += 1;
        }
        self.draw_windows_closed();
    }

    /// Are weft's own dialogs (Settings, History, a password or host key
    /// asked, transfers: one each for all windows) drawn in App's window?
    /// In the one that was focused when one opened, else the main one.
    pub fn weft_dialogs_here(&mut self, ctx: &egui::Context) -> bool {
        let open = crate::tools::Tool::ALL.into_iter().any(|t| t.shared() && self.tool_exists(t))
            || self.model.auth.prompt.is_some()
            || !self.model.auth.host_keys.is_empty()
            || !self.model.transfers.is_empty();
        if !open {
            self.model.dialogs_in = None;
        } else if self.model.dialogs_in.is_none() && ctx.input(|i| i.viewport().focused == Some(true)) {
            self.model.dialogs_in = Some(self.win.win_no);
        }
        self.dialogs_owner() == self.win.win_no
    }

    /// The window weft's own dialogs are drawn in (`weft_dialogs_here`):
    /// the one they opened in while it is there, else the main one.
    pub fn dialogs_owner(&self) -> u64 {
        self.model.dialogs_in.filter(|w| *w == self.win.win_no || self.others.iter().any(|o| o.win_no == *w)).unwrap_or(0)
    }

    /// The windows closed (their last tab gone, or closed) let go of, with
    /// their tabs' sessions and the search they ran (its host stops it:
    /// its answer would go to no window). One closed with its tabs is kept
    /// ("Closed windows…"), and its shells held on hosts go on.
    pub fn draw_windows_closed(&mut self) {
        let closing = self.others.iter().any(|w| w.window_closed);
        while let Some(i) = self.others.iter().position(|w| w.window_closed) {
            let closes = self.with_win(i, |a| {
                // (Not to be kept: it stays open, said in it.)
                if !a.win.tabs.is_empty() && !a.keep_closed() {
                    a.win.window_closed = false;
                    return false;
                }
                a.grep_stop();
                for id in a.window_panes() {
                    a.close_pane(id);
                }
                true
            });
            if closes {
                self.others.remove(i);
            }
        }
        // Their files no other window shows let go of too (a memo's last
        // keys written first: memos save themselves, nothing asked).
        if closing {
            self.flush_memos();
        }
        self.drop_unused_docs();
    }
}
