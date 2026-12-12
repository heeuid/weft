//! The terminal tab bar: the terminal panel's tabs on the shared strip
//! (`strip`), renamed on the tab, dragged to another window; the buttons
//! beside them.

use super::*;
use super::strip::{self, ListGroup, ListPick, ListRow, Mark, MenuAt, StripAct, StripOpts, StripTab};

/// What the tab strip needs at least beside the tab bar's buttons: one tab
/// (90) and the + and connect buttons after it, with their margins (the
/// tab list's button, and what overflowing adds, in `tab_strip_least`).
pub(in crate::ui_panels) const TAB_STRIP_LEAST: f32 = 90.0 + 4.0 + 2.0 * (22.0 + 2.0) + 2.0 + 12.0 + 16.0;

/// What the mouse does on a terminal tab (after its tip).
const TERM_HINT: &str = "click: switch \u{00b7} double-click: rename \u{00b7} drag: move \u{00b7} middle-click: close \u{00b7} right-click: more";

impl App {
    pub fn ui_tabbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.dock_grip(ui);
            // The buttons on the right get their room first; the tabs share
            // what is left (they used to run on under the buttons).
            // In a narrow window the buttons that do not fit beside one tab
            // and its + are left out (they are in the ☰ menu): they used to
            // be drawn under the tab's + and connect buttons.
            let for_buttons = ui.available_width() - self.tab_strip_least(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.tabbar_buttons(ui, for_buttons);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // Whatever the width (one tab, +, connect and the count
                    // may not fit), the tabs are drawn and clicked only in
                    // the room left of the buttons: cut short there, never
                    // over them.
                    // (Only on the right: the strip's scroll bar is below
                    // the row, cut it was a line high, a wheel on it lost.)
                    let mut clip = ui.clip_rect();
                    clip.max.x = clip.max.x.min(ui.max_rect().right());
                    ui.set_clip_rect(clip);
                    self.tab_strip(ui)
                });
            });
        });
    }

    /// What the tab strip needs at least: one tab, + and connect, and the
    /// list's button (the count); with more than one tab (they may
    /// overflow), both arrows too (left out, they ran on over the buttons
    /// on the right in a narrow window).
    fn tab_strip_least(&self, ui: &Ui) -> f32 {
        let n = self.win.tabs.len();
        TAB_STRIP_LEAST - strip::TAB_MIN_W + strip::strip_least(n) + strip::list_button_width(ui, n) + 2.0
    }

    /// Terminal tabs on the shared strip; + and connect after them, then
    /// the list's button.
    pub(in crate::ui_panels) fn tab_strip(&mut self, ui: &mut Ui) {
        let windows = self.window_names();
        let n_tabs = self.win.tabs.len();
        let font = FontId::proportional(12.5);
        let tabs: Vec<StripTab> = self
            .win
            .tabs
            .iter()
            .map(|t| {
                let p = self.model.panes.get(&t.active);
                let title = t.title(p);
                StripTab {
                    tip: title.clone(),
                    title,
                    mark: match p {
                        Some(p) if p.term.running() => Mark::Running,
                        Some(p) => Mark::Dot(host_color(&p.host)),
                        None => Mark::None,
                    },
                    line: p.map(|p| host_color(&p.host)),
                    color: None,
                    italic: false,
                }
            })
            .collect();
        // Off the bar: said under the tab, where it would land (as last
        // seen); and a tab of another window dragged over this one's bar.
        let inner = ui.input(|i| i.viewport().inner_rect);
        let bar = &self.win.tabbar;
        let landing = match (bar.drag, bar.torn, bar.drag_at, inner) {
            (Some(_), true, Some(p), Some(o)) => Some(match self.tab_landing(o.min + p.to_vec2()) {
                crate::window::TabLanding::Window { no, .. } => format!("Move to Window {}", no + 1),
                crate::window::TabLanding::NewWindow => "New window".to_string(),
                crate::window::TabLanding::Stays => "Stays: the window's only tab".to_string(),
            }),
            _ => None,
        };
        let incoming = self.model.tab_drag.filter(|d| d.0 != self.win.win_no).and_then(|d| Some(d.1 - inner?.min.to_vec2()));
        // A tab being renamed: its field in it, over its title. (Found by
        // its pane: gone, or the tabs moved, it is where its pane is.)
        let mut rename = self.win.tabbar.rename.take().and_then(|r| {
            let ti = self.win.tabs.iter().position(|t| {
                let mut leaves = Vec::new();
                t.root.leaves(&mut leaves);
                leaves.contains(&r.0)
            })?;
            Some((ti, r))
        });
        let rename_id = self.win.id("tab-rename");
        let auto = rename.as_ref().and_then(|r| self.win.tabs.get(r.0)).and_then(|t| self.model.panes.get(&t.active)).map(|p| p.title()).unwrap_or_default();
        let editing = rename.as_ref().map(|r| r.0);
        let mut start_rename: Option<usize> = self.win.tabbar.start_rename.take();
        let mut renamed: Option<(usize, Option<String>)> = None;
        let mut to_window: Option<(usize, Option<u64>)> = None;
        // A tab's menu, on the strip and in the list.
        let mut menu = |ui: &mut Ui, ti: usize, at: MenuAt| match at {
            MenuAt::Before => {
                if ui.button("Rename tab\u{2026}").clicked() {
                    start_rename = Some(ti);
                    ui.close_menu();
                }
                true
            }
            MenuAt::After => {
                ui.separator();
                if ui.add_enabled(n_tabs > 1, egui::Button::new("Move to new window")).clicked() {
                    to_window = Some((ti, None));
                    ui.close_menu();
                }
                ui.add_enabled_ui(!windows.is_empty(), |ui| {
                    ui.menu_button("Move to window", |ui| {
                        for (no, name) in &windows {
                            if ui.button(name).clicked() {
                                to_window = Some((ti, Some(*no)));
                                ui.close_menu();
                            }
                        }
                    });
                });
                true
            }
        };
        // Typed over its title: Enter or a click away keeps it, Esc leaves
        // it as it was.
        let mut over = |ui: &mut Ui, ti: usize, rect: egui::Rect| {
            let Some((_, (_, typed, had))) = rename.as_mut().filter(|r| r.0 == ti) else { return };
            if !*had {
                let mut st = TextEdit::load_state(ui.ctx(), rename_id).unwrap_or_default();
                st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(typed.chars().count()))));
                st.store(ui.ctx(), rename_id);
                ui.memory_mut(|m| m.request_focus(rename_id));
            }
            let field = egui::Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + 3.0), pos2(rect.right() - 28.0, rect.bottom() - 3.0));
            // (In a child: put moved the strip's cursor back, the next
            // tabs over this one's x.)
            let out = ui.new_child(egui::UiBuilder::new().max_rect(field)).add(TextEdit::singleline(typed).id(rename_id).font(font.clone()).hint_text(auto.as_str()).margin(vec2(4.0, 2.0)).desired_width(field.width()));
            if out.has_focus() {
                *had = true;
            } else if *had {
                // (Its Enter and Esc taken: the terminal, focused again,
                // ran its line on the Enter.)
                let _ = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                let esc = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                renamed = Some((ti, (!esc).then(|| typed.clone())));
            }
        };
        // Room for the tabs: all of it but the + and connect buttons, the
        // list's button and a margin (never more than there is: past it the
        // tabs ran under the buttons).
        let opts = StripOpts {
            salt: self.win.id("term-tabs"),
            active: self.win.active_tab,
            closable: true,
            movable: true,
            tear: true,
            reserve: 4.0 + 2.0 * (22.0 + 2.0) + 2.0 + 12.0 + strip::list_button_width(ui, n_tabs) + 2.0,
            least: 110.0,
            fit: false,
            list_w: 0.0,
            has_menu: true,
            editing,
            landing,
            incoming,
            hint: TERM_HINT,
        };
        let mut bar = std::mem::take(&mut self.win.tabbar);
        let out = strip::tab_strip(ui, &mut bar, &tabs, &opts, &mut menu, &mut over);
        // Off the bar: the other windows told where it is (on the screen).
        let mine = |d: &(u64, egui::Pos2)| d.0 == self.win.win_no;
        match (bar.drag, bar.torn, bar.drag_at, inner) {
            (Some(_), true, Some(p), Some(o)) => self.model.tab_drag = Some((self.win.win_no, o.min + p.to_vec2())),
            _ if self.model.tab_drag.as_ref().is_some_and(mine) => self.model.tab_drag = None,
            _ => {}
        }
        ui.add_space(4.0);
        if icons::button(ui, Icon::Plus, "new tab on the same host (Ctrl+Shift+T)").clicked() {
            self.run_cmd(Cmd::NewTab);
        }
        if icons::button(ui, Icon::Plug, "connect to a host (Ctrl+Shift+N)").clicked() {
            self.run_cmd(Cmd::Connect);
        }
        // Every tab in a list (as the editor's, VS Code's and Chrome's tab
        // search): after + and connect, whether they fit or not (as
        // Windows Terminal's ▾). Its command (Ctrl+Shift+A, as Chrome's)
        // opens it too.
        let list = self.win.id("tab-list");
        let keys = self.keys_label(Cmd::TabList);
        let resp = strip::list_button(ui, &mut bar, list, n_tabs, &keys);
        let rows: Vec<ListRow> = self
            .win
            .tabs
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                let p = self.model.panes.get(&t.active)?;
                let mut leaves = Vec::new();
                t.root.leaves(&mut leaves);
                let title = t.title(Some(p));
                // (Found by its name, or its host and folder.)
                Some(ListRow {
                    tab: ti,
                    find: p.title(),
                    tip: title.clone(),
                    title,
                    mark: if p.term.running() { Mark::Running } else { Mark::Dot(host_color(&p.host)) },
                    right: if leaves.len() > 1 { format!("{} panes", leaves.len()) } else { String::new() },
                    group: 0,
                    closable: true,
                })
            })
            .collect();
        let groups = [ListGroup { label: "Tabs", what: "terminal", open: n_tabs, first: None, always: false }];
        let active = self.win.active_tab;
        let hint = "click: switch \u{00b7} middle-click or \u{00d7}: close \u{00b7} right-click: more";
        let picked = egui::popup_below_widget(ui, list, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| strip::tab_list(ui, list, &mut bar, &rows, &groups, active, n_tabs, hint, &mut menu, None)).flatten();
        self.win.tabbar = bar;
        let mut activate = None;
        let mut close = None;
        let mut moved = None;
        let mut dropped_out = None;
        for act in out.acts {
            match act {
                StripAct::Activate(ti) => activate = Some(ti),
                StripAct::Close(ti, w) => close = Some((ti, w)),
                StripAct::Move(from, to) => moved = Some((from, to)),
                StripAct::DoubleClick(ti) => start_rename = Some(ti),
                StripAct::Dropped(ti, p) => dropped_out = Some((ti, p)),
            }
        }
        match picked {
            Some((ti, ListPick::Switch)) => {
                activate = Some(ti);
                self.win.tabbar.reveal_to = Some(ti);
                ui.memory_mut(|m| m.close_popup());
            }
            Some((ti, ListPick::Close(w))) => close = Some((ti, w)),
            None => {}
        }
        if start_rename.is_some() && ui.memory(|m| m.is_popup_open(list)) {
            ui.memory_mut(|m| m.close_popup());
        }
        // Renamed: back to the terminal (the field gone). Started: its
        // field, its name (or host and folder) there to type over; the tab
        // brought to the front.
        if let Some((ti, typed)) = renamed {
            rename = None;
            if let Some(typed) = typed {
                self.rename_tab(ti, &typed);
            }
            self.win.focus_term = true;
        }
        if let Some(ti) = start_rename.filter(|&ti| ti < self.win.tabs.len()) {
            let t = &self.win.tabs[ti];
            rename = Some((ti, (t.active, t.title(self.model.panes.get(&t.active)), false)));
            if ti != self.win.active_tab {
                activate = Some(ti);
            }
            self.win.tabbar.reveal_to = Some(ti);
            ui.ctx().request_repaint();
        }
        self.win.tabbar.rename = rename.map(|(_, r)| r);
        if let Some((from, to)) = moved {
            let active = self.win.tabs.get(self.win.active_tab).map(|t| t.active);
            let tab = self.win.tabs.remove(from);
            self.win.tabs.insert(to, tab);
            // The same tab stays active wherever it now is.
            if let Some(i) = active.and_then(|a| self.win.tabs.iter().position(|t| t.active == a)) {
                self.win.active_tab = i;
            }
            self.save_settings();
        } else if let Some(ti) = activate {
            if ti != self.win.active_tab {
                self.win.active_tab = ti;
                self.on_active_changed();
            }
            self.win.focus_term = true;
        }
        if let Some((ti, which)) = close {
            self.ask_close_tabs(ti, which);
        }
        self.win.strip_at = out.on_screen;
        if let Some((ti, to)) = to_window {
            self.move_tab(ti, to);
        }
        if let Some((ti, p)) = dropped_out {
            if let Some(o) = inner {
                // A new window's tab is where this one's tab bar starts:
                // the window put so it is under the pointer as it was held.
                let grab = self.win.tabbar.grab.unwrap_or(vec2(60.0, 14.0));
                let outer = ui.input(|i| i.viewport().outer_rect);
                let held = match (outer, &self.win.strip_at) {
                    (Some(w), Some((strip, _))) => vec2(strip.left() - w.left() + grab.x, strip.top() + grab.y - w.top()),
                    _ => vec2(80.0, 46.0),
                };
                self.drop_tab_at(ti, o.min + p.to_vec2(), held);
            }
        }
    }

    /// The buttons at the right of the tab bar, right to left.
    /// Within `width`: the ☰ menu always, the rest as far as they fit, the
    /// least needed (palette, splits) first to go.
    /// The terminal tab's own buttons, at the end of its bar: split its
    /// pane. (The window's buttons are at the start of the status bar,
    /// `window_buttons`.) Left out when they do not fit beside one tab.
    pub(in crate::ui_panels) fn tabbar_buttons(&mut self, ui: &mut Ui, width: f32) {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(6.0);
        let start = ui.cursor().right();
        // Each icon button is 22 wide.
        let fits = |ui: &Ui| start - ui.cursor().right() + 22.0 + 6.0 <= width;
        for (icon, what, cmd) in [(Icon::SplitDown, "split down", Cmd::SplitDown), (Icon::SplitRight, "split right", Cmd::SplitRight)] {
            if !fits(ui) {
                break;
            }
            let tip = self.with_keys(cmd, what);
            if icons::button(ui, icon, &tip).clicked() {
                self.run_cmd(cmd);
            }
        }
        // As a side panel's or editor's `–` (never the last panel on screen).
        if fits(ui) {
            let can = self.can_minimize(PanelId::TERMS);
            let tip = if can { self.with_keys(Cmd::TerminalPanel, "minimize the terminal into the status bar") } else { "minimize the terminal (with another panel on screen)".to_string() };
            if ui.add_enabled_ui(can, |ui| icons::button(ui, Icon::Minus, &tip)).inner.clicked() {
                self.minimize_panel(PanelId::TERMS);
            }
        }
    }

    // ---- status bar ----------------------------------------------------------------
}
