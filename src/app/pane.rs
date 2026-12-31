//! A terminal's pane: its screen, its process, what is shown over it (find, composer, widgets).

use super::*;

/// What a terminal selection is made of between its two ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SelMode {
    Char,
    /// Double-click: whole words at both ends.
    Word,
    /// Triple-click: whole lines.
    Line,
    /// Alt+drag: the same columns on every row.
    Block,
}

/// `a` is where it started, `b` where the pointer is (any order).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub a: (u64, usize),
    pub b: (u64, usize),
    pub mode: SelMode,
}

pub struct SearchState {
    pub query: String,
    pub icase: bool,
    pub hits: Vec<(u64, usize, usize)>,
    pub cur: usize,
    pub seen_generation: u64,
    pub focus: bool,
    /// The hits to be found again, the newest shown (opened with a
    /// selection, Aa turned).
    pub fresh: bool,
}

pub struct Composer {
    pub text: String,
    pub hist_prefix: Option<String>,
    pub hist_pos: usize,
    pub cands: Vec<String>,
    pub cand_idx: usize,
    /// Byte offset in `text` where the token being completed starts.
    pub token_start: usize,
    pub token_dir: String,
    pub pending: bool,
    pub focus: bool,
}

impl Composer {
    pub fn new(text: String) -> Self {
        Composer {
            text,
            hist_prefix: None,
            hist_pos: 0,
            cands: Vec::new(),
            cand_idx: usize::MAX,
            token_start: 0,
            token_dir: String::new(),
            pending: false,
            focus: true,
        }
    }
}

#[derive(Clone, Debug)]
pub struct WEntry {
    pub name: String,
    pub path: String,
    pub dir: bool,
    pub size: u64,
    pub mtime: i64,
    pub mode: String,
}

#[derive(Clone, Debug)]
pub enum WidgetKind {
    Files { dir: String, entries: Vec<WEntry> },
    Table { columns: Vec<String>, data: Vec<Vec<String>> },
    Choose { options: Vec<String> },
    Progress { pct: f32, label: String },
}

/// A GUI widget woven into the text grid: it covers `rows` lines starting at
/// absolute line `anchor`, exactly where the helper printed its text fallback.
pub struct InlineWidget {
    pub id: String,
    pub anchor: u64,
    /// The line the cursor was on when it came (see `widget_line`).
    pub came: u64,
    pub rows: usize,
    pub kind: WidgetKind,
    pub sort: Option<(usize, bool)>,
    pub chosen: Option<usize>,
}

/// The line a new widget goes on, and the line to remember it came at.
/// It is the cursor's line, unless the cursor is still where the widget
/// before it is to be: then the text of that one has not arrived yet, and
/// this one goes below it. (Windows' pseudo console hands a program's
/// events on at once and its text when it next draws: several widgets
/// printed in one go all came with the cursor on the first one's line, and
/// were drawn on top of each other.) Lines are never numbered twice, so a
/// cursor inside the last widget's lines means nothing else.
pub fn widget_line(last: Option<&InlineWidget>, cursor: u64) -> (u64, u64) {
    match last {
        Some(w) if cursor >= w.came && cursor < w.anchor + w.rows as u64 => (w.anchor + w.rows as u64, w.came),
        _ => (cursor, cursor),
    }
}

/// A record of one terminal's traffic, to see how a program draws (the
/// "Record this terminal" command): what it sent, what was typed into it,
/// and where weft drew the cursor, each with the milliseconds since the
/// recording began. One line each:
///
///     +1234.5 out 37 \e[?25l\e[3A> hi\e[?25h
///     +1240.1 in 1 h
///     +1241.0 cursor 12,3          (row on screen, column; or "none")
pub struct OutputTrace {
    pub path: std::path::PathBuf,
    file: std::fs::File,
    start: Instant,
    written: u64,
    last_cursor: String,
}

impl OutputTrace {
    /// No more than this is written; the recording stops itself there.
    pub const LIMIT: u64 = 32 << 20;

    pub fn start(path: std::path::PathBuf) -> std::io::Result<OutputTrace> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = std::fs::File::create(&path)?;
        Ok(OutputTrace { path, file, start: Instant::now(), written: 0, last_cursor: String::new() })
    }

    pub(super) fn line(&mut self, what: &str, rest: &str) {
        use std::io::Write;
        let ms = self.start.elapsed().as_secs_f64() * 1000.0;
        let line = format!("+{ms:.1} {what} {rest}\n");
        if self.written < Self::LIMIT && self.file.write_all(line.as_bytes()).is_ok() {
            self.written += line.len() as u64;
        }
    }

    /// Bytes as text that can be read: ESC as \e, other control bytes as
    /// \r, \n, \t or \xNN, a backslash doubled; the rest as UTF-8.
    pub fn visible(bytes: &[u8]) -> String {
        let mut s = String::new();
        for c in String::from_utf8_lossy(bytes).chars() {
            match c {
                '\x1b' => s.push_str("\\e"),
                '\r' => s.push_str("\\r"),
                '\n' => s.push_str("\\n"),
                '\t' => s.push_str("\\t"),
                '\\' => s.push_str("\\\\"),
                c if (c as u32) < 0x20 || c as u32 == 0x7f => s.push_str(&format!("\\x{:02x}", c as u32)),
                c => s.push(c),
            }
        }
        s
    }

    pub fn output(&mut self, bytes: &[u8]) {
        self.line("out", &format!("{} {}", bytes.len(), Self::visible(bytes)));
    }

    pub fn input(&mut self, bytes: &[u8]) {
        self.line("in", &format!("{} {}", bytes.len(), Self::visible(bytes)));
    }

    /// Where the cursor was drawn this frame, written when it changed.
    pub fn cursor(&mut self, at: Option<(usize, usize)>, held: bool) {
        let now = match at {
            Some((r, c)) => format!("{r},{c}{}", if held { " held" } else { "" }),
            None => "none".to_string(),
        };
        if now != self.last_cursor {
            self.line("cursor", &now);
            self.last_cursor = now;
        }
    }

    pub fn full(&self) -> bool {
        self.written >= Self::LIMIT
    }

    pub fn size(&self) -> u64 {
        self.written
    }
}

/// The key weft's shell integrations bind to empty the line in any editing
/// mode: Ctrl+Alt+Shift+F12, as xterm sends it (one no one types).
pub const CLEAR_KEY: &[u8] = b"\x1b[24;8~";

pub struct Pane {
    /// A recording of this terminal's traffic, while one is being made.
    pub trace: Option<OutputTrace>,
    /// A serial console's log (settings "records": serial_log).
    pub serial_log: Option<weft_core::serial_log::Writer>,
    /// A serial console: the last byte shown, for showing a lone LF as
    /// CRLF (as picocom's --imap lfcrlf; the log keeps what came).
    pub serial_last: Option<u8>,
    /// Its port has been open (opened again: what was on the screen stays).
    pub serial_opened: bool,
    /// Synchronized output (DEC 2026) held until its update is whole.
    pub sync: crate::term::SyncOutput,
    /// The remote shell's process (from the bootstrap), for its directory
    /// when the shell has no integration.
    pub shell_pid: Option<u64>,
    /// The remote shell its terminal was started for (what its profile
    /// said then).
    pub started_as: RemoteShell,
    /// The shell chosen for its host that it was started with (none: the
    /// login shell).
    pub started_shell: Option<String>,
    /// The zsh integration was typed in for this shell start.
    pub injected: bool,
    /// weft's POSIX command ran there: it says so first thing (OSC 7777
    /// "sh"), before it unpacks anything.
    pub boot_ran: bool,
    /// The shell this start runs is Windows' PowerShell or cmd, whose line
    /// Esc empties (not nu, nor a POSIX shell: Ctrl-U). Of the shell that
    /// started, not of the settings now.
    pub clear_with_esc: bool,
    /// weft's integration bound its own key to empty the line (CLEAR_KEY):
    /// a run empties it so, in any editing mode (vi's, PSReadLine's Emacs).
    pub clear_key: bool,
    /// What its shell takes a cd and a path in (of the shell that
    /// started: a local cmd or nu on Windows, sh on macOS and Linux).
    pub lang: host::ShellLang,
    /// What to send it, and when: a run's command after the Esc that
    /// empties a Windows shell's line (a console that reads late, or ssh
    /// on the way, could take both in one read, and Esc the command's
    /// first key).
    pub send_at: Option<(Instant, Vec<u8>)>,
    /// When it did, and the lines sent by then: a chosen shell that did not
    /// start ends soon after, with nothing typed into it (however long a
    /// password and a one-time code took before).
    pub booted: Option<(Instant, u32)>,
    /// Ctrl-C was typed in it: one stopped at ssh's password prompt is not
    /// a host that refused weft's command.
    pub interrupted: bool,
    /// When this start of it began, and the lines the user sent it since
    /// (Enter): a host that refused weft's command, or a shell that did not
    /// start, ends at once, after a password at most; a session that was
    /// used (a forced command's tmux, a plain shell) is not one of those.
    pub started_at: Instant,
    pub lines_sent: u32,
    /// A paste asked of the clipboard for it (a paste key that brings no
    /// text: F5, the palette): when, the text to come in a moment.
    pub paste_asked: Option<Instant>,
    /// The frame it was asked in (its answer comes in one after).
    pub paste_asked_pass: u64,
    /// What the paste keys did lately (see ui_term::lost_paste_presses).
    pub paste_watch: crate::ui_term::PasteWatch,
    /// What was sent to it (tests read it).
    #[cfg(test)]
    pub sent_log: Vec<u8>,
    /// What ran weft's command said it does not know `exec`: cmd and
    /// PowerShell name it in quotes, the language's own ("'exec' is not
    /// recognized", "'exec'은(는) …", "Der Befehl "exec" …"; see
    /// host::says_exec_unknown).
    /// A refusal, whenever it comes (a password typed late, a one-time code
    /// after it). (Not the console's win32-input-mode request: this PC's
    /// own console makes it too, for every terminal on Windows.)
    pub exec_refused: bool,
    /// Startup timing logged: first output, first prompt.
    pub seen: (bool, bool),
    /// A prompt that is not a sign-in's question was seen (a shell's, or a
    /// menu's "Select host: "): what ends after it is no refusal.
    pub menu_seen: bool,
    /// Where its text area's top is on screen, as last drawn.
    pub text_top: f32,
    pub id: usize,
    pub host: String,
    pub term: Term,
    pub parser: vte::Parser,
    pub pty: Option<Pty>,
    /// Its shell is held on its host (held.rs).
    pub hold: Option<crate::held::Hold>,
    /// Asked to be held, it is not: why.
    pub not_held: Option<String>,
    pub exited: bool,
    /// Ended before its shell started: when to see why (what it said
    /// comes in a moment after the process ends, on Windows' console).
    pub judge_at: Option<Instant>,
    pub spawn_error: Option<String>,
    /// Not opened yet (a serial console coming back with the session: an
    /// opening sets DTR, which resets many boards); Enter opens it.
    pub held: bool,
    pub initial_cwd: Option<String>,
    /// Visual rows scrolled back from the bottom.
    pub scroll: usize,
    pub sel: Option<Selection>,
    pub selecting: bool,
    pub widgets: Vec<InlineWidget>,
    pub composer: Option<Composer>,
    pub search: Option<SearchState>,
    pub bell_at: Option<Instant>,
    pub preedit: String,
    /// The running command's time when its badge is not on screen (its
    /// row full, or scrolled away): the status bar says it instead.
    pub running_hidden: Option<String>,
    /// Caret position last reported to the IME (kept while composing).
    pub ime_rect: Option<Rect>,
    /// Where the terminal's cursor was drawn in the last frame (None: it
    /// was not), and where and when the program last had it shown: a
    /// cursor the program hides stays for `CURSOR_HOLD`.
    pub cursor_drawn: Option<Rect>,
    /// A new size waiting to settle (splitter drag) before it is applied.
    pub pending_size: Option<((usize, usize), Instant)>,
    /// The first size was applied (the first layout applies immediately).
    pub sized: bool,
    pub hist_seen: u64,
    /// Copy mode (Ctrl+Shift+X): keys move a cursor and select, nothing goes to the shell.
    pub copy: Option<crate::copymode::CopyMode>,
    /// Last block written to the records, and where the running one started.
    pub rec_seen: u64,
    pub rec_cwd: Option<(u64, String)>,
    pub flash_block: Option<(u64, Instant)>,
}

impl Pane {
    pub(crate) fn new(id: usize, host: &str, cwd: Option<String>) -> Pane {
        Pane {
            sync: Default::default(),
            shell_pid: None,
            started_as: RemoteShell::Posix,
            started_shell: None,
            injected: false,
            boot_ran: false,
            started_at: Instant::now(),
            lines_sent: 0,
            paste_asked: None,
            paste_asked_pass: 0,
            paste_watch: Default::default(),
            #[cfg(test)]
            sent_log: Vec::new(),
            booted: None,
            clear_with_esc: false,
            clear_key: false,
            lang: host::ShellLang::Posix,
            send_at: None,
            exec_refused: false,
            interrupted: false,
            id,
            host: host.to_string(),
            term: Term::new(100, 30),
            parser: vte::Parser::new(),
            pty: None,
            hold: None,
            not_held: None,
            exited: false,
            judge_at: None,
            spawn_error: None,
            held: false,
            initial_cwd: cwd,
            scroll: 0,
            sel: None,
            selecting: false,
            widgets: Vec::new(),
            composer: None,
            search: None,
            bell_at: None,
            preedit: String::new(),
            running_hidden: None,
            ime_rect: None,
            cursor_drawn: None,
            trace: None,
            serial_log: None,
            serial_last: None,
            serial_opened: false,
            pending_size: None,
            sized: false,
            hist_seen: 0,
            copy: None,
            rec_seen: 0,
            rec_cwd: None,
            seen: (false, false),
            menu_seen: false,
            text_top: 0.0,
            flash_block: None,
        }
    }

    /// As a terminal just started: an empty screen, nothing seen of its
    /// shell yet.
    pub fn start_over(&mut self, cols: usize, rows: usize, guesses: bool) {
        self.term = Term::new(cols, rows);
        self.term.show_guesses = guesses;
        self.injected = false;
        self.shell_pid = None;
        self.boot_ran = false;
        self.interrupted = false;
        self.started_at = Instant::now();
        self.exec_refused = false;
        // This start's first output and prompt are yet to come (kept from
        // the last start, a chosen shell that ended at once after a restart
        // was never judged: no fallback to the login shell).
        self.seen = (false, false);
        self.menu_seen = false;
        self.clear_key = false;
        self.lines_sent = 0;
        self.booted = None;
        self.send_at = None;
        self.parser = vte::Parser::new();
        self.widgets.clear();
        self.hist_seen = 0;
        // Its blocks are counted from 1 again: Records took the first ones
        // of a terminal started again for seen; and an end still to be
        // judged was judged against the new process.
        self.rec_seen = 0;
        self.rec_cwd = None;
        self.judge_at = None;
    }

    /// For showing (a folder's name from a Mac as syllables: `shown`).
    pub fn title(&self) -> String {
        let cwd = self.term.cwd.as_deref().or(self.initial_cwd.as_deref()).unwrap_or("");
        let cwd = &*weft_core::shown(cwd);
        let base = cwd.trim_end_matches('/').rsplit('/').next().unwrap_or("");
        let base = if base.is_empty() { cwd } else { base };
        if base.is_empty() {
            self.host.clone()
        } else {
            format!("{} · {}", self.host, base)
        }
    }

    /// What it says now may be a Windows shell's refusal of weft's command:
    /// nothing has run there yet, no prompt has come (a refusal comes
    /// before one), and no more lines were sent than a first connection
    /// takes: the host key's yes, a mistyped password, the password, a
    /// one-time code (five, for one more of those). (Later, a quoted exec is a session's
    /// own: `"exec": {` in a bastion's menu or a forced command's tmux.)
    pub fn may_be_refused(&self) -> bool {
        !self.boot_ran && self.shell_pid.is_none() && !self.seen.1 && self.lines_sent <= 5
    }

    /// weft's POSIX command said it ran there.
    pub(super) fn boot_ran(&mut self) {
        self.boot_ran = true;
        self.booted.get_or_insert((Instant::now(), self.lines_sent));
    }

    pub fn send(&mut self, bytes: &[u8]) {
        #[cfg(test)]
        self.sent_log.extend_from_slice(bytes);
        // A run's command waiting after its Esc: keys typed meanwhile go
        // after it, at its time (sent at once, they were put before it,
        // "x" and "ls": xls; or took it with them, and Esc with it).
        // Ctrl-C drops it: what was asked for is not wanted.
        if let Some((_, waiting)) = &mut self.send_at {
            if bytes.contains(&3) {
                self.send_at = None;
                self.term.user_runs(None);
            } else {
                waiting.extend_from_slice(bytes);
                return;
            }
        }
        // Enter starts a command for shells that don't mark it themselves;
        // an Enter alone on an empty line, none.
        // In their order: Ctrl-C or Ctrl-U empties the line, what follows it
        // is typed (weft's own run sends Ctrl-U, the command and Enter).
        let after = bytes.iter().rposition(|b| matches!(*b, 3 | 21));
        if after.is_some() {
            self.term.user_cleared();
        }
        if bytes[after.map_or(0, |i| i + 1)..].iter().any(|b| *b != b'\r') {
            self.term.user_typed();
        }
        if bytes.contains(&b'\r') {
            // A guessed question answered with the answer on the screen: a
            // menu's ("Select host: "), not a password's or a code's (asked
            // with echo off), in any language. (ssh's own host key question,
            // in English always, echoes its yes.)
            if !self.menu_seen && self.term.at_prompt_question() && self.term.question_answer_shown() {
                let line = self.term.line(self.term.cursor_abs()).map(|r| r.text()).unwrap_or_default();
                if !line.contains("(yes/no/") && !line.contains("Please type 'yes'") {
                    self.menu_seen = true;
                }
            }
            // The folder the command run at this prompt runs in, now: its
            // end and the next prompt's folder can come before the next
            // frame looks (a local `cd /tmp` was recorded as run in /tmp,
            // in every shell).
            let at = self.term.blocks.last().filter(|b| b.state() == BlockState::Prompt).map(|b| b.id);
            self.term.user_enter();
            if let Some(id) = at {
                if self.rec_cwd.as_ref().is_none_or(|c| c.0 != id) {
                    self.rec_cwd = Some((id, self.term.cwd.clone().or(self.initial_cwd.clone()).unwrap_or_default()));
                }
            }
        }
        if bytes.contains(&3) {
            self.interrupted = true;
        }
        self.lines_sent += bytes.iter().filter(|b| **b == b'\r').count() as u32;
        if let Some(t) = self.trace.as_mut() {
            t.input(bytes);
        }
        // Sent, and so logged, only while it runs (keys typed into an ended
        // serial tab went nowhere, and were logged as sent).
        if let (Some(l), false) = (self.serial_log.as_mut(), self.exited) {
            l.write(weft_core::serial_log::Dir::Tx, bytes);
        }
        if let Some(p) = self.pty.as_mut().filter(|_| !self.exited) {
            p.write(bytes);
        }
        self.scroll = 0;
    }
}
