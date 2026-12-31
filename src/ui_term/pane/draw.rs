//! What a pane shows: its text, and what weft draws over and beside it.

use super::*;
use crate::term::Block;

/// What `draw_pane` drew, for what comes after.
pub(super) struct Drawn {
    /// The cursor's cell, if its line is in view; where one was drawn; that
    /// one held for a program that hid it a moment ago.
    pub cursor: Option<Rect>,
    pub cursor_shown: Option<Rect>,
    pub cursor_held: bool,
    /// The running command's badge was drawn (else its time goes to the
    /// status bar).
    pub running_shown: bool,
    /// Where the inline widgets go.
    pub widgets: Vec<(usize, Rect)>,
}

impl App {
    /// The grid and what is over it (read-only).
    pub(super) fn draw_pane(&self, ui: &mut Ui, whole: &Painter, v: &PaneView, acts: &mut Vec<Action>) -> Drawn {
        // (Raised, the text stays inside the terminal: its top line is cut
        // off rather than drawn over the pane's header.)
        let painter = &if v.lift > 0.0 { whole.with_clip_rect(whole.clip_rect().intersect(v.inner.expand2(vec2(2.0, 0.0)))) } else { whole.clone() };
        let p = &self.model.panes[&v.id];
        text(ui, painter, v, &p.term, acts);
        marks(painter, v, p);
        link(ui, painter, v, p);
        let running_shown = blocks(ui, painter, v, &p.term, acts);
        let widgets = widget_slots(v, p);
        let mut drawn = cursor(ui, painter, v, p, self.model.settings.cursor_style);
        (drawn.running_shown, drawn.widgets) = (running_shown, widgets);
        scroll_mark(painter, v, p);
        if p.exited {
            ended(whole, v, p);
        }
        drawn
    }

    /// Its title: moves the pane, zooms and closes it (alone: the title
    /// only, no line, nothing to move, zoom or close it from).
    pub(super) fn pane_header(&mut self, ui: &mut Ui, painter: &Painter, v: &PaneView, rect: Rect, acts: &mut Vec<Action>) {
        let &PaneView { id, active, multi, .. } = v;
        let p = &self.model.panes[&id];
        let t = &p.term;
        let hr = Rect::from_min_max(rect.min, pos2(rect.right(), rect.top() + PaneView::HEADER));
        let title = if t.title.is_empty() { p.title() } else { format!("{} — {}", p.title(), t.title) };
        if !multi {
            // A click on it gives the pane the keyboard, as one below it does.
            if ui.interact(hr, Id::new(("pane-title", id)), Sense::click()).clicked() {
                acts.push(Action::Focus(id));
            }
            painter.rect_filled(hr, CornerRadius::ZERO, theme::bg_base());
            icons::paint(painter, Rect::from_min_size(hr.min + vec2(8.0, 5.0), vec2(14.0, 14.0)), Icon::Terminal, theme::text_faint());
            let clip = hr.shrink2(vec2(6.0, 0.0));
            crate::widgets::text_fit(&painter.with_clip_rect(clip), pos2(hr.left() + 28.0, hr.center().y), &title, FontId::proportional(12.0), theme::text_dim(), clip.right() - hr.left() - 34.0);
        }
        if multi {
            painter.rect_filled(hr, CornerRadius::ZERO, theme::bg_base());
            if active {
                painter.hline(hr.x_range(), hr.bottom() - 1.0, Stroke::new(2.0_f32, theme::accent()));
            }
            icons::paint(painter, Rect::from_min_size(hr.min + vec2(8.0, 5.0), vec2(14.0, 14.0)), Icon::Terminal, if active { theme::accent() } else { theme::text_faint() });
            // [zoom]   gap   [close]: window-style icons, and close turns red on
            // hover, so restoring a zoomed pane is never confused with closing it.
            let bx = hr.right() - 26.0;
            let zx = bx - 34.0;
            let title_clip = Rect::from_min_max(hr.min, pos2(zx - 6.0, hr.bottom()));
            // The header moves the pane: drag it onto another pane of the tab.
            let grab = ui.interact(title_clip, Id::new(("pane-grab", id)), Sense::click_and_drag());
            if grab.hovered() && self.win.pane_drag.is_none() {
                ui.ctx().set_cursor_icon(CursorIcon::Grab);
            }
            if grab.drag_started() {
                self.win.pane_drag = Some(id);
            }
            if grab.clicked() && !active {
                acts.push(Action::Focus(id));
            }
            grab.on_hover_text("drag onto another pane to move it there (the middle swaps the two)");
            crate::widgets::text_fit(&painter.with_clip_rect(title_clip), pos2(hr.left() + 28.0, hr.center().y), &title, FontId::proportional(12.0), if active { theme::text() } else { theme::text_dim() }, title_clip.right() - hr.left() - 34.0);
            if icons::overlay_button_styled(ui, Rect::from_min_size(pos2(bx, hr.top() + 2.0), vec2(20.0, 20.0)), Id::new(("close", id)), Icon::Cross, "close pane (Ctrl+Shift+W)", true).clicked() {
                acts.push(Action::ClosePane(id));
            }
            let zoomed = self.win.tabs.get(self.win.active_tab).map(|t| t.zoomed).unwrap_or(false);
            let (zi, ztip) = if zoomed { (Icon::Restore, "restore split layout (Ctrl+Shift+Z)") } else { (Icon::Maximize, "zoom this pane (Ctrl+Shift+Z)") };
            if icons::overlay_button(ui, Rect::from_min_size(pos2(zx, hr.top() + 2.0), vec2(20.0, 20.0)), Id::new(("zoom", id)), zi, ztip).clicked() {
                acts.push(Action::Focus(id));
                acts.push(Action::ToggleZoom);
            }
        }
    }
}

fn text(ui: &Ui, painter: &Painter, v: &PaneView, t: &Term, acts: &mut Vec<Action>) {
    let &PaneView { id, inner, cw, ch, cols, ref font, ref window, .. } = v;
    for (i, vr) in window.iter().enumerate() {
        let y = v.row_y(i);
        match *vr {
            VRow::Line(abs) => {
                if let Some(row) = t.line(abs) {
                    paint_row(painter, row, inner.left(), y, cw, ch, font, cols);
                }
            }
            VRow::Screen(sy) => {
                if let Some(row) = t.screen.get(sy) {
                    paint_row(painter, row, inner.left(), y, cw, ch, font, cols);
                }
            }
            VRow::Fold(bid, count, _) => {
                let r = Rect::from_min_size(pos2(inner.left(), y + 1.0), vec2(inner.width().min(46.0 * cw), ch - 2.0));
                let fr = ui.interact(r, Id::new(("fold", id, bid)), Sense::click());
                let bg = if fr.hovered() { theme::bg_hover() } else { theme::bg_raised() };
                painter.rect_filled(r, CornerRadius::same(4), bg);
                icons::paint(painter, Rect::from_min_size(r.min + vec2(4.0, 1.0), vec2(ch - 4.0, ch - 4.0)), Icon::Unfold, theme::text_dim());
                painter.text(
                    pos2(r.left() + ch + 4.0, y + ch / 2.0),
                    Align2::LEFT_CENTER,
                    format!("{count} lines folded — click to expand"),
                    FontId::proportional(12.0),
                    theme::text_dim(),
                );
                if fr.clicked() {
                    acts.push(Action::ToggleFold(id, bid));
                }
            }
        }
    }
}

/// Search hits, the selection, copy mode's frame and cursor.
fn marks(painter: &Painter, v: &PaneView, p: &Pane) {
    let &PaneView { body, inner, cw, ch, cols, ref window, .. } = v;
    let t = &p.term;
    if let Some(s) = p.search.as_ref() {
        for (k, &(abs, c0, c1)) in s.hits.iter().enumerate() {
            if let Some(i) = v.index_of(t, abs) {
                let r = Rect::from_min_size(pos2(inner.left() + c0 as f32 * cw, v.row_y(i)), vec2((c1 - c0) as f32 * cw, ch));
                let col = if k == s.cur { theme::tint(theme::warn(), 150) } else { theme::search_hit() };
                painter.rect_filled(r, CornerRadius::same(2), col);
            }
        }
    }
    if let Some(sel) = p.sel {
        for (i, vr) in window.iter().enumerate() {
            let Some(abs) = vr.abs(t) else { continue };
            let Some((c0, c1)) = sel_cols(t, sel, abs, cols) else { continue };
            let r = Rect::from_min_size(pos2(inner.left() + c0 as f32 * cw, v.row_y(i)), vec2((c1.saturating_sub(c0)) as f32 * cw, ch));
            painter.rect_filled(r, CornerRadius::ZERO, theme::selection());
        }
    }
    if let Some(cm) = p.copy {
        // The pane framed while in copy mode: on its edge, in the margin
        // round the text, so seen without covering any.
        painter.rect_stroke(body.shrink(1.0), CornerRadius::same(3), Stroke::new(2.0_f32, theme::accent()), StrokeKind::Inside);
        if let Some(i) = v.index_of(t, cm.cur.0) {
            let r = Rect::from_min_size(pos2(inner.left() + cm.cur.1 as f32 * cw, v.row_y(i)), vec2(cw, ch));
            painter.rect_filled(r, CornerRadius::ZERO, theme::tint(theme::accent(), 90));
            painter.rect_stroke(r, CornerRadius::ZERO, Stroke::new(1.5_f32, theme::accent()), StrokeKind::Inside);
        }
    }
}

/// Ctrl-hover: underline clickable paths/URLs.
fn link(ui: &Ui, painter: &Painter, v: &PaneView, p: &Pane) {
    let &PaneView { inner, cw, ch, mods, hover, .. } = v;
    let t = &p.term;
    if mods.ctrl && !t.alt_active {
        if let Some(pos) = hover {
            if let Some((abs, col)) = v.hit(t, pos) {
                if let Some((tok, s, e)) = t.token_at(abs, col) {
                    let cwd = t.cwd.as_deref().or(p.initial_cwd.as_deref());
                    if classify_token(&tok, cwd, v.home.as_deref()).is_some() {
                        if let Some(i) = v.index_of(t, abs) {
                            let y = v.row_y(i) + ch - 1.5;
                            painter.hline(inner.left() + s as f32 * cw..=inner.left() + e as f32 * cw, y, Stroke::new(1.5_f32, theme::accent()));
                            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
                        }
                    }
                }
            }
        }
    }
}

/// The lines in view: the first and the last.
fn lines_in_view(v: &PaneView, t: &Term) -> (u64, u64) {
    let abs = |v: &VRow| v.abs(t);
    (v.window.iter().find_map(abs).unwrap_or(0), v.window.iter().rev().find_map(abs).unwrap_or(0))
}

/// Block chrome: gutter bars, status badges, hover toolbars. Whether the
/// running command's badge was drawn.
fn blocks(ui: &mut Ui, painter: &Painter, v: &PaneView, t: &Term, acts: &mut Vec<Action>) -> bool {
    let &PaneView { id, body, inner, cw, ch, hover, ref window, .. } = v;
    if t.alt_active || window.is_empty() {
        return false;
    }
    let mut running_shown = false;
    let (first_abs, last_abs) = lines_in_view(v, t);
    for b in &t.blocks {
        let end = b.end_line.unwrap_or(t.cursor_abs() + 1);
        if end <= first_abs || b.prompt_line > last_abs {
            continue;
        }
        let idxs: Vec<usize> = window
            .iter()
            .enumerate()
            .filter(|(_, v)| match **v {
                VRow::Line(a) => a >= b.prompt_line && a < end,
                VRow::Fold(bid, ..) => bid == b.id,
                VRow::Screen(_) => false,
            })
            .map(|(i, _)| i)
            .collect();
        let (Some(&i0), Some(&i1)) = (idxs.first(), idxs.last()) else { continue };
        let y0 = v.row_y(i0);
        let y1 = v.row_y(i1) + ch;
        let state = b.state();
        let color = match state {
            BlockState::Prompt => None,
            BlockState::Running => Some(theme::accent()),
            BlockState::Done => Some(match b.exit {
                Some(0) => theme::tint(theme::success(), 150),
                Some(_) => theme::error(),
                // Guessed (or the shell gives no code): neutral.
                None => theme::tint(theme::text_faint(), 150),
            }),
        };
        let gut = Rect::from_min_max(pos2(body.left() + 4.0, y0 + 1.0), pos2(body.left() + 7.0, y1 - 1.0));
        if let Some(c) = color {
            painter.rect_filled(gut, CornerRadius::same(2), c);
            // Clicking the bar selects the block's output.
            let gr = ui.interact(Rect::from_min_max(pos2(body.left(), y0), pos2(body.left() + PaneView::GUTTER, y1)), Id::new(("gutter", id, b.id)), Sense::click());
            if gr.hovered() {
                painter.rect_filled(gut.expand(1.0), CornerRadius::same(2), c);
                ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
            }
            if gr.clicked() {
                if let Some(o) = b.out_line {
                    acts.push(Action::Copy(t.block_output(b)));
                    let _ = o;
                }
            }
            gr.on_hover_text("click: copy this command's output");
        }
        let in_block = hover.map(|h| h.y >= y0 && h.y < y1).unwrap_or(false)
            || ui.input(|i| i.pointer.hover_pos()).map(|h| h.y >= y0 && h.y < y1 && h.x > inner.right() - 160.0 && body.contains(h)).unwrap_or(false);
        if in_block && state != BlockState::Prompt {
            painter.rect_filled(Rect::from_min_max(pos2(body.left() + PaneView::GUTTER - 4.0, y0), pos2(inner.right(), y1)), CornerRadius::same(3), theme::tint(theme::text(), 6));
        }
        // Badge / toolbar on the prompt line.
        let Some(ip) = v.index_of(t, b.prompt_line) else { continue };
        let yp = v.row_y(ip);
        // How far the row is written, in columns (a wide character
        // takes two, so not its count of characters): the badge goes
        // only where nothing is, never over what a program drew.
        let text_len = t.line(b.prompt_line).map(|r| r.used_cols()).unwrap_or(0) as f32 * cw;
        if in_block && state != BlockState::Prompt {
            block_tools(ui, v, t, b, yp, acts);
        } else if state != BlockState::Prompt {
            running_shown |= block_badge(ui, painter, v, b, yp, text_len) && state == BlockState::Running;
        }
    }
    running_shown
}

/// What can be done with a block, on its prompt line while it is hovered.
fn block_tools(ui: &mut Ui, v: &PaneView, t: &Term, b: &Block, yp: f32, acts: &mut Vec<Action>) {
    let &PaneView { id, inner, ch, .. } = v;
    let bs = ch.max(18.0);
    // A block whose command's text is not known (ksh, dash:
    // no start marks) has no copy, rerun or edit of it: a
    // rerun sent an empty line.
    let known = !b.command.trim().is_empty();
    let tools: Vec<(usize, Icon, &str)> = [
        (0, Icon::Copy, "copy command"),
        (1, Icon::File, "copy output"),
        (2, Icon::Rerun, "run again"),
        (3, Icon::Terminal, "edit in composer"),
        (4, if b.folded { Icon::Unfold } else { Icon::Fold }, if b.folded { "unfold output" } else { "fold output" }),
        (5, Icon::Open, "open output in editor"),
    ]
    .into_iter()
    .filter(|(k, _, _)| known || ![0, 2, 3].contains(k))
    .collect();
    let mut x = inner.right() - tools.len() as f32 * (bs + 2.0);
    for (k, icon, tip) in tools {
        let r = Rect::from_min_size(pos2(x, yp + (ch - bs) / 2.0), vec2(bs, bs));
        x += bs + 2.0;
        if icons::overlay_button(ui, r, Id::new(("tool", id, b.id, k)), icon, tip).clicked() {
            match k {
                0 => acts.push(Action::Copy(b.command.clone())),
                1 => acts.push(Action::Copy(t.block_output(b))),
                2 => acts.push(Action::Run(id, b.command.clone())),
                3 => acts.push(Action::ComposerOpen(id, b.command.clone())),
                4 => acts.push(Action::ToggleFold(id, b.id)),
                _ => acts.push(Action::OpenScratch(format!("output: {}", b.command), t.block_output(b))),
            }
        }
    }
}

/// How a block ended and how long it took, on its prompt line where that
/// has room (`text_len`: how far it is written). Whether it was drawn.
fn block_badge(ui: &Ui, painter: &Painter, v: &PaneView, b: &Block, yp: f32, text_len: f32) -> bool {
    let &PaneView { inner, ch, .. } = v;
    let state = b.state();
    let dur = b.elapsed().map(fmt_dur).unwrap_or_default();
    let (icon, col, label) = match (state, b.exit) {
        (BlockState::Running, _) => (Icon::Dot, theme::accent(), dur),
        (_, Some(0)) => (Icon::Check, theme::success(), dur),
        (_, Some(code)) => (Icon::Cross, theme::error(), format!("exit {code} · {dur}")),
        _ => (Icon::Dot, theme::text_faint(), dur),
    };
    let f = FontId::proportional(11.5);
    let g = painter.layout_no_wrap(label, f, col);
    let w = g.size().x + ch + 8.0;
    let r = Rect::from_min_size(pos2(inner.right() - w, yp + 2.0), vec2(w, ch - 4.0));
    let room = inner.left() + text_len + 12.0 < r.left();
    if room {
        painter.rect_filled(r, CornerRadius::same(4), theme::tint(col, 22));
        let ir = Rect::from_min_size(pos2(r.left() + 3.0, r.top() + (r.height() - ch + 6.0) / 2.0), vec2(ch - 6.0, ch - 6.0));
        let ic = if state == BlockState::Running {
            let phase = (ui.input(|i| i.time) * 3.0).sin() as f32 * 0.5 + 0.5;
            theme::tint(col, (120.0 + 135.0 * phase) as u8)
        } else {
            col
        };
        icons::paint(painter, ir, icon, ic);
        painter.galley(pos2(r.left() + ch - 1.0, r.center().y - g.size().y / 2.0), g, col);
    }
    room
}

/// Where the inline widgets in view go.
fn widget_slots(v: &PaneView, p: &Pane) -> Vec<(usize, Rect)> {
    let &PaneView { inner, ch, ref window, .. } = v;
    let t = &p.term;
    let mut widget_slots = Vec::new();
    if t.alt_active || window.is_empty() {
        return widget_slots;
    }
    let (first_abs, last_abs) = lines_in_view(v, t);
    for (wi, w) in p.widgets.iter().enumerate() {
        // Cover `rows` logical lines: soft-wrapped continuations count too.
        let mut span = 0u64;
        let mut logical = 0usize;
        while logical < w.rows && span < 4000 {
            let wrapped = t.line(w.anchor + span).map(|r| r.wrapped).unwrap_or(false);
            span += 1;
            if !wrapped {
                logical += 1;
            }
        }
        let wend = w.anchor + span;
        if wend <= first_abs || w.anchor > last_abs {
            continue;
        }
        let folded = window.iter().any(|v| matches!(v, VRow::Fold(_, n, s) if *s < wend && s + n > w.anchor));
        if folded {
            continue;
        }
        let y = match v.index_of(t, w.anchor) {
            Some(i) => v.row_y(i),
            None => v.row_y(0) - (first_abs - w.anchor) as f32 * ch,
        };
        widget_slots.push((wi, Rect::from_min_size(pos2(inner.left() - 2.0, y), vec2(inner.width() + 2.0, span as f32 * ch))));
    }
    widget_slots
}

/// The cursor, and what the IME is composing at it.
fn cursor(ui: &Ui, painter: &Painter, v: &PaneView, p: &Pane, style: CursorStyle) -> Drawn {
    let &PaneView { inner, cw, ch, focused, ref font, .. } = v;
    let t = &p.term;
    // What is drawn as the cursor this frame (and the character under
    // it), where, and what to remember for the frames after.
    let mut cursor_now: Option<(Rect, Option<char>)> = None;
    let mut drawn: Option<Rect> = None;
    // Scrolled back, the cursor is drawn as long as its line is in view
    // (`ci` is None when it is not), moving with the text as in other
    // terminals. It used to go at the first line scrolled: near the
    // end a turn of the wheel switched it off and on.
    let show_cursor = t.cursor_visible;
    // Where a cell of the text is on screen now, if it is.
    let place = |alt: bool, line: u64, col: usize, wide: bool| -> Option<Rect> {
        let i = if alt { Some(line as usize) } else { v.index_of(t, line) }?;
        Some(Rect::from_min_size(pos2(inner.left() + col as f32 * cw, v.row_y(i)), vec2(if wide { 2.0 * cw } else { cw }, ch)))
    };
    // The cell at a line and column: wide (two cells), and the
    // character in it (drawn inverted by a block cursor).
    let cell_at = |alt: bool, line: u64, col: usize| {
        let row = if alt { t.screen.get(line as usize) } else { t.line(line) };
        let c = row.and_then(|r| r.cells.get(col));
        (c.is_some_and(|c| c.wide == WIDE_LEAD), c.map(|c| c.ch).filter(|c| *c != ' '))
    };
    let here_line = if t.alt_active { t.cy as u64 } else { t.cursor_abs() };
    let (here_wide, here_under) = cell_at(t.alt_active, here_line, t.cx);
    let cursor_rect = place(t.alt_active, here_line, t.cx, here_wide);
    // A program hides the cursor while it redraws and shows it again
    // when done (through Windows' pseudo console every update comes
    // that way). A frame drawn in between had no cursor: it flickered
    // at the rate the program redrew, a spinner's say. A hidden cursor
    // stays where it was shown for a moment (one still hidden after
    // that goes). Where is a line and column of the text: scrolled
    // since, it is found again and moves with the text (it was a place
    // on screen, dropped at every turn of the wheel, and not looked at
    // when the line the program was drawing on was out of view). The
    // moment is when the program hid it, taken as the output was read
    // (it was the last frame drawn with the cursor shown: on a busy PC
    // a show and the next hide could come between two frames, and the
    // hold had run out).
    let held = t.hidden_from.filter(|h| !show_cursor && h.alt == t.alt_active && h.at.elapsed() < CURSOR_HOLD);
    let was_held = held.is_some();
    if show_cursor {
        cursor_now = cursor_rect.map(|r| (r, here_under));
    } else if let Some(h) = held {
        let (wide, under) = cell_at(h.alt, h.line, h.col);
        cursor_now = place(h.alt, h.line, h.col, wide).map(|r| (r, under));
        ui.ctx().request_repaint_after(CURSOR_HOLD.saturating_sub(h.at.elapsed()) + Duration::from_millis(5));
    }
    {
        if let (Some((r, under)), true) = (cursor_now, p.composer.is_none()) {
            drawn = Some(r);
            if focused {
                match style {
                    // Thin bar / underline: the character stays fully visible.
                    CursorStyle::Bar => {
                        let bar = Rect::from_min_size(pos2(r.left(), r.top() + 1.0), vec2(2.0, ch - 2.0));
                        painter.rect_filled(bar, CornerRadius::same(1), theme::cursor());
                    }
                    CursorStyle::Underline => {
                        let line = Rect::from_min_size(pos2(r.left(), r.bottom() - 2.5), vec2(r.width(), 2.0));
                        painter.rect_filled(line, CornerRadius::ZERO, theme::cursor());
                    }
                    CursorStyle::Block => {
                        painter.rect_filled(r, CornerRadius::same(1), theme::cursor());
                        if let Some(c) = under {
                            let g = painter.layout_no_wrap(c.to_string(), font.clone(), theme::bg_term());
                            painter.galley(pos2(r.left() + (r.width() - g.size().x) / 2.0, r.top() + (ch - g.size().y) / 2.0), g, theme::bg_term());
                        }
                    }
                }
            } else {
                painter.rect_stroke(r.shrink(0.5), CornerRadius::same(1), Stroke::new(1.0_f32, theme::text_dim()), StrokeKind::Inside);
            }
        }
    }
    if let Some(r) = cursor_rect {
        if focused && !p.preedit.is_empty() {
            let g = painter.layout_no_wrap(p.preedit.clone(), font.clone(), theme::text());
            let pr = Rect::from_min_size(r.min, vec2(g.size().x.max(cw), ch));
            painter.rect_filled(pr, CornerRadius::ZERO, theme::bg_raised());
            painter.galley(pr.min, g, theme::text());
            painter.hline(pr.x_range(), pr.bottom() - 1.0, Stroke::new(1.0_f32, theme::accent()));
        }
    }
    Drawn { cursor: cursor_rect, cursor_shown: drawn, cursor_held: was_held, running_shown: false, widgets: Vec::new() }
}

/// Scroll position indicator.
fn scroll_mark(painter: &Painter, v: &PaneView, p: &Pane) {
    let &PaneView { body, inner, rows, top, ref all, .. } = v;
    let t = &p.term;
    if !t.alt_active && p.scroll > 0 && !all.is_empty() {
        let n = all.len() as f32;
        let h = (inner.height() * rows as f32 / n).max(16.0);
        let frac = top as f32 / (n - rows as f32).max(1.0);
        let y = inner.top() + (inner.height() - h) * frac;
        painter.rect_filled(Rect::from_min_size(pos2(body.right() - 5.0, y), vec2(3.0, h)), CornerRadius::same(2), theme::tint(theme::text_dim(), 120));
    }
}

/// Said of a program that has ended.
fn ended(painter: &Painter, v: &PaneView, p: &Pane) {
    let msg = match &p.spawn_error {
        _ if p.held => format!("{}: not opened yet (opening it may reset the board) — Enter: open · Ctrl+Shift+W: close", p.title()),
        Some(e) => format!("failed to start: {e} — Enter: retry · Ctrl+Shift+W: close"),
        None if p.serial_log.is_some() => format!("{}: disconnected (Ctrl+], or the device went away) — Enter: open again · Ctrl+Shift+W: close", p.title()),
        None => "process exited — Enter: restart · Ctrl+Shift+W: close".to_string(),
    };
    let r = v.banner;
    painter.rect_filled(r, CornerRadius::same(5), theme::tint(theme::warn(), 30));
    painter.text(pos2(r.left() + 10.0, r.center().y), Align2::LEFT_CENTER, msg, FontId::proportional(12.5), theme::warn());
}

pub(super) fn bell(ui: &Ui, painter: &Painter, v: &PaneView, p: &Pane) {
    if let Some(at) = p.bell_at {
        let a = 1.0 - at.elapsed().as_secs_f32() / 0.6;
        if a > 0.0 {
            painter.rect_stroke(v.body.shrink(1.0), CornerRadius::same(2), Stroke::new(2.0_f32, theme::tint(theme::warn(), (a * 200.0) as u8)), StrokeKind::Inside);
            ui.ctx().request_repaint();
        }
    }
}
