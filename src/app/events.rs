//! Each frame's news: what the terminals printed and told, what the hosts sent.

use super::*;

/// What the terminals brought this frame, dealt with after them all.
#[derive(Default)]
struct News {
    events: Vec<(usize, TermEvent)>,
    /// Ended before their shell started: (pane, host, code, what it said).
    never_started: Vec<(usize, String, Option<u32>, String)>,
    history: Vec<(String, String)>,
    records: Vec<crate::records::Record>,
    /// For the log.
    timings: Vec<String>,
    /// The hosts a terminal just got into.
    prompted: Vec<String>,
    /// To say in a pane's window.
    notes: Vec<(usize, String)>,
}

/// A Files widget's entries from an agent's list: folders first, by name
/// as ls sorts in no locale of its own (its case aside).
pub(super) fn widget_entries(r: &Value) -> Vec<WEntry> {
    let dir = r["path"].as_str().unwrap_or("");
    let mut out: Vec<WEntry> = r["entries"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|e| {
            let name = e["n"].as_str().unwrap_or("");
            let isdir = e["d"].as_bool().unwrap_or(false);
            WEntry {
                name: if isdir { format!("{name}/") } else { name.to_string() },
                path: format!("{}/{name}", dir.trim_end_matches(['/', '\\'])),
                dir: isdir,
                size: e["s"].as_u64().unwrap_or(0),
                mtime: e["m"].as_i64().unwrap_or(0),
                mode: e["p"].as_str().unwrap_or("").into(),
            }
        })
        .collect();
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}

/// Columns of a command's text (ps aux, df -h): split at tabs where its
/// first line has one, else at runs of white space, the last column taking
/// the rest of its line (a command line with spaces). The first line names
/// them; blank lines are none.
pub(super) fn table_of_text(text: &str) -> (Vec<String>, Vec<Vec<String>>) {
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let Some(first) = lines.first() else { return (Vec::new(), Vec::new()) };
    let tab = first.contains('\t');
    let head: Vec<String> = if tab { first.split('\t').map(String::from).collect() } else { first.split_whitespace().map(String::from).collect() };
    let n = head.len().max(1);
    let data = lines[1..]
        .iter()
        .map(|l| {
            let mut cells: Vec<String> = if tab {
                l.split('\t').map(String::from).collect()
            } else {
                let mut cells = Vec::new();
                let mut rest = l.trim_start();
                while !rest.is_empty() && cells.len() + 1 < n {
                    let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
                    cells.push(rest[..end].to_string());
                    rest = rest[end..].trim_start();
                }
                if !rest.is_empty() {
                    cells.push(rest.trim_end().to_string());
                }
                cells
            };
            cells.resize(head.len().max(cells.len()), String::new());
            cells
        })
        .collect();
    (head, data)
}

pub(super) fn parse_widget(v: &Value) -> Option<WidgetKind> {
    let strs = |a: &Value| -> Vec<String> {
        a.as_array().map(|a| a.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default()
    };
    match v.get("kind")?.as_str()? {
        "files" => Some(WidgetKind::Files {
            dir: v["dir"].as_str().unwrap_or("").into(),
            // None yet where the host's agent lists them (wls).
            entries: v["entries"]
                .as_array()
                .map(|a| a.as_slice())
                .unwrap_or_default()
                .iter()
                .map(|e| WEntry {
                    name: e["name"].as_str().unwrap_or("").into(),
                    path: e["path"].as_str().unwrap_or("").into(),
                    dir: e["dir"].as_bool().unwrap_or(false),
                    size: e["size"].as_u64().unwrap_or(0),
                    mtime: e["mtime"].as_i64().unwrap_or(0),
                    mode: e["mode"].as_str().unwrap_or("").into(),
                })
                .collect(),
        }),
        // As text (bash's wtable: split here), or split already.
        "table" => Some(match v["text"].as_str() {
            Some(text) => {
                let (columns, data) = table_of_text(text);
                WidgetKind::Table { columns, data }
            }
            None => WidgetKind::Table { columns: strs(&v["columns"]), data: v["data"].as_array()?.iter().map(strs).collect() },
        }),
        "choose" => Some(WidgetKind::Choose { options: strs(&v["options"]) }),
        "progress" => Some(WidgetKind::Progress {
            pct: v["pct"].as_f64().unwrap_or(0.0).clamp(0.0, 100.0) as f32,
            label: v["label"].as_str().unwrap_or("").into(),
        }),
        _ => None,
    }
}

impl App {
    pub fn poll(&mut self) {
        self.autosave_memos();
        let (forgotten, next) = self.model.auth.secrets.tick();
        for h in forgotten {
            self.model.data.log(&format!("{h}: unused password forgotten"));
        }
        if let Some(d) = next {
            self.model.ctx.request_repaint_after(d.max(Duration::from_millis(200)));
        }
        let mut news = News::default();
        let mut guessing = false;
        let ctx = self.model.ctx.clone();
        for (&id, pane) in self.model.panes.iter_mut() {
            // Shells without OSC 133: prompts and command ends are guessed when
            // output settles, so look again shortly even without new output.
            guessing |= pane.term.tick();
            pane.poll(id, &ctx, &mut news);
            pane.take_events(id, &mut news);
            pane.new_blocks(&self.model.settings.records, &mut news);
        }
        if guessing {
            ctx.request_repaint_after(Duration::from_millis(150));
        }
        self.take_news(news);
        self.lsp_tick();
        let hosts: Vec<String> = self.model.conns.keys().cloned().collect();
        for h in hosts {
            self.poll_host(&h);
        }
        self.fail_overdue();

        // settings.json changed on disk: read again (store.rs).
        self.poll_prefs();
        if self.model.prefs.last_save.elapsed() > Duration::from_secs(10) {
            self.autosave_settings();
        }
    }

    /// What the terminals brought: told, kept, acted on.
    fn take_news(&mut self, news: News) {
        let News { events, never_started, history, records, timings, mut prompted, notes } = news;
        for t in timings {
            self.model.data.log(&t);
        }
        // A terminal (started again) got into its host while that host's
        // agent is gone (the network was down a while: a VPN dropped and
        // came back): the agent tries again too, once for each such start.
        prompted.dedup();
        for h in prompted {
            if matches!(self.model.conns.get(&h).map(|c| &c.status), Some(ConnStatus::Failed(_))) {
                self.model.data.log(&format!("agent [{h}] tried again: a terminal got in"));
                self.reconnect(&h);
            }
        }
        // (In the window the terminal is in: its notice, its restart.)
        for (id, host, code, said) in never_started {
            let no = self.window_of_pane(id).unwrap_or(self.win.win_no);
            self.in_window(no, |a| a.shell_failed(id, &host, code, &said));
        }
        for (id, text) in notes {
            self.pane_toast(id, text, ToastKind::Info);
        }
        self.keep_connected_profiles();
        for (host, cmd) in history {
            self.record_history(&host, cmd);
        }
        for r in records {
            if let Err(e) = crate::records::append(&self.model.data.root, &r) {
                self.model.data.log(&format!("record not written: {e}"));
            }
            if let Some(all) = self.model.records.as_mut() {
                all.push(r);
            }
        }
        // Old records and logs go at start and then hourly, off this thread.
        if self.model.last_prune.map(|t| t.elapsed() > Duration::from_secs(3600)).unwrap_or(true) {
            self.model.last_prune = Some(Instant::now());
            self.prune_records();
        }
        for (id, e) in events {
            self.handle_term_event(id, e);
        }
    }

    /// A host's agent: its answers; what waits for it when it is gone; a
    /// password asked for when ssh was refused.
    fn poll_host(&mut self, h: &str) {
        let resps = self.model.conns.get_mut(h).map(|c| c.poll()).unwrap_or_default();
        for r in resps {
            if r["event"] == "lsp" {
                self.lsp_remote_event(h, r);
            } else if r["event"] == "term" {
                self.held_event(h, r);
            } else {
                self.handle_response(h, r);
            }
        }
        // An agent that is gone answers nothing more: what was still
        // waiting for it fails now, instead of waiting for good (a file
        // "saving" for ever, and a "Save and close" behind it; a folder
        // that never lists).
        if let Some(ConnStatus::Failed(why)) = self.model.conns.get(h).map(|c| c.status.clone()) {
            self.model.overdue.retain(|k| k.0 != h);
            let waiting: Vec<u64> = self.model.pending.keys().filter(|(host, _)| host == h).map(|k| k.1).collect();
            for id in waiting {
                self.handle_response(h, json!({"id": id, "ok": false, "error": format!("agent offline: {why}")}));
            }
        }
        // The agent uses BatchMode ssh; if it failed before the interactive
        // pane finished authenticating (host key prompt, etc.), retry once
        // after that pane shows its first prompt.
        let failed = matches!(self.model.conns.get(h).map(|c| &c.status), Some(ConnStatus::Failed(_)));
        if failed && !self.model.agent_retried.contains(h) {
            let prompted = self.model.panes.values().any(|p| p.host == h && p.term.shell_prompted());
            if prompted {
                self.model.agent_retried.insert(h.to_string());
                self.reconnect(h);
            }
        }
        // Keys / ssh-agent were refused (or the password was wrong): ask
        // for a password once instead of leaving the panels dead.
        // (Not weft's own reason, which may quote ssh's "Permission
        // denied": ssh could not start weft for the password, say.)
        let denied = matches!(self.model.conns.get(h).map(|c| &c.status), Some(ConnStatus::Failed(e)) if e.contains("Permission denied") && !e.starts_with("weft: "));
        // ssh could not start weft for the password: said once, as the
        // dialog it was typed in has gone (no asking again: it was
        // never tried).
        let broke = matches!(self.model.conns.get(h).map(|c| &c.status), Some(ConnStatus::Failed(e)) if e.contains(host::ASKPASS_BROKE));
        if broke && self.model.auth.prompted.insert(h.to_string()) {
            self.notify(format!("{h}: {ASKPASS_BROKE_SAID}"), ToastKind::Error);
        }
        if denied && self.model.auth.prompt.is_none() && !self.model.auth.prompted.contains(h) {
            self.model.auth.prompted.insert(h.to_string());
            if self.model.auth.secrets.remove(h) {
                self.notify(format!("{h}: password was rejected"), ToastKind::Error);
            }
            self.model.auth.prompt = Some((h.to_string(), String::new()));
        }
    }

    pub(super) fn record_history(&mut self, host: &str, cmd: String) {
        let hist = self.model.history.entry(host.to_string()).or_default();
        if hist.last() == Some(&cmd) {
            return;
        }
        hist.retain(|h| h != &cmd);
        hist.push(cmd.clone());
        if hist.len() > 5000 {
            hist.remove(0);
        }
        if !self.model.settings.records.history.on {
            return;
        }
        // Appending keeps it cheap and greppable; the time line is bash's
        // HISTTIMEFORMAT form, used for the keep time.
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.model.data.path(&format!("history/{}.txt", host::safe_name(host))))
        {
            let _ = writeln!(f, "#{}\n{}", crate::records::now() as i64, cmd.replace('\n', " "));
        }
    }

    pub(crate) fn handle_term_event(&mut self, pane_id: usize, ev: TermEvent) {
        // A pane of another window: handled there (its toast, its side
        // panel following, a file it opens in that window's editor).
        if let Some(no) = self.window_of_pane(pane_id).filter(|no| *no != self.win.win_no) {
            self.in_window(no, |a| a.handle_term_event(pane_id, ev));
            return;
        }
        let Some(host) = self.model.panes.get(&pane_id).map(|p| p.host.clone()) else { return };
        // A serial device is not a shell weft talks to: what it prints never
        // opens files, sets the clipboard or asks for anything (a bell still rings).
        if matches!(self.profile(&host).kind, host::HostKind::Serial { .. }) && !matches!(ev, TermEvent::Bell) {
            return;
        }
        match ev {
            TermEvent::Bell => {
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    p.bell_at = Some(Instant::now());
                }
            }
            TermEvent::Clipboard(text) => {
                let n = text.chars().count();
                self.model.ctx.copy_text(text);
                self.toast(format!("{host}: copied {n} chars to the local clipboard"), ToastKind::Ok);
            }
            TermEvent::ClipboardRead { target, bell } => self.ask_clip_read(pane_id, host, target, bell),
            TermEvent::Notify(msg) => self.toast(format!("{host}: {msg}"), ToastKind::Info),
            TermEvent::CwdChanged => {
                if Some(pane_id) == self.active_pane_id() {
                    if let Some(cwd) = self.model.panes[&pane_id].term.cwd.clone() {
                        self.follow_terminal(&host, &cwd);
                    }
                }
            }
            TermEvent::Weft { anchor, value } => self.handle_weft(pane_id, &host, anchor, value),
            // No integration: read the shell's directory from its process.
            TermEvent::GuessedDone => {
                if let Some(pid) = self.model.panes.get(&pane_id).and_then(|p| p.shell_pid) {
                    self.request(&host, Op::Cwd { pid }, Pending::Cwd { pane: pane_id });
                }
            }
        }
    }

    pub(super) fn handle_weft(&mut self, pane_id: usize, host: &str, anchor: u64, v: Value) {
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        match s("t").as_str() {
            "open" => {
                let line = v.get("line").and_then(|l| l.as_u64()).unwrap_or(0) as usize;
                self.open_file(host, &s("path"), line);
            }
            "notify" => self.toast(format!("{host}: {}", s("msg")), ToastKind::Info),
            // weft's POSIX command runs there (not a Windows host's cmd).
            "sh" => {
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    p.boot_ran();
                }
            }
            // Its integration bound weft's key to empty the line.
            "clear-key" => {
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    p.clear_key = true;
                }
            }
            "shell" => {
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    // A shell starting anew: its own keys are still to be told.
                    p.clear_key = false;
                    p.shell_pid = v.get("pid").and_then(|x| x.as_u64());
                    // The shell it started, not the profile's guess: a nu or
                    // pwsh chosen, or the login shell (POSIX quotes broke
                    // there).
                    if p.lang == host::ShellLang::Posix {
                        p.lang = host::ShellLang::of_started(&s("name"));
                    }
                }
                self.model.data.log(&format!("pane {pane_id} [{host}] shell {} pid {}", s("name"), v["pid"]));
                self.shell_notice(host, &s("name"));
            }
            // The shell chosen for the host is not there (the bootstrap
            // looked): its login shell runs instead. Said.
            "shell-missing" => {
                let (wanted, using) = (s("wanted"), s("using"));
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    p.started_shell = None;
                }
                self.model.data.log(&format!("pane {pane_id} [{host}]: the chosen shell {wanted} is not there; its login shell ({using}) instead"));
                if self.model.shells.notes.insert(format!("{host}\nmissing {wanted}")) {
                    // (Most often there, but not on the PATH a command gets.)
                    let hint = if wanted.starts_with('/') { "" } else { " (not on the PATH a command gets there: give its full path)" };
                    self.toast(format!("{host}: the shell chosen for it, {wanted}, is not there{hint}: its login shell ({using}) is used instead. Shells… (command palette) to choose another"), ToastKind::Info);
                }
            }
            // A remote zsh takes its integration only by typing it (see
            // shell/zsh.zsh): once per shell start, before it has integrated.
            "inject" if s("shell") == "zsh" => {
                if let Some(p) = self.model.panes.get_mut(&pane_id) {
                    if !p.injected && !p.term.integrated {
                        p.injected = true;
                        p.send(b" eval \"$WEFT_ZSH\"\r");
                        p.lines_sent = p.lines_sent.saturating_sub(1);
                    }
                }
            }
            "widget" => {
                let Some(kind) = parse_widget(&v) else { return };
                let id = s("id");
                // A Files widget that names its folder only (bash's wls): its
                // entries are listed by the host's agent, as Files' are.
                if matches!(kind, WidgetKind::Files { .. }) && v.get("entries").is_none() {
                    let hidden = v.get("hidden").and_then(|x| x.as_bool()).unwrap_or(false);
                    self.request(host, Op::List { path: s("dir"), hidden, ignored: Some(true), mode: true }, Pending::WidgetFiles { pane: pane_id, id: id.clone() });
                }
                let rows = v.get("rows").and_then(|r| r.as_u64()).unwrap_or(1).clamp(1, 2000) as usize;
                let Some(p) = self.model.panes.get_mut(&pane_id) else { return };
                if let Some(w) = p.widgets.iter_mut().find(|w| w.id == id) {
                    w.kind = kind;
                } else {
                    let (anchor, came) = widget_line(p.widgets.last(), anchor);
                    p.widgets.push(InlineWidget { id, anchor, came, rows, kind, sort: None, chosen: None });
                    if p.widgets.len() > 300 {
                        p.widgets.remove(0);
                    }
                }
            }
            other => self.model.data.log(&format!("unknown weft event {other:?}")),
        }
    }
}

impl Pane {
    /// What its process printed, read and shown; its end.
    fn poll(&mut self, id: usize, ctx: &egui::Context, news: &mut News) {
        if let Some((at, _)) = &self.send_at {
            if Instant::now() >= *at {
                let (_, bytes) = self.send_at.take().unwrap();
                self.send(&bytes);
            } else {
                ctx.request_repaint_after(*at - Instant::now());
            }
        }
        // An ended serial console lets its port go (its last output
        // read): unplugged and plugged in again, it is the same name
        // (Linux gave it the next one while it was held) and Enter
        // opens it.
        // (A remote console's process is gone and its port with it; its
        // last words may still be on their way: read as any terminal's.)
        if self.exited && self.pty.as_mut().is_some_and(|p| p.is_port() && p.exited()) {
            self.pty = None;
        }
        if self.pty.is_none() {
            return;
        }
        // An app's synchronized update (DEC 2026) comes in whole.
        let now = Instant::now();
        let (bytes, ended) = self.read(id, now, news);
        if let Some(d) = self.sync.due(now) {
            ctx.request_repaint_after(d);
        }
        if !bytes.is_empty() {
            self.show(id, &bytes, news);
        }
        // (Looked at without new output too: a guessed prompt is
        // found a moment after its text came.)
        // (Or a menu's question, told at its answer: see Pane::send.)
        if !self.menu_seen && self.term.shell_prompted() {
            self.menu_seen = true;
        }
        if !self.seen.1 && self.term.shell_prompted() {
            self.seen.1 = true;
            news.timings.push(format!("startup: pane {id} [{}] first prompt at {}", self.host, crate::since_start()));
            news.prompted.push(self.host.clone());
        }
        if !self.exited && ended {
            self.exited = true;
            if self.may_have_failed() {
                self.judge_at = Some(now + App::JUDGE_AFTER);
                ctx.request_repaint_after(App::JUDGE_AFTER);
            }
        }
        if self.judge_at.is_some_and(|at| now >= at) {
            self.judge_at = None;
            let t = &self.term;
            let said = t.lines_text(t.first_line(), t.end_line() + 1);
            news.never_started.push((id, self.host.clone(), self.pty.as_mut().and_then(|p| p.exit_code(Duration::from_millis(300))), said));
        } else if let Some(at) = self.judge_at {
            ctx.request_repaint_after(at - now);
        }
    }

    /// Its output since the last frame, whole updates only, logged and
    /// traced; and has its process ended.
    fn read(&mut self, id: usize, now: Instant, news: &mut News) -> (Vec<u8>, bool) {
        let Some(pty) = self.pty.as_mut() else { return (Vec::new(), false) };
        // Seen ended before the read: its last output (ssh's own
        // error, say) is in this read, not left for after the end.
        let ended = pty.exited();
        let parts = pty.read_parts();
        let mut read: Vec<u8> = parts.iter().flat_map(|p| p.2.iter().copied()).collect();
        if let (Some(t), false) = (self.trace.as_mut(), read.is_empty()) {
            t.output(&read);
        }
        // A serial console's log: what the device sent, when it came
        // (not weft's own words).
        if let Some(l) = self.serial_log.as_mut() {
            for (t, info, b) in &parts {
                if !info {
                    l.write_at(weft_core::serial_log::Dir::Rx, *t, b);
                }
            }
            // Its day's limit reached: said, not only in the log.
            if l.take_filled() {
                news.notes.push((id, format!("{}: today's serial log is full; nothing more is logged today (Privacy… sets how much is kept)", self.host)));
            }
            if let Some(e) = l.take_broken() {
                news.notes.push((id, format!("{}: the serial log is not being written: {e}", self.host)));
            }
        }
        // Shown with a lone LF as CRLF.
        if let Some(last) = self.serial_last.as_mut() {
            let mut shown = Vec::with_capacity(read.len() + 16);
            for &b in &read {
                if b == b'\n' && *last != b'\r' {
                    shown.push(b'\r');
                }
                shown.push(b);
                *last = b;
            }
            read = shown;
        }
        let mut bytes = self.sync.push(&read, now);
        if ended {
            bytes.extend(self.sync.take());
        }
        (bytes, ended)
    }

    /// Output taken into its screen, and what it tells: weft's command ran,
    /// a refusal, the first of it.
    fn show(&mut self, id: usize, bytes: &[u8], news: &mut News) {
        let before = self.term.end_line();
        self.term.feed(&mut self.parser, bytes);
        if !self.boot_ran && bytes.windows(host::NO_DECODER_SAID.len()).any(|w| w == host::NO_DECODER_SAID.as_bytes()) {
            self.boot_ran();
        }
        // Its "sh" now, not with the other events after this
        // loop: a chosen shell that ends at once ends in this
        // read too, and was judged as if weft's command had not
        // run yet (no fallback after a password and a code).
        if !self.boot_ran && self.term.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "sh")) {
            self.boot_ran();
        }
        if !self.exec_refused && self.may_be_refused() && host::says_exec_unknown(&String::from_utf8_lossy(bytes)) {
            self.exec_refused = true;
        }
        if !self.seen.0 {
            self.seen.0 = true;
            news.timings.push(format!("startup: pane {id} [{}] first output at {}", self.host, crate::since_start()));
        }
        let replies = std::mem::take(&mut self.term.replies);
        // A terminal's answers go to a serial device too: logged
        // as sent.
        if let (Some(l), false) = (self.serial_log.as_mut(), replies.is_empty()) {
            l.write(weft_core::serial_log::Dir::Tx, &replies);
        }
        if let Some(pty) = self.pty.as_mut() {
            pty.answer(&replies);
        }
        if self.scroll > 0 {
            self.scroll += (self.term.end_line() - before) as usize;
        }
    }

    /// Ended: before its shell started? Judged a moment later (shell_failed).
    fn may_have_failed(&self) -> bool {
        // Ended before weft's command said it ran there, or (a
        // chosen shell) before its prompt: what ran it there?
        // (see shell_failed). Not by the code alone: Windows'
        // OpenSSH ends a session with a terminal with 0 whatever
        // ran, and a refusal can look like a prompt.
        let never_ran = self.shell_pid.is_none() && !self.boot_ran;
        // At once, a password at most: not a session that was
        // used and then ended (it reconnected as another shell,
        // and a forced command's host was saved as "Other").
        let refused = self.exec_refused || (never_ran && self.may_be_refused() && host::says_exec_unknown(&self.term.lines_text(self.term.first_line(), self.term.end_line() + 1)));
        let at_once = refused || (self.lines_sent <= 1 && self.started_at.elapsed() < App::AT_ONCE);
        // A chosen shell: soon after weft's command ran, nothing
        // typed into it since (not counting the time and lines
        // a password and a one-time code took before).
        let chose_quit = self.started_shell.is_some() && !self.seen.1 && self.booted.is_some_and(|(at, n)| self.lines_sent <= n && at.elapsed() < App::AT_ONCE);
        // (Not once the shell's prompt or a menu's was seen: a
        // bastion left with `quit` and code 1 was taken for a
        // refusal and the host saved as "Other". A refusal comes
        // before any prompt, after questions only.)
        ((never_ran && (refused || (at_once && !self.menu_seen))) || chose_quit) && !self.interrupted
    }

    /// What its output told; widgets scrolled out of it let go.
    fn take_events(&mut self, id: usize, news: &mut News) {
        for e in std::mem::take(&mut self.term.events) {
            news.events.push((id, e));
        }
        let first = self.term.first_line();
        self.widgets.retain(|w| w.anchor >= first);
    }

    /// Its commands begun and ended since: for the history, and kept as
    /// records.
    fn new_blocks(&mut self, keep: &crate::records::Records, news: &mut News) {
        for b in &self.term.blocks {
            if b.id > self.hist_seen && b.state() != BlockState::Prompt {
                self.hist_seen = b.id;
                if self.rec_cwd.as_ref().is_none_or(|c| c.0 != b.id) {
                    self.rec_cwd = Some((b.id, self.term.cwd.clone().or(self.initial_cwd.clone()).unwrap_or_default()));
                }
                if !b.command.is_empty() && !b.private {
                    news.history.push((self.host.clone(), b.command.clone()));
                }
            }
            if b.id > self.rec_seen && b.state() == BlockState::Done {
                self.rec_seen = b.id;
                if b.private || !keep.commands.on {
                    continue;
                }
                let mut out = self.term.block_output(b);
                if b.command.is_empty() && out.trim().is_empty() {
                    continue;
                }
                let cut = crate::records::limit_output(&mut out, keep.output_kb);
                let dur = b.duration.unwrap_or_default().as_secs_f64();
                let cwd = self.rec_cwd.take().filter(|c| c.0 == b.id).map(|c| c.1).unwrap_or_default();
                news.records.push(crate::records::Record { t: crate::records::now() - dur, host: self.host.clone(), cwd, cmd: b.command.clone(), exit: b.exit, dur, out, cut });
            }
        }
    }
}
