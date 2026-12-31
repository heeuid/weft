//! The Files panel's head: the host, its buttons, the folders down to the
//! one shown, the filter.

use super::*;

impl App {
    /// The host and its buttons, then the folders down to the one shown. A
    /// folder to `cd` the terminal to, when asked.
    pub(super) fn files_header(&mut self, ui: &mut Ui, host: &str, root: &str, can_cd: bool) -> Option<String> {
        let mut cd_to: Option<String> = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, host_color(host));
            ui.add_space(12.0);
            // Buttons first, from the right; the host name gets what is left
            // (cut with … and shown whole on hover) instead of running under them.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = match can_cd {
                    true => format!("cd the terminal here: {root}"),
                    false => "cd the terminal here (needs a terminal on this host at a prompt)".to_string(),
                };
                let color = if can_cd { theme::text_dim() } else { theme::text_faint() };
                if icons::button_colored(ui, Icon::EnterHere, &tip, color).clicked() && can_cd {
                    cd_to = Some(root.to_string());
                }
                if icons::button(ui, Icon::Refresh, "refresh (back to the terminal's directory when following)").clicked() {
                    // Following: go back to the terminal's directory even after
                    // browsing elsewhere (Up, breadcrumbs).
                    let target = self.active_pane().filter(|_| self.win.side.follow).and_then(|p| p.term.cwd.clone().map(|c| (p.host.to_string(), c)));
                    let (h, dir) = target.unwrap_or_else(|| (host.to_string(), root.to_string()));
                    let keys: Vec<_> = self.model.files.listed.keys().filter(|(k, _)| k == &h).cloned().collect();
                    for k in keys {
                        self.model.files.listed.remove(&k);
                    }
                    // Work trees made or gone meanwhile: asked again.
                    self.git_forget(&h);
                    self.win.side.root = Some((h.clone(), dir.clone()));
                    self.win.actions.push(Action::ListDir(h, dir));
                }
                if icons::button(ui, Icon::Up, "parent directory").clicked() {
                    self.set_root(host, &parent(root));
                }
                let fc = if self.win.side.follow { theme::accent() } else { theme::text_faint() };
                if icons::button_colored(ui, Icon::Terminal, "follow the terminal's directory", fc).clicked() {
                    self.win.side.follow = !self.win.side.follow;
                    self.model.settings.follow_cwd = self.win.side.follow;
                    if self.win.side.follow {
                        self.on_active_changed();
                    }
                }
                self.files_new_menu(ui, host, root);
                self.files_shown_menu(ui);
                ui.add_space(4.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.files_host_menu(ui, host);
                });
            });
        });
        let seg = self.files_crumbs(ui, host, root, can_cd);
        cd_to.or(seg)
    }

    /// A new folder or file in the folder shown.
    fn files_new_menu(&mut self, ui: &mut Ui, host: &str, root: &str) {
        ui.menu_button(RichText::new("+").size(15.0).color(theme::text_dim()), |ui| {
            use crate::fileops::FileOpKind;
            for (label, kind) in [("New folder…", FileOpKind::NewFolder), ("New file…", FileOpKind::NewFile)] {
                if ui.button(label).clicked() {
                    self.ask_file_op(kind, host, root, true);
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text("new folder or file here");
    }

    /// What to show: hidden files, what git ignores.
    fn files_shown_menu(&mut self, ui: &mut Ui) {
        let lit = self.model.settings.show_hidden || !self.model.settings.show_ignored;
        ui.menu_button(RichText::new("\u{f06e}").size(13.0).color(if lit { theme::accent() } else { theme::text_dim() }), |ui| {
            let mut changed = ui.checkbox(&mut self.model.settings.show_hidden, "Hidden files (.name, hidden attribute)").changed();
            changed |= ui.checkbox(&mut self.model.settings.show_ignored, "Git-ignored files (.gitignore)").changed();
            if changed {
                self.model.files.listed.clear();
                self.save_settings();
            }
        })
        .response
        .on_hover_text(format!(
            "show: hidden files {}, git-ignored files {}",
            if self.model.settings.show_hidden { "on" } else { "off" },
            if self.model.settings.show_ignored { "on" } else { "off" }
        ));
    }

    /// Browse another host here (each side panel can show its own: two
    /// hosts side by side, drag files across to copy).
    fn files_host_menu(&mut self, ui: &mut Ui, host: &str) {
        let mut pick: Option<String> = None;
        let hosts: Vec<String> = self.model.settings.profiles.iter().map(|p| p.name.clone()).collect();
        ui.menu_button(RichText::new(format!("{host} \u{25be}")).size(12.0).color(theme::text()), |ui| {
            for h in &hosts {
                if ui.selectable_label(h == host, h).clicked() {
                    pick = Some(h.clone());
                    ui.close_menu();
                }
            }
        })
        .response
        .on_hover_text(format!("{host} — browse another host in this panel"));
        if let Some(h) = pick.filter(|h| *h != host) {
            let home = match self.model.conns.get(&h).and_then(|c| c.home()) {
                Some(d) => d,
                None if h == "local" => std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| "/".into()).replace('\\', "/"),
                None => "~".into(),
            };
            self.win.side.follow = false;
            self.set_root(&h, &home);
        }
    }

    /// The folders down to the one shown, each a click away.
    fn files_crumbs(&mut self, ui: &mut Ui, host: &str, root: &str, can_cd: bool) -> Option<String> {
        let mut cd_to = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut acc = String::new();
            let parts: Vec<&str> = root.split('/').collect();
            for (i, part) in parts.iter().enumerate() {
                if i == 0 {
                    acc = if part.is_empty() { "/".into() } else { format!("{part}/") };
                } else if !part.is_empty() {
                    acc = join(&acc, part);
                } else {
                    continue;
                }
                let label = if i == 0 && part.is_empty() { "/".to_string() } else { part.to_string() };
                let last = i == parts.len() - 1;
                let r = ui.add(egui::Label::new(RichText::new(weft_core::shown(&label)).size(11.5).color(if last { theme::text() } else { theme::text_dim() })).sense(Sense::click()));
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    self.set_root(host, &acc.clone());
                }
                let seg = acc.clone();
                r.on_hover_text("click: browse here \u{00b7} right-click: cd the terminal").context_menu(|ui| {
                    if ui.add_enabled(can_cd, egui::Button::new("cd terminal here")).clicked() {
                        cd_to = Some(seg.clone());
                        ui.close_menu();
                    }
                });
                if !last && i > 0 {
                    ui.label(RichText::new(" / ").size(11.5).color(theme::text_faint()));
                }
            }
        });
        cd_to
    }

    /// Filter over everything under the root: fuzzy / glob / regex. True
    /// when Enter was pressed in it (open the first).
    pub(super) fn files_filter(&mut self, ui: &mut Ui, filter_id: egui::Id) -> bool {
        let mut open_first = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (ui.available_width() - 72.0).max(60.0);
            let r = crate::widgets::field(ui, TextEdit::singleline(&mut self.win.side.filter).id(filter_id).hint_text(self.model.settings.find_mode.hint()).desired_width(w));
            open_first = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            // One dropdown for the match mode.
            let before = self.model.settings.find_mode;
            egui::ComboBox::from_id_salt("find-mode")
                .selected_text(RichText::new(before.label()).size(11.5))
                .width(64.0)
                .show_ui(ui, |ui| {
                    for m in MatchMode::ALL {
                        ui.selectable_value(&mut self.model.settings.find_mode, m, m.label()).on_hover_text(m.about());
                    }
                })
                .response
                .on_hover_text(before.about());
            // History read it until it had its own: kept as it was there.
            if self.model.settings.find_mode != before && self.model.settings.history_mode.is_none() {
                self.model.settings.history_mode = Some(before);
            }
        });
        open_first
    }
}
