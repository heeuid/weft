//! Notifications: what weft said in its toasts, to be read again.

use super::*;

/// "Copy all" says it did for this long.
const SAID: std::time::Duration = std::time::Duration::from_millis(1500);

/// The color a kind of toast is marked with.
pub(in crate::ui_panels) fn kind_color(kind: ToastKind) -> Color32 {
    match kind {
        ToastKind::Info => theme::accent(),
        ToastKind::Ok => theme::success(),
        ToastKind::Error => theme::error(),
    }
}

impl App {
    pub fn ui_notices_window(&mut self, ctx: &egui::Context) {
        let Some(mut view) = self.win.notices_window.take() else { return };
        let mut open = true;
        let (mut clear, mut copy) = (false, None);
        let q_id = self.win.id("notices-q");
        let notices = &self.model.notices;
        crate::widgets::dialog(ctx, Tool::Notices.title(), vec2(520.0, 420.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let q = crate::widgets::field(ui, egui::TextEdit::singleline(&mut view.query).id(q_id).hint_text("search\u{2026}").desired_width(220.0));
                if !std::mem::replace(&mut view.seen, true) {
                    q.request_focus();
                }
                ui.checkbox(&mut view.errors, "errors only");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_enabled_ui(!notices.is_empty(), |ui| {
                        clear = ui.button("Clear").on_hover_text("empty this list (weft's log keeps them, where it is on)").clicked();
                        let copied = view.copied.is_some_and(|t| t.elapsed() < SAID);
                        if ui.button(if copied { "Copied" } else { "Copy all" }).on_hover_text("those listed below").clicked() {
                            let lines: Vec<String> = notices.found(&view.query, view.errors).map(|n| format!("{} {}", crate::records::local_time(n.at), n.text)).collect();
                            copy = Some(lines.join("\n"));
                            view.copied = Some(std::time::Instant::now());
                            ui.ctx().request_repaint_after(SAID);
                        }
                    });
                });
            });
            ui.separator();
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut none = true;
                for n in notices.found(&view.query, view.errors) {
                    none = false;
                    let row = ui.horizontal_top(|ui| {
                        ui.add_space(10.0);
                        ui.vertical(|ui| {
                            let times = if n.times > 1 { format!(" \u{b7} {} times", n.times) } else { String::new() };
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(format!("{}{times}", crate::records::local_time(n.at))).size(11.0).color(theme::text_faint()));
                                if n.kind == ToastKind::Error {
                                    ui.label(RichText::new("error").size(11.0).color(theme::error()));
                                }
                            });
                            ui.add(egui::Label::new(RichText::new(&n.text).size(12.5).color(theme::text())).wrap());
                        });
                    });
                    let r = row.response.rect;
                    ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(3.0, r.height())), CornerRadius::same(1), kind_color(n.kind));
                    ui.add_space(6.0);
                }
                if none {
                    crate::widgets::none_found(ui, if notices.is_empty() { "nothing said yet" } else { "none found" });
                }
            });
        });
        if let Some(t) = copy {
            ctx.copy_text(t);
        }
        if clear {
            self.model.notices.clear();
        }
        let all = view.all();
        self.win.notices_window = open.then_some(view);
        // (Minimized, or some left out: not looked at.)
        if all && !self.tool_minimized(Tool::Notices) {
            self.model.notices.read();
        }
    }

    /// The status bar's bell: marked when something was said since the list
    /// was last looked at. A click opens it, or closes it.
    pub(in crate::ui_panels) fn notices_button(&mut self, ui: &mut Ui) {
        let unread = self.model.notices.unread();
        let what = match unread {
            Some(ToastKind::Error) => "notifications: new ones since you last looked, an error among them",
            Some(_) => "notifications: new ones since you last looked",
            None => "notifications: what weft said",
        };
        let bell = icons::button(ui, Icon::Bell, &self.with_keys(Cmd::Notices, what));
        if let Some(kind) = unread {
            let at = bell.rect.right_top() + vec2(-6.0, 6.0);
            ui.painter().circle_filled(at, 3.0, kind_color(kind));
        }
        if bell.clicked() {
            if self.tool_open(Tool::Notices) && !self.tool_minimized(Tool::Notices) {
                self.close_tool(Tool::Notices);
            } else {
                self.run_cmd(Cmd::Notices);
            }
        }
    }
}
