//! Search: grep in a folder (this PC's or a host's), its hits and what a hit offers.

use super::*;
use crate::Instant;

/// What a Search result's click or menu asked for.
pub(in crate::ui_panels) enum HitAction {
    Open(String, usize),
    Cd(String),
    /// Folder to browse, file to select in it.
    Reveal(String, String),
    Copy(String),
}

/// Right-click menu of a Search result: a file (`line` None) or one match.
pub(in crate::ui_panels) fn hit_menu(ui: &mut Ui, path: &str, line: Option<(usize, &str)>, can_cd: bool, chosen: &mut Option<HitAction>) {
    let dir = path.rsplit_once('/').map(|(d, _)| if d.is_empty() { "/" } else { d }).unwrap_or(path).to_string();
    let mut pick = |ui: &mut Ui, a: HitAction| {
        *chosen = Some(a);
        ui.close_menu();
    };
    let open_label = if line.is_some() { "Open at this line" } else { "Open" };
    if ui.button(open_label).clicked() {
        pick(ui, HitAction::Open(path.to_string(), line.map(|l| l.0).unwrap_or(1)));
    }
    let cd = ui.add_enabled(can_cd, egui::Button::new("cd terminal to its folder"));
    let cd = if can_cd { cd.on_hover_text(dir.as_str()) } else { cd.on_disabled_hover_text("needs a terminal on this host, waiting at a prompt") };
    if cd.clicked() {
        pick(ui, HitAction::Cd(dir.clone()));
    }
    if ui.button("Show in Files").clicked() {
        pick(ui, HitAction::Reveal(dir.clone(), path.to_string()));
    }
    ui.separator();
    if ui.button("Copy path").clicked() {
        pick(ui, HitAction::Copy(path.to_string()));
    }
    if let Some((n, text)) = line {
        if ui.button("Copy path:line").clicked() {
            pick(ui, HitAction::Copy(format!("{path}:{n}")));
        }
        if ui.button("Copy line text").clicked() {
            pick(ui, HitAction::Copy(text.to_string()));
        }
    }
}

impl App {
    /// Searches again a moment after what is set changed (typed, a mode or
    /// box, another folder): one change after another waits for the last;
    /// emptied, the results go at once.
    fn grep_when_changed(&mut self, ui: &Ui) {
        const WAIT: Duration = Duration::from_millis(300);
        // Shown in two side panels (each its own folder), the one clicked
        // last (what is changed is changed there) searches: each one's
        // folder in turn put off the other's, and nothing was searched.
        if self.win.drawing.region == crate::app::Region::Side && self.win.drawing.n != self.win.side_focus {
            return;
        }
        let now = self.grep_key_now();
        // Only what was typed or chosen here searches again: the folder
        // alone changed (the Files tab following the terminal's cd, maybe
        // to / on a remote host) waits for Enter or Search, said below.
        let place_only = match (&now, &self.win.side.grep_key) {
            (Some(a), Some(b)) => (a.0 != b.0 || a.1 != b.1) && (a.2, &a.3, a.4, a.5, a.6) == (b.2, &b.3, b.4, b.5, b.6),
            _ => false,
        };
        if now == self.win.side.grep_key || place_only || self.win.actions.iter().any(|a| matches!(a, Action::Grep)) {
            self.win.side.grep_due = None;
            return;
        }
        let Some(key) = now else { return };
        let wait = if key.3.is_empty() { Duration::ZERO } else { WAIT };
        if self.win.side.grep_due.as_ref().is_none_or(|(_, k)| *k != key) {
            self.win.side.grep_due = Some((Instant::now() + wait, key));
        }
        let at = self.win.side.grep_due.as_ref().map(|d| d.0).unwrap_or_else(Instant::now);
        match at.checked_duration_since(Instant::now()) {
            Some(left) if !left.is_zero() => ui.ctx().request_repaint_after(left),
            _ => self.win.actions.push(Action::Grep),
        }
    }

    /// Searched in this panel's folder: the search goes in the one commands
    /// go to (this one from now on).
    fn search_here(&mut self) {
        if self.win.drawing.region == crate::app::Region::Side {
            self.win.side_focus = self.win.drawing.n;
        }
        self.win.actions.push(Action::Grep);
    }

    pub(in crate::ui_panels) fn ui_grep(&mut self, ui: &mut Ui) {
        let Some((host, root)) = self.win.side.root.clone() else {
            ui.label(RichText::new("open the Files tab first").color(theme::text_faint()));
            return;
        };
        ui.label(RichText::new(format!("in {host}:{}", weft_core::shown(&root))).size(11.5).color(theme::text_faint()));
        if let Some(k) = self.win.side.grep_key.as_ref().filter(|k| (k.0 != host || k.1 != root) && !k.3.is_empty()) {
            ui.label(RichText::new(format!("found in {}:{} \u{00b7} Enter or Search to search here", k.0, weft_core::shown(&k.1))).size(11.5).color(theme::warn()));
        }
        // Searched as typed (a moment after the last key, as VS Code's),
        // Enter or Search at once; a bad pattern said under it.
        // (Its own id: a line said above it does not take its keyboard.)
        let q_id = self.win.panel_id("grep-q");
        let r = crate::widgets::field(ui, TextEdit::singleline(&mut self.win.side.grep_q).id(q_id).hint_text(self.win.side.grep_mode.line_hint()).desired_width(f32::INFINITY));
        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
            self.search_here();
        }
        if let Some(e) = &self.win.side.grep_err {
            ui.label(RichText::new(e.as_str()).size(11.5).color(theme::error()));
        }
        // Wrapped: in a panel as narrow as it starts out the Search button
        // was cut off at the edge.
        ui.horizontal_wrapped(|ui| {
            egui::ComboBox::from_id_salt("grep-mode").width(62.0).selected_text(RichText::new(self.win.side.grep_mode.label()).size(12.0)).show_ui(ui, |ui| {
                for m in editfind::MatchMode::ALL {
                    ui.selectable_value(&mut self.win.side.grep_mode, m, m.label()).on_hover_text(m.about());
                }
            });
            ui.checkbox(&mut self.win.side.grep_icase, RichText::new("ignore case").size(12.0));
            ui.checkbox(&mut self.win.side.grep_hidden, RichText::new("hidden").size(12.0)).on_hover_text("also in hidden files and folders (names starting with .)");
            ui.checkbox(&mut self.win.side.grep_ignored, RichText::new("ignored").size(12.0)).on_hover_text("also in files git ignores (.gitignore): build output and the like");
            // As set here, the Search panel opens next time (kept in settings).
            let s = &mut self.model.settings.search;
            (s.files_mode, s.files_icase, s.files_hidden, s.files_ignored) = (self.win.side.grep_mode, self.win.side.grep_icase, self.win.side.grep_hidden, self.win.side.grep_ignored);
            if ui.button("Search").clicked() {
                self.search_here();
            }
            if self.win.side.grep_busy {
                ui.spinner();
                // How long, and Stop: a whole home folder read from the disk
                // takes a minute or more the first time.
                if let Some((_, since)) = &self.win.side.grep_on {
                    let secs = since.elapsed().as_secs();
                    ui.label(RichText::new(format!("{secs} s")).size(11.5).color(theme::text_faint()));
                    if ui.small_button("Stop").on_hover_text("stop searching: what was found so far is shown").clicked() {
                        self.win.actions.push(Action::GrepStop);
                    }
                    ui.ctx().request_repaint_after(Duration::from_millis(500));
                }
            }
        });
        self.grep_when_changed(ui);
        ui.separator();
        let Some(res) = self.win.side.grep.clone() else { return };
        // The results' host, not the one the Files tab follows now (they
        // stay when only the folder changed): opened, gone to, shown there.
        let host = self.win.side.grep_key.as_ref().map_or(host, |k| k.0.clone());
        let hits = res["hits"].as_array().cloned().unwrap_or_default();
        // The matched part of each line gets the find background.
        let base = res["root"].as_str().unwrap_or("").replace('\\', "/");
        // Found so far, the search going on.
        let more = if res["partial"].as_bool().unwrap_or(false) {
            " so far"
        } else if res["failed"].as_bool().unwrap_or(false) {
            " (found before it failed)"
        } else if res["stopped"].as_bool().unwrap_or(false) {
            " (stopped: found before it was)"
        } else if res["truncated"].as_bool().unwrap_or(false) {
            " (truncated)"
        } else {
            ""
        };
        ui.label(RichText::new(format!("{} matches{more}", hits.len())).size(11.5).color(theme::text_dim()));
        // How a remote host searched when not with ripgrep (slower, or
        // why not with its grep).
        if let Some(note) = res["note"].as_str() {
            ui.label(RichText::new(note.to_string()).size(11.0).color(theme::text_faint()));
        }
        // The active terminal can be sent to a result's folder when it is on
        // this host and waiting at a prompt (as in the Files tab).
        let cd_target = self.active_pane_id().filter(|id| self.model.panes.get(id).map(|p| p.host == host && p.term.at_prompt()).unwrap_or(false));
        let mut chosen: Option<HitAction> = None;
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let mut last_file = String::new();
            for h in hits {
                let path = h[0].as_str().unwrap_or("").replace('\\', "/");
                let line = h[1].as_u64().unwrap_or(1) as usize;
                let raw = h[2].as_str().unwrap_or("");
                let raw = raw.strip_suffix('\r').unwrap_or(raw);
                let text = raw.trim();
                // Marked where it matched, shown
                // without its indent and cut.
                let lead = raw.len() - raw.trim_start().len();
                if path != last_file {
                    ui.add_space(4.0);
                    let rel = path.strip_prefix(&base).unwrap_or(&path).trim_start_matches('/');
                    let r = ui.add(egui::Label::new(RichText::new(weft_core::shown(rel)).size(12.0).color(theme::ansi(12))).sense(Sense::click()));
                    if r.clicked() {
                        chosen = Some(HitAction::Open(path.clone(), 1));
                    }
                    r.on_hover_text("click: open · right-click: cd the terminal, show in Files, copy").context_menu(|ui| {
                        hit_menu(ui, &path, None, cd_target.is_some(), &mut chosen);
                    });
                    last_file = path.clone();
                }
                let shown: String = text.chars().take(120).collect();
                let font = FontId::monospace(12.0);
                let plain = egui::TextFormat { font_id: font.clone(), color: theme::text_dim(), ..Default::default() };
                let mut job = LayoutJob::default();
                job.append(&format!("{line:>5}  "), 0.0, egui::TextFormat { color: theme::text_faint(), ..plain.clone() });
                let mut at = 0;
                // (Found when the results came: their fourth field.)
                let found: Vec<(usize, usize)> = h[3].as_array().map(|v| v.iter().filter_map(|p| Some((p[0].as_u64()? as usize, p[1].as_u64()? as usize))).collect()).unwrap_or_default();
                let marks = found.into_iter().filter(|&(a, b)| a < b && b <= raw.len() && raw.is_char_boundary(a) && raw.is_char_boundary(b)).filter_map(|(a, b)| {
                    let (a, b) = (a.saturating_sub(lead), b.saturating_sub(lead).min(shown.len()));
                    (a < b).then_some((a, b))
                });
                for (a, b) in marks {
                    job.append(&shown[at..a], 0.0, plain.clone());
                    job.append(&shown[a..b], 0.0, egui::TextFormat { color: theme::text(), background: theme::search_hit(), ..plain.clone() });
                    at = b;
                }
                job.append(&shown[at..], 0.0, plain);
                let r = ui.add(egui::Label::new(job).sense(Sense::click()));
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    chosen = Some(HitAction::Open(path.clone(), line));
                }
                r.on_hover_text("click: open at this line · right-click: more").context_menu(|ui| {
                    hit_menu(ui, &path, Some((line, text)), cd_target.is_some(), &mut chosen);
                });
            }
        });
        match chosen {
            Some(HitAction::Open(path, line)) => self.win.actions.push(Action::OpenFile(host.clone(), path, line)),
            Some(HitAction::Cd(dir)) => {
                if let Some(id) = cd_target {
                    let cmd = self.cd_in(id, &dir);
                    self.win.actions.push(Action::Run(id, cmd));
                    self.win.actions.push(Action::Focus(id));
                }
            }
            Some(HitAction::Reveal(dir, path)) => {
                self.win.side.tab = SideTab::Files;
                self.win.side.follow = false;
                self.win.side.reveal = Some((host.clone(), path.clone(), Instant::now()));
                // (A filter typed in Files would hide it, and drop the reveal.)
                self.win.side.filter.clear();
                self.win.side.selected = Some(path);
                self.set_root(&host, &dir);
            }
            Some(HitAction::Copy(t)) => self.win.actions.push(Action::Copy(t)),
            None => {}
        }
    }
}
