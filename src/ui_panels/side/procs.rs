//! Procs: a host's processes, to signal one.

use super::*;

impl App {
    pub(in crate::ui_panels) fn ui_procs(&mut self, ui: &mut Ui) {
        let host = self.active_host();
        let stale = self.win.side.procs_host != host || self.win.side.procs_at.map(|t| t.elapsed() > Duration::from_secs(3)).unwrap_or(true);
        if stale {
            self.win.actions.push(Action::Procs);
        }
        ui.ctx().request_repaint_after(Duration::from_secs(3));
        ui.horizontal(|ui| {
            crate::widgets::field(ui, TextEdit::singleline(&mut self.win.side.procs_filter).hint_text("filter").desired_width(ui.available_width() - 30.0));
            if icons::button(ui, Icon::Refresh, "refresh").clicked() {
                self.win.actions.push(Action::Procs);
            }
        });
        let rows = match &self.win.side.procs {
            None => {
                ui.spinner();
                return;
            }
            Some(Err(e)) => {
                ui.colored_label(theme::error(), e);
                return;
            }
            Some(Ok(r)) => r.clone(),
        };
        let tf = find::TextFilter::new(&self.win.side.procs_filter);
        let mut rows: Vec<_> = rows.into_iter().filter(|r| tf.hit(&r.to_string())).collect();
        let (sc, asc) = self.win.side.procs_sort;
        rows.sort_by(|a, b| {
            let o = match (a[sc].as_f64(), b[sc].as_f64()) {
                (Some(x), Some(y)) => x.total_cmp(&y),
                _ => a[sc].to_string().cmp(&b[sc].to_string()),
            };
            if asc {
                o
            } else {
                o.reverse()
            }
        });
        let cols = [(0usize, "PID", 52.0), (3, "CPU%", 48.0), (4, "MEM%", 48.0), (2, "USER", 70.0), (6, "COMMAND", 0.0)];
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            for (c, name, w) in cols {
                let w = if w == 0.0 { ui.available_width() } else { w };
                let sel = sc == c;
                let txt = RichText::new(if sel { format!("{name}{}", if asc { " ↑" } else { " ↓" }) } else { name.to_string() }).size(11.5).color(if sel { theme::text() } else { theme::text_dim() });
                if ui.add_sized([w, 20.0], egui::Button::new(txt).frame(false)).clicked() {
                    self.win.side.procs_sort = if sel { (c, !asc) } else { (c, false) };
                }
            }
        });
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            for r in rows.iter().take(400) {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let p = ui.painter();
                if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(3), theme::bg_hover());
                }
                let f = FontId::monospace(11.5);
                let cpu = r[3].as_f64().unwrap_or(0.0);
                let mut x = rect.left() + 2.0;
                for (c, _, w) in cols {
                    let text = match c {
                        3 | 4 => format!("{:.1}", r[c].as_f64().unwrap_or(0.0)),
                        _ => r[c].as_str().map(String::from).unwrap_or_else(|| r[c].to_string()),
                    };
                    let col = if c == 3 && cpu > 50.0 { theme::warn() } else if c == 6 { theme::text() } else { theme::text_dim() };
                    let max = if w == 0.0 { ((rect.right() - x) / 7.0) as usize } else { (w / 7.0) as usize };
                    p.text(pos2(x, rect.center().y), Align2::LEFT_CENTER, text.chars().take(max).collect::<String>(), f.clone(), col);
                    x += if w == 0.0 { 0.0 } else { w };
                }
                let pid = r[0].as_i64().unwrap_or(0);
                let cmd = r[6].as_str().unwrap_or("").to_string();
                resp.on_hover_text(cmd.clone()).context_menu(|ui| {
                    ui.label(RichText::new(format!("pid {pid}")).color(theme::text_dim()));
                    if ui.button("Terminate (TERM)").clicked() {
                        self.win.actions.push(Action::Kill(pid, "TERM"));
                        ui.close_menu();
                    }
                    if ui.button("Kill (KILL)").clicked() {
                        self.win.actions.push(Action::Kill(pid, "KILL"));
                        ui.close_menu();
                    }
                    if ui.button("Copy command line").clicked() {
                        self.win.actions.push(Action::Copy(cmd.clone()));
                        ui.close_menu();
                    }
                });
            }
        });
    }
}
