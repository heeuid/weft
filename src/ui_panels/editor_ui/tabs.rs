//! The editor's tabs: files, git's, tools' and memos', in the strip all
//! panels share (ui_panels::strip) and their list.

use super::*;

impl App {
    /// No file open: what opens one, and the last memos.
    pub(super) fn editor_empty(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            self.dock_grip(ui);
            self.panel_buttons(ui);
        });
        ui.add_space(20.0);
        ui.vertical_centered(|ui| {
            ui.label(RichText::new("No files open").color(theme::text_dim()));
            ui.label(RichText::new("Click a file in the side panel, Ctrl+click a path in the terminal,\nor run `wopen FILE` on a remote shell.").size(12.0).color(theme::text_faint()));
            ui.add_space(10.0);
            if ui.button(RichText::new("New memo").size(12.5)).on_hover_text("a markdown note, saved automatically (Ctrl+Shift+M)").clicked() {
                self.new_memo();
            }
        });
        if !self.memos().is_empty() {
            ui.add_space(14.0);
            ui.label(RichText::new("Recent memos").size(12.0).color(theme::text_dim()));
            // (Not narrowed by a search typed elsewhere: this cleared
            // the Memos window's at every frame.)
            if let (Some(p), _) = self.memo_rows(ui, 6, "", None, false, false) {
                self.apply_memo_pick(p);
            }
        }
    }

    /// The tabs' row, and what was asked of it done.
    pub(super) fn editor_tabs(&mut self, ui: &mut Ui) {
        // Tabs: the shared strip (ui_panels::strip), then + for a memo and
        // the list (as the terminal's: tabs, +, "N tabs ▾").
        let mut close = None;
        let mut blame: Option<(String, String)> = None;
        let memo_dir = format!("{}/", self.memo_dir());
        let n = self.win.editor.tabs.len();
        let kinds: Vec<TabKind> = self.win.editor.tabs.iter().map(|t| TabKind::of(t, &self.model.docs[t.doc], &memo_dir)).collect();
        let tabs: Vec<StripTab> = self
            .win
            .editor
            .tabs
            .iter()
            .zip(&kinds)
            .map(|(t, &kind)| {
                let f = &self.model.docs[t.doc];
                let memo = kind == TabKind::Memo;
                let name = tab_name(t, f, &memo_dir);
                // Memos save themselves, so no unsaved dot for them.
                StripTab { title: if f.dirty && !memo { format!("\u{25cf} {name}") } else { name }, tip: tab_tip(t, f), mark: Mark::Icon(kind.icon()), line: None, color: f.outdated.is_some().then(theme::warn), italic: memo }
            })
            .collect();
        // A file's tab (not a diff's, a memo's or an image's) can be blamed.
        let blamable: Vec<Option<(String, String)>> = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).zip(&kinds).map(|(f, &k)| (k == TabKind::File && f.bytes.is_none()).then(|| (f.host.clone(), f.path.clone()))).collect();
        let mut kind_close: Option<usize> = None;
        let mut menu = |ui: &mut Ui, i: usize, at: MenuAt| match at {
            MenuAt::Before => match &blamable[i] {
                Some(hp) => {
                    if ui.button("Blame").on_hover_text("each line with the commit that last changed it").clicked() {
                        blame = Some(hp.clone());
                        ui.close_menu();
                    }
                    true
                }
                None => false,
            },
            MenuAt::After => {
                // (The only one of its kind: Close is that.)
                let kind = kinds[i];
                if ui.add_enabled(kinds.iter().filter(|k| **k == kind).count() > 1, egui::Button::new(kind.close_label())).clicked() {
                    kind_close = Some(i);
                    ui.close_menu();
                }
                true
            }
        };
        let (rows, groups) = self.editor_tab_list(&kinds, &memo_dir);
        let panel = self.win.drawing;
        let mut bar = self.win.panel_bars.remove(&panel).unwrap_or_default();
        if std::mem::take(&mut self.win.editor_tab_reveal) {
            bar.reveal_to = Some(self.win.editor.active);
        }
        let list = self.win.id(("editor-tabs", panel.n));
        let keys = self.keys_label(Cmd::TabList);
        let active = self.win.editor.active;
        let mut acts = Vec::new();
        let mut picked = None;
        let mut memo_pick = None;
        // A tab dragged off the strip: a new editor where it is let go.
        let dragged = bar.drag.and_then(|i| tabs.get(i)).map(|t| t.title.clone());
        let drop = dragged.and_then(|name| self.tab_drop(ui.ctx(), panel, &bar, &format!("{name} in a new editor")));
        let landing = bar.torn.then(|| drop.as_ref().map(|d| d.2.clone()).unwrap_or_else(|| "let go over a panel: a new editor there".to_string()));
        ui.horizontal(|ui| {
            self.dock_grip(ui);
            self.panel_buttons(ui);
            ui.add_space(4.0);
            let opts = StripOpts {
                salt: self.win.id(("editor-strip", panel.n)),
                active,
                closable: true,
                movable: true,
                tear: true,
                reserve: 4.0 + 22.0 + 2.0 + strip::list_button_width(ui, n) + 4.0,
                least: 0.0,
                fit: false,
                list_w: 0.0,
                has_menu: true,
                editing: None,
                landing,
                incoming: None,
                hint: "click: switch \u{00b7} drag: move (off the strip: a new editor) \u{00b7} middle-click: close \u{00b7} right-click: more",
            };
            acts = strip::tab_strip(ui, &mut bar, &tabs, &opts, &mut menu, &mut |_, _, _| {}).acts;
            ui.add_space(4.0);
            if icons::button(ui, Icon::Plus, "new memo \u{2014} a markdown note, saved automatically (Ctrl+Shift+M)").clicked() {
                self.win.actions.push(Action::NewMemo);
            }
            let resp = strip::list_button(ui, &mut bar, list, n, &keys);
            let hint = "click: switch \u{00b7} middle-click or \u{00d7}: close \u{00b7} right-click: more";
            let mut extra = |ui: &mut Ui, q: &str, at: Option<usize>, moved: bool, enter: bool| {
                let (p, m) = self.memo_rows(ui, usize::MAX, q, at, moved, enter);
                if p.is_some() {
                    memo_pick = p;
                }
                m
            };
            picked = egui::popup_below_widget(ui, list, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| strip::tab_list(ui, list, &mut bar, &rows, &groups, active, n, hint, &mut menu, Some(&mut extra))).flatten();
        });
        self.win.panel_bars.insert(panel, bar);
        for act in acts {
            match act {
                StripAct::Activate(i) => self.win.editor.active = i,
                StripAct::Close(i, w) => close = Some((i, w)),
                StripAct::Move(from, to) => {
                    let tab = self.win.editor.tabs.remove(from);
                    self.win.editor.tabs.insert(to, tab);
                    // The same tab stays active wherever it now is.
                    let a = self.win.editor.active;
                    self.win.editor.active = if a == from { to } else if from < a && a <= to { a - 1 } else if to <= a && a < from { a + 1 } else { a };
                }
                StripAct::Dropped(i, _) => self.editor_tab_dropped(panel, i, drop.as_ref().map(|d| (d.0, d.1))),
                StripAct::DoubleClick(_) => {}
            }
        }
        match picked {
            Some((i, ListPick::Switch)) => {
                self.win.editor.active = i;
                self.win.editor_tab_reveal = true;
                ui.memory_mut(|m| m.close_popup());
            }
            Some((i, ListPick::Close(w))) => {
                if w == CloseWhich::Kind {
                    ui.memory_mut(|m| m.close_popup());
                }
                close = Some((i, w));
            }
            None => {}
        }
        if let Some(i) = kind_close {
            close = Some((i, CloseWhich::Kind));
        }
        if let Some(p) = memo_pick {
            ui.memory_mut(|m| m.close_popup());
            self.apply_memo_pick(p);
        }
        if let Some((host, path)) = blame {
            self.open_blame(&host, &path);
        }
        if let Some((i, which)) = close {
            self.ask_close_files(i, which);
        }
    }

    /// Every open tab by its kind, and every memo: the strip only shows
    /// so many (as VS Code's Open Editors, JetBrains' tab list).
    fn editor_tab_list(&self, kinds: &[TabKind], memo_dir: &str) -> (Vec<ListRow>, [ListGroup; 4]) {
        let rows: Vec<ListRow> = self
            .win
            .editor
            .tabs
            .iter()
            .zip(kinds)
            .enumerate()
            .filter(|(_, (_, k))| **k != TabKind::Memo)
            .map(|(i, (t, &k))| {
                let f = &self.model.docs[t.doc];
                let tip = tab_tip(t, f);
                let group = match k {
                    TabKind::Git => 1,
                    TabKind::Tool => 2,
                    _ => 0,
                };
                ListRow { tab: i, title: tab_name(t, f, memo_dir), find: tip.clone(), mark: Mark::Icon(k.icon()), right: String::new(), tip, group, closable: true }
            })
            .collect();
        let count = |k: TabKind| kinds.iter().filter(|x| **x == k).count();
        let first = |k: TabKind| kinds.iter().position(|x| *x == k);
        let groups = [
            ListGroup { label: TabKind::File.label(), what: "file", open: count(TabKind::File), first: first(TabKind::File), always: false },
            ListGroup { label: TabKind::Git.label(), what: "Git", open: count(TabKind::Git), first: first(TabKind::Git), always: false },
            ListGroup { label: TabKind::Tool.label(), what: "tool", open: count(TabKind::Tool), first: first(TabKind::Tool), always: false },
            // (Every memo, open or not: the \u{00d7} closes the open ones.)
            ListGroup { label: TabKind::Memo.label(), what: "memo", open: count(TabKind::Memo), first: first(TabKind::Memo), always: true },
        ];
        (rows, groups)
    }

    /// A tab let go off the strip: into the panel there, or a new one.
    fn editor_tab_dropped(&mut self, panel: PanelId, i: usize, drop: Option<(Option<PanelId>, Dock)>) {
        let was = self.win.panel_bars.get(&panel).and_then(|b| b.drag_was);
        match (drop, self.win.editor.tabs.get(i)) {
            (Some((target, side)), Some(t)) => {
                let f = &self.model.docs[t.doc];
                let key = (f.host.clone(), f.path.clone());
                self.tab_to_panel(panel, layout::PanelTab::Editor(key), was, target, side);
            }
            // Let go where nothing is done: back to the tab it showed.
            _ => {
                if let Some(w) = was.filter(|w| *w < self.win.editor.tabs.len()) {
                    self.win.editor.active = w;
                }
            }
        }
    }
}
