//! Memos: picked from a list to open.

use super::*;

impl App {
    /// The memo list (editor tab bar, palette, empty editor): newest first,
    /// filtered by `query`; returns what was clicked.
    pub(in crate::ui_panels) fn memo_rows(&mut self, ui: &mut Ui, max: usize, search: bool) -> Option<MemoPick> {
        let mut pick = None;
        if search {
            crate::widgets::field(ui, TextEdit::singleline(&mut self.win.memo_query).hint_text("search memos…").desired_width(f32::INFINITY));
        }
        let q = self.win.memo_query.to_lowercase();
        let tf = find::TextFilter::new(&self.win.memo_query);
        let memos: Vec<MemoInfo> = self.memos().into_iter().filter(|m| tf.hit(&m.title) || tf.hit(&m.preview)).take(max).collect();
        if memos.is_empty() {
            let msg = if q.is_empty() { "no memos yet" } else { "no memo matches" };
            ui.label(RichText::new(msg).size(12.0).color(theme::text_faint()));
        }
        for m in memos {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(260.0), 38.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(rect, CornerRadius::same(5), theme::bg_hover());
            }
            text_fit(ui.painter(), rect.min + vec2(8.0, 12.0), &m.title, FontId::proportional(13.0), theme::text(), rect.width() - 16.0);
            let sub = format!("{} · {}", crate::records::local_time(m.modified), m.preview);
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
        pick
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
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                pick = self.memo_rows(ui, usize::MAX, true);
            });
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
