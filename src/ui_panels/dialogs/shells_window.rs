//! Shells: what weft has in each shell, and the shell used here and on each host.

use super::*;

impl App {
    /// "Shells…" opens for the host of the terminal that has the keyboard.
    pub fn open_shells_window(&mut self) {
        let host = self.active_pane_id().and_then(|id| self.model.panes.get(&id)).map(|p| p.host.clone()).filter(|h| matches!(self.profile(h).kind, HostKind::Ssh { .. } | HostKind::Custom { .. }));
        let remote = host.as_ref().and_then(|h| self.model.settings.remote_shells.get(h)).cloned().unwrap_or_default();
        let (unix, local) = (self.model.settings.unix_shell.clone(), self.model.settings.local_shell);
        self.model.shells_window = Some(ShellsWindow { host, remote, was: Some((local, unix.clone())), unix, local });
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
            self.model.shell_choice_off.remove("local");
            for name in locals {
                self.model.shell_choice_off.remove(&name);
            }
        }
        if let Some(h) = &w.host {
            let chosen = w.remote.trim();
            if chosen.is_empty() {
                self.model.settings.remote_shells.remove(h);
            } else {
                self.model.settings.remote_shells.insert(h.clone(), chosen.to_string());
            }
            // A new choice is tried again, and what is said of it said again.
            self.model.shell_choice_off.remove(h);
            self.model.shell_notes.retain(|n| !n.starts_with(&format!("{h}\n")));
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
        self.toast("saved: used from the next terminal opened (Restart terminal: this one)", crate::app::ToastKind::Info);
    }

    /// "Shells…": what weft has in each shell (all of its integration, part
    /// of it, none), where each can be used, and the shell to use on this
    /// computer and on the host of the terminal it was opened from.
    pub fn ui_shells_window(&mut self, ctx: &egui::Context) {
        use crate::host::{LocalShell, ShellSupport, NOT_INTEGRATED, SHELLS};
        let Some(mut w) = self.model.shells_window.take() else { return };
        let mut open = true;
        let mut save = false;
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
                if ui.button("Save").clicked() {
                    save = true;
                }
                ui.separator();
                ui.label(dim(
                    "weft's shell integration tells it where each prompt and command starts and ends, a command's exit code and the folder. It is whole in some shells, partial in others, and there is none for the rest: there a terminal works as any other, without what is listed.",
                ));
                ui.add_space(4.0);
                egui::Grid::new("shells_table").num_columns(4).striped(true).spacing(vec2(12.0, 4.0)).show(ui, |ui| {
                    for h in ["Shell", "Integration", "Not there", "Where"] {
                        ui.label(RichText::new(h).strong().size(12.0));
                    }
                    ui.end_row();
                    for i in SHELLS {
                        ui.label(RichText::new(i.title).size(12.0));
                        ui.label(RichText::new(if i.support == ShellSupport::Full { "full" } else { "partial" }).size(12.0));
                        ui.add(egui::Label::new(dim(&if i.missing.is_empty() { "nothing".to_string() } else { i.missing.join("; ") })).wrap());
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
                        ui.label(dim(&place.join(", ")));
                        ui.end_row();
                    }
                    ui.label(RichText::new("any other (tcsh, csh, xonsh, elvish, ...)").size(12.0));
                    ui.label(RichText::new("none").size(12.0));
                    ui.add(egui::Label::new(dim(&NOT_INTEGRATED.join("; "))).wrap());
                    ui.label(dim("works as a plain terminal"));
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
        if open {
            self.model.shells_window = Some(w);
        }
    }
}
