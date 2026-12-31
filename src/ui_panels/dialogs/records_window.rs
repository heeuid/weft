//! Privacy: what weft records and keeps, and for how long.

use super::*;

pub(in crate::ui_panels) fn secs_input(ui: &mut Ui, id: &str, secs: &mut u64, zero: &str) -> bool {
    use crate::secret::{split_secs, UNITS};
    let unit_id = Id::new(("secs-unit", id));
    let (mut v, mut u) = split_secs(*secs);
    // Keep the unit last chosen while it still fits the value.
    if let Some(saved) = ui.data(|d| d.get_temp::<usize>(unit_id)) {
        if (*secs).is_multiple_of(UNITS[saved].1) {
            (v, u) = (*secs / UNITS[saved].1, saved);
        }
    }
    // "never" while shown, but a plain 0 once clicked to type a number (the
    // DragValue's id is the next auto id; it has focus while being typed in).
    let editing = ui.memory(|m| m.has_focus(ui.next_auto_id()));
    let zero = if editing { "0".to_string() } else { zero.to_string() };
    let mut changed = ui.add(egui::DragValue::new(&mut v).range(0..=100_000).speed(0.25).custom_formatter(move |x, _| if x == 0.0 { zero.clone() } else { format!("{x}") })).changed();
    egui::ComboBox::from_id_salt(("secs-combo", id)).width(76.0).selected_text(UNITS[u].0).show_ui(ui, |ui| {
        for (i, (name, _)) in UNITS.iter().enumerate() {
            changed |= ui.selectable_value(&mut u, i, *name).changed();
        }
    });
    ui.data_mut(|d| d.insert_temp(unit_id, u));
    if changed {
        *secs = v * UNITS[u].1;
    }
    changed
}

impl App {
    pub fn open_records_window(&mut self) {
        let root = self.model.data.root.clone();
        self.model.records_window = Some(crate::records::Item::ALL.iter().map(|&i| (i, i.size(&root))).collect());
    }

    /// What is kept on disk and for how long, item by item.
    pub fn ui_records_window(&mut self, ctx: &egui::Context) {
        use crate::records::Item;
        let Some(sizes) = self.model.records_window.take() else { return };
        let mut open = true;
        let mut changed = false;
        let mut delete: Option<Item> = None;
        let mut pw_changed = false;
        let dir = self.model.data.root.display().to_string();
        crate::widgets::dialog(ctx, "Privacy", vec2(560.0, 680.0)).open(&mut open).resizable(false).show(ctx, |ui| {
            // Taller than a small window: it scrolls.
            ScrollArea::vertical().show(ui, |ui| {
                ui.label(RichText::new(format!("Kept in {dir}")).size(11.5).color(theme::text_faint()));
                ui.add_space(4.0);
                egui::Grid::new("records-grid").num_columns(5).spacing([14.0, 8.0]).show(ui, |ui| {
                    for h in ["", "Keep", "Up to", "Now", ""] {
                        ui.label(RichText::new(h).size(11.5).color(theme::text_dim()));
                    }
                    ui.end_row();
                    for (item, size) in &sizes {
                        let rule = item.rule_mut(&mut self.model.settings.records);
                        changed |= ui.checkbox(&mut rule.on, item.label()).on_hover_text(item.hint()).changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut rule.keep_days).range(0..=3650).speed(0.5).custom_formatter(|v, _| if v == 0.0 { "forever".into() } else { format!("{v} days") }))
                            .on_hover_text("drag or type; 0 = forever")
                            .changed();
                        changed |= ui
                            .add(egui::DragValue::new(&mut rule.max_mb).range(0..=100_000).speed(1.0).custom_formatter(|v, _| if v == 0.0 { "no limit".into() } else { format!("{v} MB") }))
                            .on_hover_text(if *item == Item::History { "per host; drag or type; 0 = no limit" } else { "drag or type; 0 = no limit" })
                            .changed();
                        ui.label(RichText::new(human_size(*size)).size(12.0).color(theme::text_dim()));
                        ui.menu_button(RichText::new("Delete…").size(12.0), |ui| {
                            if ui.button(RichText::new(format!("Delete all {}", item.label().to_lowercase())).color(theme::error())).clicked() {
                                delete = Some(*item);
                                ui.close_menu();
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Output kept per command:");
                    changed |= ui
                        .add(egui::DragValue::new(&mut self.model.settings.records.output_kb).range(0..=1_000_000).speed(4.0).custom_formatter(|v, _| if v == 0.0 { "all".into() } else { format!("{v} KB") }))
                        .on_hover_text("longer output keeps its start and end; 0 = all of it")
                        .changed();
                });
                ui.add_space(8.0);
                ui.separator();
                ui.label(RichText::new("ssh passwords in memory").strong());
                ui.label(
                    RichText::new(format!(
                        "{} held now. Never written to disk; ssh gets one through a one-time ticket, not its environment.\n\
                         Keys + ssh-agent are better still: then weft holds no password at all.",
                        self.model.auth.secrets.len()
                    ))
                    .size(11.0)
                    .color(theme::text_faint()),
                );
                let pw = &mut self.model.settings.passwords;
                let how = if cfg!(windows) { "Encrypt them (ChaCha20, key sealed by Windows)" } else { "Encrypt them (ChaCha20)" };
                pw_changed |= ui.checkbox(&mut pw.encrypt, how).changed();
                ui.add_enabled_ui(pw.encrypt, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("New key every");
                        pw_changed |= secs_input(ui, "pw-rotate", &mut pw.rotate_secs, "never");
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Forget a password unused for");
                    pw_changed |= secs_input(ui, "pw-forget", &mut pw.forget_secs, "never");
                });
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Limits apply at start and every hour; dated files go a whole day at a time.\n\
                         Keystrokes are written only to serial console logs (what was sent to the device, a password at its login too).\n\
                         A command typed with a leading space is left out of commands and history.",
                    )
                    .size(11.0)
                    .color(theme::text_faint()),
                );
            });
        });
        let mut sizes = sizes;
        if let Some(item) = delete {
            let n = crate::records::delete_all(&self.model.data.root, item);
            if item == Item::Commands {
                self.model.records = None;
            }
            self.toast(format!("{}: deleted {n} file(s)", item.label()), ToastKind::Info);
            let root = self.model.data.root.clone();
            sizes = Item::ALL.iter().map(|&i| (i, i.size(&root))).collect();
        }
        if changed {
            self.records_changed();
        }
        if pw_changed {
            self.model.auth.secrets.configure(self.model.settings.passwords);
            self.save_settings();
        }
        if open {
            self.model.records_window = Some(sizes);
        }
    }
}

#[cfg(test)]
mod tests {

    /// One frame of a seconds field; the texts drawn and where.
    fn secs_frame(ctx: &egui::Context, secs: &mut u64, events: Vec<egui::Event>) -> Vec<(String, egui::Pos2)> {
        let input = egui::RawInput { events, screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(600.0, 300.0))), ..Default::default() };
        let out = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                ui.horizontal(|ui| {
                    super::secs_input(ui, "t", secs, "never");
                });
            });
        });
        out.shapes
            .into_iter()
            .filter_map(|s| match s.shape {
                egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos + t.galley.rect.center().to_vec2())),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn never_reads_zero_once_clicked() {
        let ctx = egui::Context::default();
        let mut secs = 0;
        secs_frame(&ctx, &mut secs, vec![]);
        let shown = secs_frame(&ctx, &mut secs, vec![]);
        let at = shown.iter().find(|t| t.0 == "never").expect("never shown").1;
        let click = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() };
        secs_frame(&ctx, &mut secs, vec![egui::Event::PointerMoved(at)]);
        secs_frame(&ctx, &mut secs, vec![click(true)]);
        secs_frame(&ctx, &mut secs, vec![click(false)]);
        let editing = secs_frame(&ctx, &mut secs, vec![]);
        let texts: Vec<&str> = editing.iter().map(|t| t.0.as_str()).collect();
        assert!(texts.contains(&"0") && !texts.contains(&"never"), "while typing: {texts:?}");
        assert_eq!(secs, 0);
        // Clicking away shows "never" again.
        let away = egui::pos2(500.0, 250.0);
        secs_frame(&ctx, &mut secs, vec![egui::Event::PointerMoved(away)]);
        secs_frame(&ctx, &mut secs, vec![egui::Event::PointerButton { pos: away, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() }]);
        secs_frame(&ctx, &mut secs, vec![egui::Event::PointerButton { pos: away, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() }]);
        let after = secs_frame(&ctx, &mut secs, vec![]);
        assert!(after.iter().any(|t| t.0 == "never"), "after: {:?}", after.iter().map(|t| &t.0).collect::<Vec<_>>());
    }
}
