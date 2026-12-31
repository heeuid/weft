//! Inline GUI widgets drawn over the rows their text fallback occupies.
//! Row height equals the terminal line height, so a widget reads as an
//! "upgraded" version of the text underneath rather than a floating window.

use crate::app::{Action, InlineWidget, WidgetKind};
use crate::host::sh_quote;
use crate::icons::{self, Icon};
use crate::theme;
use egui::{pos2, vec2, Align2, CornerRadius, FontId, Id, Rect, Sense, Stroke, Ui};
use std::cmp::Ordering;

/// A text field with the menu text fields have on a right click (Cut,
/// Copy, Paste, Select all), as every OS's: egui's own has none.
pub fn field(ui: &mut Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    let out = edit.show(ui);
    keep_selection(ui, &out, false);
    field_menu(&out, true, false);
    out.response
}

/// What a list's search field did this frame.
pub struct ListField {
    pub response: egui::Response,
    /// The chosen row moved (by a key, or to the first as typed): to be
    /// scrolled into view.
    pub moved: bool,
    /// Enter, with a row to take.
    pub enter: bool,
}

/// A search field over a list (History, help, memos, tabs, fonts,
/// branches): focused when it appears if `on_appear` (a window or menu
/// just opened) or when asked (`focus_later`), what is in it selected to
/// type over; while it has the keyboard Up and Down, Page Up and Page Down
/// move the chosen row `sel` and Enter takes it, the field keeping the
/// keyboard, as VS Code's quick open and the palette; what is typed
/// starts the choice again at the first row. `len`: the rows (usize::MAX
/// when counted after the field: `sel` fitted to them then).
#[allow(clippy::too_many_arguments)]
pub fn list_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32, id: Id, on_appear: bool, sel: &mut usize, len: usize) -> ListField {
    let ctx = ui.ctx().clone();
    let pass = ctx.cumulative_pass_nr();
    let last: Option<u64> = ctx.data(|d| d.get_temp(id.with("last")));
    ctx.data_mut(|d| d.insert_temp(id.with("last"), pass));
    let asked = ctx.data_mut(|d| d.remove_temp::<bool>(id.with("focus"))).unwrap_or(false);
    let appeared = on_appear && last.is_none_or(|l| l + 1 < pass);
    let (mut moved, mut enter) = (false, false);
    if len > 0 && ui.memory(|m| m.has_focus(id)) {
        let key = |k: egui::Key| crate::ui_term::take_key(ui, k, |m| m.is_none());
        let at = *sel as isize;
        let to = if key(egui::Key::ArrowDown) {
            at + 1
        } else if key(egui::Key::ArrowUp) {
            at - 1
        } else if key(egui::Key::PageDown) {
            at + 10
        } else if key(egui::Key::PageUp) {
            at - 10
        } else {
            at
        };
        if to != at {
            // (len may be "not counted yet": usize::MAX.)
            *sel = to.clamp(0, len.saturating_sub(1).min(isize::MAX as usize) as isize) as usize;
            moved = true;
        }
        enter = key(egui::Key::Enter);
    }
    let response = field(ui, egui::TextEdit::singleline(text).id(id).hint_text(hint).desired_width(width));
    if appeared || asked {
        focus_all(ui, &response, text.chars().count());
        // Opened again: from the first row (not where it was left).
        *sel = 0;
    }
    if response.changed() {
        *sel = 0;
        moved = true;
    }
    *sel = (*sel).min(len.saturating_sub(1));
    ListField { response, moved, enter: enter && len > 0 }
}

/// The list field `id` takes the keyboard the next time it is drawn (a
/// command that shows it: Ctrl+Shift+H for History).
pub fn focus_later(ctx: &egui::Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id.with("focus"), true));
}

/// A list's rows drawn by `show_rows` (only those in view), the chosen one
/// `sel` brought into view when it `moved`: where the area must be
/// scrolled to, from where it is (`row`: a row's height, spacing and all).
pub fn rows_in_view(ui: &Ui, area: egui::ScrollArea, salt: &str, row: f32, view: f32, sel: usize, moved: bool) -> egui::ScrollArea {
    let area = area.id_salt(salt);
    if !moved {
        return area;
    }
    let id = ui.make_persistent_id(egui::Id::new(salt));
    let top = egui::scroll_area::State::load(ui.ctx(), id).map_or(0.0, |s| s.offset.y);
    let (a, b) = (sel as f32 * row, (sel + 1) as f32 * row);
    if a < top {
        area.vertical_scroll_offset(a)
    } else if b > top + view {
        area.vertical_scroll_offset(b - view)
    } else {
        area
    }
}

/// What a list says when nothing in it matches what is typed.
pub fn none_found(ui: &mut Ui, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text).size(12.0).color(theme::text_faint()));
}

/// The chosen row's background (the hovered one's is lighter).
pub fn row_fill(ui: &Ui, rect: Rect, chosen: bool, hovered: bool) {
    if chosen {
        ui.painter().rect_filled(rect, CornerRadius::same(5), theme::tint(theme::accent(), 45));
    } else if hovered {
        ui.painter().rect_filled(rect, CornerRadius::same(5), theme::bg_hover());
    }
}

/// A password field's: Paste and Select all only (what is in it is not
/// to be copied out).
pub fn secret_field(ui: &mut Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    let out = edit.show(ui);
    field_menu(&out, true, true);
    out.response
}

/// A text field's selection kept through a right click on it, for its
/// menu's Copy: egui takes a press of any button for the start of a new
/// selection, so what was dragged over was gone before the menu came.
/// In an editor (`within`) only a click in the selection keeps it (one
/// elsewhere puts the cursor there, as in VS Code); in a field, any.
/// Called right after the field is shown.
pub fn keep_selection(ui: &Ui, out: &egui::text_edit::TextEditOutput, within: bool) {
    use egui::text::CCursorRange;
    let (ctx, id) = (ui.ctx(), out.response.id);
    let key = id.with("weft-kept-selection");
    let mut state = egui::TextEdit::load_state(ctx, id);
    let mut now = state.as_ref().and_then(|s| s.cursor.char_range());
    let was: Option<CCursorRange> = ctx.data(|d| d.get_temp(key));
    let pressed = ui.input(|i| i.pointer.secondary_pressed()) && out.response.contains_pointer();
    if let (true, Some(was), Some(cur), Some(st)) = (pressed, was, now, state.as_mut()) {
        let (a, b) = (was.primary.index.min(was.secondary.index), was.primary.index.max(was.secondary.index));
        if a != b && cur.primary == cur.secondary && (!within || (a..=b).contains(&cur.primary.index)) {
            st.cursor.set_char_range(Some(was));
            st.clone().store(ctx, id);
            now = Some(was);
        }
    }
    ctx.data_mut(|d| match now {
        Some(r) => d.insert_temp(key, r),
        None => d.remove::<CCursorRange>(key),
    });
}

/// The right-click menu of a text field (`editable`: can be typed in).
pub fn field_menu(out: &egui::text_edit::TextEditOutput, editable: bool, secret: bool) {
    let resp = &out.response;
    // (A right click puts the keyboard in the field, as on every OS.)
    if resp.secondary_clicked() && editable {
        resp.request_focus();
    }
    resp.context_menu(|ui| {
        ui.set_min_width(180.0);
        edit_items(ui, out, editable, secret);
    });
}

/// Cut, Copy, Paste and Select all, in a text field's menu (the editor's
/// too); the clipboard the OS's, through the window.
pub fn edit_items(ui: &mut Ui, out: &egui::text_edit::TextEditOutput, editable: bool, secret: bool) {
    use egui::{Key, KeyboardShortcut, Modifiers, ViewportCommand};
    let id = out.response.id;
    let ctx = ui.ctx().clone();
    let keys = |k: Key| ctx.format_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, k));
    let state = egui::TextEdit::load_state(&ctx, id);
    let selected = state.as_ref().and_then(|s| s.cursor.char_range()).is_some_and(|r| r.primary.index != r.secondary.index);
    // (Each asks the window, which hands the field the clipboard's text,
    // or takes its selection, on the next frame: the field focused then.)
    let act = |ui: &mut Ui, cmd: ViewportCommand| {
        ctx.memory_mut(|m| m.request_focus(id));
        ctx.send_viewport_cmd(cmd);
        ui.close_menu();
    };
    if !secret {
        if ui.add_enabled(editable && selected, egui::Button::new("Cut").shortcut_text(keys(Key::X))).clicked() {
            act(ui, ViewportCommand::RequestCut);
        }
        if ui.add_enabled(selected, egui::Button::new("Copy").shortcut_text(keys(Key::C))).clicked() {
            act(ui, ViewportCommand::RequestCopy);
        }
    }
    if ui.add_enabled(editable, egui::Button::new("Paste").shortcut_text(keys(Key::V))).clicked() {
        act(ui, ViewportCommand::RequestPaste);
    }
    if ui.add(egui::Button::new("Select all").shortcut_text(keys(Key::A))).clicked() {
        let mut st = state.unwrap_or_default();
        let n = out.galley.text().chars().count();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(n))));
        st.store(&ctx, id);
        ctx.memory_mut(|m| m.request_focus(id));
        ui.close_menu();
    }
}

/// Where a double-clicked word ends: whitespace (so never past a line end),
/// brackets, quotes and `<>|;,`. Letters of any script, digits and the
/// characters of paths and addresses (`. / - _ : ~ @ = ? & # %`) are part
/// of a word, so `src/main.rs`, `user@host` or a URL is taken whole (the
/// same rule as WezTerm's and kitty's).
pub fn word_break(c: char) -> bool {
    c.is_whitespace() || "\"'`<>()[]{}|;,".contains(c)
}

/// The word around char index `at` of `text` (char indices, end exclusive);
/// on a break character, that character alone.
pub fn word_at(text: &str, at: usize) -> (usize, usize) {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty() {
        return (0, 0);
    }
    // A click past a line's end lands on its newline: the word before it.
    let at = if at >= chars.len() || (chars[at] == '\n' && at > 0 && !word_break(chars[at - 1])) { at.saturating_sub(1).min(chars.len() - 1) } else { at };
    if word_break(chars[at]) {
        return (at, at + 1);
    }
    let (mut s, mut e) = (at, at + 1);
    while s > 0 && !word_break(chars[s - 1]) {
        s -= 1;
    }
    while e < chars.len() && !word_break(chars[e]) {
        e += 1;
    }
    (s, e)
}

/// Where a text field's cursor is before it is drawn this frame: on a
/// double-click, where its first click put it (see below).
pub fn cursor_before(ui: &Ui, id: Id) -> Option<usize> {
    egui::TextEdit::load_state(ui.ctx(), id).and_then(|s| s.cursor.char_range()).map(|r| r.primary.index)
}

/// A double-click in a text field selects the word by `word_at`, not by
/// egui's rule (ASCII letters only: on Hangul it ran over spaces and line
/// ends up to the next Latin letter). The word is the one the first click
/// landed on (`before`): in rendered markdown that click shows the
/// paragraph's markup, moving the text under the second one.
pub fn select_word_on_double_click(ui: &Ui, out: &egui::text_edit::TextEditOutput, text: &str, before: Option<usize>) {
    if !out.response.double_clicked() {
        return;
    }
    let at = match before {
        Some(i) => i,
        None => {
            let Some(p) = ui.input(|i| i.pointer.interact_pos()) else { return };
            out.galley.cursor_from_pos(p - out.galley_pos).ccursor.index
        }
    };
    let (s, e) = word_at(text, at);
    let mut state = out.state.clone();
    state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(s), egui::text::CCursor::new(e))));
    state.store(ui.ctx(), out.response.id);
}

/// A dialog window that fits the screen: at most `size`, never larger than
/// the window it opens in (help and the like ran off a small window's edge).
/// Its title bar has a × (with `open`) and a – that minimizes it into the
/// status bar (not a question's: that is answered, not put aside).
pub fn dialog<'a>(ctx: &egui::Context, title: &str, size: egui::Vec2) -> Dialog<'a> {
    let screen = ctx.screen_rect();
    let room = (screen.size() - vec2(24.0, 24.0)).max(vec2(160.0, 120.0));
    let window = egui::Window::new(title.to_owned())
        .collapsible(false)
        .title_bar(false)
        .default_size(size.min(room))
        .max_size(room)
        .default_pos(screen.center())
        .pivot(Align2::CENTER_CENTER)
        .constrain_to(screen);
    Dialog { window, title: title.to_owned(), open: None, resizable: true, question: false, dock: None }
}

/// A dialog being built (`dialog`), shown with `show`.
pub struct Dialog<'a> {
    window: egui::Window<'a>,
    title: String,
    open: Option<&'a mut bool>,
    resizable: bool,
    question: bool,
    dock: Option<&'a mut bool>,
}

/// What a dialog's title bar was asked.
enum TitleAct {
    Close,
    Minimize,
    Dock,
}

impl<'a> Dialog<'a> {
    /// A × in its title bar sets `open` to false; so does "Close" in the
    /// status bar's list of windows.
    pub fn open(mut self, open: &'a mut bool) -> Self {
        self.open = Some(open);
        self
    }

    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self.window = self.window.resizable(resizable);
        self
    }

    /// A question (unsaved changes, a host key, a paste): no –, not in the
    /// list of windows.
    pub fn question(mut self) -> Self {
        self.question = true;
        self
    }

    /// A button in its title bar that sets `dock`: open it in the editor,
    /// as a tab (tools.rs), if it `can` go there now.
    pub fn dock(mut self, can: bool, dock: &'a mut bool) -> Self {
        if can {
            self.dock = Some(dock);
        }
        self
    }

    /// Its contents drawn in `inside` (an editor tab, tools.rs) if given,
    /// else shown as a window (`show`).
    pub fn show_or_in<R>(self, ctx: &egui::Context, inside: Option<&mut Ui>, add: impl FnOnce(&mut Ui) -> R) -> Option<R> {
        match inside {
            Some(ui) => Some(add(ui)),
            None => self.show(ctx, add).and_then(|r| r.inner),
        }
    }

    /// Show it, unless it is minimized (then None, its `open` unchanged).
    /// The title bar is drawn after the contents, as wide as they are (as
    /// egui's own): it never widens the window.
    pub fn show<R>(self, ctx: &egui::Context, add: impl FnOnce(&mut Ui) -> R) -> Option<egui::InnerResponse<Option<R>>> {
        let Dialog { window, title, mut open, resizable, question, dock } = self;
        // (Read before `popups`: the context is locked inside it.)
        let pass = ctx.cumulative_pass_nr();
        let asked = popups(ctx, |p| {
            p.seen(pass, &title, question);
            if p.close.remove(&title) {
                p.minimized.remove(&title);
                return Some(TitleAct::Close);
            }
            p.minimized.contains(&title).then_some(TitleAct::Minimize)
        });
        match asked {
            Some(TitleAct::Close) => {
                if let Some(o) = open.as_deref_mut() {
                    *o = false;
                }
                return None;
            }
            Some(TitleAct::Minimize) => return None,
            Some(TitleAct::Dock) | None => {}
        }
        let closable = open.is_some();
        let font = egui::TextStyle::Heading.resolve(&ctx.style());
        let shown = window.show(ctx, |ui| {
            let buttons = 24.0 * (closable as u8 + !question as u8 + dock.is_some() as u8) as f32;
            let title_w = text_width(ui.painter(), &title, font.clone()) + buttons + 12.0;
            let h = ui.spacing().interact_size.y.max(font.size + 6.0);
            let (top, _) = ui.allocate_exact_size(vec2(title_w.min(ui.available_width()), h), Sense::hover());
            ui.add_space(6.0);
            let r = add(ui);
            let w = if resizable { ui.max_rect().width() } else { ui.min_rect().width() };
            let bar = Rect::from_min_size(top.min, vec2(w.max(top.width()), h));
            let mut act = None;
            let mut row = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::right_to_left(egui::Align::Center)));
            if closable && icons::button(&mut row, Icon::Cross, "close (Esc)").clicked() {
                act = Some(TitleAct::Close);
            }
            if !question && icons::button(&mut row, Icon::Minus, "minimize: kept in the status bar, a click there brings it back").clicked() {
                act = Some(TitleAct::Minimize);
            }
            if dock.is_some() && icons::button(&mut row, Icon::Editor, "open in the editor, as a tab").clicked() {
                act = Some(TitleAct::Dock);
            }
            let left = row.min_rect().left().min(bar.right()) - bar.left() - 8.0;
            text_fit(ui.painter(), bar.left_center(), &title, font.clone(), ui.visuals().strong_text_color(), left);
            ui.painter().hline(bar.x_range(), bar.bottom() + 3.0, ui.visuals().widgets.noninteractive.bg_stroke);
            (r, act)
        })?;
        let egui::InnerResponse { inner, response } = shown;
        let inner = inner.map(|(r, act)| {
            match act {
                Some(TitleAct::Close) => {
                    if let Some(o) = open {
                        *o = false;
                    }
                }
                Some(TitleAct::Minimize) => popups(ctx, |p| {
                    p.minimized.insert(title.clone());
                }),
                Some(TitleAct::Dock) => {
                    if let Some(d) = dock {
                        *d = true;
                    }
                }
                None => {}
            }
            r
        });
        Some(egui::InnerResponse { inner, response })
    }
}

/// One dialog drawn in the last pass (minimized or not).
#[derive(Clone, Debug, PartialEq)]
pub struct Popup {
    pub title: String,
    pub minimized: bool,
}

/// The dialogs of one window (viewport): which were drawn, which are
/// minimized, what the status bar asked of them.
#[derive(Clone, Default)]
pub struct Popups {
    pass: u64,
    shown: Vec<(String, bool)>,
    before: Vec<String>,
    minimized: std::collections::HashSet<String>,
    close: std::collections::HashSet<String>,
}

impl Popups {
    fn seen(&mut self, pass: u64, title: &str, question: bool) {
        if pass != self.pass {
            let last = std::mem::take(&mut self.shown);
            self.before = if self.pass + 1 == pass { last.into_iter().map(|(t, _)| t).collect() } else { Vec::new() };
            self.pass = pass;
        }
        // Not drawn in the pass before: it has just opened (or opened
        // again), so it shows, and a close asked of it then is stale.
        if !self.before.iter().any(|t| t == title) {
            self.minimized.remove(title);
            self.close.remove(title);
        }
        self.shown.push((title.to_owned(), question));
    }
}

fn popups<R>(ctx: &egui::Context, f: impl FnOnce(&mut Popups) -> R) -> R {
    let id = Id::new(("weft-popups", ctx.viewport_id()));
    ctx.data_mut(|d| f(d.get_temp_mut_or_default::<Popups>(id)))
}

/// The dialogs open in this window that can be minimized (not questions),
/// in the order they were drawn: as of the last pass (the status bar is
/// drawn before them).
pub fn open_popups(ctx: &egui::Context) -> Vec<Popup> {
    let now = ctx.cumulative_pass_nr();
    // (None drawn in the last pass: none open.)
    popups(ctx, |p| if p.pass + 1 < now { Vec::new() } else { p.shown.iter().filter(|(_, q)| !q).map(|(t, _)| Popup { title: t.clone(), minimized: p.minimized.contains(t) }).collect() })
}

#[cfg(test)]
/// Is this dialog minimized (Esc passes it by)?
pub fn minimized(ctx: &egui::Context, title: &str) -> bool {
    popups(ctx, |p| p.minimized.contains(title))
}

/// Minimize a dialog, or bring it back and to the front.
pub fn set_minimized(ctx: &egui::Context, title: &str, min: bool) {
    popups(ctx, |p| {
        if min {
            p.minimized.insert(title.to_owned());
        } else {
            p.minimized.remove(title);
        }
    });
    if !min {
        ctx.move_to_top(egui::LayerId::new(egui::Order::Middle, Id::new(title)));
    }
}

/// Is this dialog the frontmost of the ones shown (not minimized)?
pub fn popup_on_top(ctx: &egui::Context, title: &str) -> bool {
    let ids: Vec<Id> = open_popups(ctx).iter().filter(|p| !p.minimized).map(|p| Id::new(&p.title)).collect();
    let top = ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle && ids.contains(&l.id)).last());
    top == Some(egui::LayerId::new(egui::Order::Middle, Id::new(title)))
}

/// Close a dialog (as its ×) at its next pass.
pub fn close_popup(ctx: &egui::Context, title: &str) {
    popups(ctx, |p| {
        p.close.insert(title.to_owned());
    });
}

/// Text at `pos` (left edge, vertically centred) cut with … to `max_w`,
/// so it never runs into whatever sits to its right.
///
/// Drawn as `weft_core::shown`: a name from a Mac shows its Hangul as
/// syllables, not letter by letter.
pub fn text_fit(p: &egui::Painter, pos: egui::Pos2, text: &str, font: FontId, color: egui::Color32, max_w: f32) {
    weft_draw::fallback::want(p.ctx(), &font, text);
    let mut job = egui::text::LayoutJob::simple_singleline(weft_core::shown(text).into_owned(), font, color);
    job.wrap = egui::text::TextWrapping { max_width: max_w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let g = p.layout_job(job);
    p.galley(pos2(pos.x, pos.y - g.size().y / 2.0), g, color);
}

/// A label in a grid's column `width` wide, wrapped or cut there. (Left to
/// the grid, such a column stays as narrow as it was first drawn, whatever
/// room there is.)
pub fn cell(ui: &mut Ui, width: f32, label: egui::Label) -> egui::Response {
    ui.allocate_ui_with_layout(vec2(width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
        ui.set_width(width);
        ui.add(label)
    })
    .inner
}

/// The widest of these texts, each on one line.
pub fn widest<'a>(ui: &Ui, texts: impl IntoIterator<Item = &'a str>, size: f32) -> f32 {
    texts.into_iter().map(|t| text_width(ui.painter(), t, FontId::proportional(size))).fold(0.0, f32::max).ceil()
}

/// Width of a single line of text.
pub fn text_width(p: &egui::Painter, text: &str, font: FontId) -> f32 {
    p.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE).size().x
}

/// A word that changes (saving…, saved, unsaved) in room as wide as the
/// widest it can be: what follows it stays where it is.
pub fn steady_label(ui: &mut Ui, text: &str, color: egui::Color32, size: f32, all: &[&str]) -> egui::Response {
    let font = FontId::proportional(size);
    let width = |t: &str| ui.fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), color).size().x);
    let w = all.iter().copied().chain([text]).map(width).fold(0.0, f32::max);
    let h = ui.fonts(|f| f.row_height(&font)).max(ui.spacing().interact_size.y);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    if !text.is_empty() {
        ui.painter().text(rect.left_center(), Align2::LEFT_CENTER, text, font, color);
    }
    resp
}

/// A button whose word changes for a moment (Copy, ✓ copied) as wide as
/// the widest of them.
pub fn steady_button(ui: &mut Ui, text: egui::RichText, size: f32, all: &[&str]) -> egui::Response {
    let font = FontId::proportional(size);
    let w = all.iter().map(|t| ui.fonts(|f| f.layout_no_wrap(t.to_string(), font.clone(), egui::Color32::WHITE).size().x)).fold(0.0, f32::max);
    let pad = ui.spacing().button_padding.x * 2.0;
    ui.add(egui::Button::new(text).min_size(vec2(w + pad, 0.0)))
}

pub fn human_size(n: u64) -> String {
    let mut v = n as f64;
    for u in ["B", "K", "M", "G", "T"] {
        if v < 1024.0 {
            return if u == "B" { format!("{n}B") } else { format!("{v:.1}{u}") };
        }
        v /= 1024.0;
    }
    format!("{v:.1}P")
}

pub fn ago(ts: i64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let d = (now - ts).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", d / 60),
        3600..=86_399 => format!("{}h ago", d / 3600),
        86_400..=2_591_999 => format!("{}d ago", d / 86_400),
        2_592_000..=31_535_999 => format!("{}mo ago", d / 2_592_000),
        _ => format!("{}y ago", d / 31_536_000),
    }
}

fn cmp_cells(a: &str, b: &str) -> Ordering {
    let num = |s: &str| s.trim().trim_end_matches('%').parse::<f64>().ok();
    match (num(a), num(b)) {
        (Some(x), Some(y)) => x.total_cmp(&y),
        _ => a.to_lowercase().cmp(&b.to_lowercase()),
    }
}

fn clip_text(s: &str, max_chars: usize) -> String {
    let s = weft_core::shown(s);
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max_chars.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// Header cell; returns true when clicked (sort toggle).
fn header_cell(ui: &mut Ui, r: Rect, id: Id, label: &str, sorted: Option<bool>, right: bool) -> bool {
    let resp = ui.interact(r, id, Sense::click());
    let col = if resp.hovered() || sorted.is_some() { theme::text() } else { theme::text_dim() };
    let font = FontId::proportional(11.5);
    let (pos, align) = if right { (pos2(r.right() - 14.0, r.center().y), Align2::RIGHT_CENTER) } else { (pos2(r.left() + 2.0, r.center().y), Align2::LEFT_CENTER) };
    let tr = ui.painter().text(pos, align, label, font, col);
    if let Some(asc) = sorted {
        let ir = Rect::from_min_size(pos2(if right { r.right() - 13.0 } else { tr.right() + 2.0 }, r.center().y - 5.0), vec2(10.0, 10.0));
        icons::paint(ui.painter(), ir, if asc { Icon::Up } else { Icon::ChevronDown }, theme::accent());
    }
    resp.clicked()
}

fn toggle_sort(sort: &mut Option<(usize, bool)>, col: usize) {
    *sort = match *sort {
        Some((c, asc)) if c == col => Some((c, !asc)),
        _ => Some((col, true)),
    };
}

#[allow(clippy::too_many_arguments)]
pub fn ui_widget(
    ui: &mut Ui,
    w: &mut InlineWidget,
    r: Rect,
    cw: f32,
    ch: f32,
    font: &FontId,
    pane: usize,
    host: &str,
    at_prompt: bool,
    acts: &mut Vec<Action>,
) {
    let painter = ui.painter().clone();
    painter.rect_filled(r, CornerRadius::same(4), theme::bg_base());
    let row_rect = |i: usize| Rect::from_min_size(pos2(r.left(), r.top() + i as f32 * ch), vec2(r.width(), ch));
    let wid = Id::new(("w", pane, w.id.clone()));

    match &mut w.kind {
        WidgetKind::Progress { pct, label } => {
            let rr = row_rect(0).shrink2(vec2(4.0, 3.0));
            let bar = Rect::from_min_size(rr.min, vec2((rr.width() * 0.45).min(420.0), rr.height()));
            painter.rect_filled(bar, CornerRadius::same(3), theme::bg_raised());
            let done = *pct >= 100.0;
            let fill = Rect::from_min_size(bar.min, vec2(bar.width() * *pct / 100.0, bar.height()));
            painter.rect_filled(fill, CornerRadius::same(3), if done { theme::success() } else { theme::accent() });
            painter.text(
                pos2(bar.right() + 10.0, rr.center().y),
                Align2::LEFT_CENTER,
                format!("{:>3.0}%  {}", pct, label),
                FontId::proportional(12.0),
                theme::text(),
            );
        }

        WidgetKind::Choose { options } => {
            let hr = row_rect(0);
            let msg = if w.chosen.is_some() { "chosen" } else { "choose one — click, or type its number and Enter" };
            painter.text(pos2(hr.left() + 6.0, hr.center().y), Align2::LEFT_CENTER, msg, FontId::proportional(12.0), theme::text_dim());
            for (i, opt) in options.iter().enumerate() {
                let rr = row_rect(i + 1).shrink2(vec2(2.0, 1.0));
                let resp = ui.interact(rr, wid.with(i), Sense::click());
                let chosen = w.chosen == Some(i);
                let live = w.chosen.is_none();
                let bg = if chosen {
                    theme::tint(theme::accent(), 50)
                } else if live && resp.hovered() {
                    theme::bg_hover()
                } else {
                    theme::bg_base()
                };
                painter.rect_filled(rr, CornerRadius::same(4), bg);
                let badge = Rect::from_min_size(pos2(rr.left() + 4.0, rr.top() + 2.0), vec2(ch + 4.0, rr.height() - 4.0));
                painter.rect_filled(badge, CornerRadius::same(3), theme::bg_raised());
                painter.text(badge.center(), Align2::CENTER_CENTER, format!("{}", i + 1), FontId::proportional(11.0), theme::text_dim());
                let col = if live || chosen { theme::text() } else { theme::text_faint() };
                painter.text(pos2(badge.right() + 8.0, rr.center().y), Align2::LEFT_CENTER, opt, font.clone(), col);
                if chosen {
                    icons::paint(&painter, Rect::from_min_size(pos2(rr.right() - ch - 4.0, rr.top() + 1.0), vec2(ch - 2.0, ch - 2.0)), Icon::Check, theme::accent());
                }
                if live && resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if live && resp.clicked() {
                    w.chosen = Some(i);
                    acts.push(Action::Send(pane, format!("{}\r", i + 1).into_bytes()));
                }
            }
        }

        WidgetKind::Files { dir, entries } => {
            let _ = dir;
            let size_w = 9.0 * cw;
            let time_w = 10.0 * cw;
            let mode_w = 11.0 * cw;
            let hr = row_rect(0);
            let name_r = Rect::from_min_max(pos2(hr.left() + ch + 6.0, hr.top()), pos2(hr.right() - size_w - time_w - mode_w, hr.bottom()));
            let size_r = Rect::from_min_size(pos2(name_r.right(), hr.top()), vec2(size_w, ch));
            let time_r = Rect::from_min_size(pos2(size_r.right(), hr.top()), vec2(time_w, ch));
            let mode_r = Rect::from_min_size(pos2(time_r.right(), hr.top()), vec2(mode_w, ch));
            let s = w.sort;
            let st = |c: usize| s.filter(|x| x.0 == c).map(|x| x.1);
            painter.hline(hr.x_range(), hr.bottom() - 0.5, Stroke::new(1.0_f32, theme::border()));
            if header_cell(ui, name_r, wid.with("h0"), "Name", st(0), false) {
                toggle_sort(&mut w.sort, 0);
            }
            if header_cell(ui, size_r, wid.with("h1"), "Size", st(1), true) {
                toggle_sort(&mut w.sort, 1);
            }
            if header_cell(ui, time_r, wid.with("h2"), "Modified", st(2), true) {
                toggle_sort(&mut w.sort, 2);
            }
            if header_cell(ui, mode_r, wid.with("h3"), "Mode", st(3), true) {
                toggle_sort(&mut w.sort, 3);
            }
            let mut order: Vec<usize> = (0..entries.len()).collect();
            if let Some((c, asc)) = w.sort {
                order.sort_by(|&a, &b| {
                    let (x, y) = (&entries[a], &entries[b]);
                    let o = match c {
                        0 => y.dir.cmp(&x.dir).then(x.name.to_lowercase().cmp(&y.name.to_lowercase())),
                        1 => x.size.cmp(&y.size),
                        2 => x.mtime.cmp(&y.mtime),
                        _ => x.mode.cmp(&y.mode),
                    };
                    if asc {
                        o
                    } else {
                        o.reverse()
                    }
                });
            }
            let name_chars = ((name_r.width() / cw) as usize).max(4);
            for (row, &ei) in order.iter().enumerate() {
                let e = &entries[ei];
                let rr = row_rect(row + 1);
                if !ui.clip_rect().intersects(rr) {
                    continue;
                }
                let resp = ui.interact(rr, wid.with(("row", ei)), Sense::click());
                if resp.hovered() {
                    painter.rect_filled(rr, CornerRadius::same(3), theme::bg_hover());
                }
                let ir = Rect::from_min_size(pos2(rr.left() + 4.0, rr.top() + 2.0), vec2(ch - 4.0, ch - 4.0));
                icons::paint(&painter, ir, if e.dir { Icon::Folder } else { Icon::File }, if e.dir { theme::ansi(4) } else { theme::text_faint() });
                let ncol = if e.dir { theme::ansi(12) } else { theme::text() };
                painter.text(pos2(name_r.left(), rr.center().y), Align2::LEFT_CENTER, clip_text(&e.name, name_chars), font.clone(), ncol);
                let small = FontId::proportional(11.5);
                if !e.dir {
                    painter.text(pos2(size_r.right() - 14.0, rr.center().y), Align2::RIGHT_CENTER, human_size(e.size), small.clone(), theme::text_dim());
                }
                painter.text(pos2(time_r.right() - 14.0, rr.center().y), Align2::RIGHT_CENTER, ago(e.mtime), small.clone(), theme::text_dim());
                painter.text(pos2(mode_r.right() - 14.0, rr.center().y), Align2::RIGHT_CENTER, &e.mode, font.clone(), theme::text_faint());
                if resp.double_clicked() {
                    if e.dir {
                        if at_prompt {
                            acts.push(Action::Run(pane, format!("cd -- {}", sh_quote(&e.path))));
                        } else {
                            acts.push(Action::SetRoot(host.to_string(), e.path.clone()));
                        }
                    } else {
                        acts.push(Action::OpenFile(host.to_string(), e.path.clone(), 0));
                    }
                }
                let resp = resp.on_hover_text(if e.dir { "double-click: cd into it" } else { "double-click: open in editor" });
                let (path, isdir) = (e.path.clone(), e.dir);
                resp.context_menu(|ui| {
                    if !isdir && ui.button("Open in editor").clicked() {
                        acts.push(Action::OpenFile(host.to_string(), path.clone(), 0));
                        ui.close_menu();
                    }
                    if isdir && ui.add_enabled(at_prompt, egui::Button::new("cd here")).clicked() {
                        acts.push(Action::Run(pane, format!("cd -- {}", sh_quote(&path))));
                        ui.close_menu();
                    }
                    if ui.button("Show in Files panel").clicked() {
                        let target = if isdir { path.clone() } else { crate::app::parent(&path) };
                        acts.push(Action::SetRoot(host.to_string(), target));
                        ui.close_menu();
                    }
                    if ui.button("Insert path at prompt").clicked() {
                        acts.push(Action::Send(pane, format!("{} ", sh_quote(&path)).into_bytes()));
                        ui.close_menu();
                    }
                    if ui.button("Copy path").clicked() {
                        acts.push(Action::Copy(path.clone()));
                        ui.close_menu();
                    }
                });
            }
        }

        WidgetKind::Table { columns, data } => {
            let ncol = columns.len().max(1);
            let mut widths: Vec<usize> = columns.iter().map(|c| c.chars().count()).collect();
            for row in data.iter().take(500) {
                for (i, cell) in row.iter().enumerate().take(ncol) {
                    widths[i] = widths[i].max(cell.chars().count());
                }
            }
            for wv in widths.iter_mut() {
                *wv = (*wv).clamp(3, 48);
            }
            // The last column takes the remaining width.
            let total_cols = (r.width() / cw) as usize;
            let used: usize = widths[..ncol - 1].iter().map(|w| w + 2).sum();
            widths[ncol - 1] = total_cols.saturating_sub(used + 1).max(4);
            let xs: Vec<f32> = widths
                .iter()
                .scan(r.left() + 4.0, |x, w| {
                    let cur = *x;
                    *x += (*w + 2) as f32 * cw;
                    Some(cur)
                })
                .collect();
            let numeric: Vec<bool> = (0..ncol)
                .map(|c| {
                    let vals: Vec<&String> = data.iter().filter_map(|r| r.get(c)).take(50).collect();
                    !vals.is_empty() && vals.iter().all(|v| v.trim().trim_end_matches('%').parse::<f64>().is_ok())
                })
                .collect();
            let hr = row_rect(0);
            painter.hline(hr.x_range(), hr.bottom() - 0.5, Stroke::new(1.0_f32, theme::border()));
            for c in 0..ncol {
                let cr = Rect::from_min_size(pos2(xs[c], hr.top()), vec2((widths[c] + 1) as f32 * cw, ch));
                let sorted = w.sort.filter(|s| s.0 == c).map(|s| s.1);
                if header_cell(ui, cr, wid.with(("h", c)), &columns[c], sorted, numeric[c]) {
                    toggle_sort(&mut w.sort, c);
                }
            }
            let mut order: Vec<usize> = (0..data.len()).collect();
            if let Some((c, asc)) = w.sort {
                order.sort_by(|&a, &b| {
                    let o = cmp_cells(data[a].get(c).map(|s| s.as_str()).unwrap_or(""), data[b].get(c).map(|s| s.as_str()).unwrap_or(""));
                    if asc {
                        o
                    } else {
                        o.reverse()
                    }
                });
            }
            for (row, &di) in order.iter().enumerate() {
                let rr = row_rect(row + 1);
                if !ui.clip_rect().intersects(rr) {
                    continue;
                }
                let resp = ui.interact(rr, wid.with(("r", di)), Sense::click());
                if resp.hovered() {
                    painter.rect_filled(rr, CornerRadius::same(3), theme::bg_hover());
                } else if row % 2 == 1 {
                    painter.rect_filled(rr, CornerRadius::ZERO, theme::tint(theme::text(), 4));
                }
                for c in 0..ncol {
                    let cell = data[di].get(c).map(|s| s.as_str()).unwrap_or("");
                    let text = clip_text(cell, widths[c]);
                    let col = if c == 0 { theme::text() } else { theme::text_dim() };
                    if numeric[c] {
                        painter.text(pos2(xs[c] + (widths[c] + 1) as f32 * cw - 14.0, rr.center().y), Align2::RIGHT_CENTER, text, font.clone(), col);
                    } else {
                        painter.text(pos2(xs[c] + 2.0, rr.center().y), Align2::LEFT_CENTER, text, font.clone(), col);
                    }
                }
                let row_tsv = data[di].join("\t");
                let cols_snapshot: Vec<String> = data.iter().map(|r| r.first().cloned().unwrap_or_default()).collect();
                resp.context_menu(|ui| {
                    if ui.button("Copy row").clicked() {
                        acts.push(Action::Copy(row_tsv.clone()));
                        ui.close_menu();
                    }
                    if ui.button("Copy first column").clicked() {
                        acts.push(Action::Copy(cols_snapshot.join("\n")));
                        ui.close_menu();
                    }
                });
            }
        }
    }
}

/// A find box given the keyboard with its text selected, so that what is
/// typed replaces it (Ctrl+F again, as editors and browsers do).
pub fn focus_all(ui: &egui::Ui, q: &egui::Response, chars: usize) {
    q.request_focus();
    let mut st = egui::TextEdit::load_state(ui.ctx(), q.id).unwrap_or_default();
    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(chars))));
    st.store(ui.ctx(), q.id);
}

#[cfg(test)]
mod word_tests {
    use super::word_at;

    fn word(text: &str, needle: &str, off: usize) -> String {
        let at = text[..text.find(needle).unwrap()].chars().count() + off;
        let (s, e) = word_at(text, at);
        text.chars().skip(s).take(e - s).collect()
    }

    #[test]
    fn double_click_words() {
        // Hangul is a word, and the line end stops it (egui's rule ran on).
        let t = "설정 파일 없음\n기본값 사용";
        assert_eq!(word(t, "없음", 1), "없음");
        assert_eq!(word(t, "기본값", 0), "기본값");
        // Paths and addresses whole; brackets and quotes stop them.
        let t = "see (src/main.rs) or \"user@host:~/x\", ok";
        assert_eq!(word(t, "main", 0), "src/main.rs");
        assert_eq!(word(t, "host", 0), "user@host:~/x");
        // A one-letter word at a line end: not the newline with it.
        assert_eq!(word("a\nfoo", "a", 0), "a");
        // Past the line end: the word before it.
        assert_eq!(word("abc\ndef", "\n", 0), "abc");
        // On a space: the space alone.
        assert_eq!(word("a b", " ", 0), " ");
    }

    /// Two clicks in two frames on a Hangul word of a real egui text field,
    /// the text moving between them (as rendered markdown does when the
    /// first click shows the paragraph's markup): that word, nothing more.
    #[test]
    fn double_click_in_a_text_field() {
        let ctx = egui::Context::default();
        crate::theme::install_fonts(&ctx, crate::theme::DEFAULT_FONT, crate::theme::DEFAULT_ICON_FONT);
        let mut text = String::from("설정 파일 없음\n기본값 사용 text");
        let id = egui::Id::new("field");
        let mut indent = 0.0;
        let mut target = egui::Pos2::ZERO;
        let mut frame = |events: Vec<egui::Event>, indent: f32, target: &mut egui::Pos2| {
            let mut range = None;
            let _ = ctx.run(egui::RawInput { events, ..Default::default() }, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    ui.add_space(indent);
                    let before = super::cursor_before(ui, id);
                    let out = egui::TextEdit::multiline(&mut text).id(id).show(ui);
                    super::select_word_on_double_click(ui, &out, out.galley.job.text.as_str(), before);
                    *target = out.galley.pos_from_ccursor(egui::text::CCursor::new(7)).center() + out.galley_pos.to_vec2();
                    range = egui::TextEdit::load_state(ctx, id).and_then(|s| s.cursor.char_range()).map(|r| (r.primary.index.min(r.secondary.index), r.primary.index.max(r.secondary.index)));
                });
            });
            range
        };
        frame(vec![], indent, &mut target);
        let at = target;
        let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        frame(vec![egui::Event::PointerMoved(at), click(true), click(false)], indent, &mut target);
        // The text moves down a line before the second click lands.
        indent = 20.0;
        let r = frame(vec![click(true), click(false)], indent, &mut target);
        assert_eq!(r, Some((6, 8)), "\"없음\" only (egui alone took more)");
    }
}
