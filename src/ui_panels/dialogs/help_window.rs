//! Help.

use super::*;

impl App {
    /// Help: every command by group (click to run) with the other keys, or
    /// what each feature does. F1, `?` in the tab bar, or the ☰ menu.
    pub fn ui_help(&mut self, ctx: &egui::Context) {
        let Some(mut h) = self.win.help.take() else { return };
        let key_labels: Vec<String> = COMMANDS.iter().map(|c| self.keys_label(c.0)).collect();
        let mut open = true;
        let mut run: Option<Cmd> = None;
        let ko = crate::help::korean(&self.model.settings.help_language);
        let mut lang: Option<&str> = None;
        crate::widgets::dialog(ctx, "Help", vec2(600.0, 620.0)).open(&mut open).resizable(true).show(ctx, |ui| {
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
                crate::widgets::field(ui, TextEdit::singleline(&mut h.query).hint_text("search help…").desired_width(f32::INFINITY));
            });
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
                    for (title, text) in crate::help::features(ko) {
                        if hit(&[title, text]) {
                            egui::CollapsingHeader::new(RichText::new(*title).strong()).default_open(true).show(ui, |ui| {
                                ui.label(*text);
                            });
                        }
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
                    for ((cmd, _, label, _), keys) in items {
                        let r = ui.add(egui::Button::new(*label).shortcut_text(keys.as_str()).frame(false).min_size(vec2(ui.available_width(), 0.0)));
                        if r.on_hover_text("click to run").clicked() {
                            run = Some(*cmd);
                        }
                    }
                }
                let keys: Vec<_> = crate::help::keys(ko).iter().filter(|k| hit(&[k.0, k.1])).collect();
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
        if let Some(code) = lang {
            self.model.settings.help_language = code.into();
            self.save_settings();
        }
        if let Some(c) = run {
            open = false;
            self.run_cmd(c);
        }
        if open {
            self.win.help = Some(h);
        }
    }
}
