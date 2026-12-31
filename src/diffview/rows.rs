//! The rows of a diff in view: each kind drawn, text selected over them,
//! lines clicked, each hunk's buttons.

use super::view::Ask;
use super::*;
use egui::{Painter, Rect, Response};
use std::ops::Range;

const PICK_TIP: &str = "click: pick this line (Shift+click: a run) to stage it alone";

/// What the pointer holds in the view, from frame to frame; and what was
/// done with it in this one.
#[derive(Default)]
pub(super) struct Held {
    pub sel: Option<Sel>,
    pub dragging: bool,
    pub panning: bool,
    pub menu_at: Option<(usize, usize)>,
    /// Pressed (the view takes the keyboard).
    pub pressed: bool,
    /// A menu's Copy: the selection; or that row's line.
    pub menu_copy: bool,
    pub menu_line: Option<(usize, usize)>,
    /// A drag begun on a row.
    pub started: bool,
}

/// The rows in view, and how they are laid out.
pub(super) struct Rows<'a> {
    pub d: &'a DiffDoc,
    pub font: &'a FontId,
    pub ctx: egui::Context,
    pub acts: &'a [PartAct],
    pub hits: &'a [Hit],
    pub hit_cur: Option<usize>,
    /// Side by side.
    pub side: bool,
    /// Of two views of it, the one with the keyboard.
    pub mine: bool,
    pub sense: Sense,
    pub copy_label: &'a str,
    /// A character's width, a row's height, a line number's width, a row's.
    pub cw: f32,
    pub row_h: f32,
    pub num_w: f32,
    pub w: f32,
    pub x0: f32,
    pub top0: f32,
    pub first_row: usize,
}

/// One row being drawn.
struct RowAt<'a> {
    v: &'a Rows<'a>,
    p: &'a Painter,
    at: usize,
    rect: Rect,
    sel: Option<Sel>,
    shift: bool,
}

/// A changed line's colours: behind it, and behind what changed in it.
fn kind_colors(k: Kind) -> (Color32, Color32) {
    let of = |c: Color32| (theme::tint(c, 28), theme::tint(c, 95));
    match k {
        Kind::Removed => of(theme::ansi(1)),
        Kind::Added => of(theme::ansi(2)),
        Kind::Same => (Color32::TRANSPARENT, Color32::TRANSPARENT),
    }
}

impl Rows<'_> {
    pub fn show(&self, ui: &mut Ui, range: Range<usize>, in_view: bool, busy: bool, held: &mut Held, ask: &mut Ask) {
        if self.mine {
            self.drag(ui, held);
        }
        if in_view {
            self.keys(ui);
        }
        let shift = ui.input(|i| i.modifiers.shift);
        // The hunks' rows in sight: their buttons put on after the rows.
        let mut hunks: Vec<(Rect, usize, usize)> = Vec::new();
        for (at, row) in range.clone().zip(&self.d.rows[range]) {
            let (rect, resp) = ui.allocate_exact_size(vec2(self.w, self.row_h), self.sense);
            self.touched(row, &resp, held);
            let r = RowAt { v: self, p: ui.painter(), at, rect, sel: held.sel, shift };
            match *row {
                Row::File(fi) => r.file(resp, fi, ask),
                Row::Note(fi, ni) => r.note(fi, ni),
                Row::Hunk(fi, hi) => {
                    r.hunk(fi, hi);
                    if !self.acts.is_empty() && gitdiff::partial_ok(&self.d.files[fi]) {
                        hunks.push((rect, fi, hi));
                    }
                }
                Row::Line(fi, hi, li) => r.line(resp, (fi, hi, li), ask),
                Row::Merged(fi, hi, li) => r.merged(resp, (fi, hi, li), ask),
                Row::Pair(fi, hi, left, right) => r.pair(resp, (fi, hi), (left, right), ask),
            }
        }
        self.hunk_buttons(ui, &hunks, busy, ask);
        // A drag begun: from where the button went down.
        if held.started {
            if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
                let (r, s, c) = self.place(o, None);
                held.sel = Some(Sel { side: s, from: (r, c), to: (r, c) });
                held.dragging = true;
            }
        }
    }

    /// Where a side's text starts.
    fn text_x(&self, s: usize) -> f32 {
        let &Rows { side, cw, num_w, w, x0, .. } = self;
        let half = (w - cw) / 2.0;
        if side { x0 + num_w + if s == 1 { half + cw } else { 0.0 } } else { x0 + 2.0 * num_w + 2.0 * cw }
    }

    /// A point's row, side (the one given, else the one it is on) and
    /// character; above the rows their start, below their end.
    fn place(&self, pos: egui::Pos2, on: Option<usize>) -> (usize, usize, usize) {
        let &Rows { d, side, cw, row_h, w, x0, top0, first_row, .. } = self;
        let half = (w - cw) / 2.0;
        let rows = &d.rows;
        let s = on.unwrap_or(usize::from(side && pos.x >= x0 + half + cw / 2.0));
        let r = first_row as f32 + ((pos.y - top0) / row_h).floor();
        if r < 0.0 {
            return (0, s, 0);
        }
        if r as usize >= rows.len() {
            return (rows.len().saturating_sub(1), s, usize::MAX);
        }
        let r = r as usize;
        (r, s, d.cells(r, s).map_or(0, |c| char_near(&self.ctx, &c, self.font, pos.x - self.text_x(s))))
    }

    /// A drag going on: to where the pointer is, the view scrolled when it
    /// is past an edge. Held by the middle button: moved with the pointer.
    fn drag(&self, ui: &mut Ui, held: &mut Held) {
        let row_h = self.row_h;
        if held.dragging {
            if let (Some(pos), Some(s)) = (ui.input(|i| i.pointer.interact_pos()), held.sel.as_mut()) {
                let (r, _, c) = self.place(pos, Some(s.side));
                s.to = (r, c);
                let clip = ui.clip_rect();
                if pos.y < clip.top() {
                    ui.scroll_with_delta(vec2(0.0, row_h));
                } else if pos.y > clip.bottom() {
                    ui.scroll_with_delta(vec2(0.0, -row_h));
                }
            }
            if ui.input(|i| i.pointer.primary_down()) {
                ui.ctx().request_repaint();
            } else {
                held.dragging = false;
            }
        }
        if held.panning {
            if ui.input(|i| i.pointer.middle_down()) {
                // (At once: an animated scroll lagged behind the hand.)
                let by = ui.input(|i| i.pointer.delta());
                ui.scroll_with_delta_animation(by, egui::style::ScrollAnimation::none());
            } else {
                held.panning = false;
            }
        }
    }

    /// The keys that move a view: a line, a page, to the top or end.
    fn keys(&self, ui: &mut Ui) {
        let &Rows { cw, row_h, .. } = self;
        let rows = &self.d.rows;
        let page = (ui.clip_rect().height() - row_h).max(row_h);
        let all = rows.len() as f32 * row_h + page;
        let by = ui.input_mut(|i| {
            // (⌘↑ ⌘↓ on a Mac to the top and end, as its text views;
            // Ctrl+↑ ↓ elsewhere a line, as editors.)
            let (none, cmd) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND);
            let cmd_v = if cfg!(target_os = "macos") { all } else { row_h };
            [(egui::Key::ArrowUp, none, vec2(0.0, row_h)), (egui::Key::ArrowUp, cmd, vec2(0.0, cmd_v)), (egui::Key::ArrowDown, none, vec2(0.0, -row_h)), (egui::Key::ArrowDown, cmd, vec2(0.0, -cmd_v))]
                .into_iter()
                .chain([(egui::Key::PageUp, vec2(0.0, page)), (egui::Key::PageDown, vec2(0.0, -page)), (egui::Key::Home, vec2(0.0, all)), (egui::Key::End, vec2(0.0, -all)), (egui::Key::ArrowLeft, vec2(4.0 * cw, 0.0)), (egui::Key::ArrowRight, vec2(-4.0 * cw, 0.0))].into_iter().flat_map(|(k, v)| [(k, none, v), (k, cmd, v)]))
                .filter(|(k, m, _)| i.consume_key(*m, *k))
                .map(|(_, _, v)| v)
                .fold(vec2(0.0, 0.0), |a, b| a + b)
        });
        if by != vec2(0.0, 0.0) {
            ui.scroll_with_delta(by);
        }
    }

    /// A row dragged, clicked, its menu.
    fn touched(&self, row: &Row, resp: &Response, held: &mut Held) {
        let (mine, copy_label) = (self.mine, self.copy_label);
        // A drag selects text on its side; a click lets it go (and
        // picks a line as before).
        if resp.drag_started_by(egui::PointerButton::Primary) && mine {
            held.started = true;
        }
        if resp.drag_started_by(egui::PointerButton::Middle) && mine {
            held.panning = true;
        }
        held.pressed |= resp.is_pointer_button_down_on() || resp.secondary_clicked();
        if resp.clicked() {
            held.sel = None;
        }
        if resp.secondary_clicked() {
            held.menu_at = resp.interact_pointer_pos().map(|pos| {
                let (r, s, _) = self.place(pos, None);
                (r, s)
            });
        }
        if matches!(row, Row::Line(..) | Row::Merged(..) | Row::Pair(..)) {
            resp.context_menu(|ui| {
                let some = held.sel.is_some_and(|s| s.from != s.to);
                if ui.add_enabled(some, egui::Button::new("Copy").shortcut_text(copy_label)).clicked() {
                    held.menu_copy = true;
                    ui.close_menu();
                }
                if ui.button("Copy line").on_hover_text("this line's text, as it is in the file").clicked() {
                    held.menu_line = held.menu_at;
                    ui.close_menu();
                }
            });
        }
    }

    /// Each hunk's own buttons, at the right of the view.
    fn hunk_buttons(&self, ui: &mut Ui, hunks: &[(Rect, usize, usize)], busy: bool, ask: &mut Ask) {
        let &Rows { d, acts, row_h, .. } = self;
        let (picked, armed) = (&d.picked, &d.armed);
        for &(rect, fi, hi) in hunks {
            let n = picked.range((fi, hi, 0)..=(fi, hi, usize::MAX)).count();
            let mut x = ui.clip_rect().right() - 4.0;
            for &a in acts.iter().rev() {
                let what = format!("discard {fi} {hi}");
                let more = if a == PartAct::Discard { "\u{2026}" } else { "" };
                let label = match n {
                    _ if a == PartAct::Discard && armed.as_ref().is_some_and(|(w, _)| *w == what) => "Discard: press again".to_string(),
                    0 => format!("{} hunk{more}", a.word()),
                    n => format!("{} {n} line{}{more}", a.word(), if n == 1 { "" } else { "s" }),
                };
                let w = crate::widgets::text_width(ui.painter(), &label, FontId::proportional(11.5)) + 14.0;
                x -= w;
                let r = Rect::from_min_size(egui::pos2(x, rect.top() + 1.0), vec2(w, row_h - 2.0));
                x -= 4.0;
                let b = egui::Button::new(RichText::new(&label).size(11.5).color(if a == PartAct::Discard { theme::error() } else { theme::text() })).small();
                let tip = match (a, n) {
                    (PartAct::Discard, 0) => "this hunk's changes in the file are lost (a second press)".to_string(),
                    (PartAct::Discard, _) => "the lines picked in this hunk: their changes in the file are lost (a second press)".to_string(),
                    (_, 0) => format!("{} this hunk (pick lines in it to {} only those)", a.word().to_lowercase(), a.word().to_lowercase()),
                    (_, _) => format!("{} the lines picked in this hunk", a.word().to_lowercase()),
                };
                let resp = ui.add_enabled_ui(!busy, |ui| ui.put(r, b)).inner.on_hover_text(tip).on_disabled_hover_text("git is still running, or the diff is read again");
                if resp.clicked() {
                    ask.hunk = Some((a, fi, hi, n > 0, what));
                }
            }
        }
    }
}

impl RowAt<'_> {
    fn mid(&self, x: f32) -> egui::Pos2 {
        egui::pos2(x, self.rect.center().y)
    }

    fn num(&self, x: f32, n: Option<u32>) {
        if let Some(n) = n {
            self.p.text(self.mid(x + self.v.num_w - self.v.cw), egui::Align2::RIGHT_CENTER, n.to_string(), self.v.font.clone(), theme::text_faint());
        }
    }

    fn text(&self, x: f32, job: LayoutJob) {
        let g = self.p.layout_job(job);
        self.p.galley(egui::pos2(x, self.rect.center().y - g.size().y / 2.0), g, theme::text());
    }

    /// The matches in this row, each with its number.
    fn hits(&self) -> impl Iterator<Item = (usize, &Hit)> {
        let from = self.v.hits.partition_point(|h| h.0 < self.at);
        self.v.hits.iter().enumerate().skip(from).take_while(|(_, h)| h.0 == self.at)
    }

    fn hit_color(&self, k: usize) -> Color32 {
        if self.v.hit_cur == Some(k) {
            theme::tint(theme::warn(), 170)
        } else {
            theme::search_hit()
        }
    }

    /// Matches and the selection on a side of this row, under its text.
    fn spans(&self, p: &Painter, s: usize) {
        let &Rows { cw, .. } = self.v;
        let mut want: Vec<(usize, usize, Color32)> = self.hits().filter(|(_, h)| h.1 == s).map(|(k, h)| (h.2, h.3, self.hit_color(k))).collect();
        if let Some((a, b)) = self.sel.filter(|x| x.side == s).and_then(|x| x.of_row(self.at)) {
            want.push((a, b, theme::selection()));
        }
        if want.is_empty() {
            return;
        }
        let Some(cells) = self.v.d.cells(self.at, s) else { return };
        let (tx, g, places) = (self.v.text_x(s), laid(&self.v.ctx, &cells, self.v.font), shown_places(&cells));
        let x_of = |i: usize| tx + g.pos_from_ccursor(egui::text::CCursor::new(places[i])).min.x;
        for (a, b, c) in want {
            // (On past its end: its line end too.)
            let end = b == usize::MAX;
            let (a, b) = (a.min(cells.len()), b.min(cells.len()));
            let (xa, xb) = (x_of(a), x_of(b) + if end { cw / 2.0 } else { 0.0 });
            if xb > xa {
                p.rect_filled(Rect::from_x_y_ranges(xa..=xb, self.rect.y_range()), 0.0, c);
            }
        }
    }

    /// A match in a side's line past where it is cut (`room`): its colour,
    /// for the "…" (the current one's first).
    fn hidden(&self, s: usize, text: &str, room: usize) -> Option<Color32> {
        let past = |h: &Hit| h.1 == s && text.chars().take(h.3).map(col_w).sum::<usize>() + 2 > room;
        let mut of: Vec<usize> = self.hits().filter(|(_, h)| past(h)).map(|(k, _)| k).collect();
        of.sort_by_key(|k| self.v.hit_cur != Some(*k));
        of.first().map(|k| self.hit_color(*k))
    }

    /// A line picked to be staged alone: marked.
    fn picked(&self, cell: Rect, l: LineAt) {
        if self.v.d.picked.contains(&l) {
            self.p.rect_filled(cell, 0.0, theme::tint(theme::accent(), 40));
            self.p.rect_filled(Rect::from_min_size(cell.min, vec2(3.0, self.v.row_h)), 0.0, theme::accent());
        }
    }

    fn file(&self, resp: Response, fi: usize, ask: &mut Ask) {
        let &Rows { d, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let f = &files[fi];
        p.rect_filled(rect, 0.0, theme::tint(theme::text_faint(), 40));
        let (a, r) = f.counts();
        let name = match (&f.old_path, &f.new_path, f.status) {
            (Some(o), Some(n), Status::Renamed(_) | Status::Copied(_)) => format!("{o} → {n}"),
            _ => f.path().to_string(),
        };
        let label = format!("{}  {}   +{a} −{r}", status_letter(f.status), weft_core::shown(&name));
        p.text(self.mid(x0 + 6.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), theme::text());
        if resp.double_clicked() && f.status != Status::Deleted {
            ask.open = Some((f.path().to_string(), f.hunks.first().map(|h| h.new_start as usize).unwrap_or(1)));
        }
        resp.on_hover_text("double-click: open the file");
    }

    fn note(&self, fi: usize, ni: usize) {
        let &Rows { d, font, num_w, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let f = &files[fi];
        let note = match ni {
            usize::MAX => "a binary file: not shown".to_string(),
            n if n == usize::MAX - 1 && f.status == Status::Added => "an empty file".to_string(),
            n if n == usize::MAX - 1 => "no change in its text".to_string(),
            n if n == usize::MAX - 2 => "in conflict: both sides' lines (a mark in the first column: this branch's; in the second: the other's)".to_string(),
            n => f.notes.get(n).cloned().unwrap_or_default(),
        };
        p.text(self.mid(x0 + 6.0 + num_w), egui::Align2::LEFT_CENTER, note, font.clone(), theme::text_faint());
    }

    fn hunk(&self, fi: usize, hi: usize) {
        let &Rows { d, font, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let h = &files[fi].hunks[hi];
        let s = format!("@@ -{},{} +{},{} @@ {}", h.old_start, h.old_len, h.new_start, h.new_len, h.section);
        p.rect_filled(rect, 0.0, theme::tint(theme::ansi(6), 18));
        p.text(self.mid(x0 + 6.0), egui::Align2::LEFT_CENTER, s, font.clone(), theme::ansi(6));
    }

    fn line(&self, resp: Response, (fi, hi, li): LineAt, ask: &mut Ask) {
        let &Rows { d, font, cw, num_w, acts, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let l = &files[fi].hunks[hi].lines[li];
        let (bg, mark) = kind_colors(l.kind);
        let sign = match l.kind {
            Kind::Removed => "-",
            Kind::Added => "+",
            Kind::Same => " ",
        };
        p.rect_filled(rect, 0.0, bg);
        self.picked(rect, (fi, hi, li));
        self.num(x0, l.old_no);
        self.num(x0 + num_w, l.new_no);
        p.text(self.mid(x0 + 2.0 * num_w), egui::Align2::LEFT_CENTER, sign, font.clone(), theme::text_dim());
        self.spans(p, 0);
        self.text(x0 + 2.0 * num_w + 2.0 * cw, line_job(&l.text, &l.marks, font, theme::text(), mark));
        if l.no_newline {
            p.text(self.mid(x0 + 2.0 * num_w + 2.0 * cw + (shown_len(&l.text) as f32 + 1.0) * cw), egui::Align2::LEFT_CENTER, "(no line end)", FontId::proportional(11.0), theme::text_faint());
        }
        if resp.double_clicked() && files[fi].status != Status::Deleted {
            ask.open = Some((files[fi].path().to_string(), new_line_at(&files[fi].hunks[hi], li) as usize));
        }
        if !acts.is_empty() && l.kind != Kind::Same && gitdiff::partial_ok(&files[fi]) {
            if resp.clicked() {
                ask.clicks.push((self.at, vec![(fi, hi, li)], self.shift));
            }
            resp.on_hover_text(PICK_TIP);
        }
    }

    /// A changed line shown as one.
    fn merged(&self, resp: Response, (fi, hi, li): LineAt, ask: &mut Ask) {
        let &Rows { d, font, cw, num_w, acts, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let (rem, add_mark) = (theme::ansi(1), kind_colors(Kind::Added).1);
        let h = &files[fi].hunks[hi];
        let l = &h.lines[li];
        let old = l.pair.map(|r| h.lines[r].text.as_str()).unwrap_or("");
        p.rect_filled(rect, 0.0, theme::tint(theme::text_faint(), 16));
        self.picked(rect, (fi, hi, li));
        self.num(x0, l.pair.and_then(|r| h.lines[r].old_no));
        self.num(x0 + num_w, l.new_no);
        p.text(self.mid(x0 + 2.0 * num_w), egui::Align2::LEFT_CENTER, "~", font.clone(), theme::text_dim());
        let mut job = LayoutJob::default();
        let _ = old;
        for (k, s) in &l.merged {
            let (k, s) = (*k, shown_text(s));
            let fmt = match k {
                Kind::Same => TextFormat { font_id: font.clone(), color: theme::text(), ..Default::default() },
                // (Its letters readable: the text's colour, struck out in red.)
                Kind::Removed => TextFormat { font_id: font.clone(), color: theme::text_dim(), background: theme::tint(rem, 50), strikethrough: Stroke::new(1.5_f32, rem), ..Default::default() },
                Kind::Added => TextFormat { font_id: font.clone(), color: theme::text(), background: add_mark, ..Default::default() },
            };
            job.append(&s, 0.0, fmt);
        }
        self.spans(p, 0);
        self.text(x0 + 2.0 * num_w + 2.0 * cw, job);
        let ends = (l.pair.map(|r| h.lines[r].no_newline).unwrap_or(false), l.no_newline);
        if ends.0 != ends.1 {
            let say = if ends.1 { "(no line end now)" } else { "(a line end added)" };
            p.text(self.mid(x0 + 2.0 * num_w + 2.0 * cw + (shown_len(&l.text) as f32 + 1.0) * cw), egui::Align2::LEFT_CENTER, say, FontId::proportional(11.0), theme::warn());
        }
        if resp.double_clicked() {
            ask.open = Some((files[fi].path().to_string(), l.new_no.unwrap_or(1) as usize));
        }
        // Both lines it is (the removed one and the added).
        if !acts.is_empty() && gitdiff::partial_ok(&files[fi]) {
            if resp.clicked() {
                ask.clicks.push((self.at, std::iter::once(li).chain(l.pair).map(|i| (fi, hi, i)).collect(), self.shift));
            }
            resp.on_hover_text(PICK_TIP);
        }
    }

    /// Side by side: the old line and the new.
    fn pair(&self, resp: Response, (fi, hi): (usize, usize), (left, right): (Option<usize>, Option<usize>), ask: &mut Ask) {
        let &Rows { d, font, cw, row_h, num_w, w, acts, .. } = self.v;
        let (p, rect) = (self.p, self.rect);
        let x0 = rect.left();
        let files = &d.files;
        let h = &files[fi].hunks[hi];
        let half = (w - cw) / 2.0;
        let room = ((half - num_w) / cw).floor().max(1.0) as usize;
        let mut cut = false;
        for (side_x, at, old) in [(x0, left, true), (x0 + half + cw, right, false)] {
            let cell = Rect::from_min_size(egui::pos2(side_x, rect.top()), vec2(half, row_h));
            match at.map(|i| &h.lines[i]) {
                Some(l) => {
                    let (bg, mark) = kind_colors(l.kind);
                    p.rect_filled(cell, 0.0, bg);
                    if let Some(i) = at {
                        self.picked(cell, (fi, hi, i));
                    }
                    self.num(side_x, if old { l.old_no } else { l.new_no });
                    let clip = p.with_clip_rect(cell.intersect(p.clip_rect()));
                    self.spans(&clip, usize::from(!old));
                    let g = clip.layout_job(line_job(&l.text, &l.marks, font, theme::text(), mark));
                    clip.galley(egui::pos2(side_x + num_w, rect.center().y - g.size().y / 2.0), g, theme::text());
                    if l.no_newline {
                        clip.text(egui::pos2(side_x + num_w + (shown_len(&l.text) as f32 + 1.0) * cw, rect.center().y), egui::Align2::LEFT_CENTER, "(no line end)", FontId::proportional(11.0), theme::text_faint());
                    }
                    // Longer than its side: said at the edge.
                    if shown_len(&l.text) > room {
                        cut = true;
                        let edge = Rect::from_min_size(egui::pos2(cell.right() - cw * 1.5, rect.top()), vec2(cw * 1.5, row_h));
                        p.rect_filled(edge, 0.0, theme::bg_term());
                        if let Some(c) = self.hidden(usize::from(!old), &l.text, room) {
                            p.rect_filled(edge, 0.0, c);
                        }
                        p.text(edge.center(), egui::Align2::CENTER_CENTER, "…", font.clone(), theme::text_dim());
                    }
                }
                None => {
                    p.rect_filled(cell, 0.0, theme::tint(theme::text_faint(), 14));
                }
            }
        }
        p.vline(x0 + half + cw / 2.0, rect.y_range(), Stroke::new(1.0_f32, theme::border()));
        if resp.double_clicked() && files[fi].status != Status::Deleted {
            let n = match right {
                Some(i) => new_line_at(h, i),
                None => left.map(|i| new_line_at(h, i)).unwrap_or(h.new_start),
            };
            ask.open = Some((files[fi].path().to_string(), n as usize));
        }
        // Its changed lines (one each side, or one).
        let changed: Vec<(usize, usize, usize)> = [left, right].into_iter().flatten().filter(|&i| h.lines[i].kind != Kind::Same).map(|i| (fi, hi, i)).collect();
        if !acts.is_empty() && !changed.is_empty() && gitdiff::partial_ok(&files[fi]) && resp.clicked() {
            ask.clicks.push((self.at, changed, self.shift));
        }
        // A line cut at its side's edge: both, whole, on hover.
        if cut {
            let whole = |i: Option<usize>| i.map(|i| h.lines[i].text.replace('\t', "    ")).unwrap_or_default();
            resp.on_hover_text(format!("old: {}\nnew: {}", whole(left), whole(right)));
        }
    }
}
