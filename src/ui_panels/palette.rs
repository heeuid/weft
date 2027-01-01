//! The command palette and the connect box (a host to open a terminal on).

use super::*;

/// The palette's rows for what is typed: which labels, in which order.
/// Matched as everywhere (crate::find): fuzzy is fzf's, the best match
/// first; text, glob and regex keep the list's order (a glob is the whole
/// label, glob text with no wildcard is found anywhere in it). Nothing typed
/// is everything; a pattern that can't be read is said so (as everywhere).
pub fn palette_matches(mode: crate::editfind::MatchMode, query: &str, labels: &[String]) -> Result<Vec<usize>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok((0..labels.len()).collect());
    }
    let m = crate::find::Matcher::for_lines(mode, q)?;
    let mut hits: Vec<(i64, usize)> = labels.iter().enumerate().filter_map(|(i, l)| m.matches(l).map(|(score, _)| (score, i))).collect();
    if m.ranked() {
        hits.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    }
    Ok(hits.into_iter().map(|h| h.1).collect())
}

/// The palette's list with nothing typed: what there is, by group (as the
/// ☰ menu and Help have them), each group in the commands' order. Where
/// the groups start, too. Of the nine "Go to tab" one stands for 1 to 8:
/// they were half of what was seen first.
fn by_group(cmds: &[Cmd]) -> (Vec<usize>, Vec<(usize, &'static str)>) {
    let (mut order, mut heads) = (Vec::new(), Vec::new());
    for g in GROUPS {
        heads.push((order.len(), g));
        order.extend((0..cmds.len()).filter(|i| group(cmds[*i]) == g && !matches!(cmds[*i], Cmd::GoTab(1..=7))));
    }
    (order, heads)
}

pub(in crate::ui_panels) fn replace_leaf(n: Node, target: usize, new_id: usize) -> Node {
    match n {
        Node::Leaf(id) if id == target => Node::Split { vertical: true, ratio: 0.5, a: Box::new(Node::Leaf(id)), b: Box::new(Node::Leaf(new_id)) },
        Node::Leaf(id) => Node::Leaf(id),
        Node::Split { vertical, ratio, a, b } => Node::Split { vertical, ratio, a: Box::new(replace_leaf(*a, target, new_id)), b: Box::new(replace_leaf(*b, target, new_id)) },
    }
}

impl App {
    pub fn ui_palette(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.win.palette.take() else { return };
        let theme_items: Vec<(Cmd, String, String)> =
            theme::themes().map(|(i, _, name, light)| (Cmd::Theme(i), format!("Theme: {name}"), if light { "light".into() } else { "dark".into() })).collect();
        let all: Vec<(Cmd, String, String)> = COMMANDS.iter().map(|(c, _, l, _)| (*c, l.to_string(), self.keys_label(*c))).chain(theme_items).collect();
        let labels: Vec<String> = all.iter().map(|i| i.1.clone()).collect();
        let (items, bad): (Vec<(Cmd, String, String)>, Option<String>) = match palette_matches(self.model.settings.palette_mode, &st.query, &labels) {
            Ok(found) => (found.into_iter().map(|i| all[i].clone()).collect(), None),
            Err(e) => (Vec::new(), Some(e)),
        };
        // Nothing typed: to look through, so by group. Typed: the best
        // match first, whatever its group (Enter runs it).
        let (items, heads) = if st.query.trim().is_empty() {
            let (order, heads) = by_group(&items.iter().map(|i| i.0).collect::<Vec<_>>());
            let mut items: Vec<_> = order.into_iter().map(|i| items[i].clone()).collect();
            if let Some(i) = items.iter_mut().find(|i| i.0 == Cmd::GoTab(0)) {
                i.1 += " (and 2 to 8: type the number)";
            }
            (items, heads)
        } else {
            (items, Vec::new())
        };
        let mut mode = self.model.settings.palette_mode;
        let mut run = None;
        let mut keep = true;
        let area = egui::Area::new(self.win.id("palette")).anchor(Align2::CENTER_TOP, vec2(0.0, 70.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(theme::bg_raised()).corner_radius(CornerRadius::same(8)).inner_margin(8.0).show(ui, |ui| {
                ui.set_width((ctx.screen_rect().width() - 40.0).clamp(240.0, 600.0));
                let id = self.win.id("palette-q");
                let mut moved = false;
                if take_key(ui, Key::ArrowDown, |_| true) {
                    st.sel = (st.sel + 1).min(items.len().saturating_sub(1));
                    moved = true;
                }
                if take_key(ui, Key::ArrowUp, |_| true) {
                    st.sel = st.sel.saturating_sub(1);
                    moved = true;
                }
                if take_key(ui, Key::PageDown, |_| true) {
                    st.sel = (st.sel + 10).min(items.len().saturating_sub(1));
                    moved = true;
                }
                if take_key(ui, Key::PageUp, |_| true) {
                    st.sel = st.sel.saturating_sub(10);
                    moved = true;
                }
                if take_key(ui, Key::Enter, |_| true) {
                    run = items.get(st.sel).map(|i| i.0);
                }
                if take_key(ui, Key::Escape, |_| true) {
                    keep = false;
                }
                let mut r = None;
                ui.horizontal(|ui| {
                    r = Some(crate::widgets::field(ui, TextEdit::singleline(&mut st.query).id(id).hint_text("type a command").desired_width(ui.available_width() - 28.0 - 56.0)));
                    // How the query is read; a click takes the next one. (A
                    // drop-down would open outside the palette and close it.)
                    use crate::editfind::MatchMode;
                    let tip = "how to match: fuzzy (letters in order, e.g. spdn → Split down), text (as typed), glob (*, ?), regex — click for the next";
                    if ui.add_sized([50.0, 20.0], egui::Button::new(RichText::new(mode.label()).size(11.5).color(theme::text_dim()))).on_hover_text(tip).clicked() {
                        let order = [MatchMode::Fuzzy, MatchMode::Text, MatchMode::Glob, MatchMode::Regex];
                        mode = order[(order.iter().position(|m| *m == mode).unwrap_or(0) + 1) % order.len()];
                        st.sel = 0;
                    }
                    if icons::button(ui, Icon::Cross, "close (Esc)").clicked() {
                        keep = false;
                    }
                });
                let r = r.unwrap();
                r.request_focus();
                if r.changed() {
                    st.sel = 0;
                }
                ui.add_space(4.0);
                // As tall as the window allows below the palette (anchored 70
                // from the top, its search line above); the rest scrolls. From
                // the window size alone: the cursor is elsewhere while egui
                // sizes a newly opened popup, which left room for three rows.
                let room = (ctx.screen_rect().height() - 70.0 - 48.0 - 24.0).max(120.0);
                // egui keeps a popup's size from before and lets it grow only
                // when its content overflows, which a scroll list never does:
                // after a short result list (3 themes) the palette stayed that
                // small. Asking for the height the rows need makes it grow back.
                let want = room.min((items.len() + heads.len()) as f32 * 26.0);
                // A new palette or a new query starts at the top, not where
                // the list was scrolled last time.
                let mut list = ScrollArea::vertical().id_salt("palette-list").max_height(room).min_scrolled_height(want).auto_shrink([false, true]);
                if r.changed() || std::mem::take(&mut st.fresh) {
                    list = list.vertical_scroll_offset(0.0);
                }
                match &bad {
                    // (A regex half typed: what is wrong, not "no command".)
                    Some(e) => {
                        ui.colored_label(theme::error(), e);
                    }
                    None if items.is_empty() => crate::widgets::none_found(ui, "no command matches"),
                    None => {}
                }
                list.show(ui, |ui| {
                    for (i, (cmd, label, keys)) in items.iter().enumerate() {
                        let head = heads.iter().find(|h| h.0 == i).map(|(_, g)| {
                            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
                            if i > 0 {
                                ui.painter().hline(rect.x_range(), rect.top() + 2.0, ui.visuals().widgets.noninteractive.bg_stroke);
                            }
                            ui.painter().text(pos2(rect.left() + 10.0, rect.bottom() - 3.0), Align2::LEFT_BOTTOM, *g, FontId::proportional(11.5), theme::accent());
                            rect
                        });
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
                        if i == st.sel && moved {
                            // (A group's first: with its heading.)
                            ui.scroll_to_rect(head.map_or(rect, |h| h.union(rect)), None);
                        }
                        if i == st.sel || resp.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(5), if i == st.sel { theme::tint(theme::accent(), 45) } else { theme::bg_hover() });
                        }
                        let keys_w = if keys.is_empty() { 0.0 } else { text_width(ui.painter(), keys, FontId::proportional(11.5)) + 16.0 };
                        // Faint grey vanished on the selected row's accent fill.
                        let keys_color = if i == st.sel { theme::text_dim() } else { theme::text_faint() };
                        ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, keys, FontId::proportional(11.5), keys_color);
                        // Its name, and fainter what is said of it.
                        let (name, said) = label_parts(label);
                        let words = |size: f32, color| egui::TextFormat { valign: Align::Center, ..egui::TextFormat::simple(FontId::proportional(size), color) };
                        let mut job = egui::text::LayoutJob::default();
                        job.append(name, 0.0, words(13.0, theme::text()));
                        job.append(said, 0.0, words(11.5, keys_color));
                        job.wrap = egui::text::TextWrapping { max_width: (rect.width() - 20.0 - keys_w).max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('\u{2026}') };
                        let g = ui.painter().layout_job(job);
                        ui.painter().galley(pos2(rect.left() + 10.0, rect.center().y - g.size().y / 2.0), g, theme::text());
                        if resp.clicked() {
                            run = Some(*cmd);
                        }
                    }
                });
            });
        });
        if clicked_outside(ctx, area.response.rect) {
            keep = false;
        }
        if mode != self.model.settings.palette_mode {
            self.model.settings.palette_mode = mode;
            self.save_settings();
        }
        if let Some(c) = run.filter(|c| matches!(c, Cmd::FontUp | Cmd::FontDown | Cmd::FontReset | Cmd::UiUp | Cmd::UiDown | Cmd::UiReset)) {
            // Size steps keep the palette open so they can be clicked repeatedly.
            self.run_cmd(c);
            self.win.palette = Some(st);
        } else if let Some(c) = run {
            self.win.palette = None;
            self.win.focus_term = true;
            self.run_cmd(c);
        } else if keep {
            self.win.palette = Some(st);
        } else {
            self.win.focus_term = true;
        }
    }

    pub fn ui_connect(&mut self, ctx: &egui::Context) {
        let Some(mut st) = self.win.connect.take() else { return };
        let mut open: Option<String> = None;
        // Picked from the list (a profile, or a Host of ~/.ssh/config): the
        // name as it is, not split into a host and options as typed text
        // is ("my board" is one Host).
        let mut picked = false;
        let mut keep = true;
        let area = egui::Area::new(self.win.id("connect")).anchor(Align2::CENTER_TOP, vec2(0.0, 70.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(theme::bg_raised()).corner_radius(CornerRadius::same(8)).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(480.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Connect").size(15.0).color(theme::text()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::button(ui, Icon::Cross, "close (Esc)").clicked() {
                            keep = false;
                        }
                    });
                });
                ui.label(RichText::new("Terminals run over `ssh -tt`. Files, editor, search and procs use a python agent fed through `ssh -T` stdin — nothing is copied to or installed on the host.").size(11.5).color(theme::text_faint()));
                ui.add_space(6.0);
                if take_key(ui, Key::Escape, |_| true) {
                    keep = false;
                }
                let r = crate::widgets::field(ui, TextEdit::singleline(&mut st.target).hint_text("user@host  [-p 2222 …extra ssh args]").desired_width(f32::INFINITY));
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                let pw = crate::widgets::secret_field(
                    ui,
                    TextEdit::singleline(&mut st.password)
                        .password(true)
                        .hint_text("password (optional — leave blank to use keys / ssh-agent)")
                        .desired_width(f32::INFINITY),
                );
                let enter = ui.input(|i| i.key_pressed(Key::Enter));
                if (r.lost_focus() || pw.lost_focus()) && enter && !st.target.trim().is_empty() {
                    open = Some(st.target.trim().to_string());
                }
                ui.label(
                    RichText::new("The password stays in memory for this session only. It is never saved or logged.")
                        .size(11.0)
                        .color(theme::text_faint()),
                );
                ui.horizontal(|ui| {
                    ui.checkbox(&mut st.split, "open as split");
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                        if ui.add_enabled(!st.target.trim().is_empty(), egui::Button::new("Connect")).clicked() {
                            open = Some(st.target.trim().to_string());
                        }
                    });
                });
                ui.separator();
                let mut names: Vec<(String, &str)> = self
                    .model.settings
                    .profiles
                    .iter()
                    .map(|p| (p.name.clone(), match p.kind { HostKind::Local => "local shell", HostKind::Ssh { .. } => "ssh profile", HostKind::Custom { .. } => "custom transport", HostKind::Serial { .. } => "serial console" }))
                    .collect();
                for h in &self.model.ssh_hosts {
                    if !names.iter().any(|(n, _)| n == h) {
                        names.push((h.clone(), "~/.ssh/config"));
                    }
                }
                ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for (name, kind) in names {
                        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, CornerRadius::same(5), theme::bg_hover());
                        }
                        ui.painter().circle_filled(pos2(rect.left() + 12.0, rect.center().y), 4.0, host_color(&name));
                        let kind_w = text_width(ui.painter(), kind, FontId::proportional(11.5)) + 16.0;
                        ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, kind, FontId::proportional(11.5), theme::text_faint());
                        text_fit(ui.painter(), pos2(rect.left() + 26.0, rect.center().y), &name, FontId::proportional(13.5), theme::text(), rect.width() - 36.0 - kind_w);
                        if resp.clicked() {
                            open = Some(name);
                            picked = true;
                        }
                    }
                });
            });
        });
        if clicked_outside(ctx, area.response.rect) {
            keep = false;
        }
        if let Some(target) = open {
            let host = self.connect_host(&target, picked);
            if !st.password.is_empty() && host != "local" {
                // Must be set before the pane/agent spawn so both use it.
                self.set_password(&host, std::mem::take(&mut st.password));
            }
            if st.split {
                let cur = self.active_pane_id();
                let id = self.spawn_pane(&host, None);
                if let (Some(cur), Some(tab)) = (cur, self.win.tabs.get_mut(self.win.active_tab)) {
                    let root = std::mem::replace(&mut tab.root, Node::Leaf(0));
                    tab.root = replace_leaf(root, cur, id);
                    tab.active = id;
                    tab.zoomed = false;
                }
            } else {
                self.new_tab(&host, None);
            }
            self.win.focus_term = true;
        } else if keep {
            self.win.connect = Some(st);
        } else {
            self.win.focus_term = true;
        }
    }

    /// The host Connect opens for `target`: a profile of that name, or for
    /// the same host and options, or a new one, kept in settings once it
    /// has connected (a try that never did is not a profile to find
    /// again). `picked` from the list: a Host of ~/.ssh/config is its name
    /// whole ("my board"), not split into a host and options as typed text.
    pub fn connect_host(&mut self, target: &str, picked: bool) -> String {
        let mut all = self.model.settings.profiles.clone();
        all.extend(self.model.trial_profiles.iter().cloned());
        let known = all.len();
        let host = if picked && target != "local" && !all.iter().any(|p| p.name == target) {
            all.push(crate::host::Profile { name: target.into(), kind: HostKind::Ssh { target: target.into(), args: Vec::new(), x11: false, shell: Default::default(), plain: false } });
            target.to_string()
        } else {
            crate::host::connect_profile(&mut all, target)
        };
        if all.len() != known {
            if let Some(p) = all.pop() {
                self.model.data.log(&format!("profile \"{}\": kept once it connects", p.name));
                self.model.trial_profiles.push(p);
            }
        }
        host
    }
}

#[cfg(test)]
mod tests {

    #[test]
    fn the_palette_matches_fuzzy_text_glob_or_regex() {
        use super::{palette_matches, COMMANDS};
        use crate::editfind::MatchMode;
        let labels: Vec<String> = COMMANDS.iter().map(|c| c.2.to_string()).collect();
        let found = |mode, q: &str| -> Vec<&str> { palette_matches(mode, q, &labels).unwrap().into_iter().map(|i| labels[i].as_str()).collect() };
        // Nothing typed: everything, in order.
        assert_eq!(found(MatchMode::Fuzzy, "  ").len(), labels.len());
        assert_eq!(found(MatchMode::Fuzzy, "")[0], labels[0]);
        // Fuzzy: letters in order, the best first; text needs them together.
        assert_eq!(found(MatchMode::Fuzzy, "spldn").first(), Some(&"Split down"));
        assert_eq!(found(MatchMode::Fuzzy, "split down").first(), Some(&"Split down"));
        assert!(found(MatchMode::Fuzzy, "cmdpal").contains(&"Command palette"));
        // A tab's number alone is that tab (the palette says to type it).
        for n in 2..=8 {
            for mode in [MatchMode::Fuzzy, MatchMode::Text] {
                assert_eq!(found(mode, &n.to_string())[0], format!("Go to tab {n}"), "{mode:?}");
            }
        }
        assert!(found(MatchMode::Text, "spldn").is_empty());
        assert_eq!(found(MatchMode::Text, "split d"), ["Split down"]);
        assert!(found(MatchMode::Fuzzy, "zzzzqq").is_empty());
        // Glob and regex, any case, in the list's order.
        assert_eq!(found(MatchMode::Glob, "go to tab ?"), ["Go to tab 1", "Go to tab 2", "Go to tab 3", "Go to tab 4", "Go to tab 5", "Go to tab 6", "Go to tab 7", "Go to tab 8"]);
        assert_eq!(found(MatchMode::Regex, "^go to tab [1-3]$"), ["Go to tab 1", "Go to tab 2", "Go to tab 3"]);
        // A pattern that can't be read: said so, and no panic.
        assert!(palette_matches(MatchMode::Regex, "(", &labels).is_err());
        // Glob as in every line (History, the editor): {a,b}; anywhere in
        // the label, as text with no wildcard.
        let mut both = found(MatchMode::Glob, "{split down,command palette}");
        both.sort();
        assert_eq!(both, ["Command palette", "Split down"]);
        assert!(found(MatchMode::Glob, "split*").contains(&"Split down"));
        assert!(found(MatchMode::Glob, "*down").contains(&"Split down"));
        assert!(!found(MatchMode::Glob, "split").is_empty() && found(MatchMode::Glob, "plit?d").contains(&"Split down"));
        assert!(!found(MatchMode::Glob, "down*split").contains(&"Split down"), "in order");
        // Regex as there too: smart case.
        assert!(found(MatchMode::Regex, "Split").contains(&"Split down") && found(MatchMode::Regex, "SPLIT").is_empty());
    }
}
