//! One frame of weft: everything drawn and handled, in order. The window
//! (main.rs) calls it, and so do the tests (testkit.rs), so they check the
//! app as it runs rather than pieces of it. What is done once a frame
//! (`shared_tick`) comes first, then each window's own pass
//! (`frame_window`, App holding that window's fields).

use crate::tools::Tool;
use crate::app::App;
use crate::theme;
use std::time::Duration;

impl App {
    /// A frame: once for weft, then each of its windows. (Where windows
    /// cannot be made, egui would put them inside the main one: the tests'
    /// frames draw the one they ask for instead.)
    pub fn frame(&mut self, ctx: &egui::Context) {
        self.shared_tick(ctx);
        self.frame_window(ctx);
        if !ctx.embed_viewports() {
            self.draw_windows(ctx);
        } else {
            self.draw_windows_closed();
        }
    }

    /// What a frame does once whatever the windows: theme, zoom, what the
    /// hosts and sessions answered, a newer weft.
    pub fn shared_tick(&mut self, ctx: &egui::Context) {
        // Fonts found for characters weft's lack, put in for this frame.
        weft_draw::fallback::poll(ctx);
        let wanted = theme::resolve(&self.model.settings.theme, &self.model.settings.theme_dark, &self.model.settings.theme_light, ctx);
        if wanted != theme::active() {
            theme::apply(ctx, wanted);
        }
        if (ctx.zoom_factor() - self.model.settings.ui_scale).abs() > 0.001 {
            ctx.set_zoom_factor(self.model.settings.ui_scale);
        }
        self.poll();
        self.held_tick();
        self.check_update();
    }

    /// One window's pass: its keys, bars, panels and dialogs, what they
    /// asked for done, its close asked about.
    pub fn frame_window(&mut self, ctx: &egui::Context) {
        self.window_tick();
        self.clip_read_keys(ctx);
        self.paste_ask_keys(ctx);
        self.confirm_keys(ctx);
        if self.win.clip_read.is_some() || self.win.paste_ask.is_some() || self.win.confirm.is_some() {
            for p in self.model.panes.values_mut() {
                p.preedit.clear();
            }
        }
        // The terminal minimized: nothing gives it the keyboard (a dialog
        // closed says so; it would have stayed said, and Esc taken as the
        // terminal's). Nor is its tab bar where a tab can be dropped.
        if self.win.state.minimized.contains(&crate::app::PanelId::TERMS) {
            self.win.focus_term = false;
            self.win.strip_at = None;
        }
        self.handle_global_keys(ctx);
        self.escape_closes_windows(ctx);
        self.tools_docked_sync();

        // Focus mode: no status bar either.
        if self.win.focus_mode.is_none() {
            egui::TopBottomPanel::bottom("status")
                .exact_height(24.0)
                .frame(egui::Frame::new().fill(theme::bg_base()).inner_margin(egui::Margin::symmetric(10, 0)))
                .show(ctx, |ui| self.ui_status(ui));
        }
        self.win.drop_dirs.clear();
        // (Another window's widgets apart from the main one's: egui keeps
        // their state by id, across windows.)
        let salt = self.win.win_no;
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::bg_base())).show(ctx, |ui| {
            if salt == 0 {
                self.ui_layout(ui);
            } else {
                ui.push_id(("window", salt), |ui| self.ui_layout(ui));
            }
        });
        self.ui_file_drop(ctx);
        let here = self.weft_dialogs_here(ctx);
        if here {
            self.ui_transfers(ctx);
        }

        self.ui_palette(ctx);
        self.ui_connect(ctx);
        self.ui_theme_menu(ctx);
        self.ui_font_menu(ctx);
        if here {
            self.ui_auth(ctx);
            self.ui_records_window(ctx);
            self.ui_graphics_window(ctx);
            self.ui_python_window(ctx);
            self.ui_shells_window(ctx);
        }
        self.ui_help(ctx, None);
        self.ui_memo_picker(ctx);
        self.ui_notices_window(ctx);
        self.ui_closed_windows(ctx);
        self.ui_keys_window(ctx, None);
        self.ui_serial_dialog(ctx);
        self.ui_serial_log(ctx, None);
        if here {
            self.ui_settings_window(ctx, None);
        }
        // (Named in the window whose Git tab asked.)
        self.ui_git_naming(ctx);
        self.ui_file_op(ctx);
        self.ui_confirm(ctx);
        if here {
            self.ui_host_key(ctx);
        }
        self.ui_display_test(ctx);
        self.ui_clip_read(ctx);
        self.ui_paste_ask(ctx);
        self.tools_minimized_drawn(ctx);
        // Focus mode (no status bar): the minimized tools wait in a corner.
        if self.win.focus_mode.is_some() && Tool::ALL.into_iter().any(|t| self.tool_minimized(t)) {
            egui::Area::new(self.win.id("popup-corner"))
                .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-8.0, -8.0))
                .order(egui::Order::Foreground)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            self.ui_popup_bar(ui);
                            self.ui_minimized_bar(ui, false);
                        });
                    });
                });
        }
        self.ui_toasts(ctx);
        self.ui_dock_drop(ctx);
        self.apply_actions();
        // (What was typed in this frame goes now, not in the next.)
        self.held_tick();
        for f in &mut self.win.editor.tabs {
            f.image.unload_hidden();
            f.pdf.unload_hidden();
            f.svg.frame_over(ctx);
        }

        // A running command's time badge counts seconds: once a second is
        // enough, and not at all under a full-screen app (no badge there).
        if self.model.panes.values().any(|p| !p.term.alt_active && p.term.blocks.last().map(|b| b.started.is_some() && b.end_line.is_none()).unwrap_or(false)) {
            ctx.request_repaint_after(Duration::from_secs(1));
        }
        if ctx.input(|i| i.viewport().close_requested()) && self.win.win_no != 0 {
            // Another window: it alone, its tabs' sessions closed with it
            // (the shells hosts hold go on, the window is kept: window.rs).
            if self.may_quit(false) {
                self.win.window_closed = true;
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if ctx.input(|i| i.viewport().close_requested()) {
            if self.may_quit(false) {
                self.flush_memos();
                self.save_settings();
                // (Its window's lock let go of at once, closing takes a
                // moment more: another weft closing now sees this one gone.)
                crate::instances::leave(&self.model.data, &self.model.process.window_id, self.model.process.handing_over, &mut self.model.process.lock);
            } else {
                // Unsaved files or running commands: asked first; the answer
                // closes the window.
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        }
    }
}
