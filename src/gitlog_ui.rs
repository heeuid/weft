//! The Git tab's History: the log of a work tree with its graph (each
//! commit on its lane, branches and merges as lines), found by message,
//! author, path, content or hash; a commit clicked shows its diff in the
//! editor's place (crate::diffview), and its menu copies it, compares it,
//! makes a branch or a tag there, checks it out, cherry-picks, reverts or
//! resets to it. Read a page at a time as it is scrolled.

use crate::app::{App, Pending};
use crate::diffview::DiffSpec;
use crate::theme;
use egui::{vec2, Color32, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui};
use serde_json::Value;
use std::time::Instant;
use weft_core::gitlog::{self, Commit, Find, GraphRow, Lanes};

/// A page of the log.
const PAGE: usize = 200;

/// The most one page asks for: each page re-walks the history
/// (--topo-order), so pages grow (200, 400, 800 …) up to this.
const PAGE_MOST: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Section {
    #[default]
    Changes,
    History,
    /// Branches, remote branches, tags, stashes (crate::gitrefs_ui).
    Refs,
}

#[derive(Default)]
pub struct History {
    pub commits: Vec<Commit>,
    pub rows: Vec<GraphRow>,
    lanes: Lanes,
    pub loading: bool,
    /// The log has no more.
    pub done: bool,
    pub error: Option<String>,
    pub query: String,
    pub find: Find,
    /// Every branch and tag; else those in `refs`; else (none) the one
    /// checked out.
    pub all: bool,
    pub refs: Vec<String>,
    /// The branches and tags there are (full names), and the search of
    /// their list.
    pub known: Vec<String>,
    pub ref_query: String,
    /// The branch chosen there by Up and Down (Enter ticks it).
    pub ref_sel: usize,
    /// What the list shows (its search and branches when it was asked for).
    shown: Option<(String, Find, bool, Vec<String>)>,
    asking: u64,
    pub selected: Option<String>,
    /// A commit picked to compare another with.
    pub base: Option<String>,
    /// A reset --hard pressed once, and when (pressed again soon, it goes).
    hard_armed: Option<(String, Instant)>,
    /// The commits had (a page after a new commit starts one later: none
    /// twice), the graph's width, and how many the page asked for.
    seen: std::collections::HashSet<String>,
    lane_count: usize,
    asked_n: usize,
    /// The rows in view as last drawn, and its height (the keys).
    view: (usize, usize),
    view_h: f32,
    /// Every commit git gave for this list (duplicates too): the next
    /// page's --skip.
    fetched: usize,
    /// Read again from its start, the answer still to come: the commits
    /// shown until it comes (no list gone blank, no scroll lost).
    fresh: bool,
    /// The rows as made: for a search (no graph) or not. (Until a new
    /// search's answer comes the old rows show, drawn as they were made.)
    rows_filtered: bool,
    /// The branches and tags asked for (an answer to an older asking is old).
    refs_asking: u64,
    /// When the search was last typed in: found as typed, once the keys
    /// rest.
    typed_at: Option<Instant>,
}

impl History {
    /// Found by a search: its commits apart, no graph to draw.
    fn filtered(&self) -> bool {
        self.shown.as_ref().is_some_and(|(q, ..)| !q.trim().is_empty())
    }
}

/// A branch or a tag being named, at a commit.
pub struct Naming {
    pub host: String,
    pub top: String,
    pub at: String,
    pub tag: bool,
    pub name: String,
    /// A tag's message (an annotated tag), or a branch checked out at once.
    pub message: String,
    pub switch: bool,
    /// Its name field has been given the keyboard (once, on opening).
    pub focused: bool,
}

/// A lane's colour.
fn lane_color(i: usize) -> Color32 {
    [theme::ansi(4), theme::ansi(2), theme::ansi(5), theme::ansi(3), theme::ansi(6), theme::ansi(1)][i % 6]
}

impl App {
    /// The log asked for again from its start, for the search in the field
    /// (`more`: its next page).
    pub fn history_ask(&mut self, host: &str, top: &str, more: bool) {
        let h = self.win.git.history.entry((host.to_string(), top.to_string())).or_default();
        if !more {
            h.shown = Some((h.query.clone(), h.find, h.all, h.refs.clone()));
        }
        self.history_read(host, top, more, PAGE);
    }

    /// The log as it shows (its search as asked, not the field as typed
    /// now), from its start (`count` at least) or its next page.
    fn history_read(&mut self, host: &str, top: &str, more: bool, count: usize) {
        let h = self.win.git.history.entry((host.to_string(), top.to_string())).or_default();
        if more && (h.done || h.loading) {
            return;
        }
        let Some((q, find, all, refs)) = h.shown.clone() else { return };
        h.fresh = !more;
        h.loading = true;
        h.asking += 1;
        h.asked_n = if more { h.fetched.clamp(PAGE, PAGE_MOST) } else { count.clamp(PAGE, PAGE_MOST) };
        let skip = if more { h.fetched } else { 0 };
        let q = if find == Find::Path { gitlog::tree_path(top, &q) } else { q };
        let args = gitlog::args(all, &refs, Some((find, q.as_str())), skip, h.asked_n);
        let asking = h.asking;
        // The branches and tags too (one made or deleted since).
        let refs_asking = (!more).then(|| {
            h.refs_asking += 1;
            h.refs_asking
        });
        self.request(host, weft_core::agent::Op::Git { dir: top.into(), args, input: None }, Pending::GitLog { top: top.to_string(), asking });
        if let Some(asking) = refs_asking {
            self.request(host, weft_core::agent::Op::Git { dir: top.into(), args: weft_core::agent::strings(gitlog::REFS), input: None }, Pending::GitRefs { top: top.to_string(), asking });
        }
    }

    /// The branches and tags came. One chosen that is gone (deleted, or
    /// fetched away) is let go of, and the log read again without it
    /// (git would refuse the whole log for it).
    pub fn on_git_refs(&mut self, host: &str, top: String, asking: u64, ok: bool, r: &Value) {
        if !(ok && r["code"].as_i64() == Some(0)) {
            return;
        }
        let Some(h) = self.win.git.history.get_mut(&(host.to_string(), top.clone())) else { return };
        if h.refs_asking != asking {
            return;
        }
        h.known = gitlog::parse_refs(r["out"].as_str().unwrap_or(""));
        let known = &h.known;
        h.refs.retain(|r| known.contains(r));
        // The log as it shows (its search as asked, not the field as typed
        // since), without the one gone.
        let gone = h.shown.as_mut().is_some_and(|s| {
            let before = s.3.len();
            s.3.retain(|r| known.contains(r));
            s.3.len() != before
        });
        if gone {
            let had = h.commits.len();
            self.history_read(host, &top, false, had);
        }
    }

    /// A page of the log came.
    pub fn on_git_log(&mut self, host: &str, top: String, asking: u64, ok: bool, r: &Value, err: String) {
        let Some(h) = self.win.git.history.get_mut(&(host.to_string(), top)) else { return };
        if h.asking != asking {
            return;
        }
        h.loading = false;
        // The first page of a reading again: the list as it was goes now.
        if std::mem::take(&mut h.fresh) {
            (h.commits, h.rows, h.lanes, h.done, h.error) = (Vec::new(), Vec::new(), Lanes::default(), false, None);
            (h.seen, h.lane_count, h.fetched) = (Default::default(), 0, 0);
        }
        let code = r["code"].as_i64().unwrap_or(-1);
        if !(ok && code == 0) {
            let said = r["err"].as_str().unwrap_or("").trim().lines().last().unwrap_or("").to_string();
            // An empty repository has no log: nothing, not an error.
            if said.contains("does not have any commits") || said.contains("bad default revision") {
                h.done = true;
                return;
            }
            h.error = Some(if ok { if said.is_empty() { "git failed".into() } else { said } } else { err });
            h.done = true;
            return;
        }
        let page = gitlog::parse(r["out"].as_str().unwrap_or(""));
        h.fetched += page.len();
        // (Cut short by the agent: more to come.)
        h.done = page.len() < h.asked_n && !r["cut"].as_bool().unwrap_or(false);
        let filtered = h.filtered();
        h.rows_filtered = filtered;
        for c in page {
            if !h.seen.insert(c.hash.clone()) {
                continue;
            }
            let row = if filtered { GraphRow::default() } else { h.lanes.row(&c) };
            h.lane_count = h.lane_count.max(row.node.max(row.pass.iter().chain(&row.into).chain(&row.out).copied().max().unwrap_or(0)) + 1);
            h.rows.push(row);
            h.commits.push(c);
        }
    }

    /// A command of ours changed the repository: its log (if shown) read
    /// again, as it shows and as many as it had.
    pub fn history_changed(&mut self, host: &str, top: &str) {
        let Some(h) = self.win.git.history.get(&(host.to_string(), top.to_string())) else { return };
        if h.shown.is_some() {
            let had = h.commits.len();
            self.history_read(host, top, false, had);
        }
    }

    /// HEAD moved (seen by the state asked now and then: a commit in a
    /// terminal): read again. (Also after one of ours, read again at its
    /// end already: once more is cheap, and the list stays until the new
    /// one comes; skipping it by time lost a commit made in a terminal
    /// just after one of ours.)
    pub fn history_moved(&mut self, host: &str, top: &str) {
        self.history_changed(host, top);
    }

    /// The History section of the Git tab.
    pub fn ui_git_history(&mut self, ui: &mut Ui, host: &str, top: &str) {
        let q_id = self.win.panel_id(("git-log-q", host, top));
        let key = (host.to_string(), top.to_string());
        if self.win.git.history.get(&key).is_none_or(|h| h.shown.is_none()) {
            self.history_ask(host, top, false);
        }
        let mut ask = false;
        let mut more = false;
        let mut act: Option<(String, Vec<String>)> = None;
        let mut show: Option<(DiffSpec, bool)> = None;
        let mut copy: Option<String> = None;
        let mut naming: Option<Naming> = None;
        let busy = self.git_busy(host, top);
        // A window over it (its Esc, its keys).
        let behind = self.win.esc_windows != 0;
        let Some(h) = self.win.git.history.get_mut(&key) else { return };
        if h.hard_armed.as_ref().is_some_and(|(_, t)| t.elapsed().as_secs() >= 5) {
            h.hard_armed = None;
        }
        // (Drawn again when it lapses: its "really?" not left showing.)
        if h.hard_armed.is_some() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        // The search.
        ui.horizontal(|ui| {
            let r = crate::widgets::field(ui, TextEdit::singleline(&mut h.query).id(q_id).hint_text(h.find.hint()).desired_width((ui.available_width() - 90.0).max(80.0)));
            if r.changed() {
                h.typed_at = Some(Instant::now());
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                ask = true;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !h.query.is_empty() && !behind {
                h.query.clear();
                ask = true;
            }
            egui::ComboBox::from_id_salt("git-log-find").width(70.0).selected_text(RichText::new(h.find.label()).size(12.0)).show_ui(ui, |ui| {
                for f in Find::ALL {
                    if ui.selectable_value(&mut h.find, f, f.label()).on_hover_text(f.hint()).clicked() {
                        ask = true;
                    }
                }
            });
        });
        ui.horizontal(|ui| {
            // Which branches the log shows: the one checked out, all, or
            // those chosen (as a Git GUI's branch filter).
            let which = if h.all {
                "all".to_string()
            } else {
                match h.refs.as_slice() {
                    [] => "current".to_string(),
                    [one] => gitlog::ref_short(one).to_string(),
                    more => format!("{} chosen", more.len()),
                }
            };
            ui.menu_button(RichText::new(format!("Branches: {which}")).size(12.0), |ui| {
                ui.set_width(300.0);
                if ui.radio(!h.all && h.refs.is_empty(), "the one checked out (HEAD)").clicked() {
                    (h.all, ask) = (false, true);
                    h.refs.clear();
                }
                if ui.radio(h.all, "all branches and tags").clicked() {
                    (h.all, ask) = (true, true);
                    h.refs.clear();
                }
                ui.separator();
                // Given the keys on opening; Up/Down choose a branch, Enter
                // ticks it (or unticks), the menu staying open.
                let keys = crate::widgets::list_field(ui, &mut h.ref_query, "find a branch or tag\u{2026}", f32::INFINITY, ui.id().with("refs-q"), true, &mut h.ref_sel, usize::MAX);
                let keyed = keys.response.has_focus();
                let tf = crate::find::TextFilter::new(&h.ref_query);
                let mut n = 0;
                ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                    if h.known.is_empty() {
                        ui.label(RichText::new("no branches yet").size(12.0).color(theme::text_faint()));
                    }
                    for (title, prefix) in [("Branches", "refs/heads/"), ("Remote branches", "refs/remotes/"), ("Tags", "refs/tags/")] {
                        let names: Vec<String> = h.known.iter().filter(|r| r.starts_with(prefix) && tf.hit(gitlog::ref_short(r))).cloned().collect();
                        if names.is_empty() {
                            continue;
                        }
                        ui.label(RichText::new(title).size(11.5).color(theme::text_faint()));
                        for r in names {
                            let chosen = keyed && n == h.ref_sel;
                            n += 1;
                            let mut on = h.refs.contains(&r);
                            let under = ui.painter().add(egui::Shape::Noop);
                            let resp = ui.checkbox(&mut on, gitlog::ref_short(&r)).on_hover_text(&r);
                            if chosen {
                                ui.painter().set(under, egui::Shape::rect_filled(resp.rect.expand(2.0), egui::CornerRadius::same(4), theme::tint(theme::accent(), 45)));
                                if keys.moved {
                                    resp.scroll_to_me(None);
                                }
                                if keys.enter {
                                    on = !on;
                                }
                            }
                            if resp.changed() || (chosen && keys.enter) {
                                if on {
                                    h.refs.push(r.clone());
                                } else {
                                    h.refs.retain(|x| x != &r);
                                }
                                (h.all, ask) = (false, true);
                            }
                        }
                    }
                    if n == 0 && !h.known.is_empty() {
                        crate::widgets::none_found(ui, "no branch or tag matches");
                    }
                });
                h.ref_sel = h.ref_sel.min(n.saturating_sub(1));
            })
            .response
            .on_hover_text("which branches' commits the log shows: the one checked out, all, or those you tick");
            if crate::icons::button(ui, crate::icons::Icon::Refresh, "read the log again").clicked() {
                ask = true;
            }
            if !h.query.trim().is_empty() && ui.small_button("clear").clicked() {
                h.query.clear();
                ask = true;
            }
            if h.loading {
                ui.spinner();
            }
            if let Some(b) = &h.base {
                ui.label(RichText::new(format!("comparing with {}", &b[..b.len().min(7)])).size(11.5).color(theme::warn()));
                if ui.small_button("✕").on_hover_text("no base to compare with").clicked() {
                    h.base = None;
                }
            }
        });
        // Found as typed, 0.4 s after the last key (it was on Enter only),
        // as the Search tab. On Enter: a hash (part of one is no commit),
        // content (git log -S reads the whole history: not one per pause)
        // and a whole path not yet in the work tree (git: "outside").
        if let Some(t) = h.typed_at {
            let shown = h.shown.as_ref().map(|s| (s.0.as_str(), s.1));
            let wait = if h.query.trim().is_empty() { std::time::Duration::ZERO } else { std::time::Duration::from_millis(400) };
            let on_enter = match h.find {
                Find::Hash | Find::Content => !h.query.trim().is_empty(),
                Find::Path => gitlog::looks_absolute(&gitlog::tree_path(top, &h.query)),
                _ => false,
            };
            if ask || on_enter || shown == Some((h.query.as_str(), h.find)) {
                h.typed_at = None;
            } else if t.elapsed() >= wait {
                (ask, h.typed_at) = (true, None);
            } else {
                ui.ctx().request_repaint_after(wait.saturating_sub(t.elapsed()));
            }
        }
        if ask && h.find == Find::Hash && gitlog::option_like(&h.query) {
            ask = false;
            h.error = Some(format!("{}: not a commit, a branch or a tag", h.query.trim()));
        }
        if let Some(e) = &h.error {
            ui.colored_label(theme::error(), e);
        }
        if h.commits.is_empty() && !h.loading && h.error.is_none() {
            ui.label(RichText::new(if h.filtered() { "no commit found" } else { "no commits yet" }).color(theme::text_faint()));
        }
        // The list: the graph, then each commit.
        let lane_w = 12.0;
        let lanes = if h.rows_filtered { 0 } else { h.lane_count.min(16) };
        let graph_w = lanes as f32 * lane_w + 6.0;
        let row_h = 22.0;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        ui.spacing_mut().item_spacing.y = 0.0;
        // The keys, once the list has the keyboard (a click in it): ↑ ↓
        // show the next commit's changes, Enter in a tab of its own.
        let list_id = egui::Id::new(("git-log-list", host, top));
        let has_keys = ui.memory(|m| m.has_focus(list_id));
        let paths_of = |h: &History| match h.shown.as_ref() {
            Some((q, Find::Path, ..)) if !q.trim().is_empty() => vec![q.trim().to_string()],
            _ => Vec::new(),
        };
        let cur = h.selected.as_ref().and_then(|s| h.commits.iter().position(|c| &c.hash == s));
        let mut to_row = None;
        match crate::gitui::list_key(ui, list_id, h.view.1.saturating_sub(h.view.0).saturating_sub(2), behind) {
            Some(crate::gitui::ListKey::Enter) => {
                if let Some(c) = cur.map(|i| &h.commits[i]) {
                    show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
                }
            }
            Some(k) => {
                if let Some(t) = crate::gitui::list_to(cur, h.commits.len(), k) {
                    to_row = Some(t);
                    h.selected = Some(h.commits[t].hash.clone());
                    show = Some((DiffSpec::Commit { rev: h.commits[t].hash.clone(), paths: paths_of(h) }, true));
                }
            }
            None => {}
        }
        let mut area = ScrollArea::vertical().id_salt(("git-log", host, top)).auto_shrink([false, false]);
        if let Some(o) = to_row.and_then(|t| crate::gitui::into_view(t, h.view, h.view_h, row_h)) {
            area = area.vertical_scroll_offset(o);
        }
        let mut view = h.view;
        let out = area.show_rows(ui, row_h, h.commits.len(), |ui, range| {
            view = (range.start, range.end);
            if range.end + 30 >= h.commits.len() {
                more = true;
            }
            for i in range {
                let (c, g) = (&h.commits[i], &h.rows[i]);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_h), Sense::hover());
                // Its id is its commit's: a menu open as the list scrolls
                // stays that commit's, not the one now in its place.
                let resp = ui.interact(rect, egui::Id::new(("git-log-row", host, top, &c.hash)), Sense::click());
                let p = ui.painter();
                let sel = h.selected.as_deref() == Some(c.hash.as_str());
                if sel {
                    p.rect_filled(rect, 3.0, ui.visuals().selection.bg_fill);
                } else if resp.hovered() {
                    p.rect_filled(rect, 3.0, theme::tint(theme::text_faint(), 25));
                }
                // The graph.
                if lanes > 0 {
                    let p = p.with_clip_rect(egui::Rect::from_min_max(rect.min, egui::pos2(rect.left() + graph_w, rect.bottom())));
                    let x = |l: usize| rect.left() + 6.0 + l as f32 * lane_w;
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
                // Its hash, branches and tags, subject, author and when.
                let mut x0 = rect.left() + graph_w + 4.0;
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
                let right = format!("{} · {}", c.author, gitlog::ago(c.time, now));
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
                let resp = resp.on_hover_text(format!("{}\n{} <{}>\n{}", c.subject, c.author, c.email, c.hash));
                if resp.clicked() {
                    ui.memory_mut(|m| m.request_focus(list_id));
                    h.selected = Some(c.hash.clone());
                    let paths = match h.shown.as_ref() {
                        Some((q, Find::Path, ..)) if !q.trim().is_empty() => vec![q.trim().to_string()],
                        _ => Vec::new(),
                    };
                    show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths }, true));
                }
                if resp.double_clicked() {
                    show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
                }
                resp.context_menu(|ui| {
                    if ui.button("Copy hash").clicked() {
                        copy = Some(c.hash.clone());
                        ui.close_menu();
                    }
                    if ui.button("Copy message").clicked() {
                        copy = Some(c.subject.clone());
                        ui.close_menu();
                    }
                    ui.separator();
                    if ui.button("Changes in a tab of its own").clicked() {
                        show = Some((DiffSpec::Commit { rev: c.hash.clone(), paths: Vec::new() }, false));
                        ui.close_menu();
                    }
                    if ui.button("Compare with the work tree").on_hover_text("what changed from this commit to the files now").clicked() {
                        show = Some((DiffSpec::Since { rev: c.hash.clone(), paths: Vec::new() }, false));
                        ui.close_menu();
                    }
                    match h.base.clone() {
                        Some(b) if b != c.hash => {
                            if ui.button(format!("Compare {} → this", &b[..b.len().min(7)])).clicked() {
                                show = Some((DiffSpec::Between { from: b, to: c.hash.clone(), paths: Vec::new() }, false));
                                h.base = None;
                                ui.close_menu();
                            }
                        }
                        _ => {
                            if ui.button("Pick to compare…").on_hover_text("then this menu on another commit compares the two").clicked() {
                                h.base = Some(c.hash.clone());
                                ui.close_menu();
                            }
                        }
                    }
                    ui.separator();
                    let free = busy.is_none();
                    if ui.add_enabled(free, egui::Button::new("New branch here…")).clicked() {
                        naming = Some(Naming { host: host.to_string(), top: top.to_string(), at: c.hash.clone(), tag: false, name: String::new(), message: String::new(), switch: true, focused: false });
                        ui.close_menu();
                    }
                    if ui.add_enabled(free, egui::Button::new("New tag here…")).clicked() {
                        naming = Some(Naming { host: host.to_string(), top: top.to_string(), at: c.hash.clone(), tag: true, name: String::new(), message: String::new(), switch: false, focused: false });
                        ui.close_menu();
                    }
                    if ui.add_enabled(free, egui::Button::new("Check out (detached)")).on_hover_text("the work tree as this commit, on no branch (git refuses if changes would be lost)").clicked() {
                        act = Some(("checkout".into(), vec!["checkout".into(), "--detach".into(), c.hash.clone()]));
                        ui.close_menu();
                    }
                    let merge = c.parents.len() > 1;
                    let one_side = "a merge: git needs to be told which side's change (git cherry-pick / revert -m 1 in a terminal)";
                    if ui.add_enabled(free && !merge, egui::Button::new("Cherry-pick")).on_hover_text("this commit's change on top of the branch checked out").on_disabled_hover_text(one_side).clicked() {
                        act = Some(("cherry-pick".into(), vec!["-c".into(), "core.editor=true".into(), "cherry-pick".into(), c.hash.clone()]));
                        ui.close_menu();
                    }
                    if ui.add_enabled(free && !merge, egui::Button::new("Revert")).on_hover_text("a new commit undoing this one").on_disabled_hover_text(one_side).clicked() {
                        act = Some(("revert".into(), vec!["revert".into(), "--no-edit".into(), c.hash.clone()]));
                        ui.close_menu();
                    }
                    ui.menu_button("Reset the branch here", |ui| {
                        if ui.add_enabled(free, egui::Button::new("soft: keep changes, staged")).clicked() {
                            act = Some(("reset --soft".into(), vec!["reset".into(), "--soft".into(), c.hash.clone()]));
                            ui.close_menu();
                        }
                        if ui.add_enabled(free, egui::Button::new("mixed: keep changes, not staged")).clicked() {
                            act = Some(("reset".into(), vec!["reset".into(), "--mixed".into(), c.hash.clone()]));
                            ui.close_menu();
                        }
                        let armed = h.hard_armed.as_ref().is_some_and(|(x, _)| *x == c.hash);
                        let label = if armed { "hard: really throw away every change?" } else { "hard: throw away every change…" };
                        if ui.add_enabled(free, egui::Button::new(RichText::new(label).color(theme::error()))).on_hover_text("the files as this commit, every change since lost (press again within 5 s)").clicked() {
                            if armed {
                                act = Some(("reset --hard".into(), vec!["reset".into(), "--hard".into(), c.hash.clone()]));
                                h.hard_armed = None;
                                ui.close_menu();
                            } else {
                                h.hard_armed = Some((c.hash.clone(), Instant::now()));
                            }
                        }
                    });
                });
            }
        });
        ui.interact(out.inner_rect, list_id, Sense::focusable_noninteractive());
        if has_keys {
            ui.painter().rect_stroke(out.inner_rect, 3.0, Stroke::new(1.0_f32, theme::tint(theme::accent(), 120)), egui::StrokeKind::Inside);
        }
        if let Some(h) = self.win.git.history.get_mut(&key) {
            (h.view, h.view_h) = (view, out.inner_rect.height());
        }
        if ask {
            self.history_ask(host, top, false);
        } else if more {
            self.history_ask(host, top, true);
        }
        if let Some(t) = copy {
            self.win.actions.push(crate::app::Action::Copy(t));
        }
        if let Some((spec, preview)) = show {
            self.open_diff(host, top, spec, preview);
        }
        if let Some((what, args)) = act {
            self.git_command(host, top, &what, args);
        }
        if naming.is_some() {
            self.win.git.naming = naming;
        }
    }

    /// The window naming a new branch or tag at a commit.
    pub fn ui_git_naming(&mut self, ctx: &egui::Context) {
        let Some(mut n) = self.win.git.naming.take() else { return };
        // Another command of ours still at it there: not two at once (git's
        // locks).
        let busy = self.git_busy(&n.host, &n.top);
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        let what = if n.tag { "tag" } else { "branch" };
        egui::Window::new(format!("New {what} at {}", &n.at[..n.at.len().min(7)])).collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            let r = crate::widgets::field(ui, TextEdit::singleline(&mut n.name).hint_text(format!("the {what}'s name")).desired_width(260.0));
            // Once: the message field (a tag's) can then take it.
            if !std::mem::replace(&mut n.focused, true) {
                r.request_focus();
            }
            let bad = gitlog::option_like(&n.name) || n.name.trim().contains(char::is_whitespace);
            if bad {
                ui.label(RichText::new(format!("a {what}'s name has no spaces and does not start with -")).size(11.5).color(theme::error()));
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                go = true;
            }
            if n.tag {
                crate::widgets::field(ui, TextEdit::singleline(&mut n.message).hint_text("a message (an annotated tag), or none").desired_width(260.0));
            } else {
                ui.checkbox(&mut n.switch, "check it out now");
            }
            ui.horizontal(|ui| {
                if ui.add_enabled(!n.name.trim().is_empty() && !bad && busy.is_none(), egui::Button::new("Create")).on_disabled_hover_text(busy.as_deref().map(|b| format!("{b} is still running")).unwrap_or_default()).clicked() {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        if go && busy.is_none() && !n.name.trim().is_empty() && !gitlog::option_like(&n.name) && !n.name.trim().contains(char::is_whitespace) {
            let name = n.name.trim().to_string();
            let args: Vec<String> = match (n.tag, n.message.trim().is_empty(), n.switch) {
                (true, true, _) => vec!["tag".into(), name.clone(), n.at.clone()],
                (true, false, _) => vec!["tag".into(), "-a".into(), name.clone(), "-m".into(), n.message.trim().to_string(), n.at.clone()],
                (false, _, true) => vec!["switch".into(), "-c".into(), name.clone(), n.at.clone()],
                (false, _, false) => vec!["branch".into(), name.clone(), n.at.clone()],
            };
            self.git_command(&n.host, &n.top, &format!("new {what} {name}"), args);
            return;
        }
        if open && !cancel {
            self.win.git.naming = Some(n);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A search shows its commits apart (no graph); the whole log its graph.
    #[test]
    fn a_search_has_no_graph() {
        let mut h = History::default();
        assert!(!h.filtered());
        h.shown = Some(("fix".into(), Find::Message, false, Vec::new()));
        assert!(h.filtered());
        h.shown = Some(("  ".into(), Find::Message, false, Vec::new()));
        assert!(!h.filtered());
    }
}
