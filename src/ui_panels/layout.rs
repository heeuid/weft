//! The window's panels: the layout tree drawn, its borders moved, panels split, closed, moved and docked.

use super::*;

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
                if ui.button(self.closing_words(panel).1).clicked() {
                    self.close_or_hide(panel);
                    ui.close_menu();
                }
            }
        });
    }

    /// Split and close buttons for the side panel or editor being drawn,
    /// after its grip.
    pub(in crate::ui_panels) fn panel_buttons(&mut self, ui: &mut Ui) {
        let panel = self.win.drawing;
        let what = panel.region.name().to_lowercase();
        let split = icons::button(ui, Icon::SplitDown, &format!("another {what} below (right-click: to the right)"));
        if split.clicked() {
            self.split_panel(panel, Dock::Bottom);
        } else if split.secondary_clicked() {
            self.split_panel(panel, Dock::Right);
        }
        // (One of several: an x; the last: a bar, hidden, not the tabs' x.)
        let (icon, _, tip) = self.closing_words(panel);
        if icons::button(ui, icon, &tip).clicked() {
            self.close_or_hide(panel);
        }
    }

    /// What closing `panel` does, as its button and menu show and say it:
    /// one of several, it goes; the last, it is hidden as by its toggle
    /// (its files and place kept, its key and the toolbar's button bring
    /// it back).
    fn closing_words(&self, panel: PanelId) -> (Icon, &'static str, String) {
        let back = |c: Cmd| match self.keys_label(c) {
            k if k.is_empty() => "the toolbar's button brings it back".to_string(),
            k => format!("{k} or the toolbar's button brings it back"),
        };
        match (panel.region, self.panels_of(panel.region).len() > 1) {
            (Region::Editor, true) => (Icon::Cross, "Close this editor", "close this editor (the others stay)".into()),
            (_, true) => (Icon::Cross, "Close this side panel", "close this side panel (the others stay)".into()),
            (Region::Editor, false) => (Icon::Minus, "Hide the editor", format!("hide the editor, its files kept open ({})", back(Cmd::Editor))),
            (_, false) => (Icon::Minus, "Hide the side panel", format!("hide the side panel ({})", back(Cmd::Sidebar))),
        }
    }

    /// One of several side panels or editors closed; the last hidden.
    pub fn close_or_hide(&mut self, panel: PanelId) {
        if self.panels_of(panel.region).len() > 1 {
            self.close_panel(panel);
            return;
        }
        match panel.region {
            Region::Side => self.win.state.sidebar = false,
            Region::Editor => self.win.editor.visible = false,
            Region::Terms => {}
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
        match panel.region {
            Region::Side => {
                self.win.state.side_tabs.remove(&panel.n);
            }
            Region::Editor => {
                self.win.editor_shows.remove(&panel.n);
            }
            Region::Terms => {}
        }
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
    /// Hidden panels (side panel, editor) keep their place in the tree.
    pub fn ui_layout(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        self.win.layout_rect = rect;
        let (side, editor) = (self.win.state.sidebar, self.win.editor.visible);
        let shown = |p: PanelId| match p.region {
            Region::Side => side,
            Region::Editor => editor,
            Region::Terms => true,
        };
        if !self.win.state.layout.contains(PanelId::TERMS) {
            self.win.state.layout = crate::app::Layout::default();
        }
        self.panels_follow_focus();
        let Some(tree) = self.win.state.layout.pruned(&shown) else { return };
        let mut panels = Vec::new();
        let mut dividers = Vec::new();
        tree.rects(rect, &mut panels, &mut dividers);
        self.win.panel_rects = panels.iter().copied().collect();
        let pressed = ui.input(|i| (i.pointer.primary_pressed() || i.pointer.secondary_pressed()).then(|| i.pointer.interact_pos()).flatten());
        for (panel, r) in panels {
            self.win.drawing = panel;
            // A click in a side panel or editor makes it the one commands go to.
            if pressed.is_some_and(|p| r.contains(p)) {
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
    pub fn ui_dock_drop(&mut self, ctx: &egui::Context) {
        let Some(panel) = self.win.dock_drag else { return };
        let area = self.win.layout_rect;
        let (pos, released) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.any_released() || !i.pointer.primary_down()));
        let Some(p) = pos else { return };
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, self.win.id("dock-drop")));
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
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
        let over = self.win.panel_rects.iter().find(|(r, rect)| **r != panel && rect.contains(p)).map(|(r, rect)| (*r, *rect));
        let (target, side, zone, text) = if border < 36.0 || !area.contains(p) {
            let side = nearest(area);
            (None, side, half_of(area, side, 0.3), format!("{} \u{2192} {} edge of the window", panel.name(), side.label()))
        } else if let Some((t, rect)) = over {
            let side = nearest(rect);
            (Some(t), side, half_of(rect, side, 0.5), format!("{} \u{2192} {} of {}", panel.name(), side.label(), t.name().to_lowercase()))
        } else {
            // Over its own panel: nothing to do.
            painter.text(p + vec2(16.0, 16.0), Align2::LEFT_TOP, "drop on another panel or near a window edge", FontId::proportional(12.0), theme::text_dim());
            if released {
                self.win.dock_drag = None;
            }
            return;
        };
        painter.rect(zone.shrink(4.0), CornerRadius::same(8), theme::tint(theme::accent(), 40), Stroke::new(2.0_f32, theme::accent()), egui::StrokeKind::Inside);
        painter.text(zone.center(), Align2::CENTER_CENTER, text, FontId::proportional(15.0), theme::text());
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
