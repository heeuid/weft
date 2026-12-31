//! Find and replace in the file shown (Ctrl+F / Ctrl+H).

use super::*;
use crate::editfind::FindBar;

/// What the bar was asked this frame.
#[derive(Default)]
struct FindAsk {
    /// 1 the next match, -1 the one before, 2 the current one again.
    nav: i32,
    close: bool,
    replace: bool,
    replace_all: bool,
}

impl App {
    /// Opened by its keys while the editor has the keyboard, or `open`.
    fn open_find_bar(&mut self, ui: &Ui, idx: usize, edit_id: Id, open: bool) {
        let text_file = {
            let t = &self.win.editor.tabs[idx];
            let f = &self.model.docs[t.doc];
            !f.binary && !shows_picture(t, f)
        };
        let editing = ui.memory(|m| m.has_focus(edit_id)) || ui.memory(|m| m.has_focus(self.win.id("editor-find-q")) || m.has_focus(self.win.id("editor-find-r")));
        if text_file && editing {
            let (ctrl_f, ctrl_h) = ui.input_mut(|i| (i.consume_key(Modifiers::CTRL, Key::F), i.consume_key(Modifiers::CTRL, Key::H)));
            if ctrl_f || ctrl_h || open {
                let f = self.tab_doc(idx).unwrap();
                // Start from the selected text when it is one line.
                let picked = TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range()).and_then(|r| {
                    let (a, b) = (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index));
                    let s: String = f.text.chars().skip(a).take(b - a).collect();
                    (!s.is_empty() && !s.contains('\n')).then_some(s)
                });
                let last = self.model.settings.search;
                let bar = self.win.editor.find.get_or_insert_with(|| FindBar { mode: last.editor_mode, case: last.editor_case, ..Default::default() });
                if let Some(s) = picked {
                    bar.query = s;
                    bar.seek = true;
                }
                bar.replacing |= ctrl_h;
                bar.focus = true;
            }
        } else if open && text_file {
            let last = self.model.settings.search;
            let bar = self.win.editor.find.get_or_insert_with(|| FindBar { mode: last.editor_mode, case: last.editor_case, ..Default::default() });
            bar.focus = true;
        }
        if !text_file {
            self.win.editor.find = None;
            self.win.editor.tabs[idx].marks = Default::default();
        }
    }

    /// The bar, while open, and what it was asked done in the file.
    pub(super) fn editor_find(&mut self, ui: &mut Ui, idx: usize, edit_id: Id, open: bool) {
        self.open_find_bar(ui, idx, edit_id, open);
        let Some(mut bar) = self.win.editor.find.take() else { return };
        let mut replaced: Option<usize> = None;
        let mut find_error: Option<String> = None;
        let (q_id, r_id) = (self.win.id("editor-find-q"), self.win.id("editor-find-r"));
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        let ms = bar.matches_cached(&f.text);
        let count = ms.as_ref().map(|m| m.len()).unwrap_or(0);
        bar.cur = if count == 0 { 0 } else { bar.cur.min(count - 1) };
        let mut ask = find_row(ui, &mut bar, &ms, q_id, &mut self.win.find_rest);
        if bar.replacing {
            replace_row(ui, &mut bar, r_id, count > 0 && !f.loading, &mut ask);
        }
        let ms = ms.unwrap_or_default();
        if (ask.replace || ask.replace_all) && count > 0 {
            // Ctrl+Z in the file brings back the text from before the replace.
            let mut st = TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
            let mut undoer = st.undoer();
            let range = st.cursor.char_range().unwrap_or_else(|| egui::text::CCursorRange::one(egui::text::CCursor::new(0)));
            undoer.add_undo(&(range, f.text.clone()));
            st.set_undoer(undoer);
            st.store(ui.ctx(), edit_id);
        }
        if ask.replace && count > 0 {
            match bar.replace_at(&mut f.text, ms[bar.cur]) {
                Ok(_) => {
                    replaced = Some(1);
                    ask.nav = 2;
                }
                Err(e) => find_error = Some(e),
            }
        } else if ask.replace_all {
            match bar.replace_all(&mut f.text) {
                Ok(n) => replaced = Some(n),
                Err(e) => find_error = Some(e),
            }
        }
        // Go to a match: select it (shown once the editor has the keyboard) and scroll to it.
        // As the bar is now when a replace, or the query, mode or Aa
        // changed this frame (the text hashed again only then).
        let ms = if replaced.is_some() || ask.nav == 2 || bar.seek { bar.matches_cached(&f.text).unwrap_or_default() } else { ms };
        // From the cursor: the match gone to (its selection, maybe not
        // in the editor yet), else where the editor's cursor is.
        if std::mem::take(&mut bar.seek) && !ms.is_empty() {
            let at = self.win.editor.select.map(|s| s.0).or_else(|| TextEdit::load_state(ui.ctx(), edit_id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index.min(r.secondary.index)));
            let byte = at.map_or(0, |c| f.text.char_indices().nth(c).map_or(f.text.len(), |(b, _)| b));
            bar.cur = editfind::first_from(ms.iter().map(|m| m.0), byte);
            ask.nav = 2;
        }
        if ask.nav != 0 && !ms.is_empty() {
            let n = ms.len();
            bar.cur = match ask.nav {
                1 => (bar.cur + 1) % n,
                -1 => (bar.cur + n - 1) % n,
                _ => bar.cur.min(n - 1),
            };
            let (a, b) = ms[bar.cur];
            self.win.editor.select = Some((editfind::char_index(&f.text, a), editfind::char_index(&f.text, b)));
            t.goto = Some(editfind::line_of(&f.text, a));
        }
        // Every match gets a background, the current one a stronger one.
        t.mark_cur = ms.get(bar.cur).copied();
        t.marks = Arc::new(ms);
        if replaced.is_some() && !f.scratch {
            f.dirty = true;
        }
        if ask.close {
            t.marks = Default::default();
            t.mark_cur = None;
            ui.memory_mut(|m| m.request_focus(edit_id));
        } else {
            self.model.settings.search.editor_mode = bar.mode;
            self.model.settings.search.editor_case = bar.case;
            self.win.editor.find = Some(bar);
        }
        if let Some(n) = replaced.filter(|n| *n != 1) {
            self.toast(format!("replaced {n}"), ToastKind::Info);
        }
        if let Some(e) = find_error {
            self.toast(format!("replace: {e}"), ToastKind::Error);
        }
    }
}

/// What is looked for and how, where in the matches; `rest_was`: the room
/// all but the field took.
fn find_row(ui: &mut Ui, bar: &mut FindBar, ms: &Result<Vec<(usize, usize)>, String>, q_id: Id, find_rest: &mut Option<f32>) -> FindAsk {
    let count = ms.as_ref().map(|m| m.len()).unwrap_or(0);
    let (mut nav, mut close) = (0, false);
    let shift = ui.input(|i| i.modifiers.shift);
    // Shift+F3 first: a key with Shift held also counts as the key
    // alone for egui, and F3 took it (Shift+F3 went forward).
    if ui.input_mut(|i| i.consume_key(Modifiers::SHIFT, Key::F3)) {
        nav = -1;
    } else if ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F3)) {
        nav = 1;
    }
    // In a narrow editor the bar ran on past the edge, and its ×
    // with it: the field gives way first, to what the rest took in
    // the last frame (measured: a wider font, Linux's DejaVu, or a
    // long error took more than the 300 once set aside, and the ×
    // went to the next line), and what still has no room goes on
    // the next line.
    let rest_was = find_rest.unwrap_or(300.0);
    let mut rest_now = None;
    ui.horizontal_wrapped(|ui| {
        let gap = ui.spacing().item_spacing.x;
        let mut rest = 0.0;
        let mut took = |r: &egui::Response| rest += r.rect.width() + gap;
        let q = crate::widgets::field(ui, TextEdit::singleline(&mut bar.query).id(q_id).hint_text("find…").desired_width((ui.available_width() - rest_was).clamp(60.0, 220.0)));
        if bar.focus {
            crate::widgets::focus_all(ui, &q, bar.query.chars().count());
            bar.focus = false;
        }
        if q.changed() {
            bar.seek = true;
            nav = 2;
        }
        if q.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            nav = if shift { -1 } else { 1 };
            q.request_focus();
        }
        // Esc takes the focus first (egui, before the frame).
        if (q.has_focus() || q.lost_focus()) && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            close = true;
        }
        let r = ui.selectable_label(bar.case, RichText::new("Aa").size(12.0)).on_hover_text("match case");
        took(&r);
        if r.clicked() {
            bar.case = !bar.case;
            bar.seek = true;
            nav = 2;
        }
        let before = bar.mode;
        let r = egui::ComboBox::from_id_salt("editor-find-mode").width(62.0).selected_text(RichText::new(bar.mode.label()).size(12.0)).show_ui(ui, |ui| {
            for m in editfind::MatchMode::ALL {
                ui.selectable_value(&mut bar.mode, m, m.label()).on_hover_text(m.about());
            }
        });
        took(&r.response);
        if bar.mode != before {
            bar.seek = true;
            nav = 2;
        }
        let r = match ms {
            Ok(_) if count > 0 => ui.label(RichText::new(format!("{}/{count}", bar.cur + 1)).size(11.5).color(theme::text_dim())),
            Ok(_) if !bar.query.is_empty() => ui.label(RichText::new("no match").size(11.5).color(theme::warn())),
            Ok(_) => ui.label(""),
            Err(e) => ui.label(RichText::new(e).size(11.5).color(theme::error())),
        };
        took(&r);
        let r = ui.add_enabled(count > 0, egui::Button::new("↑").small()).on_hover_text("previous (Shift+Enter, Shift+F3)");
        took(&r);
        if r.clicked() {
            nav = -1;
        }
        let r = ui.add_enabled(count > 0, egui::Button::new("↓").small()).on_hover_text("next (Enter, F3)");
        took(&r);
        if r.clicked() {
            nav = 1;
        }
        let r = ui.selectable_label(bar.replacing, RichText::new("replace").size(12.0)).on_hover_text("Ctrl+H");
        took(&r);
        if r.clicked() {
            bar.replacing = !bar.replacing;
        }
        let r = icons::button(ui, Icon::Cross, "close (Esc)");
        took(&r);
        if r.clicked() {
            close = true;
        }
        // Measured with room to spare; the × on another line than the
        // field all the same: more room asked of the field next time.
        let wrapped = r.rect.top() > q.rect.bottom();
        let room = if wrapped { rest_was.max(rest) + 4.0 * gap } else { rest + 2.0 * gap };
        rest_now = Some(room);
    });
    if rest_now.is_some() {
        *find_rest = rest_now;
    }
    FindAsk { nav, close, ..Default::default() }
}

fn replace_row(ui: &mut Ui, bar: &mut FindBar, r_id: Id, any: bool, ask: &mut FindAsk) {
    ui.horizontal_wrapped(|ui| {
        let can = bar.can_replace();
        let hint = if !can { "replacing works in text and regex modes" } else if bar.mode == editfind::MatchMode::Regex { "replace with… ($1, $2: groups)" } else { "replace with…" };
        crate::widgets::field(ui, TextEdit::singleline(&mut bar.replace).id(r_id).hint_text(hint).desired_width((ui.available_width() - 300.0).clamp(100.0, 220.0)));
        if ui.add_enabled(can && any, egui::Button::new("Replace")).on_hover_text("this match, then on to the next").on_disabled_hover_text(hint).clicked() {
            ask.replace = true;
        }
        if ui.add_enabled(can && any, egui::Button::new("All")).on_hover_text("every match").on_disabled_hover_text(hint).clicked() {
            ask.replace_all = true;
        }
    });
}
