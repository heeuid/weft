//! The Git tab's head: the branch, the remote's commands, what shows below
//! them, a merge or a rebase in progress.

use super::*;

impl App {
    /// The branch and how far from its upstream; fetch, pull and push; what
    /// is running.
    pub(super) fn git_head(&mut self, ui: &mut Ui, v: &Here, busy: Option<&(String, Instant)>) {
        let &Here { host, top, st, .. } = v;
        ui.horizontal_wrapped(|ui| {
            let short: String = st.oid.chars().take(7).collect();
            let branch = st.branch.clone().unwrap_or_else(|| if st.head == "(detached)" && !short.is_empty() { format!("detached at {short}") } else { format!("no branch {}", st.head) });
            ui.label(RichText::new(format!("\u{e0a0} {branch}")).strong());
            if let Some(u) = &st.upstream {
                let ab = match (st.ahead, st.behind) {
                    (0, 0) => "up to date".to_string(),
                    (a, 0) => format!("↑{a} to push"),
                    (0, b) => format!("↓{b} to pull"),
                    (a, b) => format!("↑{a} ↓{b}"),
                };
                ui.label(RichText::new(format!("{ab} · {u}")).size(11.5).color(theme::text_dim()));
            } else if st.branch.is_some() {
                ui.label(RichText::new("no upstream").size(11.5).color(theme::text_faint()));
            }
        });
        ui.label(RichText::new(weft_core::shown(top)).size(11.0).color(theme::text_faint()));
        ui.horizontal(|ui| {
            for (cmd, tip) in [("fetch", "fetch from the remote"), ("pull", "pull: fetch and merge (or rebase, as git is set)"), ("push", "push the branch")] {
                if ui.small_button(cmd).on_hover_text(format!("{tip}, in a terminal of {host} (it may ask for a password)")).clicked() {
                    self.git_in_terminal(host, top, cmd);
                }
            }
            if crate::icons::button(ui, crate::icons::Icon::Refresh, "ask git again").clicked() {
                self.git_refresh(host, top);
                self.refs_changed(host, top);
            }
            if let Some((b, _)) = busy {
                ui.label(RichText::new(format!("{b}…")).size(11.5).color(theme::text_faint()));
            }
        });
        // Long at it: waiting for something it will not get here?
        if let Some((b, since)) = busy.filter(|(_, t)| t.elapsed() > SLOW) {
            ui.horizontal_wrapped(|ui| {
                let why = if b == "commit" || b == "amend" { "a signing key's passphrase window may be open, or a hook still at work" } else { "a hook may still be at work" };
                ui.label(RichText::new(format!("{b}: {}s so far ({why})", since.elapsed().as_secs())).size(11.5).color(theme::warn()));
                if ui.small_button("stop waiting").on_hover_text("the buttons back now; git still runs there until it ends (2 minutes at most), its answer said when it comes").clicked() {
                    if let Some(r) = self.model.git.repos.get_mut(&(host.to_string(), top.to_string())) {
                        r.busy = None;
                    }
                }
            });
        }
    }

    /// The changes, the history or the branches: which shows.
    pub(super) fn git_sections(&mut self, ui: &mut Ui, host: &str, top: &str) {
        ui.horizontal(|ui| {
            use crate::gitlog_ui::Section;
            for (s, label, tip) in [
                (Section::Changes, "Changes", "what changed: stage, discard, commit"),
                (Section::History, "Log", "the log: its graph, find a commit, see its changes"),
                (Section::Refs, "Branches", "branches, remote branches, tags and stashes: check out, make, rename, delete; stash and apply"),
            ] {
                if ui.selectable_label(self.win.git.section == s, RichText::new(label).size(12.5)).on_hover_text(tip).clicked() {
                    // The branches read again on coming to them (a fetch,
                    // a stash or a tag made in a terminal moves no HEAD).
                    if s == Section::Refs && self.win.git.section != s {
                        self.refs_changed(host, top);
                    }
                    self.win.git.section = s;
                }
            }
        });
    }

    /// A merge, a rebase… in progress: go on with it, or back out of it.
    pub(super) fn git_underway(&mut self, ui: &mut Ui, v: &Here, u: Underway) {
        let &Here { host, top, st, busy, .. } = v;
        let conflicted = st.files.iter().any(|f| f.conflict);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("{} in progress", u.word())).strong().color(theme::warn()));
            let sequence = u == Underway::Sequence;
            let tip = if sequence {
                "between commits of a cherry-pick or a revert: git cherry-pick --continue (or revert --continue, --abort) in a terminal"
            } else if conflicted {
                "resolve the conflicts first (+ each one)"
            } else if u == Underway::Merge {
                "commit what is staged (the message typed, else git's) and end the merge"
            } else {
                "go on: what is staged committed with git's message, and on to the next step"
            };
            if ui.add_enabled(!sequence && !conflicted && busy.is_none(), egui::Button::new("Continue").small()).on_hover_text(tip).on_disabled_hover_text(tip).clicked() {
                // Its own message (the editor it would open: none, GIT_EDITOR
                // is "true" for weft's git).
                let mut a = vec![u.word().to_string(), "--continue".into()];
                let mut input = None;
                // A merge's own message, if one was typed (a cherry-pick's
                // or a revert's --continue goes on to their next commits).
                if u == Underway::Merge && !self.win.git.message.trim().is_empty() {
                    a = vec!["commit".into(), "-F".into(), "-".into()];
                    input = Some(self.win.git.message.clone());
                    self.win.git.committing = Some(self.win.git.message.clone());
                }
                let what = if input.is_some() { "commit" } else { "continue" };
                self.git_run(host, top, what, a, input);
            }
            let armed = self.win.git.abort.is_some();
            if !sequence && ui.add_enabled(busy.is_none(), egui::Button::new(RichText::new(if armed { "Abort?" } else { "Abort" }).color(if armed { theme::error() } else { theme::text_dim() })).small()).on_hover_text(format!("git {} --abort: back to before it (press again within 5 s)", u.word())).clicked() {
                if armed {
                    self.win.git.abort = None;
                    self.git_run(host, top, "abort", vec![u.word().into(), "--abort".into()], None);
                } else {
                    self.win.git.abort = Some(Instant::now());
                }
            }
        });
    }
}
