//! The Git tab's History: the log of a work tree with its graph (each
//! commit on its lane, branches and merges as lines), found by message,
//! author, path, content or hash; a commit clicked opens under its row
//! told whole (its message, who and when, its parents, the files it
//! changed: one clicked, its changes alone) and shows its diff in the
//! editor's place (crate::diffview), and its menu copies it, compares it,
//! makes a branch or a tag there, checks it out, cherry-picks, reverts or
//! resets to it. Read a page at a time as it is scrolled.

use crate::app::{App, Pending};
use crate::diffview::DiffSpec;
use crate::theme;
use egui::{vec2, Color32, RichText, ScrollArea, Sense, Stroke, TextEdit, Ui};
use serde_json::Value;
use std::time::Instant;
use weft_core::gitlog::{self, Commit, Details, Find, GraphRow, Lanes};

mod bar;
mod list;

use list::{Asked, LogList, ROW_H};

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
    /// The selected commit told whole, for which commit and path searched,
    /// and which was asked for last.
    details: Option<(DetailsFor, Told)>,
    details_asked: Option<DetailsFor>,
    /// Its details folded (a click on the selected commit again).
    folded: bool,
    /// Their height as last drawn, and the commit whose details were
    /// last brought into view (once each).
    details_h: f32,
    details_seen: Option<String>,
    /// A row to bring into view next frame (a parent gone to), or a
    /// scroll offset (the details brought into view); the offset as last
    /// drawn.
    goto_row: Option<usize>,
    scroll_to: Option<f32>,
    offset: f32,
}

impl History {
    /// Found by a search: its commits apart, no graph to draw.
    fn filtered(&self) -> bool {
        self.shown.as_ref().is_some_and(|(q, ..)| !q.trim().is_empty())
    }
}

/// A commit, and the path the log was searched by (its files there).
type DetailsFor = (String, Vec<String>);

/// A commit as git told it (and its files cut short: too many to send), or
/// what git said.
type Told = Result<(Details, bool), String>;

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

    /// The selected commit, told whole, came.
    pub fn on_git_details(&mut self, host: &str, top: String, want: DetailsFor, ok: bool, r: &Value, err: String) {
        let Some(h) = self.win.git.history.get_mut(&(host.to_string(), top)) else { return };
        if h.details_asked.as_ref() != Some(&want) {
            return;
        }
        let said = r["err"].as_str().unwrap_or("").trim().lines().last().unwrap_or("").to_string();
        let told = match (ok, r["code"].as_i64() == Some(0)) {
            (true, true) => gitlog::parse_details(r["out"].as_str().unwrap_or("")).map(|d| (d, r["cut"].as_bool().unwrap_or(false))).ok_or_else(|| "git told nothing of it".to_string()),
            (true, false) => Err(if said.is_empty() { "git failed".into() } else { said }),
            (false, _) => Err(err),
        };
        h.details = Some((want, told));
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
            // (Its details asked again too: a branch or tag moved.)
            h.details_asked = None;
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
        let ask = bar::search(ui, h, q_id, behind) | bar::tools(ui, h);
        let ask = bar::ask_now(ui, h, ask);
        if let Some(e) = &h.error {
            ui.colored_label(theme::error(), e);
        }
        if h.commits.is_empty() && !h.loading && h.error.is_none() {
            ui.label(RichText::new(if h.filtered() { "no commit found" } else { "no commits yet" }).color(theme::text_faint()));
        }
        ui.spacing_mut().item_spacing.y = 0.0;
        let list_id = egui::Id::new(("git-log-list", host, top));
        let has_keys = ui.memory(|m| m.has_focus(list_id));
        let mut a = Asked::default();
        let to_row = list::keys(ui, h, list_id, behind, &mut a);
        let mut area = ScrollArea::vertical().id_salt(("git-log", host, top)).auto_shrink([false, false]);
        if let Some(o) = list::scroll_to(h, to_row) {
            area = area.vertical_scroll_offset(o);
        }
        let filtered = list::paths_of(h);
        // The selected commit told whole, under its row: asked for once (and
        // for the path searched: its files there).
        // (Only when open: not for one folded, or not in the list.)
        let open = if h.folded { None } else { h.selected.as_ref().and_then(|s| h.commits.iter().position(|c| &c.hash == s)) };
        let want = open.map(|i| (h.commits[i].hash.clone(), filtered.clone()));
        let mut ask_details = None;
        if want.is_some() && h.details_asked != want {
            h.details_asked.clone_from(&want);
            ask_details.clone_from(&want);
        }
        let details = h.details.as_ref().filter(|(of, _)| Some(of) == want.as_ref()).map(|(_, d)| d.clone());
        let extra = if open.is_some() { h.details_h.max(ROW_H) } else { 0.0 };
        let lanes = if h.rows_filtered { 0 } else { h.lane_count.min(16) };
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let told = details.is_some();
        let list = LogList { host, top, id: list_id, free: busy.is_none(), filtered, now, n: h.commits.len(), open, details, extra, lanes, graph_w: list::graph_width(lanes) };
        let out = area.show_viewport(ui, |ui, vp| list.show(ui, vp, h, &mut a));
        ui.interact(out.inner_rect, list_id, Sense::focusable_noninteractive());
        if has_keys {
            ui.painter().rect_stroke(out.inner_rect, 3.0, Stroke::new(1.0_f32, theme::tint(theme::accent(), 120)), egui::StrokeKind::Inside);
        }
        (h.view, h.view_h, h.offset) = (out.inner.view, out.inner_rect.height(), out.state.offset.y);
        if let Some(m) = out.inner.measured {
            list::details_drawn(ui, h, m, told);
        }
        match a.details.take() {
            Some(DetailsAct::Copy(t)) => a.copy = Some(t),
            Some(DetailsAct::Fold) => h.folded = true,
            // A parent: selected in the list if it is there, its changes
            // shown either way.
            Some(DetailsAct::Parent(p)) => {
                if let Some(t) = h.commits.iter().position(|c| c.hash == p) {
                    (h.selected, h.goto_row) = (Some(p.clone()), Some(t));
                }
                a.show = Some((DiffSpec::Commit { rev: p, paths: list::paths_of(h) }, true));
            }
            Some(DetailsAct::File(rev, paths, tab)) => a.show = Some((DiffSpec::Commit { rev, paths }, !tab)),
            None => {}
        }
        if let Some((rev, paths)) = ask_details {
            let args = gitlog::show_args(&rev, &paths);
            self.request(host, weft_core::agent::Op::Git { dir: top.into(), args, input: None }, Pending::GitDetails { top: top.to_string(), want: (rev, paths) });
        }
        if ask {
            self.history_ask(host, top, false);
        } else if a.more {
            self.history_ask(host, top, true);
        }
        if let Some(t) = a.copy {
            self.win.actions.push(crate::app::Action::Copy(t));
        }
        if let Some((spec, preview)) = a.show {
            self.open_diff(host, top, spec, preview);
        }
        if let Some((what, args)) = a.act {
            self.git_command(host, top, &what, args);
        }
        if a.naming.is_some() {
            self.win.git.naming = a.naming;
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

/// What a press in a commit's details asked for.
enum DetailsAct {
    Copy(String),
    Fold,
    Parent(String),
    /// A file's changes alone (its commit, its path or two), in a tab of
    /// its own or not.
    File(String, Vec<String>, bool),
}

/// A commit told whole under its row: its message, who wrote it and who
/// committed it and when, its hash, parents and branches, the files it
/// changed (one clicked: its changes alone; twice: in a tab of its own).
fn ui_details(ui: &mut Ui, d: Option<&Told>, rev: &str, listed: &[Commit], now: i64) -> Option<DetailsAct> {
    ui.add_space(4.0);
    let mut act = None;
    let faint = |s: String| RichText::new(s).size(11.5).color(theme::text_dim());
    let (c, cut) = match d {
        None => {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(faint("reading the commit\u{2026}".into()));
            });
            return None;
        }
        Some(Err(e)) => {
            ui.label(RichText::new(format!("{}: {e}", &rev[..rev.len().min(7)])).size(11.5).color(theme::error()));
            return None;
        }
        Some(Ok((c, cut))) => (c, *cut),
    };
    let short = |h: &str| h.chars().take(7).collect::<String>();
    let (subject, body) = c.subject_body();
    // Its subject, wrapped in what the ✕ leaves of the width.
    ui.horizontal_top(|ui| {
        let room = (ui.available_width() - 24.0).max(40.0);
        ui.allocate_ui(vec2(room, 0.0), |ui| {
            ui.add(egui::Label::new(RichText::new(subject).strong().size(12.5).color(theme::text())).selectable(true).wrap());
        });
        if ui.small_button("\u{2715}").on_hover_text("fold the details (\u{2190}; a click on the commit or \u{2192} shows them again)").clicked() {
            act = Some(DetailsAct::Fold);
        }
    });
    if !body.is_empty() {
        ScrollArea::vertical().id_salt("body").max_height(160.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(body).size(12.0).color(theme::text())).selectable(true).wrap());
        });
    }
    ui.add_space(2.0);
    let when = |t: i64| format!("{} ({})", weft_core::records::local_time(t as f64), gitlog::ago(t, now));
    ui.add(egui::Label::new(faint(format!("{} <{}> \u{00b7} {}", c.author, c.email, when(c.time)))).selectable(true).wrap());
    // (Committed by another, or later: a rebase, a cherry-pick, a patch applied.)
    if c.committer != c.author || c.committer_email != c.email || (c.committed - c.time).abs() > 60 {
        ui.add(egui::Label::new(faint(format!("committed by {} <{}> \u{00b7} {}", c.committer, c.committer_email, when(c.committed)))).selectable(true).wrap());
    }
    ui.horizontal_wrapped(|ui| {
        ui.add(egui::Label::new(RichText::new(&c.hash).monospace().size(11.0).color(theme::text_faint())).selectable(true));
        if ui.small_button("Copy hash").clicked() {
            act = Some(DetailsAct::Copy(c.hash.clone()));
        }
        if ui.small_button("Copy message").on_hover_text("its subject and body").clicked() {
            act = Some(DetailsAct::Copy(c.message.clone()));
        }
    });
    if !c.parents.is_empty() || !c.refs.is_empty() {
        ui.horizontal_wrapped(|ui| {
            if !c.parents.is_empty() {
                ui.label(faint(if c.parents.len() == 1 { "parent".into() } else { "parents".into() }));
                for p in &c.parents {
                    let said = if listed.iter().any(|x| x.hash == *p) { "go to this commit" } else { "its changes (the commit is further down the log than read so far)" };
                    if ui.link(RichText::new(short(p)).monospace().size(11.5)).on_hover_text(said).clicked() {
                        act = Some(DetailsAct::Parent(p.clone()));
                    }
                }
            }
            for r in &c.refs {
                let (label, color) = match (r.strip_prefix("HEAD -> "), r.strip_prefix("tag: ")) {
                    (Some(b), _) => (format!("\u{25cf} {b}"), theme::accent()),
                    (_, Some(t)) => (t.to_string(), theme::warn()),
                    _ => (r.clone(), theme::ansi(4)),
                };
                ui.label(RichText::new(label).size(11.5).color(color));
            }
        });
    }
    ui.add_space(2.0);
    let n = c.files.len();
    let merge = if c.parents.len() > 1 { " (from its first parent)" } else { "" };
    let more = if cut { ", more than shown" } else { "" };
    ui.label(faint(format!("{n} file{} changed{merge}{more}", if n == 1 { "" } else { "s" })));
    ScrollArea::vertical().id_salt("files").max_height(180.0).auto_shrink([false, true]).show(ui, |ui| {
        for f in &c.files {
            ui.horizontal(|ui| {
                let color = match f.status {
                    'A' => theme::ansi(2),
                    'D' => theme::ansi(1),
                    'R' | 'C' => theme::ansi(4),
                    _ => theme::warn(),
                };
                ui.label(RichText::new(f.status.to_string()).monospace().size(11.5).color(color));
                if let Some((a, r)) = f.lines {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(RichText::new(format!("\u{2212}{r}")).size(11.0).color(theme::ansi(1)));
                        ui.label(RichText::new(format!("+{a}")).size(11.0).color(theme::ansi(2)));
                        file_link(ui, f, rev, &mut act);
                    });
                } else {
                    file_link(ui, f, rev, &mut act);
                }
            });
        }
    });
    act
}

/// A file in a commit's details, its name first and its folder after it
/// (cut first when narrow), as VS Code and Fork list them: clicked, its
/// changes alone; twice, in a tab of its own.
fn file_link(ui: &mut Ui, f: &gitlog::FileStat, rev: &str, act: &mut Option<DetailsAct>) {
    let (dir, name) = f.path.rsplit_once('/').unwrap_or(("", &f.path));
    let mut job = egui::text::LayoutJob::default();
    let format = |size: f32, color: Color32| egui::TextFormat { font_id: egui::FontId::proportional(size), color, ..Default::default() };
    job.append(name, 0.0, format(12.0, theme::text()));
    if !dir.is_empty() {
        job.append(dir, 6.0, format(11.0, theme::text_faint()));
    }
    if let Some(old) = &f.old_path {
        job.append(&format!("\u{2190} {old}"), 6.0, format(11.0, theme::text_faint()));
    }
    let resp = ui
        .with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(egui::Label::new(job).sense(Sense::click()).truncate()))
        .inner
        .on_hover_text(format!("{}\nits changes alone (double-click: in a tab of its own)", f.path))
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let paths = f.old_path.iter().chain([&f.path]).cloned().collect::<Vec<_>>();
    if resp.double_clicked() {
        *act = Some(DetailsAct::File(rev.to_string(), paths, true));
    } else if resp.clicked() {
        *act = Some(DetailsAct::File(rev.to_string(), paths, false));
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
