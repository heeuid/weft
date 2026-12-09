//! Files: a host's folders as a tree, the filter's matches, what a right-click on picked files offers.

use super::*;

impl App {
    pub(in crate::ui_panels) fn ui_files(&mut self, ui: &mut Ui) {
        let filter_id = self.win.panel_id("files-filter");
        if self.win.side.root.is_none() {
            let host = self.active_host();
            let dir = self
                .active_pane()
                .and_then(|p| p.term.cwd.clone().or(p.initial_cwd.clone()))
                .or_else(|| self.model.conns.get(&host).and_then(|c| c.home()));
            match dir {
                Some(d) => self.set_root(&host, &d),
                None => {
                    ui.label(RichText::new("waiting for the shell to report its directory…").color(theme::text_faint()));
                    return;
                }
            }
        }
        let (host, root) = self.win.side.root.clone().unwrap();
        // The active terminal can be sent to the browsed folder when it is on
        // this host and waiting at a prompt.
        let cd_target = self.active_pane_id().filter(|id| self.model.panes.get(id).map(|p| p.host == host && p.term.at_prompt()).unwrap_or(false));
        let mut cd_to: Option<String> = None;
        // Header: host + breadcrumbs.
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, host_color(&host));
            ui.add_space(12.0);
            // Buttons first, from the right; the host name gets what is left
            // (cut with … and shown whole on hover) instead of running under them.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let tip = match cd_target {
                    Some(_) => format!("cd the terminal here: {root}"),
                    None => "cd the terminal here (needs a terminal on this host at a prompt)".to_string(),
                };
                let color = if cd_target.is_some() { theme::text_dim() } else { theme::text_faint() };
                if icons::button_colored(ui, Icon::EnterHere, &tip, color).clicked() && cd_target.is_some() {
                    cd_to = Some(root.clone());
                }
                if icons::button(ui, Icon::Refresh, "refresh (back to the terminal's directory when following)").clicked() {
                    // Following: go back to the terminal's directory even after
                    // browsing elsewhere (Up, breadcrumbs).
                    let target = self.active_pane().filter(|_| self.win.side.follow).and_then(|p| p.term.cwd.clone().map(|c| (p.host.clone(), c)));
                    let (h, dir) = target.unwrap_or_else(|| (host.clone(), root.clone()));
                    let keys: Vec<_> = self.model.dir_cache.keys().filter(|(k, _)| k == &h).cloned().collect();
                    for k in keys {
                        self.model.dir_cache.remove(&k);
                    }
                    // Work trees made or gone meanwhile: asked again.
                    self.git_forget(&h);
                    self.win.side.root = Some((h.clone(), dir.clone()));
                    self.win.actions.push(Action::ListDir(h, dir));
                }
                if icons::button(ui, Icon::Up, "parent directory").clicked() {
                    self.set_root(&host, &parent(&root));
                }
                let fc = if self.win.side.follow { theme::accent() } else { theme::text_faint() };
                if icons::button_colored(ui, Icon::Terminal, "follow the terminal's directory", fc).clicked() {
                    self.win.side.follow = !self.win.side.follow;
                    self.model.settings.follow_cwd = self.win.side.follow;
                    if self.win.side.follow {
                        self.on_active_changed();
                    }
                }
                // A new folder or file in the folder shown.
                ui.menu_button(RichText::new("+").size(15.0).color(theme::text_dim()), |ui| {
                    use crate::fileops::FileOpKind;
                    for (label, kind) in [("New folder…", FileOpKind::NewFolder), ("New file…", FileOpKind::NewFile)] {
                        if ui.button(label).clicked() {
                            self.ask_file_op(kind, &host, &root, true);
                            ui.close_menu();
                        }
                    }
                })
                .response
                .on_hover_text("new folder or file here");
                // What to show: hidden files, what git ignores.
                let lit = self.model.settings.show_hidden || !self.model.settings.show_ignored;
                ui.menu_button(RichText::new("\u{f06e}").size(13.0).color(if lit { theme::accent() } else { theme::text_dim() }), |ui| {
                    let mut changed = ui.checkbox(&mut self.model.settings.show_hidden, "Hidden files (.name, hidden attribute)").changed();
                    changed |= ui.checkbox(&mut self.model.settings.show_ignored, "Git-ignored files (.gitignore)").changed();
                    if changed {
                        self.model.dir_cache.clear();
                        self.save_settings();
                    }
                })
                .response
                .on_hover_text(format!(
                    "show: hidden files {}, git-ignored files {}",
                    if self.model.settings.show_hidden { "on" } else { "off" },
                    if self.model.settings.show_ignored { "on" } else { "off" }
                ));
                ui.add_space(4.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // Browse another host here (each side panel can show its
                    // own: two hosts side by side, drag files across to copy).
                    let mut pick: Option<String> = None;
                    let hosts: Vec<String> = self.model.settings.profiles.iter().map(|p| p.name.clone()).collect();
                    ui.menu_button(RichText::new(format!("{host} \u{25be}")).size(12.0).color(theme::text()), |ui| {
                        for h in &hosts {
                            if ui.selectable_label(*h == host, h).clicked() {
                                pick = Some(h.clone());
                                ui.close_menu();
                            }
                        }
                    })
                    .response
                    .on_hover_text(format!("{host} — browse another host in this panel"));
                    if let Some(h) = pick.filter(|h| *h != host) {
                        let home = match self.model.conns.get(&h).and_then(|c| c.home()) {
                            Some(d) => d,
                            None if h == "local" => std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_else(|_| "/".into()).replace('\\', "/"),
                            None => "~".into(),
                        };
                        self.win.side.follow = false;
                        self.set_root(&h, &home);
                    }
                });
            });
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let mut acc = String::new();
            let parts: Vec<&str> = root.split('/').collect();
            for (i, part) in parts.iter().enumerate() {
                if i == 0 {
                    acc = if part.is_empty() { "/".into() } else { format!("{part}/") };
                } else if !part.is_empty() {
                    acc = join(&acc, part);
                } else {
                    continue;
                }
                let label = if i == 0 && part.is_empty() { "/".to_string() } else { part.to_string() };
                let last = i == parts.len() - 1;
                let r = ui.add(egui::Label::new(RichText::new(weft_core::shown(&label)).size(11.5).color(if last { theme::text() } else { theme::text_dim() })).sense(Sense::click()));
                if r.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if r.clicked() {
                    self.set_root(&host, &acc.clone());
                }
                let seg = acc.clone();
                r.on_hover_text("click: browse here \u{00b7} right-click: cd the terminal").context_menu(|ui| {
                    if ui.add_enabled(cd_target.is_some(), egui::Button::new("cd terminal here")).clicked() {
                        cd_to = Some(seg.clone());
                        ui.close_menu();
                    }
                });
                if !last && i > 0 {
                    ui.label(RichText::new(" / ").size(11.5).color(theme::text_faint()));
                }
            }
        });
        if let (Some(dir), Some(id)) = (cd_to, cd_target) {
            self.win.actions.push(Action::Run(id, self.cd_in(id, &dir)));
        }
        // Filter over everything under the root: fuzzy / glob / regex.
        let mut open_first = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = (ui.available_width() - 72.0).max(60.0);
            let r = crate::widgets::field(ui, TextEdit::singleline(&mut self.win.side.filter).id(filter_id).hint_text(self.model.settings.find_mode.hint()).desired_width(w));
            open_first = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            // One dropdown for the match mode.
            let before = self.model.settings.find_mode;
            egui::ComboBox::from_id_salt("find-mode")
                .selected_text(RichText::new(before.label()).size(11.5))
                .width(64.0)
                .show_ui(ui, |ui| {
                    for m in MatchMode::ALL {
                        ui.selectable_value(&mut self.model.settings.find_mode, m, m.label()).on_hover_text(m.about());
                    }
                })
                .response
                .on_hover_text(before.about());
            // History read it until it had its own: kept as it was there.
            if self.model.settings.find_mode != before && self.model.settings.history_mode.is_none() {
                self.model.settings.history_mode = Some(before);
            }
        });
        ui.add_space(2.0);
        // A path typed (`/home/me/src/`, `~/x`, `../x`): matched with each
        // file's full path, narrowing as it is typed, as VS Code's Quick
        // Open; one outside the folder (not in its list) gone to when there.
        let typed = typed_path(&self.win.side.filter).map(|t| self.full_typed(&host, &root, &t));
        // A path, also one in the folder (`works/a/doc.html`), asked of its
        // host as well: the names are only the folder's first 20000, so one
        // deep in a big folder (a home folder) was not found.
        let ask = match &typed {
            Some(abs) => Some((abs.clone(), !under(abs, &root, self.host_windows(&host)))),
            None => rel_path(&self.win.side.filter, self.model.settings.find_mode).map(|q| (self.full_typed(&host, &root, &crate::app::join(&root, &q)), false)),
        };
        match &ask {
            Some((abs, outside)) => {
                open_first = self.ui_go_to(ui, &host, abs, open_first, *outside);
                open_first = self.ui_typed_folder(ui, &host, abs, open_first);
            }
            None => self.win.side.goto = None,
        }
        if !self.win.side.filter.trim().is_empty() {
            self.ui_find_results(ui, &host, &root, open_first, typed.as_deref());
            return;
        }

        // Flatten the visible tree from the local cache.
        struct TRow {
            depth: usize,
            name: String,
            path: String,
            dir: bool,
            link: bool,
            size: u64,
            open: bool,
        }
        let mut rows: Vec<TRow> = Vec::new();
        // An open folder's words in place of what is in it (before the
        // row of that index): it is being read, could not be (why: it
        // showed nothing, as if empty), or is empty.
        let mut notes: Vec<(usize, usize, String, Color32)> = Vec::new();
        let mut want: Vec<String> = Vec::new();
        // (Not found in a while, or something typed since: no longer scrolled to.)
        if self.win.side.reveal.as_ref().is_some_and(|r| r.2.elapsed() > Duration::from_secs(15) || !self.win.side.filter.is_empty()) {
            self.win.side.reveal = None;
        }
        let filter = find::TextFilter::new(&self.win.side.filter);
        #[allow(clippy::too_many_arguments)]
        fn walk(app: &App, host: &str, dir: &str, depth: usize, filter: &find::TextFilter, rows: &mut Vec<TRow>, notes: &mut Vec<(usize, usize, String, Color32)>, want: &mut Vec<String>) {
            let key = (host.to_string(), dir.to_string());
            // Since when it is being listed: said a moment after (a quick
            // one, this PC's, does not flash it).
            let since = egui::Id::new(("files-listing", host, dir));
            match app.model.dir_cache.get(&key) {
                None => {
                    want.push(dir.to_string());
                    let at = app.model.ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(since, std::time::Instant::now));
                    if depth > 0 && at.elapsed() >= Duration::from_millis(300) {
                        notes.push((rows.len(), depth, "listing\u{2026}".into(), theme::text_faint()));
                    } else if depth > 0 {
                        app.model.ctx.request_repaint_after(Duration::from_millis(300));
                    }
                }
                Some(l) => {
                    app.model.ctx.data_mut(|d| d.remove::<std::time::Instant>(since));
                    if l.at.elapsed() > Duration::from_secs(30) {
                        want.push(dir.to_string());
                    }
                    if depth > 0 {
                        if let Some(e) = &l.error {
                            notes.push((rows.len(), depth, e.clone(), theme::error()));
                        } else if l.entries.is_empty() {
                            notes.push((rows.len(), depth, "empty".into(), theme::text_faint()));
                        }
                    }
                    for e in &l.entries {
                        let path = join(dir, &e.name);
                        let open = e.dir && app.win.side.expanded.contains(&(host.to_string(), path.clone()));
                        let matches = filter.hit(&e.name);
                        if matches || open {
                            rows.push(TRow { depth, name: e.name.clone(), path: path.clone(), dir: e.dir, link: e.link, size: e.size, open });
                        }
                        if open && depth < 12 {
                            walk(app, host, &path, depth + 1, filter, rows, notes, want);
                        }
                    }
                }
            }
        }
        walk(self, &host, &root, 0, &filter, &mut rows, &mut notes, &mut want);
        for w in want {
            self.list_dir(&host, &w);
        }
        let loading = self.model.inflight.contains(&(host.clone(), root.clone())) && !self.model.dir_cache.contains_key(&(host.clone(), root.clone()));
        let root_error = self.model.dir_cache.get(&(host.clone(), root.clone())).and_then(|l| l.error.clone());
        let pane = self.pane_of(&host);
        let at_prompt = pane.and_then(|id| self.model.panes.get(&id)).map(|p| p.term.at_prompt()).unwrap_or(false);
        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if loading {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(RichText::new("listing…").color(theme::text_faint()));
                });
            }
            if let Some(e) = &root_error {
                ui.label(RichText::new(e).size(12.0).color(theme::error()));
            } else if rows.is_empty() && !loading {
                ui.label(RichText::new("empty").color(theme::text_faint()));
            }
            let send_to = self.send_targets(&host);
            // git's word on each row: what changed (a folder: something in it).
            let git = self.git_status_at(&host, &root);
            // The branch, and how much changed: a click shows the changes.
            if let Some(st) = git.as_ref().map(|g| g.status.clone()) {
                let branch = st.branch.clone().unwrap_or_else(|| "no branch".into());
                let mut line = format!("\u{e0a0} {branch}");
                if st.ahead > 0 || st.behind > 0 {
                    line.push_str(&format!("  ↑{} ↓{}", st.ahead, st.behind));
                }
                line.push_str(&match st.changed() {
                    0 => "  · nothing changed".to_string(),
                    1 => "  · 1 change".to_string(),
                    n => format!("  · {n} changes"),
                });
                let r = ui.add(egui::Label::new(RichText::new(line).size(11.5).color(theme::text_dim())).sense(Sense::click()));
                if r.on_hover_text("git: the changes, to look at, stage and commit (the Git tab)").clicked() {
                    self.win.side.tab = SideTab::Git;
                }
            }
            // The rows in order, for a Shift+click's range and a box's rows.
            let order: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
            let mods = ui.input(|i| i.modifiers);
            let mut row_rects: Vec<(egui::Rect, String)> = Vec::new();
            // Picked together (in this panel, of the rows it shows: folded
            // away, renamed or deleted ones drop out): what a drag,
            // Download, Send to, Copy paths, Delete take. None: the one
            // selected.
            let here = (host.clone(), root.clone());
            let settled = self.win.side.filter.is_empty() && !rows.is_empty() && !self.model.inflight.iter().any(|(h, _)| *h == host);
            if self.win.side.picked_in == here && settled && !self.win.side.picked.is_empty() {
                let shown: std::collections::HashSet<&str> = order.iter().map(|s| s.as_str()).collect();
                self.win.side.picked.retain(|p| shown.contains(p.as_str()));
            }
            let picked: Vec<String> = match self.win.side.picked_in == here && !self.win.side.picked.is_empty() {
                true => self.win.side.picked.clone(),
                false => self.win.side.selected.clone().into_iter().collect(),
            };
            // (In the rows' order: taken as they come.)
            let mut notes = notes.iter().peekable();
            let mut note = |ui: &mut Ui, at: usize| {
                while let Some((_, depth, words, color)) = notes.next_if(|n| n.0 <= at) {
                    ui.horizontal(|ui| {
                        ui.add_space(4.0 + *depth as f32 * 14.0 + 14.0);
                        ui.add(egui::Label::new(RichText::new(words).size(11.5).color(*color)).wrap());
                    });
                }
            };
            for (i, r) in rows.iter().enumerate() {
                note(ui, i);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click_and_drag());
                row_rects.push((rect, r.path.clone()));
                if self.win.side.reveal.as_ref().is_some_and(|(h, p, _)| *h == host && *p == r.path) {
                    ui.scroll_to_rect(rect, Some(Align::Center));
                    self.win.side.reveal = None;
                }
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                // Dragged onto another Files panel, a folder or a terminal:
                // copied there; a row of those picked takes them all.
                if resp.drag_started() {
                    // A folder with something in it picked too: the folder once.
                    let paths = if picked.contains(&r.path) { crate::dragout::outermost(&picked) } else { vec![r.path.clone()] };
                    if !picked.contains(&r.path) {
                        self.win.side.selected = Some(r.path.clone());
                        self.win.side.picked.clear();
                    }
                    self.win.file_drag = Some((host.clone(), paths));
                }
                if r.dir {
                    self.win.drop_dirs.push((rect.intersect(ui.clip_rect()), host.clone(), r.path.clone()));
                }
                if self.win.file_drag.as_ref().is_some_and(|d| d.0 == host && d.1.contains(&r.path)) {
                    ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0_f32, theme::accent()), egui::StrokeKind::Inside);
                }
                let p = ui.painter();
                let selected = picked.contains(&r.path);
                if selected {
                    p.rect_filled(rect, CornerRadius::same(4), theme::tint(theme::accent(), 45));
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
                }
                let x = rect.left() + 4.0 + r.depth as f32 * 14.0;
                if r.dir {
                    icons::paint(p, egui::Rect::from_min_size(pos2(x, rect.top() + 5.0), vec2(12.0, 12.0)), if r.open { Icon::ChevronDown } else { Icon::ChevronRight }, theme::text_faint());
                }
                icons::paint(p, egui::Rect::from_min_size(pos2(x + 14.0, rect.top() + 3.0), vec2(16.0, 16.0)), if r.dir { Icon::Folder } else { Icon::File }, if r.dir { theme::ansi(4) } else { theme::text_faint() });
                let mark = git.as_ref().and_then(|g| g.mark(&r.path, r.dir));
                let name_col = match mark {
                    Some(m) if m != '•' => crate::gitui::mark_color(m),
                    _ if r.dir => theme::text(),
                    _ => theme::text_dim(),
                };
                let label = if r.link { format!("{} ↪", r.name) } else { r.name.clone() };
                let mut name_end = rect.right() - 6.0;
                if !r.dir {
                    let size = human_size(r.size);
                    name_end -= text_width(p, &size, FontId::proportional(11.0)) + 8.0;
                    p.text(pos2(rect.right() - 6.0, rect.center().y), Align2::RIGHT_CENTER, size, FontId::proportional(11.0), theme::text_faint());
                }
                // git's letter, left of the size.
                if let Some(m) = mark {
                    let w = 14.0;
                    p.text(pos2(name_end - w / 2.0, rect.center().y), Align2::CENTER_CENTER, m.to_string(), FontId::monospace(11.5), crate::gitui::mark_color(m));
                    name_end -= w + 2.0;
                    if resp.hovered() {
                        resp.clone().on_hover_text(format!("git: {}", crate::gitui::mark_meaning(m)));
                    }
                }
                text_fit(p, pos2(x + 34.0, rect.center().y), &label, FontId::proportional(13.0), name_col, name_end - (x + 34.0));
                // One click selects (and expands folders); opening a file takes a
                // double-click or the context menu. Ctrl+click picks one more
                // (or one less), Shift+click the rows from the selected one.
                let (ctrl, shift) = (mods.command || mods.ctrl, mods.shift);
                // The range's other end: the one selected, if shown here.
                let anchor = self.win.side.selected.as_ref().and_then(|s| order.iter().position(|p| p == s));
                if resp.clicked() && shift && anchor.is_some() {
                    let (a, b) = (anchor.unwrap_or(0), order.iter().position(|p| *p == r.path).unwrap_or(0));
                    self.win.side.picked = order[a.min(b)..=a.max(b)].to_vec();
                    self.win.side.picked_in = here.clone();
                } else if resp.clicked() && ctrl {
                    if self.win.side.picked_in != here || self.win.side.picked.is_empty() {
                        self.win.side.picked = picked.clone();
                        self.win.side.picked_in = here.clone();
                    }
                    match self.win.side.picked.iter().position(|p| *p == r.path) {
                        Some(i) => {
                            self.win.side.picked.remove(i);
                            // The one selected: one still picked.
                            self.win.side.selected = self.win.side.picked.last().cloned();
                        }
                        None => {
                            self.win.side.picked.push(r.path.clone());
                            self.win.side.selected = Some(r.path.clone());
                        }
                    }
                } else if resp.clicked() || (resp.secondary_clicked() && !picked.contains(&r.path)) {
                    self.win.side.selected = Some(r.path.clone());
                    self.win.side.picked.clear();
                }
                if resp.clicked() && r.dir && !ctrl && !shift {
                    let key = (host.clone(), r.path.clone());
                    if !self.win.side.expanded.remove(&key) {
                        self.win.side.expanded.insert(key);
                        self.win.actions.push(Action::ListDir(host.clone(), r.path.clone()));
                    }
                }
                if resp.double_clicked() {
                    if r.dir {
                        match pane {
                            Some(id) if at_prompt => self.win.actions.push(Action::Run(id, self.cd_in(id, &r.path))),
                            _ => self.win.actions.push(Action::SetRoot(host.clone(), r.path.clone())),
                        }
                    } else {
                        self.win.actions.push(Action::OpenFile(host.clone(), r.path.clone(), 1));
                    }
                }
                let (path, isdir) = (r.path.clone(), r.dir);
                // What a double-click does here: a cd only in a terminal of
                // this host at its prompt; else the folder becomes the root.
                let hover = match (isdir, pane.is_some() && at_prompt) {
                    (true, true) => "click: expand · double-click: cd in the terminal · Ctrl/Shift+click: pick several · drag out of the window: to another app",
                    (true, false) => "click: expand · double-click: make it the root (no terminal of this host at its prompt to cd in) · Ctrl/Shift+click: pick several",
                    _ => "double-click: open in editor · Ctrl/Shift+click: pick several · drag out of the window: to another app",
                };
                let many = picked.len() > 1 && picked.contains(&path);
                resp.on_hover_text(hover).context_menu(|ui| {
                    // Several picked: what is done to them all.
                    if many {
                        self.picked_menu(ui, &host, &picked, pane, &send_to);
                        return;
                    }
                    if !isdir && ui.button("Open in editor").clicked() {
                        self.win.actions.push(Action::OpenFile(host.clone(), path.clone(), 1));
                        ui.close_menu();
                    }
                    if !isdir && ui.button("Blame").on_hover_text("each line with the commit that last changed it").clicked() {
                        self.win.actions.push(Action::Blame(host.clone(), path.clone()));
                        ui.close_menu();
                    }
                    if isdir {
                        if ui.add_enabled(at_prompt, egui::Button::new("cd in terminal")).on_disabled_hover_text("no terminal of this host at its prompt").clicked() {
                            if let Some(id) = pane {
                                self.win.actions.push(Action::Run(id, self.cd_in(id, &path)));
                            }
                            ui.close_menu();
                        }
                        if ui.button("Make this the root").clicked() {
                            self.win.actions.push(Action::SetRoot(host.clone(), path.clone()));
                            ui.close_menu();
                        }
                        if ui.button("New tab here").clicked() {
                            self.win.actions.push(Action::NewTab(host.clone(), Some(path.clone())));
                            ui.close_menu();
                        }
                    }
                    if ui.add_enabled(pane.is_some(), egui::Button::new("Insert path at prompt")).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
                        if let Some(id) = pane {
                            self.win.actions.push(Action::Send(id, format!("{} ", self.quote_in(id, &path)).into_bytes()));
                        }
                        ui.close_menu();
                    }
                    if ui.button("Copy path").clicked() {
                        self.win.actions.push(Action::Copy(path.clone()));
                        ui.close_menu();
                    }
                    ui.separator();
                    {
                        use crate::fileops::{parent_of, FileOpKind};
                        // New ones go into a folder, or beside a file.
                        let into = if isdir { path.clone() } else { parent_of(&path) };
                        for (label, kind) in [("New folder…", FileOpKind::NewFolder), ("New file…", FileOpKind::NewFile)] {
                            if ui.button(label).clicked() {
                                if isdir {
                                    self.win.side.expanded.insert((host.clone(), path.clone()));
                                }
                                self.ask_file_op(kind, &host, &into, true);
                                ui.close_menu();
                            }
                        }
                        if ui.button("Rename…").clicked() {
                            self.ask_file_op(FileOpKind::Rename, &host, &path, isdir);
                            ui.close_menu();
                        }
                        if ui.button("Delete…").clicked() {
                            self.ask_file_op(FileOpKind::Delete, &host, &path, isdir);
                            ui.close_menu();
                        }
                    }
                    // Copies to another host or folder (also by dragging the row).
                    ui.separator();
                    if host != "local" && ui.button("Download").on_hover_text(format!("to {}", crate::transfer::downloads_dir())).clicked() {
                        self.start_transfer(&host, &path, "local", &crate::transfer::downloads_dir());
                        ui.close_menu();
                    }
                    ui.menu_button("Send to", |ui| {
                        if send_to.is_empty() {
                            ui.label(RichText::new("open another host's Files panel or terminal first").size(12.0).color(theme::text_faint()));
                        }
                        for (h, dir, why) in &send_to {
                            if ui.button(format!("{h}:{dir}")).on_hover_text(why).clicked() {
                                self.start_transfer(&host, &path, h, dir);
                                ui.close_menu();
                            }
                        }
                    });
                });
            }
            note(ui, rows.len());
            // The space below the rows: a box dragged there picks the rows it
            // crosses (with Ctrl, more of them); a click there picks none.
            let rest = ui.available_size().max(vec2(0.0, 24.0));
            let (blank, bresp) = ui.allocate_exact_size(vec2(ui.available_width(), rest.y.max(24.0)), Sense::click_and_drag());
            if bresp.clicked() {
                self.win.side.picked.clear();
            }
            // (Where the box started is kept from the rows' top, so that it
            // stays on its rows as they scroll.)
            let origin = ui.min_rect().min;
            if bresp.drag_started() {
                if let Some(at) = bresp.interact_pointer_pos() {
                    let before = if mods.command || mods.ctrl { picked.clone() } else { Vec::new() };
                    self.win.side.band = Some((egui::Pos2::ZERO + (at - origin), mods.command || mods.ctrl, before));
                    self.win.side.picked_in = here.clone();
                }
            }
            // The box ends with the button (wherever it is let go), and with
            // the panel showing another folder.
            let held = ui.input(|i| i.pointer.primary_down());
            if self.win.side.picked_in != here {
                self.win.side.band = None;
            }
            if let (Some((start, _, before)), Some(now)) = (self.win.side.band.clone(), ui.input(|i| i.pointer.latest_pos())) {
                let band = egui::Rect::from_two_pos(origin + start.to_vec2(), now);
                ui.painter().rect(band, CornerRadius::same(2), theme::tint(theme::accent(), 30), Stroke::new(1.0_f32, theme::accent()), egui::StrokeKind::Inside);
                let mut now_picked = before.clone();
                let mut seen: std::collections::HashSet<String> = before.iter().cloned().collect();
                for (r, p) in &row_rects {
                    if r.intersects(band) && seen.insert(p.clone()) {
                        now_picked.push(p.clone());
                    }
                }
                if let Some(last) = now_picked.last() {
                    self.win.side.selected = Some(last.clone());
                }
                self.win.side.picked = now_picked;
            }
            if !held {
                self.win.side.band = None;
            }
            let _ = blank;
            // Ctrl+A over the panel: every row shown; Esc: none.
            if ui.ui_contains_pointer() && !ui.ctx().wants_keyboard_input() {
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                    self.win.side.picked = order.clone();
                    self.win.side.picked_in = here.clone();
                }
                if !self.win.side.picked.is_empty() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    self.win.side.picked.clear();
                }
            }
        });
    }

    /// The menu for several rows picked together.
    pub(in crate::ui_panels) fn picked_menu(&mut self, ui: &mut Ui, host: &str, picked: &[String], pane: Option<usize>, send_to: &[(String, String, String)]) {
        ui.label(RichText::new(format!("{} picked", picked.len())).size(11.5).color(theme::text_faint()));
        if ui.add_enabled(pane.is_some(), egui::Button::new("Insert paths at prompt")).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
            if let Some(id) = pane {
                let line: String = picked.iter().map(|p| format!("{} ", self.quote_in(id, p))).collect();
                self.win.actions.push(Action::Send(id, line.into_bytes()));
            }
            ui.close_menu();
        }
        if ui.button("Copy paths").on_hover_text("one a line").clicked() {
            self.win.actions.push(Action::Copy(picked.join("\n")));
            ui.close_menu();
        }
        ui.separator();
        // A folder with something in it picked too: the folder once.
        let outer = crate::dragout::outermost(picked);
        if ui.button(format!("Delete {}…", outer.len())).clicked() {
            self.ask_delete_many(host, &outer);
            ui.close_menu();
        }
        ui.separator();
        if host != "local" && ui.button(format!("Download {}", outer.len())).on_hover_text(format!("to {}", crate::transfer::downloads_dir())).clicked() {
            for p in &outer {
                self.start_transfer(host, p, "local", &crate::transfer::downloads_dir());
            }
            ui.close_menu();
        }
        ui.menu_button(format!("Send {} to", outer.len()), |ui| {
            if send_to.is_empty() {
                ui.label(RichText::new("open another host's Files panel or terminal first").size(12.0).color(theme::text_faint()));
            }
            for (h, dir, why) in send_to {
                if ui.button(format!("{h}:{dir}")).on_hover_text(why).clicked() {
                    for p in &outer {
                        self.start_transfer(host, p, h, dir);
                    }
                    ui.close_menu();
                }
            }
        });
    }

    /// A path typed in the filter made full: `~` the host's home, `.` and
    /// `..` the folder shown, a Windows host's `\\` as `/`; its own `.` and
    /// `..` taken out, a trailing slash kept (`/a/b/` is what is in b).
    fn full_typed(&self, host: &str, root: &str, typed: &str) -> String {
        let home = self.typed_home(host);
        let mut path = match (typed.strip_prefix('~'), &home) {
            (Some(rest), Some(h)) if !h.is_empty() => format!("{}{rest}", h.trim_end_matches(['/', '\\'])),
            _ if typed.starts_with('.') => format!("{}/{typed}", root.trim_end_matches(['/', '\\'])),
            _ => typed.to_string(),
        };
        if self.host_windows(host) {
            path = path.replace('\\', "/");
        }
        let tidy = tidy_path(&path);
        let last = path.rsplit(['/', '\\']).next().unwrap_or("");
        if (path.ends_with(['/', '\\']) || last == "." || last == "..") && !tidy.ends_with('/') {
            tidy + "/"
        } else {
            tidy
        }
    }

    /// The home a typed `~` is (the host's, as it says).
    fn typed_home(&self, host: &str) -> Option<String> {
        self.model.conns.get(host).and_then(|c| c.home()).or_else(|| (host == "local").then(|| std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default().replace('\\', "/")))
    }

    /// A full path typed in regex mode, as a regex of full paths: as typed,
    /// its `~` and `./` the home and the folder shown (as they are); none
    /// with `..` (no parent in a regex) or the home not known.
    fn typed_regex(&self, host: &str, root: &str, typed: &str) -> Option<String> {
        let lit = |p: &str| regex::escape(p.trim_end_matches(['/', '\\']));
        if let Some(rest) = typed.strip_prefix('~') {
            return self.typed_home(host).filter(|h| !h.is_empty()).map(|h| format!("{}{rest}", lit(&h)));
        }
        match typed.strip_prefix("./").or_else(|| typed.strip_prefix(".\\")) {
            Some(rest) => Some(format!("{}/{rest}", lit(root))),
            None if typed == "." => Some(lit(root)),
            None if typed.starts_with('.') => None,
            None => Some(typed.to_string()),
        }
    }

    /// A path typed: what its host says of it; there, one row, a click on
    /// it or Enter goes there (a folder) or opens it (a file). Not there
    /// (yet, while it is typed): nothing, and Enter left to the names found
    /// (true). `outside` the folder shown, so in none of its names.
    fn ui_go_to(&mut self, ui: &mut Ui, host: &str, full: &str, enter: bool, outside: bool) -> bool {
        let path = tidy_path(full);
        if self.win.side.goto.as_ref().is_none_or(|g| g.host != host || g.path != path) {
            self.win.side.goto = Some(GoTo { host: host.to_string(), path: path.clone(), seen: GoToSeen::Asking, go: false });
            self.request(host, weft_core::agent::Op::Stat { path: path.clone() }, Pending::GoTo { path: path.clone() });
        }
        let seen = self.win.side.goto.as_ref().map(|g| g.seen.clone()).unwrap_or(GoToSeen::Asking);
        let (dir, shown) = match &seen {
            GoToSeen::There(dir, full) => (*dir, full.clone()),
            GoToSeen::Failed(e) => {
                ui.label(RichText::new(format!("{path}: {}", e.lines().last().unwrap_or(e))).size(11.0).color(theme::error()));
                return enter;
            }
            GoToSeen::Asking | GoToSeen::Missing => return enter,
        };
        let place = if outside { "outside this folder" } else { "this path" };
        let word = format!("{place} \u{00b7} click or Enter: {}", if dir { "show it" } else { "open it" });
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
        }
        icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if dir { Icon::Folder } else { Icon::File }, if dir { theme::ansi(4) } else { theme::text_faint() });
        let clip = rect.shrink2(vec2(4.0, 0.0));
        p.with_clip_rect(clip).text(pos2(rect.left() + 26.0, rect.top() + 11.0), Align2::LEFT_CENTER, &shown, FontId::proportional(13.0), theme::text());
        p.with_clip_rect(clip).text(pos2(rect.left() + 26.0, rect.top() + 28.0), Align2::LEFT_CENTER, word, FontId::proportional(11.0), theme::text_faint());
        if resp.clicked() || enter {
            if let Some(g) = self.win.side.goto.as_mut() {
                g.go = true;
            }
            self.go_to_typed();
        }
        ui.add_space(2.0);
        false
    }

    /// The folder of a path typed, read as a shell does: what in it starts
    /// with the rest typed (`works/a/do`: `doc.html` in works/a), as the
    /// names are only the folder's first 20000, nearest first (the files
    /// of a folder deep in a home folder were not among them). A click (or
    /// Enter) on a folder goes on into it in the filter, on a file opens
    /// it. Enter taken (false) when it did.
    fn ui_typed_folder(&mut self, ui: &mut Ui, host: &str, full: &str, enter: bool) -> bool {
        let (dir, start) = match full.ends_with('/') {
            true => (full.trim_end_matches('/').to_string(), String::new()),
            false => (crate::app::parent(full), full.rsplit('/').next().unwrap_or("").to_string()),
        };
        let dir = if dir.is_empty() || dir.ends_with(':') { format!("{dir}/") } else { dir };
        let key = (host.to_string(), dir.clone());
        if self.model.dir_cache.get(&key).is_none_or(|l| l.at.elapsed() > Duration::from_secs(10)) {
            self.list_dir(host, &dir);
        }
        let Some(listing) = self.model.dir_cache.get(&key) else { return enter };
        let fold = |s: &str| s.to_lowercase();
        let want = fold(&start);
        // (The one typed whole is the row above.)
        let found: Vec<(String, bool)> = listing.entries.iter().filter(|e| fold(&e.name).starts_with(&want) && e.name != start).map(|e| (e.name.clone(), e.dir)).collect();
        if found.is_empty() {
            return enter;
        }
        // The filter as typed up to the folder, for going on into one.
        let typed = self.win.side.filter.trim().to_string();
        let mode = self.model.settings.find_mode;
        let head = typed_head(&typed, mode).to_string();
        const MAX: usize = 50;
        ui.label(RichText::new(format!("in {dir}{}", if found.len() > MAX { format!(" \u{00b7} first {MAX} of {}", found.len()) } else { String::new() })).size(11.0).color(theme::text_faint()));
        let mut chosen: Option<(String, bool)> = enter.then(|| found[0].clone());
        for (name, is_dir) in found.iter().take(MAX) {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
            }
            icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if *is_dir { Icon::Folder } else { Icon::File }, if *is_dir { theme::ansi(4) } else { theme::text_faint() });
            let shown = if *is_dir { format!("{name}/") } else { name.clone() };
            p.with_clip_rect(rect).text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, shown, FontId::proportional(13.0), if *is_dir { theme::text() } else { theme::text_dim() });
            if resp.clicked() {
                chosen = Some((name.clone(), *is_dir));
            }
        }
        ui.add_space(4.0);
        match chosen {
            Some((name, true)) => {
                self.win.side.filter = format!("{head}{}/", typed_name(&name, mode, typed_path(&typed).is_some()));
                false
            }
            Some((name, false)) => {
                self.win.side.goto = None;
                self.win.side.filter.clear();
                self.open_file(host, &crate::app::join(&dir, &name), 0);
                false
            }
            None => enter,
        }
    }

    /// The filter's matches under the root (instead of the tree while
    /// typing): with the names under it, or with their full paths when a
    /// path is typed (`full`, made so by `full_typed`).
    pub(in crate::ui_panels) fn ui_find_results(&mut self, ui: &mut Ui, host: &str, root: &str, open_first: bool, full: Option<&str>) {
        let key = (host.to_string(), root.to_string());
        // The names as hidden and git-ignored files are shown now (made
        // the other way, hidden files were still found after they were
        // turned off).
        let shown = (self.model.settings.show_hidden, self.model.settings.show_ignored);
        let index = self.model.find_index.get(&key).filter(|i| i.shown == shown);
        let stale = index.map(|i| i.at.elapsed() > Duration::from_secs(60)).unwrap_or(true);
        if stale && !self.model.find_inflight.contains(&key) {
            self.model.find_inflight.insert(key.clone());
            let req = weft_core::agent::Op::Tree { path: root.to_string(), hidden: shown.0, ignored: shown.1, max: 20000 };
            self.request(host, req, Pending::Tree { root: root.to_string(), shown });
        }
        let Some(index) = self.model.find_index.get(&key).filter(|i| i.shown == shown) else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("indexing names under this folder\u{2026}").size(12.0).color(theme::text_faint()));
            });
            return;
        };
        let typed = self.win.side.filter.trim().to_string();
        let rkey = (host.to_string(), root.to_string(), typed.clone(), self.model.settings.find_mode, index.generation);
        if self.win.find_result.as_ref().map(|r| r.key != rkey).unwrap_or(true) {
            let names = if full.is_some() { &index.full } else { &index.entries };
            let run = |mode, query: &str, case| match find::Matcher::build(mode, query, find::Target::Path, case) {
                Ok(m) => {
                    let (h, t) = find::search(&m, names, 500);
                    (mode, h, t, None)
                }
                Err(e) => (mode, Vec::new(), 0, Some(e)),
            };
            // A full path typed: in regex mode a regex as typed (its `\` and
            // `..` were made a path's first: `C:\x\.*` was `C:/x/.*`), its
            // case as typed (not the home's `C:/Users`). One that is none (a
            // Windows path pasted, `C:\Program Files (x86)\`: \P), or that
            // finds none with a Windows host's `\` in it (`C:\Windows\System32`:
            // \W \S, the names have /): the path as it is. In glob a pattern
            // only with a wildcard (`~/src/*.rs`; `~/[2024]/` a name's).
            let (mode, hits, total, error) = match (full, self.model.settings.find_mode) {
                (Some(f), MatchMode::Regex) => {
                    let as_path = || run(MatchMode::Text, f, None);
                    match self.typed_regex(host, root, &typed) {
                        Some(q) => match run(MatchMode::Regex, &q, Some(typed.chars().any(char::is_uppercase))) {
                            (_, _, _, Some(_)) => as_path(),
                            none @ (_, _, 0, _) if typed.contains('\\') && self.host_windows(host) => Some(as_path()).filter(|r| r.2 > 0).unwrap_or(none),
                            found => found,
                        },
                        None => as_path(),
                    }
                }
                (Some(f), MatchMode::Glob) if !f.contains(['*', '?']) => run(MatchMode::Text, f, None),
                (Some(f), mode) => run(mode, f, None),
                (None, mode) => run(mode, &typed, None),
            };
            self.win.find_result = Some(FindResult { key: rkey, mode, hits, total, error });
        }
        let index = &self.model.find_index[&key];
        let Some(res) = self.win.find_result.as_ref() else { return };
        let (status, color) = match &res.error {
            Some(e) => (e.lines().last().unwrap_or(e).to_string(), theme::error()),
            None => (
                format!(
                    "{} {} \u{00b7} {} names{}{}",
                    res.total,
                    if res.total == 1 { "match" } else { "matches" },
                    index.entries.len(),
                    if index.truncated { " (first 20000)" } else { "" },
                    if res.total > res.hits.len() { " \u{00b7} first 500 shown" } else { "" }
                ) + if res.mode != res.key.3 { " \u{00b7} found as the path it is" } else { "" },
                theme::text_faint(),
            ),
        };
        ui.label(RichText::new(status).size(11.0).color(color));
        // Folders it could not read (no permission): their names not found,
        // said (they were left out with nothing said).
        if index.unread_n > 0 {
            let first: Vec<String> = index.unread.iter().map(|(rel, _)| if rel.is_empty() { ".".to_string() } else { rel.clone() }).collect();
            let more = index.unread_n.saturating_sub(first.len());
            let words = format!("could not read {} {}: {}{}", index.unread_n, if index.unread_n == 1 { "folder" } else { "folders" }, first.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if index.unread_n > 3 { ", \u{2026}" } else { "" });
            let tip = index.unread.iter().map(|(rel, why)| format!("{}: {why}", if rel.is_empty() { "." } else { rel })).collect::<Vec<_>>().join("\n") + &if more > 0 { format!("\n\u{2026} and {more} more") } else { String::new() };
            ui.label(RichText::new(words).size(11.0).color(theme::warn())).on_hover_text(tip);
        }
        let selected = self.win.side.selected.clone();
        let mut select: Option<String> = None;
        let mut open: Option<(String, bool)> = None;
        let mut menu: Option<(String, bool, &'static str)> = None;
        if open_first {
            if let Some((i, _)) = res.hits.first() {
                let (rel, dir) = &index.entries[*i];
                open = Some((join(root, rel), *dir));
            }
        }
        let can_insert = self.pane_of(host).is_some();
        ScrollArea::vertical().id_salt("find-results").auto_shrink([false, false]).show_rows(ui, 22.0, res.hits.len(), |ui, range| {
            for (i, pos) in &res.hits[range] {
                let (rel, dir) = &index.entries[*i];
                let abs = join(root, rel);
                let shift = if full.is_some() { abs.chars().count() - rel.chars().count() } else { 0 };
                let shifted: Vec<usize>;
                let pos = if shift > 0 {
                    shifted = pos.iter().filter(|&&k| k >= shift).map(|k| k - shift).collect();
                    &shifted
                } else {
                    pos
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                let p = ui.painter();
                if selected.as_deref() == Some(abs.as_str()) {
                    p.rect_filled(rect, CornerRadius::same(4), theme::tint(theme::accent(), 45));
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
                }
                icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if *dir { Icon::Folder } else { Icon::File }, if *dir { theme::ansi(4) } else { theme::text_faint() });
                // Name first, then its folder; matched characters in the accent color.
                let chars: Vec<char> = rel.chars().collect();
                let name_at = chars.iter().rposition(|&c| c == '/').map(|k| k + 1).unwrap_or(0);
                let mut job = LayoutJob::default();
                let put = |job: &mut LayoutJob, range: std::ops::Range<usize>, base: Color32, size: f32| {
                    for (c, of) in weft_core::shown_chars(&chars[range.clone()]) {
                        let hit = (of.start + range.start..of.end + range.start).any(|k| pos.contains(&k));
                        let fmt = egui::TextFormat { font_id: FontId::proportional(size), color: if hit { theme::accent() } else { base }, underline: if hit { Stroke::new(1.0_f32, theme::accent()) } else { Stroke::NONE }, ..Default::default() };
                        job.append(&c.to_string(), 0.0, fmt);
                    }
                };
                put(&mut job, name_at..chars.len(), if *dir { theme::text() } else { theme::text_dim() }, 13.0);
                if name_at > 0 {
                    job.append("   ", 0.0, egui::TextFormat { font_id: FontId::proportional(11.0), ..Default::default() });
                    put(&mut job, 0..name_at - 1, theme::text_faint(), 11.0);
                }
                let galley = ui.fonts(|f| f.layout_job(job));
                ui.painter().with_clip_rect(rect).galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, theme::text());
                if resp.clicked() {
                    select = Some(abs.clone());
                }
                if resp.double_clicked() {
                    open = Some((abs.clone(), *dir));
                }
                let (abs_m, dir_m) = (abs.clone(), *dir);
                resp.on_hover_text(if *dir { "double-click: show in the tree" } else { "double-click: open in editor" }).context_menu(|ui| {
                    for (label, act) in [("Open in editor", "open"), ("Show in the tree", "reveal"), ("Insert path at prompt", "insert"), ("Copy path", "copy")] {
                        // (Insert: into a terminal of this host only.)
                        let on = act != "insert" || can_insert;
                        if (act != "open" || !dir_m) && ui.add_enabled(on, egui::Button::new(label)).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
                            menu = Some((abs_m.clone(), dir_m, act));
                            ui.close_menu();
                        }
                    }
                });
            }
        });
        if let Some(s) = select {
            self.win.side.selected = Some(s);
        }
        match open {
            Some((path, false)) => self.win.actions.push(Action::OpenFile(host.to_string(), path, 1)),
            Some((path, true)) => self.reveal(host, root, &path),
            None => {}
        }
        if let Some((path, dir, act)) = menu {
            match act {
                "open" => self.win.actions.push(Action::OpenFile(host.to_string(), path, 1)),
                "reveal" => self.reveal(host, root, &path),
                "insert" => {
                    if let Some(id) = self.pane_of(host) {
                        let q = self.quote_in(id, &path);
                        self.win.actions.push(Action::Send(id, format!("{q} ").into_bytes()));
                    }
                }
                _ => self.win.actions.push(Action::Copy(path)),
            }
            let _ = dir;
        }
    }

    /// Clear the filter and show `path` in the tree: its folders expanded, it selected.
    pub(in crate::ui_panels) fn reveal(&mut self, host: &str, root: &str, path: &str) {
        let rel = path.strip_prefix(root).unwrap_or(path).trim_start_matches('/');
        let mut acc = root.to_string();
        let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        let is_dir = self.model.find_index.get(&(host.to_string(), root.to_string())).and_then(|i| i.entries.iter().find(|e| e.0 == rel)).map(|e| e.1).unwrap_or(false);
        let n = if is_dir { parts.len() } else { parts.len().saturating_sub(1) };
        for part in &parts[..n] {
            acc = join(&acc, part);
            self.win.side.expanded.insert((host.to_string(), acc.clone()));
            self.win.actions.push(Action::ListDir(host.to_string(), acc.clone()));
        }
        self.win.side.selected = Some(path.to_string());
        self.win.side.reveal = Some((host.to_string(), path.to_string(), std::time::Instant::now()));
        self.win.side.filter.clear();
    }

    // ---- editor -----------------------------------------------------------------------
}

/// A path typed in the filter, not a name looked for: `/…`, `~`, `~/…`,
/// `C:\…` or `C:/…`, `\\server\…`, and the folder shown's `.`, `..`,
/// `./…`, `../…`.
fn typed_path(q: &str) -> Option<String> {
    let q = q.trim();
    let b = q.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\');
    let from = |p: &str| q == p || q.starts_with(&format!("{p}/")) || q.starts_with(&format!("{p}\\"));
    (q.starts_with('/') || from("~") || from(".") || from("..") || drive || q.starts_with("\\\\")).then(|| q.to_string())
}

/// What is a pattern's in a match mode, not a name's: glob's (no ( ) +),
/// regex's; text and fuzzy have none but * and ?, in no Windows name (a
/// wildcard typed anyway).
fn pattern_chars(mode: MatchMode) -> &'static str {
    match mode {
        MatchMode::Glob => "*?[]{}",
        MatchMode::Regex => "*?[]{}()|^$+",
        MatchMode::Text | MatchMode::Fuzzy => "*?",
    }
}

/// Whether a \ escapes the character after it, as glob's and regex's do
/// (text and fuzzy have no escape: a \ is a Windows path's there).
fn escapes(mode: MatchMode) -> bool {
    matches!(mode, MatchMode::Glob | MatchMode::Regex)
}

/// A path in the folder shown typed as one (`works/a/doc.html`, a folder
/// and on): not a pattern of the match mode (glob's `*.rs`, regex's
/// `a|b`), so `Program Files (x86)/`, `C++/` are paths but in regex. One
/// escaped as the mode does (`Program Files \(x86\)/` in regex, `\[1\]` in
/// glob) is the character itself; regex's `\d`, `\b` are a pattern's.
fn rel_path(q: &str, mode: MatchMode) -> Option<String> {
    let special = pattern_chars(mode);
    let mut path = String::new();
    let mut cs = q.trim().chars();
    while let Some(c) = cs.next() {
        match c {
            '\\' if escapes(mode) => match cs.next() {
                Some(n) if mode == MatchMode::Glob || !n.is_alphanumeric() => path.push(n),
                _ => return None,
            },
            c if special.contains(c) => return None,
            c => path.push(c),
        }
    }
    (path.contains(['/', '\\']) && !path.starts_with(['/', '\\'])).then_some(path)
}

/// The filter as typed up to its last folder (an escaping \ is none), to
/// go on into one from.
fn typed_head(q: &str, mode: MatchMode) -> &str {
    let esc = escapes(mode) && typed_path(q).is_none();
    let (mut end, mut cs) = (0, q.char_indices());
    while let Some((i, c)) = cs.next() {
        match c {
            '\\' if esc => {
                cs.next();
            }
            '/' | '\\' => end = i + 1,
            _ => {}
        }
    }
    &q[..end]
}

/// A name put in the filter as a path's: escaped where the mode takes it
/// for a pattern (a full path typed is no pattern).
fn typed_name(name: &str, mode: MatchMode, full: bool) -> String {
    match escapes(mode) && !full {
        true => name.chars().fold(String::new(), |mut s, c| {
            if c == '\\' || pattern_chars(mode).contains(c) {
                s.push('\\');
            }
            s.push(c);
            s
        }),
        false => name.to_string(),
    }
}

/// A full path in the folder shown (or it): matched among its names.
fn under(full: &str, root: &str, windows: bool) -> bool {
    let (f, r) = (tidy_path(full), tidy_path(root));
    let (f, r) = if windows { (f.to_lowercase(), r.to_lowercase()) } else { (f, r) };
    f == r || f.starts_with(&format!("{}/", r.trim_end_matches('/')))
}

/// A path with its `.` and `..` taken out and no trailing slash, its root
/// (`/`, `C:/`, `//server`) kept: `/a/./b/../c/` is `/a/c`; `..` past the
/// root stays at the root, as a shell's `cd`.
fn tidy_path(p: &str) -> String {
    let b = p.as_bytes();
    let (root, rest) = if b.len() >= 2 && b[1] == b':' {
        (format!("{}/", &p[..2]), p[2..].trim_start_matches('/'))
    } else if let Some(rest) = p.strip_prefix("//") {
        ("//".to_string(), rest)
    } else if let Some(rest) = p.strip_prefix('/') {
        ("/".to_string(), rest)
    } else {
        (String::new(), p)
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                // (A share's server name is not a folder to leave.)
                if parts.len() > usize::from(root == "//") {
                    parts.pop();
                }
            }
            s => parts.push(s),
        }
    }
    format!("{root}{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_path_is_tidied() {
        assert_eq!(tidy_path("/home/A/B/C/"), "/home/A/B/C");
        assert_eq!(tidy_path("/home/A/./B/../C"), "/home/A/C");
        assert_eq!(tidy_path("/home/../.."), "/");
        assert_eq!(tidy_path("/"), "/");
        assert_eq!(tidy_path("C:/Users/me/../you/"), "C:/Users/you");
        assert_eq!(tidy_path("C:/.."), "C:/");
        assert_eq!(tidy_path("//server/share/../.."), "//server");
        for q in ["/x", "~", "~/x", "..", "../x", ".", "./x", "..\\x", "C:\\x", "c:/x", "\\\\srv\\x"] {
            assert!(typed_path(q).is_some(), "{q}");
        }
        for q in ["main", "src/main", ".git", "..x", "~x", "C:x"] {
            assert!(typed_path(q).is_none(), "{q}");
        }
        // A path in the folder: what is no pattern in the mode.
        for q in ["works/A/B", "Program Files (x86)/x", "C++/src/", "[2024]/a", "a$/b^"] {
            assert!(rel_path(q, MatchMode::Text).is_some() && rel_path(q, MatchMode::Fuzzy).is_some(), "{q}");
        }
        assert!(rel_path("Program Files (x86)/x", MatchMode::Glob).is_some() && rel_path("C++/src", MatchMode::Glob).is_some());
        assert!(rel_path("src/*.rs", MatchMode::Glob).is_none() && rel_path("[2024]/a", MatchMode::Glob).is_none());
        assert!(rel_path("a|b/c", MatchMode::Regex).is_none() && rel_path("C++/src", MatchMode::Regex).is_none());
        // Escaped as the mode does: the character itself; regex's \d a pattern.
        assert_eq!(rel_path("Program Files \\(x86\\)/x", MatchMode::Regex).as_deref(), Some("Program Files (x86)/x"));
        assert_eq!(rel_path("C\\+\\+/src/main\\.rs", MatchMode::Regex).as_deref(), Some("C++/src/main.rs"));
        assert_eq!(rel_path("\\[2024\\]/a", MatchMode::Glob).as_deref(), Some("[2024]/a"));
        assert!(rel_path("works\\d+/x", MatchMode::Regex).is_none() && rel_path("a/b\\", MatchMode::Regex).is_none());
        // A \ in text and fuzzy: a Windows path's.
        assert_eq!(rel_path("works\\A\\B", MatchMode::Fuzzy).as_deref(), Some("works\\A\\B"));
        // Going on into a folder: after the last folder typed, the name escaped.
        assert_eq!(typed_head("p \\(x\\)/a\\(", MatchMode::Regex), "p \\(x\\)/");
        assert_eq!(typed_head("works\\A\\b", MatchMode::Fuzzy), "works\\A\\");
        assert_eq!(typed_head("C:\\x\\y", MatchMode::Regex), "C:\\x\\");
        assert_eq!(typed_name("q (y)+", MatchMode::Regex, false), "q \\(y\\)\\+");
        assert_eq!(typed_name("[1] (y)", MatchMode::Glob, false), "\\[1\\] (y)");
        assert_eq!(typed_name("q (y)", MatchMode::Regex, true), "q (y)");
        assert_eq!(typed_name("q (y)", MatchMode::Fuzzy, false), "q (y)");
        assert!(rel_path("sub/*.txt", MatchMode::Fuzzy).is_none() && rel_path("main", MatchMode::Text).is_none() && rel_path("/abs", MatchMode::Text).is_none());
    }
}
