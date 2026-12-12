//! One tab strip and one tab list for every panel (docs/architecture.md
//! 1.1, rule 1): the terminal's tabs, the editor's, the side panel's. A
//! panel gives its tabs (what each shows) and the items of their menu; the
//! strip does the rest the same way everywhere: tabs shrinking to fit,
//! then scrolling a tab at a time with ‹ n / n › beside them (or, for
//! a fixed set of views as the side panel's, those that fit shown and the
//! rest in the list, as VS Code's panel), a click
//! switching, a middle click or the tab's × closing, a drag moving one
//! (the terminal's off the bar too, to another window), the same close
//! items in every tab's menu, and "N tabs ▾" listing them all.

use super::*;
use crate::window::TabBar;

/// What a tab shows on its left.
#[derive(Clone, Copy)]
pub(in crate::ui_panels) enum Mark {
    None,
    /// A host's color (a terminal tab).
    Dot(Color32),
    /// Something running in it: a still ring (an animation redrew the
    /// whole window as long as anything ran).
    Running,
    /// Its kind (a file, a memo, a diff).
    Icon(Icon),
}

/// A tab as its strip draws it.
pub(in crate::ui_panels) struct StripTab {
    pub title: String,
    /// Its tooltip's first lines (a path, a host and folder).
    pub tip: String,
    pub mark: Mark,
    /// The line along the open tab's top (a terminal's host color).
    pub line: Option<Color32>,
    /// Its title's color when not the usual (outdated on disk: warn).
    pub color: Option<Color32>,
    pub italic: bool,
}

/// How a strip behaves (the same everywhere but these).
pub(in crate::ui_panels) struct StripOpts<'a> {
    /// The scroll area's id salt (one per strip in a window).
    pub salt: Id,
    pub active: usize,
    /// Its tabs close (a × on the open and the hovered one, a middle
    /// click, the close items in their menu); the side panel's do not.
    pub closable: bool,
    /// Dragged to move; and off the bar to another window (the
    /// terminal's: `tear`).
    pub movable: bool,
    pub tear: bool,
    /// Room kept on the right for what the panel draws after the strip
    /// (its buttons, the list's button).
    pub reserve: f32,
    /// A tab's least width while all fit (the terminal's 110: a host and
    /// folder; the editor's and the side panel's as their names).
    pub least: f32,
    /// A fixed set of views (the side panel's): too many, those that fit
    /// are shown (the open one always) and the rest are in the list, its
    /// button `list_w` wide; no scrolling, no arrows.
    pub fit: bool,
    pub list_w: f32,
    /// Its tabs have a menu (the side panel's do not close: none).
    pub has_menu: bool,
    /// A tab whose title the panel draws itself (its name being typed:
    /// `over`), wider while it does.
    pub editing: Option<usize>,
    /// Off the bar: what letting go would do (said under the tab).
    pub landing: Option<String>,
    /// Another window's tab over this bar (where, in this window's points).
    pub incoming: Option<egui::Pos2>,
    /// What the mouse does, after each tab's tip.
    pub hint: &'a str,
}

/// What was done to a strip's tabs this frame.
#[derive(Debug, PartialEq)]
pub(in crate::ui_panels) enum StripAct {
    Activate(usize),
    Close(usize, CloseWhich),
    /// Moved from, to (its index once taken out).
    Move(usize, usize),
    DoubleClick(usize),
    /// Let go of off the bar (where, in the window's points).
    Dropped(usize, egui::Pos2),
}

pub(in crate::ui_panels) struct StripOut {
    pub acts: Vec<StripAct>,
    /// Tabs left out (`fit`): the panel draws the list's button.
    pub left_out: Vec<usize>,
    /// The strip and its tabs on the screen (none where a window cannot
    /// tell where it is: Wayland), for a tab dragged here from another
    /// window.
    pub on_screen: Option<(egui::Rect, Vec<egui::Rect>)>,
}

/// Where a tab's menu wants the panel's own items: before the close items
/// (Rename, Blame) or after them (Move to window, Close file tabs).
#[derive(Clone, Copy, PartialEq)]
pub(in crate::ui_panels) enum MenuAt {
    Before,
    After,
}

/// The close items of a tab's menu (the same in every strip and list).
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

/// A tab's whole menu: the panel's items, the close items, the panel's
/// items again. `menu` says whether it drew anything.
fn tab_menu(ui: &mut Ui, at: usize, n: usize, closable: bool, menu: &mut dyn FnMut(&mut Ui, usize, MenuAt) -> bool) -> Option<CloseWhich> {
    let mut chosen = None;
    let before = menu(ui, at, MenuAt::Before);
    if closable {
        if before {
            ui.separator();
        }
        chosen = close_menu(ui, at, n);
    }
    menu(ui, at, MenuAt::After);
    chosen
}

/// The mark at `at` (a tab's or a list row's left).
pub(in crate::ui_panels) fn paint_mark(p: &egui::Painter, at: egui::Pos2, mark: Mark, active: bool) {
    match mark {
        Mark::None => {}
        Mark::Dot(c) => {
            p.circle_filled(at, 3.5, c);
        }
        Mark::Running => {
            p.circle_filled(at, 3.5, theme::accent());
            p.circle_stroke(at, 5.5, Stroke::new(1.2_f32, theme::tint(theme::accent(), 140)));
        }
        Mark::Icon(icon) => {
            let r = egui::Rect::from_center_size(at, vec2(13.0, 13.0));
            icons::paint(p, r, icon, if active { theme::text_dim() } else { theme::text_faint() });
        }
    }
}

/// A title at `pos` (left, vertically centred), cut with … to `max_w`.
fn paint_title(p: &egui::Painter, pos: egui::Pos2, text: &str, font: &FontId, color: Color32, italic: bool, max_w: f32) {
    weft_draw::fallback::want(p.ctx(), font, text);
    let mut job = LayoutJob::default();
    job.append(&weft_core::shown(text), 0.0, egui::TextFormat { font_id: font.clone(), color, italics: italic, ..Default::default() });
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(job);
    p.galley(pos2(pos.x, pos.y - g.size().y / 2.0), g, color);
}

const FONT: f32 = 12.5;
const CLOSE_TIP: &str = "close (middle-click also works)";
const TAB_H: f32 = 28.0;

/// Room a tab takes beside its title: its mark on the left, its × on the right.
fn pads(mark: Mark, closable: bool) -> (f32, f32) {
    (if matches!(mark, Mark::None) { 8.0 } else { 22.0 }, if closable { 26.0 } else { 8.0 })
}

/// The list's button ("3 tabs ▾"), its width.
pub(in crate::ui_panels) fn list_button_width(ui: &Ui, n: usize) -> f32 {
    text_width(ui.painter(), &tab_count_label(n), FontId::proportional(11.0)) + 10.0
}

/// The widest a tab may be for tabs `natural` wide to fit in `room`: the
/// widest cut down to the same width, the narrower as they are
/// (infinite when all fit).
pub(in crate::ui_panels) fn share(natural: &[f32], room: f32) -> f32 {
    let mut left = room - 2.0 * natural.len() as f32;
    if natural.iter().sum::<f32>() <= left {
        return f32::INFINITY;
    }
    let mut sorted = natural.to_vec();
    sorted.sort_by(f32::total_cmp);
    for (k, w) in sorted.iter().enumerate() {
        let rest = (sorted.len() - k) as f32;
        if w * rest > left {
            return (left / rest).max(0.0);
        }
        left -= w;
    }
    f32::INFINITY
}

/// What a strip needs at least with `n` tabs: one tab at its narrowest
/// and, with more than one (they may overflow), both arrows.
pub(in crate::ui_panels) fn strip_least(n: usize) -> f32 {
    TAB_MIN_W + if n > 1 { 2.0 * (TAB_ARROW_W + 2.0) } else { 0.0 }
}

/// The tabs of a panel: shrink to fit, then scroll sideways a tab at a
/// time; the tab list's button is the panel's to draw after it
/// (`list_button`), with its own buttons.
pub(in crate::ui_panels) fn tab_strip(ui: &mut Ui, st: &mut TabBar, tabs: &[StripTab], o: &StripOpts, menu: &mut dyn FnMut(&mut Ui, usize, MenuAt) -> bool, over: &mut dyn FnMut(&mut Ui, usize, egui::Rect)) -> StripOut {
    let mut acts = Vec::new();
    let n_tabs = tabs.len();
    let font = FontId::proportional(FONT);
    ui.spacing_mut().item_spacing.x = 2.0;
    let room = (ui.available_width() - o.reserve).max(0.0);
    // Each tab as wide as its title (and its mark and ×), within the
    // panel's least and 260.
    let natural: Vec<f32> = tabs
        .iter()
        .map(|t| {
            let (l, r) = pads(t.mark, o.closable);
            (text_width(ui.painter(), &t.title, font.clone()) + l + r).clamp(o.least.max(l + r + 16.0), 260.0)
        })
        .collect();
    // More tabs than fit, even at their narrowest (TAB_MIN_W, or their
    // title's if less): they scroll, and how many are out of sight each
    // way (‹ 3, 5 ›) is shown, the arrows bringing the next one into view.
    let overflow = !o.fit && n_tabs > 1 && natural.iter().map(|w| w.min(TAB_MIN_W) + 2.0).sum::<f32>() > room;
    let left_out = if o.fit {
        let widths: Vec<f32> = natural.iter().map(|w| w + 2.0).collect();
        fit_tabs(&widths, room, o.list_w + 2.0, o.active).1
    } else {
        Vec::new()
    };
    let (hid_left, hid_right) = if overflow { st.hidden } else { (0, 0) };
    let reveal_to = st.reveal_to.take();
    let room = if overflow { (room - 2.0 * (TAB_ARROW_W + 2.0)).max(0.0) } else { room };
    // Overflowing, every tab is as narrow as it goes (TAB_MIN_W): the
    // strip shows a whole number of them, and comes to rest at a tab's
    // edge (a wheel or the scroll bar left it anywhere, a tab cut in two
    // at an end, its mark gone).
    let step = TAB_MIN_W + 2.0;
    let room = if overflow { (((room + 2.0) / step).floor().max(1.0) * step - 2.0).min(room.max(TAB_MIN_W)) } else { room };
    let mut snap_to = st.snap.take();
    // The wheel over the strip moves it a tab at a time. (Left to the
    // scroll area, a notch moved it less than half a tab, and resting on
    // the nearest edge put it back where it was.) Small turns, a
    // touchpad's, add up to a tab.
    if overflow {
        let pointer = ui.input(|i| i.pointer.hover_pos());
        if let Some(((_, offset, max), _)) = st.strip.zip(pointer).filter(|((r, _, _), p)| r.contains(*p)) {
            let raw = ui.input(|i| i.raw_scroll_delta.x + i.raw_scroll_delta.y);
            ui.ctx().input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
            if raw != 0.0 {
                let turned = st.wheel + raw;
                if turned.abs() >= TAB_WHEEL_NOTCH / 2.0 {
                    let tabs = (turned.abs() / TAB_WHEEL_NOTCH).round().max(1.0);
                    let from = snap_to.unwrap_or((offset / step).round() * step);
                    snap_to = Some((from - turned.signum() * tabs * step).clamp(0.0, max));
                    st.wheel = 0.0;
                    ui.ctx().request_repaint();
                } else {
                    st.wheel = turned;
                }
            }
        }
    }
    let arrow = |ui: &mut Ui, text: String, n: usize, tip: &str| {
        let color = if n > 0 { theme::text_dim() } else { theme::tint(theme::text_faint(), 90) };
        let (rect, resp) = ui.allocate_exact_size(vec2(TAB_ARROW_W, TAB_H), if n > 0 { Sense::click() } else { Sense::hover() });
        if n > 0 && resp.hovered() {
            ui.painter().rect_filled(rect.shrink2(vec2(0.0, 3.0)), CornerRadius::same(4), theme::bg_hover());
        }
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, text, FontId::proportional(11.5), color);
        resp.on_hover_text(format!("{tip} ({n_tabs} tabs in all)")).clicked()
    };
    if overflow && arrow(ui, format!("‹ {hid_left}"), hid_left, &format!("{hid_left} more tab(s) to the left: click to see the next")) {
        st.reveal_to = Some(hid_left - 1);
        ui.ctx().request_repaint();
    }
    // Too wide but not overflowing: the widest give up room first, down
    // to the same width (the narrower keep theirs). Overflowing: all
    // TAB_MIN_W, the strip moving a whole tab at a time.
    let cap = if overflow || o.fit { if overflow { TAB_MIN_W } else { f32::INFINITY } } else { share(&natural, room) };
    let mut dragging = st.drag.filter(|&d| d < n_tabs && o.movable);
    let reveal = st.last_active != Some(o.active);
    st.last_active = Some(o.active);
    let mut grab_at: Option<egui::Vec2> = None;
    let mut drag_was = None;
    let mut drag_at = st.drag_at;
    let mut torn = st.torn;
    let mut hidden_now: Option<(usize, usize)> = None;
    let mut on_screen = None;
    let scope = ui.scope(|ui| {
        ui.style_mut().always_scroll_the_only_direction = true;
        let scroll = &mut ui.style_mut().spacing.scroll;
        scroll.floating = false;
        scroll.bar_width = 3.0;
        scroll.bar_inner_margin = 1.0;
        scroll.bar_outer_margin = 0.0;
        let mut area = ScrollArea::horizontal().id_salt(o.salt).max_width(room).auto_shrink([true, true]).drag_to_scroll(false).animated(!overflow);
        if let Some(x) = snap_to {
            area = area.horizontal_scroll_offset(x);
        }
        area.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut rects: Vec<egui::Rect> = Vec::with_capacity(n_tabs);
                // The tab being dragged, drawn under the pointer.
                let mut ghost: Option<(usize, f32)> = None;
                for (ti, tab) in tabs.iter().enumerate() {
                    if left_out.contains(&ti) {
                        rects.push(egui::Rect::NOTHING);
                        continue;
                    }
                    let active = ti == o.active;
                    let editing = o.editing == Some(ti);
                    let w = if editing { natural[ti].max(220.0) } else if overflow { TAB_MIN_W } else { natural[ti].min(cap) };
                    let sense = if o.movable { Sense::click_and_drag() } else { Sense::click() };
                    let (rect, resp) = ui.allocate_exact_size(vec2(w, TAB_H), sense);
                    rects.push(rect);
                    if active && reveal || reveal_to == Some(ti) {
                        ui.scroll_to_rect(rect, None);
                    }
                    // contains_pointer, not hovered(): the × drawn on hover sits
                    // on top of the tab and would "steal" hovered() from it,
                    // hiding itself again next frame: endless flicker.
                    let hovered = resp.contains_pointer();
                    let lifted = dragging == Some(ti);
                    let corners = CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 };
                    if lifted {
                        // Its place: an empty slot; the tab itself rides under the pointer.
                        ui.painter().rect_filled(rect, corners, theme::tint(theme::accent(), 22));
                        ui.painter().rect_stroke(rect.shrink(1.0), corners, Stroke::new(1.0_f32, theme::tint(theme::accent(), 110)), egui::StrokeKind::Inside);
                        ghost = Some((ti, rect.width()));
                    } else {
                        let bg = if active { theme::bg_term() } else if hovered { theme::bg_hover() } else { theme::bg_base() };
                        ui.painter().rect_filled(rect, corners, bg);
                        if active {
                            ui.painter().hline(rect.x_range().shrink(6.0), rect.top() + 1.0, Stroke::new(2.0_f32, tab.line.unwrap_or(theme::accent())));
                        }
                        paint_mark(ui.painter(), pos2(rect.left() + 11.0, rect.center().y), tab.mark, active);
                        let (l, r) = pads(tab.mark, o.closable);
                        if editing {
                            over(ui, ti, rect);
                        } else {
                            let color = tab.color.unwrap_or(if active { theme::text() } else { theme::text_dim() });
                            paint_title(ui.painter(), pos2(rect.left() + l, rect.center().y), &tab.title, &font, color, tab.italic, rect.width() - l - r);
                        }
                    }
                    if o.closable && (hovered || active) && dragging.is_none() {
                        let cr = egui::Rect::from_center_size(pos2(rect.right() - 15.0, rect.center().y), vec2(18.0, 18.0));
                        let cresp = ui.interact(cr, o.salt.with(("close", ti)), Sense::click());
                        icons::note(CLOSE_TIP, cr.intersect(ui.clip_rect()));
                        if cresp.hovered() {
                            ui.painter().rect_filled(cr, CornerRadius::same(4), theme::bg_hover());
                        }
                        icons::paint(ui.painter(), cr.shrink(4.5), Icon::Cross, if cresp.hovered() { theme::text() } else { theme::text_faint() });
                        if cresp.on_hover_text(CLOSE_TIP).clicked() {
                            acts.push(StripAct::Close(ti, CloseWhich::This));
                        }
                    }
                    if o.movable && resp.drag_started_by(egui::PointerButton::Primary) {
                        dragging = Some(ti);
                        drag_was = Some(o.active);
                        acts.push(StripAct::Activate(ti));
                        // Where on the tab it was picked up, so the ghost stays under the pointer.
                        let grab = ui.input(|i| i.pointer.press_origin()).map(|p| p - rect.min).unwrap_or(rect.size() / 2.0);
                        grab_at = Some(grab);
                        torn = false;
                    }
                    if resp.clicked() {
                        acts.push(StripAct::Activate(ti));
                    }
                    if resp.double_clicked() {
                        acts.push(StripAct::DoubleClick(ti));
                    }
                    if o.closable && resp.middle_clicked() {
                        acts.push(StripAct::Close(ti, CloseWhich::This));
                    }
                    let tip = if tab.tip.is_empty() { o.hint.to_string() } else { format!("{}\n{}", tab.tip, o.hint) };
                    let resp = resp.on_hover_text(tip);
                    if o.has_menu {
                        resp.context_menu(|ui| {
                            if let Some(w) = tab_menu(ui, ti, n_tabs, o.closable, menu) {
                                acts.push(StripAct::Close(ti, w));
                            }
                        });
                    }
                }
                // The tabs out of sight each way (more than half of one
                // hidden), for the arrows next frame.
                if overflow {
                    let clip = ui.clip_rect();
                    let left = rects.iter().filter(|r| r.is_positive() && r.center().x < clip.left()).count();
                    let right = rects.iter().filter(|r| r.is_positive() && r.center().x > clip.right()).count();
                    if (left, right) != (hid_left, hid_right) {
                        hidden_now = Some((left, right));
                        ui.ctx().request_repaint();
                    }
                }
                if let Some(w) = ui.input(|i| i.viewport().inner_rect) {
                    let d = w.min.to_vec2();
                    on_screen = Some((ui.clip_rect().translate(d), rects.iter().map(|r| r.translate(d)).collect()));
                }
                // Dragging: where it would land, between tabs; it moves on
                // release. Torn off (the terminal's): to another window's
                // tab bar, or a new window there (as Windows Terminal, Chrome).
                if let Some(from) = dragging {
                    let pointer = ui.input(|i| i.pointer.interact_pos());
                    if pointer.is_some() {
                        drag_at = pointer;
                    }
                    let last = drag_at;
                    let out_of_window = last.is_some_and(|p| !ui.ctx().screen_rect().contains(p));
                    // Off the bar out of the window or well above or below
                    // its tabs; on it again once back near them.
                    let rows = rects.iter().find(|r| r.is_positive()).map(|r| r.y_range()).unwrap_or(egui::Rangef::new(0.0, TAB_H));
                    if let (Some(p), true) = (last, o.tear) {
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
                    // (A fixed set of views is not reordered: only dragged off.)
                    if to != from && to != from + 1 && !o.fit {
                        drop_line(ui, &rects, to);
                    }
                    // The tab itself, lifted, following the pointer: along
                    // the strip, or anywhere once off the bar.
                    if let (Some(p), Some((gi, w))) = (pointer, ghost.take()) {
                        let grab = grab_at.or(st.grab).unwrap_or(vec2(w / 2.0, 14.0));
                        let at = if torn { p - grab } else { pos2(p.x - grab.x, rows.min - 3.0) };
                        let landing = o.landing.clone().filter(|_| torn);
                        let tab = &tabs[gi];
                        egui::Area::new(o.salt.with("ghost")).order(egui::Order::Tooltip).fixed_pos(at).interactable(false).show(ui.ctx(), |ui| {
                            egui::Frame::new()
                                .fill(theme::bg_term())
                                .stroke(Stroke::new(1.5_f32, theme::accent()))
                                .corner_radius(CornerRadius::same(6))
                                .shadow(egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: Color32::from_black_alpha(90) })
                                .show(ui, |ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(w, TAB_H), Sense::hover());
                                    paint_mark(ui.painter(), pos2(r.left() + 11.0, r.center().y), tab.mark, true);
                                    let (l, _) = pads(tab.mark, false);
                                    paint_title(ui.painter(), pos2(r.left() + l, r.center().y), &tab.title, &font, theme::text(), tab.italic, r.width() - l - 10.0);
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
                            if let Some(p) = last {
                                acts.push(StripAct::Dropped(from, p));
                            }
                        } else if dest != from && !o.fit {
                            acts.push(StripAct::Move(from, dest));
                        }
                        dragging = None;
                        drag_at = None;
                        torn = false;
                    }
                } else if let Some(p) = o.incoming {
                    // Another window's tab over this bar: where it would go.
                    if crate::window::on_strip(&ui.clip_rect(), p) {
                        drop_line(ui, &rects, tab_drop_index(&rects, p.x));
                    }
                }
            });
        })
    });
    let out = scope.inner;
    // Where the strip is, for the wheel next frame: its width, the row's
    // whole height (its scroll bar is below the tabs: there egui took the
    // wheel, moved it less than a tab, and it went back, shaking).
    let max = (out.content_size.x - out.inner_rect.width()).max(0.0);
    let area = egui::Rect::from_x_y_ranges(out.inner_rect.x_range(), scope.response.rect.union(out.inner_rect).y_range());
    st.strip = Some((area, out.state.offset.x, max));
    // At rest (no wheel, no button held, no tab being dragged): on the
    // nearest tab's edge.
    if overflow && dragging.is_none() {
        let x = out.state.offset.x;
        let busy = ui.input(|i| i.smooth_scroll_delta != egui::Vec2::ZERO || i.raw_scroll_delta != egui::Vec2::ZERO || i.pointer.any_down());
        let snapped = ((x / step).round() * step).clamp(0.0, max);
        if !busy && (x - snapped).abs() > 0.5 {
            st.snap = Some(snapped);
            ui.ctx().request_repaint();
        }
    }
    st.drag = dragging;
    st.drag_at = drag_at;
    if drag_was.is_some() {
        st.drag_was = drag_was;
    }
    st.torn = torn && dragging.is_some();
    if grab_at.is_some() {
        st.grab = grab_at;
    }
    if let Some(h) = hidden_now {
        st.hidden = h;
    }
    if overflow && arrow(ui, format!("{hid_right} ›"), hid_right, &format!("{hid_right} more tab(s) to the right: click to see the next")) {
        st.reveal_to = Some(n_tabs - hid_right);
        ui.ctx().request_repaint();
    }
    StripOut { acts, left_out, on_screen }
}

/// The list's button ("3 tabs ▾"): every tab in a list, to switch to or
/// close (as Windows Terminal's ▾, Chrome's tab search). A click, or the
/// tab list command (`st.open_list`), opens and closes it. `key` is the
/// command's keys ("" for none).
pub(in crate::ui_panels) fn list_button(ui: &mut Ui, st: &mut TabBar, id: Id, n: usize, key: &str) -> egui::Response {
    let w = list_button_width(ui, n);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, TAB_H), Sense::click());
    let open = ui.memory(|m| m.is_popup_open(id));
    if resp.hovered() || open {
        ui.painter().rect_filled(rect.shrink2(vec2(0.0, 3.0)), CornerRadius::same(4), theme::bg_hover());
    }
    ui.painter().text(rect.center(), Align2::CENTER_CENTER, tab_count_label(n), FontId::proportional(11.0), if resp.hovered() || open { theme::text_dim() } else { theme::text_faint() });
    let keys = if key.is_empty() { String::new() } else { format!(" ({key})") };
    let (l, r) = st.hidden;
    let more = if l + r > 0 { format!(", {l} out of sight on the left, {r} on the right") } else { String::new() };
    let resp = resp.on_hover_text(format!("Search tabs{keys}: every tab in a list, to switch to or close ({n} open{more})"));
    if resp.clicked() || std::mem::take(&mut st.open_list) {
        ui.memory_mut(|m| m.toggle_popup(id));
        st.list_query.clear();
        st.list_sel = 0;
    }
    resp
}

/// A row of the tab list.
pub(in crate::ui_panels) struct ListRow {
    pub tab: usize,
    pub title: String,
    /// More it is found by (a pane's host and folder, a file's path).
    pub find: String,
    pub mark: Mark,
    /// On its right (a split tab's panes).
    pub right: String,
    pub tip: String,
    pub group: usize,
    /// It closes (a × on it, a middle click, the close items in its menu).
    pub closable: bool,
}

/// A heading in the tab list (with more than one group): its tabs open
/// (closed together by its ×), the first of them.
pub(in crate::ui_panels) struct ListGroup {
    pub label: &'static str,
    /// What its × closes, said in its tooltip ("file", "memo").
    pub what: &'static str,
    pub open: usize,
    pub first: Option<usize>,
    /// Shown with no row matching (the editor's Memos: its rows are the
    /// panel's own, `extra`).
    pub always: bool,
}

/// What was asked of a tab in the tab list.
#[derive(Debug, PartialEq)]
pub(in crate::ui_panels) enum ListPick {
    Switch,
    Close(CloseWhich),
}

/// Rows the panel adds to its list (the editor's memos, open or not):
/// given the search, the row chosen by keys among them, whether the keys
/// moved and Enter; it says how many it drew.
pub(in crate::ui_panels) type ListExtra<'a> = &'a mut dyn FnMut(&mut Ui, &str, Option<usize>, bool, bool) -> usize;

/// Every tab in a list, a box to narrow it, given the keys when it opens:
/// a click switches to one, a middle click or its × closes it, its menu
/// is the tab's; Up/Down choose one and Enter switches to it. With more
/// than one group, a heading over each with a × closing its tabs.
#[allow(clippy::too_many_arguments)]
pub(in crate::ui_panels) fn tab_list(ui: &mut Ui, id: Id, st: &mut TabBar, rows: &[ListRow], groups: &[ListGroup], active: usize, n_tabs: usize, hint: &str, menu: &mut dyn FnMut(&mut Ui, usize, MenuAt) -> bool, mut extra: Option<ListExtra>) -> Option<(usize, ListPick)> {
    let mut out = None;
    ui.set_width(360.0);
    let what = if extra.is_some() { "search tabs and memos\u{2026}" } else { "search tabs\u{2026}" };
    let keys = crate::widgets::list_field(ui, &mut st.list_query, what, f32::INFINITY, id.with("q"), true, &mut st.list_sel, usize::MAX);
    let keyed = keys.response.has_focus();
    let query = st.list_query.clone();
    let tf = find::TextFilter::new(&query);
    let shown: Vec<&ListRow> = rows.iter().filter(|r| tf.hit(&r.title) || tf.hit(&r.find)).collect();
    let sel = st.list_sel;
    if keys.enter {
        if let Some(r) = shown.get(sel) {
            out = Some((r.tab, ListPick::Switch));
        }
    }
    ui.add_space(2.0);
    if shown.is_empty() && extra.is_none() {
        ui.label(RichText::new("no tab matches").size(12.0).color(theme::text_faint()));
    }
    // As tall as its rows (up to 460): left to itself it kept the height
    // it had (a popup remembers its size), and after a search showed few,
    // the rows below were cut off when it was cleared.
    let row_h = 24.0 + ui.spacing().item_spacing.y;
    let tall = (shown.len() as f32 * row_h).min(460.0);
    let mut n = 0;
    ScrollArea::vertical().max_height(460.0).min_scrolled_height(tall).show(ui, |ui| {
        for (gi, g) in groups.iter().enumerate() {
            let mine: Vec<&&ListRow> = shown.iter().filter(|r| r.group == gi).collect();
            if mine.is_empty() && !g.always {
                continue;
            }
            if groups.len() > 1 {
                let text = if g.always { g.label.to_string() } else { format!("{} \u{00b7} {}", g.label, mine.len()) };
                if group_heading(ui, text, g) {
                    if let Some(first) = g.first {
                        out = Some((first, ListPick::Close(CloseWhich::Kind)));
                    }
                }
            }
            for r in mine {
                let chosen = keyed && n == sel;
                // Marked: the row chosen by keys, else the tab shown.
                let marked = if keyed { chosen } else { r.tab == active };
                if let Some(p) = list_row(ui, id, r, marked, chosen && keys.moved, n_tabs, hint, menu) {
                    out = Some((r.tab, p));
                }
                n += 1;
            }
            if g.always {
                if let Some(extra) = extra.as_mut() {
                    let at = sel.checked_sub(n).filter(|_| keyed);
                    n += extra(ui, &query, at, keys.moved, keys.enter);
                }
            }
            ui.add_space(4.0);
        }
    });
    st.list_sel = sel.min(n.saturating_sub(1));
    out
}

fn group_heading(ui: &mut Ui, text: String, g: &ListGroup) -> bool {
    ui.horizontal(|ui| {
        ui.label(RichText::new(text).size(11.5).color(theme::text_faint()));
        if g.open == 0 {
            return false;
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let s = if g.open == 1 { "" } else { "s" };
            icons::button(ui, Icon::Cross, &format!("close the {} {} tab{s} (a search does not narrow this; unsaved changes are asked about)", g.open, g.what)).clicked()
        })
        .inner
    })
    .inner
}

#[allow(clippy::too_many_arguments)]
fn list_row(ui: &mut Ui, id: Id, r: &ListRow, marked: bool, reveal: bool, n_tabs: usize, hint: &str, menu: &mut dyn FnMut(&mut Ui, usize, MenuAt) -> bool) -> Option<ListPick> {
    let mut out = None;
    let (row, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    if reveal {
        ui.scroll_to_rect(row, None);
    }
    let cr = egui::Rect::from_center_size(pos2(row.right() - 12.0, row.center().y), vec2(18.0, 18.0));
    let cresp = ui.interact(cr, id.with(("close", r.tab)), if r.closable { Sense::click() } else { Sense::hover() });
    if r.closable {
        icons::note("close this tab", cr.intersect(ui.clip_rect()));
    }
    if marked {
        ui.painter().rect_filled(row, CornerRadius::same(4), theme::tint(theme::accent(), 40));
    } else if resp.hovered() || cresp.hovered() {
        ui.painter().rect_filled(row, CornerRadius::same(4), theme::bg_hover());
    }
    paint_mark(ui.painter(), pos2(row.left() + 10.0, row.center().y), r.mark, marked);
    // What is on its right, the title gets the rest.
    let rw = text_width(ui.painter(), &r.right, FontId::proportional(11.0));
    let rx = cr.left() - 6.0;
    ui.painter().text(pos2(rx, row.center().y), Align2::RIGHT_CENTER, &r.right, FontId::proportional(11.0), theme::text_faint());
    let x = row.left() + if matches!(r.mark, Mark::None) { 8.0 } else { 22.0 };
    text_fit(ui.painter(), pos2(x, row.center().y), &r.title, FontId::proportional(FONT), if marked { theme::text() } else { theme::text_dim() }, (rx - rw - 10.0 - x).max(0.0));
    if r.closable && (resp.hovered() || cresp.hovered() || marked) {
        if cresp.hovered() {
            ui.painter().rect_filled(cr, CornerRadius::same(4), theme::bg_hover());
        }
        icons::paint(ui.painter(), cr.shrink(4.5), Icon::Cross, if cresp.hovered() { theme::text() } else { theme::text_faint() });
    }
    if r.closable && (cresp.clicked() || resp.middle_clicked()) {
        out = Some(ListPick::Close(CloseWhich::This));
    } else if resp.clicked() {
        out = Some(ListPick::Switch);
    }
    if r.closable {
        cresp.on_hover_text("close this tab");
    }
    let tip = if r.tip.is_empty() { r.title.clone() } else { r.tip.clone() };
    let resp = resp.on_hover_text(format!("{tip}\n{hint}"));
    if r.closable {
        resp.context_menu(|ui| {
            if let Some(w) = tab_menu(ui, r.tab, n_tabs, true, menu) {
                out = Some(ListPick::Close(w));
            }
        });
    }
    out
}

/// The line where a dragged tab would go, before tab `to` (len: the end).
fn drop_line(ui: &Ui, rects: &[egui::Rect], to: usize) {
    let x = if to < rects.len() { rects[to].left() - 1.0 } else { rects.last().map(|r| r.right() + 1.0).unwrap_or(0.0) };
    let y = rects.first().map(|r| r.y_range()).unwrap_or(egui::Rangef::new(0.0, TAB_H));
    ui.painter().vline(x, y, Stroke::new(3.0_f32, theme::accent()));
    ui.painter().circle_filled(pos2(x, y.min + 2.0), 3.5, theme::accent());
    ui.painter().circle_filled(pos2(x, y.max - 2.0), 3.5, theme::accent());
}

/// Where a dragged tab lands: the index of the tab it goes before (len: the end).
pub(crate) fn tab_drop_index(rects: &[egui::Rect], x: f32) -> usize {
    rects.iter().position(|r| r.is_positive() && x < r.center().x).unwrap_or(rects.len())
}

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
/// they fit or not.
pub(in crate::ui_panels) fn tab_count_label(n: usize) -> String {
    format!("{n} {} \u{25be}", if n == 1 { "tab" } else { "tabs" })
}

/// A tab at its narrowest (when there are more than fit).
pub(in crate::ui_panels) const TAB_MIN_W: f32 = 90.0;

/// A mouse wheel's notch, in points of scroll (egui gives a line 40): one
/// tab along the tab strip.
pub(in crate::ui_panels) const TAB_WHEEL_NOTCH: f32 = 40.0;

/// How far above or below the tabs (in points) a dragged tab comes off the
/// bar, and how near it must come back to be on it again.
pub(in crate::ui_panels) const TAB_TEAR_OFF: f32 = 40.0;
pub(in crate::ui_panels) const TAB_REATTACH: f32 = 16.0;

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
    fn wide_tabs_give_up_room_first() {
        // (Each tab has 2 between it and the next.)
        assert_eq!(super::share(&[50.0, 100.0], 160.0), f32::INFINITY, "all fit");
        assert_eq!(super::share(&[50.0, 200.0, 300.0], 306.0), 125.0, "the narrow one keeps its 50");
        assert_eq!(super::share(&[200.0, 200.0], 104.0), 50.0, "the same share");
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
