//! The Git tab's commit: its message, Commit (or Amend) for what is staged,
//! Stage all and Unstage all.

use super::*;

impl App {
    pub(super) fn git_commit_box(&mut self, ui: &mut Ui, v: &Here, groups: &[Group; 4]) -> Option<Act> {
        let &Here { host, top, st, .. } = v;
        let msg_id = ui.make_persistent_id("git-message");
        if std::mem::take(&mut self.win.git.focus_message) {
            ui.memory_mut(|m| m.request_focus(msg_id));
        }
        // The commit keys (Keyboard shortcuts: git_commit), exactly as
        // bound: Ctrl+Alt+Enter is not Ctrl+Enter.
        let commit_keys = self.model.keys.map.iter().find(|(c, _)| *c == crate::ui_panels::Cmd::GitCommit).map(|(_, k)| k.clone()).unwrap_or_default();
        let commit_label = commit_keys.first().map(|k| k.label()).unwrap_or_else(|| "no key".into());
        let ctrl_enter = ui.memory(|m| m.has_focus(msg_id))
            && ui.input_mut(|i| {
                let at = i.events.iter().position(|e| matches!(e, egui::Event::Key { key, pressed: true, modifiers, .. } if commit_keys.iter().any(|s| s.matches(*key, *modifiers))));
                at.map(|p| i.events.remove(p)).is_some()
            });
        crate::widgets::field(ui, TextEdit::multiline(&mut self.win.git.message).id(msg_id).hint_text(format!("commit message (the first line a short summary) · {commit_label}: commit")).desired_rows(2).desired_width(f32::INFINITY));
        // Amend: for this work tree only (ticked in another, it is off, the
        // message typed before it put back).
        if self.win.git.amend.as_ref().is_some_and(|t| t != top) {
            self.amend_off();
        }
        let amend = self.win.git.amend.as_deref() == Some(top);
        let (act, amend_to) = self.git_commit_row(ui, v, groups, amend, ctrl_enter);
        match amend_to {
            Some(true) => {
                self.win.git.amend = Some(top.to_string());
                self.win.git.amend_saved = self.win.git.message.clone();
                self.win.git.amend_last = None;
                self.request(host, weft_core::agent::Op::Git { dir: top.to_string(), args: weft_core::agent::strings(["log", "-1", "--format=%B"]), input: None }, Pending::GitLastMessage { top: top.to_string() });
            }
            Some(false) => self.amend_off(),
            None => {}
        }
        // The last commit there already: made again, it is another one
        // (a force push to put it there).
        if amend {
            if let Some(up) = st.upstream.as_ref().filter(|_| st.ahead == 0) {
                ui.label(RichText::new(format!("the last commit is on {up} already: amended, pushing it needs a force push (others may have it)")).size(11.5).color(theme::warn()));
            }
        }
        if self.win.git.stage_conflicts.is_some() {
            ui.label(RichText::new(format!("{} file(s) in conflict: Stage all again takes them as resolved, markers and all", groups[0].files.len())).size(11.5).color(theme::warn()));
        }
        act
    }

    /// Commit, Amend, Stage all, Unstage all: what was asked, and Amend
    /// ticked or not.
    fn git_commit_row(&mut self, ui: &mut Ui, v: &Here, groups: &[Group; 4], amend: bool, ctrl_enter: bool) -> (Option<Act>, Option<bool>) {
        let &Here { st, busy, underway, .. } = v;
        let [conflicts, staged, unstaged, untracked] = groups.each_ref().map(|g| &g.files);
        let mut act: Option<Act> = None;
        let mut amend_to: Option<bool> = None;
        let no_head = st.oid.is_empty() || st.oid == "(initial)";
        ui.horizontal_wrapped(|ui| {
            let n = staged.len();
            let can = (amend || n > 0) && !self.win.git.message.trim().is_empty() && busy.is_none() && underway.is_none() && !(amend && self.win.git.amend_last.is_none());
            let tip = if underway.is_some() {
                "a merge or a rebase is in progress: Continue above"
            } else if amend && self.win.git.amend_last.is_none() {
                "reading the last commit's message"
            } else if !amend && n == 0 {
                "nothing staged: + a file below first"
            } else if self.win.git.message.trim().is_empty() {
                "write a message first"
            } else if amend {
                "the last commit made again: this message, and what is staged added to it (its key in the message: Keyboard shortcuts, git_commit)"
            } else {
                "commit what is staged (its key in the message: Keyboard shortcuts, git_commit)"
            };
            let label = match (amend, n) {
                (true, 0) => "Amend last commit".to_string(),
                (true, n) => format!("Amend with {n} file{}", if n == 1 { "" } else { "s" }),
                (false, n) => format!("Commit {n} file{}", if n == 1 { "" } else { "s" }),
            };
            if ui.add_enabled(can, egui::Button::new(label)).on_hover_text(tip).on_disabled_hover_text(tip).clicked() || ctrl_enter && can {
                self.win.git.committing = Some(self.win.git.message.clone());
                act = Some(if amend {
                    ("amend".into(), words(&["commit", "--amend", "-F", "-"]), Some(self.win.git.message.clone()))
                } else {
                    ("commit".into(), words(&["commit", "-F", "-"]), Some(self.win.git.message.clone()))
                });
            }
            let mut on = amend;
            let amend_tip = if no_head { "no commit yet to change" } else if underway.is_some() { "a merge or a rebase is in progress" } else { "change the last commit: its message filled in here, what is staged added to it (git commit --amend)" };
            if ui.add_enabled(amend || (!no_head && underway.is_none() && busy.is_none()), egui::Checkbox::new(&mut on, "Amend")).on_hover_text(amend_tip).on_disabled_hover_text(amend_tip).changed() {
                amend_to = Some(on);
            }
            let free = busy.is_none();
            if (!unstaged.is_empty() || !untracked.is_empty() || !conflicts.is_empty()) && ui.add_enabled(free, egui::Button::new("Stage all").small()).on_hover_text("git add -A: every change and new file").clicked() {
                // Conflicts too: asked first (staged, they are taken as
                // resolved, markers and all).
                if conflicts.is_empty() || self.win.git.stage_conflicts.is_some() {
                    self.win.git.stage_conflicts = None;
                    act = Some(("stage all".into(), words(&["add", "-A"]), None));
                } else {
                    self.win.git.stage_conflicts = Some(Instant::now());
                }
            }
            if !staged.is_empty() && ui.add_enabled(free, egui::Button::new("Unstage all").small()).on_hover_text("keep the changes, staged none").clicked() {
                act = Some(("unstage all".into(), words(&["reset", "-q"]), None));
            }
        });
        (act, amend_to)
    }
}
