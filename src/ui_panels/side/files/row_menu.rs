//! What a right-click on the Files panel's rows offers: one, or several
//! picked together.

use super::tree::FilesView;
use super::*;

impl App {
    pub(super) fn files_row_menu(&mut self, ui: &mut Ui, v: &FilesView, path: &str, isdir: bool) {
        let FilesView { host, pane, at_prompt, send_to, .. } = v;
        let (pane, at_prompt) = (*pane, *at_prompt);
        if !isdir && ui.button("Open in editor").clicked() {
            self.win.actions.push(Action::OpenFile(host.to_string(), path.to_string(), 0));
            ui.close_menu();
        }
        if !isdir && ui.button("Blame").on_hover_text("each line with the commit that last changed it").clicked() {
            self.win.actions.push(Action::Blame(host.to_string(), path.to_string()));
            ui.close_menu();
        }
        if isdir {
            if ui.add_enabled(at_prompt, egui::Button::new("cd in terminal")).on_disabled_hover_text("no terminal of this host at its prompt").clicked() {
                if let Some(id) = pane {
                    self.win.actions.push(Action::Run(id, self.cd_in(id, path)));
                }
                ui.close_menu();
            }
            if ui.button("Make this the root").clicked() {
                self.win.actions.push(Action::SetRoot(host.to_string(), path.to_string()));
                ui.close_menu();
            }
            if ui.button("New tab here").clicked() {
                self.win.actions.push(Action::NewTab(host.to_string(), Some(path.to_string())));
                ui.close_menu();
            }
        }
        if ui.add_enabled(pane.is_some(), egui::Button::new("Insert path at prompt")).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
            if let Some(id) = pane {
                self.win.actions.push(Action::Send(id, format!("{} ", self.quote_in(id, path)).into_bytes()));
            }
            ui.close_menu();
        }
        if ui.button("Copy path").clicked() {
            self.win.actions.push(Action::Copy(path.to_string()));
            ui.close_menu();
        }
        ui.separator();
        {
            use crate::fileops::{parent_of, FileOpKind};
            // New ones go into a folder, or beside a file.
            let into = if isdir { path.to_string() } else { parent_of(path) };
            for (label, kind) in [("New folder…", FileOpKind::NewFolder), ("New file…", FileOpKind::NewFile)] {
                if ui.button(label).clicked() {
                    if isdir {
                        self.win.side.expanded.insert((host.to_string(), path.to_string()));
                    }
                    self.ask_file_op(kind, host, &into, true);
                    ui.close_menu();
                }
            }
            if ui.button("Rename…").clicked() {
                self.ask_file_op(FileOpKind::Rename, host, path, isdir);
                ui.close_menu();
            }
            if ui.button("Delete…").clicked() {
                self.ask_file_op(FileOpKind::Delete, host, path, isdir);
                ui.close_menu();
            }
        }
        // Copies to another host or folder (also by dragging the row).
        ui.separator();
        if host != "local" && ui.button("Download").on_hover_text(format!("to {}", crate::transfer::downloads_dir())).clicked() {
            self.start_transfer(host, path, "local", &crate::transfer::downloads_dir());
            ui.close_menu();
        }
        ui.menu_button("Send to", |ui| {
            if send_to.is_empty() {
                ui.label(RichText::new("open another host's Files panel or terminal first").size(12.0).color(theme::text_faint()));
            }
            for (h, dir, why) in send_to {
                if ui.button(format!("{h}:{dir}")).on_hover_text(why).clicked() {
                    self.start_transfer(host, path, h, dir);
                    ui.close_menu();
                }
            }
        });
    }

    /// The menu for several rows picked together.
    pub(super) fn picked_menu(&mut self, ui: &mut Ui, host: &str, picked: &[String], pane: Option<usize>, send_to: &[(String, String, String)]) {
        ui.label(RichText::new(format!("{} picked", picked.len())).size(11.5).color(theme::text_faint()));
        if ui.add_enabled(pane.is_some(), egui::Button::new("Insert paths at prompt")).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
            if let Some(id) = pane {
                let line: String = picked.iter().map(|p| format!("{} ", self.quote_in(id, p))).collect();
                self.win.actions.push(Action::Send(id, line.into_bytes()));
            }
            ui.close_menu();
        }
        if ui.button("Copy paths").on_hover_text("one a line").clicked() {
            self.win.actions.push(Action::Copy(picked.join("\n")));
            ui.close_menu();
        }
        ui.separator();
        // A folder with something in it picked too: the folder once.
        let outer = crate::dragout::outermost(picked);
        if ui.button(format!("Delete {}…", outer.len())).clicked() {
            self.ask_delete_many(host, &outer);
            ui.close_menu();
        }
        ui.separator();
        if host != "local" && ui.button(format!("Download {}", outer.len())).on_hover_text(format!("to {}", crate::transfer::downloads_dir())).clicked() {
            for p in &outer {
                self.start_transfer(host, p, "local", &crate::transfer::downloads_dir());
            }
            ui.close_menu();
        }
        ui.menu_button(format!("Send {} to", outer.len()), |ui| {
            if send_to.is_empty() {
                ui.label(RichText::new("open another host's Files panel or terminal first").size(12.0).color(theme::text_faint()));
            }
            for (h, dir, why) in send_to {
                if ui.button(format!("{h}:{dir}")).on_hover_text(why).clicked() {
                    for p in &outer {
                        self.start_transfer(host, p, h, dir);
                    }
                    ui.close_menu();
                }
            }
        });
    }
}
