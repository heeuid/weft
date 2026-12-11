//! The status bar.

use super::*;

impl App {
    pub fn ui_status(&mut self, ui: &mut Ui) {
        let host = self.active_host();
        let small = |s: String, c: Color32| RichText::new(s).size(11.5).color(c);
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
            let status = self.model.conns.get(&host).map(|c| c.status.clone()).unwrap_or(ConnStatus::Connecting);
            let serial = match self.profile(&host).kind {
                HostKind::Serial { via, port, baud } => Some(if via == "local" { format!("serial {port} \u{00b7} {baud}") } else { format!("serial {port} on {via} \u{00b7} {baud}") }),
                _ => None,
            };
            let (dot, label) = match &status {
                _ if serial.is_some() => (theme::success(), serial.clone().unwrap_or_default()),
                ConnStatus::Ready => (theme::success(), if host == "local" { "native fs".to_string() } else { "agent ready".to_string() }),
                ConnStatus::Connecting => (theme::warn(), "agent connecting…".to_string()),
                ConnStatus::Failed(e) => (theme::error(), format!("agent offline: {}", e.chars().take(80).collect::<String>())),
            };
            ui.painter().circle_filled(rect.center(), 4.0, dot);
            // The right side first; the left side (host, agent, directory) gets
            // what is left, each cut with … (whole on hover) rather than running
            // under the right side.
            let width = ui.available_width();
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                // Sizes, always at hand: clicking doesn't close anything; the value resets.
                let mut step: Option<Cmd> = None;
                // A newer weft was built or installed: restart into it here.
                if self.model.update_ready {
                    let b = egui::Button::new(small("\u{21bb} new weft \u{00b7} restart".into(), theme::bg_base())).fill(theme::accent()).min_size(vec2(0.0, 18.0));
                    if ui.add(b).on_hover_text("start the new weft with the same tabs, folders and settings (programs running in terminals stop; shells start again in their folders)").clicked() {
                        step = Some(Cmd::Restart);
                    }
                    ui.add_space(12.0);
                }
                ui.spacing_mut().item_spacing.x = 0.0;
                let mut btn = |ui: &mut Ui, label: String, tip: &str, cmd: Cmd, color: Color32| {
                    let b = egui::Button::new(small(label, color)).frame(false).min_size(vec2(18.0, 18.0));
                    if ui.add(b).on_hover_text(tip).clicked() {
                        step = Some(cmd);
                    }
                };
                let pct = format!("{:.0}%", self.model.settings.ui_scale * 100.0);
                btn(ui, "+".into(), "bigger UI: icons, tabs, panels (Ctrl+Shift+wheel)", Cmd::UiUp, theme::text_dim());
                btn(ui, pct, "UI scale - click: 100%", Cmd::UiReset, theme::text_faint());
                btn(ui, "\u{2212}".into(), "smaller UI (Ctrl+Shift+wheel)", Cmd::UiDown, theme::text_dim());
                ui.add_space(10.0);
                let size = format!("{:.0}", self.model.settings.font_size);
                btn(ui, "A+".into(), "bigger text: terminal, editor (Ctrl+wheel, Ctrl+=)", Cmd::FontUp, theme::text_dim());
                btn(ui, size, "text size - click: default (Ctrl+0)", Cmd::FontReset, theme::text_faint());
                btn(ui, "A\u{2212}".into(), "smaller text (Ctrl+wheel, Ctrl+-)", Cmd::FontDown, theme::text_dim());
                if let Some(c) = step {
                    self.run_cmd(c);
                }
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.add_space(14.0);
                // What the active terminal is in, said here and not over its
                // text (a program's own words would be covered): copy mode,
                // scrolled back, the running time.
                let mode = self.active_pane().and_then(|p| {
                    if p.copy.is_some() {
                        Some(if width > 1000.0 { "COPY · hjkl w b e 0 $ gg G · v V Ctrl+v select · y copy · Esc".to_string() } else { "COPY · y copy · Esc".to_string() })
                    } else if p.scroll > 0 && !p.term.alt_active {
                        Some(format!("{} lines below — scroll or type to return", p.scroll))
                    } else {
                        // A running command whose badge has no room on
                        // screen (a full row, scrolled away): its time here.
                        p.running_hidden.as_ref().map(|t| format!("\u{25cf} running {t}"))
                    }
                });
                match mode {
                    // A badge, not faint words: seen at a glance down there.
                    Some(m) => {
                        ui.label(RichText::new(format!(" {m} ")).size(11.5).strong().color(theme::bg_base()).background_color(theme::accent()));
                    }
                    // Optional extras, only on a wide window.
                    None if width > 1000.0 => {
                        ui.label(small("Ctrl+Space composer · Ctrl+Shift+P commands".into(), theme::text_faint()));
                    }
                    None => {}
                }
                if let Some(p) = self.active_pane() {
                    ui.label(small(format!("{}×{}", p.term.cols, p.term.rows), theme::text_faint()));
                }
                if let Some(s) = self.model.sys.get(&host).filter(|_| width > 700.0) {
                    let mut parts = Vec::new();
                    if let Some(l) = s["load"].as_array().and_then(|a| a.first()).and_then(|v| v.as_f64()) {
                        parts.push(format!("load {l:.2}"));
                    }
                    if let (Some(t), Some(u)) = (s["mem_total"].as_f64(), s["mem_used"].as_f64()) {
                        parts.push(format!("mem {:.0}%", 100.0 * u / t.max(1.0)));
                    }
                    if let (Some(t), Some(f)) = (s["disk_total"].as_f64(), s["disk_free"].as_f64()) {
                        parts.push(format!("disk {} free", human_size(f as u64)));
                        let _ = t;
                    }
                    ui.label(small(parts.join(" · "), theme::text_dim()));
                }
                self.ui_popup_bar(ui);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let cut = |ui: &mut Ui, text: String, color: Color32| ui.add(egui::Label::new(small(text.clone(), color)).truncate()).on_hover_text(text);
                    if let Some(t) = self.active_pane().and_then(|p| p.trace.as_ref()) {
                        let label = if t.full() { "\u{25cf} recording full".to_string() } else { format!("\u{25cf} recording {} KB", t.size() / 1024) };
                        ui.label(small(label, theme::error())).on_hover_text(format!("{}\nRecord this terminal again to stop", t.path.display()));
                    }
                    cut(ui, host.clone(), theme::text());
                    let r = cut(ui, label, theme::text_dim());
                    if let ConnStatus::Failed(why) = &status {
                        // (A password given, and terminals failed with it too: not said then.)
                        let note = if why.contains(crate::host::ASKPASS_BROKE) { "" } else { "\n\nWithout a password the agent only uses keys / ssh-agent. Terminals work regardless." };
                        r.on_hover_text(format!("{why}{note}"));
                        if ui.small_button("reconnect").clicked() {
                            self.win.actions.push(Action::Reconnect(host.clone()));
                        }
                        if why.contains(crate::host::NO_PYTHON) && ui.small_button("python…").on_hover_text("the Pythons tried on remote hosts").clicked() {
                            self.model.python_window = Some(self.model.settings.remote_python.join("\n"));
                        }
                        if !self.profile(&host).is_local() && ui.small_button("password…").clicked() {
                            self.model.auth_prompt = Some((host.clone(), String::new()));
                        }
                    }
                    if let Some(cwd) = self.active_pane().and_then(|p| p.term.cwd.clone()) {
                        cut(ui, weft_core::shown(&cwd).into_owned(), theme::text_faint());
                    }
                });
            });
        });
    }

    /// The open dialogs (Help, Settings…), as a taskbar: the list of them
    /// all (to bring one to the front, minimize, close), and a minimized
    /// one as a button that brings it back. Laid right to left.
    pub(crate) fn ui_popup_bar(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let pops = crate::widgets::open_popups(&ctx);
        if pops.is_empty() {
            return;
        }
        let small = |s: String, c: Color32| RichText::new(s).size(11.5).color(c);
        let n = pops.len();
        let s = if n == 1 { "" } else { "s" };
        let mut gone_to = None;
        // (Settings with settings.json edited and not applied: Close all
        // leaves it, as Esc does.)
        let editing = self.model.settings_window.as_ref().is_some_and(|w| w.text != w.shown);
        let list = ui.id().with("open-windows");
        let button = ui.add(egui::Button::new(small(format!("{n} window{s} \u{25b4}"), theme::text_dim())).frame(false)).on_hover_text("the open windows: bring one to the front, minimize, close");
        if button.clicked() {
            ui.memory_mut(|m| m.toggle_popup(list));
        }
        // Above its button: the status bar is at the bottom.
        egui::popup_above_or_below_widget(ui, list, &button, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            let close_menu = |ui: &mut Ui| ui.memory_mut(|m| m.close_popup());
            ui.set_min_width(260.0);
            for p in &pops {
                ui.horizontal(|ui| {
                    let label = if p.minimized { format!("{} (minimized)", p.title) } else { p.title.clone() };
                    let on_top = !p.minimized && crate::widgets::popup_on_top(&ctx, &p.title);
                    let tip = if p.minimized { "bring it back" } else { "bring it to the front" };
                    if ui.selectable_label(on_top, RichText::new(label).size(12.5)).on_hover_text(tip).clicked() {
                        gone_to = Some(p.title.clone());
                        close_menu(ui);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::button(ui, Icon::Cross, "close").clicked() {
                            crate::widgets::close_popup(&ctx, &p.title);
                            ctx.request_repaint();
                        }
                        if !p.minimized && icons::button(ui, Icon::Minus, "minimize").clicked() {
                            crate::widgets::set_minimized(&ctx, &p.title, true);
                            self.win.focus_term = true;
                            ctx.request_repaint();
                        }
                    });
                });
            }
            ui.separator();
            if ui.add_enabled(pops.iter().any(|p| !p.minimized), egui::Button::new("Minimize all")).clicked() {
                self.run_cmd(Cmd::MinimizeWindows);
                close_menu(ui);
            }
            if ui.add_enabled(pops.iter().any(|p| p.minimized), egui::Button::new("Restore all")).clicked() {
                self.run_cmd(Cmd::RestoreWindows);
                close_menu(ui);
            }
            let tip = if editing { "close them all (Settings stays: settings.json is edited and not applied)" } else { "close them all" };
            if ui.button("Close all").on_hover_text(tip).clicked() {
                for p in pops.iter().filter(|p| !(editing && p.title == "Settings")) {
                    crate::widgets::close_popup(&ctx, &p.title);
                }
                ctx.request_repaint();
                close_menu(ui);
            }
        });
        // The minimized ones, in the order the windows are drawn; more
        // than four: in the list.
        for p in pops.iter().filter(|p| p.minimized).take(4) {
            let b = egui::Button::new(small(p.title.clone(), theme::text())).min_size(vec2(0.0, 18.0));
            if ui.add(b).on_hover_text(format!("{} is minimized: click to bring it back", p.title)).clicked() {
                gone_to = Some(p.title.clone());
            }
        }
        if let Some(t) = gone_to {
            crate::widgets::set_minimized(&ctx, &t, false);
            ctx.request_repaint();
        }
        ui.add_space(6.0);
    }

    // ---- side panel -------------------------------------------------------------------
}
