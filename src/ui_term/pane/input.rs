//! A pane's keys, pastes, mouse and wheel.

use super::*;
use crate::keys::{lookup, Shortcut};
use crate::ui_panels::{key_to_app, Cmd};
use egui::Response;

/// Who gets a key press here: weft's copy and paste, or the program.
struct PaneKeys {
    pass: Vec<(crate::app::KeyPass, Vec<Shortcut>)>,
    /// Copy's and paste's keys: done here, with this terminal's selection
    /// and the text pasted.
    clip: Vec<(Cmd, Vec<Shortcut>)>,
    full_screen: bool,
}

impl PaneKeys {
    /// Settings "keys" give this key press to the program.
    fn to_app(&self, k: Key, m: Modifiers) -> bool {
        key_to_app(&self.pass, k, m, self.full_screen)
    }

    /// weft's copy or paste, if this key press is one here.
    fn clip_of(&self, k: Key, m: Modifiers) -> Option<Cmd> {
        if self.to_app(k, m) {
            None
        } else {
            lookup(&self.clip, k, m, |_| true)
        }
    }

    /// Given to the program by "auto" (full screen now).
    fn auto_given(&self, k: Key, m: Modifiers) -> bool {
        self.full_screen && self.pass.iter().any(|(p, s)| *p == crate::app::KeyPass::Auto && s.iter().any(|s| s.matches(k, m)))
    }
}

/// Presses the clipboard's having no text hid (`lost_paste_presses`).
type Lost = [(usize, Key, Modifiers)];

impl App {
    pub(super) fn pane_input(&mut self, ui: &Ui, v: &PaneView, resp: &Response, acts: &mut Vec<Action>) {
        let clip = self.model.keys.map.iter().filter(|(c, _)| matches!(c, Cmd::Copy | Cmd::Paste)).cloned().collect();
        let p = self.model.panes.get_mut(&v.id).unwrap();
        let keys = PaneKeys { pass: self.model.keys.pass.clone(), clip, full_screen: p.term.alt_active };
        let report = p.term.mouse_mode != 0 && !v.mods.shift && (p.term.alt_active || p.scroll == 0);
        let events = ui.input(|i| i.events.clone());
        let lost = lost_paste_presses(&events, v.mods, &mut p.paste_watch, p.paste_asked.is_some());
        let mut out: Vec<u8> = Vec::new();
        // A syllable being composed here, and a frame without the focus
        // (egui then turns the IME off and on again): the IME's word on
        // it still counts. Its end missed, the half syllable stayed at
        // the cursor, the next ones written before it, and Enter and
        // Backspace were taken for composing and dropped.
        if !v.focused && !p.preedit.is_empty() {
            out.extend(ime_only(&events, &mut p.preedit));
        }
        // Keyboard (only when this pane owns focus).
        if v.focused && p.copy.is_some() {
            copy_mode_keys(p, v, &events, &lost, acts);
        } else if v.focused {
            out.extend(typed_keys(ui, p, v, &keys, &events, &lost, acts));
        }
        await_paste(ui, p, v.focused, acts);

        let mut reports = Vec::new();
        if report && resp.hovered() {
            reports = mouse_reports(ui, p, v, &events);
        } else if resp.hovered() {
            out.extend(wheel(ui, p, v));
            select(ui, p, v, resp, &events, acts);
        }
        // Typing clears the selection; mouse reports to the app don't (an
        // app tracking every move would wipe a Shift+drag selection).
        if !out.is_empty() {
            if v.focused {
                p.sel = None;
            }
            // A port of this PC: Ctrl+] ends it, as the bridge ends a
            // remote one (what came before it is sent).
            let quit = out.iter().position(|b| *b == 0x1d).filter(|_| p.pty.as_ref().is_some_and(|t| t.is_port()));
            match quit {
                Some(i) => {
                    p.send(&out[..i]);
                    if let Some(t) = p.pty.as_ref() {
                        t.send_before_closing();
                    }
                    p.pty = None;
                    p.exited = true;
                    let name = p.title();
                    p.term.feed(&mut p.parser, format!("\r\n\x1b[2mdisconnected from {name}\x1b[0m\r\n").as_bytes());
                }
                None => p.send(&out),
            }
        }
        if !reports.is_empty() {
            p.send(&reports);
        }
    }
}

/// Copy mode's keys: its cursor and selection moved, copied, left.
fn copy_mode_keys(p: &mut Pane, v: &PaneView, events: &[Event], lost: &Lost, acts: &mut Vec<Action>) {
    let Some(mut cm) = p.copy else { return };
    let (window, cols) = (&v.window, v.cols);
    let t = &p.term;
    let view = (window.first().and_then(|v| v.abs(t)).unwrap_or(0), window.last().and_then(|v| v.abs(t)).unwrap_or(0));
    let (lo, hi) = if t.alt_active { (t.screen_base(), t.screen_base() + t.rows as u64 - 1) } else { (t.first_line(), t.end_line() - 1) };
    let b = crate::copymode::Bounds { lo, hi, view, cols };
    // Ctrl+C / Ctrl+V may come as Copy / Paste events instead of keys.
    let ctrl_key = |k: Key| events.iter().any(|e| matches!(e, Event::Key { key, pressed: true, modifiers, .. } if *key == k && modifiers.ctrl));
    let (has_c, has_v) = (ctrl_key(Key::C), ctrl_key(Key::V));
    let mut outcome = crate::copymode::Outcome::Stay;
    // Its Ctrl+v (a block), as a paste of it comes (⌘V too).
    let lost_keys = lost.iter().filter(|(_, k, _)| *k == Key::V).map(|_| (Key::V, Modifiers::CTRL)).collect::<Vec<_>>();
    let pressed = events.iter().filter_map(|ev| match ev {
        Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
        Event::Copy if !has_c => Some((Key::C, Modifiers::CTRL)),
        Event::Paste(_) if !has_v => Some((Key::V, Modifiers::CTRL)),
        _ => None,
    });
    for (k, m) in pressed.chain(lost_keys) {
        outcome = crate::copymode::key(&mut cm, &mut p.sel, &p.term, &b, k, m);
        if outcome != crate::copymode::Outcome::Stay {
            break;
        }
    }
    match outcome {
        crate::copymode::Outcome::Stay => p.copy = Some(cm),
        crate::copymode::Outcome::Copy => {
            // Nothing selected: the cursor's line.
            let text = match p.sel {
                Some(s) => selection_text(&p.term, s),
                None => p.term.visible_row(cm.cur.0).map(|r| r.text()).unwrap_or_default(),
            };
            acts.push(Action::Copy(text));
            p.sel = None;
            p.copy = None;
        }
        crate::copymode::Outcome::Exit => {
            p.sel = None;
            p.copy = None;
        }
    }
}

/// What the keys typed send, weft's copy and paste among them done.
fn typed_keys(ui: &Ui, p: &mut Pane, v: &PaneView, keys: &PaneKeys, events: &[Event], lost: &Lost, acts: &mut Vec<Action>) -> Vec<u8> {
    let &PaneView { id, mods, .. } = v;
    let (mut out, mut ask_paste) = (Vec::new(), false);
    // A lost press that is the program's goes where it was
    // pressed, among the keys typed around it (a ^V after the
    // "a" typed before it, not after the whole frame's).
    let mut events = events.to_vec();
    for (i, k, m) in lost.iter().rev() {
        if keys.clip_of(*k, *m).is_none() {
            events.insert(*i, Event::Key { key: *k, physical_key: None, pressed: true, repeat: false, modifiers: *m });
        }
    }
    if p.exited && events.iter().any(|e| matches!(e, Event::Key { key: Key::Enter, pressed: true, .. })) {
        acts.push(Action::Restart(id));
    } else {
        // A key of weft's copy or paste is not typed.
        let typed: Vec<Event> = events.iter().filter(|e| !matches!(e, Event::Key { key, pressed: true, modifiers, .. } if keys.clip_of(*key, *modifiers).is_some())).cloned().collect();
        out.extend(typed_bytes(&typed, &mut p.preedit, mods, p.term.app_cursor));
    }
    for ev in &events {
        // The text of a paste asked for (a paste key that has
        // none: F5, the palette).
        if let (Event::Paste(s), Some(t)) = (ev, p.paste_asked) {
            p.paste_asked = None;
            if t.elapsed() < crate::clipread::READ_WAIT && crate::clipread::unasked_paste(mods) {
                acts.push(Action::Paste(id, s.clone()));
                continue;
            }
        }
        let pressed = match ev {
            Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
            _ => crate::keys::clipboard_key(ev, mods),
        };
        let Some((k, m)) = pressed else { continue };
        let clipboard = matches!(ev, Event::Paste(_) | Event::Copy | Event::Cut);
        // Copy and paste the system asks for, no key held (a
        // menu, the middle button): done as asked.
        let chord = m.ctrl || m.mac_cmd || m.shift || m.alt;
        match (keys.clip_of(k, m), ev) {
            (Some(Cmd::Paste), Event::Paste(s)) => acts.push(Action::Paste(id, s.clone())),
            (Some(Cmd::Paste), _) => {
                p.paste_asked = Some(std::time::Instant::now());
                p.paste_asked_pass = ui.ctx().cumulative_pass_nr();
                ask_paste = true;
            }
            // Nothing selected: Ctrl+C is ^C (Ctrl+Shift+C nothing).
            (Some(Cmd::Copy), _) => match p.sel {
                Some(sel) => {
                    acts.push(Action::Copy(selection_text(&p.term, sel)));
                    p.sel = None;
                }
                None if !m.shift => out.extend(key_bytes(k, m, p.term.app_cursor).unwrap_or_default()),
                None => {}
            },
            (_, Event::Paste(s)) if !chord => acts.push(Action::Paste(id, s.clone())),
            (_, Event::Copy) if !chord => {
                if let Some(sel) = p.sel.take() {
                    acts.push(Action::Copy(selection_text(&p.term, sel)));
                }
            }
            // Ctrl+X: ^X; Shift+Delete (Windows): the key.
            (_, Event::Cut) if !m.mac_cmd => out.extend(key_bytes(k, m, p.term.app_cursor).unwrap_or_default()),
            // The program's (given to it, or no key of weft's
            // copy or paste): the key as it is (Ctrl+V: ^V, vim's
            // block selection, nano's next page).
            _ if clipboard => {
                // Text copied, the key "auto" in full screen
                // (tmux is too): said once where pasting is.
                if matches!(ev, Event::Paste(_)) && keys.auto_given(k, m) {
                    let paste = keys.clip.iter().filter(|(c, _)| *c == Cmd::Paste).flat_map(|(_, s)| s).find(|s| !keys.to_app(s.key, s.modifiers_held())).map(|s| s.label());
                    let how = paste.unwrap_or_else(|| "the palette's Paste".to_string());
                    acts.push(Action::Hint("auto-paste", format!("{} went to the full-screen program (vim's ^V; tmux is full screen too). To paste: {how}. Who gets it: Keyboard shortcuts.", crate::keys::Shortcut { ctrl: m.ctrl, cmd: m.mac_cmd, shift: m.shift, alt: m.alt, key: k }.label())));
                }
                out.extend(key_bytes(k, m, p.term.app_cursor).unwrap_or_default())
            }
            // A typed key: sent with the others.
            _ => {}
        }
    }
    // A paste key whose press the clipboard's having no text hid:
    // weft's paste says so (the program's went with the keys).
    if lost.iter().any(|(_, k, m)| keys.clip_of(*k, *m) == Some(Cmd::Paste)) {
        acts.push(Action::Note("nothing to paste: the clipboard has no text".into()));
    }
    // A paste key that has no text with it: the clipboard's, asked
    // for (it comes as a paste in a moment).
    if ask_paste {
        ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        ui.ctx().request_repaint();
    }
    out
}

/// The text of a paste asked for that does not come.
fn await_paste(ui: &Ui, p: &mut Pane, focused: bool, acts: &mut Vec<Action>) {
    // None came (nothing on the clipboard is text): said, not left.
    // Not before the frames the answer comes in have passed: a
    // stalled second is no "nothing" (the text would come after).
    if let Some(t) = p.paste_asked {
        if t.elapsed() >= crate::clipread::READ_WAIT && ui.ctx().cumulative_pass_nr() >= p.paste_asked_pass + 3 {
            p.paste_asked = None;
            // Gone to a field that has the keyboard: not this one's.
            if focused {
                acts.push(Action::Note("nothing to paste: the clipboard has no text".into()));
            }
        } else {
            ui.ctx().request_repaint_after(crate::clipread::READ_WAIT.saturating_sub(t.elapsed()).max(std::time::Duration::from_millis(16)));
        }
    }
}

/// The mouse, told to a program that follows it.
fn mouse_reports(ui: &Ui, p: &Pane, v: &PaneView, events: &[Event]) -> Vec<u8> {
    let &PaneView { inner, cw, ch, cols, rows, hover, .. } = v;
    let mut mouse_out = Vec::new();
    let to_cell = |pos: egui::Pos2| {
        let col = ((pos.x - inner.left()) / cw).floor().clamp(0.0, (cols - 1) as f32) as usize;
        let row = ((pos.y - inner.top()) / ch).floor().clamp(0.0, (rows - 1) as f32) as usize;
        (col, row)
    };
    let held = ui.input(|i| {
        if i.pointer.primary_down() {
            Some(0u8)
        } else if i.pointer.middle_down() {
            Some(1)
        } else if i.pointer.secondary_down() {
            Some(2)
        } else {
            None
        }
    });
    for ev in events {
        match ev {
            Event::PointerButton { pos, button, pressed, .. } if inner.contains(*pos) => {
                let code = match button {
                    PointerButton::Primary => 0,
                    PointerButton::Middle => 1,
                    PointerButton::Secondary => 2,
                    _ => continue,
                };
                let (c, r) = to_cell(*pos);
                mouse_out.extend(mouse_seq(p.term.mouse_sgr, code, c, r, *pressed));
            }
            Event::PointerMoved(pos) if inner.contains(*pos) => {
                let motion = (p.term.mouse_mode == 1002 && held.is_some()) || p.term.mouse_mode == 1003;
                if motion {
                    let (c, r) = to_cell(*pos);
                    mouse_out.extend(mouse_seq(p.term.mouse_sgr, 32 + held.unwrap_or(3), c, r, true));
                }
            }
            Event::MouseWheel { delta, .. } => {
                if let Some(pos) = hover {
                    let (c, r) = to_cell(pos);
                    let code = if delta.y > 0.0 { 64 } else { 65 };
                    if delta.y != 0.0 {
                        mouse_out.extend(mouse_seq(p.term.mouse_sgr, code, c, r, true));
                    }
                }
            }
            _ => {}
        }
    }
    mouse_out
}

/// The wheel: the scrollback, or the arrow keys of a full screen program.
fn wheel(ui: &Ui, p: &mut Pane, v: &PaneView) -> Vec<u8> {
    let mut out = Vec::new();
    let dy = ui.input(|i| i.raw_scroll_delta.y);
    if dy != 0.0 {
        let n = ((dy.abs() / v.ch).ceil() as usize).max(1);
        if p.term.alt_active {
            let seq = if dy > 0.0 { key_bytes(Key::ArrowUp, Modifiers::NONE, p.term.app_cursor) } else { key_bytes(Key::ArrowDown, Modifiers::NONE, p.term.app_cursor) };
            for _ in 0..n {
                out.extend(seq.clone().unwrap_or_default());
            }
        } else if dy > 0.0 {
            p.scroll += n;
        } else {
            p.scroll = p.scroll.saturating_sub(n);
        }
    }
    out
}

/// Selection, as in WezTerm: drag = characters, double-click
/// (and drag) = words, triple-click (and drag) = lines,
/// Alt+drag = a block of columns.
fn select(ui: &Ui, p: &mut Pane, v: &PaneView, resp: &Response, events: &[Event], acts: &mut Vec<Action>) {
    let &PaneView { inner, mods, .. } = v;
    let t_alt = p.term.alt_active;
    let clicks_id = v.term_id.with("clicks");
    let mut clicks: u8 = ui.data(|d| d.get_temp::<(f64, u8, egui::Pos2)>(clicks_id)).map(|c| c.1).unwrap_or(1);
    for ev in events {
        if let Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, modifiers } = ev {
            if !inner.contains(*pos) {
                continue;
            }
            let now = ui.input(|i| i.time);
            let last = ui.data(|d| d.get_temp::<(f64, u8, egui::Pos2)>(clicks_id));
            clicks = match last {
                Some((t0, n, p0)) if now - t0 < 0.45 && p0.distance(*pos) < 6.0 => n % 3 + 1,
                _ => 1,
            };
            ui.data_mut(|d| d.insert_temp(clicks_id, (now, clicks, *pos)));
            if clicks >= 2 {
                if let Some(a) = v.hit(&p.term, *pos) {
                    let mode = if clicks == 2 { SelMode::Word } else { SelMode::Line };
                    p.sel = Some(Selection { a, b: a, mode });
                    p.selecting = true;
                }
            } else if modifiers.alt {
                p.sel = None;
            }
        }
    }
    if resp.drag_started_by(PointerButton::Primary) && clicks == 1 {
        if let Some(origin) = ui.input(|i| i.pointer.press_origin()) {
            if let Some(a) = v.hit(&p.term, origin) {
                let mode = if mods.alt { SelMode::Block } else { SelMode::Char };
                p.sel = Some(Selection { a, b: a, mode });
                p.selecting = true;
            }
        }
    }
    if p.selecting && ui.input(|i| i.pointer.primary_down()) {
        if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
            if pos.y < inner.top() && !t_alt {
                p.scroll += 1;
            } else if pos.y > inner.bottom() {
                p.scroll = p.scroll.saturating_sub(1);
            }
            if let (Some(b), Some(sel)) = (v.hit(&p.term, pos), p.sel.as_mut()) {
                sel.b = b;
            }
        }
    }
    if p.selecting && !ui.input(|i| i.pointer.primary_down()) {
        p.selecting = false;
        // A plain click leaves no selection; words and lines stay.
        if p.sel.map(|s| s.a == s.b && matches!(s.mode, SelMode::Char | SelMode::Block)).unwrap_or(false) {
            p.sel = None;
        }
    }
    if resp.clicked() && clicks == 1 {
        p.sel = None;
        if mods.ctrl {
            if let Some(pos) = resp.interact_pointer_pos() {
                if let Some((abs, col)) = v.hit(&p.term, pos) {
                    if let Some((tok, _, _)) = p.term.token_at(abs, col) {
                        let cwd = p.term.cwd.clone().or(p.initial_cwd.clone());
                        match classify_token(&tok, cwd.as_deref(), v.home.as_deref()) {
                            Some((true, url, _)) => acts.push(Action::OpenUrl(url)),
                            Some((false, path, line)) => acts.push(Action::OpenFile(v.host.clone(), path, line)),
                            None => {}
                        }
                    }
                }
            }
        }
    }
}
