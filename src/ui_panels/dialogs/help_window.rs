//! Help.

use super::*;

impl App {
    /// Help: every command by group (click to run) with the other keys, or
    /// what each feature does. F1, `?` in the status bar, or the ☰ menu.
    pub fn ui_help(&mut self, ctx: &egui::Context, inside: Option<&mut egui::Ui>) {
        if inside.is_none() && self.tool_in_editor(Tool::Help) {
            return;
        }
        let Some(mut h) = self.win.help.take() else { return };
        let mut dock = false;
        let can_dock = self.can_dock(Tool::Help);
        let docked = inside.is_some();
        let key_labels: Vec<String> = COMMANDS.iter().map(|c| self.keys_label(c.0)).collect();
        let mut open = true;
        let mut run: Option<Cmd> = None;
        let ko = crate::help::korean(&self.model.settings.help_language);
        let mut lang: Option<&str> = None;
        let q_id = self.win.id("help-q");
        let mut keys = None;
        let mut rows = 0;
        crate::widgets::dialog(ctx, Tool::Help.title(), vec2(600.0, 620.0)).open(&mut open).dock(can_dock, &mut dock).resizable(true).show_or_in(ctx, inside, |ui| {
            ui.horizontal(|ui| {
                if ui.selectable_label(!h.features, "Commands and keys").clicked() {
                    h.features = false;
                }
                if ui.selectable_label(h.features, "Features").clicked() {
                    h.features = true;
                }
                // Its language: the system's at first.
                for (code, name, on) in [("ko", "한국어", ko), ("en", "English", !ko)] {
                    // Kept as chosen, the one shown too (the system's
                    // language may change).
                    if ui.selectable_label(on, name).clicked() {
                        lang = Some(code);
                    }
                }
                // Given the keys on opening; Up/Down choose a command, Enter
                // runs it, as the palette (Features: text to read, no rows).
                let len = if h.features { 0 } else { usize::MAX };
                keys = Some(crate::widgets::list_field(ui, &mut h.query, "search help\u{2026}", f32::INFINITY, q_id, true, &mut h.sel, len));
            });
            let keys = keys.take().expect("drawn");
            let keyed = keys.response.has_focus();
            // Which weft this is (also `weft --version`, and the palette's
            // About), and the test screens to look at with one's own eyes.
            ui.horizontal(|ui| {
                ui.label(RichText::new(crate::version::line()).size(11.5).color(theme::text_faint()));
                if ui.link(RichText::new("Display test\u{2026}").size(11.5)).on_hover_text("test screens: how this font draws blocks, colours, columns and boxes").clicked() {
                    run = Some(Cmd::DisplayTest);
                }
            });
            ui.separator();
            let q = h.query.to_lowercase();
            let tf = find::TextFilter::new(&h.query);
            let hit = |texts: &[&str]| q.is_empty() || texts.iter().any(|t| tf.hit(t));
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if h.features {
                    let mut any = false;
                    for (title, text) in crate::help::features(ko) {
                        if hit(&[title, text]) {
                            any = true;
                            egui::CollapsingHeader::new(RichText::new(*title).strong()).default_open(true).show(ui, |ui| {
                                ui.label(*text);
                            });
                        }
                    }
                    if !any {
                        crate::widgets::none_found(ui, "nothing in Help matches");
                    }
                    return;
                }
                for g in GROUPS {
                    let items: Vec<_> = COMMANDS.iter().zip(&key_labels).filter(|(c, k)| group(c.0) == g && hit(&[c.2, k])).collect();
                    if items.is_empty() {
                        continue;
                    }
                    ui.add_space(4.0);
                    ui.label(RichText::new(g).strong().color(theme::text_dim()));
                    for ((cmd, _, label, _), shortcut) in items {
                        let chosen = keyed && rows == h.sel;
                        let r = ui.add(egui::Button::new(*label).shortcut_text(shortcut.as_str()).frame(false).selected(chosen).min_size(vec2(ui.available_width(), 0.0)));
                        if chosen && keys.moved {
                            r.scroll_to_me(None);
                        }
                        if r.on_hover_text("click to run").clicked() || (chosen && keys.enter) {
                            run = Some(*cmd);
                        }
                        rows += 1;
                    }
                }
                let keys: Vec<_> = crate::help::keys(ko).iter().filter(|k| hit(&[k.0, k.1])).collect();
                if rows == 0 && keys.is_empty() {
                    crate::widgets::none_found(ui, "nothing in Help matches");
                }
                if !keys.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Keys and mouse").strong().color(theme::text_dim()));
                    // The descriptions wrap: in one line they widened the window
                    // past a small screen's edge.
                    let key_w = (ui.available_width() * 0.4).min(220.0);
                    let what_w = (ui.available_width() - key_w - 16.0).max(120.0);
                    egui::Grid::new("help-keys").num_columns(2).spacing([16.0, 4.0]).max_col_width(what_w).show(ui, |ui| {
                        for (k, what) in keys {
                            ui.add(egui::Label::new(RichText::new(*k).monospace().color(theme::accent())).wrap());
                            ui.add(egui::Label::new(*what).wrap());
                            ui.end_row();
                        }
                    });
                }
            });
        });
        h.sel = h.sel.min(rows.saturating_sub(1));
        if let Some(code) = lang {
            self.model.settings.help_language = code.into();
            self.save_settings();
        }
        if let Some(c) = run {
            if docked {
                // (A tab stays, as VS Code's; the command after this
                // frame's drawing, not in the middle of the editor's.)
                self.win.actions.push(crate::app::Action::Command(c));
            } else {
                open = false;
                self.run_cmd(c);
            }
        }
        if open {
            self.win.help = Some(h);
        }
        if dock {
            self.dock_tool(Tool::Help);
        }
    }
}
