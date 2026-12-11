//! A program in a terminal asking for this PC's clipboard (OSC 52 "?":
//! Neovim's "+p over ssh). What is copied can be a password or a token,
//! and the ask can come in any output (a file shown, a server's banner),
//! so it is asked of the user each time: Enter gives it the clipboard as
//! it is now, Esc gives it nothing (an empty answer: it does not wait).
//! While it is asked no key reaches a terminal, and Enter (or the button)
//! counts only after the question has been in view a moment with nothing
//! typed: an Enter meant for the shell is never a yes (crate::modal).

use crate::app::{App, ToastKind};
use base64::Engine;
use std::time::{Duration, Instant};

/// How long the clipboard's text may take to come, once asked for (an
/// empty clipboard sends none: a paste of the user's own after it is
/// theirs, not the program's).
pub const READ_WAIT: Duration = Duration::from_secs(1);

/// A program refused asks again within this: refused again, unasked.
const REFUSED_FOR: Duration = Duration::from_secs(10);

/// A paste the system makes with no key held: the answer to RequestPaste
/// (one the user makes holds Ctrl, Shift or ⌘).
pub fn unasked_paste(m: egui::Modifiers) -> bool {
    !(m.ctrl || m.mac_cmd || m.shift || m.alt)
}

/// An ask for the clipboard: the pane and its host, how to answer (the
/// target named, BEL or ST at the end), and since when.
pub struct ClipRead {
    pub pane: usize,
    pub host: String,
    pub target: String,
    pub bell: bool,
    pub at: Instant,
    pub quiet: crate::modal::Quiet,
}

/// The OSC 52 answer: the text, or nothing.
pub fn answer(target: &str, bell: bool, text: &str) -> Vec<u8> {
    let data = base64::engine::general_purpose::STANDARD.encode(text);
    let end = if bell { "\x07" } else { "\x1b\\" };
    format!("\x1b]52;{target};{data}{end}").into_bytes()
}

impl App {
    /// A program asks for the clipboard: asked of the user, one at a time
    /// (another meanwhile gets nothing).
    pub fn ask_clip_read(&mut self, pane: usize, host: String, target: String, bell: bool) {
        let refused = self.model.clip_refused.is_some_and(|(p, t)| p == pane && t.elapsed() < REFUSED_FOR);
        if self.win.clip_read.is_some() || self.win.clip_reply.is_some() || refused {
            self.send_clip(pane, &answer(&target, bell, ""));
            return;
        }
        self.win.clip_read = Some(ClipRead { pane, host, target, bell, at: Instant::now(), quiet: Default::default() });
    }

    fn send_clip(&mut self, pane: usize, bytes: &[u8]) {
        if let Some(p) = self.model.panes.get_mut(&pane) {
            p.send(bytes);
        }
    }

    /// Before the terminal sees the keys: Enter allows, Esc refuses; and the
    /// clipboard's text, once it comes, goes to the program that asked.
    pub fn clip_read_keys(&mut self, ctx: &egui::Context) {
        if self.win.clip_read.as_ref().is_some_and(|r| !self.model.panes.contains_key(&r.pane)) {
            self.win.clip_read = None;
        }
        if let Some(r) = self.win.clip_read.as_mut() {
            match r.quiet.keys(ctx) {
                Some(crate::modal::Said::Esc) => self.clip_refuse(),
                Some(crate::modal::Said::Enter) => self.clip_allow(ctx),
                None => {}
            }
        }
        let Some(r) = self.win.clip_reply.as_ref() else { return };
        let text = ctx.input_mut(|i| {
            if !unasked_paste(i.modifiers) {
                return None;
            }
            let at = i.events.iter().position(|e| matches!(e, egui::Event::Paste(_)))?;
            match i.events.remove(at) {
                egui::Event::Paste(s) => Some(s),
                _ => None,
            }
        });
        let late = r.at.elapsed() > READ_WAIT;
        if text.is_none() && !late {
            ctx.request_repaint_after(Duration::from_millis(50));
            return;
        }
        let Some(r) = self.win.clip_reply.take() else { return };
        // A paste asked for meanwhile (F5) waits for the same text: given.
        if let Some(t) = text.as_ref() {
            let asked = self.model.panes.iter_mut().find(|(_, p)| p.paste_asked.is_some_and(|a| a.elapsed() < READ_WAIT)).map(|(id, p)| {
                p.paste_asked = None;
                *id
            });
            if let Some(id) = asked {
                self.paste_or_ask(id, t.clone());
            }
        }
        let text = text.unwrap_or_default();
        self.send_clip(r.pane, &answer(&r.target, r.bell, &text));
        if late {
            self.toast(format!("{}: the clipboard could not be read: nothing sent", r.host), ToastKind::Error);
        } else {
            self.toast(format!("{}: sent the clipboard ({} chars)", r.host, text.chars().count()), ToastKind::Ok);
        }
    }

    fn clip_allow(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.win.clip_read.take() else { return };
        r.at = Instant::now();
        self.win.clip_reply = Some(r);
        ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        self.win.focus_term = true;
    }

    fn clip_refuse(&mut self) {
        let Some(r) = self.win.clip_read.take() else { return };
        self.model.clip_refused = Some((r.pane, Instant::now()));
        self.send_clip(r.pane, &answer(&r.target, r.bell, ""));
        self.toast(format!("{}: the clipboard was not given", r.host), ToastKind::Info);
        self.win.focus_term = true;
    }

    /// The question, while one is asked.
    pub fn ui_clip_read(&mut self, ctx: &egui::Context) {
        let Some(r) = self.win.clip_read.as_mut() else { return };
        r.quiet.shown();
        let ready = r.quiet.ready(ctx);
        let host = r.host.clone();
        let (mut allow, mut refuse) = (false, false);
        crate::widgets::dialog(ctx, "Clipboard", egui::vec2(420.0, 140.0)).question().resizable(false).show(ctx, |ui| {
            ui.label(egui::RichText::new(format!("A program on {host} asks for this PC's clipboard.")).size(13.5).strong());
            ui.label(egui::RichText::new("It gets what is copied now (a password or a token too). Such an ask can come in any output a terminal shows, so allow only what you started (\"+p in Neovim). Keys wait until you answer.").size(12.0).color(crate::theme::text_dim()));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                allow = ui.add_enabled(ready, egui::Button::new("Give it (Enter)")).clicked();
                refuse = ui.button("Not now (Esc)").clicked();
            });
        });
        if allow {
            self.clip_allow(ctx);
        } else if refuse {
            self.clip_refuse();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_answer_ends_as_the_ask_did() {
        assert_eq!(answer("c", true, "hi"), b"\x1b]52;c;aGk=\x07");
        assert_eq!(answer("c", false, ""), b"\x1b]52;c;\x1b\\");
    }
}
