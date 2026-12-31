//! Asking before something is lost: closing an editor file with unsaved
//! changes, closing a terminal where a command is still running, and
//! closing or restarting weft with either. Each can be switched off (the
//! box in the dialog, or the palette's "Ask before…" commands).

use crate::app::*;
use crate::theme;
use egui::{vec2, RichText};

/// What is waiting for an answer.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    /// Close editor tabs around this file (host, path).
    Files { target: (String, String), which: CloseWhich },
    /// Close these terminal panes.
    Panes(Vec<usize>),
    /// Close weft, or restart it.
    Quit { restart: bool },
    /// Close weft, and end the shells it has on other hosts (held.rs).
    EndQuit,
}

impl Ask {
    /// All of weft closes, from whichever window it was asked.
    fn everywhere(&self) -> bool {
        matches!(self, Ask::EndQuit | Ask::Quit { restart: true })
    }
}

pub struct Confirm {
    pub ask: Ask,
    /// The files with unsaved changes this would lose (host, path).
    pub unsaved: Vec<(String, String)>,
    /// The commands this would end.
    pub running: Vec<String>,
    /// Keys are held back while asked; Enter answers once it has been seen.
    pub quiet: crate::modal::Quiet,
    pub said: Option<crate::modal::Said>,
}

impl Confirm {
    fn new(ask: Ask, unsaved: Vec<(String, String)>, running: Vec<String>) -> Self {
        Confirm { ask, unsaved, running, quiet: Default::default(), said: None }
    }
}

/// After "Save": what goes on once these files are saved.
pub struct AfterSave {
    pub ask: Ask,
    pub files: Vec<(String, String)>,
    /// The question was asked and answered (else weft is only waiting for
    /// saves that were under way, and still has to ask).
    pub asked: bool,
}

impl App {
    /// The file would lose changes when closed (memos save themselves,
    /// unless their last write failed; scratch buffers are not files).
    fn unsaved(&self, f: &Document) -> bool {
        f.dirty && !f.scratch && (!self.is_memo(f) || f.memo_failed)
    }

    /// What is running in a pane that closing it would end: a command the
    /// shell marked as started and not finished, or a full-screen program.
    /// (Without shell integration only the latter can be told.)
    pub fn running_in(&self, id: usize) -> Option<String> {
        let p = self.model.panes.get(&id)?;
        if p.exited || p.pty.is_none() {
            return None;
        }
        let block = p.term.blocks.last().filter(|b| b.started.is_some() && b.end_line.is_none());
        // One an Enter started in a shell that marks no start (dash, ksh);
        // one guessed out of sight (tcsh, a plain ssh).
        if let (None, Some(cmd)) = (block, p.term.pending_command()) {
            return Some(if cmd.trim().is_empty() { "a command".to_string() } else { cmd.trim().to_string() });
        }
        if block.is_none() && !p.term.alt_active && p.term.running() {
            return Some("a command".to_string());
        }
        match block {
            Some(b) => Some(if b.command.trim().is_empty() { "a command".to_string() } else { b.command.trim().to_string() }),
            None if p.term.alt_active => Some("a full-screen program".to_string()),
            None => None,
        }
    }

    fn unsaved_among(&self, at: usize, which: CloseWhich) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = self.files_to_close(at, which).into_iter().map(|i| self.tab_doc(i).unwrap()).filter(|f| self.unsaved(f)).map(|f| (f.host.clone(), f.path.clone())).collect();
        found.reverse();
        found
    }

    /// Close editor tabs, asking first when changes would be lost.
    pub fn ask_close_files(&mut self, at: usize, which: CloseWhich) {
        // Memos written now: one that can't be is asked about.
        self.flush_memos();
        let unsaved = if self.model.settings.confirm_unsaved { self.unsaved_among(at, which) } else { Vec::new() };
        let Some(f) = self.tab_doc(at) else { return };
        if unsaved.is_empty() {
            self.close_files(at, which);
        } else {
            self.win.confirm = Some(Confirm::new(Ask::Files { target: (f.host.clone(), f.path.clone()), which }, unsaved, Vec::new()));
            self.win.focus_term = false;
        }
    }

    /// Close terminal panes, asking first when a command is still running.
    pub fn ask_close_panes(&mut self, ids: Vec<usize>) {
        let running: Vec<String> = if self.model.settings.confirm_running { ids.iter().filter_map(|id| self.running_in(*id)).collect() } else { Vec::new() };
        if running.is_empty() {
            for id in ids {
                self.close_pane(id);
            }
        } else {
            self.win.confirm = Some(Confirm::new(Ask::Panes(ids), Vec::new(), running));
            self.win.focus_term = false;
        }
    }

    /// Close the terminal tabs around tab `at`, asking as above.
    pub fn ask_close_tabs(&mut self, at: usize, which: CloseWhich) {
        let mut ids = Vec::new();
        for ti in tabs_to_close(self.win.tabs.len(), at, which) {
            self.win.tabs[ti].root.leaves(&mut ids);
        }
        if self.model.settings.confirm_running && ids.iter().any(|id| self.running_in(*id).is_some()) {
            self.ask_close_panes(ids);
        } else {
            self.close_tabs(at, which);
        }
    }

    /// May weft close (or restart) now? When something would be lost it
    /// asks instead, and the answer closes it.
    /// The files closing asks about: this window's, and with the main one
    /// (or a restart, from any window) every window's: they all close.
    fn quit_files(&self, restart: bool) -> impl Iterator<Item = &Document> {
        let all = self.quits_all(restart);
        let elsewhere = |id: crate::model::DocId| self.others.iter().any(|w| w.editor.tabs.iter().any(|t| t.doc == id));
        self.model.docs.iter().filter(move |(id, _)| all || self.win.editor.tabs.iter().any(|t| t.doc == *id) && !elsewhere(*id)).map(|(_, d)| d)
    }

    /// Does closing here close all of weft? The main window's close does,
    /// and so does a restart, whichever window it was chosen in.
    fn quits_all(&self, restart: bool) -> bool {
        restart || self.win.win_no == 0
    }

    pub fn may_quit(&mut self, restart: bool) -> bool {
        self.may_close(Ask::Quit { restart })
    }

    /// The same, the shells on other hosts to be ended with it.
    pub fn quit_ending_held(&mut self) {
        if self.may_close(Ask::EndQuit) {
            self.carry_out(Ask::EndQuit);
        }
    }

    /// Files changed since closing weft was answered: asked about.
    pub fn ask_quit_over(&mut self, files: Vec<(String, String)>) {
        self.win.confirm = Some(Confirm::new(Ask::Quit { restart: false }, files, Vec::new()));
        self.win.focus_term = false;
    }

    fn may_close(&mut self, ask: Ask) -> bool {
        let restart = ask.everywhere();
        // Memos written now: one that can't be is asked about.
        self.flush_memos();
        if self.model.quit_confirmed {
            return true;
        }
        // The main window closes weft and every window with it; another,
        // only itself: the files and sessions asked about are those.
        let all = self.quits_all(restart);
        // A save still on its way is waited for: closing now would leave
        // the file as it was before Ctrl+S.
        let saving: Vec<(String, String)> = self.quit_files(restart).filter(|f| f.saving).map(|f| (f.host.clone(), f.path.clone())).collect();
        if !saving.is_empty() {
            if self.win.after_save.is_none() {
                self.win.after_save = Some(AfterSave { ask, files: saving, asked: false });
            }
            return false;
        }
        let unsaved: Vec<(String, String)> = if self.model.settings.confirm_unsaved { self.quit_files(restart).filter(|f| self.unsaved(f)).map(|f| (f.host.clone(), f.path.clone())).collect() } else { Vec::new() };
        let mut ids: Vec<usize> = if all { self.model.panes.keys().copied().collect() } else { self.window_panes() };
        ids.sort();
        if all && ask != Ask::EndQuit {
            // (A shell its host holds goes on when weft closes.)
            ids.retain(|id| !self.model.panes.get(id).is_some_and(|p| p.hold.as_ref().is_some_and(|h| h.is_kept())));
        }
        let running: Vec<String> = if self.model.settings.confirm_running { ids.iter().filter_map(|id| self.running_in(*id)).collect() } else { Vec::new() };
        if unsaved.is_empty() && running.is_empty() {
            return true;
        }
        self.win.confirm = Some(Confirm::new(ask, unsaved, running));
        self.win.focus_term = false;
        false
    }

    /// Do what was asked about, now.
    fn carry_out(&mut self, ask: Ask) {
        match ask {
            Ask::Files { target, which } => {
                if let Some(at) = self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| f.host == target.0 && f.path == target.1) {
                    self.close_files(at, which);
                }
            }
            Ask::Panes(ids) => {
                for id in ids {
                    if self.model.panes.contains_key(&id) {
                        self.close_pane(id);
                    }
                }
            }
            Ask::EndQuit => {
                let lost = self.unsaved_for(&Ask::EndQuit);
                self.end_all_held(lost);
            }
            Ask::Quit { restart } if !self.quits_all(restart) => self.win.window_closed = true,
            Ask::Quit { restart } => {
                self.model.quit_confirmed = true;
                if restart {
                    self.restart();
                } else {
                    self.model.ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
                }
            }
        }
    }

    /// "Save" was chosen: once every file is saved, go on; if one can't be
    /// (it changed on disk, the host is gone), stay, with the file as it is.
    fn after_save(&mut self) {
        let Some(wait) = self.win.after_save.as_ref() else { return };
        let files: Vec<&Document> = wait.files.iter().filter_map(|k| self.model.docs.find(&k.0, |p| p == k.1).map(|id| &self.model.docs[id])).collect();
        if files.iter().any(|f| f.saving) {
            return;
        }
        let failed = files.iter().find(|f| f.dirty).map(|f| f.path.rsplit('/').next().unwrap_or(&f.path).to_string());
        let Some(wait) = self.win.after_save.take() else { return };
        if let Some(name) = failed {
            self.toast(format!("{name} could not be saved: nothing was closed"), ToastKind::Error);
            return;
        }
        // The saves took a while and something else was changed meanwhile:
        // that is asked about, not closed with the rest. (What was running
        // was shown and accepted with the first question.)
        if let (false, Ask::Quit { .. } | Ask::EndQuit) = (wait.asked, &wait.ask) {
            // Only waited for saves under way: now ask what there is to ask.
            if self.may_close(wait.ask.clone()) {
                self.carry_out(wait.ask);
            }
            return;
        }
        let unsaved = self.unsaved_for(&wait.ask);
        if unsaved.is_empty() {
            self.carry_out(wait.ask);
        } else {
            self.win.confirm = Some(Confirm::new(wait.ask, unsaved, Vec::new()));
            self.win.focus_term = false;
        }
    }

    /// The files with unsaved changes that this would close, now.
    pub fn unsaved_for(&self, ask: &Ask) -> Vec<(String, String)> {
        if !self.model.settings.confirm_unsaved {
            return Vec::new();
        }
        match ask {
            Ask::Files { target, which } => match self.win.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| f.host == target.0 && f.path == target.1) {
                Some(at) => self.unsaved_among(at, *which),
                None => Vec::new(),
            },
            Ask::Panes(_) => Vec::new(),
            Ask::Quit { .. } | Ask::EndQuit => self.quit_files(ask.everywhere()).filter(|f| self.unsaved(f)).map(|f| (f.host.clone(), f.path.clone())).collect(),
        }
    }

    /// ssh's question about a host's key it has not seen (its own words:
    /// the host, the key's fingerprint), for a connection weft gave a
    /// password to: "Trust and connect" trusts the key (ssh keeps it in
    /// known_hosts); "Don't connect" or closing it does not.
    pub fn ui_host_key(&mut self, ctx: &egui::Context) {
        if self.model.auth.answers_host_keys {
            self.model.auth.host_keys.extend(weft_core::secret::host_key_questions());
        }
        let Some(q) = self.model.auth.host_keys.first() else { return };
        let mut answer = None;
        let mut open = true;
        crate::widgets::dialog(ctx, "Trust this host's key?", vec2(520.0, 220.0)).question().open(&mut open).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                ui.label(RichText::new(q.prompt.trim()).monospace().size(12.0));
            });
            ui.add_space(6.0);
            ui.label(RichText::new("Check the fingerprint with the host's owner. Trusting it, ssh keeps the key and trusts it from now on.").size(11.5).color(theme::text_faint()));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Trust and connect").clicked() {
                    answer = Some(true);
                }
                if ui.button("Don't connect").clicked() {
                    answer = Some(false);
                }
            });
        });
        if !open {
            answer = Some(false);
        }
        if let Some(yes) = answer {
            let q = self.model.auth.host_keys.remove(0);
            self.model.data.log(&format!("host key question answered {}", if yes { "yes" } else { "no" }));
            q.answer(yes);
        }
    }

    /// Before the terminal sees the keys: while asked, Enter is the first
    /// button (Save and close / Close anyway), Esc is Cancel.
    pub fn confirm_keys(&mut self, ctx: &egui::Context) {
        if self.win.clip_read.is_some() || self.win.paste_ask.is_some() {
            return;
        }
        if let Some(c) = self.win.confirm.as_mut() {
            if let Some(s) = c.quiet.keys(ctx) {
                c.said = Some(s);
            }
        }
    }

    pub fn ui_confirm(&mut self, ctx: &egui::Context) {
        self.after_save();
        // One question in view at a time: this one waits.
        if self.win.clip_read.is_some() || self.win.paste_ask.is_some() {
            return;
        }
        let Some(mut c) = self.win.confirm.take() else { return };
        c.quiet.shown();
        #[derive(PartialEq)]
        enum Answer {
            Save,
            Go,
            Cancel,
        }
        let mut answer = None;
        let mut open = true;
        let (title, verb) = match &c.ask {
            Ask::Files { .. } => ("Unsaved changes", "Close"),
            Ask::Panes(_) => ("Still running", "Close"),
            Ask::Quit { restart: false } if self.win.win_no != 0 => ("Close this window?", "Close"),
            Ask::Quit { restart: false } => ("Close weft?", "Close"),
            Ask::Quit { restart: true } => ("Restart weft?", "Restart"),
            Ask::EndQuit => ("End the remote terminals and close weft?", "End and close"),
        };
        let (mut ask_unsaved, mut ask_running) = (self.model.settings.confirm_unsaved, self.model.settings.confirm_running);
        crate::widgets::dialog(ctx, title, vec2(440.0, 200.0)).question().open(&mut open).resizable(false).show(ctx, |ui| {
            let small = |s: &str| RichText::new(s.to_owned()).size(11.5).color(theme::text_faint());
            let list = |ui: &mut egui::Ui, items: &[String]| {
                for it in items.iter().take(8) {
                    ui.label(RichText::new(format!("  {}", weft_core::shown(it))).monospace().size(12.0));
                }
                if items.len() > 8 {
                    ui.label(small(&format!("  and {} more", items.len() - 8)));
                }
            };
            if !c.unsaved.is_empty() {
                ui.label(if c.unsaved.len() == 1 { "This file has changes that are not saved:" } else { "These files have changes that are not saved:" });
                let names: Vec<String> = c.unsaved.iter().map(|(h, p)| if h == "local" { p.clone() } else { format!("{h}:{p}") }).collect();
                list(ui, &names);
                ui.add_space(4.0);
            }
            if !c.running.is_empty() {
                ui.label(if c.running.len() == 1 { "This is still running, and would be ended:" } else { "These are still running, and would be ended:" });
                list(ui, &c.running);
                ui.add_space(4.0);
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                if !c.unsaved.is_empty() {
                    if ui.button(format!("Save and {} (Enter)", verb.to_lowercase())).clicked() {
                        answer = Some(Answer::Save);
                    }
                    if ui.button(format!("{verb} without saving")).clicked() {
                        answer = Some(Answer::Go);
                    }
                } else if ui.button(format!("{verb} anyway (Enter)")).clicked() {
                    answer = Some(Answer::Go);
                }
                if ui.button("Cancel (Esc)").clicked() {
                    answer = Some(Answer::Cancel);
                }
            });
            ui.add_space(6.0);
            // Asking can be switched off here, and on again from the palette.
            if !c.unsaved.is_empty() {
                ui.checkbox(&mut ask_unsaved, RichText::new("Ask before closing unsaved files").size(12.0));
            }
            if !c.running.is_empty() {
                ui.checkbox(&mut ask_running, RichText::new("Ask before ending running commands").size(12.0));
            }
        });
        if (ask_unsaved, ask_running) != (self.model.settings.confirm_unsaved, self.model.settings.confirm_running) {
            self.model.settings.confirm_unsaved = ask_unsaved;
            self.model.settings.confirm_running = ask_running;
            self.save_settings();
        }
        // Keys (held back while asked): Enter is the first button, Esc
        // cancels.
        match c.said.take() {
            Some(crate::modal::Said::Esc) => answer = Some(Answer::Cancel),
            Some(crate::modal::Said::Enter) if answer.is_none() => answer = Some(if c.unsaved.is_empty() { Answer::Go } else { Answer::Save }),
            _ => {}
        }
        if !open {
            answer = Some(Answer::Cancel);
        }
        match answer {
            None => self.win.confirm = Some(c),
            Some(Answer::Cancel) => {
                // Also what was waiting for files to be saved: nothing is
                // closed behind a Cancel.
                self.win.after_save = None;
                self.win.focus_term = true;
            }
            Some(Answer::Go) => self.carry_out(c.ask),
            Some(Answer::Save) => {
                // A file may be shown only in another window (all of weft
                // closing): saved by its tab there.
                for (host, path) in &c.unsaved {
                    let at = |w: &crate::window::WindowView| w.editor.tabs.iter().map(|t| &self.model.docs[t.doc]).position(|f| &f.host == host && &f.path == path);
                    let shown = at(&self.win).map(|i| (self.win.win_no, i)).or_else(|| self.others.iter().find_map(|w| at(w).map(|i| (w.win_no, i))));
                    if let Some((no, i)) = shown {
                        self.in_window(no, |a| a.save_file(i, false));
                    }
                }
                self.win.after_save = Some(AfterSave { ask: c.ask, files: c.unsaved, asked: true });
            }
        }
    }
}
