//! The Git tab's list of changes: each group's title, then its files, with
//! what can be done to each.

use super::*;
use crate::diffview::DiffSpec;

/// What was asked in the list this frame.
#[derive(Default)]
struct Asked {
    act: Option<Act>,
    /// A file's changes to show.
    show: Option<DiffSpec>,
    /// A file to open.
    open: Option<String>,
}

/// The groups' rows: each one's title (None), then its files.
struct Rows<'a> {
    groups: &'a [Group; 4],
    rows: Vec<(usize, Option<usize>)>,
}

impl Rows<'_> {
    fn new(groups: &[Group; 4]) -> Rows<'_> {
        let rows = groups.iter().enumerate().filter(|(_, g)| !g.files.is_empty()).flat_map(|(gi, g)| std::iter::once((gi, None)).chain((0..g.files.len()).map(move |i| (gi, Some(i))))).collect();
        Rows { groups, rows }
    }

    /// The file of a row (not a title's), and is it in the staged group.
    fn file(&self, r: usize) -> Option<(&FileStatus, bool)> {
        let (gi, i) = self.rows[r];
        Some((&self.groups[gi].files[i?], self.groups[gi].staged))
    }

    /// Its changes to show (a folder: none).
    fn spec(&self, r: usize) -> Option<DiffSpec> {
        self.file(r).filter(|(f, _)| !f.path.ends_with('/')).map(|(f, staged)| diff_spec_of(f, staged))
    }

    /// What the keys' place is kept by.
    fn key(&self, r: usize) -> Option<(String, bool)> {
        self.file(r).map(|(f, staged)| (f.path.clone(), staged))
    }
}

/// Out of what is staged, the change kept. (A rename's both paths: one
/// alone leaves half of it.)
fn unstage(f: &FileStatus) -> Act {
    let mut a = words(&["reset", "-q", "--"]);
    a.extend(std::iter::once(f.path.clone()).chain(f.from.clone()));
    (format!("unstage {}", f.path), a, None)
}

/// (-A: one both sides of a conflict deleted is staged gone.)
fn stage(what: &str, f: &FileStatus) -> Act {
    (format!("{what} {}", f.path), words(&["add", "-A", "--", &f.path]), None)
}

impl App {
    pub(super) fn git_changes(&mut self, ui: &mut Ui, v: &Here, groups: &[Group; 4], act: Option<Act>) {
        let &Here { host, top, .. } = v;
        let mut a = Asked { act, ..Default::default() };
        let list_h = ui.available_height().max(80.0);
        // The diff in sight: its file marked in the list.
        let in_sight = self.win.editor.tabs.get(self.win.editor.active).filter(|t| self.win.editor.visible && self.model.docs[t.doc].host == host).and_then(|t| t.diff.as_ref()).filter(|d| d.top == top).map(|d| d.spec.clone());
        // Only the rows in sight drawn (twenty thousand changes held the
        // window).
        let rows = Rows::new(groups);
        let row_h = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
        let list_id = egui::Id::new(("git-files-list", host, top));
        let has_keys = ui.memory(|m| m.has_focus(list_id));
        let to_row = self.git_list_keys(ui, v, &rows, in_sight.as_ref(), list_id, &mut a);
        let mut area = ScrollArea::vertical().id_salt("git-files").max_height(list_h).auto_shrink([false, true]);
        if let Some(o) = to_row.and_then(|r| into_view(r, self.win.git.files_view, self.win.git.files_view_h, row_h)) {
            area = area.vertical_scroll_offset(o);
        }
        let mut view = self.win.git.files_view;
        let out = area.show_rows(ui, row_h - ui.spacing().item_spacing.y, rows.rows.len(), |ui, range| {
            view = (range.start, range.end);
            for r in range {
                match rows.file(r) {
                    Some((f, staged)) => self.git_file_row(ui, v, (f, staged), in_sight.as_ref(), list_id, &mut a),
                    None => {
                        let g = &groups[rows.rows[r].0];
                        ui.label(RichText::new(format!("{} ({})", g.title, g.files.len())).size(11.5).strong().color(theme::text_dim()));
                    }
                }
            }
        });
        // The list takes the keyboard (focusable, not in the way of clicks);
        // a line around it says it has it.
        ui.interact(out.inner_rect, list_id, egui::Sense::focusable_noninteractive());
        if has_keys {
            ui.painter().rect_stroke(out.inner_rect, 3.0, egui::Stroke::new(1.0_f32, theme::tint(theme::accent(), 120)), egui::StrokeKind::Inside);
        }
        (self.win.git.files_view, self.win.git.files_view_h) = (view, out.inner_rect.height());
        if let Some((what, args, input)) = a.act {
            self.git_run(host, top, &what, args, input);
        }
        if let Some(spec) = a.show {
            self.open_diff(host, top, spec, true);
        }
        if let Some(p) = a.open {
            self.open_file(host, &format!("{}/{}", top.trim_end_matches('/'), p), 0);
        }
    }

    /// The keys, once the list has the keyboard (a click in it): ↑ ↓ show
    /// the next file's changes, Space stages or unstages it, Enter opens
    /// it. The row gone to.
    fn git_list_keys(&mut self, ui: &mut Ui, v: &Here, rows: &Rows, in_sight: Option<&DiffSpec>, list_id: egui::Id, a: &mut Asked) -> Option<usize> {
        let file_rows: Vec<usize> = (0..rows.rows.len()).filter(|&r| rows.file(r).is_some()).collect();
        let cur = file_rows.iter().position(|&r| rows.spec(r).is_some_and(|s| Some(&s) == in_sight)).or_else(|| {
            let c = self.win.git.files_cursor.clone()?;
            file_rows.iter().position(|&r| rows.key(r).as_ref() == Some(&c)).or_else(|| file_rows.iter().position(|&r| rows.key(r).is_some_and(|k| k.0 == c.0)))
        });
        let at = cur.and_then(|c| file_rows.get(c)).and_then(|&r| rows.file(r));
        let page = self.win.git.files_view.1.saturating_sub(self.win.git.files_view.0).saturating_sub(2);
        let behind = self.win.esc_windows != 0;
        match list_key(ui, list_id, page, behind)? {
            ListKey::Enter => a.open = at.map(|(f, _)| f.path.clone()),
            ListKey::Space if v.busy.is_none() => {
                if let Some((f, staged)) = at {
                    a.act = Some(if staged { unstage(f) } else { stage("stage", f) });
                }
            }
            k => {
                let r = file_rows[list_to(cur, file_rows.len(), k)?];
                a.show = rows.spec(r);
                self.win.git.files_cursor = rows.key(r);
                return Some(r);
            }
        }
        None
    }

    /// A file: its mark, its name, its buttons.
    fn git_file_row(&mut self, ui: &mut Ui, v: &Here, (f, staged_list): (&FileStatus, bool), in_sight: Option<&DiffSpec>, list_id: egui::Id, a: &mut Asked) {
        let m = if staged_list { f.index } else { f.mark() };
        let folder = f.path.ends_with('/');
        let spec = diff_spec_of(f, staged_list);
        let shown = in_sight == Some(&spec);
        ui.horizontal(|ui| {
            ui.label(RichText::new(m.to_string()).monospace().color(mark_color(m))).on_hover_text(mark_meaning(m));
            let name = match &f.from {
                Some(from) => format!("{from} → {}", f.path),
                None => f.path.clone(),
            };
            let tip = if folder { "a folder git does not track yet (+ adds all in it)" } else { "click: its changes, in a tab · double-click: open it" };
            let r = ui.selectable_label(shown, RichText::new(weft_core::shown(&name)).size(12.5)).on_hover_text(tip);
            if r.clicked() {
                ui.memory_mut(|m| m.request_focus(list_id));
                self.win.git.files_cursor = Some((f.path.clone(), staged_list));
            }
            if r.clicked() && !folder {
                a.show = Some(spec);
            }
            if r.double_clicked() && !folder {
                a.open = Some(f.path.clone());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if v.busy.is_some() {
                    return;
                }
                if staged_list {
                    if ui.small_button("−").on_hover_text("unstage: keep the change, not staged").clicked() {
                        a.act = Some(unstage(f));
                    }
                } else if f.conflict {
                    self.git_resolve_buttons(ui, v, f, a);
                } else {
                    // Discard: not for a folder (another repository in it,
                    // files git would not say it took), nor a submodule (its
                    // own commits: in it, in a terminal).
                    if !folder && !f.submodule {
                        self.git_discard_button(ui, v, f, a);
                    }
                    if ui.small_button("+").on_hover_text("stage it for the next commit").clicked() {
                        a.act = Some(stage("stage", f));
                    }
                }
            });
        });
    }

    /// Throw a change away: at a second press.
    fn git_discard_button(&mut self, ui: &mut Ui, v: &Here, f: &FileStatus, a: &mut Asked) {
        let top = v.top;
        let armed = self.win.git.discard.as_ref().is_some_and(|(t, p, _)| *t == top && *p == f.path);
        let label = if armed { "Discard?" } else { "↶" };
        let tip = if f.untracked {
            "delete this new file (press again within 5 s)"
        } else if f.intent_to_add() {
            "not to be added after all: untracked again, the file kept (press again within 5 s)"
        } else if f.staged() {
            "throw away the change not staged, back to what is staged (press again within 5 s)"
        } else {
            "throw the change away, back to what is committed (press again within 5 s)"
        };
        let b = ui.small_button(RichText::new(label).color(if armed { theme::error() } else { theme::text_dim() })).on_hover_text(tip);
        if b.clicked() {
            if armed {
                self.win.git.discard = None;
                a.act = Some(if f.untracked {
                    (format!("delete {}", f.path), words(&["clean", "-f", "-q", "--", &f.path]), None)
                } else if f.intent_to_add() {
                    // (checkout would empty it.)
                    (format!("un-add {}", f.path), words(&["rm", "--cached", "-q", "--", &f.path]), None)
                } else {
                    (format!("discard {}", f.path), words(&["checkout", "-q", "--", &f.path]), None)
                });
            } else {
                self.win.git.discard = Some((top.to_string(), f.path.clone(), Instant::now()));
            }
        }
    }

    /// A file in conflict: taken as it is now, or as one side has it.
    fn git_resolve_buttons(&mut self, ui: &mut Ui, v: &Here, f: &FileStatus, a: &mut Asked) {
        let &Here { host, top, .. } = v;
        if ui.small_button("+").on_hover_text("mark it resolved (stage it as it is now)").clicked() {
            a.act = Some(stage("resolve", f));
        }
        // The file as one side has it, resolved so. A
        // side that deleted it: deleted. (XY: ours, theirs.)
        for (word, side, gone, tip) in [
            ("theirs", "--theirs", f.work == 'D' || (f.index, f.work) == ('A', 'U'), "the other side's file, resolved so (in a rebase: the commit being put on)"),
            ("ours", "--ours", f.index == 'D' || (f.index, f.work) == ('U', 'A'), "this side's file, resolved so (in a rebase: the branch rebased onto)"),
        ] {
            let tip = if gone { format!("{word} has no such file (deleted it, or the other side added it alone): deleted, resolved so") } else { tip.to_string() };
            if ui.small_button(word).on_hover_text(tip).clicked() {
                a.act = Some(if gone {
                    (format!("resolve {} as {word}", f.path), words(&["rm", "-q", "--", &f.path]), None)
                } else {
                    let what = format!("use {word} for {}", f.path);
                    self.model.git.then_add = Some((host.to_string(), top.to_string(), what.clone(), f.path.clone()));
                    (what, words(&["checkout", side, "--", &f.path]), None)
                });
            }
        }
    }
}
