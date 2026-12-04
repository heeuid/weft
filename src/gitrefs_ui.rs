//! The Git tab's Branches: a work tree's branches, remote branches, tags
//! and stashes (weft_core::gitrefs), found by a search. A click shows a
//! ref's commit (a stash's changes) in the editor's place; a branch
//! double-clicked is checked out; each one's menu checks it out, makes a
//! branch there, renames, deletes, shows it in the Log, compares it with
//! the work tree; a stash is applied, popped or dropped. Deleting or
//! dropping asks for a second press.

use crate::app::{App, Pending};
use crate::diffview::DiffSpec;
use crate::theme;
use egui::{RichText, TextEdit, Ui};
use serde_json::Value;
use std::time::{Duration, Instant};
use weft_core::gitlog;
use weft_core::gitrefs::{self, Act, Ref, RefKind, Stash};

/// A delete or a drop pressed once goes when pressed again within this.
const ARMED: Duration = Duration::from_secs(5);

/// A work tree's branches, tags and stashes as last read: the same for
/// every window (`model.git.refs`).
#[derive(Default)]
pub struct RefsData {
    pub refs: Vec<Ref>,
    pub stashes: Vec<Stash>,
    asking: u64,
    /// The answers still to come for this asking (refs, stashes).
    waiting: u8,
    /// What git said when the refs, the stashes could not be read.
    pub error: Option<String>,
    stash_error: Option<String>,
    /// An answer cut short (too many to show all).
    cut: (bool, bool),
}

/// A window's Branches section of a work tree (`win.git.refs`).
#[derive(Default)]
pub struct RefsView {
    pub query: String,
    pub stash_message: String,
    /// What a click showed last (a ref's full name, a stash's hash).
    pub selected: Option<String>,
    /// A branch being renamed: its name, the new one typed, its field
    /// given the keys yet (once: a click elsewhere then takes them).
    pub renaming: Option<(String, String, bool)>,
    /// A delete or drop pressed once, and when.
    armed: Option<(String, Instant)>,
    /// A row's height as last drawn: a row out of sight is only its space
    /// (thousands of tags or remote branches stay quick).
    row_h: f32,
    /// The rows drawn last time (in sight).
    pub drawn: usize,
}

impl RefsView {
    fn armed(&self, what: &str) -> bool {
        self.armed.as_ref().is_some_and(|(w, t)| w == what && t.elapsed() < ARMED)
    }
}

/// A ref's check out: a remote branch's as the local branch following it
/// if there is one (as git's own switch would), a word if one of its name
/// follows something else (git would refuse a second).
fn checkout(refs: &[Ref], r: &Ref) -> Result<Act, String> {
    if r.kind != RefKind::Remote {
        return Ok(Act::Checkout(r.clone()));
    }
    let branches = || refs.iter().filter(|b| b.kind == RefKind::Branch);
    if let Some(local) = branches().find(|b| b.upstream == r.name()) {
        return Ok(Act::Checkout(local.clone()));
    }
    let name = r.name().split_once('/').map_or(r.name(), |(_, n)| n);
    match branches().find(|b| b.name() == name) {
        Some(_) => Err(format!("a branch {name} is here already, following something else: check that one out, or make a new branch here")),
        None => Ok(Act::Checkout(r.clone())),
    }
}

/// A ref's commit, as git takes it (an annotated tag's own hash is the
/// tag's: git show would print the tag before the commit's changes).
fn commit_of(r: &Ref) -> String {
    format!("{}^{{commit}}", r.hash)
}

impl App {
    /// The refs and stashes asked for.
    pub fn refs_ask(&mut self, host: &str, top: &str) {
        let v = self.model.git.refs.entry((host.to_string(), top.to_string())).or_default();
        v.asking += 1;
        v.waiting = 2;
        let asking = v.asking;
        self.request(host, weft_core::agent::Op::Git { dir: top.into(), args: weft_core::agent::strings(gitrefs::REF_ARGS), input: None }, Pending::GitRefList { top: top.to_string(), asking });
        self.request(host, weft_core::agent::Op::Git { dir: top.into(), args: weft_core::agent::strings(gitrefs::STASH_ARGS), input: None }, Pending::GitStashList { top: top.to_string(), asking });
    }

    /// Something changed there (a command of ours, HEAD moved): asked
    /// again if they were.
    pub fn refs_changed(&mut self, host: &str, top: &str) {
        if self.model.git.refs.contains_key(&(host.to_string(), top.to_string())) {
            self.refs_ask(host, top);
        }
    }

    /// The refs or the stashes came.
    #[allow(clippy::too_many_arguments)]
    pub fn on_git_ref_list(&mut self, host: &str, top: String, asking: u64, stashes: bool, ok: bool, r: &Value, err: String) {
        let Some(v) = self.model.git.refs.get_mut(&(host.to_string(), top)) else { return };
        if v.asking != asking {
            return;
        }
        v.waiting = v.waiting.saturating_sub(1);
        let code = r["code"].as_i64().unwrap_or(-1);
        let out = r["out"].as_str().unwrap_or("");
        let failed = (!(ok && code == 0)).then(|| {
            let said = r["err"].as_str().unwrap_or("").trim().lines().last().unwrap_or("").to_string();
            if ok { if said.is_empty() { "git failed".into() } else { said } } else { err }
        });
        let cut = r["cut"].as_bool().unwrap_or(false);
        if stashes {
            if failed.is_none() {
                v.stashes = gitrefs::parse_stashes(out);
            }
            (v.stash_error, v.cut.1) = (failed, cut);
        } else {
            if failed.is_none() {
                v.refs = gitrefs::parse_refs(out);
            }
            (v.error, v.cut.0) = (failed, cut);
        }
    }

    /// The stashes as they are now, for a pop or drop of one (by its
    /// number now: another put away since moved it).
    pub fn on_git_stash_then(&mut self, host: &str, top: String, hash: String, pop: bool, ok: bool, r: &Value) {
        self.git_set_busy(host, &top, None);
        let now = if ok && r["code"].as_i64() == Some(0) { gitrefs::parse_stashes(r["out"].as_str().unwrap_or("")) } else { Vec::new() };
        match now.into_iter().find(|s| s.hash == hash) {
            Some(s) => self.refs_act(host, &top, if pop { Act::Pop(s.name) } else { Act::Drop(s.name) }),
            None => {
                self.toast(format!("git stash {}: that stash is gone (the list changed): read again", if pop { "pop" } else { "drop" }), crate::app::ToastKind::Error);
                self.refs_ask(host, &top);
            }
        }
    }

    /// A pop or drop: the stashes read again first (busy meanwhile).
    fn stash_then(&mut self, host: &str, top: &str, hash: String, pop: bool) {
        self.git_set_busy(host, top, Some(if pop { "pop stash" } else { "drop stash" }));
        self.request(host, weft_core::agent::Op::Git { dir: top.into(), args: weft_core::agent::strings(gitrefs::STASH_ARGS), input: None }, Pending::GitStashThen { top: top.to_string(), hash, pop });
    }

    fn refs_act(&mut self, host: &str, top: &str, act: Act) {
        match act.args() {
            Some(args) => self.git_command(host, top, &act.what(), args),
            None => self.toast(format!("git {}: not a name git takes", act.what()), crate::app::ToastKind::Error),
        }
    }

    /// The Branches section of the Git tab. `clean`: nothing to stash.
    pub fn ui_git_refs(&mut self, ui: &mut Ui, host: &str, top: &str, clean: bool) {
        let q_id = self.win.panel_id(("git-refs-q", host, top));
        let key = (host.to_string(), top.to_string());
        if !self.model.git.refs.contains_key(&key) {
            self.refs_ask(host, top);
        }
        let busy = self.git_busy(host, top);
        let mut act: Option<Act> = None;
        let mut show: Option<(DiffSpec, bool)> = None;
        let mut naming: Option<crate::gitlog_ui::Naming> = None;
        let mut in_log: Option<String> = None;
        let mut copy: Option<String> = None;
        let mut said: Option<String> = None;
        // A pop or drop (the stash's hash; true: pop).
        let mut stash_then: Option<(String, bool)> = None;
        let mut ask = false;
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let Some(d) = self.model.git.refs.get(&key) else { return };
        let v = self.win.git.refs.entry(key.clone()).or_default();
        if v.armed.as_ref().is_some_and(|(_, t)| t.elapsed() >= ARMED) {
            v.armed = None;
        }
        if v.armed.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        ui.horizontal(|ui| {
            crate::widgets::field(ui, TextEdit::singleline(&mut v.query).id(q_id).hint_text("find a branch, tag or stash\u{2026}").desired_width((ui.available_width() - 40.0).max(80.0)));
            if crate::icons::button(ui, crate::icons::Icon::Refresh, "read them again").clicked() {
                ask = true;
            }
            if d.waiting > 0 {
                ui.spinner();
            }
        });
        for e in [&d.error, &d.stash_error].into_iter().flatten() {
            ui.colored_label(theme::error(), e);
        }
        if d.cut.0 || d.cut.1 {
            ui.label(RichText::new("too many to show all: the first ones only").size(11.5).color(theme::warn()));
        }
        if !d.refs.is_empty() && !d.refs.iter().any(|r| r.head) {
            ui.label(RichText::new("no branch checked out (HEAD detached: a commit of its own)").size(11.5).color(theme::text_faint()));
        }
        let tf = crate::find::TextFilter::new(&v.query);
        v.drawn = 0;
        egui::ScrollArea::vertical().id_salt(("git-refs", host, top)).auto_shrink([false, false]).show(ui, |ui| {
            for (kind, title) in [(RefKind::Branch, "Branches"), (RefKind::Remote, "Remote branches"), (RefKind::Tag, "Tags")] {
                let rows: Vec<usize> = (0..d.refs.len()).filter(|&i| d.refs[i].kind == kind && (tf.hit(d.refs[i].name()) || tf.hit(&d.refs[i].subject))).collect();
                if rows.is_empty() && kind != RefKind::Branch {
                    continue;
                }
                egui::CollapsingHeader::new(RichText::new(format!("{title} \u{00b7} {}", rows.len())).size(12.0)).id_salt(("git-refs-kind", title)).default_open(true).show(ui, |ui| {
                    if rows.is_empty() {
                        ui.label(RichText::new(if v.query.is_empty() { "none yet" } else { "none found" }).size(12.0).color(theme::text_faint()));
                    }
                    for i in rows {
                        let renamed = kind == RefKind::Branch && v.renaming.as_ref().is_some_and(|(f, _, _)| f == d.refs[i].name());
                        if v.row_h > 0.0 && !renamed && !ui.is_rect_visible(egui::Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), v.row_h))) {
                            ui.allocate_space(egui::vec2(1.0, v.row_h));
                            continue;
                        }
                        let r = d.refs[i].clone();
                        v.drawn += 1;
                        // (Each row's ids its own: a menu open stays on its
                        // ref when one above comes or goes.)
                        ui.push_id(&r.full, |ui| {
                            // A branch being renamed: its new name, in its place.
                            if let Some((from, to, focused)) = v.renaming.as_mut().filter(|(f, _, _)| kind == RefKind::Branch && f == r.name()) {
                                let mut done = None;
                                ui.horizontal(|ui| {
                                    let t = crate::widgets::field(ui, TextEdit::singleline(to).desired_width((ui.available_width() - 120.0).max(80.0)));
                                    if !std::mem::replace(focused, true) {
                                        t.request_focus();
                                    }
                                    let bad = gitlog::option_like(to) || to.trim().contains(char::is_whitespace) || to.trim().is_empty();
                                    let enter = t.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                                    if (ui.add_enabled(!bad && busy.is_none(), egui::Button::new("Rename")).clicked() || enter) && !bad && busy.is_none() {
                                        done = Some(true);
                                    }
                                    if ui.button("Cancel").clicked() || (t.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
                                        done = Some(false);
                                    }
                                });
                                match done {
                                    Some(true) => {
                                        act = Some(Act::Rename { from: from.clone(), to: to.clone() });
                                        v.renaming = None;
                                    }
                                    Some(false) => v.renaming = None,
                                    None => {}
                                }
                                return;
                            }
                            let sel = v.selected.as_deref() == Some(r.full.as_str());
                            let mut text = if r.head { format!("\u{25cf} {}", r.name()) } else { r.name().to_string() };
                            text = weft_core::shown(&text).into_owned();
                            let row = ui.horizontal(|ui| {
                                let l = ui.selectable_label(sel, RichText::new(text).size(12.5).color(if r.head { theme::accent() } else { theme::text() }));
                                let side = if !r.track.is_empty() { r.track.clone() } else { format!("{} \u{00b7} {}", &r.hash[..7], gitlog::ago(r.time, now)) };
                                ui.label(RichText::new(side).size(11.0).color(theme::text_faint()));
                                l
                            });
                            v.row_h = row.response.rect.height();
                            let resp = row.inner;
                            let tip = format!("{}\n{} {}{}", r.full, r.hash, r.subject, if r.upstream.is_empty() { String::new() } else { format!("\nfollows {}", r.upstream) });
                            let resp = resp.on_hover_text(tip);
                            if resp.clicked() {
                                v.selected = Some(r.full.clone());
                                show = Some((DiffSpec::Commit { rev: commit_of(&r), paths: Vec::new() }, true));
                            }
                            if resp.double_clicked() {
                                if kind == RefKind::Branch && !r.head {
                                    match &busy {
                                        None => act = Some(Act::Checkout(r.clone())),
                                        Some(b) => said = Some(format!("{b} is still running")),
                                    }
                                } else {
                                    show = Some((DiffSpec::Commit { rev: commit_of(&r), paths: Vec::new() }, false));
                                }
                            }
                            resp.context_menu(|ui| {
                                let idle = busy.is_none();
                                let checkout = match kind {
                                    RefKind::Branch => "Check out",
                                    RefKind::Remote => "Check out as a local branch",
                                    RefKind::Tag => "Check out (its commit, no branch)",
                                };
                                if ui.add_enabled(idle && !r.head, egui::Button::new(checkout)).clicked() {
                                    match self::checkout(&d.refs, &r) {
                                        Ok(a) => act = Some(a),
                                        Err(e) => said = Some(e),
                                    }
                                    ui.close_menu();
                                }
                                if ui.add_enabled(idle, egui::Button::new("New branch here\u{2026}")).clicked() {
                                    naming = Some(crate::gitlog_ui::Naming { host: host.to_string(), top: top.to_string(), at: commit_of(&r), tag: false, name: String::new(), message: String::new(), switch: true, focused: false });
                                    ui.close_menu();
                                }
                                if kind == RefKind::Branch && ui.add_enabled(idle, egui::Button::new("Rename\u{2026}")).clicked() {
                                    v.renaming = Some((r.name().to_string(), r.name().to_string(), false));
                                    ui.close_menu();
                                }
                                ui.separator();
                                if ui.button("Show in the Log").on_hover_text("the Log with this one's commits only").clicked() {
                                    in_log = Some(r.full.clone());
                                    ui.close_menu();
                                }
                                if ui.button("Compare with the work tree").clicked() {
                                    show = Some((DiffSpec::Since { rev: commit_of(&r), paths: Vec::new() }, false));
                                    ui.close_menu();
                                }
                                if ui.button("Copy name").clicked() {
                                    copy = Some(r.name().to_string());
                                    ui.close_menu();
                                }
                                match kind {
                                    RefKind::Branch => {
                                        ui.separator();
                                        if ui.add_enabled(idle && !r.head, egui::Button::new("Delete")).on_hover_text("git branch -d: only one merged already").clicked() {
                                            act = Some(Act::DeleteBranch { name: r.name().to_string(), force: false });
                                            ui.close_menu();
                                        }
                                        let what = format!("force {}", r.full);
                                        let label = if v.armed(&what) { "Delete even if not merged: press again" } else { "Delete even if not merged\u{2026}" };
                                        if ui.add_enabled(idle && !r.head, egui::Button::new(RichText::new(label).color(theme::error()))).on_hover_text("git branch -D: its commits no branch has are lost (a second press)").clicked() {
                                            if v.armed(&what) {
                                                act = Some(Act::DeleteBranch { name: r.name().to_string(), force: true });
                                                v.armed = None;
                                                ui.close_menu();
                                            } else {
                                                v.armed = Some((what, Instant::now()));
                                            }
                                        }
                                    }
                                    RefKind::Tag => {
                                        ui.separator();
                                        let what = format!("delete {}", r.full);
                                        let label = if v.armed(&what) { "Delete tag: press again" } else { "Delete tag\u{2026}" };
                                        if ui.add_enabled(idle, egui::Button::new(RichText::new(label).color(theme::error()))).on_hover_text("git tag -d (here only; a pushed tag stays on the remote)").clicked() {
                                            if v.armed(&what) {
                                                act = Some(Act::DeleteTag(r.name().to_string()));
                                                v.armed = None;
                                                ui.close_menu();
                                            } else {
                                                v.armed = Some((what, Instant::now()));
                                            }
                                        }
                                    }
                                    RefKind::Remote => {}
                                }
                            });
                        });
                    }
                });
            }
            // Stashes: the changes put away, and each one put away before.
            let stashes: Vec<Stash> = d.stashes.iter().filter(|s| tf.hit(&s.subject) || tf.hit(&s.name)).cloned().collect();
            egui::CollapsingHeader::new(RichText::new(format!("Stashes \u{00b7} {}", stashes.len())).size(12.0)).id_salt("git-refs-stashes").default_open(true).show(ui, |ui| {
                ui.horizontal(|ui| {
                    crate::widgets::field(ui, TextEdit::singleline(&mut v.stash_message).hint_text("what it is (optional)").desired_width((ui.available_width() - 110.0).max(80.0)));
                    let tip = if clean { "nothing changed to put away" } else { "put the changes away (untracked files too): git stash push --include-untracked" };
                    if ui.add_enabled(busy.is_none() && !clean, egui::Button::new("Stash changes")).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                        act = Some(Act::Stash(std::mem::take(&mut v.stash_message)));
                    }
                });
                if stashes.is_empty() {
                    ui.label(RichText::new(if v.query.is_empty() { "none yet" } else { "none found" }).size(12.0).color(theme::text_faint()));
                }
                for s in stashes {
                    ui.push_id(&s.hash, |ui| {
                        let sel = v.selected.as_deref() == Some(s.hash.as_str());
                        // Its changes: against the commit it was made on.
                        let spec = DiffSpec::Between { from: format!("{}^1", s.hash), to: s.hash.clone(), paths: Vec::new() };
                        let resp = ui
                            .horizontal(|ui| {
                                let l = ui.selectable_label(sel, RichText::new(weft_core::shown(&s.subject)).size(12.5));
                                ui.label(RichText::new(format!("{} \u{00b7} {}", s.name, gitlog::ago(s.time, now))).size(11.0).color(theme::text_faint()));
                                l
                            })
                            .inner
                            .on_hover_text(format!("{}\n{}\n(files not tracked then are kept too, not shown here)", s.name, s.subject));
                        if resp.clicked() {
                            v.selected = Some(s.hash.clone());
                            show = Some((spec.clone(), true));
                        }
                        if resp.double_clicked() {
                            show = Some((spec.clone(), false));
                        }
                        resp.context_menu(|ui| {
                            let idle = busy.is_none();
                            if ui.add_enabled(idle, egui::Button::new("Apply")).on_hover_text("its changes back, the stash kept").clicked() {
                                act = Some(Act::Apply(s.hash.clone()));
                                ui.close_menu();
                            }
                            if ui.add_enabled(idle, egui::Button::new("Pop")).on_hover_text("its changes back, the stash dropped (kept if they clash)").clicked() {
                                stash_then = Some((s.hash.clone(), true));
                                ui.close_menu();
                            }
                            if ui.button("Show its changes in a tab").clicked() {
                                show = Some((spec.clone(), false));
                                ui.close_menu();
                            }
                            ui.separator();
                            let what = format!("drop {}", s.hash);
                            let label = if v.armed(&what) { "Drop: press again" } else { "Drop\u{2026}" };
                            if ui.add_enabled(idle, egui::Button::new(RichText::new(label).color(theme::error()))).on_hover_text("its changes are lost (a second press)").clicked() {
                                if v.armed(&what) {
                                    stash_then = Some((s.hash.clone(), false));
                                    v.armed = None;
                                    ui.close_menu();
                                } else {
                                    v.armed = Some((what, Instant::now()));
                                }
                            }
                        });
                    });
                }
            });
        });
        if ask {
            self.refs_ask(host, top);
        }
        if let Some(a) = act {
            self.refs_act(host, top, a);
        }
        if let Some((hash, pop)) = stash_then {
            self.stash_then(host, top, hash, pop);
        }
        if let Some(e) = said {
            self.toast(e, crate::app::ToastKind::Info);
        }
        if let Some((spec, preview)) = show {
            self.open_diff(host, top, spec, preview);
        }
        if let Some(n) = naming {
            self.win.git.naming = Some(n);
        }
        if let Some(text) = copy {
            ui.ctx().copy_text(text);
        }
        if let Some(full) = in_log {
            let h = self.win.git.history.entry(key.clone()).or_default();
            h.all = false;
            h.refs = vec![full];
            // Its commits, not a search's left in the field.
            h.query.clear();
            self.win.git.section = crate::gitlog_ui::Section::History;
            self.history_ask(host, top, false);
        }
    }
}
