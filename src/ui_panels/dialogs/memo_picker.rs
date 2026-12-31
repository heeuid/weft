//! Memos: picked from a list to open.

use super::*;

impl App {
    /// The memo list (the Memos window, the editor's Tabs menu, an empty
    /// editor): newest first, those `query` finds (each word anywhere in a
    /// memo, its title or its text: it was the title and the line after
    /// only), the line found shown under the title; `chosen` the row Up and
    /// Down chose, marked (brought into view when `moved`), opened when
    /// `take`n (Enter). Returns what was clicked or taken, and the rows.
    #[allow(clippy::too_many_arguments)]
    pub(in crate::ui_panels) fn memo_rows(&mut self, ui: &mut Ui, max: usize, query: &str, chosen: Option<usize>, moved: bool, take: bool) -> (Option<MemoPick>, usize) {
        let mut pick = None;
        let tf = find::TextFilter::new(query);
        // Found again when typed or the memos read again (each second), not
        // at each frame: the whole text of every memo.
        let all = self.memos();
        // (By what was typed: the empty editor's recent memos and the Memos
        // window, drawn together, kept each its own.)
        let read_at = self.model.memos.cache.as_ref().map(|c| c.0);
        self.win.memo_found.retain(|_, f| f.0 == read_at);
        if !self.win.memo_found.contains_key(query) {
            let found = all
                .into_iter()
                .filter(|m| tf.hit_any(&[&m.title, &m.text]))
                // Found in its text, not its title: the line it is in.
                .map(|m| {
                    let line = (!query.trim().is_empty() && !tf.hit(&m.title)).then(|| m.text.lines().map(str::trim).find(|l| !tf.find_in(l).is_empty()).map(str::to_string)).flatten();
                    (m, line)
                })
                .collect();
            self.win.memo_found.insert(query.to_string(), (read_at, found));
        }
        let memos: Vec<(MemoInfo, Option<String>)> = self.win.memo_found.get(query).map(|f| f.1.iter().take(max).cloned().collect()).unwrap_or_default();
        if memos.is_empty() {
            let msg = if query.trim().is_empty() { "no memos yet" } else { "no memo matches" };
            ui.label(RichText::new(msg).size(12.0).color(theme::text_faint()));
        }
        let n = memos.len();
        for (i, (m, found)) in memos.into_iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(260.0), 38.0), Sense::click());
            let on = chosen == Some(i);
            crate::widgets::row_fill(ui, rect, on, resp.hovered());
            if on && moved {
                ui.scroll_to_rect(rect, None);
            }
            if on && take {
                pick = Some(MemoPick::Open(m.path.clone()));
            }
            text_fit(ui.painter(), rect.min + vec2(8.0, 12.0), &m.title, FontId::proportional(13.0), theme::text(), rect.width() - 16.0);
            let sub = format!("{} · {}", crate::records::local_time(m.modified), found.as_deref().unwrap_or(&m.preview));
            let g = ui.painter().layout_no_wrap(sub, FontId::proportional(11.0), theme::text_faint());
            ui.painter().with_clip_rect(rect.shrink2(vec2(8.0, 0.0))).galley(rect.min + vec2(8.0, 21.0), g, theme::text_faint());
            let resp = resp.on_hover_text("click: open · right-click: delete");
            if resp.clicked() {
                pick = Some(MemoPick::Open(m.path.clone()));
            }
            resp.context_menu(|ui| {
                if ui.button(RichText::new("Delete this memo").color(theme::error())).clicked() {
                    pick = Some(MemoPick::Delete(m.path.clone()));
                    ui.close_menu();
                }
            });
        }
        (pick, n)
    }

    pub(in crate::ui_panels) fn apply_memo_pick(&mut self, pick: MemoPick) {
        match pick {
            MemoPick::Open(p) => {
                self.win.memo_picker = false;
                self.open_file("local", &p, 1);
            }
            MemoPick::Delete(p) => self.delete_memo_file(&p),
        }
    }

    /// "Open memo…" from the palette: the memo list in a window.
    pub fn ui_memo_picker(&mut self, ctx: &egui::Context) {
        if !self.win.memo_picker {
            return;
        }
        let mut open = true;
        let mut pick = None;
        let mut new = false;
        crate::widgets::dialog(ctx, "Memos", vec2(380.0, 460.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.button("New memo").on_hover_text("Ctrl+Shift+M").clicked() {
                    new = true;
                }
                ui.label(RichText::new("saved in data/memos").size(11.0).color(theme::text_faint()));
            });
            let q_id = self.win.id("memo-q");
            let keys = crate::widgets::list_field(ui, &mut self.win.memo_query, "search memos\u{2026}", f32::INFINITY, q_id, true, &mut self.win.memo_sel, usize::MAX);
            let query = self.win.memo_query.clone();
            let sel = self.win.memo_sel;
            let mut n = 0;
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                (pick, n) = self.memo_rows(ui, usize::MAX, &query, keys.response.has_focus().then_some(sel), keys.moved, keys.enter);
            });
            self.win.memo_sel = sel.min(n.saturating_sub(1));
        });
        self.win.memo_picker = open && !new;
        if new {
            self.new_memo();
        }
        if let Some(p) = pick {
            self.apply_memo_pick(p);
        }
    }
}
