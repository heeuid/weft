//! Keys held back while weft asks something (a program wants the
//! clipboard, a paste of several lines, closing what is running): Enter
//! and Esc answer, and no key reaches a terminal or a field behind. Enter
//! counts only once the question has been in view a moment with nothing
//! typed and weft in front: an Enter meant for the shell is never a yes.

use std::time::{Duration, Instant};

/// In view this long, with no key pressed and weft in front, before Enter
/// answers.
pub const SEEN_FIRST: Duration = Duration::from_millis(600);

/// Since when the question is in view with nothing typed (None: not drawn
/// yet).
#[derive(Default)]
pub struct Quiet {
    pub since: Option<Instant>,
}

/// What this frame's keys answered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Said {
    Enter,
    Esc,
}

impl Quiet {
    /// Drawn: the moment counts from the first frame it is shown.
    pub fn shown(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }

    /// Enter would answer now.
    pub fn ready(&self, ctx: &egui::Context) -> bool {
        self.since.is_some_and(|t| t.elapsed() >= SEEN_FIRST) && ctx.input(|i| i.focused)
    }

    /// Takes every key of this frame: Esc (no other key held) answers once
    /// shown, Enter once ready; any other key, an early Enter or weft not
    /// in front starts the moment again.
    pub fn keys(&mut self, ctx: &egui::Context) -> Option<Said> {
        let (enter, esc, busy) = ctx.input_mut(|i| {
            let plain = i.modifiers.is_none();
            let (mut enter, mut esc, mut busy) = (false, false, !i.focused);
            i.events.retain(|e| match e {
                egui::Event::Key { key, pressed, .. } => {
                    if *pressed {
                        match key {
                            egui::Key::Enter if plain => enter = true,
                            egui::Key::Escape if plain => esc = true,
                            _ => busy = true,
                        }
                    }
                    false
                }
                egui::Event::Text(_) | egui::Event::Ime(_) | egui::Event::Paste(_) | egui::Event::Copy | egui::Event::Cut => {
                    busy = true;
                    false
                }
                _ => true,
            });
            (enter, esc, busy)
        });
        let ready = !busy && self.since.is_some_and(|t| t.elapsed() >= SEEN_FIRST);
        if esc && self.since.is_some() {
            return Some(Said::Esc);
        }
        if enter && ready {
            return Some(Said::Enter);
        }
        if (enter || busy) && self.since.is_some() {
            self.since = Some(Instant::now());
        }
        let left = self.since.map_or(SEEN_FIRST, |t| SEEN_FIRST.saturating_sub(t.elapsed()));
        ctx.request_repaint_after(left.max(Duration::from_millis(16)));
        None
    }
}
