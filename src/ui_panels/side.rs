//! The side panel: its tabs (Files, Git, Commands, History, Search, Procs,
//! Outline)
//! and which one shows.

use super::*;

mod files;
mod blocks;
mod history;
mod search;
mod procs;
mod outline;

/// The side panel's views, in their order on its strip.
pub(in crate::ui_panels) const SIDE_TABS: [(SideTab, &str); 7] =
    [(SideTab::Files, "Files"), (SideTab::Git, "Git"), (SideTab::Blocks, "Commands"), (SideTab::History, "History"), (SideTab::Search, "Search"), (SideTab::Procs, "Procs"), (SideTab::Outline, "Outline")];

impl App {
    pub fn ui_sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        // Its views on the shared strip: a fixed set, so those that fit
        // are shown (the open one always) and the rest are in the list
        // (as VS Code's panel), not scrolled.
        const TABS: [(SideTab, &str); 7] = SIDE_TABS;
        let tabs: Vec<StripTab> = TABS.iter().map(|(_, l)| StripTab { title: l.to_string(), tip: String::new(), mark: Mark::None, line: None, color: None, italic: false }).collect();
        let active = TABS.iter().position(|t| t.0 == self.win.side.tab).unwrap_or(0);
        let panel = self.win.drawing;
        let mut bar = self.win.panel_bars.remove(&panel).unwrap_or_default();
        let list = self.win.id(("side-tabs", panel.n));
        let keys = self.keys_label(Cmd::TabList);
        let mut acts = Vec::new();
        let mut picked = None;
        // A view dragged off the strip: a new side panel where it is let go.
        let dragged = bar.drag.and_then(|i| TABS.get(i)).map(|t| t.1);
        let drop = dragged.and_then(|name| self.tab_drop(ui.ctx(), panel, &bar, &format!("{name} in a new side panel")));
        let landing = bar.torn.then(|| drop.as_ref().map(|d| d.2.clone()).unwrap_or_else(|| "let go over a panel: a new side panel there".to_string()));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.dock_grip(ui);
            self.panel_buttons(ui);
            let opts = StripOpts {
                salt: self.win.id(("side-strip", panel.n)),
                active,
                closable: false,
                movable: true,
                tear: true,
                reserve: 0.0,
                least: 0.0,
                fit: true,
                list_w: strip::list_button_width(ui, TABS.len()),
                has_menu: false,
                editing: None,
                landing,
                incoming: None,
                hint: "click: show \u{00b7} drag off the strip: a new side panel",
            };
            let out = strip::tab_strip(ui, &mut bar, &tabs, &opts, &mut |_, _, _| false, &mut |_, _, _| {});
            acts = out.acts;
            // (Shown when some are left out, and for its command.)
            if !out.left_out.is_empty() || bar.open_list || ui.memory(|m| m.is_popup_open(list)) {
                let resp = strip::list_button(ui, &mut bar, list, TABS.len(), &keys);
                let names: Vec<&str> = out.left_out.iter().map(|&i| TABS[i].1).collect();
                let resp = if names.is_empty() { resp } else { resp.on_hover_text(format!("not shown: {}", names.join(", "))) };
                let rows: Vec<ListRow> = TABS.iter().enumerate().map(|(i, (_, l))| ListRow { tab: i, title: l.to_string(), find: String::new(), mark: Mark::None, right: String::new(), tip: String::new(), group: 0, closable: false }).collect();
                let groups = [ListGroup { label: "Views", what: "", open: 0, first: None, always: false }];
                picked = egui::popup_below_widget(ui, list, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| strip::tab_list(ui, list, &mut bar, &rows, &groups, active, TABS.len(), "click: show", &mut |_, _, _| false, None)).flatten();
            }
        });
        self.win.panel_bars.insert(panel, bar);
        for act in acts {
            match act {
                StripAct::Activate(i) => self.win.side.tab = TABS[i].0,
                StripAct::Dropped(i, _) => {
                    let was = self.win.panel_bars.get(&panel).and_then(|b| b.drag_was);
                    match drop.as_ref() {
                        Some((target, side, _)) => self.tab_to_panel(panel, super::layout::PanelTab::Side(TABS[i].0), was, *target, *side),
                        // Let go where nothing is done: back to the view it showed.
                        None => {
                            if let Some(t) = was.and_then(|w| TABS.get(w)) {
                                self.win.side.tab = t.0;
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        if let Some((i, ListPick::Switch)) = picked {
            self.win.side.tab = TABS[i].0;
            ui.memory_mut(|m| m.close_popup());
        }
        ui.add_space(4.0);
        ui.separator();
        match self.win.side.tab {
            SideTab::Files => self.ui_files(ui),
            SideTab::Blocks => self.ui_blocks(ui),
            SideTab::History => self.ui_history(ui),
            SideTab::Search => self.ui_grep(ui),
            SideTab::Procs => self.ui_procs(ui),
            SideTab::Git => self.ui_git(ui),
            SideTab::Outline => self.ui_outline(ui),
        }
    }

    /// Side panel `n`: the shared side state, showing its own tab.
    pub(in crate::ui_panels) fn side_panel(&mut self, ui: &mut Ui, n: u32) {
        self.win.side.tab = self.win.state.side_tabs.get(&n).copied().unwrap_or(self.win.side.tab);
        if let Some(v) = self.win.side_views.get(&n).cloned() {
            self.set_side_view(v);
        }
        self.ui_sidebar(ui);
        self.win.state.side_tabs.insert(n, self.win.side.tab);
        let view = self.side_view();
        self.win.side_views.insert(n, view);
    }

    pub(in crate::ui_panels) fn side_view(&self) -> SideView {
        SideView {
            root: self.win.side.root.clone(),
            follow: self.win.side.follow,
            selected: self.win.side.selected.clone(),
            picked: self.win.side.picked.clone(),
            picked_in: self.win.side.picked_in.clone(),
            band: self.win.side.band.clone(),
        }
    }

    pub(in crate::ui_panels) fn set_side_view(&mut self, v: SideView) {
        self.win.side.root = v.root;
        self.win.side.follow = v.follow;
        self.win.side.selected = v.selected;
        self.win.side.picked = v.picked;
        self.win.side.picked_in = v.picked_in;
        self.win.side.band = v.band;
    }
}
