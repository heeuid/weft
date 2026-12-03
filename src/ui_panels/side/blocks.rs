//! Commands: the terminal's command blocks, to go back to one.

use super::*;

impl App {
    pub(in crate::ui_panels) fn ui_blocks(&mut self, ui: &mut Ui) {
        let Some(id) = self.active_pane_id() else { return };
        let mut scroll_to: Option<u64> = None;
        {
            let p = &self.model.panes[&id];
            let blocks: Vec<_> = p.term.blocks.iter().filter(|b| b.state() != BlockState::Prompt).collect();
            if blocks.is_empty() {
                ui.label(RichText::new("Commands appear here once the shell integration reports them (bash via ssh, or local PowerShell).").color(theme::text_faint()));
            }
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                for b in blocks.iter().rev() {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let pt = ui.painter();
                    if resp.hovered() {
                        pt.rect_filled(rect, CornerRadius::same(5), theme::bg_hover());
                    }
                    let (icon, col) = match (b.state(), b.exit) {
                        (BlockState::Running, _) => (Icon::Dot, theme::accent()),
                        (_, Some(0)) => (Icon::Check, theme::success()),
                        (_, None) => (Icon::Dot, theme::text_faint()),
                        _ => (Icon::Cross, theme::error()),
                    };
                    icons::paint(pt, egui::Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(14.0, 14.0)), icon, col);
                    let room = rect.width() - 34.0;
                    text_fit(pt, rect.min + vec2(26.0, 12.0), &b.command, FontId::monospace(12.5), theme::text(), room);
                    let lines = match (b.out_line, b.end_line) {
                        (Some(o), Some(e)) => format!("{} lines", e.saturating_sub(o)),
                        _ => "running".into(),
                    };
                    let meta = match b.exit {
                        Some(c) if c != 0 => format!("exit {c} · {} · {lines}", b.elapsed().map(fmt_dur).unwrap_or_default()),
                        _ => format!("{} · {lines}", b.elapsed().map(fmt_dur).unwrap_or_default()),
                    };
                    text_fit(pt, rect.min + vec2(26.0, 29.0), &meta, FontId::proportional(11.0), theme::text_faint(), room);
                    if resp.clicked() {
                        scroll_to = Some(b.prompt_line);
                    }
                    // The output is copied out only when asked for: per row and
                    // per frame it built megabytes while a long output streamed.
                    let cmd = b.command.clone();
                    let out = || p.term.block_output(b);
                    resp.context_menu(|ui| {
                        // (No text of it: ksh, dash. Nothing to copy or rerun.)
                        let known = !cmd.trim().is_empty();
                        if known && ui.button("Copy command").clicked() {
                            self.win.actions.push(Action::Copy(cmd.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Copy output").clicked() {
                            self.win.actions.push(Action::Copy(out()));
                            ui.close_menu();
                        }
                        if known && ui.button("Run again").clicked() {
                            self.win.actions.push(Action::Run(id, cmd.clone()));
                            ui.close_menu();
                        }
                        if ui.button("Open output in editor").clicked() {
                            self.win.actions.push(Action::OpenScratch(format!("output: {cmd}"), out()));
                            ui.close_menu();
                        }
                    });
                }
            });
        }
        if let Some(line) = scroll_to {
            let p = self.model.panes.get_mut(&id).unwrap();
            let all = visual_rows(&p.term);
            if let Some(i) = all.iter().position(|v| *v == VRow::Line(line)) {
                p.scroll = all.len().saturating_sub(i + p.term.rows).min(all.len().saturating_sub(p.term.rows));
            }
            self.win.focus_term = true;
        }
    }
}
