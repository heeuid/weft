//! A pane's right-click menu, and copy / paste by the right button.

use super::*;
use egui::Response;

impl App {
    /// Context menu. While an app takes the mouse (nvim, htop…) a right-click
    /// is the app's; Shift+right-click opens this menu instead, the same
    /// way Shift+drag selects here instead of in the app.
    pub(super) fn pane_menu(&mut self, ui: &mut Ui, v: &PaneView, resp: &Response, acts: &mut Vec<Action>) {
        let &PaneView { id, term_id, multi, mods, ref host, .. } = v;
        let p = &self.model.panes[&id];
        let t = &p.term;
        let has_sel = p.sel.is_some();
        let serial_tab = p.serial_log.is_some();
        let sel_text = p.sel.map(|s| selection_text(t, s));
        let cwd = t.cwd.clone();
        let app_mouse = t.mouse_mode != 0 && (t.alt_active || p.scroll == 0);
        let menu_id = term_id.with("weft-menu");
        let menu_open = ui.data(|d| d.get_temp::<bool>(menu_id).unwrap_or(false));
        // Copy / paste by the right button (Windows Terminal's way): the
        // menu only with Shift.
        let quick = self.model.settings.right_click == crate::app::RightClick::Paste && !app_mouse && !mods.shift && !menu_open;
        let right_clicked = quick && resp.secondary_clicked();
        let ours = (!app_mouse || mods.shift || menu_open) && !quick;
        let mut paste = false;
        // Open while its contents are drawn (what context_menu returns
        // said None while it was open: the next click closed it unread).
        let mut drawn_menu = false;
        if ours {
            resp.context_menu(|ui| {
            drawn_menu = true;
            ui.set_min_width(200.0);
            if ui.add_enabled(has_sel, egui::Button::new("Copy selection")).clicked() {
                if let Some(s) = sel_text.clone() {
                    acts.push(Action::Copy(s));
                }
                ui.close_menu();
            }
            if ui.button("Paste").clicked() {
                paste = true;
                ui.close_menu();
            }
            if ui.button("Composer  (Ctrl+Space)").clicked() {
                acts.push(Action::ComposerOpen(id, String::new()));
                ui.close_menu();
            }
            if let Some(cwd) = cwd.clone() {
                if ui.button("Show this directory in Files").clicked() {
                    acts.push(Action::SetRoot(host.clone(), cwd));
                    ui.close_menu();
                }
            }
            if serial_tab {
                if ui.button("Serial console log").on_hover_text("this console's traffic, with times").clicked() {
                    acts.push(Action::SerialLog(host.clone()));
                    ui.close_menu();
                }
            } else if ui.button("Serial console on this host…").on_hover_text("a UART (/dev/tty…, COM) of the host this terminal is on").clicked() {
                acts.push(Action::SerialHere(host.clone()));
                ui.close_menu();
            }
            ui.separator();
            if ui.button("Split right  (Ctrl+Shift+D)").clicked() {
                acts.push(Action::Focus(id));
                acts.push(Action::Split(true));
                ui.close_menu();
            }
            if ui.button("Split down  (Ctrl+Shift+E)").clicked() {
                acts.push(Action::Focus(id));
                acts.push(Action::Split(false));
                ui.close_menu();
            }
            if multi && ui.button("Zoom / restore pane  (Ctrl+Shift+Z)").clicked() {
                acts.push(Action::Focus(id));
                acts.push(Action::ToggleZoom);
                ui.close_menu();
            }
            if ui.button("Close pane  (Ctrl+Shift+W)").clicked() {
                acts.push(Action::ClosePane(id));
                ui.close_menu();
            }
            if app_mouse {
                ui.separator();
                ui.label(egui::RichText::new("The app here uses the mouse:\nShift+drag selects text for weft,\nShift+right-click opens this menu.").size(11.0).color(theme::text_faint()));
            }
        });
        }
        let open_now = drawn_menu;
        if open_now != menu_open {
            ui.data_mut(|d| d.insert_temp(menu_id, open_now));
        }
        // A right click copies what is selected (and lets it go), or
        // pastes; the menu's Paste the same. The clipboard's text is
        // asked for and goes as any paste (asked before when it would
        // run, bracketed when the program takes it so).
        let pm = self.model.panes.get_mut(&id).unwrap();
        if right_clicked {
            match sel_text {
                Some(s) => {
                    acts.push(Action::Copy(s));
                    pm.sel = None;
                }
                None => paste = true,
            }
        }
        if paste {
            pm.paste_asked = Some(std::time::Instant::now());
            pm.paste_asked_pass = ui.ctx().cumulative_pass_nr();
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            ui.ctx().request_repaint();
            // The text comes to the terminal that has the keyboard (the
            // menu's button had it).
            resp.request_focus();
        }
    }
}
