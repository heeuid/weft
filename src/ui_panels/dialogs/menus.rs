//! The font and theme menus.

use super::*;

impl App {
    /// Theme picker: every theme with a color swatch, plus "follow system".
    /// Font picker: terminal font and icon font, from the built-in fonts,
    /// data/fonts, the system's fonts or a path. A click applies at once.
    pub fn ui_font_menu(&mut self, ctx: &egui::Context) {
        let Some(mut m) = self.win.font_menu.take() else { return };
        let mut open = true;
        let mut chosen: Option<String> = None;
        let mut rescan = false;
        let mut open_failed = None;
        let current = if m.icons { self.model.settings.icon_font.clone() } else { self.model.settings.term_font.clone() };
        let fonts_dir = self.fonts_dir();
        let size = self.model.settings.font_size;
        crate::widgets::dialog(ctx, "Fonts", vec2(440.0, 520.0)).open(&mut open).resizable(true).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if ui.selectable_label(!m.icons, "Terminal font").on_hover_text("text in the terminal and the editor").clicked() {
                    m.icons = false;
                }
                if ui.selectable_label(m.icons, "Icon font").on_hover_text("icons the terminal font lacks (pick a Nerd Font)").clicked() {
                    m.icons = true;
                }
            });
            // Sample in the font in use: Latin, look-alikes, Hangul and Nerd Font icons.
            let sample = "AaBb 0O 1lI {}=> 한글 \u{f1050} \u{e0b0} \u{f07c} \u{f418} \u{e7a8}";
            egui::Frame::new().fill(theme::bg_base()).corner_radius(CornerRadius::same(5)).inner_margin(8.0).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(sample).font(theme::term_font(size)).color(theme::text()));
            });
            ui.label(RichText::new(format!("now: {}", theme::font_label(&current))).size(11.5).color(theme::text_faint()));
            // Given the keys on opening; Up/Down through the fonts shown,
            // Enter takes one (marked: the one chosen so, else the one in use).
            let keys = crate::widgets::list_field(ui, &mut m.query, "filter fonts\u{2026}", f32::INFINITY, ui.id().with("fonts-q"), true, &mut m.sel, usize::MAX);
            let keyed = keys.response.has_focus();
            let tf = find::TextFilter::new(&m.query);
            let shown = |name: &str| tf.hit(name);
            // (Counted as drawn, read after: a Cell.)
            let n = std::cell::Cell::new(0);
            let row = |ui: &mut Ui, name: &str, spec: &str, chosen: &mut Option<String>| {
                let sel = spec == current;
                let picked = keyed && n.get() == m.sel;
                n.set(n.get() + 1);
                let r = ui.selectable_label(if keyed { picked } else { sel }, RichText::new(name).size(13.0)).on_hover_text(spec);
                if picked && keys.moved {
                    r.scroll_to_me(None);
                }
                if (r.clicked() || (picked && keys.enter)) && !sel {
                    *chosen = Some(spec.to_string());
                }
            };
            ScrollArea::vertical().max_height(300.0).min_scrolled_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.label(RichText::new("Built in (Nerd Fonts)").size(11.5).color(theme::text_dim()));
                for (spec, name, _) in theme::BUILTIN_FONTS {
                    if shown(name) {
                        row(ui, name, spec, &mut chosen);
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Your fonts (data/fonts)").size(11.5).color(theme::text_dim()));
                let own: Vec<_> = m.files.iter().filter(|f| f.2).collect();
                if own.is_empty() {
                    ui.label(RichText::new("none yet: put .ttf / .otf files in the fonts folder (below), then Rescan").size(11.5).color(theme::text_faint()));
                }
                for (name, path, _) in own {
                    if shown(name) {
                        row(ui, name, path, &mut chosen);
                    }
                }
                ui.add_space(6.0);
                ui.label(RichText::new("Installed on this computer").size(11.5).color(theme::text_dim()));
                for (name, path, own) in &m.files {
                    if !own && shown(name) {
                        row(ui, name, path, &mut chosen);
                    }
                }
                if n.get() == 0 {
                    crate::widgets::none_found(ui, "no font matches");
                }
            });
            m.sel = m.sel.min(n.get().saturating_sub(1));
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Open fonts folder").on_hover_text(fonts_dir.display().to_string()).clicked() {
                    let _ = std::fs::create_dir_all(&fonts_dir);
                    let opener = if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
                    if let Err(e) = std::process::Command::new(opener).arg(&fonts_dir).spawn() {
                        open_failed = Some(format!("{opener}: {e} (the folder: {})", fonts_dir.display()));
                    }
                }
                if ui.button("Rescan").on_hover_text("look again for fonts added since").clicked() {
                    rescan = true;
                }
            });
            ui.horizontal(|ui| {
                crate::widgets::field(ui, TextEdit::singleline(&mut m.path).hint_text(r"or a font file: C:\…\MyFont.ttf").desired_width(ui.available_width() - 60.0));
                if ui.add_enabled(!m.path.trim().is_empty(), egui::Button::new("Use")).clicked() {
                    chosen = Some(m.path.trim().trim_matches('"').replace('\\', "/"));
                }
            });
            ui.label(RichText::new("Hangul comes from Malgun Gothic when the font has none.").size(11.0).color(theme::text_faint()));
        });
        if rescan {
            m.files = theme::font_files(&fonts_dir);
        }
        if let Some(e) = open_failed {
            self.toast(format!("fonts folder not opened: {e}"), ToastKind::Error);
        }
        let icons = m.icons;
        if open {
            self.win.font_menu = Some(m);
        }
        if let Some(spec) = chosen {
            self.set_font(icons, spec);
        }
    }

    pub fn ui_theme_menu(&mut self, ctx: &egui::Context) {
        let Some(button) = self.win.theme_menu else { return };
        let width = 260.0;
        let screen = ctx.screen_rect();
        // (Below its button, or above it from the status bar.)
        let up = button.top() > screen.center().y;
        let x = (button.left()).clamp(8.0, screen.right() - width - 8.0);
        let (pos, pivot) = if up { (pos2(x, button.top() - 4.0), egui::Align2::LEFT_BOTTOM) } else { (pos2((button.right() - width).clamp(8.0, screen.right() - width - 8.0), button.bottom() + 4.0), egui::Align2::LEFT_TOP) };
        let mut pick = None;
        let mut system = false;
        let mut keep = true;
        let current = self.model.settings.theme.clone();
        let area = egui::Area::new(self.win.id("theme-menu")).fixed_pos(pos).pivot(pivot).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(theme::bg_raised()).corner_radius(CornerRadius::same(8)).inner_margin(6.0).show(ui, |ui| {
                ui.set_width(width - 12.0);
                if take_key(ui, Key::Escape, |_| true) {
                    keep = false;
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Theme").size(12.5).color(theme::text_dim()));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if icons::button(ui, Icon::Cross, "close (Esc)").clicked() {
                            keep = false;
                        }
                    });
                });
                let row = |ui: &mut Ui, swatch: Option<[Color32; 3]>, label: &str, selected: bool| -> bool {
                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                    if selected || resp.hovered() {
                        ui.painter().rect_filled(rect, CornerRadius::same(5), if selected { theme::tint(theme::accent(), 40) } else { theme::bg_hover() });
                    }
                    let mut x = rect.left() + 8.0;
                    if let Some([bg, accent, fg]) = swatch {
                        let chip = egui::Rect::from_min_size(pos2(x, rect.center().y - 8.0), vec2(34.0, 16.0));
                        ui.painter().rect_filled(chip, CornerRadius::same(4), bg);
                        ui.painter().rect_stroke(chip, CornerRadius::same(4), Stroke::new(1.0_f32, theme::border()), egui::StrokeKind::Inside);
                        ui.painter().circle_filled(pos2(chip.left() + 10.0, chip.center().y), 4.0, accent);
                        ui.painter().circle_filled(pos2(chip.left() + 23.0, chip.center().y), 4.0, fg);
                        x = chip.right() + 10.0;
                    }
                    ui.painter().text(pos2(x, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), theme::text());
                    if selected {
                        icons::paint(ui.painter(), egui::Rect::from_min_size(pos2(rect.right() - 22.0, rect.center().y - 7.0), vec2(14.0, 14.0)), Icon::Check, theme::accent());
                    }
                    resp.clicked()
                };
                for (i, id, name, _) in theme::themes() {
                    if row(ui, Some(theme::swatch(i)), name, current == id) {
                        pick = Some(i);
                    }
                }
                ui.separator();
                let dark = theme::themes().find(|t| t.1 == self.model.settings.theme_dark).map(|t| t.2).unwrap_or("?");
                let light = theme::themes().find(|t| t.1 == self.model.settings.theme_light).map(|t| t.2).unwrap_or("?");
                if row(ui, None, "Follow system", current == "system") {
                    system = true;
                }
                ui.label(RichText::new(format!("dark: {dark} · light: {light}")).size(11.0).color(theme::text_faint()));
            });
        });
        // The opening button toggles the menu itself; don't count it as "outside".
        let on_button = ctx.input(|i| i.pointer.press_origin().map(|p| button.contains(p)).unwrap_or(false));
        if clicked_outside(ctx, area.response.rect) && !on_button {
            keep = false;
        }
        if let Some(i) = pick {
            self.pick_theme(i);
        }
        if system {
            self.model.settings.theme = "system".into();
        }
        if !keep {
            self.win.theme_menu = None;
        }
    }
}
