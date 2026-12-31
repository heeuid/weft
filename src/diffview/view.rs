//! A diff tab as shown: its bars, the scrolled rows (`rows`), and what was
//! asked of them done.

use super::rows::{Held, Rows};
use super::*;

/// What was asked in the view this frame.
#[derive(Default)]
pub(super) struct Ask {
    pub reload: bool,
    pub find: bool,
    /// A file and line to open.
    pub open: Option<(String, usize)>,
    /// What a press asked for: (act, the hunks and lines: None all).
    pub todo: Option<(PartAct, Vec<HunkPick>)>,
    /// Lines clicked: (row, its lines, with Shift).
    pub clicks: Vec<(usize, Vec<LineAt>, bool)>,
    /// A hunk's button: (act, file, hunk, only the lines picked, its name).
    pub hunk: Option<(PartAct, usize, usize, bool, String)>,
}

impl App {
    /// The diff tab at `idx`.
    pub fn ui_diff(&mut self, ui: &mut Ui, idx: usize) {
        let mut prefs = self.model.settings.diff;
        let before = prefs;
        let font = FontId::monospace((self.model.settings.font_size - 1.0).max(9.0));
        let host = self.model.docs[self.win.editor.tabs[idx].doc].host.clone();
        // Its work tree's state kept asked for while it shows (the Git tab
        // may not be open): a change there asks it again.
        if let Some((top, true)) = self.win.editor.tabs[idx].diff.as_ref().map(|d| (d.top.clone(), d.spec.live())) {
            let _ = self.git_status_at(&host, &top);
        }
        if self.win.editor.tabs[idx].diff.as_ref().is_some_and(|d| !d.loading && d.asked_with != (prefs.whole_file, prefs.ignore_space)) {
            self.ask_diff(idx);
        }
        if self.win.editor.tabs[idx].diff.as_ref().is_some_and(|d| d.spec.is_blame()) {
            self.ui_blame(ui, idx);
            return;
        }
        // (Not while git runs there, nor from lines git has not shown yet.)
        let busy = self.win.editor.tabs[idx].diff.as_ref().and_then(|d| self.git_busy(&host, &d.top).or_else(|| d.stale.then(|| "reading the diff again".to_string())));
        // Copy's keys: the text selected copied while the view has the keyboard.
        let copy_keys: Vec<(crate::ui_panels::Cmd, Vec<crate::keys::Shortcut>)> = self.model.keys.map.iter().filter(|(c, _)| matches!(c, crate::ui_panels::Cmd::Copy)).cloned().collect();
        let copy_label = copy_keys.first().and_then(|(_, k)| k.first()).map(|s| s.label()).unwrap_or_default();
        // Two editor panels may show this tab: the keyboard, the find bar,
        // a selection being made and the view held belong to the focused
        // one (as the editor's find does), the other only shows it.
        let mine = self.win.drawing.region != crate::app::Region::Editor || self.win.drawing.n == self.win.editor_focus;
        let Some(d) = self.win.editor.tabs[idx].diff.as_mut() else { return };
        d.build(prefs);
        let view_id = view_field(d.id);
        let q_id = find_field(d.id);
        let (in_view, in_find) = ui.memory(|m| (mine && m.has_focus(view_id), mine && m.has_focus(q_id)));
        let mut copy: Option<String> = None;
        if in_view && key_pressed(ui, &copy_keys) {
            copy = d.sel_text();
        }
        let mut ask = Ask {
            // Find: Ctrl+F (⌘F on a Mac) in the view or its find field.
            find: (in_view || in_find) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F)),
            ..Default::default()
        };
        let (acts, part_off) = part_acts(d, prefs);
        if d.armed.as_ref().is_some_and(|(_, t)| t.elapsed() >= ARMED) {
            d.armed = None;
        }
        if d.armed.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        tool_bar(ui, d, &host, &mut prefs, &mut ask);
        if !acts.is_empty() && !d.picked.is_empty() {
            picked_bar(ui, d, acts, busy.as_deref(), &mut ask);
        }
        if let Some(why) = part_off {
            ui.label(RichText::new(why).size(11.5).color(theme::text_faint()));
        }
        let (mut find, nav) = find_bar(ui, d, (mine, in_view, in_find), q_id, ask.find);
        if in_view {
            // The arrows scroll the view (egui moves the keyboard to the
            // next widget on them otherwise, and Space would press it).
            let escape = find.is_some();
            ui.memory_mut(|m| m.set_focus_lock_filter(view_id, egui::EventFilter { vertical_arrows: true, horizontal_arrows: true, escape, ..Default::default() }));
        }
        // Next / Previous change (F7 / Shift+F7: the commands).
        let step = if mine { std::mem::take(&mut d.step) } else { 0 };
        if step != 0 && !d.changes.is_empty() {
            let n = d.changes.len();
            d.cur = if step > 0 { (d.cur + 1) % n } else { (d.cur + n - 1) % n };
            d.jump = d.changes.get(d.cur).copied();
        }
        if let Some(e) = &d.error {
            ui.colored_label(theme::error(), e);
        }
        if d.cut {
            ui.label(RichText::new("git printed more than can be shown: only the first part is here").size(11.5).color(theme::warn()));
        }
        ui.separator();
        if d.files.is_empty() && !d.loading && d.error.is_none() {
            ui.label(RichText::new("no changes").color(theme::text_faint()));
        }
        let row_h = ui.fonts(|f| f.row_height(&font)) + 2.0;
        let cw = crate::widgets::text_width(ui.painter(), "M", font.clone());
        let num_w = cw * 6.0;
        let text_w = (d.longest as f32 + 2.0) * cw;
        let side = prefs.side_by_side;
        // Side by side: each side half the view (a long line cut at its
        // edge, all of it on hover); inline: as wide as the longest line.
        let total_w = if side { ui.available_width().max(2.0 * (num_w + 12.0 * cw) + cw) } else { 2.0 * num_w + 2.0 * cw + text_w };
        let jump_x = find.as_mut().and_then(|f| {
            let text_x = (!side).then_some(2.0 * num_w + 2.0 * cw);
            to_match(ui, d, f, nav, row_h, cw, text_x)
        });
        let mut area = ScrollArea::both().id_salt(("diff", d.id)).auto_shrink([false, false]);
        if let Some(r) = d.jump.take_if(|_| mine) {
            area = area.vertical_scroll_offset((r as f32 * row_h - 3.0 * row_h).max(0.0));
        }
        if let Some(x) = jump_x {
            area = area.horizontal_scroll_offset(x);
        }
        // A drag selects text, or moves the view as a scroll area's does.
        let sense = if prefs.drag_scrolls { Sense::click() } else { Sense::click_and_drag() };
        let mut held = Held { sel: d.sel, dragging: d.dragging, panning: d.panning, menu_at: d.menu_at, ..Default::default() };
        let hits: &[Hit] = find.as_ref().map(|f| f.hits()).unwrap_or(&[]);
        let hit_cur = find.as_ref().map(|f| f.cur);
        // No space between rows: each is row_h high, and a jump lands
        // where it was asked (the default spacing added 3 px a row).
        ui.spacing_mut().item_spacing.y = 0.0;
        let shown = area.show_rows(ui, row_h, d.rows.len(), |ui, range| {
            let w = ui.available_width().max(total_w);
            let rows = Rows { d, font: &font, ctx: ui.ctx().clone(), acts, hits, hit_cur, side, mine, sense, copy_label: &copy_label, cw, row_h, num_w, w, x0: ui.cursor().left(), top0: ui.cursor().top(), first_row: range.start };
            rows.show(ui, range, in_view, busy.is_some(), &mut held, &mut ask);
        });
        // The view takes the keyboard when pressed (Ctrl+C, Ctrl+F there).
        // (Again after a menu item: its press took the keyboard away.)
        if mine {
            ui.interact(shown.inner_rect, view_id, Sense::focusable_noninteractive());
            if held.pressed || held.menu_copy || held.menu_line.is_some() {
                ui.memory_mut(|m| m.request_focus(view_id));
            }
            (d.sel, d.dragging, d.panning, d.menu_at, d.find) = (held.sel, held.dragging, held.panning, held.menu_at, find);
        }
        if held.menu_copy {
            copy = d.sel_text();
        } else if let Some((r, s)) = held.menu_line {
            copy = d.line_text(r, s);
        }
        if let Some(t) = copy.filter(|t| !t.is_empty()) {
            ui.ctx().copy_text(t);
        }
        let picked_now: Vec<(usize, usize, usize)> = d.picked.iter().copied().collect();
        for (at, lines, shift) in ask.clicks {
            pick(d, at, &lines, shift);
        }
        if let Some((a, fi, hi, some, what)) = ask.hunk {
            if a == PartAct::Discard && d.armed.as_ref().is_none_or(|(w, _)| *w != what) {
                d.armed = Some((what, Instant::now()));
            } else {
                d.armed = None;
                let lines = some.then(|| picked_now.iter().filter(|p| (p.0, p.1) == (fi, hi)).map(|p| p.2).collect());
                ask.todo = Some((a, vec![(fi, hi, lines)]));
            }
        }
        let (apply, no_patch) = ask.todo.map(|(a, picks)| patch_of(d, a, &picks)).unwrap_or_default();
        let top = d.top.clone();
        if prefs != before {
            let again = prefs.whole_file != before.whole_file || prefs.ignore_space != before.ignore_space;
            self.model.settings.diff = prefs;
            self.save_settings();
            if again {
                ask.reload = true;
            }
        }
        if ask.reload {
            self.ask_diff(idx);
        }
        if let Some((path, line)) = ask.open {
            self.open_file(&host, &format!("{}/{}", top.trim_end_matches('/'), path), line);
        }
        if let Some((what, args, patch)) = apply {
            self.git_command_input(&host, &top, &what, args, patch);
        }
        if let Some(why) = no_patch {
            self.toast(why, crate::app::ToastKind::Info);
        }
    }
}

/// Was one of these keys pressed (taken from the frame's events)?
fn key_pressed(ui: &Ui, keys: &[(crate::ui_panels::Cmd, Vec<crate::keys::Shortcut>)]) -> bool {
    ui.input_mut(|i| {
        let mods = i.modifiers;
        let mut hit = false;
        i.events.retain(|e| {
            let key = match e {
                egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                egui::Event::Copy => crate::keys::clipboard_key(e, mods),
                _ => None,
            };
            let is = key.and_then(|(k, m)| crate::keys::lookup(keys, k, m, |_| true)).is_some();
            hit |= is;
            !is
        });
        hit
    })
}

/// What can be done with its hunks and lines: a work tree's staged
/// (unstaged, discarded) here; else why not. Not with spaces ignored (the
/// patch would not be the file's), nor a diff cut short.
fn part_acts(d: &DiffDoc, prefs: DiffPrefs) -> (&'static [PartAct], Option<&'static str>) {
    let acts: &'static [PartAct] = match d.spec {
        DiffSpec::Work(_) => &[PartAct::Stage, PartAct::Discard],
        DiffSpec::Staged(_) => &[PartAct::Unstage],
        _ => &[],
    };
    let part_off = if acts.is_empty() {
        None
    } else if prefs.ignore_space || d.asked_with.1 {
        Some("lines are staged here with \u{201c}ignore whitespace\u{201d} off")
    } else if d.files.iter().any(gitdiff::not_utf8) {
        Some("lines are not staged here from a file not in UTF-8: stage the whole file in the Git tab")
    } else if d.cut {
        Some("too long to stage lines here: stage the whole file in the Git tab")
    } else {
        None
    };
    (if part_off.is_some() { &[] } else { acts }, part_off)
}

/// Where it is, how it is shown, from change to change, how much changed.
fn tool_bar(ui: &mut Ui, d: &mut DiffDoc, host: &str, prefs: &mut DiffPrefs, ask: &mut Ask) {
    ui.horizontal_wrapped(|ui| {
        ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, crate::ui_panels::host_color(host));
        ui.add_space(12.0);
        ui.label(RichText::new(format!("{host}  {}", weft_core::shown(&d.top))).size(11.5).color(theme::text_faint()));
    });
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(!prefs.side_by_side, RichText::new("Inline").size(12.5)).on_hover_text("removed and added lines one after the other").clicked() {
            prefs.side_by_side = false;
        }
        if ui.selectable_label(prefs.side_by_side, RichText::new("Side by side").size(12.5)).on_hover_text("the old on the left, the new on the right").clicked() {
            prefs.side_by_side = true;
        }
        if !prefs.side_by_side {
            ui.checkbox(&mut prefs.one_line, RichText::new("changed line as one").size(12.0)).on_hover_text("a changed line once: what went struck out, what came marked");
        }
        ui.checkbox(&mut prefs.whole_file, RichText::new("whole file").size(12.0)).on_hover_text("all of the file, not only a few lines around each change");
        ui.checkbox(&mut prefs.ignore_space, RichText::new("ignore whitespace").size(12.0)).on_hover_text("changes in spaces and indents left out (git diff -w)");
        ui.checkbox(&mut prefs.drag_scrolls, RichText::new("drag scrolls").size(12.0)).on_hover_text("a drag moves the view (no text selected); off: a drag selects text. A middle-button drag moves it either way");
    });
    // From change to change, and how much changed.
    ui.horizontal_wrapped(|ui| {
        let n = d.changes.len();
        if ui.add_enabled(n > 0, egui::Button::new("↑").small()).on_hover_text("the change before (Shift+F7)").clicked() {
            d.cur = (d.cur + n - 1) % n.max(1);
            d.jump = d.changes.get(d.cur).copied();
        }
        if ui.add_enabled(n > 0, egui::Button::new("↓").small()).on_hover_text("the next change (F7)").clicked() {
            d.cur = (d.cur + 1) % n.max(1);
            d.jump = d.changes.get(d.cur).copied();
        }
        if n > 0 {
            ui.label(RichText::new(format!("change {} of {n}", d.cur + 1)).size(11.5).color(theme::text_dim()));
        }
        if ui.small_button("Reload").on_hover_text("ask git again").clicked() {
            ask.reload = true;
        }
        if ui.small_button("Find").on_hover_text(if cfg!(target_os = "macos") { "find in it (⌘F)" } else { "find in it (Ctrl+F)" }).clicked() {
            ask.find = true;
        }
        ui.checkbox(&mut d.keep, RichText::new("keep open").size(12.0)).on_hover_text("a click on another file in the Git tab opens another tab (else it shows that file here)");
        let (a, r) = d.counts();
        ui.label(RichText::new(format!("{} file{} · ", d.files.len(), if d.files.len() == 1 { "" } else { "s" })).size(11.5).color(theme::text_dim()));
        ui.label(RichText::new(format!("+{a}")).size(11.5).color(theme::ansi(2)));
        ui.label(RichText::new(format!("−{r}")).size(11.5).color(theme::ansi(1)));
        // (Its room kept: on a line of its own in a narrow panel, it moved
        // the buttons below from under the pointer each time it came.)
        ui.add_visible(d.loading, egui::Spinner::new());
    });
}

/// The lines picked: staged (unstaged, discarded) at once.
fn picked_bar(ui: &mut Ui, d: &mut DiffDoc, acts: &[PartAct], busy: Option<&str>, ask: &mut Ask) {
    ui.horizontal_wrapped(|ui| {
        let n = d.picked.len();
        ui.label(RichText::new(format!("{n} line{} picked", if n == 1 { "" } else { "s" })).size(11.5).color(theme::accent()));
        for &a in acts {
            let what = "discard picked".to_string();
            let label = match a {
                PartAct::Discard if d.armed.as_ref().is_some_and(|(w, _)| *w == what) => "Discard them: press again".to_string(),
                PartAct::Discard => "Discard them\u{2026}".to_string(),
                a => format!("{} them", a.word()),
            };
            let b = egui::Button::new(RichText::new(label).size(11.5).color(if a == PartAct::Discard { theme::error() } else { theme::text() })).small();
            let tip = if a == PartAct::Discard { "their changes in the file are lost (a second press)" } else { "only these lines' changes" };
            if ui.add_enabled(busy.is_none(), b).on_hover_text(tip).on_disabled_hover_text(busy.map(|b| format!("{b} is still running")).unwrap_or_default()).clicked() {
                if a == PartAct::Discard && d.armed.as_ref().is_none_or(|(w, _)| *w != what) {
                    d.armed = Some((what, Instant::now()));
                } else {
                    d.armed = None;
                    let mut by: std::collections::BTreeMap<(usize, usize), Vec<usize>> = Default::default();
                    for &(fi, hi, li) in &d.picked {
                        by.entry((fi, hi)).or_default().push(li);
                    }
                    ask.todo = Some((a, by.into_iter().map(|((fi, hi), l)| (fi, hi, Some(l))).collect()));
                }
            }
        }
        if ui.small_button("clear").on_hover_text("none picked").clicked() {
            (d.picked, d.anchor) = (BTreeSet::new(), None);
        }
    });
}

/// The find bar: what it finds marked, ↑ ↓ (Enter, Shift+Enter, F3,
/// Shift+F3) from one to the next; opened from a one-line selection. With
/// where to go: 1 the next match, -1 the one before, 2 the current one.
fn find_bar(ui: &mut Ui, d: &mut DiffDoc, (mine, in_view, in_find): (bool, bool, bool), q_id: egui::Id, open: bool) -> (Option<DiffFind>, i32) {
    let mut find = if mine { d.find.take() } else { None };
    let mut nav: i32 = 0;
    if open {
        let one = d.sel_text().filter(|s| !s.is_empty() && !s.contains('\n'));
        let f = find.get_or_insert_with(|| DiffFind { query: d.found_last.clone(), ..Default::default() });
        if let Some(s) = one {
            f.query = s;
        }
        (f.focus, f.seek) = (true, true);
        nav = 2;
    }
    let mut close = false;
    if let Some(f) = find.as_mut() {
        let shift = ui.input(|i| i.modifiers.shift);
        if in_view || in_find {
            // (Shift+F3 first: F3 alone takes it with Shift held too.)
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F3)) {
                nav = -1;
            } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F3)) {
                nav = 1;
            }
        }
        let view: &DiffDoc = d;
        ui.horizontal_wrapped(|ui| {
            let q = crate::widgets::field(ui, egui::TextEdit::singleline(&mut f.query).id(q_id).hint_text("find…").desired_width(220.0));
            if std::mem::take(&mut f.focus) {
                crate::widgets::focus_all(ui, &q, f.query.chars().count());
            }
            if q.changed() {
                f.seek = true;
                nav = 2;
            }
            if q.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                nav = if shift { -1 } else { 1 };
                q.request_focus();
            }
            // Esc takes the focus first (egui, before the frame).
            if (q.has_focus() || q.lost_focus()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                close = true;
            }
            f.refresh(view);
            let n = f.hits().len();
            if n > 0 {
                ui.label(RichText::new(format!("{}/{n}", f.cur + 1)).size(11.5).color(theme::text_dim()));
            } else if !f.query.is_empty() {
                ui.label(RichText::new("no match").size(11.5).color(theme::warn()));
            }
            if ui.add_enabled(n > 0, egui::Button::new("↑").small()).on_hover_text("previous (Shift+Enter, Shift+F3)").clicked() {
                nav = -1;
            }
            if ui.add_enabled(n > 0, egui::Button::new("↓").small()).on_hover_text("next (Enter, F3)").clicked() {
                nav = 1;
            }
            if crate::icons::button(ui, crate::icons::Icon::Cross, "close (Esc)").clicked() {
                close = true;
            }
        });
    }
    // Esc in the view with the bar open: the bar closed (the view kept
    // the keyboard: its lock below).
    if in_view && find.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        close = true;
    }
    if close {
        if let Some(f) = find.take() {
            d.found_last = f.query;
        }
    }
    (find, nav)
}

/// To the match asked for: its row, and inline (`text_x`: where the text
/// starts) its place in a long line, returned.
fn to_match(ui: &Ui, d: &mut DiffDoc, f: &mut DiffFind, mut nav: i32, row_h: f32, cw: f32, text_x: Option<f32>) -> Option<f32> {
    let mut jump_x = None;
    let n = f.hits().len();
    if std::mem::take(&mut f.seek) && n > 0 {
        // (The view's scroll, as egui keeps it for the area below.)
        // (id_salt makes an Id of the salt first.)
        let top = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(egui::Id::new(("diff", d.id)))).map_or(0, |s| (s.offset.y / row_h).ceil() as usize);
        // (Row, side, character: the hits' order, side by side too.)
        let from = d.sel.map_or((top, 0, 0), |s| (s.span().0 .0, s.side, s.span().0 .1));
        f.cur = crate::editfind::first_from(f.hits().iter().map(|h| (h.0, h.1, h.2)), from);
        nav = 2;
    }
    if n > 0 && nav != 0 {
        f.cur = match nav {
            1 => (f.cur + 1) % n,
            -1 => (f.cur + n - 1) % n,
            _ => f.cur.min(n - 1),
        };
        let (r, s, a, _) = f.hits()[f.cur];
        d.jump = Some(r);
        if let Some(text_x) = text_x {
            let x = text_x + d.cells(r, s).map_or(0, |c| col_of(&c, a)) as f32 * cw;
            let room = ui.available_width();
            jump_x = Some(if x + 8.0 * cw > room { x - room / 2.0 } else { 0.0 });
        }
    }
    jump_x
}

/// A line clicked: picked (again: let go); with Shift, the run from
/// the one clicked before (in its hunk): the rows between, all their
/// lines (a row as shown is both its lines, or none).
fn pick(d: &mut DiffDoc, at: usize, lines: &[LineAt], shift: bool) {
    let Some(&first) = lines.first() else { return };
    match d.anchor.filter(|&a| shift && d.row_lines(a).first().is_some_and(|l| (l.0, l.1) == (first.0, first.1))) {
        Some(a) => {
            for r in a.min(at)..=a.max(at) {
                for l in d.row_lines(r) {
                    if (l.0, l.1) == (first.0, first.1) {
                        d.picked.insert(l);
                    }
                }
            }
        }
        None => {
            if lines.iter().all(|l| d.picked.contains(l)) {
                for l in lines {
                    d.picked.remove(l);
                }
            } else {
                d.picked.extend(lines.iter().copied());
            }
            d.anchor = Some(at);
        }
    }
}

/// For git: what is done, its arguments, the patch.
type Patch = (String, Vec<String>, String);

/// The patch of what was asked, for git apply; or why there is none.
fn patch_of(d: &mut DiffDoc, a: PartAct, picks: &[HunkPick]) -> (Option<Patch>, Option<String>) {
    let (mut apply, mut no_patch) = (None, None);
    let mut patch = String::new();
    let mut n_lines = 0;
    let mut refused = false;
    for fi in picks.iter().map(|p| p.0).collect::<BTreeSet<_>>() {
        let of: Vec<(usize, Option<&[usize]>)> = picks.iter().filter(|p| p.0 == fi).map(|p| (p.1, p.2.as_deref())).collect();
        n_lines += of.iter().map(|(_, l)| l.map_or(0, |l| l.len())).sum::<usize>();
        match d.files.get(fi).and_then(|f| gitdiff::patch(f, &of, a != PartAct::Stage)) {
            Some(p) => patch.push_str(&p),
            None => refused = true,
        }
    }
    if refused {
        // (The file's last line, with no line end, kept as it is
        // with a line after it: git would join the two.)
        patch.clear();
        no_patch = Some(format!("{}: pick the change of the file's last line too (it has no line end), or the whole hunk", a.word()));
    }
    if !patch.is_empty() {
        let what = if n_lines > 0 { format!("{} {n_lines} line{}", a.word().to_lowercase(), if n_lines == 1 { "" } else { "s" }) } else { format!("{} hunk", a.word().to_lowercase()) };
        apply = Some((what, a.args(), patch));
        (d.picked, d.anchor, d.stale, d.stale_at) = (BTreeSet::new(), None, true, None);
    }
    (apply, no_patch)
}
