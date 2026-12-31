//! The Files panel's tree: its rows flattened from the folders already
//! listed, drawn, clicked, dragged, picked together.

use super::*;
use crate::gitui::FolderGit;

struct TRow {
    depth: usize,
    name: String,
    path: String,
    dir: bool,
    link: bool,
    size: u64,
    open: bool,
}

/// An open folder's words in place of what is in it (before the row of
/// that index): it is being read, could not be (why: it showed nothing, as
/// if empty), or is empty.
struct Note {
    at: usize,
    depth: usize,
    words: String,
    color: Color32,
}

/// The visible tree, flattened from the local cache; and the folders to
/// list for it.
#[derive(Default)]
struct Tree {
    rows: Vec<TRow>,
    notes: Vec<Note>,
    want: Vec<String>,
}

impl Tree {
    fn note(&mut self, depth: usize, words: String, color: Color32) {
        self.notes.push(Note { at: self.rows.len(), depth, words, color });
    }

    fn walk(&mut self, app: &App, host: &str, dir: &str, depth: usize, filter: &find::TextFilter) {
        let key = (host.to_string(), dir.to_string());
        // Since when it is being listed: said a moment after (a quick
        // one, this PC's, does not flash it).
        let since = egui::Id::new(("files-listing", host, dir));
        match app.model.files.listed.get(&key) {
            None => {
                self.want.push(dir.to_string());
                let at = app.model.ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(since, std::time::Instant::now));
                if depth > 0 && at.elapsed() >= Duration::from_millis(300) {
                    self.note(depth, "listing\u{2026}".into(), theme::text_faint());
                } else if depth > 0 {
                    app.model.ctx.request_repaint_after(Duration::from_millis(300));
                }
            }
            Some(l) => {
                app.model.ctx.data_mut(|d| d.remove::<std::time::Instant>(since));
                if l.at.elapsed() > Duration::from_secs(30) {
                    self.want.push(dir.to_string());
                }
                if depth > 0 {
                    if let Some(e) = &l.error {
                        self.note(depth, e.clone(), theme::error());
                    } else if l.entries.is_empty() {
                        self.note(depth, "empty".into(), theme::text_faint());
                    }
                }
                for e in &l.entries {
                    let path = join(dir, &e.name);
                    let open = e.dir && app.win.side.expanded.contains(&(host.to_string(), path.clone()));
                    let matches = filter.hit(&e.name);
                    if matches || open {
                        self.rows.push(TRow { depth, name: e.name.clone(), path: path.clone(), dir: e.dir, link: e.link, size: e.size, open });
                    }
                    if open && depth < 12 {
                        self.walk(app, host, &path, depth + 1, filter);
                    }
                }
            }
        }
    }
}

/// The tree as shown this frame, for its rows.
pub(super) struct FilesView {
    pub host: String,
    /// The host and folder shown.
    here: (String, String),
    /// The rows' paths in order, for a Shift+click's range and a box's rows.
    order: Vec<String>,
    /// What a drag, Download, Send to, Copy paths, Delete take.
    pub picked: Vec<String>,
    /// This host's terminal, and is it at its prompt.
    pub pane: Option<usize>,
    pub at_prompt: bool,
    pub send_to: Vec<(String, String, String)>,
    /// git's word on each row: what changed (a folder: something in it).
    git: Option<FolderGit>,
    mods: egui::Modifiers,
}

/// The words due before the row `at`, under their folder.
fn draw_notes(ui: &mut Ui, notes: &mut std::iter::Peekable<std::slice::Iter<Note>>, at: usize) {
    while let Some(n) = notes.next_if(|n| n.at <= at) {
        ui.horizontal(|ui| {
            ui.add_space(4.0 + n.depth as f32 * 14.0 + 14.0);
            ui.add(egui::Label::new(RichText::new(&n.words).size(11.5).color(n.color)).wrap());
        });
    }
}

impl App {
    pub(super) fn files_tree(&mut self, ui: &mut Ui, host: String, root: String) {
        // (Not found in a while, or something typed since: no longer scrolled to.)
        if self.win.side.reveal.as_ref().is_some_and(|r| r.2.elapsed() > Duration::from_secs(15) || !self.win.side.filter.is_empty()) {
            self.win.side.reveal = None;
        }
        let filter = find::TextFilter::new(&self.win.side.filter);
        let mut tree = Tree::default();
        tree.walk(self, &host, &root, 0, &filter);
        let Tree { rows, notes, want } = tree;
        for w in want {
            self.list_dir(&host, &w);
        }
        let loading = self.model.files.listing.contains(&(host.clone(), root.clone())) && !self.model.files.listed.contains_key(&(host.clone(), root.clone()));
        let root_error = self.model.files.listed.get(&(host.clone(), root.clone())).and_then(|l| l.error.clone());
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
            let git = self.git_status_at(&host, &root);
            if let Some(g) = &git {
                self.files_branch(ui, &g.status);
            }
            let order: Vec<String> = rows.iter().map(|r| r.path.clone()).collect();
            let mods = ui.input(|i| i.modifiers);
            // Picked together (in this panel, of the rows it shows: folded
            // away, renamed or deleted ones drop out): what a drag,
            // Download, Send to, Copy paths, Delete take. None: the one
            // selected.
            let here = (host.clone(), root.clone());
            let settled = self.win.side.filter.is_empty() && !rows.is_empty() && !self.model.files.listing.iter().any(|(h, _)| *h == host);
            if self.win.side.picked_in == here && settled && !self.win.side.picked.is_empty() {
                let shown: std::collections::HashSet<&str> = order.iter().map(|s| s.as_str()).collect();
                self.win.side.picked.retain(|p| shown.contains(p.as_str()));
            }
            let picked: Vec<String> = match self.win.side.picked_in == here && !self.win.side.picked.is_empty() {
                true => self.win.side.picked.clone(),
                false => self.win.side.selected.clone().into_iter().collect(),
            };
            let v = FilesView { host, here, order, picked, pane, at_prompt, send_to, git, mods };
            let mut row_rects: Vec<(egui::Rect, String)> = Vec::new();
            // (In the rows' order: taken as they come.)
            let mut notes = notes.iter().peekable();
            for (i, r) in rows.iter().enumerate() {
                draw_notes(ui, &mut notes, i);
                row_rects.push((self.files_row(ui, &v, r), r.path.clone()));
            }
            draw_notes(ui, &mut notes, rows.len());
            self.files_band(ui, &v, &row_rects);
            self.files_pick_keys(ui, &v);
        });
    }

    /// The branch, and how much changed: a click shows the changes.
    fn files_branch(&mut self, ui: &mut Ui, st: &weft_core::git::Status) {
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

    /// A row: drawn, dragged, clicked, its menu. Where it is.
    fn files_row(&mut self, ui: &mut Ui, v: &FilesView, r: &TRow) -> egui::Rect {
        let FilesView { host, picked, pane, at_prompt, .. } = v;
        let (pane, at_prompt) = (*pane, *at_prompt);
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click_and_drag());
        if self.win.side.reveal.as_ref().is_some_and(|(h, p, _)| h == host && *p == r.path) {
            ui.scroll_to_rect(rect, Some(Align::Center));
            self.win.side.reveal = None;
        }
        if !ui.is_rect_visible(rect) {
            return rect;
        }
        // Dragged onto another Files panel, a folder or a terminal:
        // copied there; a row of those picked takes them all.
        if resp.drag_started() {
            // A folder with something in it picked too: the folder once.
            let paths = if picked.contains(&r.path) { crate::dragout::outermost(picked) } else { vec![r.path.clone()] };
            if !picked.contains(&r.path) {
                self.win.side.selected = Some(r.path.clone());
                self.win.side.picked.clear();
            }
            self.win.file_drag = Some((host.clone(), paths));
        }
        if r.dir {
            self.win.drop_dirs.push((rect.intersect(ui.clip_rect()), host.clone(), r.path.clone()));
        }
        if self.win.file_drag.as_ref().is_some_and(|d| d.0 == *host && d.1.contains(&r.path)) {
            ui.painter().rect_stroke(rect, CornerRadius::same(4), Stroke::new(1.0_f32, theme::accent()), egui::StrokeKind::Inside);
        }
        draw_row(ui, v, r, rect, &resp);
        self.files_row_clicked(v, r, &resp);
        // What a double-click does here: a cd only in a terminal of
        // this host at its prompt; else the folder becomes the root.
        let hover = match (r.dir, pane.is_some() && at_prompt) {
            (true, true) => "click: expand · double-click: cd in the terminal · Ctrl/Shift+click: pick several · drag out of the window: to another app",
            (true, false) => "click: expand · double-click: make it the root (no terminal of this host at its prompt to cd in) · Ctrl/Shift+click: pick several",
            _ => "double-click: open in editor · Ctrl/Shift+click: pick several · drag out of the window: to another app",
        };
        let many = picked.len() > 1 && picked.contains(&r.path);
        resp.on_hover_text(hover).context_menu(|ui| {
            // Several picked: what is done to them all.
            if many {
                self.picked_menu(ui, host, picked, pane, &v.send_to);
            } else {
                self.files_row_menu(ui, v, &r.path, r.dir);
            }
        });
        rect
    }

    /// One click selects (and expands folders); opening a file takes a
    /// double-click or the context menu. Ctrl+click picks one more (or one
    /// less), Shift+click the rows from the selected one.
    fn files_row_clicked(&mut self, v: &FilesView, r: &TRow, resp: &egui::Response) {
        let FilesView { host, here, order, picked, mods, .. } = v;
        let (ctrl, shift) = (mods.command || mods.ctrl, mods.shift);
        // The range's other end: the one selected, if shown here.
        let anchor = self.win.side.selected.as_ref().and_then(|s| order.iter().position(|p| p == s));
        if resp.clicked() && shift && anchor.is_some() {
            let (a, b) = (anchor.unwrap_or(0), order.iter().position(|p| *p == r.path).unwrap_or(0));
            self.win.side.picked = order[a.min(b)..=a.max(b)].to_vec();
            self.win.side.picked_in = here.clone();
        } else if resp.clicked() && ctrl {
            if self.win.side.picked_in != *here || self.win.side.picked.is_empty() {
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
                match v.pane {
                    Some(id) if v.at_prompt => self.win.actions.push(Action::Run(id, self.cd_in(id, &r.path))),
                    _ => self.win.actions.push(Action::SetRoot(host.clone(), r.path.clone())),
                }
            } else {
                self.win.actions.push(Action::OpenFile(host.clone(), r.path.clone(), 0));
            }
        }
    }

    /// The space below the rows: a box dragged there picks the rows it
    /// crosses (with Ctrl, more of them); a click there picks none.
    fn files_band(&mut self, ui: &mut Ui, v: &FilesView, row_rects: &[(egui::Rect, String)]) {
        let FilesView { here, picked, mods, .. } = v;
        let rest = ui.available_size().max(vec2(0.0, 24.0));
        let (_, bresp) = ui.allocate_exact_size(vec2(ui.available_width(), rest.y.max(24.0)), Sense::click_and_drag());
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
        if self.win.side.picked_in != *here {
            self.win.side.band = None;
        }
        if let (Some((start, _, before)), Some(now)) = (self.win.side.band.clone(), ui.input(|i| i.pointer.latest_pos())) {
            let band = egui::Rect::from_two_pos(origin + start.to_vec2(), now);
            ui.painter().rect(band, CornerRadius::same(2), theme::tint(theme::accent(), 30), Stroke::new(1.0_f32, theme::accent()), egui::StrokeKind::Inside);
            let mut now_picked = before.clone();
            let mut seen: std::collections::HashSet<String> = before.iter().cloned().collect();
            for (r, p) in row_rects {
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
    }

    /// Ctrl+A over the panel: every row shown; Esc: none.
    fn files_pick_keys(&mut self, ui: &Ui, v: &FilesView) {
        if ui.ui_contains_pointer() && !ui.ctx().wants_keyboard_input() {
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) {
                self.win.side.picked = v.order.clone();
                self.win.side.picked_in = v.here.clone();
            }
            if !self.win.side.picked.is_empty() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.win.side.picked.clear();
            }
        }
    }
}

fn draw_row(ui: &Ui, v: &FilesView, r: &TRow, rect: egui::Rect, resp: &egui::Response) {
    let p = ui.painter();
    let selected = v.picked.contains(&r.path);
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
    let mark = v.git.as_ref().and_then(|g| g.mark(&r.path, r.dir));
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
}
