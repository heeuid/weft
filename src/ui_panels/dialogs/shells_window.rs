//! Shells: what weft has in each shell, and the shell used here and on each host.

use super::*;
use crate::widgets::{cell, widest};

/// "End all" waits this long for its second press.
const ARMED: std::time::Duration = std::time::Duration::from_secs(5);

impl App {
    /// "Shells…" opens for the host of the terminal that has the keyboard.
    pub fn open_shells_window(&mut self) {
        let host = self.active_pane_id().and_then(|id| self.model.panes.get(&id)).map(|p| p.host.clone()).filter(|h| matches!(self.profile(h).kind, HostKind::Ssh { .. } | HostKind::Custom { .. }));
        let remote = host.as_ref().and_then(|h| self.model.settings.remote_shells.get(h)).cloned().unwrap_or_default();
        let (unix, local) = (self.model.settings.unix_shell.clone(), self.model.settings.local_shell);
        let keep = host.as_ref().filter(|h| self.can_hold(h)).map(|h| self.holds(h));
        if let Some(h) = &host {
            self.model.held.there.remove(h);
            self.list_held(h);
        }
        self.model.shells.window = Some(ShellsWindow { host, remote, was: Some((local, unix.clone())), unix, local, keep, end_all: None });
    }

    /// The choices of "Shells…" are kept: used from the next terminal.
    pub fn save_shells(&mut self, w: &mut ShellsWindow) {
        let (was_local, was_unix) = w.was.clone().unwrap_or((self.model.settings.local_shell, self.model.settings.unix_shell.clone()));
        let mut local_changed = false;
        if w.local != was_local {
            self.model.settings.local_shell = w.local;
            local_changed = true;
        }
        if w.unix.trim() != was_unix.trim() || w.was.is_none() {
            local_changed |= self.model.settings.unix_shell != w.unix.trim();
            self.model.settings.unix_shell = w.unix.trim().to_string();
        }
        // Every local profile's choice is tried again (not only "local"'s).
        if local_changed || w.host.is_none() {
            let locals: Vec<String> = self.model.settings.profiles.iter().filter(|p| p.is_local()).map(|p| p.name.clone()).collect();
            self.model.shells.choice_off.remove("local");
            for name in locals {
                self.model.shells.choice_off.remove(&name);
            }
        }
        if let Some(h) = &w.host {
            let chosen = w.remote.trim();
            if chosen.is_empty() {
                self.model.settings.remote_shells.remove(h);
            } else {
                self.model.settings.remote_shells.insert(h.clone(), chosen.to_string());
            }
            if let Some(keep) = w.keep.filter(|k| *k != self.holds(h)) {
                self.set_holds(h, keep);
            }
            // A new choice is tried again, and what is said of it said again.
            self.model.shells.choice_off.remove(h);
            self.model.shells.notes.retain(|n| !n.starts_with(&format!("{h}\n")));
        }
        self.save_settings();
        // What is saved now is what a next Save in the same window is
        // weighed against (it was the values when it opened: a change back
        // was not saved, and one made elsewhere since was put back).
        w.was = Some((self.model.settings.local_shell, self.model.settings.unix_shell.clone()));
        // And what it shows: a local shell set elsewhere since it opened was
        // still shown as before, and a second Save put that back.
        w.local = self.model.settings.local_shell;
        w.unix = self.model.settings.unix_shell.clone();
        self.toast("saved: used from the next terminal opened", crate::app::ToastKind::Info);
    }

    /// "Shells…": what weft has in each shell (all of its integration, part
    /// of it, none), where each can be used, and the shell to use on this
    /// computer and on the host of the terminal it was opened from.
    pub fn ui_shells_window(&mut self, ctx: &egui::Context) {
        use crate::host::{LocalShell, ShellSupport, NOT_INTEGRATED, SHELLS};
        let Some(mut w) = self.model.shells.window.take() else { return };
        let mut open = true;
        let mut save = false;
        // One left on the host: opened, or ended.
        let mut left: Option<(String, bool)> = None;
        let mut end: Vec<String> = Vec::new();
        let mut again = false;
        let list = w.host.as_ref().and_then(|h| self.model.held.there.get(h)).cloned();
        let x11 = w.host.as_ref().is_some_and(|h| self.x11_not_held(h));
        let here: Vec<bool> = match (&w.host, &list) {
            (Some(h), Some(Ok(all))) => all.iter().map(|t| self.held_here(h, &t.name)).collect(),
            _ => Vec::new(),
        };
        let dim = |t: &str| RichText::new(t).size(11.5).color(theme::text_dim());
        // The shells offered at a click: those weft has something for.
        const QUICK: &[&str] = &["bash", "zsh", "fish", "nu", "pwsh", "ksh", "mksh", "dash"];
        let pick = |ui: &mut Ui, id: &str, value: &mut String| {
            ui.horizontal_wrapped(|ui| {
                crate::widgets::field(ui, TextEdit::singleline(value).id_salt(id).desired_width(220.0).hint_text("the login shell"));
                if ui.small_button("login shell").clicked() {
                    value.clear();
                }
                for q in QUICK {
                    if ui.small_button(*q).clicked() {
                        *value = q.to_string();
                    }
                }
            });
        };
        crate::widgets::dialog(ctx, "Shells", vec2(680.0, 520.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ScrollArea::vertical().show(ui, |ui| {
                ui.label(RichText::new("This computer").strong());
                if cfg!(windows) {
                    ui.horizontal_wrapped(|ui| {
                        for sh in [LocalShell::Auto, LocalShell::Pwsh, LocalShell::Powershell, LocalShell::Cmd, LocalShell::Nu] {
                            ui.radio_value(&mut w.local, sh, sh.label());
                        }
                    });
                } else {
                    pick(ui, "shells_unix", &mut w.unix);
                    // (weft started from the Dock or a menu has launchd's
                    // PATH: no Homebrew, no ~/.local/bin.)
                    ui.label(dim("A full path (/opt/homebrew/bin/fish), or a name on the PATH weft was started with (from the Dock or a menu it has no Homebrew or ~/.local/bin; ~ is not expanded)."));
                }
                ui.add_space(4.0);
                match &w.host {
                    Some(h) => {
                        ui.label(RichText::new(format!("On {h}")).strong());
                        pick(ui, "shells_remote", &mut w.remote);
                        ui.label(dim("A full path (/opt/homebrew/bin/fish), or a name on the PATH a command gets there (ssh host command -v fish: not your login's, so Homebrew's on macOS and ~/.local/bin are often not on it; ~ is not expanded). A Windows host runs Windows PowerShell, whatever is chosen."));
                    }
                    None => {
                        ui.label(dim("A remote host's shell is chosen from one of its terminals: open Shells… there."));
                    }
                }
                ui.add_space(4.0);
                ui.label(dim(
                    "A chosen shell that is not there, or does not start: the login shell is used instead, and weft says so. Used from the next terminal opened.",
                ));
                if let Some(keep) = w.keep.as_mut() {
                    ui.checkbox(keep, "Its terminals go on when weft closes or the connection is lost");
                    ui.label(dim(
                        "Held there by tmux (3.0 or newer; its own screen and keys are not seen, and your tmux sessions are left alone). weft opened again, or the connection back: the same shell, with what it did meanwhile. Closing a terminal's tab ends its shell.",
                    ));
                    if x11 {
                        ui.label(dim("Not while X11 forwarding is on for this host: a terminal with it ends with weft."));
                    }
                }
                if ui.button("Save").clicked() {
                    save = true;
                }
                match &list {
                    Some(Ok(all)) if !all.is_empty() => {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Held there now").strong());
                        // The folder gets the room the others leave.
                        let whens: Vec<String> = all.iter().map(|t| crate::records::local_time(t.since as f64)).collect();
                        let command_w = widest(ui, all.iter().map(|t| t.command.as_str()), 12.0).min(140.0);
                        let when_w = widest(ui, whens.iter().map(String::as_str), 11.5);
                        let mut acts_w = widest(ui, ["open here"], 11.5);
                        if here.iter().any(|h| !h) {
                            acts_w = acts_w.max(100.0);
                        }
                        if all.iter().zip(&here).any(|(t, here)| (t.attached || t.kept) && !here) {
                            acts_w = 110.0 + widest(ui, ["open in another weft"], 11.5);
                        }
                        let room = (ui.available_width() - command_w - when_w - acts_w - 3.0 * 12.0 - 8.0).max(80.0);
                        let cwd_w = widest(ui, all.iter().map(|t| t.cwd.as_str()), 11.5).min(room);
                        egui::Grid::new("shells_held").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                            for ((t, here), when) in all.iter().zip(&here).zip(&whens) {
                                cell(ui, command_w, egui::Label::new(RichText::new(&t.command).size(12.0)).truncate());
                                cell(ui, cwd_w, egui::Label::new(dim(&t.cwd)).truncate());
                                ui.label(dim(when)).on_hover_text("since");
                                ui.horizontal(|ui| {
                                    if *here {
                                        ui.label(dim("open here"));
                                        return;
                                    }
                                    let tip = if t.attached { "It is open in another weft: it moves here" } else { "In a new tab" };
                                    if ui.small_button("Open").on_hover_text(tip).clicked() {
                                        left = Some((t.name.clone(), true));
                                    }
                                    if ui.small_button("End").on_hover_text("The shell and what runs in it are ended").clicked() {
                                        left = Some((t.name.clone(), false));
                                    }
                                    if t.attached {
                                        ui.label(dim("open in another weft"));
                                    } else if t.kept {
                                        ui.label(dim("in a closed window")).on_hover_text("Closed windows\u{2026} (the palette) opens that window again, with this shell");
                                    }
                                });
                                ui.end_row();
                            }
                        });
                        // Those no weft shows.
                        let idle: Vec<&String> = all.iter().zip(&here).filter(|(t, here)| !**here && !t.attached).map(|(t, _)| &t.name).collect();
                        if idle.len() > 1 {
                            let armed = w.end_all.is_some_and(|t| t.elapsed() < ARMED);
                            let label = if armed { format!("End {} shells: press again", idle.len()) } else { format!("End all {} not open", idle.len()) };
                            if ui.small_button(label).on_hover_text("The shells no weft shows now, those of closed windows too, and what runs in them, are ended").clicked() {
                                if armed {
                                    end = idle.into_iter().cloned().collect();
                                } else {
                                    // (Which they are now, too.)
                                    again = true;
                                    ui.ctx().request_repaint_after(ARMED);
                                }
                                w.end_all = (!armed).then(std::time::Instant::now);
                            }
                        }
                    }
                    Some(Err(why)) if w.keep == Some(true) => {
                        ui.label(dim(&format!("None can be held there: {why}")));
                    }
                    _ => {}
                }
                ui.separator();
                ui.label(dim(
                    "weft's shell integration tells it where each prompt and command starts and ends, a command's exit code and the folder. It is whole in some shells, partial in others, and there is none for the rest: there a terminal works as any other, without what is listed.",
                ));
                ui.add_space(4.0);
                // Its long columns share the window's width.
                let short_w = widest(ui, ["Integration"], 12.0) + 4.0;
                let rest = (ui.available_width() - short_w - 3.0 * 12.0 - 8.0).max(240.0);
                let [name_w, missing_w, where_w] = [0.28, 0.44, 0.28].map(|part| (rest * part).floor());
                egui::Grid::new("shells_table").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                    for h in ["Shell", "Integration", "Not there", "Where"] {
                        ui.label(RichText::new(h).strong().size(12.0));
                    }
                    ui.end_row();
                    for i in SHELLS {
                        cell(ui, name_w, egui::Label::new(RichText::new(i.title).size(12.0)).wrap());
                        ui.label(RichText::new(if i.support == ShellSupport::Full { "full" } else { "partial" }).size(12.0));
                        cell(ui, missing_w, egui::Label::new(dim(&if i.missing.is_empty() { "nothing".to_string() } else { i.missing.join("; ") })).wrap());
                        let mut place = Vec::new();
                        if i.local_windows {
                            place.push("local (Windows)");
                        }
                        if i.local_unix {
                            place.push("local (macOS, Linux)");
                        }
                        if i.remote {
                            place.push("remote");
                        }
                        cell(ui, where_w, egui::Label::new(dim(&place.join(", "))).wrap());
                        ui.end_row();
                    }
                    cell(ui, name_w, egui::Label::new(RichText::new("any other (tcsh, csh, xonsh, elvish, ...)").size(12.0)).wrap());
                    ui.label(RichText::new("none").size(12.0));
                    cell(ui, missing_w, egui::Label::new(dim(&NOT_INTEGRATED.join("; "))).wrap());
                    cell(ui, where_w, egui::Label::new(dim("works as a plain terminal")).wrap());
                    ui.end_row();
                });
                ui.add_space(4.0);
                ui.label(dim(
                    "A remote host whose shell is neither a POSIX sh nor Windows' cmd or PowerShell opens as a plain ssh. The Files panel, editor and search need Python 3.6+ on a remote host, whatever its shell (Python on remote hosts…).",
                ));
            });
        });
        if save {
            self.save_shells(&mut w);
        }
        if let (Some(h), Some((name, show))) = (&w.host, left) {
            if show {
                self.open_held(h, &name);
            } else {
                self.end_held(h, &name, false);
            }
        }
        if let Some(h) = &w.host {
            if again {
                self.list_held(h);
            }
            for name in end {
                self.end_held(h, &name, true);
            }
        }
        if open {
            self.model.shells.window = Some(w);
        }
    }
}
