//! The agent's password, asked when keys and ssh-agent are refused.

use super::*;

impl App {
    /// "The agent needs a password" dialog (opened automatically when keys /
    /// ssh-agent are refused, or from the status bar).
    pub fn ui_auth(&mut self, ctx: &egui::Context) {
        let Some((host, mut password)) = self.model.auth_prompt.take() else { return };
        let mut submit = false;
        let mut keep = true;
        let area = egui::Area::new(self.win.id("auth")).anchor(Align2::CENTER_TOP, vec2(0.0, 90.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).fill(theme::bg_raised()).corner_radius(CornerRadius::same(8)).inner_margin(12.0).show(ui, |ui| {
                ui.set_width(420.0);
                ui.label(RichText::new(format!("Password for {host}")).size(15.0).color(theme::text()));
                ui.label(
                    RichText::new("Keys / ssh-agent were not accepted, so the file panel, editor, search and procs are offline. Enter the ssh password to use it instead (kept in memory for this session only).")
                        .size(11.5)
                        .color(theme::text_faint()),
                );
                ui.add_space(6.0);
                if take_key(ui, Key::Escape, |_| true) {
                    keep = false;
                }
                let r = crate::widgets::field(ui, TextEdit::singleline(&mut password).password(true).hint_text("ssh password").desired_width(f32::INFINITY));
                // Enter is Connect. (Asked as "lost its focus", it never was:
                // the field takes the focus back every frame.)
                if (r.has_focus() || r.lost_focus()) && ui.input(|i| i.key_pressed(Key::Enter)) && !password.is_empty() {
                    submit = true;
                }
                r.request_focus();
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!password.is_empty(), egui::Button::new("Connect")).clicked() {
                            submit = true;
                        }
                        if ui.button("Not now").clicked() {
                            keep = false;
                        }
                    });
                });
            });
        });
        if clicked_outside(ctx, area.response.rect) {
            keep = false;
        }
        if submit {
            self.set_password(&host, password);
            self.win.focus_term = true;
        } else if keep {
            self.model.auth_prompt = Some((host, password));
        } else {
            self.win.focus_term = true;
        }
    }
}
