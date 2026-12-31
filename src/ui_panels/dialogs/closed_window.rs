//! "Closed windows…": those kept (closed_windows.rs), to be opened again.

use super::*;

/// "Forget" that ends shells is to be pressed again within this.
const ARMED: std::time::Duration = std::time::Duration::from_secs(4);

fn count(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

impl App {
    pub fn ui_closed_windows(&mut self, ctx: &egui::Context) {
        let Some(mut view) = self.win.closed_windows.take() else { return };
        let rows = view.rows(&self.model.data, false);
        let mut open = true;
        let mut again: Vec<String> = Vec::new();
        let mut forget: Option<String> = None;
        crate::widgets::dialog(ctx, Tool::Closed.title(), vec2(520.0, 320.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ui.horizontal(|ui| {
                let dim = |t: &str| RichText::new(t).size(11.5).color(theme::text_dim());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if rows.len() > 1 && ui.button("Open all").clicked() {
                        again = rows.iter().map(|r| r.id.clone()).collect();
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                        ui.label(dim("Windows you closed. Open one again as it was."))
                            .on_hover_text(format!("The last {} are kept, and those whose shells go on on a remote host", crate::instances::MOST_CLOSED));
                    });
                });
            });
            ui.separator();
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if rows.is_empty() {
                    crate::widgets::none_found(ui, "no closed windows");
                }
                for r in &rows {
                    ui.horizontal_top(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                            let armed = view.armed.as_ref().is_some_and(|(id, at)| *id == r.id && at.elapsed() < ARMED);
                            let n = r.shells.len();
                            let away = r.shells.iter().find(|h| !self.host_there(h));
                            let (label, tip) = match (n, armed, away) {
                                (0, ..) => ("Forget".to_string(), "Take it out of this list".to_string()),
                                (_, true, Some(h)) => ("Forget anyway: press again".to_string(), format!("{h} is not connected: the shells there are not ended, and may go on")),
                                (_, true, None) => (format!("End {}: press again", count(n, "shell")), "Its remote shells, and what runs in them, are ended".to_string()),
                                (_, false, Some(h)) => ("Forget".to_string(), format!("Take it out of this list. {h} is not connected: open a terminal there first to have its shells ended with it")),
                                (_, false, None) => ("Forget".to_string(), "Take it out of this list, and end its remote shells".to_string()),
                            };
                            if ui.button(label).on_hover_text(tip).clicked() {
                                if n == 0 || armed {
                                    forget = Some(r.id.clone());
                                } else {
                                    view.armed = Some((r.id.clone(), std::time::Instant::now()));
                                    ui.ctx().request_repaint_after(ARMED);
                                }
                            }
                            if ui.button("Open").on_hover_text("In a window of this weft, with its tabs and files").clicked() {
                                again = vec![r.id.clone()];
                            }
                            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                                let mut tabs: Vec<&str> = r.tabs.iter().take(4).map(String::as_str).collect();
                                let more = format!("+{}", r.tabs.len().saturating_sub(4));
                                if r.tabs.len() > 4 {
                                    tabs.push(&more);
                                }
                                ui.add(egui::Label::new(RichText::new(tabs.join("  \u{b7}  ")).size(12.5).color(theme::text())).truncate()).on_hover_text(r.tabs.join("\n"));
                                let mut parts = vec![format!("closed {}", crate::records::local_time(r.at)), count(r.tabs.len(), "tab")];
                                if r.files > 0 {
                                    parts.push(count(r.files, "file"));
                                }
                                if n > 0 {
                                    parts.push(format!("{} left running", count(n, "remote shell")));
                                }
                                ui.add(egui::Label::new(RichText::new(parts.join(" \u{b7} ")).size(11.0).color(theme::text_faint())).truncate());
                            });
                        });
                    });
                    ui.add_space(6.0);
                }
            });
        });
        let did = !again.is_empty() || forget.is_some();
        for id in &again {
            self.reopen_closed(id);
        }
        if let Some(id) = forget {
            self.forget_closed(&id);
        }
        if did {
            let left = view.rows(&self.model.data, true);
            // (Opened, and no other to open: done.)
            open &= again.is_empty() || !left.is_empty();
        }
        self.win.closed_windows = open.then_some(view);
    }
}
