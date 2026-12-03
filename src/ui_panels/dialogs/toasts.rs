//! Toasts: short notices in a window's corner.

use super::*;

impl App {
    pub fn ui_toasts(&mut self, ctx: &egui::Context) {
        if self.win.toasts.is_empty() {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(500));
        let mut closed = None;
        egui::Area::new(self.win.id("toasts")).anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -36.0)).order(egui::Order::Tooltip).show(ctx, |ui| {
            for (i, t) in self.win.toasts.iter_mut().enumerate() {
                let col = match t.kind {
                    ToastKind::Info => theme::accent(),
                    ToastKind::Ok => theme::success(),
                    ToastKind::Error => theme::error(),
                };
                let shown = egui::Frame::new().fill(theme::bg_raised()).stroke(Stroke::new(1.0_f32, theme::border())).corner_radius(CornerRadius::same(6)).inner_margin(egui::Margin { left: 12, right: 12, top: 8, bottom: 8 }).show(ui, |ui| {
                    ui.set_max_width(380.0);
                    let r = ui.add(egui::Label::new(RichText::new(&t.text).size(12.5).color(theme::text())).selectable(false));
                    ui.painter().rect_filled(egui::Rect::from_min_size(pos2(r.rect.left() - 8.0, r.rect.top()), vec2(3.0, r.rect.height())), CornerRadius::same(1), col);
                });
                let resp = shown.response.interact(Sense::click());
                // Read while the pointer is on it: it stays.
                if resp.hovered() {
                    t.at = std::time::Instant::now();
                }
                if resp.clicked() {
                    closed = Some(i);
                }
                resp.on_hover_text("click: close");
                ui.add_space(6.0);
            }
        });
        if let Some(i) = closed {
            self.win.toasts.remove(i);
        }
    }
}
