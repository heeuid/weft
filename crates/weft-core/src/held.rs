//! A terminal held on its host by tmux (remote/agent.py, "term_open"): its
//! shell goes on without weft or the connection. weft gets the shell's own
//! bytes; what was on the screen while it was away comes as text, and is
//! made here into what a terminal is fed to show it again.

use serde_json::Value;

/// What a held terminal asks of its host.
#[derive(Debug, PartialEq)]
pub enum Asked {
    Keys(Vec<u8>),
    Size(u16, u16),
}

fn text(open: &Value, key: &str) -> Vec<u8> {
    use base64::Engine;
    open[key].as_str().and_then(|s| base64::engine::general_purpose::STANDARD.decode(s).ok()).unwrap_or_default()
}

/// The size the screen was read at.
pub fn size(open: &Value) -> Option<(usize, usize)> {
    let n = |k: &str| open["meta"][k].as_u64().filter(|n| (1..=10_000).contains(n)).map(|n| n as usize);
    Some((n("pane_width")?, n("pane_height")?))
}

/// The colors at the end of `line`, given those at its start: the SGRs since
/// the last that put all back.
fn colors_after(mut carried: Vec<u8>, line: &[u8]) -> Vec<u8> {
    let mut i = 0;
    while let Some(at) = line[i..].windows(2).position(|w| w == b"\x1b[") {
        let from = i + at;
        let args = line[from + 2..].iter().take_while(|b| b.is_ascii_digit() || matches!(b, b';' | b':')).count();
        i = from + 2 + args;
        if line.get(i) != Some(&b'm') {
            continue;
        }
        i += 1;
        let first = line[from + 2..i - 1].split(|b| *b == b';').next().unwrap_or_default();
        if first.iter().all(|b| *b == b'0') {
            carried.clear();
        }
        carried.extend_from_slice(&line[from..i]);
    }
    carried
}

/// Lines of tmux's capture, each ended with `end`: the colors go on from a
/// line to the next there, but not over the blank a new line starts as.
fn lines(out: &mut Vec<u8>, captured: &[u8], last: bool) {
    let mut colors = Vec::new();
    let mut all = captured.split(|b| *b == b'\n').peekable();
    while let Some(line) = all.next() {
        out.extend_from_slice(&colors);
        out.extend_from_slice(line);
        colors = colors_after(colors, line);
        out.extend_from_slice(b"\x1b[0m");
        if last || all.peek().is_some() {
            out.extend_from_slice(b"\r\n");
        }
    }
}

/// A screen's lines from its top, the blank ones at its end left out.
fn screen_lines(out: &mut Vec<u8>, captured: &[u8]) {
    let end = captured.iter().rposition(|b| *b != b'\n').map_or(0, |i| i + 1);
    out.extend_from_slice(b"\x1b[H");
    lines(out, &captured[..end], false);
}

/// What a new terminal of `size(open)` is fed to be as the one held: its
/// scrollback, screen, cursor and modes.
pub fn redraw(open: &Value) -> Vec<u8> {
    let Some((_, rows)) = size(open) else { return Vec::new() };
    let meta = |k: &str| open["meta"][k].as_u64();
    let on = |k: &str| meta(k) == Some(1);
    let mut out = Vec::new();
    // (With no scrollback, asked for it tmux gives the screen's first line.)
    if meta("history_size").unwrap_or(0) > 0 {
        lines(&mut out, &text(open, "history"), true);
        // All of it off the screen, into the scrollback.
        out.extend(std::iter::repeat_n(&b"\r\n"[..], rows - 1).flatten());
    }
    if on("alternate_on") {
        screen_lines(&mut out, &text(open, "main"));
        // The shell's cursor, where the program leaves it as it ends.
        if let (Some(x), Some(y)) = (meta("alternate_saved_x"), meta("alternate_saved_y")) {
            out.extend_from_slice(format!("\x1b[{};{}H", y.saturating_add(1), x.saturating_add(1)).as_bytes());
        }
        out.extend_from_slice(b"\x1b[?1049h");
    }
    screen_lines(&mut out, &text(open, "screen"));
    let mut mode = |yes: bool, seq: &str| {
        if yes {
            out.extend_from_slice(seq.as_bytes());
        }
    };
    let (top, low) = (meta("scroll_region_upper").unwrap_or(0) + 1, meta("scroll_region_lower").unwrap_or(rows as u64 - 1) + 1);
    mode((top, low) != (1, rows as u64), &format!("\x1b[{top};{low}r"));
    mode(true, &format!("\x1b[{};{}H", meta("cursor_y").unwrap_or(0) + 1, meta("cursor_x").unwrap_or(0) + 1));
    mode(on("keypad_cursor_flag"), "\x1b[?1h");
    mode(on("insert_flag"), "\x1b[4h");
    mode(meta("wrap_flag") == Some(0), "\x1b[?7l");
    mode(meta("cursor_flag") == Some(0), "\x1b[?25l");
    mode(on("mouse_standard_flag"), "\x1b[?1000h");
    mode(on("mouse_button_flag"), "\x1b[?1002h");
    mode(on("mouse_all_flag"), "\x1b[?1003h");
    mode(on("mouse_sgr_flag"), "\x1b[?1006h");
    // Older tmuxes (before 3.5) do not tell of it. At a shell it is on
    // (pasted lines must not run one by one); a full screen program that
    // draws itself again says it anew.
    mode(meta("bracket_paste_flag").map_or(!on("alternate_on"), |n| n == 1), "\x1b[?2004h");
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::{Color, Term};
    use serde_json::json;

    fn b64(s: &str) -> String {
        crate::host::b64(s)
    }

    fn shown(open: &Value) -> Term {
        let (cols, rows) = size(open).unwrap();
        let mut t = Term::new(cols, rows);
        t.feed(&mut vte::Parser::new(), &redraw(open));
        t
    }

    fn screen(t: &Term) -> Vec<String> {
        t.screen.iter().map(|r| r.text().trim_end().to_string()).collect()
    }

    /// The terminal as it was: scrollback above, the screen in its place
    /// (a long line as one, wrapped), the cursor, the colors where they
    /// were and not beyond.
    #[test]
    fn a_held_screen_is_shown_again() {
        let long = "x".repeat(25);
        let open = json!({
            "meta": {"pane_width": 20, "pane_height": 5, "history_size": 3, "cursor_x": 2, "cursor_y": 3, "cursor_flag": 1, "wrap_flag": 1, "scroll_region_upper": 0, "scroll_region_lower": 4},
            "history": b64("one\n\u{1b}[41mred\nstill\u{1b}[0m"),
            "screen": b64(&format!("top\n{long}\n$ \n")),
        });
        let t = shown(&open);
        assert_eq!(t.history.iter().map(|r| r.text().trim_end().to_string()).collect::<Vec<_>>(), ["one", "red", "still"]);
        assert_eq!(screen(&t), ["top", &long[..20], &long[..5], "$", ""]);
        assert_eq!((t.cx, t.cy), (2, 3));
        let bg = |line: u64, col: usize| t.line(line).unwrap().cells.get(col).map(|c| c.attr.bg);
        assert_eq!((bg(1, 0), bg(2, 0)), (Some(Color::Idx(1)), Some(Color::Idx(1))), "the color goes on to the next line");
        assert!(bg(1, 10).is_none_or(|c| c != Color::Idx(1)) && bg(3, 0) != Some(Color::Idx(1)), "but not past its text");
        assert!(t.bracketed_paste && t.cursor_visible && !t.alt_active && t.mouse_mode == 0);
        // Nothing scrolled off yet: no line of it twice.
        let open = json!({"meta": {"pane_width": 20, "pane_height": 3, "history_size": 0, "cursor_x": 0, "cursor_y": 1}, "history": b64("$ ls"), "screen": b64("$ ls\n\n")});
        let t = shown(&open);
        assert_eq!((t.history.len(), screen(&t)), (0, vec!["$ ls".to_string(), String::new(), String::new()]));
    }

    /// In a full screen program: its screen and modes, the shell's under it.
    #[test]
    fn a_held_full_screen_program_is_shown_again() {
        let open = json!({
            "meta": {"pane_width": 20, "pane_height": 3, "history_size": 1, "alternate_on": 1, "alternate_saved_x": 0, "alternate_saved_y": 1, "cursor_x": 1, "cursor_y": 2, "cursor_flag": 0, "keypad_cursor_flag": 1, "mouse_button_flag": 1, "mouse_sgr_flag": 1},
            "history": b64("old"), "main": b64("$ vim\n\n"), "screen": b64("a\nb\nc"),
        });
        let mut t = shown(&open);
        assert_eq!(screen(&t), ["a", "b", "c"]);
        assert!(t.alt_active && t.app_cursor && !t.cursor_visible && t.mouse_mode == 1002 && t.mouse_sgr && !t.bracketed_paste);
        assert_eq!((t.cx, t.cy), (1, 2));
        t.feed(&mut vte::Parser::new(), b"\x1b[?1049l");
        assert_eq!((screen(&t)[0].as_str(), t.history.len()), ("$ vim", 1), "the shell's under it");
        assert_eq!((t.cx, t.cy), (0, 1), "its cursor on the line after the command");
    }

    /// Nonsense from the host shows nothing, and ends nothing.
    #[test]
    fn a_held_screen_that_makes_no_sense() {
        for open in [json!({}), json!({"meta": {"pane_width": 0, "pane_height": 5}}), json!({"meta": {"pane_width": 5, "pane_height": 99999999}, "screen": "!!"})] {
            assert!(size(&open).is_none() && redraw(&open).is_empty(), "{open}");
        }
    }
}
