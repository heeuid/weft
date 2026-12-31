//! One terminal pane: what of its text is in view, its keys and mouse, the
//! grid with what weft draws over it, its header and menu. What a frame
//! works out for all of them is a `PaneView`; each step is a function.

mod draw;
mod input;
mod menu;

use super::*;

/// A pane as this frame has it.
struct PaneView {
    id: usize,
    term_id: Id,
    /// Under the header; and the text's own place in it.
    body: Rect,
    inner: Rect,
    /// The notice of a program that ended.
    banner: Rect,
    font: FontId,
    /// A cell.
    cw: f32,
    ch: f32,
    cols: usize,
    rows: usize,
    /// How much higher the text is drawn, for the notice.
    lift: f32,
    /// Every row there is (none for a full screen program), the first one
    /// in view, and those in view.
    all: Vec<VRow>,
    top: usize,
    window: Vec<VRow>,
    active: bool,
    /// Beside others in its tab.
    multi: bool,
    /// It has the keyboard.
    focused: bool,
    mods: Modifiers,
    /// The pointer, over the text.
    hover: Option<egui::Pos2>,
    host: String,
    home: Option<String>,
}

impl PaneView {
    /// How far the gutter is wide, and the header high.
    const GUTTER: f32 = 14.0;
    const HEADER: f32 = 24.0;

    fn row_y(&self, i: usize) -> f32 {
        self.inner.top() - self.lift + i as f32 * self.ch
    }

    /// The line and column at a place.
    fn hit(&self, t: &Term, pos: egui::Pos2) -> Option<(u64, usize)> {
        let i = ((pos.y - self.inner.top() + self.lift) / self.ch).floor().clamp(0.0, (self.window.len().max(1) - 1) as f32) as usize;
        let col = ((pos.x - self.inner.left()) / self.cw).floor().clamp(0.0, (self.cols - 1) as f32) as usize;
        self.window.get(i).and_then(|v| v.abs(t)).map(|a| (a, col))
    }

    /// Which row in view a line is.
    fn index_of(&self, t: &Term, abs: u64) -> Option<usize> {
        self.window.iter().position(|v| v.abs(t) == Some(abs))
    }
}

impl App {
    pub(super) fn ui_pane(&mut self, ui: &mut Ui, id: usize, rect: Rect, active: bool, multi: bool) {
        let font = theme::term_font(self.model.settings.font_size);
        let (cw, ch) = ui.fonts(|f| (theme::cell_width(f, &font), f.row_height(&font).ceil()));
        // A title bar on every pane, one alone too: what runs there (its
        // host, folder, program) said above it, as with a split.
        let body = Rect::from_min_max(pos2(rect.left(), rect.top() + PaneView::HEADER), rect.max);
        let inner = Rect::from_min_max(pos2(body.left() + PaneView::GUTTER, body.top() + 4.0), pos2(body.right() - 8.0, body.bottom() - 4.0));
        let cols = ((inner.width() / cw).floor() as usize).max(10);
        let rows = ((inner.height() / ch).floor() as usize).max(2);
        let term_id = Id::new(("pane", id));
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, CornerRadius::ZERO, theme::bg_term());
        let mut acts: Vec<Action> = Vec::new();

        self.fit_pane(ui, id, cols, rows);
        let (all, top, window) = self.pane_rows(id, rows);
        let banner = Rect::from_min_size(pos2(inner.left(), inner.bottom() - ch - 10.0), vec2(inner.width(), ch + 8.0));
        let lift = if self.model.panes[&id].exited { text_lift(&self.model.panes[&id].term, &window, inner.top(), banner.top(), ch) } else { 0.0 };

        let resp = ui.interact(body, term_id, Sense::click_and_drag());
        if resp.clicked() || resp.drag_started() || resp.secondary_clicked() {
            resp.request_focus();
            if !active {
                acts.push(Action::Focus(id));
            }
        }
        if active && self.win.focus_term && self.model.panes[&id].composer.is_none() && self.model.panes[&id].search.as_ref().map(|s| !s.focus).unwrap_or(true) {
            resp.request_focus();
            self.win.focus_term = false;
        }
        let focused = ui.memory(|m| m.has_focus(term_id));
        if focused {
            ui.memory_mut(|m| {
                m.set_focus_lock_filter(term_id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true })
            });
        }
        let host = self.model.panes[&id].host.clone();
        let home = self.model.conns.get(&host).and_then(|c| c.home());
        let mods = ui.input(|i| i.modifiers);
        let hover = ui.input(|i| i.pointer.hover_pos()).filter(|p| inner.contains(*p) && resp.hovered());
        let v = PaneView { id, term_id, body, inner, banner, font, cw, ch, cols, rows, lift, all, top, window, active, multi, focused, mods, hover, host, home };

        self.pane_input(ui, &v, &resp, &mut acts);
        let drawn = self.draw_pane(ui, &painter, &v, &mut acts);
        self.pane_header(ui, &painter, &v, rect, &mut acts);
        draw::bell(ui, &painter, &v, &self.model.panes[&id]);
        self.pane_menu(ui, &v, &resp, &mut acts);
        self.pane_drawn(ui, &v, &drawn);

        // What is used over the text: widgets, composer, search.
        self.pane_widgets(ui, &v, drawn.widgets, &mut acts);
        self.ui_composer(ui, id, inner, drawn.cursor, ch, &v.font, &mut acts);
        self.ui_search(ui, id, inner, &v.all, rows);
        self.win.actions.extend(acts);
    }

    /// The terminal made as big as its pane.
    fn fit_pane(&mut self, ui: &Ui, id: usize, cols: usize, rows: usize) {
        // Apply a new size only once it has been stable for a moment: while a
        // splitter is dragged, every intermediate width would reflow the
        // buffer and send the shell a SIGWINCH (each redraws the prompt).
        let p = self.model.panes.get_mut(&id).unwrap();
        let want = (cols, rows);
        if (p.term.cols, p.term.rows) != want {
            let settle = Duration::from_millis(120);
            let ready = match p.pending_size {
                _ if !p.sized => true,
                Some((s, at)) if s == want => at.elapsed() >= settle,
                _ => {
                    p.pending_size = Some((want, std::time::Instant::now()));
                    false
                }
            };
            if ready {
                p.pending_size = None;
                p.sized = true;
                // (A pty on Windows is ConPTY's: it paints its screen again.)
                p.term.conpty = cfg!(windows) && p.pty.as_ref().is_some_and(|t| !t.is_held());
                p.term.resize(cols, rows);
                if let Some(pty) = p.pty.as_ref() {
                    pty.resize(cols as u16, rows as u16);
                }
                p.sel = None;
                if let Some((base, new_abs)) = p.term.take_line_remap() {
                    for w in p.widgets.iter_mut() {
                        if let Some(&n) = w.anchor.checked_sub(base).and_then(|i| new_abs.get(i as usize)) {
                            w.anchor = n;
                        }
                    }
                }
            } else {
                ui.ctx().request_repaint_after(settle);
            }
        } else {
            p.pending_size = None;
            p.sized = true;
        }
    }

    /// The rows there are, the first one in view, and those in view.
    fn pane_rows(&mut self, id: usize, rows: usize) -> (Vec<VRow>, usize, Vec<VRow>) {
        let t = &self.model.panes[&id].term;
        if t.alt_active {
            let w: Vec<VRow> = (0..t.rows).map(VRow::Screen).collect();
            (Vec::new(), 0, w)
        } else {
            let all = visual_rows(t);
            // A size not taken yet (it is once it has held a moment)
            // with fewer rows than the terminal has: shown as the
            // terminal will be, its blank rows below the cursor left
            // out first. Fitted from its bottom, the first rows went out
            // of sight, and stayed so where the height moved every frame
            // (issue #4).
            // (Never the row copy mode's cursor is on: it stays in sight,
            // and its scroll below counts on it.)
            let copy_row = self.model.panes[&id].copy.map(|c| c.cur.0);
            let spare = if t.rows > rows {
                let cursor = t.cursor_abs();
                let blank_below = all
                    .iter()
                    .rev()
                    .take_while(|v| v.abs(t).is_some_and(|a| a > cursor && copy_row.is_none_or(|c| a > c) && t.line(a).is_some_and(|r| r.is_blank())))
                    .count();
                blank_below.min(t.rows - rows)
            } else {
                0
            };
            let n = all.len() - spare;
            let p = self.model.panes.get_mut(&id).unwrap();
            p.scroll = p.scroll.min(n.saturating_sub(rows));
            // Copy mode: scroll so its cursor stays on screen.
            if let Some(cm) = p.copy {
                if let Some(idx) = all.iter().position(|v| matches!(v, VRow::Line(a) if *a == cm.cur.0)) {
                    let bottom = n - p.scroll;
                    if idx < bottom.saturating_sub(rows) {
                        p.scroll = n - (idx + rows).min(n);
                    } else if idx >= bottom {
                        p.scroll = n.saturating_sub(idx + 1);
                    }
                }
            }
            let bottom = n - p.scroll;
            let top = bottom.saturating_sub(rows);
            let w = all[top..bottom].to_vec();
            (all, top, w)
        }
    }

    /// What was drawn, kept for the next frame, the status bar and the IME.
    fn pane_drawn(&mut self, ui: &Ui, v: &PaneView, drawn: &draw::Drawn) {
        let &PaneView { id, inner, cw, ch, focused, .. } = v;
        let pm = self.model.panes.get_mut(&id).unwrap();
        pm.running_hidden = match pm.term.blocks.last() {
            Some(b) if !pm.term.alt_active && !drawn.running_shown && b.state() == BlockState::Running => Some(b.elapsed().map(fmt_dur).unwrap_or_default()),
            _ => None,
        };
        pm.cursor_drawn = drawn.cursor_shown;
        pm.text_top = inner.top();
        if let Some(tr) = pm.trace.as_mut() {
            let cell = drawn.cursor_shown.map(|r| (((r.top() - inner.top()) / ch).round().max(0.0) as usize, ((r.left() - inner.left()) / cw).round().max(0.0) as usize));
            tr.cursor(cell, drawn.cursor_held);
        }
        // IME position. Every focused frame must report one: a frame without it
        // makes egui disable the IME, and Windows then commits the syllable being
        // composed ("돼" typed as "ㄷ" + "ㅙ"). While composing, the position stays
        // put even if the app redraws and moves the cursor around.
        if focused {
            let fallback = Rect::from_min_size(inner.min, vec2(cw, ch));
            let r = ime_anchor(!pm.preedit.is_empty(), pm.ime_rect, drawn.cursor, fallback);
            pm.ime_rect = Some(r);
            ui.ctx().output_mut(|o| o.ime = Some(egui::output::IMEOutput { rect: r, cursor_rect: r }));
        }
    }

    fn pane_widgets(&mut self, ui: &mut Ui, v: &PaneView, slots: Vec<(usize, Rect)>, acts: &mut Vec<Action>) {
        let &PaneView { id, inner, cw, ch, .. } = v;
        for (wi, r) in slots {
            let clip = r.intersect(inner.expand2(vec2(2.0, 0.0)));
            if clip.height() <= 0.0 {
                continue;
            }
            let at_prompt = self.model.panes[&id].term.at_prompt();
            let p = self.model.panes.get_mut(&id).unwrap();
            let w = &mut p.widgets[wi];
            let mut child = ui.new_child(UiBuilder::new().max_rect(r).id_salt(("widget", id, wi)));
            child.set_clip_rect(clip);
            crate::widgets::ui_widget(&mut child, w, r, cw, ch, &v.font, id, &v.host, at_prompt, acts);
        }
    }
}

/// The program has ended: its notice takes the bottom of the pane,
/// and the text is drawn that much higher, its last line just above
/// the notice (the notice covered it). Only as far as the text
/// reaches down there.
///
/// As far as the text reaches: its last line that is not blank, or
/// the cursor's (it counted the blank rows below, so three lines at
/// the top were raised too); and by whole rows (the top one was left
/// cut in two, under the tab bar).
fn text_lift(t: &Term, window: &[VRow], text_top: f32, notice_top: f32, ch: f32) -> f32 {
    let cursor = t.cursor_abs();
    let reach = window.iter().rposition(|v| match v {
        VRow::Fold(..) => true,
        _ => v.abs(t).is_some_and(|a| a == cursor || t.line(a).is_some_and(|r| !r.is_blank())),
    });
    let over = reach.map(|i| text_top + (i + 1) as f32 * ch - (notice_top - 2.0)).unwrap_or(0.0);
    if over > 0.0 {
        (over / ch).ceil() * ch
    } else {
        0.0
    }
}
