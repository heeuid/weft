//! Python on remote hosts: the names and paths tried for the Files agent and serial consoles.

use super::*;

impl App {
    /// "Python on remote hosts…": the names and paths tried, in order, for
    /// the Files agent and serial consoles on a remote host; the first that
    /// runs as Python 3.6+ is used. Saved: hosts whose agent failed connect
    /// again.
    pub fn ui_python_window(&mut self, ctx: &egui::Context) {
        let Some(mut text) = self.model.python_window.take() else { return };
        let mut open = true;
        let mut save = false;
        crate::widgets::dialog(ctx, "Python on remote hosts", vec2(520.0, 360.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ui.label(
                RichText::new(
                    "The Files panel, editor, search and serial consoles run a small Python program on a remote host. \
                     These are tried there in order; the first that is Python 3.6 or newer is used. \
                     A name is looked up on the host's PATH; a path can have * (/opt/rh/*/root/usr/bin/python3).",
                )
                .size(11.5)
                .color(theme::text_dim()),
            );
            ui.add_space(4.0);
            crate::widgets::field(ui, TextEdit::multiline(&mut text).code_editor().desired_rows(8).desired_width(f32::INFINITY).hint_text("one per line"));
            ui.label(RichText::new("Not found anywhere: check the host has Python 3 (command -v python3 there; on Windows, where python) and add its name or path here. The same list serves Linux, macOS and Windows hosts.").size(11.0).color(theme::text_faint()));
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    save = true;
                }
                if ui.button("Defaults").on_hover_text(crate::host::DEFAULT_PYTHONS.join(", ")).clicked() {
                    text = crate::host::DEFAULT_PYTHONS.join("\n");
                }
            });
        });
        if save {
            let list: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
            self.set_remote_python(list);
            self.save_settings();
            let failed: Vec<String> = self.model.conns.iter().filter(|(_, c)| matches!(c.status, ConnStatus::Failed(_))).map(|(h, _)| h.clone()).collect();
            for h in &failed {
                self.reconnect(h);
            }
            self.toast(if failed.is_empty() { "saved: used from the next connection".to_string() } else { format!("saved; connecting again: {}", failed.join(", ")) }, crate::app::ToastKind::Info);
        } else if open {
            self.model.python_window = Some(text);
        }
    }
}
