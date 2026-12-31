//! The row over a file: where it is, saving, copying, how it is shown, its
//! language server; and what is said of it (changed on disk, an error).

use super::*;
use crate::app::{Document, EditorTab, Outdated};
use crate::lsp_app::{LspDo, LspStatus};

/// What was asked of a file this frame, by its toolbar or a key.
#[derive(Default)]
pub(super) struct Asked {
    pub save: bool,
    /// Saved over a change made on the host.
    pub force: bool,
    pub reload: bool,
    pub delete: bool,
    pub find: bool,
    pub copy: bool,
    pub settings_changed: bool,
    pub lsp: Option<LspDo>,
}

impl App {
    pub(super) fn editor_toolbar(&mut self, ui: &mut Ui, idx: usize, edit_id: Id, lsp: Option<&LspStatus>, ask: &mut Asked) {
        let memo = self.is_memo(self.tab_doc(idx).unwrap());
        let can_back = !self.win.lsp.back.is_empty();
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        ui.horizontal(|ui| {
            ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, host_color(&f.host));
            ui.add_space(12.0);
            let path = format!("{}  {}", f.host, weft_core::shown(&f.path));
            ui.add(egui::Label::new(RichText::new(&path).size(11.5).color(theme::text_faint())).truncate()).on_hover_text(path);
        });
        // Wraps onto a second line in a narrow editor instead of losing its end.
        ui.horizontal_wrapped(|ui| {
            save_part(ui, f, memo, ask);
            // Copy: the selection, or the whole file; says so for a moment.
            let just_copied = t.copied_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1200));
            if just_copied {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
            let copy_label = if just_copied { RichText::new("\u{2713} copied").size(12.5).color(theme::success()) } else { RichText::new("Copy").size(12.5) };
            if !f.binary && crate::widgets::steady_button(ui, copy_label, 12.5, &["Copy", "\u{2713} copied"]).on_hover_text("copy the selection, or the whole file when nothing is selected").clicked() {
                ask.copy = true;
            }
            if !f.scratch && !memo && ui.add_enabled(!f.loading, egui::Button::new(RichText::new("Reload").size(12.5))).clicked() {
                ask.reload = true;
            }
            view_part(ui, t, f, edit_id, &mut self.model.settings.mermaid, ask);
            if !f.binary && !shows_picture(t, f)
                && ui.button(RichText::new("Find").size(12.5)).on_hover_text("find (Ctrl+F) and replace (Ctrl+H)").clicked() {
                    ask.find = true;
                }
            if let Some(st) = lsp {
                crate::lsp_app::toolbar(ui, st, can_back, &mut ask.lsp);
            }
            if f.loading {
                ui.spinner();
                ui.label(RichText::new("reading…").size(11.5).color(theme::text_faint()));
            } else if f.saving {
                ui.spinner();
            } else if f.scratch {
                ui.label(RichText::new("scratch (local only)").size(11.5).color(theme::text_faint()));
            }
        });
        notices(ui, f, ask);
    }

    /// The selection, or the whole file, to the clipboard.
    pub(super) fn editor_copy(&mut self, ui: &Ui, idx: usize, edit_id: Id) {
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        let range = TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range()).map(|r| (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index)));
        // (A picture's: its whole source, not what was selected in it.)
        let text = match range.filter(|(a, b)| a != b && !shows_picture(t, f)) {
            Some((a, b)) => f.text.chars().skip(a).take(b - a).collect(),
            None => f.text.clone(),
        };
        t.copied_at = Some(std::time::Instant::now());
        self.win.actions.push(Action::Copy(text));
    }
}

/// Save, and a word on whether there is something to save.
fn save_part(ui: &mut Ui, f: &Document, memo: bool, ask: &mut Asked) {
    let can_save = f.dirty && !f.scratch && !f.binary && !f.loading;
    // A just-saved file says so for a moment, quietly (no toast).
    let just_saved = f.saved_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(1600));
    if just_saved {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
    }
    if memo {
        // Saved by itself; the button saves right now, for peace of mind.
        if ui.button(RichText::new("Save").size(12.5)).on_hover_text("memos save themselves within a second; this saves now (Ctrl+S)").clicked() {
            ask.save = true;
        }
        let (state, color) = if f.dirty {
            ("memo · editing…", theme::text_faint())
        } else if just_saved {
            ("memo · \u{2713} saved", theme::success())
        } else {
            ("memo · saved automatically", theme::text_faint())
        };
        // As wide as its widest: the buttons after it stay put.
        crate::widgets::steady_label(ui, state, color, 11.5, &["memo · editing…", "memo · \u{2713} saved", "memo · saved automatically"]);
        ui.menu_button(RichText::new("Delete…").size(12.5), |ui| {
            if ui.button(RichText::new("Delete this memo").color(theme::error())).clicked() {
                ask.delete = true;
                ui.close_menu();
            }
        });
    } else {
        // Unsaved changes: Save stands out, with a word next to it.
        let save_btn = if can_save {
            egui::Button::new(RichText::new("Save").size(12.5).color(theme::bg_base())).fill(theme::accent())
        } else {
            egui::Button::new(RichText::new("Save").size(12.5))
        };
        if ui.add_enabled(can_save, save_btn).on_hover_text("Ctrl+S — writes through the agent").clicked() {
            ask.save = true;
        }
        // The word beside it, in room as wide as the widest (the
        // buttons after it stay put).
        let (word, color) = if f.saving {
            ("saving…", theme::text_faint())
        } else if f.dirty && !f.scratch {
            ("\u{25cf} unsaved", theme::warn())
        } else if just_saved {
            ("\u{2713} saved", theme::success())
        } else {
            ("", theme::text_faint())
        };
        let r = crate::widgets::steady_label(ui, word, color, 11.5, &["saving…", "\u{25cf} unsaved", "\u{2713} saved"]);
        if f.dirty && !f.scratch && !f.saving {
            r.on_hover_text("changed since it was opened or saved");
        }
    }
}

/// How it is shown: a picture or its source, read only, rich or plain.
fn view_part(ui: &mut Ui, t: &mut EditorTab, f: &Document, edit_id: Id, mermaid: &mut crate::mermaid::Renderer, ask: &mut Asked) {
    if crate::media::is_svg(&f.path) && !f.binary {
        // Half merged, it is no picture: its source, to settle it.
        let torn = f.text.contains("<<<<<<<");
        t.rich &= !torn;
        // As markdown's: the view shown, a click for the other.
        let (label, tip) = if t.rich { ("Picture \u{21c4}", "the picture \u{00b7} click: its source, to edit") } else { ("Source \u{21c4}", "the source \u{00b7} click: the picture") };
        if ui.add_enabled(!torn, egui::Button::new(RichText::new(label).size(12.5))).on_hover_text(tip).on_disabled_hover_text("it has conflicts: a picture again once they are settled").clicked() {
            t.rich = !t.rich;
            // (The keyboard is on it: Ctrl+S saves in either view.)
            ui.memory_mut(|m| m.request_focus(edit_id));
        }
    }
    if !f.binary && !shows_picture(t, f) && ui.selectable_label(t.read, RichText::new("Read").size(12.5)).on_hover_text("read mode: select and copy, no editing (click again to edit)").clicked() {
        t.read = !t.read;
    }
    if md::is_markdown(&f.path) {
        // One button: the view shown, a click for the other.
        let (label, tip) = if t.rich { ("Rich \u{21c4}", "rendered document · click: plain markdown source") } else { ("Source \u{21c4}", "plain markdown source · click: rendered document") };
        if ui.button(RichText::new(label).size(12.5)).on_hover_text(tip).clicked() {
            t.rich = !t.rich;
        }
        ask.settings_changed |= diagrams_menu(ui, mermaid);
    }
}

/// Who draws ```mermaid blocks. The menu stays open while choosing.
fn diagrams_menu(ui: &mut Ui, m: &mut crate::mermaid::Renderer) -> bool {
    let mut changed = false;
    ui.menu_button(RichText::new(format!("Diagrams: {}", m.label())).size(12.5), |ui| {
        use crate::mermaid::Renderer;
        let before = m.clone();
        if ui.radio(*m == Renderer::Builtin, "built-in (nothing to install)").clicked() {
            *m = Renderer::Builtin;
        }
        if ui.radio(*m == Renderer::System, "mermaid-cli from PATH").clicked() {
            *m = Renderer::System;
        }
        let is_path = matches!(m, Renderer::Path(_));
        if ui.radio(is_path, "mermaid-cli at a path").clicked() && !is_path {
            *m = Renderer::Path(String::new());
        }
        if let Renderer::Path(p) = m {
            crate::widgets::field(ui, TextEdit::singleline(p).hint_text("C:\\…\\npm\\mmdc.cmd").desired_width(280.0));
            let ok = std::path::Path::new(p.trim()).is_file();
            let (t, c) = if p.trim().is_empty() { ("", theme::text_faint()) } else if ok { ("found", theme::success()) } else { ("not found", theme::error()) };
            if !t.is_empty() {
                ui.label(RichText::new(t).size(11.5).color(c));
            }
        }
        if *m != before {
            changed = true;
        }
    });
    changed
}

/// Changed on the host or on disk meanwhile; an error.
fn notices(ui: &mut Ui, f: &Document, ask: &mut Asked) {
    if f.conflict {
        egui::Frame::new().fill(theme::tint(theme::warn(), 28)).corner_radius(CornerRadius::same(5)).inner_margin(6.0).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("The file changed on the host since it was opened.").color(theme::warn()));
                if ui.button("Overwrite").clicked() {
                    ask.force = true;
                }
                if ui.button("Reload").clicked() {
                    ask.reload = true;
                }
            });
        });
    }
    // Changed or deleted on disk by another program since it was
    // opened or saved (the save's own check says "changed on the
    // host" above when it comes to that).
    if let (false, Some(o)) = (f.conflict, f.outdated) {
        egui::Frame::new().fill(theme::tint(theme::warn(), 28)).corner_radius(CornerRadius::same(5)).inner_margin(6.0).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                let text = match (o, f.dirty && !f.scratch) {
                    (Outdated::Gone, _) => "Deleted on disk (or moved) since it was opened. Save writes it again.",
                    (Outdated::Changed, false) => "Changed on disk since it was opened.",
                    (Outdated::Changed, true) => "Changed on disk since it was opened, and your edits here are not saved: Reload drops them, Save asks first.",
                };
                ui.label(RichText::new(text).color(theme::warn()));
                if o == Outdated::Changed && ui.button("Reload").on_hover_text("read it again from disk").clicked() {
                    ask.reload = true;
                }
            });
        });
    }
    if let Some(e) = &f.error {
        ui.colored_label(theme::error(), e);
    }
}
