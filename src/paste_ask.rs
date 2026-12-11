//! Asking before a paste that would run or flood: text with a line break
//! into a terminal that has no bracketed paste (cmd.exe, a serial console,
//! a shell that did not ask for it: each line runs as it comes), or a lot
//! of text anywhere. As Windows Terminal's multi-line and large paste
//! warnings, and kitty's paste confirmation. Enter pastes, Esc does not;
//! asking can be switched off in the dialog or in Settings.

use crate::app::App;
use crate::modal::{Quiet, Said};
use crate::theme;
use egui::RichText;

/// Text this long is asked about anyway (Windows Terminal's 5 KiB).
pub const LARGE: usize = 5 * 1024;

pub struct PasteAsk {
    pub pane: usize,
    pub text: String,
    /// It would run line by line (else it is only large).
    pub runs: bool,
    /// Its lines, and the first few as shown (made once: it can be large).
    pub lines: usize,
    pub preview: Vec<String>,
    pub quiet: Quiet,
    pub said: Option<Said>,
}

/// Why this paste is asked about: runs (a line break, not bracketed), or
/// large; None: pasted as it is.
pub fn needs_asking(text: &str, bracketed: bool) -> Option<bool> {
    let runs = !bracketed && text.contains(['\n', '\r']);
    (runs || text.len() > LARGE).then_some(runs)
}

impl App {
    /// A paste into a terminal: asked first when it would run or flood.
    pub fn paste_or_ask(&mut self, id: usize, text: String) {
        let Some(p) = self.model.panes.get(&id) else { return };
        let bracketed = p.term.bracketed_paste && p.serial_log.is_none();
        match needs_asking(&text, bracketed) {
            // One question at a time: a paste meanwhile waits for none.
            Some(_) if self.win.paste_ask.is_some() => self.toast("a paste is waiting for your answer: this one was not pasted", crate::app::ToastKind::Info),
            Some(runs) if self.model.settings.confirm_paste => {
                let lines = text.lines().count().max(1);
                let preview = text.lines().take(4).map(|l| weft_core::shown(l).chars().take(80).collect()).collect();
                self.win.paste_ask = Some(PasteAsk { pane: id, text, runs, lines, preview, quiet: Quiet::default(), said: None });
            }
            _ => self.paste_into(id, &text),
        }
    }

    /// Before the terminal sees the keys: Enter pastes, Esc does not.
    pub fn paste_ask_keys(&mut self, ctx: &egui::Context) {
        if self.win.clip_read.is_some() {
            return;
        }
        if let Some(a) = self.win.paste_ask.as_mut() {
            if let Some(s) = a.quiet.keys(ctx) {
                a.said = Some(s);
            }
        }
    }

    pub fn ui_paste_ask(&mut self, ctx: &egui::Context) {
        // One question in view at a time: the clipboard's first.
        if self.win.clip_read.is_some() {
            return;
        }
        let Some(mut a) = self.win.paste_ask.take() else { return };
        if !self.model.panes.contains_key(&a.pane) {
            return;
        }
        a.quiet.shown();
        let n = a.lines;
        let kb = a.text.len().div_ceil(1024);
        let title = if a.runs { if n == 1 { "Paste a line that runs?".to_string() } else { format!("Paste {n} lines?") } } else { format!("Paste {kb} KB?") };
        let why = if a.runs {
            "This terminal takes a paste as typed (no bracketed paste): each line runs as it is pasted, Enter and all."
        } else {
            "That is a lot of text: it is typed into the terminal as it is."
        };
        let mut ask = self.model.settings.confirm_paste;
        let mut said = a.said.take();
        let mut open = true;
        crate::widgets::dialog(ctx, "Paste", egui::vec2(460.0, 180.0)).question().open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(RichText::new(title).size(13.5).strong());
            ui.label(RichText::new(why).size(12.0).color(theme::text_dim()));
            ui.add_space(4.0);
            for l in &a.preview {
                ui.label(RichText::new(format!("  {l}")).monospace().size(12.0).color(theme::text_faint()));
            }
            if n > 4 {
                ui.label(RichText::new(format!("  and {} more lines", n - 4)).size(11.5).color(theme::text_faint()));
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Paste (Enter)").clicked() {
                    said = Some(Said::Enter);
                }
                if ui.button("Cancel (Esc)").clicked() {
                    said = Some(Said::Esc);
                }
            });
            ui.add_space(4.0);
            ui.checkbox(&mut ask, RichText::new("Ask before pasting lines that would run, or a lot of text").size(12.0));
        });
        if ask != self.model.settings.confirm_paste {
            self.model.settings.confirm_paste = ask;
            self.save_settings();
        }
        if !open {
            said = Some(Said::Esc);
        }
        match said {
            None => self.win.paste_ask = Some(a),
            Some(s) => {
                if s == Said::Enter {
                    self.paste_into(a.pane, &a.text);
                }
                self.win.focus_term = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_paste_is_asked_about_when_it_would_run_or_flood() {
        assert_eq!(needs_asking("ls -la", false), None);
        assert_eq!(needs_asking("rm -rf build\n", false), Some(true), "a line with its Enter runs");
        assert_eq!(needs_asking("a\nb", true), None, "bracketed: the shell takes it as one");
        assert_eq!(needs_asking(&"x".repeat(LARGE + 1), true), Some(false));
    }
}
