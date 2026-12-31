//! The History's list: the graph, each commit, the one opened told whole
//! under its row.

use super::*;
use std::ops::Range;

pub(super) const ROW_H: f32 = 22.0;
const LANE_W: f32 = 12.0;

/// What was asked in the list this frame.
#[derive(Default)]
pub(super) struct Asked {
    /// The next page.
    pub more: bool,
    /// A git command: its name, its arguments.
    pub act: Option<(String, Vec<String>)>,
    /// A diff to show, and as a preview.
    pub show: Option<(DiffSpec, bool)>,
    pub copy: Option<String>,
    pub naming: Option<Naming>,
    /// In the opened commit's details.
    pub details: Option<DetailsAct>,
}

/// The list as laid out this frame.
pub(super) struct LogList<'a> {
    pub host: &'a str,
    pub top: &'a str,
    pub id: egui::Id,
    /// No other git command of ours at it there.
    pub free: bool,
    /// The path the log is filtered by, for a commit's changes.
    pub filtered: Vec<String>,
    pub now: i64,
    /// The commits, and the one opened under its row, with its details and
    /// their height: those below it are pushed down.
    pub n: usize,
    pub open: Option<usize>,
    pub details: Option<Told>,
    pub extra: f32,
    /// The graph's lanes shown, and its width.
    pub lanes: usize,
    pub graph_w: f32,
}

/// What drawing it told: the rows in view; the details' height, and their
/// row's place.
#[derive(Default)]
pub(super) struct Shown {
    pub view: (usize, usize),
    pub measured: Option<(f32, f32)>,
}

/// The graph's width with so many lanes.
pub(super) fn graph_width(lanes: usize) -> f32 {
    lanes as f32 * LANE_W + 6.0
}

/// The path the log shown was filtered by.
pub(super) fn paths_of(h: &History) -> Vec<String> {
    match h.shown.as_ref() {
        Some((q, Find::Path, ..)) if !q.trim().is_empty() => vec![q.trim().to_string()],
        _ => Vec::new(),
    }
}

/// The keys, once the list has the keyboard (a click in it): ↑ ↓ show the
/// next commit's changes, Enter in a tab of its own. The row gone to.
pub(super) fn keys(ui: &mut Ui, h: &mut History, id: egui::Id, behind: bool, a: &mut Asked) -> Option<usize> {
    let cur = h.selected.as_ref().and_then(|s| h.commits.iter().position(|c| &c.hash == s));
    let mut to_row = h.goto_row.take();
    // (A page: the view's rows, the details open in it or not.)
    let page = ((h.view_h / ROW_H) as usize).saturating_sub(2);
    match crate::gitui::list_key(ui, id, page, behind) {
        Some(crate::gitui::ListKey::Enter) => {
            if let Some(c) = cur.map(|i| &h.commits[i]) {
                a.show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
            }
        }
        Some(crate::gitui::ListKey::Fold(fold)) => {
            if cur.is_some() {
                h.folded = fold;
            }
        }
        Some(k) => {
            if let Some(t) = crate::gitui::list_to(cur, h.commits.len(), k) {
                to_row = Some(t);
                h.selected = Some(h.commits[t].hash.clone());
                a.show = Some((DiffSpec::Commit { rev: h.commits[t].hash.clone(), paths: paths_of(h) }, true));
            }
        }
        None => {}
    }
    to_row
}

/// Where the view goes: the details asked for it last frame; a row gone to
/// (at its row's place: the details open under the one gone to, none above
/// it), with two rows' room below it.
pub(super) fn scroll_to(h: &mut History, to_row: Option<usize>) -> Option<f32> {
    let mut to = h.scroll_to.take();
    if let Some(t) = to_row {
        let y = t as f32 * ROW_H;
        if y < h.offset {
            to = Some(y);
        } else if y + 2.0 * ROW_H > h.offset + h.view_h {
            to = Some((y + 2.0 * ROW_H - h.view_h).max(0.0));
        }
    }
    to
}

impl LogList<'_> {
    /// A row's place, the details pushing those below it down.
    fn y_of(&self, i: usize) -> f32 {
        i as f32 * ROW_H + if self.open.is_some_and(|s| i > s) { self.extra } else { 0.0 }
    }

    fn row_at(&self, y: f32) -> usize {
        let extra = self.extra;
        let y = y.max(0.0);
        match self.open {
            Some(s) if y >= (s + 1) as f32 * ROW_H + extra => ((y - extra) / ROW_H) as usize,
            Some(s) if y >= (s + 1) as f32 * ROW_H => s,
            _ => (y / ROW_H) as usize,
        }
    }

    fn rows(&self, vp: egui::Rect) -> Range<usize> {
        self.row_at(vp.min.y).min(self.n)..(self.row_at(vp.max.y) + 1).min(self.n)
    }

    /// The rows in view (`vp`) of `h`.
    pub fn show(&self, ui: &mut Ui, vp: egui::Rect, h: &mut History, a: &mut Asked) -> Shown {
        ui.set_min_height(self.n as f32 * ROW_H + self.extra);
        let (origin, width) = (ui.max_rect().min, ui.available_width());
        let range = self.rows(vp);
        let mut shown = Shown { view: (range.start, range.end), measured: None };
        if range.end + 30 >= self.n {
            a.more = true;
        }
        for i in range {
            let rect = egui::Rect::from_min_size(origin + vec2(0.0, self.y_of(i)), vec2(width, ROW_H));
            self.row(ui, h, i, rect, a);
            if self.open == Some(i) {
                let r = egui::Rect::from_min_size(rect.left_bottom(), vec2(width, self.extra));
                shown.measured = Some((self.details(ui, h, i, r, a), self.y_of(i)));
            }
        }
        shown
    }

    /// A commit's row: drawn, clicked, its menu.
    fn row(&self, ui: &mut Ui, h: &mut History, i: usize, rect: egui::Rect, a: &mut Asked) {
        let c = &h.commits[i];
        // Its id is its commit's: a menu open as the list scrolls
        // stays that commit's, not the one now in its place.
        let resp = ui.interact(rect, egui::Id::new(("git-log-row", self.host, self.top, &c.hash)), Sense::click());
        let p = ui.painter();
        let sel = h.selected.as_deref() == Some(c.hash.as_str());
        if sel {
            p.rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
        } else if resp.hovered() {
            p.rect_filled(rect, 3.0, theme::tint(theme::text_faint(), 25));
        }
        if self.lanes > 0 {
            self.graph(p, c, &h.rows[i], rect);
        }
        self.words(p, c, rect);
        let resp = resp.on_hover_text(format!("{}\n{} <{}>\n{}", c.subject, c.author, c.email, c.hash));
        if resp.clicked() {
            ui.memory_mut(|m| m.request_focus(self.id));
            // (The one selected again: its details folded, or shown. A
            // double-click, its tab of its own asked for: open, its
            // first click's folding undone.)
            h.folded = !resp.double_clicked() && h.selected.as_deref() == Some(c.hash.as_str()) && !h.folded;
            h.selected = Some(c.hash.clone());
            a.show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: self.filtered.clone() }, true));
        }
        if resp.double_clicked() {
            a.show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
        }
        resp.context_menu(|ui| self.menu(ui, c, &mut h.base, &mut h.hard_armed, a));
    }

    fn graph(&self, p: &egui::Painter, c: &Commit, g: &GraphRow, rect: egui::Rect) {
        let p = p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + self.graph_w, rect.bottom())));
        let x = |l: usize| rect.left() + 6.0 + l as f32 * LANE_W;
        let (t, m, b) = (rect.top(), rect.center().y, rect.bottom());
        for &l in &g.pass {
            p.line_segment([egui::pos2(x(l), t), egui::pos2(x(l), b)], Stroke::new(1.5_f32, lane_color(l)));
        }
        for &l in &g.into {
            p.line_segment([egui::pos2(x(l), t), egui::pos2(x(g.node), m)], Stroke::new(1.5_f32, lane_color(l)));
        }
        for &l in &g.out {
            p.line_segment([egui::pos2(x(g.node), m), egui::pos2(x(l), b)], Stroke::new(1.5_f32, lane_color(l)));
        }
        let dot = egui::pos2(x(g.node), m);
        if c.parents.len() > 1 {
            p.circle(dot, 4.0, theme::bg_term(), Stroke::new(1.5_f32, lane_color(g.node)));
        } else {
            p.circle_filled(dot, 4.0, lane_color(g.node));
        }
    }

    /// Its hash, branches and tags, subject, author and when.
    fn words(&self, p: &egui::Painter, c: &Commit, rect: egui::Rect) {
        let mut x0 = rect.left() + self.graph_w + 4.0;
        let font = egui::FontId::monospace(11.5);
        p.text(egui::pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, c.short(), font.clone(), theme::text_faint());
        x0 += 7.0 * crate::widgets::text_width(p, "0", font.clone()) + 8.0;
        for r in c.refs.iter().take(3) {
            let (label, color) = if let Some(b) = r.strip_prefix("HEAD -> ") {
                (format!("● {b}"), theme::accent())
            } else if let Some(t) = r.strip_prefix("tag: ") {
                (t.to_string(), theme::warn())
            } else if r == "HEAD" {
                ("HEAD".to_string(), theme::accent())
            } else {
                (r.clone(), theme::ansi(4))
            };
            let g = p.layout_no_wrap(label, egui::FontId::proportional(11.0), color);
            let badge = egui::Rect::from_min_size(egui::pos2(x0, rect.center().y - g.size().y / 2.0 - 1.0), g.size() + vec2(8.0, 2.0));
            p.rect_stroke(badge, 4.0, Stroke::new(1.0_f32, theme::tint(color, 160)), egui::StrokeKind::Inside);
            p.galley(badge.min + vec2(4.0, 1.0), g, color);
            x0 = badge.right() + 4.0;
        }
        if c.refs.len() > 3 {
            p.text(egui::pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, format!("+{}", c.refs.len() - 3), egui::FontId::proportional(11.0), theme::text_faint());
            x0 += 22.0;
        }
        let right = format!("{} · {}", c.author, gitlog::ago(c.time, self.now));
        let rg = p.layout_no_wrap(right, egui::FontId::proportional(11.0), theme::text_faint());
        // The subject first: the author and when only with room left
        // for it (all of them on hover).
        let with_right = rect.right() - x0 - rg.size().x > 160.0;
        let rx = if with_right { rect.right() - rg.size().x - 6.0 } else { rect.right() };
        let clip = p.with_clip_rect(egui::Rect::from_min_max(egui::pos2(x0, rect.top()), egui::pos2((rx - 6.0).max(x0), rect.bottom())));
        clip.text(egui::pos2(x0, rect.center().y), egui::Align2::LEFT_CENTER, &c.subject, egui::FontId::proportional(12.5), theme::text());
        if with_right {
            p.galley(egui::pos2(rx, rect.center().y - rg.size().y / 2.0), rg, theme::text_faint());
        }
    }

    /// What a right-click on a commit offers. `base`: the one picked to
    /// compare; `hard_armed`: a hard reset pressed once.
    fn menu(&self, ui: &mut Ui, c: &Commit, base: &mut Option<String>, hard_armed: &mut Option<(String, Instant)>, a: &mut Asked) {
        let (host, top, free) = (self.host, self.top, self.free);
        if ui.button("Copy hash").clicked() {
            a.copy = Some(c.hash.clone());
            ui.close_menu();
        }
        if ui.button("Copy subject").on_hover_text("its message's first line (the whole message: Copy message in its details, a click on it)").clicked() {
            a.copy = Some(c.subject.clone());
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Changes in a tab of its own").clicked() {
            a.show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
            ui.close_menu();
        }
        if ui.button("Compare with the work tree").on_hover_text("what changed from this commit to the files now").clicked() {
            a.show = Some((DiffSpec::Since { rev: c.hash.clone(), paths: Vec::new() }, false));
            ui.close_menu();
        }
        match base.clone() {
            Some(b) if b != c.hash => {
                if ui.button(format!("Compare {} → this", &b[..b.len().min(7)])).clicked() {
                    a.show = Some((DiffSpec::Between { from: b, to: c.hash.clone(), paths: Vec::new() }, false));
                    *base = None;
                    ui.close_menu();
                }
            }
            _ => {
                if ui.button("Pick to compare…").on_hover_text("then this menu on another commit compares the two").clicked() {
                    *base = Some(c.hash.clone());
                    ui.close_menu();
                }
            }
        }
        ui.separator();
        if ui.add_enabled(free, egui::Button::new("New branch here…")).clicked() {
            a.naming = Some(Naming { host: host.to_string(), top: top.to_string(), at: c.hash.clone(), tag: false, name: String::new(), message: String::new(), switch: true, focused: false });
            ui.close_menu();
        }
        if ui.add_enabled(free, egui::Button::new("New tag here…")).clicked() {
            a.naming = Some(Naming { host: host.to_string(), top: top.to_string(), at: c.hash.clone(), tag: true, name: String::new(), message: String::new(), switch: false, focused: false });
            ui.close_menu();
        }
        if ui.add_enabled(free, egui::Button::new("Check out (detached)")).on_hover_text("the work tree as this commit, on no branch (git refuses if changes would be lost)").clicked() {
            a.act = Some(("checkout".into(), vec!["checkout".into(), "--detach".into(), c.hash.clone()]));
            ui.close_menu();
        }
        let merge = c.parents.len() > 1;
        let one_side = "a merge: git needs to be told which side's change (git cherry-pick / revert -m 1 in a terminal)";
        if ui.add_enabled(free && !merge, egui::Button::new("Cherry-pick")).on_hover_text("this commit's change on top of the branch checked out").on_disabled_hover_text(one_side).clicked() {
            a.act = Some(("cherry-pick".into(), vec!["-c".into(), "core.editor=true".into(), "cherry-pick".into(), c.hash.clone()]));
            ui.close_menu();
        }
        if ui.add_enabled(free && !merge, egui::Button::new("Revert")).on_hover_text("a new commit undoing this one").on_disabled_hover_text(one_side).clicked() {
            a.act = Some(("revert".into(), vec!["revert".into(), "--no-edit".into(), c.hash.clone()]));
            ui.close_menu();
        }
        ui.menu_button("Reset the branch here", |ui| self.reset_menu(ui, c, hard_armed, a));
    }

    fn reset_menu(&self, ui: &mut Ui, c: &Commit, hard_armed: &mut Option<(String, Instant)>, a: &mut Asked) {
        let free = self.free;
        if ui.add_enabled(free, egui::Button::new("soft: keep changes, staged")).clicked() {
            a.act = Some(("reset --soft".into(), vec!["reset".into(), "--soft".into(), c.hash.clone()]));
            ui.close_menu();
        }
        if ui.add_enabled(free, egui::Button::new("mixed: keep changes, not staged")).clicked() {
            a.act = Some(("reset".into(), vec!["reset".into(), "--mixed".into(), c.hash.clone()]));
            ui.close_menu();
        }
        let armed = hard_armed.as_ref().is_some_and(|(x, _)| *x == c.hash);
        let label = if armed { "hard: really throw away every change?" } else { "hard: throw away every change…" };
        if ui.add_enabled(free, egui::Button::new(RichText::new(label).color(theme::error()))).on_hover_text("the files as this commit, every change since lost (press again within 5 s)").clicked() {
            if armed {
                a.act = Some(("reset --hard".into(), vec!["reset".into(), "--hard".into(), c.hash.clone()]));
                *hard_armed = None;
                ui.close_menu();
            } else {
                *hard_armed = Some((c.hash.clone(), Instant::now()));
            }
        }
    }

    /// The commit opened, told whole under its row. Its height.
    fn details(&self, ui: &mut Ui, h: &History, i: usize, r: egui::Rect, a: &mut Asked) -> f32 {
        let (c, g) = (&h.commits[i], &h.rows[i]);
        // The graph's lanes going on through it.
        if self.lanes > 0 {
            let x = |l: usize| r.left() + 6.0 + l as f32 * LANE_W;
            for &l in g.pass.iter().chain(&g.out) {
                ui.painter().line_segment([egui::pos2(x(l), r.top()), egui::pos2(x(l), r.bottom())], Stroke::new(1.5_f32, lane_color(l)));
            }
        }
        let inner = egui::Rect::from_min_max(egui::pos2(r.left() + self.graph_w + 4.0, r.top()), egui::pos2(r.right() - 4.0, r.bottom()));
        let got = ui.scope_builder(egui::UiBuilder::new().max_rect(inner).id_salt(("git-log-details", &c.hash)), |ui| ui_details(ui, self.details.as_ref(), &c.hash, &h.commits, self.now));
        a.details = got.inner;
        got.response.rect.height() + 6.0
    }
}

/// The details drawn at their height (again if it changed); then, once,
/// brought into view next frame (no more than the view's height: the
/// commit's row kept on screen).
pub(super) fn details_drawn(ui: &Ui, h: &mut History, (dh, row_y): (f32, f32), told: bool) {
    if (dh - h.details_h).abs() > 0.5 {
        h.details_h = dh;
        ui.ctx().request_repaint();
    } else if told && h.details_seen != h.selected {
        h.details_seen.clone_from(&h.selected);
        let bottom = row_y + ROW_H + dh;
        if bottom > h.offset + h.view_h {
            h.scroll_to = Some((bottom - h.view_h).min(row_y));
        } else if row_y < h.offset {
            h.scroll_to = Some(row_y);
        }
        if h.scroll_to.is_some() {
            ui.ctx().request_repaint();
        }
    }
}
