//! Graphics: the renderer weft draws with (wgpu or OpenGL), used from the next start.

use super::*;

impl App {
    /// "Graphics backend…": how weft draws. "auto" is the steadiest for the
    /// system (wgpu on DirectX 12 on Windows, on Metal on macOS; OpenGL on
    /// Linux); wgpu and OpenGL can be chosen. Kept in settings ("renderer")
    /// and used from the next start (the window is made with it); "Save and
    /// restart" starts again at once, with the same tabs.
    pub fn ui_graphics_window(&mut self, ctx: &egui::Context) {
        let Some(mut choice) = self.model.graphics_window.take() else { return };
        let mut open = true;
        let mut save = false;
        let mut restart = false;
        let auto_is = if cfg!(windows) {
            "wgpu on DirectX 12"
        } else if cfg!(target_os = "macos") {
            "wgpu on Metal"
        } else {
            "OpenGL"
        };
        let wgpu_is = if cfg!(windows) {
            "DirectX 12"
        } else if cfg!(target_os = "macos") {
            "Metal"
        } else {
            "Vulkan"
        };
        crate::widgets::dialog(ctx, "Graphics backend", vec2(460.0, 300.0)).open(&mut open).resizable(false).show(ctx, |ui| {
            ui.label(RichText::new(format!("Now: {}", if self.model.graphics.is_empty() { "not known" } else { self.model.graphics.as_str() })).size(11.5).color(theme::text_dim()));
            ui.add_space(6.0);
            ui.radio_value(&mut choice, "auto".to_string(), format!("auto: the steadiest here ({auto_is})"));
            ui.radio_value(&mut choice, "wgpu".to_string(), format!("wgpu ({wgpu_is})"));
            ui.radio_value(&mut choice, "opengl".to_string(), "OpenGL");
            ui.add_space(6.0);
            ui.label(
                RichText::new("Used from the next start. If wgpu cannot start here, weft starts on OpenGL and says so in its log.")
                    .size(11.0)
                    .color(theme::text_faint()),
            );
            ui.horizontal(|ui| {
                if ui.button("Save").clicked() {
                    save = true;
                }
                if ui.button("Save and restart").clicked() {
                    save = true;
                    restart = true;
                }
            });
        });
        if save {
            self.model.settings.renderer = if choice == "auto" { String::new() } else { choice.clone() };
            self.save_settings();
            self.model.data.log(&format!("graphics backend set to {choice}, from the next start"));
            if restart {
                self.restart();
            } else {
                self.toast(format!("graphics backend: {choice}, from the next start"), crate::app::ToastKind::Info);
            }
        } else if open {
            self.model.graphics_window = Some(choice);
        }
    }
}
