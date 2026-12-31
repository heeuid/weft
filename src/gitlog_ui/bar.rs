//! The History's head: what is looked for, which branches the log shows.

use super::*;

/// The search. True: ask for the log again.
pub(super) fn search(ui: &mut Ui, h: &mut History, q_id: egui::Id, behind: bool) -> bool {
    let mut ask = false;
    ui.horizontal(|ui| {
        let r = crate::widgets::field(ui, TextEdit::singleline(&mut h.query).id(q_id).hint_text(h.find.hint()).desired_width((ui.available_width() - 90.0).max(80.0)));
        if r.changed() {
            h.typed_at = Some(Instant::now());
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            ask = true;
        }
        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) && !h.query.is_empty() && !behind {
            h.query.clear();
            ask = true;
        }
        egui::ComboBox::from_id_salt("git-log-find").width(70.0).selected_text(RichText::new(h.find.label()).size(12.0)).show_ui(ui, |ui| {
            for f in Find::ALL {
                if ui.selectable_value(&mut h.find, f, f.label()).on_hover_text(f.hint()).clicked() {
                    ask = true;
                }
            }
        });
    });
    ask
}

/// Which branches the log shows, read it again, what it is compared with.
/// True: ask for the log again.
pub(super) fn tools(ui: &mut Ui, h: &mut History) -> bool {
    let mut ask = false;
    ui.horizontal(|ui| {
        ask |= branches(ui, h);
        if crate::icons::button(ui, crate::icons::Icon::Refresh, "read the log again").clicked() {
            ask = true;
        }
        if !h.query.trim().is_empty() && ui.small_button("clear").clicked() {
            h.query.clear();
            ask = true;
        }
        if h.loading {
            ui.spinner();
        }
        if let Some(b) = &h.base {
            ui.label(RichText::new(format!("comparing with {}", &b[..b.len().min(7)])).size(11.5).color(theme::warn()));
            if ui.small_button("✕").on_hover_text("no base to compare with").clicked() {
                h.base = None;
            }
        }
    });
    ask
}

/// Which branches the log shows: the one checked out, all, or those chosen
/// (as a Git GUI's branch filter).
fn branches(ui: &mut Ui, h: &mut History) -> bool {
    let mut ask = false;
    let which = if h.all {
        "all".to_string()
    } else {
        match h.refs.as_slice() {
            [] => "current".to_string(),
            [one] => gitlog::ref_short(one).to_string(),
            more => format!("{} chosen", more.len()),
        }
    };
    ui.menu_button(RichText::new(format!("Branches: {which}")).size(12.0), |ui| {
        ui.set_width(300.0);
        if ui.radio(!h.all && h.refs.is_empty(), "the one checked out (HEAD)").clicked() {
            (h.all, ask) = (false, true);
            h.refs.clear();
        }
        if ui.radio(h.all, "all branches and tags").clicked() {
            (h.all, ask) = (true, true);
            h.refs.clear();
        }
        ui.separator();
        // Given the keys on opening; Up/Down choose a branch, Enter
        // ticks it (or unticks), the menu staying open.
        let keys = crate::widgets::list_field(ui, &mut h.ref_query, "find a branch or tag\u{2026}", f32::INFINITY, ui.id().with("refs-q"), true, &mut h.ref_sel, usize::MAX);
        let keyed = keys.response.has_focus();
        let tf = crate::find::TextFilter::new(&h.ref_query);
        let mut n = 0;
        ScrollArea::vertical().max_height(360.0).min_scrolled_height(360.0).show(ui, |ui| {
            if h.known.is_empty() {
                ui.label(RichText::new("no branches yet").size(12.0).color(theme::text_faint()));
            }
            for (title, prefix) in [("Branches", "refs/heads/"), ("Remote branches", "refs/remotes/"), ("Tags", "refs/tags/")] {
                let names: Vec<String> = h.known.iter().filter(|r| r.starts_with(prefix) && tf.hit(gitlog::ref_short(r))).cloned().collect();
                if names.is_empty() {
                    continue;
                }
                ui.label(RichText::new(title).size(11.5).color(theme::text_faint()));
                for r in names {
                    let chosen = keyed && n == h.ref_sel;
                    n += 1;
                    let mut on = h.refs.contains(&r);
                    let under = ui.painter().add(egui::Shape::Noop);
                    let resp = ui.checkbox(&mut on, gitlog::ref_short(&r)).on_hover_text(&r);
                    if chosen {
                        ui.painter().set(under, egui::Shape::rect_filled(resp.rect.expand(2.0), egui::CornerRadius::same(4), theme::tint(theme::accent(), 45)));
                        if keys.moved {
                            resp.scroll_to_me(None);
                        }
                        if keys.enter {
                            on = !on;
                        }
                    }
                    if resp.changed() || (chosen && keys.enter) {
                        if on {
                            h.refs.push(r.clone());
                        } else {
                            h.refs.retain(|x| x != &r);
                        }
                        (h.all, ask) = (false, true);
                    }
                }
            }
            if n == 0 && !h.known.is_empty() {
                crate::widgets::none_found(ui, "no branch or tag matches");
            }
        });
        h.ref_sel = h.ref_sel.min(n.saturating_sub(1));
    })
    .response
    .on_hover_text("which branches' commits the log shows: the one checked out, all, or those you tick");
    ask
}

/// Is what is typed asked for now? Found as typed, 0.4 s after the last
/// key (it was on Enter only), as the Search tab. On Enter: a hash (part of
/// one is no commit) and content (git log -S reads the whole history: not
/// one per pause). A whole path too as typed: whether it is in the work
/// tree is git's to say (C:\Users\RUNNER~1 or /var on a Mac, the same
/// folder as the work tree's, does not read as in it).
pub(super) fn ask_now(ui: &Ui, h: &mut History, mut ask: bool) -> bool {
    if let Some(t) = h.typed_at {
        let shown = h.shown.as_ref().map(|s| (s.0.as_str(), s.1));
        let wait = if h.query.trim().is_empty() { std::time::Duration::ZERO } else { std::time::Duration::from_millis(400) };
        let on_enter = matches!(h.find, Find::Hash | Find::Content) && !h.query.trim().is_empty();
        if ask || on_enter || shown == Some((h.query.as_str(), h.find)) {
            h.typed_at = None;
        } else if t.elapsed() >= wait {
            (ask, h.typed_at) = (true, None);
        } else {
            ui.ctx().request_repaint_after(wait.saturating_sub(t.elapsed()));
        }
    }
    if ask && h.find == Find::Hash && gitlog::option_like(&h.query) {
        ask = false;
        h.error = Some(format!("{}: not a commit, a branch or a tag", h.query.trim()));
    }
    ask
}
