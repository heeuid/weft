//! The window's panels: the layout tree drawn, its borders moved, panels split, closed, moved and docked.

use super::*;

/// A tab dragged off a side panel's or an editor's strip: what the new
/// panel shows.
pub(in crate::ui_panels) enum PanelTab {
    /// A file's (host, path).
    Editor((String, String)),
    Side(SideTab),
}

impl App {
    /// Drag handle that moves the panel being drawn to another window edge
    /// or beside another panel (drop zones are drawn by `ui_dock_drop`);
    /// right-click for the same choices, and to split or close the panel.
    pub(in crate::ui_panels) fn dock_grip(&mut self, ui: &mut Ui) {
        let panel = self.win.drawing;
        let (rect, resp) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::click_and_drag());
        let active = resp.hovered() || resp.dragged() || self.win.dock_drag == Some(panel);
        let c = if active { theme::text() } else { theme::text_faint() };
        for row in 0..3 {
            for col in 0..2 {
                let p = pos2(rect.center().x - 2.5 + col as f32 * 5.0, rect.center().y - 5.0 + row as f32 * 5.0);
                ui.painter().circle_filled(p, 1.3, c);
            }
        }
        let resp = resp.on_hover_cursor(egui::CursorIcon::Grab).on_hover_text("drag onto another panel or a window edge to move this panel (right-click: menu)");
        if resp.drag_started() {
            self.win.dock_drag = Some(panel);
        }
        resp.context_menu(|ui| {
            for d in Dock::ALL {
                if ui.button(format!("Move to the {} edge", d.label())).clicked() {
                    self.move_panel(panel, None, d);
                    ui.close_menu();
                }
            }
            if panel.region != Region::Terms {
                ui.separator();
                if ui.button("Split right").clicked() {
                    self.split_panel(panel, Dock::Right);
                    ui.close_menu();
                }
                if ui.button("Split down").clicked() {
                    self.split_panel(panel, Dock::Bottom);
                    ui.close_menu();
                }
                if ui.button("Minimize").clicked() {
                    self.minimize_panel(panel);
                    ui.close_menu();
                }
                if ui.button(self.closing_words(panel).0).clicked() {
                    self.close_or_hide(panel);
                    ui.close_menu();
                }
            } else {
                ui.separator();
                if ui.add_enabled(self.can_minimize(panel), egui::Button::new("Minimize")).clicked() {
                    self.minimize_panel(panel);
                    ui.close_menu();
                }
            }
        });
    }

    /// Split, minimize and close buttons for the side panel or editor
    /// being drawn, after its grip (docs/architecture.md 1.1, rule 3: `–`
    /// minimizes, `×` closes).
    pub(in crate::ui_panels) fn panel_buttons(&mut self, ui: &mut Ui) {
        // (Close together, as the terminal's tab bar: the tabs' room.)
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.panel_buttons_in(ui);
        });
    }

    fn panel_buttons_in(&mut self, ui: &mut Ui) {
        let panel = self.win.drawing;
        let what = panel.region.name().to_lowercase();
        let split = icons::button(ui, Icon::SplitDown, &format!("another {what} below (right-click: to the right)"));
        if split.clicked() {
            self.split_panel(panel, Dock::Bottom);
        } else if split.secondary_clicked() {
            self.split_panel(panel, Dock::Right);
        }
        if icons::button(ui, Icon::Minus, &format!("minimize this {what} into the status bar")).clicked() {
            self.minimize_panel(panel);
        }
        if icons::button(ui, Icon::Cross, &self.closing_words(panel).1).clicked() {
            self.close_or_hide(panel);
        }
    }

    /// What closing `panel` does, as its menus and button say it: one of
    /// several, it goes; the last, it is hidden as by its toggle (its files
    /// and place kept, its key and the status bar's button bring it back).
    pub(in crate::ui_panels) fn closing_words(&self, panel: PanelId) -> (&'static str, String) {
        let back = |c: Cmd| match self.keys_label(c) {
            k if k.is_empty() => "the status bar's button brings it back".to_string(),
            k => format!("{k} or the status bar's button brings it back"),
        };
        match (panel.region, self.panels_of(panel.region).len() > 1) {
            (Region::Editor, true) => ("Close this editor", "close this editor (the others stay)".into()),
            (_, true) => ("Close this side panel", "close this side panel (the others stay)".into()),
            (Region::Editor, false) => ("Close the editor", format!("close the editor, its files kept open ({})", back(Cmd::Editor))),
            (_, false) => ("Close the side panel", format!("close the side panel ({})", back(Cmd::Sidebar))),
        }
    }

    /// One of several side panels or editors closed; the last hidden (not
    /// minimized: its toggle brings it back).
    pub fn close_or_hide(&mut self, panel: PanelId) {
        if self.panels_of(panel.region).len() > 1 {
            self.close_panel(panel);
            return;
        }
        self.win.state.minimized.retain(|p| *p != panel);
        match panel.region {
            Region::Side => self.win.state.sidebar = false,
            Region::Editor => self.win.editor.visible = false,
            Region::Terms => {}
        }
    }

    /// Whether `p` is on screen: in the layout, its kind not hidden, not
    /// minimized.
    pub(crate) fn panel_on_screen(&self, p: PanelId) -> bool {
        let on = match p.region {
            Region::Side => self.win.state.sidebar,
            Region::Editor => self.win.editor.visible,
            Region::Terms => true,
        };
        on && !self.win.state.minimized.contains(&p) && self.win.state.layout.contains(p)
    }

    /// `panel` can be minimized: on screen, and not the only panel there
    /// (the window is never left empty).
    pub(crate) fn can_minimize(&self, panel: PanelId) -> bool {
        let mut all = Vec::new();
        self.win.state.layout.panels(&mut all);
        self.panel_on_screen(panel) && all.iter().any(|p| *p != panel && self.panel_on_screen(*p))
    }

    /// Panel `panel` minimized into the status bar (docs/architecture.md
    /// 1.1, rule 3): out of the layout, the others taking its room; its
    /// place, tabs and view kept. Commands for its kind go to another one
    /// on screen, if any. The terminal's tabs stay, the active one picked
    /// in the status bar; what is typed goes to a panel on screen.
    pub fn minimize_panel(&mut self, panel: PanelId) {
        if !self.can_minimize(panel) {
            return;
        }
        let keys_here = self.key_panel() == panel;
        self.win.state.minimized.push(panel);
        if panel.region == Region::Terms {
            self.win.focus_term = false;
            let ctx = self.model.ctx.clone();
            if let Some(f) = ctx.memory(|m| m.focused()).filter(|f| self.model.panes.keys().any(|id| *f == Id::new(("pane", *id)))) {
                ctx.memory_mut(|m| m.surrender_focus(f));
            }
            let mut all = Vec::new();
            self.win.state.layout.panels(&mut all);
            if let Some(o) = all.into_iter().find(|p| self.panel_on_screen(*p)) {
                self.win.last_panel = o;
                self.focus_panel(o);
            }
            self.save_settings();
            return;
        }
        if keys_here {
            self.win.focus_term = true;
        }
        if self.win.last_panel == panel {
            self.win.last_panel = PanelId::TERMS;
        }
        let focused = match panel.region {
            Region::Side => self.win.side_focus,
            Region::Editor => self.win.editor_focus,
            Region::Terms => return,
        } == panel.n;
        let other = self.panels_of(panel.region).into_iter().find(|p| !self.win.state.minimized.contains(p));
        if let (true, Some(o)) = (focused, other) {
            self.focus_panel(o);
        }
        self.save_settings();
    }

    /// A minimized panel back where it was, the one its kind's commands go to.
    pub fn restore_panel(&mut self, panel: PanelId) {
        self.win.state.minimized.retain(|p| *p != panel);
        match panel.region {
            Region::Side => self.win.state.sidebar = true,
            Region::Editor => self.win.editor.visible = true,
            Region::Terms => self.win.focus_term = true,
        }
        self.win.last_panel = panel;
        self.focus_panel(panel);
        self.save_settings();
    }

    /// Whether a side panel (or an editor) is on screen: its kind not
    /// hidden, and not all of them minimized.
    pub fn region_shown(&self, region: Region) -> bool {
        let on = match region {
            Region::Side => self.win.state.sidebar,
            Region::Editor => self.win.editor.visible,
            Region::Terms => true,
        };
        on && self.panels_of(region).iter().any(|p| !self.win.state.minimized.contains(p))
    }

    /// The side panels (or editors, or the terminal) on screen for
    /// something shown there (a file opened, a view asked for, a tab
    /// opened, a command run): hidden by their toggle, they come back; all
    /// minimized, they all come back.
    pub fn show_region(&mut self, region: Region) {
        if self.region_shown(region) {
            return;
        }
        match region {
            Region::Side => self.win.state.sidebar = true,
            Region::Editor => self.win.editor.visible = true,
            Region::Terms => self.win.focus_term = true,
        }
        if !self.region_shown(region) {
            let mine = self.panels_of(region);
            self.win.state.minimized.retain(|p| !mine.contains(p));
            self.save_settings();
        }
    }

    /// The side panel's or the editor's toggle (its key, the status bar's
    /// button): on screen, hidden; otherwise shown (`show_region`).
    pub fn toggle_region(&mut self, region: Region) {
        if !self.region_shown(region) {
            self.show_region(region);
            return;
        }
        match region {
            Region::Side => self.win.state.sidebar = false,
            Region::Editor => self.win.editor.visible = false,
            Region::Terms => self.minimize_panel(PanelId::TERMS),
        }
    }

    /// A side panel's or editor's name where it is listed (the status bar):
    /// its kind and the tab it shows.
    pub(in crate::ui_panels) fn panel_title(&self, p: PanelId) -> String {
        match p.region {
            Region::Editor => {
                let memo_dir = format!("{}/", self.memo_dir());
                let shown = self.win.editor_shows.get(&p.n).and_then(|(h, path)| self.win.editor.tabs.iter().find(|t| {
                    let f = &self.model.docs[t.doc];
                    &f.host == h && &f.path == path
                }));
                match shown {
                    Some(t) => format!("Editor \u{00b7} {}", super::editor_ui::tab_name(t, &self.model.docs[t.doc], &memo_dir)),
                    None => "Editor".into(),
                }
            }
            Region::Side => {
                let tab = if p.n == self.win.side_focus { Some(self.win.side.tab) } else { self.win.state.side_tabs.get(&p.n).copied() };
                match tab.and_then(|t| SIDE_TABS.iter().find(|s| s.0 == t)) {
                    Some(s) => format!("Side panel \u{00b7} {}", s.1),
                    None => "Side panel".into(),
                }
            }
            Region::Terms => match self.win.tabs.get(self.win.active_tab) {
                Some(t) => format!("Terminal \u{00b7} {}", t.title(self.model.panes.get(&t.active))),
                None => "Terminal".into(),
            },
        }
    }

    /// The side panels or editors in the layout.
    pub fn panels_of(&self, region: Region) -> Vec<PanelId> {
        let mut all = Vec::new();
        self.win.state.layout.panels(&mut all);
        all.retain(|p| p.region == region);
        all
    }

    /// Another side panel or editor beside `panel`, half its space: a side
    /// panel shows another tab, an editor the same file.
    pub fn split_panel(&mut self, panel: PanelId, side: Dock) {
        let new = PanelId { region: panel.region, n: self.win.state.layout.free_n(panel.region) };
        let layout = std::mem::take(&mut self.win.state.layout);
        self.win.state.layout = layout.split(panel, new, side);
        match panel.region {
            Region::Side => {
                let tab = self.win.state.side_tabs.get(&panel.n).copied().unwrap_or(self.win.side.tab);
                let other = if tab == SideTab::Files { SideTab::Search } else { SideTab::Files };
                self.win.state.side_tabs.insert(new.n, other);
                // The new one starts where this one is, but stays put when the
                // terminal moves (pick another host in its header: two hosts
                // side by side, drag files across to copy them).
                let mut view = self.win.side_views.get(&panel.n).cloned().unwrap_or_else(|| self.side_view());
                view.follow = false;
                self.win.side_views.insert(new.n, view);
                self.win.state.sidebar = true;
            }
            Region::Editor => {
                if let Some(shown) = self.win.editor_shows.get(&panel.n).cloned() {
                    self.win.editor_shows.insert(new.n, shown);
                }
                self.win.editor.visible = true;
            }
            Region::Terms => {}
        }
        self.save_settings();
    }

    /// Close one of several side panels or editors (the last one is hidden
    /// with its toggle instead, so it comes back where it was).
    pub fn close_panel(&mut self, panel: PanelId) {
        if self.panels_of(panel.region).len() < 2 {
            return;
        }
        if let Some(rest) = std::mem::take(&mut self.win.state.layout).remove(panel) {
            self.win.state.layout = rest;
        }
        self.win.state.minimized.retain(|p| *p != panel);
        match panel.region {
            Region::Side => {
                self.win.state.side_tabs.remove(&panel.n);
            }
            Region::Editor => {
                self.win.editor_shows.remove(&panel.n);
            }
            Region::Terms => {}
        }
        self.win.panel_bars.remove(&panel);
        let first = self.panels_of(panel.region).first().map(|p| p.n).unwrap_or(0);
        match panel.region {
            Region::Side if self.win.side_focus == panel.n => self.win.side_focus = first,
            Region::Editor if self.win.editor_focus == panel.n => self.win.editor_focus = first,
            _ => {}
        }
        self.save_settings();
    }

    /// Move a panel next to another one (or to a window edge) and remember it.
    pub fn move_panel(&mut self, panel: PanelId, target: Option<PanelId>, side: Dock) {
        let layout = std::mem::take(&mut self.win.state.layout);
        self.win.state.layout = layout.moved(panel, target, side);
        self.save_settings();
    }

    /// The panel the keyboard is in, the tab commands' (docs/architecture.md
    /// 1.1, rule 2): the terminal when a pane has it, else the panel of the
    /// field that has it, else the one last clicked in.
    pub(in crate::ui_panels) fn key_panel(&self) -> PanelId {
        let ctx = &self.model.ctx;
        let terms = !self.win.state.minimized.contains(&PanelId::TERMS);
        if let Some(f) = ctx.memory(|m| m.focused()).filter(|_| !self.key_in_popup()) {
            if terms && self.win.pane_rects.iter().any(|(id, _)| f == Id::new(("pane", *id))) {
                return PanelId::TERMS;
            }
            let at = ctx.read_response(f).map(|r| r.rect.center());
            if let Some(p) = at.and_then(|at| self.win.panel_rects.iter().find(|(_, r)| r.contains(at))).map(|(p, _)| *p) {
                return p;
            }
        }
        if self.win.panel_rects.contains_key(&self.win.last_panel) {
            self.win.last_panel
        } else if terms {
            PanelId::TERMS
        } else {
            self.win.panel_rects.keys().min_by_key(|p| (p.region as u8, p.n)).copied().unwrap_or(PanelId::TERMS)
        }
    }

    /// Has a popup (Help, Settings…: not a panel, drawn above them) the
    /// keyboard? The tab keys are then no panel's (a search field in
    /// Help over an editor is not that editor's).
    pub(in crate::ui_panels) fn key_in_popup(&self) -> bool {
        let ctx = &self.model.ctx;
        ctx.memory(|m| m.focused()).and_then(|f| ctx.read_response(f)).is_some_and(|r| r.layer_id.order != egui::Order::Background)
    }

    /// Make side panel or editor `p` the one commands go to: its own tab
    /// and view brought in (between frames the shared state is the
    /// focused one's).
    pub(in crate::ui_panels) fn focus_panel(&mut self, p: PanelId) {
        match p.region {
            Region::Side if p.n != self.win.side_focus => {
                self.win.side_focus = p.n;
                if let Some(&tab) = self.win.state.side_tabs.get(&p.n) {
                    self.win.side.tab = tab;
                }
                if let Some(v) = self.win.side_views.get(&p.n).cloned() {
                    self.set_side_view(v);
                }
            }
            Region::Editor if p.n != self.win.editor_focus => {
                self.win.editor_focus = p.n;
                let shows = self.win.editor_shows.get(&p.n).and_then(|(h, path)| self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| &f.host == h && &f.path == path));
                if let Some(i) = shows {
                    self.win.editor.active = i;
                }
            }
            _ => {}
        }
    }

    /// What changed since the last frame for "the" side panel or editor (a
    /// command picked a tab, a file was opened) belongs to the focused one;
    /// a focus on a panel that is gone moves to the first.
    pub(in crate::ui_panels) fn panels_follow_focus(&mut self) {
        let sides = self.panels_of(Region::Side);
        if !sides.iter().any(|p| p.n == self.win.side_focus) {
            self.win.side_focus = sides.first().map_or(0, |p| p.n);
        }
        let editors = self.panels_of(Region::Editor);
        if !editors.iter().any(|p| p.n == self.win.editor_focus) {
            self.win.editor_focus = editors.first().map_or(0, |p| p.n);
        }
        self.win.state.side_tabs.insert(self.win.side_focus, self.win.side.tab);
        let view = self.side_view();
        self.win.side_views.insert(self.win.side_focus, view);
        if let Some(f) = self.tab_doc(self.win.editor.active) {
            self.win.editor_shows.insert(self.win.editor_focus, (f.host.clone(), f.path.clone()));
        }
    }

    /// Editor `n`: the open files (shared), showing its own one. The find
    /// bar and a selection waiting to be made belong to the focused editor.
    pub(in crate::ui_panels) fn editor_panel(&mut self, ui: &mut Ui, n: u32) {
        let focused = n == self.win.editor_focus;
        let shows = self.win.editor_shows.get(&n).and_then(|(h, p)| self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| &f.host == h && &f.path == p));
        if let Some(i) = shows {
            self.win.editor.active = i;
        }
        let held = (!focused).then(|| (self.win.editor.find.take(), self.win.editor.select.take()));
        self.ui_editor(ui);
        if let Some((find, select)) = held {
            self.win.editor.find = find;
            self.win.editor.select = select;
        }
        if let Some(f) = self.tab_doc(self.win.editor.active) {
            self.win.editor_shows.insert(n, (f.host.clone(), f.path.clone()));
        }
    }

    /// The panels where the layout tree puts them, with draggable dividers.
    /// Hidden and minimized panels (side panel, editor) keep their place in
    /// the tree.
    pub fn ui_layout(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        self.win.layout_rect = rect;
        let (side, editor) = (self.win.state.sidebar, self.win.editor.visible);
        let minimized = self.win.state.minimized.clone();
        let shown = |p: PanelId| {
            !minimized.contains(&p)
                && match p.region {
                    Region::Side => side,
                    Region::Editor => editor,
                    Region::Terms => true,
                }
        };
        if !self.win.state.layout.contains(PanelId::TERMS) {
            self.win.state.layout = crate::app::Layout::default();
        }
        self.panels_follow_focus();
        // Nothing left on screen (the terminal minimized, then the last
        // other panel hidden; or so saved): the terminal comes back.
        let tree = match self.win.state.layout.pruned(&shown) {
            Some(t) => t,
            None if minimized.contains(&PanelId::TERMS) => {
                self.win.state.minimized.retain(|p| *p != PanelId::TERMS);
                self.win.focus_term = true;
                let minimized = self.win.state.minimized.clone();
                let shown = |p: PanelId| {
                    !minimized.contains(&p)
                        && match p.region {
                            Region::Side => side,
                            Region::Editor => editor,
                            Region::Terms => true,
                        }
                };
                let Some(t) = self.win.state.layout.pruned(&shown) else { return };
                self.save_settings();
                t
            }
            None => return,
        };
        let mut panels = Vec::new();
        let mut dividers = Vec::new();
        tree.rects(rect, &mut panels, &mut dividers);
        self.win.panel_rects = panels.iter().copied().collect();
        let pressed = ui.input(|i| (i.pointer.primary_pressed() || i.pointer.secondary_pressed()).then(|| i.pointer.interact_pos()).flatten());
        for (panel, r) in panels {
            self.win.drawing = panel;
            // A click in a side panel or editor makes it the one commands go
            // to (not one in a popup above it).
            if pressed.is_some_and(|p| r.contains(p) && ui.ctx().layer_id_at(p).is_none_or(|l| l.order == egui::Order::Background)) {
                self.win.last_panel = panel;
                match panel.region {
                    Region::Side => self.win.side_focus = panel.n,
                    Region::Editor => self.win.editor_focus = panel.n,
                    Region::Terms => {}
                }
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(r).id_salt(("panel", panel.region, panel.n)), |ui| {
                ui.set_clip_rect(r.intersect(ui.clip_rect()));
                match panel.region {
                    Region::Side | Region::Editor => {
                        let margin = if panel.region == Region::Side { egui::Margin::symmetric(8, 0) } else { egui::Margin::symmetric(8, 6) };
                        egui::Frame::new().fill(theme::bg_base()).inner_margin(margin).show(ui, |ui| {
                            ui.set_min_size(ui.available_size());
                            if panel.region == Region::Side {
                                self.side_panel(ui, panel.n);
                            } else {
                                self.editor_panel(ui, panel.n);
                            }
                        });
                    }
                    Region::Terms => {
                        // Terminal panel: its tab bar, then the active tab's panes.
                        // Focus mode: the panes only, and a way out.
                        if self.win.focus_mode.is_some() {
                            // The label has a strip of its own above the
                            // panes: drawn over them it covered a split
                            // pane's zoom and close buttons.
                            let strip = egui::Rect::from_min_size(r.min, vec2(r.width(), 24.0));
                            let body = egui::Rect::from_min_max(pos2(r.left(), strip.bottom()), r.max);
                            ui.painter().rect_filled(strip, CornerRadius::ZERO, theme::bg_base());
                            ui.painter().rect_filled(body, CornerRadius::ZERO, theme::bg_term());
                            ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt("panes"), |ui| self.ui_panes(ui));
                            let keys = self.keys_label(Cmd::FocusMode);
                            let label = if keys.is_empty() { "FOCUS · click to leave".to_string() } else { format!("FOCUS · {keys} or click to leave") };
                            let g = ui.painter().layout_no_wrap(label, FontId::proportional(11.0), theme::accent());
                            let pill = egui::Rect::from_min_size(pos2(r.right() - g.size().x - 28.0, strip.center().y - 9.0), vec2(g.size().x + 16.0, 18.0));
                            let resp = ui.interact(pill, self.win.id("focus-pill"), Sense::click());
                            let alpha = if resp.hovered() { 90 } else { 28 };
                            ui.painter().rect_filled(pill, CornerRadius::same(9), theme::tint(theme::accent(), alpha));
                            let text_alpha = if resp.hovered() { 255 } else { 120 };
                            ui.painter().galley(pos2(pill.left() + 8.0, pill.center().y - g.size().y / 2.0), g, theme::tint(theme::accent(), text_alpha));
                            if resp.clicked() {
                                self.run_cmd(Cmd::FocusMode);
                            }
                            return;
                        }
                        let bar = egui::Rect::from_min_size(r.min, vec2(r.width(), 34.0));
                        let body = egui::Rect::from_min_max(pos2(r.left(), bar.bottom()), r.max);
                        ui.painter().rect_filled(bar, CornerRadius::ZERO, theme::bg_base());
                        ui.painter().rect_filled(body, CornerRadius::ZERO, theme::bg_term());
                        let inner = egui::Rect::from_min_max(pos2(bar.left() + 6.0, bar.top() + 4.0), pos2(bar.right() - 6.0, bar.bottom()));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(inner).id_salt("tabbar"), |ui| self.ui_tabbar(ui));
                        ui.scope_builder(egui::UiBuilder::new().max_rect(body).id_salt("panes"), |ui| self.ui_panes(ui));
                    }
                }
            });
        }
        // Back to the focused side panel's tab and editor's file, for commands.
        if let Some(&tab) = self.win.state.side_tabs.get(&self.win.side_focus) {
            self.win.side.tab = tab;
        }
        if let Some(v) = self.win.side_views.get(&self.win.side_focus).cloned() {
            self.set_side_view(v);
        }
        let focused_file = self.win.editor_shows.get(&self.win.editor_focus).and_then(|(h, p)| self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| &f.host == h && &f.path == p));
        if let Some(i) = focused_file {
            self.win.editor.active = i;
        }
        self.win.drawing = PanelId::TERMS;
        // Where a vertical border meets a horizontal one (three panels
        // around a point): one grip moves both, laid over the borders.
        let junctions = crate::app::panel_junctions(&dividers);
        // Over a junction the two borders under it stand aside (unless one
        // is already being dragged): right on the point, the thin border
        // used to win and the junction only caught the pointer a little off it.
        const JUNCTION: f32 = 20.0;
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let near = |i: usize| {
            pointer.is_some_and(|p| junctions.iter().any(|j| (j.0.contains(&i) || j.1.contains(&i)) && egui::Rect::from_center_size(j.2, vec2(JUNCTION, JUNCTION)).contains(p)))
        };
        for (i, &(id, handle, vertical, _)) in dividers.iter().enumerate() {
            let did = Id::new(("panel-divider", id));
            if near(i) && !ui.ctx().is_being_dragged(did) {
                ui.painter().rect_filled(handle, CornerRadius::ZERO, theme::border());
                continue;
            }
            let resp = ui.interact(handle.expand(2.0), did, Sense::drag());
            let hot = resp.hovered() || resp.dragged();
            if hot {
                ui.ctx().set_cursor_icon(if vertical { egui::CursorIcon::ResizeHorizontal } else { egui::CursorIcon::ResizeVertical });
            }
            ui.painter().rect_filled(handle, CornerRadius::ZERO, if hot { theme::tint(theme::accent(), 140) } else { theme::border() });
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    self.move_borders(&tree, rect, &dividers, &[(id, if vertical { p.x } else { p.y })]);
                }
            }
            if resp.drag_stopped() {
                self.save_settings();
            }
        }
        for (vs, hs, at) in junctions {
            let ids: Vec<u32> = vs.iter().chain(&hs).map(|&i| dividers[i].0).collect();
            let zone = egui::Rect::from_center_size(at, vec2(JUNCTION, JUNCTION));
            let resp = ui.interact(zone, Id::new(("panel-junction", ids)), Sense::drag());
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Move);
                ui.painter().circle_filled(at, 5.0, theme::accent());
            }
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    // Every border there: verticals follow x, horizontals y.
                    let moves: Vec<(u32, f32)> = vs.iter().map(|&i| (dividers[i].0, p.x)).chain(hs.iter().map(|&i| (dividers[i].0, p.y))).collect();
                    self.move_borders(&tree, rect, &dividers, &moves);
                }
            }
            if resp.drag_stopped() {
                self.save_settings();
            }
        }
    }

    /// Borders moved to these places (window coordinates along each one's
    /// axis), every other border shown kept where it is: only the panels
    /// beside a moved border change.
    pub(in crate::ui_panels) fn move_borders(&mut self, shown: &crate::app::Layout, rect: egui::Rect, dividers: &[(u32, egui::Rect, bool, egui::Rect)], moves: &[(u32, f32)]) {
        let mut at: HashMap<u32, f32> = dividers.iter().map(|d| (d.0, if d.2 { d.1.center().x } else { d.1.center().y })).collect();
        at.extend(moves.iter().copied());
        let mut fitted = shown.clone();
        fitted.refit(rect, &at);
        let mut ratios = Vec::new();
        fitted.ratios(&mut ratios);
        for (id, r) in ratios {
            if let Some(ratio) = self.win.state.layout.ratio_mut(id) {
                *ratio = r;
            }
        }
    }

    /// While a panel is dragged by its grip: highlight where it would go —
    /// a half of the panel under the pointer, or a window edge near the
    /// border — and move it there on release.
    /// Where something dragged to `p` lands (a panel by its grip, a tab
    /// off its strip): beside the panel under it (not `skip`) on its
    /// nearest side, or along the window edge it is near; the zone to light.
    pub(in crate::ui_panels) fn panel_drop_at(&self, p: egui::Pos2, skip: Option<PanelId>) -> Option<(Option<PanelId>, Dock, egui::Rect)> {
        let area = self.win.layout_rect;
        let nearest = |r: egui::Rect| {
            let fx = (p.x - r.left()) / r.width();
            let fy = (p.y - r.top()) / r.height();
            [(Dock::Left, fx), (Dock::Right, 1.0 - fx), (Dock::Top, fy), (Dock::Bottom, 1.0 - fy)].into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).map(|t| t.0).unwrap_or(Dock::Left)
        };
        let half_of = |r: egui::Rect, side: Dock, frac: f32| match side {
            Dock::Left => egui::Rect::from_min_max(r.min, pos2(r.left() + r.width() * frac, r.bottom())),
            Dock::Right => egui::Rect::from_min_max(pos2(r.right() - r.width() * frac, r.top()), r.max),
            Dock::Top => egui::Rect::from_min_max(r.min, pos2(r.right(), r.top() + r.height() * frac)),
            Dock::Bottom => egui::Rect::from_min_max(pos2(r.left(), r.bottom() - r.height() * frac), r.max),
        };
        // Within this distance of the window border: the window edge.
        let border = [p.x - area.left(), area.right() - p.x, p.y - area.top(), area.bottom() - p.y].into_iter().fold(f32::MAX, f32::min);
        let over = self.win.panel_rects.iter().find(|(r, rect)| Some(**r) != skip && rect.contains(p)).map(|(r, rect)| (*r, *rect));
        if border < 36.0 || !area.contains(p) {
            let side = nearest(area);
            Some((None, side, half_of(area, side, 0.3)))
        } else {
            over.map(|(t, rect)| {
                let side = nearest(rect);
                (Some(t), side, half_of(rect, side, 0.5))
            })
        }
    }

    /// Where it would land, said: "right of the editor", "left edge of the window".
    pub(in crate::ui_panels) fn drop_words(target: Option<PanelId>, side: Dock) -> String {
        match target {
            Some(t) => format!("{} of {}", side.label(), t.name().to_lowercase()),
            None => format!("{} edge of the window", side.label()),
        }
    }

    /// The zone something dragged would land in, lit, with what it does.
    pub(in crate::ui_panels) fn paint_drop_zone(&self, ctx: &egui::Context, zone: egui::Rect, text: &str) {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, self.win.id("dock-drop")));
        painter.rect(zone.shrink(4.0), CornerRadius::same(8), theme::tint(theme::accent(), 40), Stroke::new(2.0_f32, theme::accent()), egui::StrokeKind::Inside);
        painter.text(zone.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), theme::text());
    }

    /// A tab of side panel or editor `from` dragged off its strip: where
    /// it would open as a panel of its own, lit. None out of the window,
    /// or over the middle of `from` itself (let go there, nothing is done:
    /// its own panel is split from near its edges only, as VS Code's).
    pub(in crate::ui_panels) fn tab_drop(&self, ctx: &egui::Context, from: PanelId, bar: &crate::window::TabBar, what: &str) -> Option<(Option<PanelId>, Dock, String)> {
        let p = bar.drag_at.filter(|_| bar.torn && bar.drag.is_some())?;
        if !ctx.screen_rect().contains(p) {
            return None;
        }
        let (target, side, zone) = self.panel_drop_at(p, None)?;
        if let (Some(t), Some(r)) = (target, self.win.panel_rects.get(&from)) {
            let edge = r.shrink2(vec2(r.width() * 0.25, r.height() * 0.25));
            if t == from && edge.contains(p) {
                return None;
            }
        }
        let text = format!("{what} \u{2192} {}", App::drop_words(target, side));
        self.paint_drop_zone(ctx, zone, &text);
        Some((target, side, text))
    }

    /// A tab dragged off a side panel's or an editor's strip and let go:
    /// a new panel of its kind there showing it (VS Code's editor groups).
    /// The panel it came from goes back to the tab it showed before the
    /// drag (`was`, its strip's index), or to the next one if that was
    /// this one; the new one is where the commands go. (Called
    /// while `from` is drawn: the shared state is its own, and is left
    /// so; the new one's is in its maps, brought in at the frame's end.)
    pub(in crate::ui_panels) fn tab_to_panel(&mut self, from: PanelId, tab: PanelTab, was: Option<usize>, target: Option<PanelId>, side: Dock) {
        let region = from.region;
        let new = PanelId { region, n: self.win.state.layout.free_n(region) };
        let layout = std::mem::take(&mut self.win.state.layout);
        self.win.state.layout = layout.added(new, target, side);
        if !self.win.state.layout.contains(new) {
            return;
        }
        match tab {
            PanelTab::Editor(key) => {
                let keys: Vec<(String, String)> = self.win.editor.tabs.iter().map(|t| {
                    let f = &self.model.docs[t.doc];
                    (f.host.clone(), f.path.clone())
                }).collect();
                let Some(i) = keys.iter().position(|k| *k == key) else { return };
                match was.filter(|w| *w != i && *w < keys.len()) {
                    Some(w) => self.win.editor.active = w,
                    None => {
                        if let Some(next) = (i + 1 < keys.len()).then_some(i + 1).or(i.checked_sub(1)) {
                            self.win.editor.active = next;
                        }
                    }
                }
                self.win.editor_shows.insert(new.n, key);
                self.win.editor_focus = new.n;
            }
            PanelTab::Side(t) => {
                let mut view = self.side_view();
                view.follow = false;
                let at = SIDE_TABS.iter().position(|s| s.0 == t).unwrap_or(0);
                self.win.side.tab = match was.filter(|w| *w != at).and_then(|w| SIDE_TABS.get(w)) {
                    Some(s) => s.0,
                    None => SIDE_TABS[(at + 1) % SIDE_TABS.len()].0,
                };
                self.win.state.side_tabs.insert(new.n, t);
                self.win.side_views.insert(new.n, view);
                self.win.side_focus = new.n;
            }
        }
        self.win.last_panel = new;
        self.save_settings();
    }

    pub fn ui_dock_drop(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.win.dock_drag else { return };
        let (pos, released) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_released() || !i.pointer.primary_down()));
        let Some(p) = pos else { return };
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let (target, side, zone) = if let Some(t) = self.panel_drop_at(p, Some(panel)) {
            t
        } else {
            let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, self.win.id("dock-drop")));
            // Over its own panel: nothing to do.
            painter.text(p + vec2(16.0, 16.0), Align2::LEFT_TOP, "drop on another panel or near a window edge", FontId::proportional(12.0), theme::text_dim());
            if released {
                self.win.dock_drag = None;
            }
            return;
        };
        self.paint_drop_zone(ctx, zone, &format!("{} \u{2192} {}", panel.name(), App::drop_words(target, side)));
        if released {
            self.win.dock_drag = None;
            self.move_panel(panel, target, side);
        }
    }
}

#[cfg(test)]
mod tests {

    /// Two side panels: the first follows the terminal, the one split off
    /// stays put. With the second clicked last, the first still follows.
    #[test]
    fn side_panels_that_follow_the_terminal_follow_it() {
        use crate::app::{PanelId, Region};
        let dir = std::env::temp_dir().join(format!("weft-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, crate::theme::DEFAULT_FONT, crate::theme::DEFAULT_ICON_FONT);
        let mut app = crate::app::App::new_in(ctx.clone(), crate::host::DataDir::at(&dir));
        app.win.state.sidebar = true;
        app.win.side.follow = true;
        app.set_root("local", "C:/start");
        app.split_panel(PanelId::first(Region::Side), crate::app::Dock::Bottom);
        let frame = |app: &mut crate::app::App| {
            let _ = ctx.run(Default::default(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| app.ui_layout(ui));
            });
        };
        frame(&mut app);
        // The second one clicked last: it becomes the focus, with its own view
        // (as a click in it does while the panels are drawn).
        app.win.side_focus = 1;
        let v = app.win.side_views[&1].clone();
        app.set_side_view(v);
        frame(&mut app);
        app.follow_terminal("local", "C:/moved");
        frame(&mut app);
        let root = |app: &crate::app::App, n: u32| app.win.side_views.get(&n).and_then(|v| v.root.clone()).map(|r| r.1);
        assert_eq!(root(&app, 0).as_deref(), Some("C:/moved"), "the first follows the terminal");
        assert_eq!(root(&app, 1).as_deref(), Some("C:/start"), "the split-off one stays");
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
