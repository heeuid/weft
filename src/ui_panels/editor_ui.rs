//! The editor: its tabs, text (laid out once and kept), markdown in place with its tables, find and replace, a conflict's bar.

mod code;
mod find_bar;
mod tabs;
mod toolbar;

use super::*;

#[derive(Clone, Default)]
pub(in crate::ui_panels) struct HlCache {
    key: u64,
    job: Option<Arc<LayoutJob>>,
    /// Per-line highlighting kept between edits of this file.
    state: Arc<std::sync::Mutex<highlight::FileState>>,
}

/// A laid-out text kept between frames. Asking egui for it each frame means
/// copying the whole layout job and hashing it to find the galley egui
/// already has: 12 ms a frame for an 8 000-line source file (its colours are
/// 216 000 sections), every frame it is on screen.
///
/// It holds for as long as the fonts are the ones it was laid out with:
/// egui makes new ones, with a new atlas, when the scale changes or the
/// atlas fills up, and the glyphs of an old galley point into the old
/// atlas. The atlas it was made with is kept, to tell (kept, not just its
/// address: a new one can't then be given the same address).
#[derive(Clone, Default)]
pub(in crate::ui_panels) struct KeptGalley {
    key: u64,
    galley: Option<Arc<egui::Galley>>,
    atlas: Option<Arc<egui::mutex::Mutex<egui::epaint::TextureAtlas>>>,
}

#[cfg(test)]
thread_local! {
    /// How often an editor's text was laid out again on this thread (each
    /// test draws on its own: not once a frame).
    static EDITOR_LAYOUTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// How many laid-out texts are being kept.
#[cfg(test)]
pub fn kept_galleys(ctx: &egui::Context) -> usize {
    ctx.memory_mut(|m| m.data.get_temp_mut_or_default::<Vec<(Id, KeptGalley)>>(Id::new("kept-galleys")).len())
}

/// How often an editor's text has been laid out on this thread.
#[cfg(test)]
pub fn editor_layouts() -> usize {
    EDITOR_LAYOUTS.with(|n| n.get())
}

impl KeptGalley {
    /// How many are kept: the editors on screen (a few, side by side),
    /// not every file ever opened (a big file's galley is big).
    pub(in crate::ui_panels) const KEPT: usize = 4;

    pub(in crate::ui_panels) fn all(ui: &Ui) -> Vec<(Id, KeptGalley)> {
        ui.ctx().memory_mut(|m| m.data.get_temp_mut_or_default::<Vec<(Id, KeptGalley)>>(Id::new("kept-galleys")).clone())
    }

    /// The galley kept under `id`, if it is for `key` and these fonts.
    pub(in crate::ui_panels) fn get(ui: &Ui, id: Id, key: u64) -> Option<Arc<egui::Galley>> {
        let kept = Self::all(ui).into_iter().find(|(i, _)| *i == id)?.1;
        let atlas = ui.fonts(|f| f.texture_atlas());
        match (kept.galley, kept.atlas) {
            (Some(g), Some(a)) if kept.key == key && Arc::ptr_eq(&a, &atlas) => Some(g),
            _ => None,
        }
    }

    /// Lay `job` out and keep the result under `id` for `key`.
    pub(in crate::ui_panels) fn lay_out(ui: &Ui, id: Id, key: u64, job: LayoutJob) -> Arc<egui::Galley> {
        Self::lay_out_with(ui, id, key, job, |ui, job| ui.fonts(|f| f.layout_job(job)))
    }

    /// `lay_out`, laid out by `how`.
    pub(in crate::ui_panels) fn lay_out_with(ui: &Ui, id: Id, key: u64, job: LayoutJob, how: impl FnOnce(&Ui, LayoutJob) -> Arc<egui::Galley>) -> Arc<egui::Galley> {
        #[cfg(test)]
        EDITOR_LAYOUTS.with(|n| n.set(n.get() + 1));
        // Characters the fonts lack: looked for in the system's (the new
        // fonts are a new atlas: laid out again then).
        if let Some(s) = job.sections.first() {
            weft_draw::fallback::want(ui.ctx(), &s.format.font_id, &job.text);
        }
        let galley = how(ui, job);
        let atlas = ui.fonts(|f| f.texture_atlas());
        let mut all = Self::all(ui);
        all.retain(|(i, _)| *i != id);
        all.push((id, KeptGalley { key, galley: Some(galley.clone()), atlas: Some(atlas) }));
        let over = all.len().saturating_sub(Self::KEPT);
        all.drain(..over);
        ui.ctx().memory_mut(|m| m.data.insert_temp(Id::new("kept-galleys"), all));
        galley
    }
}

/// A short key for find results, for the layout caches.
pub(in crate::ui_panels) fn marks_key(marks: &[(usize, usize)], cur: Option<(usize, usize)>) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    marks.hash(&mut h);
    cur.hash(&mut h);
    h.finish()
}

pub(in crate::ui_panels) fn hash_str(s: &str, extra: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    extra.hash(&mut h);
    h.finish()
}

#[derive(Clone, Default)]
pub(in crate::ui_panels) struct MdCache {
    key: u64,
    job: Option<Arc<LayoutJob>>,
    decos: Arc<Vec<md::Deco>>,
    hangs: Arc<Vec<md::Hang>>,
}

/// The width to fit tables to: `now` once it has stayed the same for a
/// moment, until then the one before (resizing reuses the last layout).
pub(in crate::ui_panels) fn settled_width(ctx: &egui::Context, id: Id, now: f32) -> f32 {
    const SETTLE: std::time::Duration = std::time::Duration::from_millis(150);
    let (settled, pending) = ctx.memory(|m| m.data.get_temp::<(f32, Option<(f32, std::time::Instant)>)>(id)).unwrap_or((now, None));
    let state = if (now - settled).abs() < 1.0 {
        (settled, None)
    } else {
        match pending {
            Some((w, at)) if (w - now).abs() < 1.0 && at.elapsed() >= SETTLE => (now, None),
            Some((w, at)) if (w - now).abs() < 1.0 => {
                ctx.request_repaint_after(SETTLE.saturating_sub(at.elapsed()));
                (settled, Some((w, at)))
            }
            _ => {
                ctx.request_repaint_after(SETTLE);
                (settled, Some((now, std::time::Instant::now())))
            }
        }
    };
    ctx.memory_mut(|m| m.data.insert_temp(id, state));
    state.0
}

// One call site, the editor, which has each of these at hand.
#[allow(clippy::too_many_arguments)]
pub(in crate::ui_panels) fn markdown_body(ui: &mut Ui, f: &mut crate::app::Document, tab: &mut crate::app::EditorTab, edit_id: Id, size: f32, breaks: bool, renderer: &crate::mermaid::Renderer, readonly: bool, goto: Option<usize>, cache_dir: &std::path::Path) -> bool {
    let ctx = ui.ctx().clone();
    let focused = ui.memory(|m| m.has_focus(edit_id));
    // The cursor's line shows its markup (from last frame's cursor); in read
    // mode everything stays rendered.
    let cursor_line = if focused && !tab.read {
        TextEdit::load_state(&ctx, edit_id).and_then(|s| s.cursor.char_range()).map(|r| md::line_of_char(&f.text, r.primary.index))
    } else {
        None
    };
    // While the button is held (a selection dragged) the line shown as
    // markup stays the one it was: a drag over a table opened its source,
    // which moved the lines under the pointer, which closed it again, at
    // every frame.
    let held_id = edit_id.with("md-line-held");
    let cursor_line = if ctx.input(|i| i.pointer.primary_down()) {
        match ctx.memory(|m| m.data.get_temp::<Option<usize>>(held_id)) {
            Some(held) => held,
            None => {
                ctx.memory_mut(|m| m.data.insert_temp(held_id, cursor_line));
                cursor_line
            }
        }
    } else {
        ctx.memory_mut(|m| m.data.remove::<Option<usize>>(held_id));
        cursor_line
    };
    let cache_id = edit_id.with("md");
    let (marks, mark_cur) = (tab.marks.clone(), tab.mark_cur);
    let style_key = format!("{cursor_line:?}|{size}|{breaks}|{renderer:?}|{}|{}|{}|{}", theme::active(), crate::mermaid::generation(), crate::highlight::ready(), marks_key(&marks, mark_cur));
    let dark = !theme::is_light();
    // Rendered diagram size in points: mmdc renders at scale 2; never wider than the editor.
    let diagram_size = |ctx: &egui::Context, source: &str, wrap: f32| -> Option<(egui::TextureId, egui::Vec2)> {
        match crate::mermaid::status(ctx, cache_dir, source, dark, renderer) {
            crate::mermaid::Status::Ready(tex, px) => {
                // Grows with the editor font (Ctrl+= / Ctrl+-), 1:1 at the default size.
                let pt = px / 2.0 * (size / 14.5);
                let scale = (wrap / pt.x).min(1.0);
                Some((tex, pt * scale))
            }
            _ => None,
        }
    };
    let mut changed = false;
    ScrollArea::vertical().id_salt(("md-scroll", edit_id)).auto_shrink([false, false]).show(ui, |ui| {
        let bg = ui.painter().add(egui::Shape::Noop);
        let width = ui.available_width();
        let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
            // The width too: table columns are fitted to it. While the editor
            // is being resized the last layout stays (laying out the document
            // and every table cell again at each pixel made resizing crawl);
            // once the width holds still for a moment it is redone.
            let fit_w = settled_width(ui.ctx(), cache_id.with("width"), wrap);
            let key = hash_str(text, &format!("{style_key}|{}", fit_w.round()));
            // The galley is for this text, these styles and this wrap width.
            let kept_id = cache_id.with("galley");
            let kept_key = key ^ (wrap.to_bits() as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
            if let Some(galley) = KeptGalley::get(ui, kept_id, kept_key) {
                return galley;
            }
            let cached: MdCache = ui.ctx().memory_mut(|m| m.data.get_temp_mut_or_default::<MdCache>(cache_id).clone());
            let (job, hangs) = match cached.job {
                Some(j) if cached.key == key => (j, cached.hangs),
                _ => {
                    let mut measure = |t: &str, font: &FontId| ui.fonts(|f| f.layout_no_wrap(t.to_owned(), font.clone(), Color32::WHITE).size().x);
                    let mut fit = |j: egui::text::LayoutJob| ui.fonts(|f| f.layout_job(j).size());
                    let mut l = md::layout(text, cursor_line, size, breaks, fit_w, &mut |src: &str| diagram_size(ui.ctx(), src, fit_w).map(|(_, s)| s.y), &mut measure, &mut fit);
                    crate::highlight::mark_job(&mut l.job, &marks, mark_cur);
                    let j = Arc::new(l.job);
                    let hangs = Arc::new(l.hangs);
                    ui.ctx().memory_mut(|m| m.data.insert_temp(cache_id, MdCache { key, job: Some(j.clone()), decos: Arc::new(l.decos), hangs: hangs.clone() }));
                    (j, hangs)
                }
            };
            let mut job = (*job).clone();
            job.wrap.max_width = wrap;
            // A list item's wrapped rows start under its text (hanging).
            KeptGalley::lay_out_with(ui, kept_id, kept_key, job, |ui, job| ui.fonts(|f| md::lay_out_hanging(job, &hangs, &mut |j| f.layout_job(j))))
        };
        let before = crate::widgets::cursor_before(ui, edit_id);
        // Read mode: the text as an immutable buffer, selectable and copyable.
        let read = tab.read;
        let mut shown: &str;
        let buf: &mut dyn egui::TextBuffer = if read {
            shown = f.text.as_str();
            &mut shown
        } else {
            &mut f.text
        };
        let out = TextEdit::multiline(buf)
            .id(edit_id)
            .frame(false)
            .margin(egui::Margin::ZERO)
            .desired_width(width)
            .desired_rows(30)
            .interactive(!readonly)
            .lock_focus(true)
            .layouter(&mut layouter)
            .show(ui);
        crate::widgets::keep_selection(ui, &out, true);
        crate::widgets::select_word_on_double_click(ui, &out, &f.text, before);
        crate::widgets::field_menu(&out, !readonly, false);
        changed = out.response.changed();
        let galley = &out.galley;
        let origin = out.galley_pos;
        let at = |i: usize| galley.pos_from_ccursor(egui::text::CCursor::new(i)).translate(origin.to_vec2());
        let decos = ctx.memory_mut(|m| m.data.get_temp_mut_or_default::<MdCache>(cache_id).decos.clone());
        let selection = out.cursor_range.map(|r| {
            let (a, b) = (r.primary.ccursor.index, r.secondary.ccursor.index);
            (a.min(b), a.max(b))
        }).filter(|(a, b)| a != b);
        let right = origin.x + width;
        let mut back = Vec::new();
        let painter = ui.painter().clone();
        let pointer = ctx.input(|i| i.pointer.interact_pos());
        let mut toggle: Option<usize> = None;
        let mut tables: Vec<TableView> = Vec::new();
        // Which table of the document this is, counting those scrolled out
        // of view too: a selection stays with its table.
        let mut table_no = 0;
        for d in decos.iter() {
            match *d {
                md::Deco::Code { start, end } => {
                    let r = egui::Rect::from_min_max(pos2(origin.x - 4.0, at(start).top() - 2.0), pos2(right, at(end).bottom() + 2.0));
                    back.push(egui::Shape::rect_filled(r, CornerRadius::same(5), theme::tint(theme::text_faint(), 30)));
                }
                md::Deco::Quote { start, end } => {
                    let r = egui::Rect::from_min_max(pos2(origin.x + 1.0, at(start).top()), pos2(origin.x + 4.0, at(end).bottom()));
                    back.push(egui::Shape::rect_filled(r, CornerRadius::same(1), theme::tint(theme::accent(), 160)));
                }
                md::Deco::Bullet { at: i, depth, col } => {
                    // In the middle of its column; by depth a filled dot, a
                    // hollow dot, a filled square, a hollow square, and
                    // again: next to each other, filled and hollow always
                    // differ (at a small size a dot and a square hardly do).
                    let r = at(i);
                    let c = pos2(r.left() - col * 0.5, r.center().y);
                    let (dot, square) = (size * 0.17, egui::Rect::from_center_size(c, vec2(size * 0.32, size * 0.32)));
                    let line = Stroke::new(1.3_f32, theme::text_dim());
                    match depth % 4 {
                        0 => {
                            painter.circle_filled(c, dot, theme::text_dim());
                        }
                        1 => {
                            painter.circle_stroke(c, dot, line);
                        }
                        2 => {
                            painter.rect_filled(square, CornerRadius::ZERO, theme::text_dim());
                        }
                        _ => {
                            painter.rect_stroke(square, CornerRadius::ZERO, line, egui::StrokeKind::Inside);
                        }
                    }
                }
                md::Deco::Number { at: i, ref label } => {
                    let r = at(i);
                    painter.text(pos2(r.left() - size * 0.3, r.center().y), egui::Align2::RIGHT_CENTER, label, FontId::proportional(size), theme::text_dim());
                }
                md::Deco::Check { at: i, byte, checked } => {
                    let r = at(i);
                    let b = egui::Rect::from_center_size(pos2(r.left() + size * 0.55, r.center().y), vec2(size * 0.85, size * 0.85));
                    if checked {
                        painter.rect_filled(b, CornerRadius::same(3), theme::accent());
                        icons::paint(&painter, b.shrink(1.5), Icon::Check, theme::bg_term());
                    } else {
                        painter.rect_stroke(b, CornerRadius::same(3), Stroke::new(1.2_f32, theme::text_dim()), egui::StrokeKind::Inside);
                    }
                    if out.response.clicked() && pointer.map(|p| b.expand(2.0).contains(p)).unwrap_or(false) && !readonly && !read {
                        toggle = Some(byte);
                    }
                }
                md::Deco::Rule { at: i } => {
                    let y = at(i).center().y;
                    painter.hline(origin.x..=right, y, Stroke::new(1.0_f32, theme::border()));
                }
                md::Deco::Underline { at: i } => {
                    let y = at(i).bottom() + 3.0;
                    painter.hline(origin.x..=right, y, Stroke::new(1.0_f32, theme::border()));
                }
                md::Deco::Table { at: i, grid: (ref cells, ref cols, ref rows_y, vpad), ref rows } => {
                    let no = table_no;
                    table_no += 1;
                    // A table that is scrolled out of view: none of its cells
                    // is laid out or drawn (a long document has hundreds).
                    if let (Some(&w), Some(&h)) = (cols.last(), rows_y.last()) {
                        if !ui.is_rect_visible(egui::Rect::from_min_size(pos2(origin.x, at(i).top()), vec2(w, h))) {
                            continue;
                        }
                    }
                    // A selection over the table: the rows it takes, whole (it
                    // copies their markdown source).
                    if let (Some(&last_x), Some((lo, hi))) = (cols.last(), selection) {
                        let top = at(i).top();
                        for (r, &(s, e)) in rows.iter().enumerate() {
                            if s < hi && e > lo {
                                if let (Some(&y0), Some(&y1)) = (rows_y.get(r), rows_y.get(r + 1)) {
                                    let band = egui::Rect::from_min_max(pos2(origin.x, top + y0), pos2(origin.x + last_x, top + y1));
                                    painter.rect_filled(band, CornerRadius::ZERO, theme::tint(ui.visuals().selection.bg_fill, 90));
                                }
                            }
                        }
                    }
                    let (Some(&last_x), Some(&height)) = (cols.last(), rows_y.last()) else { continue };
                    let top = at(i).top();
                    let x = |c: f32| origin.x + c;
                    let stroke = Stroke::new(1.0_f32, theme::border());
                    if let Some(&header_bottom) = rows_y.get(1) {
                        let header = egui::Rect::from_min_max(pos2(x(0.0), top), pos2(x(last_x), top + header_bottom));
                        back.push(egui::Shape::rect_filled(header, CornerRadius::ZERO, theme::tint(theme::text_faint(), 30)));
                    }
                    for &y in rows_y.iter() {
                        painter.hline(x(0.0)..=x(last_x), top + y, stroke);
                    }
                    for &c in cols.iter() {
                        painter.vline(x(c), top..=top + height, stroke);
                    }
                    let mut laid = Vec::new();
                    for (row, &y) in cells.iter().zip(rows_y.iter()) {
                        let mut line = Vec::new();
                        for (job, cx) in row {
                            let g = painter.layout_job(job.clone());
                            let at = pos2(x(*cx), top + y + vpad);
                            painter.galley(at, g.clone(), theme::text());
                            line.push((g, at));
                        }
                        laid.push(line);
                    }
                    tables.push(TableView { no, rect: egui::Rect::from_min_size(pos2(x(0.0), top), vec2(last_x, height)), xs: cols.clone(), ys: rows_y.clone(), rows: rows.clone(), cells: laid });
                }
                md::Deco::Diagram { start, end, ref source, collapsed } => {
                    let top = at(start).top();
                    if collapsed {
                        if let Some((tex, sz)) = diagram_size(&ctx, source, width) {
                            let r = egui::Rect::from_min_size(pos2(origin.x, top), sz);
                            painter.image(tex, r, egui::Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                        }
                    } else {
                        let note = match crate::mermaid::status(&ctx, cache_dir, source, dark, renderer) {
                            crate::mermaid::Status::Rendering => Some(("rendering diagram…".to_string(), theme::text_faint())),
                            crate::mermaid::Status::Unavailable(hint) => Some((hint, theme::text_faint())),
                            crate::mermaid::Status::Failed(e) => Some((e, theme::error())),
                            crate::mermaid::Status::Ready(..) => None,
                        };
                        if let Some((text, color)) = note {
                            let _ = end;
                            painter.text(pos2(right - 6.0, top + 2.0), Align2::RIGHT_TOP, text, FontId::proportional(11.0), color);
                        }
                    }
                }
            }
        }
        // Read mode: a rendered table is selected like a spreadsheet. A drag
        // inside one cell takes some of its letters, a drag across cells the
        // block of cells between, a double click one cell; Ctrl+C copies it
        // (cells tab-separated, rows on lines). Its menu copies that, or the
        // whole table as markdown or tab-separated. (In edit mode a click
        // shows the table's source instead, to edit it.)
        if read {
            let sel_id = edit_id.with("table-sel");
            let mut sel: Option<TableSel> = ctx.memory(|m| m.data.get_temp::<Option<TableSel>>(sel_id)).flatten();
            let (press, at_now, down, pressed, copy) = ctx.input(|i| (i.pointer.press_origin(), i.pointer.interact_pos(), i.pointer.primary_down(), i.pointer.primary_pressed(), i.events.iter().any(|e| matches!(e, egui::Event::Copy))));
            // Text selected in the document (by keyboard, say) takes its place.
            if pressed || selection.is_some() {
                sel = None;
            }
            let has_keyboard = ctx.memory(|m| m.has_focus(edit_id));
            let double = ctx.input(|i| i.pointer.button_double_clicked(egui::PointerButton::Primary) || i.pointer.button_triple_clicked(egui::PointerButton::Primary));
            for t in tables.iter() {
                let k = t.no;
                let (Some(&(first, _)), Some(&(_, last))) = (t.rows.first(), t.rows.last()) else { continue };
                if let (true, Some(o), Some(p)) = (down, press, at_now) {
                    if t.rect.contains(o) && out.response.dragged() {
                        let (from, to) = (t.cell_at(o), t.cell_at(p));
                        sel = (from != to).then_some(TableSel { table: k, from, to, whole: false });
                        // The text under the table keeps no selection of its own.
                        let mut st = out.state.clone();
                        st.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(first))));
                        st.store(&ctx, edit_id);
                    }
                }
                let hit = ui.interact(t.rect, edit_id.with(("table", k)), Sense::click());
                if let (true, Some(p)) = (double && hit.contains_pointer(), at_now) {
                    let c = t.cell_at(p);
                    sel = Some(TableSel { table: k, from: c, to: c, whole: true });
                    // Ctrl+C is the editor's from here (the click went to the table).
                    ctx.memory_mut(|m| m.request_focus(edit_id));
                }
                let texts = t.texts();
                let mine = sel.filter(|s| s.table == k);
                let mut copied = false;
                hit.context_menu(|ui| {
                    if let Some(s) = mine {
                        if ui.button("Copy selection").clicked() {
                            ctx.copy_text(table_sel_text(&texts, &s));
                            copied = true;
                            ui.close_menu();
                        }
                    }
                    if ui.button("Copy table (markdown)").clicked() {
                        ctx.copy_text(f.text.chars().skip(first).take(last - first).collect());
                        copied = true;
                        ui.close_menu();
                    }
                    if ui.button("Copy as TSV (for spreadsheets)").clicked() {
                        ctx.copy_text(texts.iter().map(|row| row.join("\t")).collect::<Vec<_>>().join("\n"));
                        copied = true;
                        ui.close_menu();
                    }
                });
                if let Some(s) = mine {
                    let fill = theme::tint(ui.visuals().selection.bg_fill, 110);
                    for r in t.sel_rects(&s) {
                        back.push(egui::Shape::rect_filled(r, CornerRadius::ZERO, fill));
                    }
                    // Only while the editor has the keyboard: Ctrl+C in the
                    // terminal or another field is theirs.
                    if copy && has_keyboard {
                        ctx.copy_text(table_sel_text(&texts, &s));
                        copied = true;
                    }
                }
                if copied {
                    tab.copied_at = Some(std::time::Instant::now());
                }
            }
            ctx.memory_mut(|m| m.data.insert_temp(sel_id, sel));
        }
        ui.painter().set(bg, egui::Shape::Vec(back));
        if let Some(byte) = toggle {
            if let Some(c) = f.text.get(byte..byte + 1) {
                let new = if c == " " { "x" } else { " " };
                f.text.replace_range(byte..byte + 1, new);
                changed = true;
            }
        }
        if let Some(l) = goto {
            let idx: usize = f.text.split('\n').take(l.saturating_sub(1)).map(|s| s.chars().count() + 1).sum();
            ui.scroll_to_rect(at(idx), Some(Align::Center));
        }
    });
    changed
}

/// A rendered table on screen: where, its column borders' x and rows' y
/// (from its left / top), its rows' source, and each cell's text as laid out
/// and where.
pub(in crate::ui_panels) struct TableView {
    /// Which table of the document (the first is 0).
    no: usize,
    rect: egui::Rect,
    xs: Vec<f32>,
    ys: Vec<f32>,
    rows: Vec<(usize, usize)>,
    cells: Vec<Vec<(Arc<egui::Galley>, egui::Pos2)>>,
}

/// What is selected in a rendered table: from one (row, column, letter) to
/// another. Within one cell it is the letters between, unless `whole` (a
/// double click); across cells it is the block of cells between.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(in crate::ui_panels) struct TableSel {
    table: usize,
    from: (usize, usize, usize),
    to: (usize, usize, usize),
    whole: bool,
}

impl TableSel {
    /// Some letters of one cell, not cells.
    pub(in crate::ui_panels) fn within_cell(&self) -> bool {
        !self.whole && (self.from.0, self.from.1) == (self.to.0, self.to.1)
    }

    /// The block of cells: rows and columns, each first to last.
    pub(in crate::ui_panels) fn block(&self) -> ((usize, usize), (usize, usize)) {
        ((self.from.0.min(self.to.0), self.from.0.max(self.to.0)), (self.from.1.min(self.to.1), self.from.1.max(self.to.1)))
    }
}

impl TableView {
    /// The (row, column, letter) at a point; a point outside is taken to
    /// the nearest cell.
    pub(in crate::ui_panels) fn cell_at(&self, p: egui::Pos2) -> (usize, usize, usize) {
        let within = |edges: &[f32], v: f32| edges.windows(2).position(|w| v < w[1]).unwrap_or(edges.len().saturating_sub(2));
        let row = within(&self.ys, p.y - self.rect.top()).min(self.cells.len().saturating_sub(1));
        let col = within(&self.xs, p.x - self.rect.left());
        let letter = self.cells.get(row).and_then(|r| r.get(col)).map(|(g, at)| g.cursor_from_pos(p - *at).ccursor.index).unwrap_or(0);
        (row, col, letter)
    }

    pub(in crate::ui_panels) fn texts(&self) -> Vec<Vec<String>> {
        self.cells.iter().map(|row| row.iter().map(|(g, _)| g.text().to_string()).collect()).collect()
    }

    /// What to highlight for a selection: the letters' rows inside a cell,
    /// or the cells of a block.
    pub(in crate::ui_panels) fn sel_rects(&self, s: &TableSel) -> Vec<egui::Rect> {
        let mut out = Vec::new();
        if s.within_cell() {
            let Some((g, at)) = self.cells.get(s.from.0).and_then(|r| r.get(s.from.1)) else { return out };
            let (a, b) = (s.from.2.min(s.to.2), s.from.2.max(s.to.2));
            let mut seen = 0;
            for row in &g.rows {
                let n = row.char_count_excluding_newline();
                let (lo, hi) = (a.max(seen), b.min(seen + n));
                if lo < hi {
                    out.push(egui::Rect::from_min_max(pos2(at.x + row.x_offset(lo - seen), at.y + row.min_y()), pos2(at.x + row.x_offset(hi - seen), at.y + row.max_y())));
                }
                seen += row.char_count_including_newline();
            }
            return out;
        }
        let ((r0, r1), (c0, c1)) = s.block();
        for r in r0..=r1 {
            for c in c0..=c1 {
                if let (Some(y), Some(x)) = (self.ys.get(r..r + 2), self.xs.get(c..c + 2)) {
                    out.push(egui::Rect::from_min_max(self.rect.min + vec2(x[0], y[0]), self.rect.min + vec2(x[1], y[1])));
                }
            }
        }
        out
    }
}

/// What a selection in a table copies: some letters of a cell, a cell, or a
/// block of cells (rows on lines, cells tab-separated, as spreadsheets paste).
pub(in crate::ui_panels) fn table_sel_text(cells: &[Vec<String>], s: &TableSel) -> String {
    if s.within_cell() {
        let (a, b) = (s.from.2.min(s.to.2), s.from.2.max(s.to.2));
        return cells.get(s.from.0).and_then(|r| r.get(s.from.1)).map(|t| t.chars().skip(a).take(b - a).collect()).unwrap_or_default();
    }
    let ((r0, r1), (c0, c1)) = s.block();
    let single = (r0, c0) == (r1, c1);
    let cell = |r: usize, c: usize| cells.get(r).and_then(|row| row.get(c)).map(|t| if single { t.clone() } else { t.replace(['\t', '\n'], " ") }).unwrap_or_default();
    (r0..=r1).map(|r| (c0..=c1).map(|c| cell(r, c)).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}

/// What an editor tab holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TabKind {
    File,
    Memo,
    /// A diff (Git's).
    Git,
    /// A tool panel (Help, Settings…) opened in the editor.
    Tool,
}

impl TabKind {
    pub(crate) fn of(t: &EditorTab, f: &Document, memo_dir: &str) -> TabKind {
        if t.diff.is_some() {
            TabKind::Git
        } else if t.tool.is_some() {
            TabKind::Tool
        } else if f.host == "local" && f.path.starts_with(memo_dir) {
            TabKind::Memo
        } else {
            TabKind::File
        }
    }

    pub(in crate::ui_panels) fn icon(self) -> Icon {
        match self {
            TabKind::File => Icon::File,
            TabKind::Memo => Icon::Editor,
            TabKind::Git => Icon::Diff,
            TabKind::Tool => Icon::Maximize,
        }
    }

    pub(in crate::ui_panels) fn label(self) -> &'static str {
        match self {
            TabKind::File => "Files",
            TabKind::Memo => "Memos",
            TabKind::Git => "Git",
            TabKind::Tool => "Tools",
        }
    }

    /// The tab menu's item that closes every tab of this kind.
    pub(in crate::ui_panels) fn close_label(self) -> &'static str {
        match self {
            TabKind::File => "Close file tabs",
            TabKind::Memo => "Close memo tabs",
            TabKind::Git => "Close Git tabs",
            TabKind::Tool => "Close tool tabs",
        }
    }
}

/// A kind's heading in the Tabs list, with a × closing every tab of that
/// kind (`open` of them; none: no ×). True when it was clicked.
/// A tab's name: a memo's first line, a diff's file (with a delta), a
/// file's name.
pub(in crate::ui_panels) fn tab_name(t: &EditorTab, f: &Document, memo_dir: &str) -> String {
    match TabKind::of(t, f, memo_dir) {
        TabKind::Memo => memo_title(&f.text),
        TabKind::Git => t.diff.as_ref().map(|d| d.spec.label()).unwrap_or_default(),
        TabKind::Tool => t.tool.map(|t| t.title()).unwrap_or_default().to_string(),
        TabKind::File => f.path.rsplit('/').next().unwrap_or(&f.path).to_string(),
    }
}

/// All of where a tab's file is (its tooltip).
pub(in crate::ui_panels) fn tab_tip(t: &EditorTab, f: &Document) -> String {
    match (&t.diff, t.tool) {
        (Some(d), _) => format!("{}:{}  {}", f.host, d.top, d.spec.title()),
        (None, Some(tool)) => format!("{}, in the editor", tool.title()),
        (None, None) => format!("{}:{}", f.host, f.path),
    }
}

/// Whether the tab shows a picture, not text: an image, a PDF, an SVG not
/// turned to its source (one that is not text has none to turn to).
fn shows_picture(t: &crate::app::EditorTab, f: &crate::app::Document) -> bool {
    crate::media::is_image(&f.path) || crate::media::is_pdf(&f.path) || (crate::media::is_svg(&f.path) && (t.rich || f.binary))
}

impl App {
    /// The editor panel: its tabs, and the one shown.
    pub fn ui_editor(&mut self, ui: &mut Ui) {
        if self.win.editor.tabs.is_empty() {
            self.editor_empty(ui);
            return;
        }
        self.win.editor.active = self.win.editor.active.min(self.win.editor.tabs.len() - 1);
        self.editor_tabs(ui);
        if self.win.editor.tabs.is_empty() {
            return;
        }
        let idx = self.win.editor.active;
        // A diff's tab: the review view (crate::diffview), not a file.
        if self.win.editor.tabs[idx].diff.is_some() {
            self.ui_diff(ui, idx);
            return;
        }
        // A tool's: the tool (tools.rs).
        if let Some(t) = self.win.editor.tabs[idx].tool {
            self.ui_tool_tab(ui, t);
            return;
        }
        self.editor_file(ui, idx);
    }

    /// A file, under its toolbar: as a picture, a document or code.
    fn editor_file(&mut self, ui: &mut Ui, idx: usize) {
        let edit_id = self.editor_id(idx);
        let lsp_st = self.lsp_status(idx);
        let mut ask = toolbar::Asked::default();
        self.editor_toolbar(ui, idx, edit_id, lsp_st.as_ref(), &mut ask);
        if ask.delete {
            self.delete_memo(idx);
            return;
        }
        ui.separator();
        if ask.copy {
            self.editor_copy(ui, idx, edit_id);
        }
        if ui.memory(|m| m.has_focus(edit_id)) && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::S)) {
            ask.save = true;
        }
        self.editor_find(ui, idx, edit_id, ask.find);
        self.ui_conflict_bar(ui, idx);
        if ask.settings_changed {
            self.save_settings();
        }
        if let Some(d) = ask.lsp.take() {
            self.lsp_do(idx, d);
        }
        if !self.editor_picture(ui, idx, edit_id) {
            let (t, f) = (&self.win.editor.tabs[idx], self.tab_doc(idx).unwrap());
            if t.rich && md::is_markdown(&f.path) && !f.binary {
                self.editor_markdown(ui, idx, edit_id);
            } else {
                self.editor_code(ui, idx, edit_id, lsp_st.as_ref());
            }
            self.select_found(ui, edit_id);
        }
        if ask.save {
            self.win.actions.push(Action::Save(idx));
        }
        if ask.force {
            self.save_file(idx, true);
        }
        if ask.reload {
            self.reload_file(idx);
        }
    }

    /// An image, a PDF or an SVG, if it is one shown so.
    fn editor_picture(&mut self, ui: &mut Ui, idx: usize, edit_id: Id) -> bool {
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        if crate::media::is_image(&f.path) || crate::media::is_pdf(&f.path) {
            if let Some(bytes) = f.bytes.clone() {
                if crate::media::is_pdf(&f.path) {
                    crate::media::pdf_view(ui, &mut t.pdf, &f.path, &bytes);
                } else {
                    crate::media::image_view(ui, &mut t.image, &f.path, &bytes);
                }
                return true;
            }
        }
        // (Not read yet, or not readable, which is said above: no picture.)
        if crate::media::is_svg(&f.path) && shows_picture(t, f) {
            let source = f.bytes.clone();
            let source = source.as_ref().map_or(f.text.as_bytes(), |b| b.as_slice());
            if !source.is_empty() || !(f.loading || f.error.is_some()) {
                // Under it all: a click gives it the keyboard, as the text's.
                let area = ui.available_rect_before_wrap();
                if ui.interact(area, edit_id, egui::Sense::click()).clicked() {
                    ui.memory_mut(|m| m.request_focus(edit_id));
                }
                crate::svg::svg_view(ui, &mut t.svg, &f.path, source);
            }
            return true;
        }
        false
    }

    fn editor_markdown(&mut self, ui: &mut Ui, idx: usize, edit_id: Id) {
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        let readonly = f.loading;
        let goto = t.goto.take();
        let size = self.model.settings.font_size + 0.5;
        let cache_dir = self.model.data.path("cache/mermaid");
        let breaks = self.model.settings.markdown_breaks;
        let renderer = self.model.settings.mermaid.clone();
        let changed = markdown_body(ui, f, t, edit_id, size, breaks, &renderer, readonly, goto, &cache_dir);
        if changed && !f.scratch {
            f.dirty = true;
        }
        // Typing again: the "✓ saved" / "✓ copied" of before no longer holds.
        if changed {
            f.saved_at = None;
            t.copied_at = None;
        }
    }

    /// A match picked in the find bar: select it.
    fn select_found(&mut self, ui: &Ui, edit_id: Id) {
        if let Some((a, b)) = self.win.editor.select.take() {
            let mut st = TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
            st.store(ui.ctx(), edit_id);
        }
    }

    // ---- overlays -----------------------------------------------------------------------

    /// A file with conflict blocks in it (a merge's, a rebase's): a bar to
    /// go from one to the next and put each back as one side, the other or
    /// both (the file then saved as any edit, and marked resolved in the
    /// Git tab).
    pub(in crate::ui_panels) fn ui_conflict_bar(&mut self, ui: &mut Ui, idx: usize) {
        use weft_core::conflict::{self, Pick};
        let t = &mut self.win.editor.tabs[idx];
        let f = &mut self.model.docs[t.doc];
        // (A big file is not looked through each frame.)
        if f.binary || f.text.len() > 4 << 20 || !f.text.contains("<<<<<<<") {
            return;
        }
        let blocks = conflict::blocks(&f.text);
        if blocks.is_empty() {
            return;
        }
        let edit_id = crate::app::editor_id(self.win.win_no, idx, &f.path);
        let can = !t.read;
        let cur_id = Id::new(("conflict-cur", &f.host, &f.path));
        let n = blocks.len();
        let mut cur = ui.data(|d| d.get_temp::<usize>(cur_id)).unwrap_or(0).min(n - 1);
        let mut go = false;
        let mut pick = None;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(format!("\u{26a0} {n} conflict{}", if n == 1 { "" } else { "s" })).size(12.0).strong().color(theme::warn()));
            if ui.small_button("\u{2191}").on_hover_text("the conflict before").clicked() {
                cur = (cur + n - 1) % n;
                go = true;
            }
            if ui.small_button("\u{2193}").on_hover_text("the next conflict").clicked() {
                cur = (cur + 1) % n;
                go = true;
            }
            ui.label(RichText::new(format!("{} of {n}", cur + 1)).size(11.5).color(theme::text_dim()));
            let b = &blocks[cur];
            let name = |s: &str, or: &str| if s.is_empty() { or.to_string() } else { s.chars().take(24).collect() };
            let tip_off = "the file is open read-only";
            if ui.add_enabled(can, egui::Button::new(format!("Use ours ({})", name(&b.ours_name, "ours"))).small()).on_disabled_hover_text(tip_off).on_hover_text("this conflict: the lines between <<<<<<< and ======= (in a rebase: the branch rebased onto)").clicked() {
                pick = Some(Pick::Ours);
            }
            if ui.add_enabled(can, egui::Button::new(format!("Use theirs ({})", name(&b.theirs_name, "theirs"))).small()).on_disabled_hover_text(tip_off).on_hover_text("this conflict: the lines between ======= and >>>>>>> (in a rebase: the commit being put on)").clicked() {
                pick = Some(Pick::Theirs);
            }
            if ui.add_enabled(can, egui::Button::new("Use both").small()).on_disabled_hover_text(tip_off).on_hover_text("this conflict: ours, then theirs").clicked() {
                pick = Some(Pick::Both);
            }
            ui.label(RichText::new("then save, and + in the Git tab").size(11.0).color(theme::text_faint()));
        });
        if let Some(p) = pick {
            let b = &blocks[cur];
            // Ctrl+Z in the file brings back the text from before (as a replace).
            let mut st = TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
            let mut undoer = st.undoer();
            let range = st.cursor.char_range().unwrap_or_else(|| egui::text::CCursorRange::one(egui::text::CCursor::new(0)));
            undoer.add_undo(&(range, f.text.clone()));
            st.set_undoer(undoer);
            st.store(ui.ctx(), edit_id);
            f.text = conflict::resolve(&f.text, b, p);
            if !f.scratch {
                f.dirty = true;
            }
            // (The next one is at this place now.)
            go = cur < n - 1;
        }
        if go {
            if let Some(b) = conflict::blocks(&f.text).get(cur) {
                t.goto = Some(editfind::line_of(&f.text, b.all.start));
            }
        }
        ui.data_mut(|d| d.insert_temp(cur_id, cur));
    }
}

#[cfg(test)]
mod tests {
    use crate::app::memo_title;

    #[test]
    fn a_table_selection_copies_letters_a_cell_or_a_block() {
        use super::{table_sel_text, TableSel};
        let cells: Vec<Vec<String>> = [["name", "size"], ["weft.exe", "12 MB"], ["notes.md", "3 KB"]].iter().map(|r| r.iter().map(|s| s.to_string()).collect()).collect();
        let sel = |from, to, whole| TableSel { table: 0, from, to, whole };
        // Letters of one cell, either direction.
        assert_eq!(table_sel_text(&cells, &sel((1, 0, 0), (1, 0, 4), false)), "weft");
        assert_eq!(table_sel_text(&cells, &sel((1, 0, 8), (1, 0, 5), false)), "exe");
        // A double-clicked cell.
        assert_eq!(table_sel_text(&cells, &sel((2, 1, 2), (2, 1, 2), true)), "3 KB");
        // A block, dragged from any corner; the letters no longer matter.
        assert_eq!(table_sel_text(&cells, &sel((1, 0, 3), (2, 1, 1), false)), "weft.exe\t12 MB\nnotes.md\t3 KB");
        assert_eq!(table_sel_text(&cells, &sel((2, 1, 0), (1, 0, 0), false)), "weft.exe\t12 MB\nnotes.md\t3 KB");
        // One column, one row.
        assert_eq!(table_sel_text(&cells, &sel((0, 1, 0), (2, 1, 0), false)), "size\n12 MB\n3 KB");
        assert_eq!(table_sel_text(&cells, &sel((0, 0, 0), (0, 1, 0), false)), "name\tsize");
    }

    #[test]
    fn memo_tab_is_named_after_the_first_line() {
        assert_eq!(memo_title(""), "new memo");
        assert_eq!(memo_title("\n  \n## 회의 메모  \n본문"), "회의 메모");
        assert_eq!(memo_title("- [ ] buy milk"), "[ ] buy milk");
        assert_eq!(memo_title("> quoted"), "quoted");
        assert_eq!(memo_title(&"가".repeat(30)), format!("{}…", "가".repeat(24)));
    }

    /// A memo edited, saved by itself, edited and saved again: never "changed
    /// on disk, overwrite?" (its own write used to look like someone else's).
    #[test]
    fn memos_never_conflict_with_their_own_saves() {
        let dir = std::env::temp_dir().join(format!("weft-memo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut app = crate::app::App::new_in(egui::Context::default(), crate::host::DataDir::at(&dir));
        // An existing memo opened from the list (it is read, with its time).
        let path = format!("{}/memo-test.md", app.memo_dir());
        std::fs::create_dir_all(app.memo_dir()).unwrap();
        std::fs::write(&path, "# old").unwrap();
        app.open_file("local", &path, 1);
        // Read by the local backend's thread: a moment later.
        let asked = std::time::Instant::now();
        while asked.elapsed().as_secs() < 5 && !app.win.editor.tabs.iter().map(|t| &app.model.docs[t.doc]).any(|f| f.path == path && f.mtime.is_some()) {
            app.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let i = app.win.editor.tabs.iter().map(|t| &app.model.docs[t.doc]).position(|f| f.path == path).unwrap();
        assert!(app.model.docs[app.win.editor.tabs[i].doc].mtime.is_some(), "opened with its time");
        for (k, text) in ["# first", "# first\nmore", "# first\nmore\nand more"].iter().enumerate() {
            // The file system's clock is coarse: make each write land later.
            std::thread::sleep(std::time::Duration::from_millis(30));
            app.model.docs[app.win.editor.tabs[i].doc].text = text.to_string();
            app.model.docs[app.win.editor.tabs[i].doc].dirty = true;
            if k % 2 == 0 {
                app.flush_memos();
            } else {
                app.save_file(i, false);
            }
            for _ in 0..5 {
                app.poll();
            }
            let f = app.tab_doc(i).unwrap();
            assert!(!f.conflict && !f.dirty, "write {k}: conflict {} dirty {}", f.conflict, f.dirty);
            assert_eq!(std::fs::read_to_string(&f.path).unwrap(), *text);
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
