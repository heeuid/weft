//! Outline: the symbols of the file the editor shows (its language
//! server's), as a tree, to go to one; the one the cursor is in marked.

use super::*;
use crate::lsp_app::OutlineNow;
use weft_core::lsp::{self, Symbol};

/// A row's height (spacing and all, as the rows are laid one under the
/// other).
const ROW: f32 = 20.0;

/// A symbol's name's color by what it is: functions, types, modules, the
/// rest.
fn kind_color(kind: u32) -> Color32 {
    match kind {
        6 | 9 | 12 | 24 | 25 => theme::accent(),
        5 | 10 | 11 | 23 | 26 => theme::warn(),
        1..=4 => theme::success(),
        _ => theme::text(),
    }
}

/// A row of the tree: how deep, where (its index among its siblings, from
/// the top), its key from the top (a name and which of that name among
/// its siblings: two of one name, an overload, a property's getter and
/// setter, are two), the symbol, and whether its children are shown
/// (None: it has none).
struct Row<'a> {
    depth: usize,
    at: Vec<usize>,
    key: Vec<String>,
    sym: &'a Symbol,
    open: Option<bool>,
}

/// Whether the symbol's name or one within it is found by the filter.
fn found(s: &Symbol, tf: &find::TextFilter) -> bool {
    tf.hit(&s.name) || s.children.iter().any(|c| found(c, tf))
}

/// The rows shown: filtered, those found and what holds them (all
/// unfolded); else the folded ones' children left out.
fn rows<'a>(list: &'a [Symbol], at: &[usize], key: &[String], filter: Option<&find::TextFilter>, folded: &dyn Fn(&[String]) -> bool, out: &mut Vec<Row<'a>>) {
    let mut seen: HashMap<&str, usize> = HashMap::new();
    for (i, s) in list.iter().enumerate() {
        let nth = seen.entry(s.name.as_str()).or_default();
        let this = *nth;
        *nth += 1;
        if filter.is_some_and(|tf| !found(s, tf)) {
            continue;
        }
        let (mut at, mut key) = (at.to_vec(), key.to_vec());
        at.push(i);
        key.push(format!("{}#{this}", s.name));
        let open = (!s.children.is_empty()).then(|| filter.is_some() || !folded(&key));
        if open == Some(true) {
            out.push(Row { depth: at.len() - 1, at: at.clone(), key: key.clone(), sym: s, open });
            rows(&s.children, &at, &key, filter, folded, out);
        } else {
            out.push(Row { depth: at.len() - 1, at, key, sym: s, open });
        }
    }
}

/// Where (indexes from the top) the innermost symbol `line` is in.
fn here(list: &[Symbol], line: u32, at: &mut Vec<usize>) {
    if let Some(i) = list.iter().rposition(|s| s.start.0 <= line && line <= s.end.0) {
        at.push(i);
        here(&list[i].children, line, at);
    }
}

/// The names of the symbols at `at`, from the top.
fn names(list: &[Symbol], at: &[usize]) -> Vec<String> {
    let (mut l, mut out) = (list, Vec::new());
    for &i in at {
        let Some(s) = l.get(i) else { break };
        out.push(s.name.clone());
        l = &s.children;
    }
    out
}

fn count(list: &[Symbol]) -> usize {
    list.iter().map(|s| 1 + count(&s.children)).sum()
}

impl App {
    pub(in crate::ui_panels) fn ui_outline(&mut self, ui: &mut Ui) {
        let filter_id = self.win.panel_id("outline-filter");
        let o = &mut self.win.lsp.outline;
        let mut keys = None;
        ui.horizontal(|ui| {
            keys = Some(crate::widgets::list_field(ui, &mut o.filter, "filter: a symbol's name", ui.available_width(), filter_id, false, &mut o.sel, usize::MAX));
        });
        let keys = keys.unwrap();
        // Esc in the filter (egui lets it go): what is typed cleared.
        if keys.response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            o.filter.clear();
        }
        let (idx, name, symbols, line) = match self.outline_now() {
            OutlineNow::Says(words) => {
                ui.add_space(6.0);
                ui.label(RichText::new(words).size(12.0).color(theme::text_dim()));
                return;
            }
            OutlineNow::Asking(name) => {
                let waited = self.win.lsp.outline.waited().as_secs();
                let words = if waited >= 10 { format!("still waiting for {name} ({waited} s): a big file, or the server still reading the project\u{2026}") } else { format!("asking {name} for the file's symbols\u{2026}") };
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.add(egui::Label::new(RichText::new(words).size(12.0).color(theme::text_dim())).wrap());
                });
                return;
            }
            OutlineNow::Symbols { idx, name, symbols, line } => (idx, name, symbols, line),
        };
        let list = match symbols.as_ref() {
            Err(e) => {
                ui.add_space(6.0);
                ui.colored_label(theme::error(), e);
                return;
            }
            Ok(list) => list,
        };
        let Some(f) = self.tab_doc(idx) else { return };
        let file_key = (f.host.clone(), f.path.clone());
        let file = file_key.1.rsplit(['/', '\\']).next().unwrap_or(&file_key.1).to_string();
        ui.label(RichText::new(format!("{file} \u{00b7} {} symbols ({name})", count(list))).size(11.0).color(theme::text_faint()));
        if list.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new(format!("{name} finds no symbols in this file.")).size(12.0).color(theme::text_dim()));
            return;
        }
        let o = &self.win.lsp.outline;
        let tf = find::TextFilter::new(&o.filter);
        let filtering = !o.filter.trim().is_empty();
        let folds = o.folded.get(&file_key);
        let folded = |key: &[String]| folds.is_some_and(|f| f.contains(key));
        let mut shown = Vec::new();
        rows(list, &[], &[], filtering.then_some(&tf), &folded, &mut shown);
        let sel_now = o.sel.min(shown.len().saturating_sub(1));
        let mut at = Vec::new();
        here(list, line, &mut at);
        // Marked: the row shown nearest it (a folded one holding it).
        let marked = shown.iter().enumerate().filter(|(_, r)| at.starts_with(&r.at)).max_by_key(|(_, r)| r.at.len()).map(|(i, r)| (i, r.at.clone()));
        let follow = marked.as_ref().filter(|(_, m)| o.followed.as_ref() != Some(m)).map(|(i, _)| *i);
        // The row chosen with the keys, while the filter has them.
        let sel = ui.memory(|m| m.has_focus(filter_id)).then_some(sel_now);
        if filtering && shown.is_empty() {
            ui.add_space(6.0);
            ui.label(RichText::new("no symbol found by the filter").size(12.0).color(theme::text_dim()));
        }
        let mut go: Option<(u32, u32)> = None;
        let mut fold: Option<Vec<String>> = None;
        if let (Some(s), true) = (sel, keys.enter) {
            go = shown.get(s).map(|r| (r.sym.line, r.sym.col));
        }
        let view = ui.available_height();
        let mut area = crate::widgets::rows_in_view(ui, ScrollArea::vertical().auto_shrink([false, false]), "outline-rows", ROW, view, sel.unwrap_or(0), sel.is_some() && keys.moved);
        if let (Some(i), false) = (follow, sel.is_some() && keys.moved) {
            // The cursor's symbol moved: brought to the middle.
            area = area.vertical_scroll_offset((i as f32 * ROW - (view - ROW) / 2.0).max(0.0));
        }
        let spacing = ui.spacing().item_spacing.y;
        area.show_rows(ui, ROW - spacing, shown.len(), |ui, range| {
            for (i, r) in shown.iter().enumerate().take(range.end).skip(range.start) {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW - spacing), Sense::click());
                let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                if marked.as_ref().is_some_and(|(m, _)| *m == i) {
                    p.rect_filled(rect, 3.0, theme::selection());
                }
                crate::widgets::row_fill(ui, rect, sel == Some(i), resp.hovered());
                let x = rect.left() + 4.0 + r.depth as f32 * 14.0;
                if let (Some(open), false) = (r.open, filtering) {
                    p.text(pos2(x + 5.0, rect.center().y), Align2::CENTER_CENTER, if open { "\u{25be}" } else { "\u{25b8}" }, FontId::proportional(11.0), theme::text_dim());
                }
                let name_x = x + 14.0;
                let g = p.layout_no_wrap(r.sym.name.clone(), FontId::proportional(12.5), kind_color(r.sym.kind));
                let w = g.size().x;
                p.galley(pos2(name_x, rect.center().y - g.size().y / 2.0), g, theme::text());
                p.text(pos2(name_x + w + 6.0, rect.center().y), Align2::LEFT_CENTER, lsp::kind_name(r.sym.kind), FontId::proportional(11.0), theme::text_faint());
                let resp = resp.on_hover_ui(|ui| {
                    if !r.sym.detail.is_empty() {
                        ui.label(&r.sym.detail);
                    }
                    ui.label(format!("{} \u{00b7} line {}", lsp::kind_name(r.sym.kind), r.sym.line.saturating_add(1)));
                });
                if resp.clicked() {
                    // Its arrow folds it; anywhere else goes to it.
                    let on_arrow = r.open.is_some() && !filtering && resp.interact_pointer_pos().is_some_and(|q| q.x < name_x);
                    if on_arrow {
                        fold = Some(r.key.clone());
                    } else {
                        go = Some((r.sym.line, r.sym.col));
                    }
                }
            }
        });
        let o = &mut self.win.lsp.outline;
        o.sel = sel_now;
        o.here = names(list, &at);
        if let Some((_, m)) = marked {
            o.followed = Some(m);
        }
        if let Some(key) = fold {
            let f = o.folded.entry(file_key).or_default();
            if !f.remove(&key) {
                f.insert(key);
            }
        }
        if let Some((line, col)) = go {
            self.outline_go(idx, line, col);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn sym(name: &str, start: u32, end: u32, children: Vec<Symbol>) -> Symbol {
        Symbol { name: name.into(), kind: 12, line: start, start: (start, 0), end: (end, 0), children, ..Default::default() }
    }

    /// The rows: folded ones' children left out; filtered, those found and
    /// what holds them, all unfolded; the symbol a line is in, innermost;
    /// two of one name apart.
    #[test]
    fn the_outline_shows_its_tree() {
        let list = vec![
            sym("A", 0, 9, vec![sym("open", 1, 3, vec![]), sym("close", 4, 8, vec![sym("inner", 5, 6, vec![])])]),
            sym("b", 10, 12, vec![]),
            sym("A", 13, 15, vec![sym("x", 14, 14, vec![])]),
        ];
        let names_of = |filter: &str, folded: &[&str]| {
            let tf = find::TextFilter::new(filter);
            let folded: HashSet<Vec<String>> = folded.iter().map(|f| f.split('/').map(String::from).collect()).collect();
            let mut out = Vec::new();
            rows(&list, &[], &[], (!filter.is_empty()).then_some(&tf), &|n| folded.contains(n), &mut out);
            out.iter().map(|r| format!("{}{}{}", "  ".repeat(r.depth), r.sym.name, match r.open { Some(true) => " -", Some(false) => " +", None => "" })).collect::<Vec<_>>()
        };
        assert_eq!(names_of("", &[]), ["A -", "  open", "  close -", "    inner", "b", "A -", "  x"]);
        assert_eq!(names_of("", &["A#0/close#0"]), ["A -", "  open", "  close +", "b", "A -", "  x"]);
        assert_eq!(names_of("", &["A#0"]), ["A +", "b", "A -", "  x"], "the other A not folded with it");
        assert_eq!(names_of("", &["A#1"]), ["A -", "  open", "  close -", "    inner", "b", "A +"]);
        assert_eq!(names_of("inn", &["A#0"]), ["A -", "  close -", "    inner"], "found within a folded one");
        assert!(names_of("zzz", &[]).is_empty());
        let at = |line: u32| {
            let mut v = Vec::new();
            here(&list, line, &mut v);
            (v.clone(), names(&list, &v).join("/"))
        };
        assert_eq!(at(0), (vec![0], "A".into()));
        assert_eq!(at(2), (vec![0, 0], "A/open".into()));
        assert_eq!(at(5), (vec![0, 1, 0], "A/close/inner".into()));
        assert_eq!(at(7), (vec![0, 1], "A/close".into()));
        assert_eq!(at(11), (vec![1], "b".into()));
        assert_eq!(at(14), (vec![2, 0], "A/x".into()), "the second A, not the first");
        assert_eq!(at(20), (vec![], String::new()));
        assert_eq!(count(&list), 7);
    }
}
