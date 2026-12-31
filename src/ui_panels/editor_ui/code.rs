//! A file's text as code: its line numbers, coloured, the marks of a
//! search and of the language server, its menu.

use super::*;
use crate::lsp_app::{LspDo, LspStatus};

/// How the text is laid out: what a kept layout is for.
struct Code {
    ext: String,
    font: FontId,
    marks: Arc<Vec<(usize, usize)>>,
    mark_cur: Option<(usize, usize)>,
    cache_id: Id,
}

impl Code {
    fn galley(&self, ui: &Ui, text: &str) -> Arc<egui::Galley> {
        let Code { ext, font, marks, mark_cur, cache_id } = self;
        let find = marks_key(marks, *mark_cur);
        let key = hash_str(text, &format!("{ext}|{find}|{}|{}|{}|{}", font.size, theme::active(), highlight::ready(), highlight::warmed()));
        let kept_id = cache_id.with("galley");
        if let Some(galley) = KeptGalley::get(ui, kept_id, key) {
            return galley;
        }
        let cached: HlCache = ui.ctx().memory_mut(|m| m.data.get_temp_mut_or_default::<HlCache>(*cache_id).clone());
        let job = match cached.job {
            Some(j) if cached.key == key => j,
            _ => {
                let state = cached.state.clone();
                let j = Arc::new(highlight::layout(text, ext, font.clone(), marks, *mark_cur, &state, ui.ctx()));
                ui.ctx().memory_mut(|m| m.data.insert_temp(*cache_id, HlCache { key, job: Some(j.clone()), state }));
                j
            }
        };
        KeptGalley::lay_out(ui, kept_id, key, (*job).clone())
    }
}

impl App {
    pub(super) fn editor_code(&mut self, ui: &mut Ui, idx: usize, edit_id: Id, lsp_st: Option<&LspStatus>) {
        let font = FontId::monospace(self.model.settings.font_size - 1.0);
        let row_h = ui.fonts(|f| f.row_height(&font));
        let lsp_diags = lsp_st.map(|st| st.diags.clone()).filter(|d| !d.is_empty());
        let mut lsp_pointer: Option<usize> = None;
        let mut lsp_click: Option<usize> = None;
        let mut menu_do: Option<crate::lsp_app::LspDo> = None;
        let mut nav: Option<bool> = None;
        let can_back = !self.win.lsp.back.is_empty();
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        let lines = f.text.matches('\n').count() + 1;
        let goto = t.goto.take();
        let mut sa = ScrollArea::both().id_salt(("editor-scroll", idx)).auto_shrink([false, false]);
        if let Some(l) = goto {
            sa = sa.vertical_scroll_offset(((l.saturating_sub(4)) as f32 * row_h).max(0.0));
        }
        let code = Code { ext: highlight::ext_of(&f.path), font: font.clone(), marks: t.marks.clone(), mark_cur: t.mark_cur, cache_id: edit_id.with("hl") };
        let readonly = f.binary || f.loading;
        let mut changed = false;
        sa.show(ui, |ui| {
            ui.horizontal_top(|ui| {
                let nums: String = (1..=lines).map(|n| format!("{n:>4}\n")).collect();
                ui.add(egui::Label::new(RichText::new(nums).font(font.clone()).color(theme::text_faint())).selectable(false));
                let mut layouter = |ui: &Ui, text: &str, _wrap: f32| code.galley(ui, text);
                let before = crate::widgets::cursor_before(ui, edit_id);
                // Read mode: the text as an immutable buffer, selectable and copyable.
                let mut shown: &str;
                let buf: &mut dyn egui::TextBuffer = if t.read {
                    shown = f.text.as_str();
                    &mut shown
                } else {
                    &mut f.text
                };
                let out = TextEdit::multiline(buf)
                    .id(edit_id)
                    .font(font.clone())
                    .code_editor()
                    .frame(false)
                    .interactive(!readonly)
                    .desired_width(f32::INFINITY)
                    .desired_rows(lines.max(30))
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui);
                crate::widgets::keep_selection(ui, &out, true);
                crate::widgets::select_word_on_double_click(ui, &out, &f.text, before);
                if let Some(d) = &lsp_diags {
                    crate::lsp_app::underline(ui, &out.galley, out.galley_pos, &font, d);
                }
                lsp_pointer = crate::lsp_app::char_at_pointer(ui, &out);
                if lsp_pointer.is_some() && out.response.clicked() && ui.input(|i| i.modifiers.command) {
                    lsp_click = lsp_pointer;
                }
                let resp = out.response.clone();
                if resp.changed() {
                    changed = true;
                }
                // The mouse's back / forward buttons over the text.
                if resp.hovered() {
                    ui.input(|i| {
                        if i.pointer.button_pressed(egui::PointerButton::Extra1) {
                            nav = Some(true);
                        } else if i.pointer.button_pressed(egui::PointerButton::Extra2) {
                            nav = Some(false);
                        }
                    });
                }
                if let (true, Some(at)) = (resp.secondary_clicked(), lsp_pointer) {
                    cursor_to_click(ui, edit_id, at);
                }
                resp.context_menu(|ui| text_menu(ui, &out, readonly, lsp_st, can_back, &mut menu_do, &mut nav));
                if let Some(l) = goto {
                    let idx_char: usize = f.text.split('\n').take(l.saturating_sub(1)).map(|s| s.chars().count() + 1).sum();
                    if let Some(mut st) = TextEdit::load_state(ui.ctx(), edit_id) {
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(idx_char))));
                        st.store(ui.ctx(), edit_id);
                    }
                    // Never steal keyboard focus: files are often opened from
                    // the terminal (wopen, Ctrl+click) while the user keeps typing.
                }
            });
        });
        if changed && !f.scratch {
            f.dirty = true;
        }
        // Typing again: the "✓ saved" / "✓ copied" of before no longer holds.
        if changed {
            f.saved_at = None;
            t.copied_at = None;
        }
        if lsp_st.is_some() {
            self.lsp_pointer(ui, idx, if changed { None } else { lsp_pointer }, lsp_click);
        }
        if let Some(d) = menu_do {
            self.lsp_do(idx, d);
        }
        if let Some(back) = nav {
            self.nav(back);
        }
    }
}

/// The cursor put where the text was right-clicked, unless that is in the
/// selection (as in VS Code): the menu's actions are on the word there.
fn cursor_to_click(ui: &Ui, edit_id: Id, at: usize) {
    let mut es = TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
    let inside = es.cursor.char_range().is_some_and(|r| {
        let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
        a <= at && at < b
    });
    if !inside {
        es.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
        es.store(ui.ctx(), edit_id);
    }
}

/// Cut, Copy, Paste, Select all, then the language server's actions on the
/// word at the cursor.
fn text_menu(ui: &mut Ui, out: &egui::text_edit::TextEditOutput, readonly: bool, lsp: Option<&LspStatus>, can_back: bool, menu_do: &mut Option<LspDo>, nav: &mut Option<bool>) {
    ui.set_min_width(220.0);
    crate::widgets::edit_items(ui, out, !readonly, false);
    if let Some(st) = lsp {
        ui.separator();
        if !st.ready {
            ui.label(RichText::new(format!("{}: {}", st.name, st.words)).size(11.5).color(theme::text_dim()));
            ui.separator();
        }
        if ui.add_enabled(st.ready, egui::Button::new("Go to definition").shortcut_text("F12")).clicked() {
            *menu_do = Some(LspDo::Definition(None));
            ui.close_menu();
        }
        if ui.add_enabled(st.ready, egui::Button::new("Find references").shortcut_text("Shift+F12")).clicked() {
            *menu_do = Some(LspDo::References);
            ui.close_menu();
        }
        if ui.add_enabled(can_back, egui::Button::new("Go back").shortcut_text("Ctrl+Alt+-")).clicked() {
            *nav = Some(true);
            ui.close_menu();
        }
        if ui.add_enabled(!st.diags.is_empty(), egui::Button::new("Next problem").shortcut_text("F8")).clicked() {
            *menu_do = Some(LspDo::Problem(true));
            ui.close_menu();
        }
    }
}
