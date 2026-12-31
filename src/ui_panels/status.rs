//! The status bar.

use super::*;

impl App {
    pub fn ui_status(&mut self, ui: &mut Ui) {
        let host = self.active_host();
        let small = |s: String, c: Color32| RichText::new(s).size(11.5).color(c);
        ui.horizontal_centered(|ui| {
            self.window_buttons(ui);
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
                self.notices_button(ui);
                // Sizes, always at hand: clicking doesn't close anything; the value resets.
                let mut step: Option<Cmd> = None;
                // A newer weft was built or installed: restart into it here.
                if self.model.update.ready {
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
                self.ui_minimized_bar(ui, true);
                self.ui_terminal_chip(ui);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let cut = |ui: &mut Ui, text: String, color: Color32| ui.add(egui::Label::new(small(text.clone(), color)).truncate()).on_hover_text(text);
                    if let Some(t) = self.active_pane().and_then(|p| p.trace.as_ref()) {
                        let label = if t.full() { "\u{25cf} recording full".to_string() } else { format!("\u{25cf} recording {} KB", t.size() / 1024) };
                        ui.label(small(label, theme::error())).on_hover_text(format!("{}\nRecord this terminal again to stop", t.path.display()));
                    }
                    cut(ui, host.clone(), theme::text());
                    // Lit: the terminal in front is in tmux; struck out: not.
                    // (Not over what is at the right, in a narrow window.)
                    let room = ui.available_width() >= text_width(ui.painter(), "tmux", egui::FontId::proportional(11.5));
                    if let Some((light, tip)) = self.held_light().filter(|_| room) {
                        use crate::held::HeldLight;
                        let text = match light {
                            HeldLight::On => small("tmux".into(), theme::success()),
                            HeldLight::Waiting => small("tmux".into(), theme::warn()),
                            HeldLight::Off => small("tmux".into(), theme::text_faint()).strikethrough(),
                        };
                        if ui.add(egui::Button::new(text).frame(false)).on_hover_text(tip).clicked() {
                            self.run_cmd(Cmd::Shells);
                        }
                    }
                    let r = cut(ui, label, theme::text_dim());
                    if status == ConnStatus::Ready && serial.is_none() && !self.profile(&host).is_local() {
                        r.clone().on_hover_text("weft's helper runs on this host (Python, in memory only: no file of it is left there). Files, the editor, search, git and terminals kept in tmux work through it.");
                    }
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
                            self.model.auth.prompt = Some((host.clone(), String::new()));
                        }
                    }
                    if let Some(cwd) = self.active_pane().and_then(|p| p.term.cwd.clone()) {
                        cut(ui, weft_core::shown(&cwd).into_owned(), theme::text_faint());
                    }
                });
            });
        });
    }

    /// The window's own buttons, at the start of the status bar (the
    /// terminal's tab bar, where they were, can be anywhere in the window
    /// and is the terminal's): every command, the side panel and the
    /// editor, the palette, help, fonts, the theme.
    fn window_buttons(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.x = 4.0;
        self.commands_menu(ui);
        let on = |shown: bool| if shown { theme::accent() } else { theme::text_dim() };
        // (Shown and the only panel on screen: nothing to minimize it for,
        // said as the tab bar's – says it.)
        let shown = self.region_shown(Region::Terms);
        let can = !shown || self.can_minimize(PanelId::TERMS);
        let tip = if can { self.with_keys(Cmd::TerminalPanel, "terminal (minimize into the status bar)") } else { "minimize the terminal (with another panel on screen)".to_string() };
        if ui.add_enabled_ui(can, |ui| icons::button_colored(ui, Icon::Terminal, &tip, on(shown))).inner.clicked() {
            self.toggle_region(Region::Terms);
        }
        let side = on(self.region_shown(Region::Side));
        if icons::button_colored(ui, Icon::Sidebar, &self.with_keys(Cmd::Sidebar, "side panel"), side).clicked() {
            self.toggle_region(Region::Side);
        }
        let editor = on(self.region_shown(Region::Editor));
        if icons::button_colored(ui, Icon::Editor, &self.with_keys(Cmd::Editor, "editor"), editor).clicked() {
            self.toggle_region(Region::Editor);
        }
        if icons::button(ui, Icon::Search, &self.with_keys(Cmd::Palette, "command palette")).clicked() {
            self.run_cmd(Cmd::Palette);
        }
        if ui.add(egui::Button::new(RichText::new("?").size(13.0).color(theme::text_dim())).frame(false)).on_hover_text(self.with_keys(Cmd::Help, "help")).clicked() {
            // A Help popup up: closed (a toggle); else as its key: opened,
            // brought back, its tab shown.
            if self.tool_open(Tool::Help) && !self.win.tools_min.contains(&Tool::Help) {
                self.close_tool(Tool::Help);
            } else {
                self.run_cmd(Cmd::Help);
            }
        }
        if ui.add(egui::Button::new(RichText::new("Aa").size(12.5).color(theme::text_dim())).frame(false)).on_hover_text("fonts").clicked() {
            if self.win.font_menu.is_some() {
                self.win.font_menu = None;
            } else {
                self.open_font_menu();
            }
        }
        let ti = if theme::is_light() { Icon::Sun } else { Icon::Moon };
        let tr = icons::button(ui, ti, "theme");
        if tr.clicked() {
            self.win.theme_menu = if self.win.theme_menu.is_some() { None } else { Some(tr.rect) };
        }
        ui.separator();
    }

    /// What is minimized (docs/architecture.md 1.1, rule 3): side panels
    /// and editors (with `panels`; not in focus mode, which shows none),
    /// tool panels. One is a button with its name, more the list of them
    /// (a click brings one back, its x closes it). Laid right to left.
    pub(crate) fn ui_minimized_bar(&mut self, ui: &mut Ui, panels: bool) {
        let mut all = Vec::new();
        self.win.state.layout.panels(&mut all);
        // (The terminal has a chip of its own: `ui_terminal_chip`.)
        let mut mins: Vec<Minimized> = if panels { self.win.state.minimized.iter().copied().filter(|p| all.contains(p) && *p != PanelId::TERMS).map(Minimized::Panel).collect() } else { Vec::new() };
        let ctx = ui.ctx().clone();
        mins.extend(self.win.tools_min.iter().copied().filter(|t| self.tool_open(*t)).map(Minimized::Tool));
        if mins.is_empty() {
            return;
        }
        let small = |s: String, c: Color32| RichText::new(s).size(11.5).color(c);
        let name = |a: &App, m: Minimized| match m {
            Minimized::Panel(p) => a.panel_title(p),
            Minimized::Tool(t) => t.title().to_string(),
        };
        let close_words = |a: &App, m: Minimized| match m {
            Minimized::Panel(p) => a.closing_words(p),
            Minimized::Tool(_) => ("Close", "close".to_string()),
        };
        let (mut back, mut close, mut every) = (None, None, false);
        if let [m] = mins[..] {
            let b = ui.add(egui::Button::new(small(name(self, m), theme::text())).min_size(vec2(0.0, 18.0))).on_hover_text("minimized: click to bring it back (right-click: close)");
            if b.clicked() {
                back = Some(m);
            }
            b.context_menu(|ui| {
                if ui.button(close_words(self, m).0).clicked() {
                    close = Some(m);
                    ui.close_menu();
                }
            });
        } else {
            let list = self.win.id("minimized-panels");
            let button = ui.add(egui::Button::new(small(format!("{} minimized \u{25b4}", mins.len()), theme::text())).min_size(vec2(0.0, 18.0))).on_hover_text("what is minimized: click one to bring it back");
            if button.clicked() {
                ui.memory_mut(|m| m.toggle_popup(list));
            }
            egui::popup_above_or_below_widget(ui, list, &button, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                ui.set_min_width(240.0);
                for &m in &mins {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(false, RichText::new(name(self, m)).size(12.5)).on_hover_text("bring it back").clicked() {
                            back = Some(m);
                            ui.memory_mut(|m| m.close_popup());
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icons::button(ui, Icon::Cross, &close_words(self, m).1).clicked() {
                                close = Some(m);
                            }
                        });
                    });
                }
                ui.separator();
                if ui.button("Restore all").clicked() {
                    every = true;
                    ui.memory_mut(|m| m.close_popup());
                }
            });
        }
        // (Restore all: the terminal too, minimized with its own chip.)
        if every && !self.region_shown(Region::Terms) {
            self.restore_panel(PanelId::TERMS);
        }
        for m in mins.iter().copied().filter(|_| every).chain(back) {
            match m {
                Minimized::Panel(p) => self.restore_panel(p),
                Minimized::Tool(t) => self.set_tool_minimized(t, false),
            }
        }
        match close {
            Some(Minimized::Panel(p)) => self.close_or_hide(p),
            // (As its ×: at its next pass.)
            Some(Minimized::Tool(t)) => crate::widgets::close_popup(&ctx, t.title()),
            None => {}
        }
        if back.is_some() || close.is_some() || every {
            ctx.request_repaint();
        }
        ui.add_space(6.0);
    }

    /// The terminal minimized: which session is active, said and picked
    /// here (its list switches the session without bringing the terminal
    /// back; a click on the name, or "Show the terminal", brings it back).
    pub(crate) fn ui_terminal_chip(&mut self, ui: &mut Ui) {
        if self.region_shown(Region::Terms) {
            return;
        }
        let ctx = ui.ctx().clone();
        let small = |s: String, c: Color32| RichText::new(s).size(11.5).color(c);
        let titles: Vec<String> = self.win.tabs.iter().map(|t| t.title(self.model.panes.get(&t.active))).collect();
        let now = titles.get(self.win.active_tab).cloned().unwrap_or_default();
        let (mut pick, mut show) = (None, false);
        let list = self.win.id("terminal-sessions");
        let arrow = ui.add(egui::Button::new(small("\u{25b4}".into(), theme::text())).min_size(vec2(18.0, 18.0))).on_hover_text("the terminal's sessions: pick the active one");
        let name = ui.add(egui::Button::new(small(format!("Terminal \u{00b7} {now}"), theme::text())).min_size(vec2(0.0, 18.0))).on_hover_text("the terminal, minimized: click to bring it back");
        if name.clicked() {
            show = true;
        }
        if arrow.clicked() {
            ui.memory_mut(|m| m.toggle_popup(list));
        }
        egui::popup_above_or_below_widget(ui, list, &arrow, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
            ui.set_min_width(240.0);
            for (i, t) in titles.iter().enumerate() {
                if ui.selectable_label(i == self.win.active_tab, RichText::new(t).size(12.5)).on_hover_text("make it the active session (the terminal stays minimized)").clicked() {
                    pick = Some(i);
                    ui.memory_mut(|m| m.close_popup());
                }
            }
            ui.separator();
            if ui.button("Show the terminal").clicked() {
                show = true;
                ui.memory_mut(|m| m.close_popup());
            }
        });
        if let Some(i) = pick.filter(|i| *i != self.win.active_tab) {
            self.win.active_tab = i;
            self.on_active_changed();
            self.win.focus_term = false;
        }
        if show {
            self.restore_panel(PanelId::TERMS);
        }
        if pick.is_some() || show {
            ctx.request_repaint();
        }
        ui.add_space(6.0);
    }

    /// The open popups (tool panels: Help, Settings…), as a taskbar: the
    /// list of them all (to bring one to the front, minimize, close). A
    /// minimized one is also in `ui_minimized_bar`. Laid right to left.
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
        let button = ui.add(egui::Button::new(small(format!("{n} popup{s} \u{25b4}"), theme::text_dim())).frame(false)).on_hover_text("the open popups (Help, Settings…): bring one to the front, minimize, close");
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
                        if let Some(t) = Tool::of_title(&p.title).filter(|_| !p.minimized) {
                            if icons::button(ui, Icon::Minus, "minimize").clicked() {
                                self.set_tool_minimized(t, true);
                                self.win.focus_term = true;
                                ctx.request_repaint();
                            }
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
        if let Some(t) = gone_to.as_deref().and_then(Tool::of_title) {
            self.set_tool_minimized(t, false);
            ctx.request_repaint();
        }
        ui.add_space(6.0);
    }

    // ---- side panel -------------------------------------------------------------------
}

/// One thing minimized into the status bar.
#[derive(Clone, Copy, PartialEq)]
enum Minimized {
    Panel(PanelId),
    Tool(Tool),
}
