//! Tool panels (docs/architecture.md 1.3): Help, Settings, Keyboard
//! shortcuts and the like, each a floating window of one tab. Known here
//! by a `Tool`, not by its title: whether one is open, what closes it,
//! which window draws it and which are minimized are said once, in this
//! table, for Esc, the status bar and the commands.
//!
//! The ones read for long (Help, Settings, Keyboard shortcuts, the serial
//! log) also open in the editor, as a tab (rule 4; VS Code and Windows
//! Terminal open their settings so): the same state drawn there instead
//! of in a popup, the tab's × closing it as the popup's does.

use crate::app::{App, CloseWhich, Document, Region, ToastKind};
use crate::theme;
use crate::ui_panels::Cmd;
use egui::RichText;
use weft_draw::icons::{self, Icon};

/// A tool panel.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Tool {
    DisplayTest,
    Serial,
    Fonts,
    Memos,
    Keys,
    Privacy,
    SerialLog,
    Python,
    Graphics,
    Shells,
    Settings,
    Notices,
    Closed,
    Help,
}

impl Tool {
    /// Every one, in the order Esc closes them: the smaller ones (opened
    /// from the others) first, Settings and Help last.
    pub const ALL: [Tool; 14] =
        [Tool::DisplayTest, Tool::Serial, Tool::Fonts, Tool::Memos, Tool::Keys, Tool::Privacy, Tool::SerialLog, Tool::Python, Tool::Graphics, Tool::Shells, Tool::Notices, Tool::Closed, Tool::Settings, Tool::Help];

    /// Its title: its window's, and its egui id (`widgets::dialog`).
    pub fn title(self) -> &'static str {
        match self {
            Tool::DisplayTest => "Display test",
            Tool::Serial => "Serial console",
            Tool::Fonts => "Fonts",
            Tool::Memos => "Memos",
            Tool::Keys => "Keyboard shortcuts",
            Tool::Privacy => "Privacy",
            Tool::SerialLog => "Serial console log",
            Tool::Python => "Python on remote hosts",
            Tool::Graphics => "Graphics backend",
            Tool::Shells => "Shells",
            Tool::Settings => "Settings",
            Tool::Notices => "Notifications",
            Tool::Closed => "Closed windows",
            Tool::Help => "Help",
        }
    }

    pub fn of_title(title: &str) -> Option<Tool> {
        Tool::ALL.into_iter().find(|t| t.title() == title)
    }

    /// One for all of weft's windows (its state in the model), drawn in
    /// the one weft's dialogs are in (`App::weft_dialogs_here`); the
    /// others are each window's own.
    pub fn shared(self) -> bool {
        matches!(self, Tool::Privacy | Tool::Python | Tool::Graphics | Tool::Shells | Tool::Settings)
    }

    /// Can it open in the editor, as a tab? (The others are short: a
    /// choice made and gone.)
    pub fn dockable(self) -> bool {
        matches!(self, Tool::Help | Tool::Settings | Tool::Keys | Tool::SerialLog)
    }

    /// The tool a command opens, if one.
    pub fn of(c: Cmd) -> Option<Tool> {
        Some(match c {
            Cmd::Help | Cmd::Features => Tool::Help,
            Cmd::SettingsWindow => Tool::Settings,
            Cmd::Keys => Tool::Keys,
            Cmd::Fonts => Tool::Fonts,
            Cmd::OpenMemo => Tool::Memos,
            Cmd::Records => Tool::Privacy,
            Cmd::Shells => Tool::Shells,
            Cmd::RemotePython => Tool::Python,
            Cmd::Graphics => Tool::Graphics,
            Cmd::DisplayTest => Tool::DisplayTest,
            Cmd::Notices => Tool::Notices,
            Cmd::ClosedWindows => Tool::Closed,
            Cmd::Serial => Tool::Serial,
            Cmd::SerialLog => Tool::SerialLog,
            _ => return None,
        })
    }
}

impl App {
    /// Is `t` open as a popup (minimized or not)? A shared one counts in
    /// the window that draws it only; one in the editor is a tab.
    pub fn tool_open(&self, t: Tool) -> bool {
        let mine = !t.shared() || self.dialogs_owner() == self.win.win_no;
        mine && self.tool_exists(t) && !self.tool_docked(t)
    }

    /// Is `t` open at all: its state there (this window's, or weft's for
    /// a shared one), as a popup or a tab?
    pub fn tool_exists(&self, t: Tool) -> bool {
        match t {
            Tool::DisplayTest => self.win.display_test.is_some(),
            Tool::Serial => self.win.serial_dialog.is_some(),
            Tool::Fonts => self.win.font_menu.is_some(),
            Tool::Memos => self.win.memo_picker,
            Tool::Keys => self.win.keys_window.is_some(),
            Tool::Privacy => self.model.records_window.is_some(),
            Tool::SerialLog => self.win.serial_log.is_some(),
            Tool::Python => self.model.python_window.is_some(),
            Tool::Graphics => self.model.graphics_window.is_some(),
            Tool::Shells => self.model.shells.window.is_some(),
            Tool::Settings => self.model.settings_window.is_some(),
            Tool::Notices => self.win.notices_window.is_some(),
            Tool::Closed => self.win.closed_windows.is_some(),
            Tool::Help => self.win.help.is_some(),
        }
    }

    /// Is `t` open and minimized (Esc passes it by)?
    pub fn tool_minimized(&self, t: Tool) -> bool {
        self.win.tools_min.contains(&t) && self.tool_open(t)
    }

    /// Minimize `t`, or bring it back and to the front.
    pub fn set_tool_minimized(&mut self, t: Tool, min: bool) {
        self.win.tools_min.retain(|m| *m != t);
        if min {
            self.win.tools_min.push(t);
        }
        crate::widgets::set_minimized(&self.model.ctx, t.title(), min);
    }

    /// The minimized ones as the dialogs left them this frame (a title
    /// bar's –, one opened again), back into the window's state.
    pub fn tools_minimized_drawn(&mut self, ctx: &egui::Context) {
        let drawn = crate::widgets::open_popups(ctx);
        let min = |t: Tool| drawn.iter().any(|p| p.minimized && p.title == t.title());
        // (Not drawn: closed, or a shared one drawn in another window.)
        self.win.tools_min.retain(|t| !drawn.iter().any(|p| p.title == t.title()) || min(*t));
        let gone: Vec<Tool> = self.win.tools_min.iter().copied().filter(|t| !self.tool_exists(*t)).collect();
        self.win.tools_min.retain(|t| !gone.contains(t));
        for t in Tool::ALL {
            if min(t) && !self.win.tools_min.contains(&t) {
                self.win.tools_min.push(t);
            }
        }
    }

    /// Is `t` open in the editor (a shared one: in any window's)?
    pub fn tool_docked(&self, t: Tool) -> bool {
        self.win.tools_docked.contains(&t) || (t.shared() && self.others.iter().any(|w| w.tools_docked.contains(&t)))
    }

    /// Is `t` drawn in the editor, not as a popup: docked, or drawn in its
    /// tab this frame (popped out just now: a popup from the next one; in
    /// both at once, its widgets would be in two places).
    pub fn tool_in_editor(&self, t: Tool) -> bool {
        self.tool_docked(t) || self.win.tools_drawn.contains(&t)
    }

    /// `t` into the editor, as a tab, shown in the focused editor panel
    /// (its popup gone; minimized or not).
    pub fn dock_tool(&mut self, t: Tool) {
        if !self.can_dock(t) {
            return;
        }
        self.set_tool_minimized(t, false);
        self.win.tools_min.retain(|m| *m != t);
        self.win.tools_docked.push(t);
        let mut d = Document::new("scratch", &format!("tool:{}", t.title()));
        d.scratch = true;
        let tab = self.push_doc_tab(d);
        tab.tool = Some(t);
        tab.read = true;
        self.reveal_tool_tab(t);
    }

    /// Can `t` go into the editor now (not in focus mode: no editor)?
    pub fn can_dock(&self, t: Tool) -> bool {
        t.dockable() && !self.tool_docked(t) && self.win.focus_mode.is_none()
    }

    /// `t` out of the editor, back to a popup (open as it was).
    pub fn undock_tool(&mut self, t: Tool) {
        self.win.tools_docked.retain(|d| *d != t);
        if let Some(i) = self.win.editor.tabs.iter().position(|e| e.tool == Some(t)) {
            self.close_files(i, CloseWhich::This);
        }
        self.model.ctx.request_repaint();
    }

    /// `t`'s tab, if it is in this window's editor, shown and with the
    /// keyboard (as a command brings a popup to the front).
    pub fn reveal_tool_tab(&mut self, t: Tool) {
        let Some(i) = self.win.editor.tabs.iter().position(|e| e.tool == Some(t)) else { return };
        self.show_region(Region::Editor);
        self.win.editor.active = i;
        self.win.editor_tab_reveal = true;
        let key = {
            let f = &self.model.docs[self.win.editor.tabs[i].doc];
            (f.host.clone(), f.path.clone())
        };
        self.show_tab_in_editor(key);
        self.win.focus_term = false;
    }

    /// The tab of `key` (host, path) shown: in the editor panel showing it
    /// already (minimized: brought back), else in the focused one.
    pub fn show_tab_in_editor(&mut self, key: (String, String)) {
        match self.win.editor_shows.iter().find(|(_, v)| **v == key).map(|(n, _)| *n) {
            Some(n) => {
                let p = crate::app::PanelId { region: Region::Editor, n };
                self.focus_panel(p);
                if self.win.state.minimized.contains(&p) {
                    self.restore_panel(p);
                }
            }
            None => self.set_editor_file(self.win.editor_focus, key),
        }
    }

    /// The docked tools and their tabs kept in step, before the panels
    /// are drawn: a tab closed (its ×, "Close others"…) closes its tool, a
    /// tool closed (Help running a command) its tab; a tool's tab moved to
    /// another window is not that window's tool, and goes.
    pub fn tools_docked_sync(&mut self) {
        self.win.tools_drawn.clear();
        for t in Tool::ALL {
            let docked = self.win.tools_docked.contains(&t);
            match (docked, self.win.editor.tabs.iter().position(|e| e.tool == Some(t))) {
                (true, None) => {
                    self.win.tools_docked.retain(|d| *d != t);
                    let editing = t == Tool::Settings && self.model.settings_window.as_ref().is_some_and(|w| w.text != w.shown);
                    if editing {
                        // (As Esc leaves it: edits are not thrown away by a
                        // close.)
                        self.toast("settings.json edits not applied: kept, in the Settings popup", ToastKind::Info);
                    } else if self.tool_exists(t) {
                        self.close_tool(t);
                    }
                }
                (true, Some(i)) if !self.tool_exists(t) => {
                    self.win.tools_docked.retain(|d| *d != t);
                    self.close_files(i, CloseWhich::This);
                }
                (false, Some(i)) => self.close_files(i, CloseWhich::This),
                _ => {}
            }
        }
    }

    /// A tool's tab in the editor panel being drawn: a row with "pop out",
    /// then the tool as its popup has it.
    pub fn ui_tool_tab(&mut self, ui: &mut egui::Ui, t: Tool) {
        let mut pop = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.title()).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                pop = icons::button(ui, Icon::Restore, "open as a popup again").clicked();
            });
        });
        ui.separator();
        if self.win.tools_drawn.contains(&t) {
            ui.label(RichText::new(format!("{} is in the other editor panel.", t.title())).color(theme::text_faint()));
        } else {
            self.win.tools_drawn.push(t);
            let ctx = ui.ctx().clone();
            match t {
                Tool::Help => self.ui_help(&ctx, Some(ui)),
                Tool::Settings => self.ui_settings_window(&ctx, Some(ui)),
                Tool::Keys => self.ui_keys_window(&ctx, Some(ui)),
                Tool::SerialLog => self.ui_serial_log(&ctx, Some(ui)),
                _ => {}
            }
        }
        if pop {
            self.undock_tool(t);
        }
    }

    /// Close `t` as its × does (Settings saved if changed, as ever).
    pub fn close_tool(&mut self, t: Tool) {
        self.win.tools_min.retain(|m| *m != t);
        // (Its tab, if docked, goes at the next sync.)
        match t {
            Tool::DisplayTest => self.win.display_test = None,
            Tool::Serial => self.win.serial_dialog = None,
            Tool::Fonts => self.win.font_menu = None,
            Tool::Memos => self.win.memo_picker = false,
            Tool::Keys => self.win.keys_window = None,
            Tool::Privacy => self.model.records_window = None,
            Tool::SerialLog => self.win.serial_log = None,
            Tool::Python => self.model.python_window = None,
            Tool::Graphics => self.model.graphics_window = None,
            Tool::Shells => self.model.shells.window = None,
            Tool::Settings => {
                if self.model.settings_window.take().is_some_and(|w| w.unsaved) {
                    self.save_settings();
                }
            }
            Tool::Notices => self.win.notices_window = None,
            Tool::Closed => self.win.closed_windows = None,
            Tool::Help => self.win.help = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Titles are ids: no two alike, each found again by its title.
    #[test]
    fn every_tool_has_its_own_title() {
        for t in Tool::ALL {
            assert_eq!(Tool::of_title(t.title()), Some(t));
        }
    }
}
