//! History: the commands run, searched.

use super::*;

/// The markdown editor: the TextEdit edits the raw source while its layout
/// renders it (md::layout); bullets, checkboxes, quote bars, code
/// backgrounds and rules are painted at the galley positions afterwards.
/// Returns whether the text changed.
#[allow(clippy::too_many_arguments)]
/// History search: indices into `all`, newest first. The command is matched
/// whole with the filter's mode; with `in_output`, its output too, line by
/// line with the same matcher (as the editor, the Search tab, a log).
pub(in crate::ui_panels) fn history_matches(all: &[crate::records::Record], q: &str, mode: MatchMode, in_output: bool, host: Option<&str>) -> Result<Vec<usize>, String> {
    let host_ok = |r: &crate::records::Record| host.map(|h| r.host == h).unwrap_or(true);
    if find::blank(mode, q) {
        return Ok((0..all.len()).rev().filter(|&i| host_ok(&all[i])).collect());
    }
    let m = find::Matcher::for_lines(mode, q)?;
    Ok((0..all.len())
        .rev()
        .filter(|&i| {
            let r = &all[i];
            // (Each line as the Search tab's: ^$ an empty one, none across
            // lines; done at the first.)
            // (A \r asked for, \r$: the lines with theirs.)
            host_ok(r) && (m.matches(&r.cmd).is_some() || (in_output && r.out.split_terminator('\n').any(|l| m.matches(if m.asks_cr() { l } else { l.strip_suffix('\r').unwrap_or(l) }).is_some())))
        })
        .collect())
}

impl App {
    /// History panel: every recorded command (all hosts, all days), searched
    /// by command (fuzzy / glob / regex) and optionally by output.
    pub(in crate::ui_panels) fn ui_history(&mut self, ui: &mut Ui) {
        use crate::records::{local_time, Record};
        if self.model.records.is_none() {
            self.model.records = Some(crate::records::load(&self.model.data.root));
        }
        let mut reload = false;
        // Its own mode (it was the file panel's filter's: a glob for paths
        // there made History's commands glob too).
        let mut mode = self.model.settings.history_mode.unwrap_or(self.model.settings.find_mode);
        let was = mode;
        let mut keys = None;
        let q_id = self.win.panel_id("records-q");
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 130.0).max(80.0);
            // (The rows are counted below: the choice is fitted to them there.)
            keys = Some(crate::widgets::list_field(ui, &mut self.win.records_query, "search commands…", w, q_id, false, &mut self.win.records_sel, usize::MAX));
            egui::ComboBox::from_id_salt("history-mode")
                .width(58.0)
                .selected_text(RichText::new(mode.label()).size(12.0))
                .show_ui(ui, |ui| {
                    for m in MatchMode::ALL {
                        ui.selectable_value(&mut mode, m, m.label()).on_hover_text(m.about());
                    }
                });
            if icons::button(ui, Icon::Refresh, "read the records again").clicked() {
                reload = true;
            }
        });
        if mode != was {
            self.model.settings.history_mode = Some(mode);
            self.win.records_sel = 0;
            self.save_settings();
        }
        let keys = keys.expect("drawn");
        let all = self.model.records.take().unwrap_or_default();
        // Wrapped: in a narrow panel (or a wider font, Linux's) Records… was
        // cut off at the panel's edge, out of reach.
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut self.win.records_in_output, RichText::new("in output too").size(12.0)).on_hover_text("also find the text in what the commands printed");
            let mut hosts: Vec<&str> = all.iter().map(|r| r.host.as_str()).collect();
            hosts.sort();
            hosts.dedup();
            egui::ComboBox::from_id_salt("history-host")
                .width(90.0)
                .selected_text(RichText::new(self.win.records_host.clone().unwrap_or_else(|| "all hosts".into())).size(12.0))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.win.records_host, None, "all hosts");
                    for h in hosts {
                        ui.selectable_value(&mut self.win.records_host, Some(h.to_string()), h);
                    }
                });
            if ui.small_button("Records…").on_hover_text("what is kept, for how long, how much").clicked() {
                self.open_records_window();
            }
        });
        if !self.model.settings.records.commands.on {
            ui.label(RichText::new("Recording commands is off (Records…).").size(11.5).color(theme::warn()));
        }
        // Matches, worked out again only when the search or the records change.
        let q = self.win.records_query.trim().to_string();
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            (&q, mode.label(), self.win.records_in_output, &self.win.records_host, all.len()).hash(&mut h);
            h.finish()
        };
        let cache_id = self.win.id("history-hits");
        // The query's key, and the records it found (or why it can't be read).
        type Hits = (u64, Arc<Result<Vec<usize>, String>>);
        let cached: Option<Hits> = ui.data(|d| d.get_temp(cache_id));
        let hits = match cached {
            Some((k, hits)) if k == key => hits,
            _ => {
                let hits = Arc::new(history_matches(&all, &q, mode, self.win.records_in_output, self.win.records_host.as_deref()));
                ui.data_mut(|d| d.insert_temp(cache_id, (key, hits.clone())));
                hits
            }
        };
        let hits: &[usize] = match hits.as_ref() {
            Ok(h) => h,
            Err(e) => {
                ui.colored_label(theme::error(), e);
                &[]
            }
        };
        ui.label(RichText::new(format!("{} of {} commands", hits.len(), all.len())).size(11.0).color(theme::text_faint()));
        let pane = self.active_pane_id();
        let mut open: Option<&Record> = None;
        // The chosen row: Enter opens it, as a click.
        let sel = self.win.records_sel.min(hits.len().saturating_sub(1));
        self.win.records_sel = sel;
        if keys.enter {
            open = hits.get(sel).map(|&i| &all[i]);
        }
        let row = 40.0 + ui.spacing().item_spacing.y;
        let area = crate::widgets::rows_in_view(ui, ScrollArea::vertical().auto_shrink([false, false]), "history-rows", row, ui.available_height(), sel, keys.moved);
        area.show_rows(ui, 40.0, hits.len(), |ui, range| {
            for (k, &i) in hits[range.clone()].iter().enumerate() {
                let r = &all[i];
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                crate::widgets::row_fill(ui, rect, range.start + k == sel && keys.response.has_focus(), resp.hovered());
                let pt = ui.painter();
                let (icon, col) = match r.exit {
                    Some(0) => (Icon::Check, theme::success()),
                    None => (Icon::Dot, theme::text_faint()),
                    _ => (Icon::Cross, theme::error()),
                };
                icons::paint(pt, egui::Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(14.0, 14.0)), icon, col);
                let cmd: String = if r.cmd.is_empty() { "(output)".into() } else { r.cmd.replace('\n', " ") };
                let room = rect.width() - 34.0;
                text_fit(pt, rect.min + vec2(26.0, 12.0), &cmd, FontId::monospace(12.5), theme::text(), room);
                let exit = match r.exit {
                    Some(c) if c != 0 => format!(" · exit {c}"),
                    _ => String::new(),
                };
                let meta = format!("{} · {} · {}{exit} · {}", local_time(r.t), r.host, fmt_dur(Duration::from_secs_f64(r.dur)), r.cwd);
                text_fit(pt, rect.min + vec2(26.0, 29.0), &meta, FontId::proportional(11.0), theme::text_faint(), room);
                let resp = resp.on_hover_text("click: open with its output · right-click: more");
                if resp.clicked() {
                    open = Some(r);
                }
                resp.context_menu(|ui| {
                    // (A record of a ksh's or dash's has no command text.)
                    if !r.cmd.is_empty() && ui.button("Copy command").clicked() {
                        self.win.actions.push(Action::Copy(r.cmd.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Copy output").clicked() {
                        self.win.actions.push(Action::Copy(r.out.clone()));
                        ui.close_menu();
                    }
                    if let Some(id) = pane {
                        if ui.add_enabled(!r.cmd.is_empty(), egui::Button::new("Run again in this pane")).clicked() {
                            self.win.actions.push(Action::Run(id, r.cmd.clone()));
                            ui.close_menu();
                        }
                    }
                    if ui.button("Open in editor").clicked() {
                        open = Some(r);
                        ui.close_menu();
                    }
                });
            }
        });
        if let Some(r) = open {
            let exit = r.exit.map(|c| c.to_string()).unwrap_or_else(|| "not reported".into());
            let cut = if r.cut > 0 { format!("\n({} bytes of output left out in the middle)", r.cut) } else { String::new() };
            let text = format!("$ {}\n# {} · {} · {} · exit {exit} · {}{cut}\n\n{}", r.cmd, local_time(r.t), r.host, r.cwd, fmt_dur(Duration::from_secs_f64(r.dur)), r.out);
            self.win.actions.push(Action::OpenScratch(format!("{} {}", local_time(r.t), r.cmd.chars().take(30).collect::<String>()), text));
        }
        self.model.records = if reload { None } else { Some(all) };
    }
}

#[cfg(test)]
mod tests {
    use super::{history_matches, MatchMode};
    use crate::records::Record;

    #[test]
    fn history_search() {
        let rec = |host: &str, cmd: &str, out: &str| Record { t: 0.0, host: host.into(), cwd: String::new(), cmd: cmd.into(), exit: Some(0), dur: 0.0, out: out.into(), cut: 0 };
        let all = [rec("local", "git status", "On branch main"), rec("srv", "cargo build --release", "error[E0425]: not found"), rec("srv", "ls /var/log", "syslog")];
        let find = |q: &str, mode, out, host| history_matches(&all, q, mode, out, host).unwrap();
        // Newest first; everything for an empty query.
        assert_eq!(find("", MatchMode::Fuzzy, false, None), [2, 1, 0]);
        assert_eq!(find("", MatchMode::Fuzzy, false, Some("srv")), [2, 1]);
        assert_eq!(find("gst", MatchMode::Fuzzy, false, None), [0]);
        // Glob over the whole command, slashes and all.
        assert_eq!(find("ls /var/*", MatchMode::Glob, false, None), [2]);
        assert_eq!(find("^cargo .*release$", MatchMode::Regex, false, None), [1]);
        // Output: only when asked, line by line in the mode (a glob was
        // taken as text there).
        assert!(find("E0425", MatchMode::Fuzzy, false, None).is_empty());
        assert_eq!(find("e0425", MatchMode::Fuzzy, true, None), [1]);
        assert_eq!(find("e0425", MatchMode::Text, true, None), [1]);
        assert_eq!(find(r"E\d{4}", MatchMode::Regex, true, None), [1]);
        assert_eq!(find("*E0425*found", MatchMode::Glob, true, None), [1]);
        assert!(find("*E0425*syslog", MatchMode::Glob, true, None).is_empty());
        // Not across lines; ^$ an empty one.
        assert!(find(r"main\s+error", MatchMode::Regex, true, None).is_empty());
        let blank = [rec("local", "x", "a\n\nb"), rec("local", "y", "a\n"), rec("local", "z", "")];
        assert_eq!(history_matches(&blank, "^$", MatchMode::Regex, true, None).unwrap(), [0], "no line after the last \\n");
        let crlf = [rec("local", "x", "a\r\nb\n"), rec("local", "y", "c\n")];
        assert_eq!(history_matches(&crlf, r"\r$", MatchMode::Regex, true, None).unwrap(), [0], "a \\r asked for");
        // Spaces alone in fuzzy: nothing typed.
        assert_eq!(find("  ", MatchMode::Fuzzy, false, None), [2, 1, 0]);
        assert!(history_matches(&all, "(", MatchMode::Regex, false, None).is_err());
    }
}
