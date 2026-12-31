//! Keyboard shortcuts: every command's keys, changed or reset.

use super::*;

/// A time setting in seconds, edited as a number and a unit (seconds,
/// minutes, hours). 0 shows `zero`.
/// A key binding drawn as keycaps ("Ctrl" "Shift" "T"); hovering shows the
/// × that a click acts on (remove). Red when another command has it too.
/// A key as caps, and its × (true: the × was clicked: remove it).
pub(in crate::ui_panels) fn key_chip(ui: &mut Ui, label: &str, clash: bool, others: &[&str]) -> (egui::Response, bool) {
    let font = FontId::monospace(11.5);
    let parts: Vec<&str> = if label.ends_with("++") { vec![label.trim_end_matches("++"), "+"] } else { label.split('+').collect() };
    let widths: Vec<f32> = parts.iter().map(|p| text_width(ui.painter(), p, font.clone()) + 10.0).collect();
    let gap = 3.0;
    let cross = 14.0;
    let w = widths.iter().sum::<f32>() + gap * (parts.len().saturating_sub(1)) as f32 + 8.0 + cross;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 22.0), Sense::click());
    let hot = resp.hovered();
    let edge = if clash { theme::error() } else if hot { theme::text_dim() } else { theme::border() };
    ui.painter().rect(rect, CornerRadius::same(5), if hot { theme::bg_hover() } else { theme::bg_raised() }, Stroke::new(1.0_f32, edge), egui::StrokeKind::Inside);
    let mut x = rect.left() + 4.0;
    for (p, pw) in parts.iter().zip(&widths) {
        let cap = egui::Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(*pw, 16.0));
        ui.painter().rect_filled(cap, CornerRadius::same(3), theme::bg_base());
        ui.painter().text(cap.center(), Align2::CENTER_CENTER, *p, font.clone(), if clash { theme::error() } else { theme::text() });
        x += pw + gap;
    }
    let cx = rect.right() - cross / 2.0 - 3.0;
    let on_x = |p: Option<egui::Pos2>| p.is_some_and(|p| p.x >= cx - cross / 2.0);
    let x_hot = hot && on_x(resp.hover_pos());
    ui.painter().text(pos2(cx, rect.center().y), Align2::CENTER_CENTER, "\u{00d7}", FontId::proportional(13.0), if x_hot { theme::error() } else { theme::text_faint() });
    let remove = resp.clicked() && on_x(resp.interact_pointer_pos());
    let tip = if x_hot {
        "remove this key".to_string()
    } else if others.is_empty() {
        "click: who gets it in a terminal, or remove it".to_string()
    } else {
        format!("also bound to: {} · click: who gets it, or remove it", others.join(", "))
    };
    (resp.on_hover_text(tip).on_hover_cursor(egui::CursorIcon::PointingHand), remove)
}

impl App {
    /// Keyboard shortcuts: every command with its keys; + binds the next key
    /// pressed, a key's × removes it, Reset goes back to the defaults.
    pub fn ui_keys_window(&mut self, ctx: &egui::Context, inside: Option<&mut Ui>) {
        if inside.is_none() && self.tool_in_editor(Tool::Keys) {
            return;
        }
        let Some(mut w) = self.win.keys_window.take() else { return };
        let mut dock = false;
        let can_dock = self.can_dock(Tool::Keys);
        let mut open = true;
        // Who uses each key, to flag a key bound twice.
        let mut uses: HashMap<String, Vec<&str>> = HashMap::new();
        for (c, keys) in &self.model.keys.map {
            let label = COMMANDS.iter().find(|x| x.0 == *c).map(|x| x.2).unwrap_or("");
            for k in keys {
                uses.entry(k.label()).or_default().push(label);
            }
        }
        let mut change: Option<(&'static str, Option<Binds>)> = None;
        let mut reset_all = false;
        let q = w.query.to_lowercase();
        let tf = find::TextFilter::new(&w.query);
        let clashing = |keys: &[String], label: &str| keys.iter().any(|k| uses.get(k).is_some_and(|v| v.iter().any(|x| *x != label)));
        let changed_n = self.model.settings.keys.len();
        let clash_n = COMMANDS.iter().filter(|c| clashing(&self.keymap_labels(c.0), c.2)).count();
        let q_id = self.win.id("keys-q");
        let mut keys = None;
        let mut rows_n = 0;
        crate::widgets::dialog(ctx, Tool::Keys.title(), vec2(680.0, 600.0)).open(&mut open).dock(can_dock, &mut dock).resizable(true).show_or_in(ctx, inside, |ui| {
            ui.horizontal(|ui| {
                // Opened: typing searches, Up/Down choose a command and
                // Enter takes a key for it (as VS Code's keybindings).
                let width = ui.available_width() - 96.0;
                keys = Some(crate::widgets::list_field(ui, &mut w.query, "search commands or keys\u{2026}", width, q_id, true, &mut w.sel, usize::MAX));
                if ui.add_enabled(changed_n > 0, egui::Button::new("Reset all")).on_hover_text("every command back to its default keys").clicked() {
                    reset_all = true;
                }
            });
            ui.horizontal(|ui| {
                ui.toggle_value(&mut w.changed_only, RichText::new(format!("changed ({changed_n})")).size(12.0)).on_hover_text("only the commands whose keys you changed");
                ui.add_enabled_ui(clash_n > 0 || w.clashes_only, |ui| {
                    let label = RichText::new(format!("clashes ({clash_n})")).size(12.0);
                    let label = if clash_n > 0 { label.color(theme::error()) } else { label };
                    ui.toggle_value(&mut w.clashes_only, label).on_hover_text("only the commands sharing a key with another");
                });
                ui.label(RichText::new("+ then press the keys · click a key: who gets it in a terminal, or remove it (×) · the word by a key: who gets it").size(11.0).color(theme::text_faint()));
            });
            ui.add_space(2.0);
            ui.separator();
            let keys = keys.take().expect("drawn");
            let keyed = keys.response.has_focus();
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let mut stripe = false;
                for g in GROUPS {
                    let rows: Vec<_> = COMMANDS
                        .iter()
                        .filter(|c| group(c.0) == g)
                        .filter(|c| q.is_empty() || tf.hit(c.2) || tf.hit(c.1) || tf.hit(&self.keys_label(c.0)))
                        .filter(|c| !w.changed_only || self.model.settings.keys.contains_key(c.1))
                        .filter(|c| !w.clashes_only || clashing(&self.keymap_labels(c.0), c.2))
                        .collect();
                    if rows.is_empty() {
                        continue;
                    }
                    ui.add_space(8.0);
                    ui.label(RichText::new(g).size(11.5).strong().color(theme::text_dim()));
                    ui.add_space(2.0);
                    for (cmd, id, label, defaults) in rows {
                        stripe = !stripe;
                        let chosen = keyed && rows_n == w.sel;
                        rows_n += 1;
                        if chosen && keys.enter {
                            w.capture = Some(id);
                            w.note = None;
                            ui.memory_mut(|m| m.surrender_focus(q_id));
                        }
                        let binds = self.bindings_of(id);
                        let custom = self.model.settings.keys.contains_key(*id);
                        let capturing = w.capture == Some(*id);
                        // One line per command: its name on the left; on the
                        // right its keys, the + to add one, and ↺ when changed.
                        let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::hover());
                        if chosen && keys.moved {
                            ui.scroll_to_rect(row, None);
                        }
                        let bg = if capturing {
                            theme::tint(theme::accent(), 40)
                        } else if chosen {
                            theme::tint(theme::accent(), 28)
                        } else if resp.hovered() {
                            theme::bg_hover()
                        } else if stripe {
                            theme::tint(theme::text_faint(), 7)
                        } else {
                            Color32::TRANSPARENT
                        };
                        ui.painter().rect_filled(row, CornerRadius::same(5), bg);
                        if capturing {
                            ui.painter().rect_stroke(row, CornerRadius::same(5), Stroke::new(1.0_f32, theme::accent()), egui::StrokeKind::Inside);
                        }
                        let mut right = ui.new_child(egui::UiBuilder::new().max_rect(row.shrink2(vec2(6.0, 0.0))).layout(egui::Layout::right_to_left(egui::Align::Center)));
                        right.spacing_mut().item_spacing.x = 4.0;
                        let def = if defaults.is_empty() { "no key".to_string() } else { defaults.join(", ") };
                        if custom {
                            if icons::button(&mut right, Icon::Refresh, &format!("back to the default: {def}")).clicked() {
                                change = Some((id, None));
                            }
                        } else {
                            right.add_space(22.0);
                        }
                        if capturing {
                            let (said, color) = match &w.note {
                                Some(n) => (n.as_str(), theme::warn()),
                                None => ("press keys… (Esc cancels)", theme::accent()),
                            };
                            right.label(RichText::new(said).size(12.0).color(color));
                        } else if icons::button(&mut right, Icon::Plus, "add a key: click, then press it").clicked() {
                            w.capture = Some(id);
                        }
                        if binds.is_empty() && !capturing {
                            right.label(RichText::new("no key").size(11.5).italics().color(theme::text_faint()));
                        }
                        for (k, pass) in binds.iter().rev() {
                            // Who gets it in a terminal, shown; chosen in the
                            // key's menu.
                            let cmd_key = crate::keys::Shortcut::parse(k).is_some_and(|s| s.cmd);
                            let word = RichText::new(pass.name()).size(10.5).color(if *pass == KeyPass::Weft { theme::text_faint() } else { theme::accent() });
                            let tip = if cmd_key { "in a terminal: weft's (a terminal has no ⌘ key: it cannot be sent there)".to_string() } else { pass_said(*cmd, *pass, label) };
                            let word = right.add(egui::Button::new(word).small().frame(false)).on_hover_text(tip);
                            let others: Vec<&str> = uses.get(k).map(|v| v.iter().copied().filter(|x| x != label).collect()).unwrap_or_default();
                            let (chip, remove) = key_chip(&mut right, k, !others.is_empty(), &others);
                            let menu = Id::new(("key-menu", *id, k.as_str()));
                            if remove {
                                change = Some((id, Some(binds.iter().filter(|(x, _)| x != k).cloned().collect())));
                            } else if chip.clicked() || chip.secondary_clicked() || word.clicked() {
                                ui.memory_mut(|m| m.toggle_popup(menu));
                            }
                            egui::popup_below_widget(ui, menu, &chip, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                                ui.set_min_width(280.0);
                                ui.label(RichText::new(format!("{k} in a terminal goes to:")).size(12.0).strong());
                                ui.add_enabled_ui(!cmd_key, |ui| {
                                    for p in KeyPass::ALL {
                                        let what = match p {
                                            KeyPass::Weft => "weft: runs the command",
                                            KeyPass::Program => "the program: weft does nothing",
                                            KeyPass::Auto => "auto: a full-screen program's (vim, less), else weft's",
                                        };
                                        if ui.radio(*pass == p, what).on_hover_text(pass_said(*cmd, p, label)).clicked() && *pass != p {
                                            change = Some((id, Some(binds.iter().map(|(x, q)| (x.clone(), if x == k { p } else { *q })).collect())));
                                            ui.memory_mut(|m| m.close_popup());
                                        }
                                    }
                                });
                                if cmd_key {
                                    ui.label(RichText::new("a terminal has no ⌘ key: it cannot be sent there").size(11.0).color(theme::text_faint()));
                                }
                                ui.separator();
                                if ui.button("Remove this key").clicked() {
                                    change = Some((id, Some(binds.iter().filter(|(x, _)| x != k).cloned().collect())));
                                    ui.memory_mut(|m| m.close_popup());
                                }
                            });
                        }
                        // The name gets what the right side left.
                        let name_right = right.min_rect().left() - 10.0;
                        let x = row.left() + 10.0;
                        if custom {
                            ui.painter().circle_filled(pos2(row.left() + 6.0, row.center().y), 2.5, theme::accent());
                        }
                        let color = if custom { theme::text() } else { theme::text_dim() };
                        text_fit(ui.painter(), pos2(x + 4.0, row.center().y), label, FontId::proportional(13.0), color, name_right - x - 4.0);
                        if custom {
                            resp.on_hover_text(format!("changed · default: {def}"));
                        }
                    }
                }
                if rows_n == 0 {
                    crate::widgets::none_found(ui, "no command matches");
                }
                ui.add_space(10.0);
                ui.label(RichText::new(TERM_KEYS_ALWAYS).size(11.0).color(theme::text_faint()));
            });
        });
        w.sel = w.sel.min(rows_n.saturating_sub(1));
        if reset_all {
            self.model.settings.keys.clear();
            self.rebuild_keys();
            self.save_settings();
        } else if let Some((id, keys)) = change {
            self.set_bindings(id, keys);
        }
        if open {
            self.win.keys_window = Some(w);
        } else {
            // A key's menu left open would come back with the window.
            ctx.memory_mut(|m| m.close_popup());
        }
        if dock {
            self.dock_tool(Tool::Keys);
        }
    }
}
