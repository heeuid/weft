//! The terminal tab bar: tabs shrinking to fit then scrolling, dragged to move (or to another window), their list, the buttons beside them.

use super::*;

/// Which tabs fit in `room` (by index, in order) and which go under a "more"
/// button `more` wide. The `active` one is always shown.
pub(in crate::ui_panels) fn fit_tabs(widths: &[f32], room: f32, more: f32, active: usize) -> (Vec<usize>, Vec<usize>) {
    if widths.iter().sum::<f32>() <= room {
        return ((0..widths.len()).collect(), Vec::new());
    }
    let room = room - more;
    let mut shown: Vec<usize> = Vec::new();
    let mut used = 0.0;
    for (i, w) in widths.iter().enumerate() {
        if used + w > room {
            break;
        }
        shown.push(i);
        used += w;
    }
    if !shown.contains(&active) {
        while let Some(&last) = shown.last() {
            if used + widths[active] <= room {
                break;
            }
            used -= widths[last];
            shown.pop();
        }
        shown.push(active);
    }
    let hidden = (0..widths.len()).filter(|i| !shown.contains(i)).collect();
    (shown, hidden)
}

/// The ‹ 3 / 5 › beside a tab strip too long for its room.
pub(in crate::ui_panels) const TAB_ARROW_W: f32 = 34.0;

/// The tab list's button: how many tabs there are ("3 tabs ▾"), whether
/// they fit or not, and its width.
pub(in crate::ui_panels) fn tab_count_label(n: usize) -> String {
    format!("{n} {} \u{25be}", if n == 1 { "tab" } else { "tabs" })
}

fn tab_count_width(ui: &Ui, n: usize) -> f32 {
    ui.painter().layout_no_wrap(tab_count_label(n), FontId::proportional(11.0), theme::text_faint()).size().x + 10.0
}

/// A terminal tab at its narrowest (when there are more than fit).
pub(in crate::ui_panels) const TAB_MIN_W: f32 = 90.0;

/// A mouse wheel's notch, in points of scroll (egui gives a line 40): one
/// tab along the tab strip.
pub(in crate::ui_panels) const TAB_WHEEL_NOTCH: f32 = 40.0;

/// What the tab strip needs at least beside the tab bar's buttons: one tab
/// (90) and the + and connect buttons after it, with their margins (the
/// tab list's button, and what overflowing adds, in `tab_strip_least`).
pub(in crate::ui_panels) const TAB_STRIP_LEAST: f32 = 90.0 + 4.0 + 2.0 * (22.0 + 2.0) + 2.0 + 12.0 + 16.0;

/// How far above or below the tabs (in points) a dragged tab comes off the
/// bar, and how near it must come back to be on it again.
pub(in crate::ui_panels) const TAB_TEAR_OFF: f32 = 40.0;
pub(in crate::ui_panels) const TAB_REATTACH: f32 = 16.0;

/// The line where a dragged tab would go, before tab `to` (len: the end).
fn drop_line(ui: &Ui, rects: &[egui::Rect], to: usize) {
    let x = if to < rects.len() { rects[to].left() - 1.0 } else { rects.last().map(|r| r.right() + 1.0).unwrap_or(0.0) };
    let y = rects.first().map(|r| r.y_range()).unwrap_or(egui::Rangef::new(0.0, 28.0));
    ui.painter().vline(x, y, Stroke::new(3.0_f32, theme::accent()));
    ui.painter().circle_filled(pos2(x, y.min + 2.0), 3.5, theme::accent());
    ui.painter().circle_filled(pos2(x, y.max - 2.0), 3.5, theme::accent());
}

/// Where a dragged tab lands: the index of the tab it goes before (len: the end).
pub(crate) fn tab_drop_index(rects: &[egui::Rect], x: f32) -> usize {
    rects.iter().position(|r| r.is_positive() && x < r.center().x).unwrap_or(rects.len())
}

pub(in crate::ui_panels) struct Rect2;
impl Rect2 {
    pub(in crate::ui_panels) fn dot(r: egui::Rect) -> egui::Pos2 {
        pos2(r.left() + 11.0, r.center().y)
    }
}

/// What was asked of a tab in the tab list.
pub(in crate::ui_panels) enum ListPick {
    Switch,
    Rename,
    Close(CloseWhich),
}

pub(in crate::ui_panels) fn close_menu(ui: &mut Ui, at: usize, n: usize) -> Option<CloseWhich> {
    let mut chosen = None;
    for (which, label) in CloseWhich::MENU {
        let any = !tabs_to_close(n, at, which).is_empty();
        if ui.add_enabled(any, egui::Button::new(label)).clicked() {
            chosen = Some(which);
            ui.close_menu();
        }
    }
    chosen
}

impl App {
    pub fn ui_tabbar(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            self.dock_grip(ui);
            // The buttons on the right get their room first; the tabs share
            // what is left (they used to run on under the buttons).
            // In a narrow window the buttons that do not fit beside one tab
            // and its + are left out (all of them are in the ☰ menu): they
            // used to be drawn under the tab's + and connect buttons.
            let for_buttons = ui.available_width() - self.tab_strip_least(ui);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                self.tabbar_buttons(ui, for_buttons);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    // Whatever the width (the ☰ is always there, and one
                    // tab, +, connect and the count may not fit beside it),
                    // the tabs are drawn and clicked only in the room left
                    // of the buttons: cut short there, never over them.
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
        let arrows = if n > 1 { 2.0 * (TAB_ARROW_W + 2.0) } else { 0.0 };
        TAB_STRIP_LEAST + tab_count_width(ui, n) + 2.0 + arrows
    }

    /// Every terminal tab in a list, a box to narrow it (by its title:
    /// host and folder), given the keys when it opens: a click switches to
    /// one, its × closes it, Up/Down choose one and Enter switches to it.
    /// (tab, None) to switch, (tab, Some(how)) to close.
    pub(in crate::ui_panels) fn tab_list(&self, ui: &mut Ui, query: &mut String, sel: &mut usize) -> Option<(usize, ListPick)> {
        let mut out = None;
        ui.set_width(340.0);
        let keys = crate::widgets::list_field(ui, query, "search tabs\u{2026}", f32::INFINITY, self.win.id("tab-list-q"), true, sel, usize::MAX);
        let keyed = keys.response.has_focus();
        let tf = find::TextFilter::new(query);
        let n = self.win.tabs.len();
        let rows: Vec<(usize, String, String, bool, usize)> = self
            .win.tabs
            .iter()
            .enumerate()
            .filter_map(|(ti, t)| {
                let p = self.model.panes.get(&t.active)?;
                let mut leaves = Vec::new();
                t.root.leaves(&mut leaves);
                // (Found by its name, or its host and folder.)
                let title = t.title(Some(p));
                (tf.hit(&title) || tf.hit(&p.title())).then(|| (ti, title, p.host.clone(), p.term.running(), leaves.len()))
            })
            .collect();
        *sel = (*sel).min(rows.len().saturating_sub(1));
        if keys.enter {
            if let Some(r) = rows.get(*sel) {
                out = Some((r.0, ListPick::Switch));
            }
        }
        ui.add_space(2.0);
        if rows.is_empty() {
            ui.label(RichText::new("no tab matches").size(12.0).color(theme::text_faint()));
        }
        // As tall as its rows (up to 420): left to itself it kept the
        // height it had (a popup remembers its size), and after a search
        // shown few, the rows below were cut off when it was cleared.
        let row_h = 24.0 + ui.spacing().item_spacing.y;
        let tall = (rows.len() as f32 * row_h).min(420.0);
        ScrollArea::vertical().max_height(420.0).min_scrolled_height(tall).show(ui, |ui| {
            for (k, (ti, title, host, running, panes)) in rows.iter().enumerate() {
                // Marked: the row chosen by keys, else the tab shown.
                let active = if keyed { k == *sel } else { *ti == self.win.active_tab };
                let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
                if keyed && k == *sel && keys.moved {
                    ui.scroll_to_rect(row, None);
                }
                let cr = egui::Rect::from_center_size(pos2(row.right() - 12.0, row.center().y), vec2(18.0, 18.0));
                let cresp = ui.interact(cr, Id::new(("tab-list-close", *ti)), Sense::click());
                if active {
                    ui.painter().rect_filled(row, CornerRadius::same(4), theme::tint(theme::accent(), 40));
                } else if resp.hovered() || cresp.hovered() {
                    ui.painter().rect_filled(row, CornerRadius::same(4), theme::bg_hover());
                }
                let dot = pos2(row.left() + 10.0, row.center().y);
                if *running {
                    ui.painter().circle_filled(dot, 3.5, theme::accent());
                    ui.painter().circle_stroke(dot, 5.5, Stroke::new(1.2_f32, theme::tint(theme::accent(), 140)));
                } else {
                    ui.painter().circle_filled(dot, 3.5, host_color(host));
                }
                // A split tab's panes on the right, the title (its host
                // and folder) gets the rest.
                let right = if *panes > 1 { format!("{panes} panes") } else { String::new() };
                let rw = text_width(ui.painter(), &right, FontId::proportional(11.0));
                let rx = cr.left() - 6.0;
                ui.painter().text(pos2(rx, row.center().y), Align2::RIGHT_CENTER, &right, FontId::proportional(11.0), theme::text_faint());
                let x = row.left() + 22.0;
                text_fit(ui.painter(), pos2(x, row.center().y), title, FontId::proportional(12.5), if active { theme::text() } else { theme::text_dim() }, (rx - rw - 10.0 - x).max(0.0));
                if resp.hovered() || cresp.hovered() || active {
                    if cresp.hovered() {
                        ui.painter().rect_filled(cr, CornerRadius::same(4), theme::bg_hover());
                    }
                    icons::paint(ui.painter(), cr.shrink(4.5), Icon::Cross, if cresp.hovered() { theme::text() } else { theme::text_faint() });
                }
                if cresp.clicked() {
                    out = Some((*ti, ListPick::Close(CloseWhich::This)));
                } else if resp.clicked() {
                    out = Some((*ti, ListPick::Switch));
                } else if resp.middle_clicked() {
                    out = Some((*ti, ListPick::Close(CloseWhich::This)));
                }
                cresp.on_hover_text("close this tab");
                resp.on_hover_text(format!("{title}\nclick: switch · middle-click or \u{00d7}: close · right-click: more")).context_menu(|ui| {
                    if ui.button("Rename tab\u{2026}").clicked() {
                        out = Some((*ti, ListPick::Rename));
                        ui.close_menu();
                    }
                    ui.separator();
                    if let Some(w) = close_menu(ui, *ti, n) {
                        out = Some((*ti, ListPick::Close(w)));
                    }
                });
            }
        });
        out
    }

    /// Terminal tabs: shrink to fit, then scroll sideways; drag one to move it.
    pub(in crate::ui_panels) fn tab_strip(&mut self, ui: &mut Ui) {
        let mut activate = None;
        let mut close = None;
        let mut moved: Option<(usize, usize)> = None;
        let mut to_window: Option<(usize, Option<u64>)> = None;
        // A tab let go of off the bar (where, in the window's points).
        let mut dropped_out: Option<(usize, egui::Pos2)> = None;
        let mut strip_at: Option<(egui::Rect, Vec<egui::Rect>)> = None;
        let windows = self.window_names();
        let n_tabs = self.win.tabs.len();
        let font = FontId::proportional(12.5);
        // The buttons' wider spacing would carry over and push the strip's end
        // onto the buttons on the right (the palette button lost its tooltip).
        ui.spacing_mut().item_spacing.x = 2.0;
        // Room for the tabs: all of it but the + and connect buttons and a margin.
        // (Never more than there is: past it the tabs ran under the buttons.)
        let room = (ui.available_width() - 4.0 - 2.0 * (22.0 + 2.0) - 2.0 - 12.0).max(0.0);
        // And the list's button (the count, after them), there whether they
        // fit or not: what a narrowed tab is, read in the list (as Chrome's
        // tab search).
        let total_label = tab_count_label(n_tabs);
        let total_w = tab_count_width(ui, n_tabs);
        let room = (room - total_w - 2.0).max(0.0);
        // More tabs than fit, even at their narrowest: they scroll, and how
        // many are out of sight each way (‹ 3, 5 ›) and how many there are
        // in all are shown, the arrows bringing the next one into view.
        let overflow = n_tabs > 1 && n_tabs as f32 * (TAB_MIN_W + 2.0) > room;
        let (hid_left, hid_right) = if overflow { self.win.tabbar.hidden } else { (0, 0) };
        let reveal_to = self.win.tabbar.reveal_to.take();
        let room = if overflow { (room - 2.0 * (TAB_ARROW_W + 2.0)).max(0.0) } else { room };
        // Overflowing, every tab is as narrow as it goes (TAB_MIN_W): the
        // strip shows a whole number of them, and comes to rest at a tab's
        // edge (a wheel or the scroll bar left it anywhere, a tab cut in
        // two at an end, its dot gone).
        let step = TAB_MIN_W + 2.0;
        let room = if overflow { (((room + 2.0) / step).floor().max(1.0) * step - 2.0).min(room.max(TAB_MIN_W)) } else { room };
        let mut snap_to = self.win.tabbar.snap.take();
        // The wheel over the strip moves it a tab at a time. (Left to the
        // scroll area, a notch moved it less than half a tab, and resting
        // on the nearest edge put it back where it was.) Small turns, a
        // touchpad's, add up to a tab.
        if overflow {
            let at = self.win.tabbar.strip;
            let pointer = ui.input(|i| i.pointer.hover_pos());
            if let Some(((_, offset, max), _)) = at.zip(pointer).filter(|((r, _, _), p)| r.contains(*p)) {
                let raw = ui.input(|i| i.raw_scroll_delta.x + i.raw_scroll_delta.y);
                ui.ctx().input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
                if raw != 0.0 {
                    let turned = self.win.tabbar.wheel + raw;
                    if turned.abs() >= TAB_WHEEL_NOTCH / 2.0 {
                        let tabs = (turned.abs() / TAB_WHEEL_NOTCH).round().max(1.0);
                        let from = snap_to.unwrap_or((offset / step).round() * step);
                        snap_to = Some((from - turned.signum() * tabs * step).clamp(0.0, max));
                        self.win.tabbar.wheel = 0.0;
                        ui.ctx().request_repaint();
                    } else {
                        self.win.tabbar.wheel = turned;
                    }
                }
            }
        }
        let arrow = |ui: &mut Ui, text: String, n: usize, tip: &str| {
            let color = if n > 0 { theme::text_dim() } else { theme::tint(theme::text_faint(), 90) };
            let (rect, resp) = ui.allocate_exact_size(vec2(TAB_ARROW_W, 28.0), if n > 0 { Sense::click() } else { Sense::hover() });
            if n > 0 && resp.hovered() {
                ui.painter().rect_filled(rect.shrink2(vec2(0.0, 3.0)), CornerRadius::same(4), theme::bg_hover());
            }
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), color);
            resp.on_hover_text(format!("{tip} ({n_tabs} tabs in all)")).clicked()
        };
        if overflow && arrow(ui, format!("‹ {hid_left}"), hid_left, &format!("{hid_left} more tab(s) to the left: click to see the next")) {
            self.win.tabbar.reveal_to = Some(hid_left - 1);
            ui.ctx().request_repaint();
        }
        let natural: Vec<f32> = self
            .win.tabs
            .iter()
            .map(|t| self.model.panes.get(&t.active).map(|p| ui.painter().layout_no_wrap(t.title(Some(p)), font.clone(), theme::text()).size().x).unwrap_or(0.0))
            .map(|w| (w + 52.0).clamp(110.0, 260.0))
            .collect();
        let total: f32 = natural.iter().sum::<f32>() + 2.0 * n_tabs as f32;
        // Too wide: every tab gets the same share, but not less than 90.
        let cap = if total > room { (room / n_tabs.max(1) as f32 - 2.0).max(TAB_MIN_W) } else { f32::INFINITY };
        let mut dragging = self.win.tabbar.drag;
        let reveal = self.win.tabbar.last_active != Some(self.win.active_tab);
        self.win.tabbar.last_active = Some(self.win.active_tab);
        let mut grab_at: Option<egui::Vec2> = None;
        let mut drag_at = self.win.tabbar.drag_at;
        let mut torn = self.win.tabbar.torn;
        let mut hidden_now: Option<(usize, usize)> = None;
        // Off the bar: said under the tab, where it would land (as last
        // seen); and a tab of another window dragged over this one's bar.
        let inner = ui.input(|i| i.viewport().inner_rect);
        let landing = match (dragging, torn, drag_at, inner) {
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
        let mut start_rename: Option<usize> = self.win.tabbar.start_rename.take();
        let mut renamed: Option<(usize, Option<String>)> = None;
        ui.scope(|ui| {
            ui.style_mut().always_scroll_the_only_direction = true;
            let scroll = &mut ui.style_mut().spacing.scroll;
            scroll.floating = false;
            scroll.bar_width = 3.0;
            scroll.bar_inner_margin = 1.0;
            scroll.bar_outer_margin = 0.0;
            let mut area = ScrollArea::horizontal().id_salt("term-tabs").max_width(room).auto_shrink([true, true]).drag_to_scroll(false).animated(!overflow);
            if let Some(x) = snap_to {
                area = area.horizontal_scroll_offset(x);
            }
            let out = area.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let mut rects: Vec<egui::Rect> = Vec::with_capacity(n_tabs);
                    // The tab being dragged: drawn under the pointer (title, dot color, width).
                    let mut ghost: Option<(String, Color32, f32)> = None;
                    for (ti, tab) in self.win.tabs.iter().enumerate() {
                        let Some(p) = self.model.panes.get(&tab.active) else {
                            rects.push(egui::Rect::NOTHING);
                            continue;
                        };
                        let title = tab.title(Some(p));
                        let running = p.term.running();
                        let active = ti == self.win.active_tab;
                        let w = if rename.as_ref().is_some_and(|r| r.0 == ti) { natural[ti].max(220.0) } else { natural[ti].min(cap) };
                        let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click_and_drag());
                        rects.push(rect);
                        if active && reveal || reveal_to == Some(ti) {
                            ui.scroll_to_rect(rect, None);
                        }
                        // contains_pointer, not hovered(): the close button drawn on hover
                        // sits on top of the tab and would "steal" hovered() from it, hiding
                        // itself again next frame -> endless flicker.
                        let hovered = resp.contains_pointer();
                        let lifted = dragging == Some(ti);
                        if lifted {
                            // Its place: an empty slot; the tab itself rides under the pointer.
                            ui.painter().rect_filled(rect, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, theme::tint(theme::accent(), 22));
                            ui.painter().rect_stroke(rect.shrink(1.0), CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, Stroke::new(1.0_f32, theme::tint(theme::accent(), 110)), egui::StrokeKind::Inside);
                            ghost = Some((title.clone(), host_color(&p.host), rect.width()));
                        }
                        let bg = if active || lifted {
                            theme::bg_term()
                        } else if hovered {
                            theme::bg_hover()
                        } else {
                            theme::bg_base()
                        };
                        if !lifted {
                            ui.painter().rect_filled(rect, CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, bg);
                            if active {
                                ui.painter().hline(rect.x_range().shrink(6.0), rect.top() + 1.0, Stroke::new(2.0_f32, host_color(&p.host)));
                            }
                            let dot = Rect2::dot(rect);
                            if running {
                                // A still ring, not a pulse: an animation here redrew the
                                // whole window ~16 times a second for as long as anything
                                // ran (an open nvim, a server).
                                ui.painter().circle_filled(dot, 3.5, theme::accent());
                                ui.painter().circle_stroke(dot, 5.5, Stroke::new(1.2_f32, theme::tint(theme::accent(), 140)));
                            } else {
                                ui.painter().circle_filled(dot, 3.5, host_color(&p.host));
                            }
                            let color = if active { theme::text() } else { theme::text_dim() };
                            let text_w = rect.width() - 52.0;
                            weft_draw::fallback::want(ui.ctx(), &font, &title);
                            let mut g = ui.painter().layout_no_wrap(title.clone(), font.clone(), color);
                            if g.size().x > text_w {
                                // Drop characters until it fits, then add the ellipsis.
                                let chars: Vec<char> = title.chars().collect();
                                let mut n = chars.len();
                                while n > 1 {
                                    n = (n * 9 / 10).min(n - 1);
                                    let t: String = chars[..n].iter().collect::<String>() + "…";
                                    g = ui.painter().layout_no_wrap(t, font.clone(), color);
                                    if g.size().x <= text_w {
                                        break;
                                    }
                                }
                            }
                            match rename.as_mut().filter(|r| r.0 == ti) {
                                Some((_, (_, typed, had))) => {
                                    // Typed over its title: Enter or a click
                                    // away keeps it, Esc leaves it as it was.
                                    let id = self.win.id("tab-rename");
                                    if !*had {
                                        let mut st = TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
                                        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(typed.chars().count()))));
                                        st.store(ui.ctx(), id);
                                        ui.memory_mut(|m| m.request_focus(id));
                                    }
                                    let field = egui::Rect::from_min_max(pos2(rect.left() + 16.0, rect.top() + 3.0), pos2(rect.right() - 28.0, rect.bottom() - 3.0));
                                    let auto = p.title();
                                    // (In a child: put moved the strip's cursor
                                    // back, the next tabs over this one's x.)
                                    let out = ui.new_child(egui::UiBuilder::new().max_rect(field)).add(TextEdit::singleline(typed).id(id).font(font.clone()).hint_text(auto).margin(vec2(4.0, 2.0)).desired_width(field.width()));
                                    if out.has_focus() {
                                        *had = true;
                                    } else if *had {
                                        // (Its Enter and Esc taken: the terminal,
                                        // focused again, ran its line on the Enter.)
                                        let _ = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                                        let esc = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                                        renamed = Some((ti, (!esc).then(|| typed.clone())));
                                    }
                                }
                                None => ui.painter().galley(pos2(rect.left() + 22.0, rect.center().y - g.size().y / 2.0), g, theme::text()),
                            }
                        }
                        let cr = egui::Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(18.0, 18.0));
                        if (hovered || active) && dragging.is_none() {
                            let cresp = ui.interact(cr, Id::new(("tabclose", ti)), Sense::click());
                            if cresp.hovered() {
                                ui.painter().rect_filled(cr, CornerRadius::same(4), theme::bg_hover());
                            }
                            icons::paint(ui.painter(), cr.shrink(4.5), Icon::Cross, if cresp.hovered() { theme::text() } else { theme::text_faint() });
                            if cresp.clicked() {
                                close = Some((ti, CloseWhich::This));
                            }
                        }
                        if resp.drag_started_by(egui::PointerButton::Primary) {
                            dragging = Some(ti);
                            activate = Some(ti);
                            // Where on the tab it was picked up, so the ghost stays under the pointer.
                            let grab = ui.input(|i| i.pointer.press_origin()).map(|p| p - rect.min).unwrap_or(rect.size() / 2.0);
                            grab_at = Some(grab);
                            torn = false;
                        }
                        if resp.clicked() {
                            activate = Some(ti);
                        }
                        if resp.double_clicked() {
                            start_rename = Some(ti);
                        }
                        if resp.middle_clicked() {
                            close = Some((ti, CloseWhich::This));
                        }
                        resp.on_hover_text(format!("{title}\nclick: switch · double-click: rename · drag: move · middle-click: close · right-click: more")).context_menu(|ui| {
                            if ui.button("Rename tab\u{2026}").clicked() {
                                start_rename = Some(ti);
                                ui.close_menu();
                            }
                            ui.separator();
                            if let Some(w) = close_menu(ui, ti, n_tabs) {
                                close = Some((ti, w));
                            }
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
                        });
                    }
                    // The tabs out of sight each way (more than half of
                    // one hidden), for the arrows next frame.
                    if overflow {
                        let clip = ui.clip_rect();
                        let left = rects.iter().filter(|r| r.is_positive() && r.center().x < clip.left()).count();
                        let right = rects.iter().filter(|r| r.is_positive() && r.center().x > clip.right()).count();
                        if (left, right) != (hid_left, hid_right) {
                            hidden_now = Some((left, right));
                            ui.ctx().request_repaint();
                        }
                    }
                    // The strip and its tabs on the screen, for a tab dragged
                    // here from another window (none where a window cannot
                    // tell where it is: Wayland).
                    if let Some(o) = ui.input(|i| i.viewport().inner_rect) {
                        let d = o.min.to_vec2();
                        strip_at = Some((ui.clip_rect().translate(d), rects.iter().map(|r| r.translate(d)).collect()));
                    }
                    // Dragging: where it would land, between tabs; it moves on
                    // release. Out of the window: to another window's tab bar,
                    // or a new window there (as Windows Terminal, Chrome).
                    if let Some(from) = dragging {
                        let pointer = ui.input(|i| i.pointer.interact_pos());
                        if pointer.is_some() {
                            drag_at = pointer;
                        }
                        let last = drag_at;
                        let out_of_window = last.is_some_and(|p| !ui.ctx().screen_rect().contains(p));
                        // Off the bar out of the window or well above or
                        // below its tabs; on it again once back near them.
                        let rows = rects.iter().find(|r| r.is_positive()).map(|r| r.y_range()).unwrap_or(egui::Rangef::new(0.0, 28.0));
                        if let Some(p) = last {
                            let off = (rows.min - p.y).max(p.y - rows.max).max(0.0);
                            if out_of_window || off > TAB_TEAR_OFF {
                                torn = true;
                            } else if off < TAB_REATTACH {
                                torn = false;
                            }
                        }
                        let to = pointer.filter(|_| !torn).map(|p| tab_drop_index(&rects, p.x)).unwrap_or(from);
                        if let Some(p) = pointer.filter(|_| !torn) {
                            // Near the edges, keep the strip scrolling.
                            let clip = ui.clip_rect();
                            if p.x < clip.left() + 24.0 || p.x > clip.right() - 24.0 {
                                ui.scroll_with_delta(vec2(if p.x < clip.left() + 24.0 { 8.0 } else { -8.0 }, 0.0));
                                ui.ctx().request_repaint();
                            }
                        }
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                        if to != from && to != from + 1 {
                            // Where it lands: a thick line with a dot at each end.
                            drop_line(ui, &rects, to);
                        }
                        // The tab itself, lifted, following the pointer: along
                        // the strip, or anywhere once off the bar.
                        if let (Some(p), Some((title, dot, w))) = (pointer, ghost.take()) {
                            let grab = grab_at.or(self.win.tabbar.grab).unwrap_or(vec2(w / 2.0, 14.0));
                            let at = if torn { p - grab } else { pos2(p.x - grab.x, rows.min - 3.0) };
                            let landing = landing.clone().filter(|_| torn);
                            egui::Area::new(self.win.id("tab-ghost")).order(egui::Order::Tooltip).fixed_pos(at).interactable(false).show(ui.ctx(), |ui| {
                                egui::Frame::new()
                                    .fill(theme::bg_term())
                                    .stroke(Stroke::new(1.5_f32, theme::accent()))
                                    .corner_radius(CornerRadius::same(6))
                                    .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(90) })
                                    .show(ui, |ui| {
                                        let (r, _) = ui.allocate_exact_size(vec2(w, 28.0), Sense::hover());
                                        ui.painter().circle_filled(Rect2::dot(r), 3.5, dot);
                                        let g = ui.painter().layout_no_wrap(title, FontId::proportional(12.5), theme::text());
                                        let clip = r.with_min_x(r.left() + 22.0).with_max_x(r.right() - 10.0);
                                        ui.painter().with_clip_rect(clip).galley(pos2(r.left() + 22.0, r.center().y - g.size().y / 2.0), g, theme::text());
                                    });
                                // Off the bar: what letting go would do.
                                if let Some(what) = landing {
                                    ui.add_space(2.0);
                                    egui::Frame::new().fill(theme::bg_base()).stroke(Stroke::new(1.0_f32, theme::border())).corner_radius(CornerRadius::same(4)).inner_margin(egui::Margin::symmetric(6, 2)).show(ui, |ui| {
                                        ui.label(RichText::new(what).size(11.5).color(theme::text_dim()));
                                    });
                                }
                            });
                        }
                        if ui.input(|i| i.pointer.any_released()) {
                            // Index after removing the dragged tab.
                            let dest = if to > from { to - 1 } else { to };
                            if torn {
                                dropped_out = last.map(|p| (from, p));
                            } else if dest != from {
                                moved = Some((from, dest));
                            }
                            dragging = None;
                            drag_at = None;
                            torn = false;
                        }
                    } else if let Some(p) = incoming {
                        // Another window's tab over this bar: where it would go.
                        if crate::window::on_strip(&ui.clip_rect(), p) {
                            drop_line(ui, &rects, tab_drop_index(&rects, p.x));
                        }
                    }
                });
            });
            // Where the strip is, for the wheel next frame: its width, the
            // tab bar's whole height (its scroll bar is below the tabs:
            // there egui took the wheel, moved it less than a tab, and it
            // went back, shaking).
            let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
            let area = egui::Rect::from_x_y_ranges(out.inner_rect.x_range(), ui.min_rect().union(out.inner_rect).y_range());
            self.win.tabbar.strip = Some((area, out.state.offset.x, max));
            // At rest (no wheel, no button held, no tab being dragged): on
            // the nearest tab's edge.
            if overflow && dragging.is_none() {
                let x = out.state.offset.x;
                let busy = ui.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO || i.raw_scroll_delta != egui::Vec2::ZERO || i.pointer.any_down());
                let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
                let snapped = ((x / step).round() * step).clamp(0.0, max);
                if !busy && (x - snapped).abs() > 0.5 {
                    self.win.tabbar.snap = Some(snapped);
                    ui.ctx().request_repaint();
                }
            }
        });
        self.win.tabbar.drag = dragging;
        self.win.tabbar.drag_at = drag_at;
        self.win.tabbar.torn = torn && dragging.is_some();
        // Off the bar: the other windows told where it is (on the screen).
        let mine = |d: &(u64, egui::Pos2)| d.0 == self.win.win_no;
        match (dragging, torn, drag_at, inner) {
            (Some(_), true, Some(p), Some(o)) => self.model.tab_drag = Some((self.win.win_no, o.min + p.to_vec2())),
            _ if self.model.tab_drag.as_ref().is_some_and(mine) => self.model.tab_drag = None,
            _ => {}
        }
        if grab_at.is_some() {
            self.win.tabbar.grab = grab_at;
        }
        if let Some(h) = hidden_now {
            self.win.tabbar.hidden = h;
        }
        if overflow && arrow(ui, format!("{hid_right} ›"), hid_right, &format!("{hid_right} more tab(s) to the right: click to see the next")) {
            self.win.tabbar.reveal_to = Some(n_tabs - hid_right);
            ui.ctx().request_repaint();
        }
        ui.add_space(4.0);
        if icons::button(ui, Icon::Plus, "new tab on the same host (Ctrl+Shift+T)").clicked() {
            self.run_cmd(Cmd::NewTab);
        }
        if icons::button(ui, Icon::Plug, "connect to a host (Ctrl+Shift+N)").clicked() {
            self.run_cmd(Cmd::Connect);
        }
        // Every tab in a list (as the editor's Tabs list, VS Code's and
        // Chrome's tab search), to switch to one or close one: after + and
        // connect, whether they fit or not (as Windows Terminal's ▾): how
        // many there are in all. Its command (Ctrl+Shift+A, as Chrome's)
        // opens it too.
        let (rect, resp) = ui.allocate_exact_size(vec2(total_w, 28.0), Sense::click());
        let list = self.win.id("tab-list");
        let open = ui.memory(|m| m.is_popup_open(list));
        if resp.hovered() || open {
            ui.painter().rect_filled(rect.shrink2(vec2(0.0, 3.0)), CornerRadius::same(4), theme::bg_hover());
        }
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, total_label, FontId::proportional(11.0), if resp.hovered() || open { theme::text_dim() } else { theme::text_faint() });
        let keys = self.keys_label(Cmd::TabList);
        let keys = if keys.is_empty() { String::new() } else { format!(" ({keys})") };
        let tip = if overflow {
            format!("Search tabs{keys}: every tab in a list, to switch to or close ({n_tabs} open, {hid_left} out of sight on the left, {hid_right} on the right)")
        } else {
            format!("Search tabs{keys}: every tab in a list, to switch to or close ({n_tabs} open)")
        };
        let resp = resp.on_hover_text(tip);
        if resp.clicked() || std::mem::take(&mut self.win.tabbar.open_list) {
            ui.memory_mut(|m| m.toggle_popup(list));
            self.win.tabbar.list_query.clear();
        }
        let mut query = std::mem::take(&mut self.win.tabbar.list_query);
        let mut sel = self.win.tabbar.list_sel;
        let picked = egui::popup_below_widget(ui, list, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| self.tab_list(ui, &mut query, &mut sel));
        self.win.tabbar.list_query = query;
        self.win.tabbar.list_sel = sel;
        if let Some((ti, which)) = picked.flatten() {
            match which {
                ListPick::Switch => {
                    activate = Some(ti);
                    self.win.tabbar.reveal_to = Some(ti);
                    ui.memory_mut(|m| m.close_popup());
                }
                ListPick::Rename => {
                    activate = Some(ti);
                    start_rename = Some(ti);
                    self.win.tabbar.reveal_to = Some(ti);
                    ui.memory_mut(|m| m.close_popup());
                }
                ListPick::Close(w) => close = Some((ti, w)),
            }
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
        self.win.strip_at = strip_at;
        if let Some((ti, to)) = to_window {
            self.move_tab(ti, to);
        }
        if let Some((ti, p)) = dropped_out {
            if let Some(o) = ui.input(|i| i.viewport().inner_rect) {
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
    pub(in crate::ui_panels) fn tabbar_buttons(&mut self, ui: &mut Ui, width: f32) {
        ui.spacing_mut().item_spacing.x = 6.0;
        ui.add_space(6.0);
        let start = ui.cursor().right();
        self.commands_menu(ui);
        // Room left after what is drawn so far, for one more of `w`, with
        // the separator that ends the row.
        let fits = |ui: &Ui, w: f32| start - ui.cursor().right() + w + 6.0 + 8.0 <= width;
        if !fits(ui, 14.0) {
            return;
        }
        if ui.add(egui::Button::new(RichText::new("?").size(13.0).color(theme::text_dim())).frame(false)).on_hover_text("help (F1)").clicked() {
            self.win.help = if self.win.help.is_some() { None } else { Some(HelpState::default()) };
        }
        if !fits(ui, 24.0) {
            ui.separator();
            return;
        }
        let fr = ui.add(egui::Button::new(RichText::new("Aa").size(12.5).color(theme::text_dim())).frame(false)).on_hover_text("fonts");
        if fr.clicked() {
            if self.win.font_menu.is_some() {
                self.win.font_menu = None;
            } else {
                self.open_font_menu();
            }
        }
        // Each icon button is 22 wide.
        let icon_fits = |ui: &Ui| fits(ui, 22.0);
        if !icon_fits(ui) {
            ui.separator();
            return;
        }
        let ti = if theme::is_light() { Icon::Sun } else { Icon::Moon };
        let tr = icons::button(ui, ti, "theme");
        if tr.clicked() {
            self.win.theme_menu = if self.win.theme_menu.is_some() { None } else { Some(tr.rect) };
        }
        if !icon_fits(ui) {
            ui.separator();
            return;
        }
        let sc = if self.win.state.sidebar { theme::accent() } else { theme::text_dim() };
        if icons::button_colored(ui, Icon::Sidebar, &self.with_keys(Cmd::Sidebar, "side panel"), sc).clicked() {
            self.win.state.sidebar = !self.win.state.sidebar;
        }
        if !icon_fits(ui) {
            ui.separator();
            return;
        }
        let ec = if self.win.editor.visible { theme::accent() } else { theme::text_dim() };
        if icons::button_colored(ui, Icon::Editor, &self.with_keys(Cmd::Editor, "editor"), ec).clicked() {
            self.win.editor.visible = !self.win.editor.visible;
        }
        for (icon, what, cmd) in [(Icon::SplitDown, "split down", Cmd::SplitDown), (Icon::SplitRight, "split right", Cmd::SplitRight), (Icon::Search, "command palette", Cmd::Palette)] {
            let tip = self.with_keys(cmd, what);
            if !icon_fits(ui) {
                break;
            }
            if icons::button(ui, icon, &tip).clicked() {
                self.run_cmd(cmd);
            }
        }
        ui.separator();
    }

    // ---- status bar ----------------------------------------------------------------
}

#[cfg(test)]
mod tests {

    #[test]
    fn narrow_tab_rows_keep_the_open_tab() {
        let w = [40.0, 70.0, 55.0, 50.0, 45.0];
        assert_eq!(super::fit_tabs(&w, 300.0, 28.0, 0), (vec![0, 1, 2, 3, 4], vec![]), "all fit");
        assert_eq!(super::fit_tabs(&w, 200.0, 28.0, 0), (vec![0, 1, 2], vec![3, 4]));
        // The open tab is past the edge: it takes the last places shown.
        assert_eq!(super::fit_tabs(&w, 200.0, 28.0, 4), (vec![0, 1, 4], vec![2, 3]));
        assert_eq!(super::fit_tabs(&w, 60.0, 28.0, 3), (vec![3], vec![0, 1, 2, 4]), "only the open one");
    }

    #[test]
    fn dragged_tab_lands_between_tabs() {
        use egui::{pos2, Rect};
        let rects: Vec<Rect> = (0..3).map(|i| Rect::from_min_max(pos2(i as f32 * 100.0, 0.0), pos2(i as f32 * 100.0 + 98.0, 28.0))).collect();
        assert_eq!(super::tab_drop_index(&rects, 10.0), 0);
        assert_eq!(super::tab_drop_index(&rects, 60.0), 1, "past the middle of the first tab");
        assert_eq!(super::tab_drop_index(&rects, 160.0), 2);
        assert_eq!(super::tab_drop_index(&rects, 290.0), 3, "after the last");
    }
}
