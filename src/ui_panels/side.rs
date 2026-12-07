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

impl App {
    pub fn ui_sidebar(&mut self, ui: &mut Ui) {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.dock_grip(ui);
            self.panel_buttons(ui);
            const TABS: [(SideTab, &str); 7] =
                [(SideTab::Files, "Files"), (SideTab::Git, "Git"), (SideTab::Blocks, "Commands"), (SideTab::History, "History"), (SideTab::Search, "Search"), (SideTab::Procs, "Procs"), (SideTab::Outline, "Outline")];
            // A narrow panel shows the tabs that fit (the open one always) and
            // the rest under ».
            let pad = ui.spacing().button_padding.x * 2.0 + ui.spacing().item_spacing.x;
            let widths: Vec<f32> = TABS.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), FontId::proportional(12.5), theme::text()).size().x + pad).collect();
            let active = TABS.iter().position(|t| t.0 == self.win.side.tab).unwrap_or(0);
            let (shown, hidden) = fit_tabs(&widths, ui.available_width(), 28.0, active);
            for i in shown {
                let (tab, label) = TABS[i];
                let sel = self.win.side.tab == tab;
                let txt = RichText::new(label).size(12.5).color(if sel { theme::text() } else { theme::text_dim() });
                if ui.selectable_label(sel, txt).clicked() {
                    self.win.side.tab = tab;
                }
            }
            if !hidden.is_empty() {
                let names: Vec<&str> = hidden.iter().map(|&i| TABS[i].1).collect();
                ui.menu_button(RichText::new("»").size(13.0).color(theme::text_dim()), |ui| {
                    for &i in &hidden {
                        let (tab, label) = TABS[i];
                        if ui.selectable_label(false, RichText::new(label).size(12.5)).clicked() {
                            self.win.side.tab = tab;
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text(format!("more: {}", names.join(", ")));
            }
        });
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
