//! The terminals: started, split, closed, focused, their tabs.

use super::*;

pub struct Tab {
    pub root: Node,
    pub active: usize,
    /// Show only the active pane, full size (tmux-style zoom).
    pub zoomed: bool,
    /// The name given it (Rename tab): shown instead of its host and
    /// folder.
    pub name: Option<String>,
}

impl Tab {
    /// What it is called: the name given it, else its pane's host and
    /// folder.
    pub fn title(&self, pane: Option<&Pane>) -> String {
        self.name.clone().unwrap_or_else(|| pane.map(Pane::title).unwrap_or_default())
    }
}

/// Which tabs a tab's context menu closes, relative to that tab.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum CloseWhich {
    This,
    Others,
    Right,
    Left,
    All,
    /// The editor's tabs of the same kind as this one (files, memos, Git's
    /// diffs): `App::files_to_close`. Terminal tabs have no kinds.
    Kind,
}

impl CloseWhich {
    pub const MENU: [(CloseWhich, &'static str); 5] =
        [(CloseWhich::This, "Close"), (CloseWhich::Others, "Close others"), (CloseWhich::Right, "Close to the right"), (CloseWhich::Left, "Close to the left"), (CloseWhich::All, "Close all")];
}

/// Indices of the tabs to close among `n` around tab `at`, highest first
/// (so removing them one by one keeps the rest valid).
pub fn tabs_to_close(n: usize, at: usize, which: CloseWhich) -> Vec<usize> {
    (0..n)
        .rev()
        .filter(|&i| match which {
            CloseWhich::This => i == at,
            CloseWhich::Others => i != at,
            CloseWhich::Right => i > at,
            CloseWhich::Left => i < at,
            CloseWhich::All => true,
            CloseWhich::Kind => i == at,
        })
        .collect()
}

impl App {
    /// What the tab a pane is in is called (in any window).
    pub(crate) fn tab_title_of(&self, pane: usize) -> String {
        let tab = std::iter::once(&self.win).chain(&self.others).flat_map(|w| &w.tabs).find(|t| {
            let mut leaves = Vec::new();
            t.root.leaves(&mut leaves);
            leaves.contains(&pane)
        });
        match tab {
            Some(t) => t.title(self.model.panes.get(&t.active)),
            None => self.model.panes.get(&pane).map(Pane::title).unwrap_or_default(),
        }
    }

    /// A tab named (what is typed, its ends trimmed): none, or what it is
    /// called anyway (its host and folder, left as it was), is its host and
    /// folder again, as they change.
    pub(crate) fn rename_tab(&mut self, ti: usize, typed: &str) {
        let Some(t) = self.win.tabs.get(ti) else { return };
        let auto = self.model.panes.get(&t.active).map(Pane::title).unwrap_or_default();
        let typed = typed.trim();
        let name = (!typed.is_empty() && (typed != auto || t.name.is_some())).then(|| typed.to_string());
        if name != t.name {
            self.win.tabs[ti].name = name;
            self.save_settings();
        }
    }

    /// For terminal output: draw a few ms later, so what arrives in several
    /// reads (a line cleared, then written again; a character, then the
    /// cursor moved back) shows once, whole, instead of flickering through
    /// its steps (as kitty's input delay does).
    pub(super) fn wake_term(&self) -> impl Fn() + Send + Clone + 'static {
        let ctx = self.model.ctx.clone();
        move || ctx.request_repaint_after(std::time::Duration::from_millis(4))
    }

    pub fn spawn_pane(&mut self, host: &str, cwd: Option<String>) -> usize {
        self.spawn_pane_as(host, cwd, None)
    }

    /// `spawn_pane`, going back to the shell its host holds as `held`.
    pub fn spawn_pane_as(&mut self, host: &str, cwd: Option<String>, held: Option<String>) -> usize {
        let id = self.model.next_pane;
        self.model.next_pane += 1;
        self.recheck_shell(host);
        self.ensure_conn(host);
        let mut pane = Pane::new(id, host, cwd);
        match held {
            Some(name) => self.start_held(&mut pane, Some(name)),
            None => self.start_pty(&mut pane),
        }
        self.model.panes.insert(id, pane);
        if !self.model.history.contains_key(host) {
            let hist = std::fs::read_to_string(self.model.data.path(&format!("history/{}.txt", host::safe_name(host))))
                .map(|s| s.lines().filter_map(crate::records::history_command).map(String::from).collect())
                .unwrap_or_default();
            self.model.history.insert(host.to_string(), hist);
        }
        id
    }

    /// A pane for `host` not started: it waits for Enter (see Pane::held).
    pub fn spawn_pane_held(&mut self, host: &str, cwd: Option<String>) -> usize {
        let id = self.model.next_pane;
        self.model.next_pane += 1;
        let mut pane = Pane::new(id, host, cwd);
        pane.exited = true;
        pane.held = true;
        self.model.panes.insert(id, pane);
        id
    }

    /// Start its shell: held on its host where that is asked for.
    pub fn start_pty(&mut self, pane: &mut Pane) {
        pane.held = false;
        pane.not_held = None;
        // (One whose shell is there still goes back to it: Enter.)
        let there = pane.hold.take().filter(|h| h.back).map(|h| h.name);
        let refused = if there.is_some() || !self.holds(&pane.host) {
            None
        } else if self.x11_not_held(&pane.host) {
            Some("X11 forwarding is on for this host".to_string())
        } else {
            self.agent_failed(&pane.host)
        };
        if there.is_some() || (self.holds(&pane.host) && refused.is_none()) {
            pane.start_over(pane.term.cols, pane.term.rows, self.model.settings.guess_blocks);
            pane.clear_with_esc = false;
            pane.lang = self.profile(&pane.host).shell_lang();
            self.start_held(pane, there);
        } else {
            if let Some(why) = refused {
                self.say_not_held(pane, &why);
            }
            self.start_plain(pane);
        }
    }

    /// Its shell in a terminal of its own (ssh's, this PC's): it ends with
    /// weft.
    pub fn start_plain(&mut self, pane: &mut Pane) {
        let prof = self.profile(&pane.host);
        if let host::HostKind::Serial { via, port, baud } = prof.kind.clone() {
            self.start_serial(pane, &via, &port, baud);
            return;
        }
        let secret = if prof.is_local() { None } else { self.model.auth.secrets.get(&pane.host) };
        pane.started_as = prof.remote_shell();
        let choice = self.shell_choice(&pane.host);
        pane.started_shell = choice.clone();
        let mut argv = prof.pty_argv_with(pane.initial_cwd.as_deref(), secret.is_some(), choice.as_deref());
        let mut env = secret.as_deref().map(|s| host::askpass_env(s)).unwrap_or_default();
        if prof.is_local() {
            let (a, e) = host::local_shell_with(self.model.settings.local_shell, choice.as_deref().unwrap_or(""));
            argv = a;
            env.extend(e);
            // Windows' shells say nothing of themselves as they start.
            if cfg!(windows) && self.model.settings.local_shell == host::LocalShell::Cmd {
                self.shell_notice(&pane.host.clone(), "cmd");
            }
        }
        // (A Windows host's terminal is PowerShell too: Esc there as well.)
        let local_esc = prof.is_local() && cfg!(windows) && !argv.first().and_then(|a| std::path::Path::new(a).file_stem()).is_some_and(|s| s.eq_ignore_ascii_case("nu"));
        pane.clear_with_esc = local_esc || (!prof.is_local() && pane.started_as == RemoteShell::Windows);
        pane.lang = if prof.is_local() && cfg!(windows) { argv.first().map(|a| host::ShellLang::of_local(a)).unwrap_or_default() } else { prof.shell_lang() };
        // X11 forwarding: ssh sends the GUI to the X server here (started if
        // installed and not running); DISPLAY last, so it wins over askpass's.
        if matches!(prof.kind, host::HostKind::Ssh { x11: true, .. }) {
            if cfg!(windows) {
                env.push(("DISPLAY".into(), crate::x11::DISPLAY.into()));
            }
            match crate::x11::ensure_server() {
                Ok(Some(name)) => self.toast(format!("started {name} for X11: GUI programs on {} show here", pane.host), ToastKind::Info),
                Ok(None) => {}
                Err(e) => self.toast(e, ToastKind::Error),
            }
        }
        // (ssh started where its askpass is found, when that matters.)
        let local_cwd = if prof.is_local() { pane.initial_cwd.clone() } else { host::askpass_dir(&env).map(|d| d.display().to_string()) };
        let shown: Vec<String> =
            argv.iter().map(|a| if a.len() > 120 { format!("{}…({} bytes)", a.chars().take(60).collect::<String>(), a.len()) } else { a.clone() }).collect();
        self.model.data.log(&format!("pane {} [{}] spawn {:?}", pane.id, pane.host, shown));
        pane.start_over(pane.term.cols, pane.term.rows, self.model.settings.guess_blocks);
        match host::askpass_ready(&env).and_then(|_| Pty::spawn(&argv, local_cwd.as_deref(), &env, pane.term.cols as u16, pane.term.rows as u16, self.wake_term())) {
            Ok(p) => {
                pane.pty = Some(p);
                pane.exited = false;
                pane.spawn_error = None;
            }
            Err(e) => {
                self.model.data.log(&format!("pane {} spawn failed: {e}", pane.id));
                pane.pty = None;
                pane.exited = true;
                pane.spawn_error = Some(e);
            }
        }
    }

    /// A serial console pane: a local port opened here, or a remote one
    /// through that host's ssh with the bridge (remote/serial.py).
    pub(super) fn start_serial(&mut self, pane: &mut Pane, via: &str, port: &str, baud: u32) {
        // A remote console's typing is kept once its port is open (not an
        // answer to the bridge, nor a sudo password).
        let logs = self.model.data.path("logs");
        pane.serial_log = Some(if via == "local" {
            weft_core::serial_log::Writer::new(logs, &pane.host)
        } else {
            // The bridge's own line for this port, whole (ssh's banner may
            // say "connected to" too, before a password is typed).
            weft_core::serial_log::Writer::after(logs, &pane.host, &format!("\x1b[2m{}{port} at {baud}", host::SERIAL_READY))
        });
        // Opened again (Enter after it ended): what the device said before
        // stays on the screen (a boot log), a line between.
        if pane.serial_opened {
            pane.parser = vte::Parser::new();
            pane.term.reset_modes();
            pane.term.feed(&mut pane.parser, b"\r\n\x1b[2m\xe2\x80\x94 opened again \xe2\x80\x94\x1b[0m\r\n");
        } else {
            pane.term = Term::new(pane.term.cols, pane.term.rows);
            pane.term.show_guesses = self.model.settings.guess_blocks;
        }
        pane.serial_last = Some(0);
        pane.injected = true; // no shell integration to inject
        pane.shell_pid = None;
        pane.parser = vte::Parser::new();
        pane.widgets.clear();
        pane.hist_seen = 0;
        pane.rec_seen = 0;
        pane.rec_cwd = None;
        pane.judge_at = None;
        let result = if via == "local" {
            self.model.data.log(&format!("pane {} serial {port} at {baud}", pane.id));
            match Pty::serial(port, baud, self.wake_term()) {
                // Not this user's to open (Linux, macOS: not in its group):
                // the bridge opens it here as on a remote host, says how to
                // be let in for good, and asks to open it with sudo now (the
                // password asked in the tab; weft keeps none). Its typing is
                // logged once the port is open, as a remote one's.
                Err(e) if cfg!(unix) && e.contains(weft_core::pty::SERIAL_DENIED) => {
                    self.model.data.log(&format!("pane {} serial {port}: {e}; through the bridge, for sudo", pane.id));
                    pane.serial_log = Some(weft_core::serial_log::Writer::after(self.model.data.path("logs"), &pane.host, &format!("\x1b[2m{}{port} at {baud}", host::SERIAL_READY)));
                    let argv = vec!["sh".to_string(), "-c".to_string(), host::serial_command_of(port, baud, &self.model.settings.remote_python)];
                    Pty::spawn(&argv, None, &[], pane.term.cols as u16, pane.term.rows as u16, self.wake_term())
                }
                r => r.map_err(|e| {
                    // Is it one of ours?
                    let ours = self.model.panes.values().find(|p| p.id != pane.id && p.host == pane.host && !p.exited).map(|p| p.title());
                    match ours {
                        Some(t) => format!("{e} — open in this weft already, in the tab \"{t}\""),
                        None => e,
                    }
                }),
            }
        } else {
            let through = self.profile(via);
            let secret = self.model.auth.secrets.get(via);
            let argv = through.serial_argv_with(port, baud, secret.is_some(), Some(&self.model.settings.remote_python));
            let env = secret.as_deref().map(|s| host::askpass_env(s)).unwrap_or_default();
            self.model.data.log(&format!("pane {} serial {via}:{port} at {baud} over {}", pane.id, argv.first().cloned().unwrap_or_default()));
            if argv.is_empty() {
                Err(match through.remote_shell() {
                    crate::host::RemoteShell::Posix => format!("{via}: serial consoles go through ssh or a custom transport"),
                    _ => format!("{via}: a serial console on a remote host needs a POSIX shell there (Linux, macOS); {via}'s is Windows' or one weft does not support"),
                })
            } else {
                let dir = host::askpass_dir(&env).map(|d| d.display().to_string());
                host::askpass_ready(&env).and_then(|_| Pty::spawn(&argv, dir.as_deref(), &env, pane.term.cols as u16, pane.term.rows as u16, self.wake_term()))
            }
        };
        match result {
            Ok(p) => {
                pane.serial_opened = true;
                pane.pty = Some(p);
                pane.exited = false;
                pane.spawn_error = None;
            }
            Err(e) => {
                self.model.data.log(&format!("pane {} serial failed: {e}", pane.id));
                pane.pty = None;
                pane.exited = true;
                pane.spawn_error = Some(e);
            }
        }
    }

    pub fn active_pane_id(&self) -> Option<usize> {
        self.win.tabs.get(self.win.active_tab).map(|t| t.active)
    }

    pub fn active_pane(&self) -> Option<&Pane> {
        self.active_pane_id().and_then(|id| self.model.panes.get(&id))
    }

    pub fn active_host(&self) -> String {
        self.active_pane().map(|p| p.host.clone()).unwrap_or_else(|| "local".into())
    }

    pub fn new_tab(&mut self, host: &str, cwd: Option<String>) {
        let id = self.spawn_pane(host, cwd);
        self.show_in_new_tab(id);
    }

    pub fn show_in_new_tab(&mut self, id: usize) {
        self.win.tabs.push(Tab { root: Node::Leaf(id), active: id, zoomed: false, name: None });
        self.win.active_tab = self.win.tabs.len() - 1;
        self.show_region(Region::Terms);
        self.win.focus_term = true;
        self.on_active_changed();
    }

    pub fn split(&mut self, vertical: bool) {
        let Some(cur) = self.active_pane_id() else { return };
        let (host, cwd) = {
            let p = &self.model.panes[&cur];
            (p.host.clone(), p.term.cwd.clone().or(p.initial_cwd.clone()))
        };
        let id = self.spawn_pane(&host, cwd);
        let tab = &mut self.win.tabs[self.win.active_tab];
        tab.root.split_leaf(cur, id, vertical);
        tab.active = id;
        tab.zoomed = false;
        self.show_region(Region::Terms);
        self.win.focus_term = true;
    }

    /// Zoom the active pane to the whole tab, or restore the split layout.
    pub fn toggle_zoom(&mut self) {
        let Some(tab) = self.win.tabs.get_mut(self.win.active_tab) else { return };
        let mut leaves = Vec::new();
        tab.root.leaves(&mut leaves);
        if leaves.len() < 2 && !tab.zoomed {
            self.toast("zoom needs a split tab (Ctrl+Shift+D / E)", ToastKind::Info);
            return;
        }
        tab.zoomed = !tab.zoomed;
        self.show_region(Region::Terms);
        self.win.focus_term = true;
    }

    pub fn close_pane(&mut self, id: usize) {
        if let Some(p) = self.model.panes.remove(&id) {
            self.held_closed(&p);
        }
        for ti in 0..self.win.tabs.len() {
            let mut leaves = Vec::new();
            self.win.tabs[ti].root.leaves(&mut leaves);
            if !leaves.contains(&id) {
                continue;
            }
            let root = std::mem::replace(&mut self.win.tabs[ti].root, Node::Leaf(0));
            match root.remove(id) {
                Some(r) => {
                    let mut rest = Vec::new();
                    r.leaves(&mut rest);
                    self.win.tabs[ti].root = r;
                    self.win.tabs[ti].zoomed = false;
                    if self.win.tabs[ti].active == id {
                        self.win.tabs[ti].active = rest[0];
                    }
                }
                None => {
                    self.win.tabs.remove(ti);
                    if self.win.active_tab >= self.win.tabs.len() {
                        self.win.active_tab = self.win.tabs.len().saturating_sub(1);
                    }
                }
            }
            break;
        }
        if self.win.tabs.is_empty() {
            self.last_tab_gone();
        }
        self.win.focus_term = true;
        // Another terminal has the keyboard now: Files goes with it.
        self.on_active_changed();
    }

    /// Close terminal tabs around tab `at` (tab context menu). The tab that
    /// was right-clicked stays selected when it survives.
    pub fn close_tabs(&mut self, at: usize, which: CloseWhich) {
        let keep = self.win.tabs.get(at).map(|t| t.active).filter(|_| !matches!(which, CloseWhich::This | CloseWhich::All));
        for ti in tabs_to_close(self.win.tabs.len(), at, which) {
            self.close_tab(ti);
        }
        if let Some(id) = keep {
            self.focus_pane(id);
        }
    }

    pub fn close_tab(&mut self, ti: usize) {
        let mut leaves = Vec::new();
        self.win.tabs[ti].root.leaves(&mut leaves);
        for id in leaves {
            self.close_pane(id);
        }
    }

    pub fn focus_pane(&mut self, id: usize) {
        for (ti, t) in self.win.tabs.iter_mut().enumerate() {
            let mut leaves = Vec::new();
            t.root.leaves(&mut leaves);
            if leaves.contains(&id) {
                t.active = id;
                self.win.active_tab = ti;
                self.on_active_changed();
                return;
            }
        }
    }

    /// Keyboard resizing: the border of the active pane's nearest split
    /// that way (left/right: panes side by side; up/down: one above the
    /// other) moves `delta` of that split, the way the arrow points. Said
    /// when there is no such split.
    pub fn resize_pane(&mut self, side_by_side: bool, delta: f32) {
        let Some(id) = self.active_pane_id() else { return };
        let Some(tab) = self.win.tabs.get_mut(self.win.active_tab) else { return };
        // Zoomed, one pane fills the tab: nothing to resize.
        if tab.zoomed {
            return;
        }
        if !tab.root.nudge(id, side_by_side, delta).1 {
            let way = if side_by_side { "beside it" } else { "above or below it" };
            self.toast(format!("no pane {way} to resize against"), ToastKind::Info);
        }
    }

    pub fn focus_dir(&mut self, dx: f32, dy: f32) {
        let Some(cur) = self.active_pane_id() else { return };
        let Some(&(_, r)) = self.win.pane_rects.iter().find(|(id, _)| *id == cur) else { return };
        let c = r.center();
        let best = self
            .win.pane_rects
            .iter()
            .filter(|(id, _)| *id != cur)
            .filter_map(|&(id, o)| {
                let d = o.center() - c;
                let along = d.x * dx + d.y * dy;
                if along <= 1.0 {
                    return None;
                }
                let across = (d.x * dy).abs() + (d.y * dx).abs();
                Some((id, along + across * 2.0))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((id, _)) = best {
            self.focus_pane(id);
            self.win.focus_term = true;
        }
    }

    pub fn on_active_changed(&mut self) {
        if let Some(p) = self.active_pane() {
            let host = p.host.clone();
            // (A shell that has not said where it is yet is where it was started.)
            if let Some(cwd) = p.term.cwd.clone().or(p.initial_cwd.clone()) {
                self.follow_terminal(&host, &cwd);
            }
        }
    }

    /// The terminal Files' actions for `host` go to: the active one, if it
    /// is that host's (another host's got this one's paths: a Linux path
    /// cd'd in this PC's PowerShell).
    pub fn pane_of(&self, host: &str) -> Option<usize> {
        self.active_pane_id().filter(|id| self.model.panes.get(id).is_some_and(|p| p.host == host))
    }

    /// A cd to `path`, in the language of that terminal's shell.
    pub fn cd_in(&self, id: usize, path: &str) -> String {
        self.model.panes.get(&id).map(|p| p.lang).unwrap_or_default().cd(path)
    }

    /// `path` quoted for that terminal's shell.
    pub fn quote_in(&self, id: usize, path: &str) -> String {
        self.model.panes.get(&id).map(|p| p.lang).unwrap_or_default().quote(path)
    }

    pub fn run_in_pane(&mut self, id: usize, cmd: &str) {
        // Nothing to run (a block whose text the shell did not tell): not
        // an empty line sent.
        if cmd.trim().is_empty() {
            return;
        }
        // (Seen where it runs: a minimized terminal comes back.)
        self.show_region(Region::Terms);
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        // (A run's command still to go after its Esc: busy too, or the
        // second run took its place and the first was lost.)
        if !p.term.at_prompt() || p.send_at.is_some() {
            self.toast("pane is busy — command not sent", ToastKind::Error);
            return;
        }
        // Clear whatever is on the line, then run: Esc in Windows' own
        // PowerShell and cmd; Ctrl-U elsewhere (bash and zsh read Esc and
        // the command's first letter as one key, Meta-l for `ls`: the
        // command lost its first letter on macOS and Linux). Esc on a write
        // of its own: with the command in the same write the console takes
        // it with the next key, and what was on the line stayed; and on a
        // write of its own but at once, a console that reads late (a busy
        // PC, ssh on the way) took both together: the command 150 ms after
        // it. (By the shell that started: nu chosen but not installed is
        // PowerShell.)
        // Its text for the block (a shell that marks no start reads it off
        // the screen at the Enter, before the shell has echoed it).
        p.term.user_runs(Some(cmd));
        // weft's own key where its integration bound one: Esc and Ctrl-U are
        // the default editing modes' (vi's insert mode takes Esc as leaving
        // it, PSReadLine's Emacs mode as Meta).
        let mut bytes = if p.clear_key {
            CLEAR_KEY.to_vec()
        } else if p.clear_with_esc {
            p.send(b"\x1b");
            Vec::new()
        } else {
            b"\x15".to_vec()
        };
        bytes.extend_from_slice(cmd.as_bytes());
        bytes.push(b'\r');
        if p.clear_with_esc && !p.clear_key {
            p.send_at = Some((Instant::now() + Duration::from_millis(150), bytes));
            self.model.ctx.request_repaint_after(Duration::from_millis(150));
        } else {
            p.send(&bytes);
        }
    }

    pub fn paste_into(&mut self, id: usize, text: &str) {
        if !self.model.panes.contains_key(&id) {
            return;
        }
        self.show_region(Region::Terms);
        let Some(p) = self.model.panes.get_mut(&id) else { return };
        let text = text.replace("\r\n", "\n").replace('\n', "\r");
        // Not bracketed on a serial console: the device may have rebooted
        // under a shell that had asked for it, and its boot loader took
        // the markers as typing.
        if p.term.bracketed_paste && p.serial_log.is_none() {
            let mut b = b"\x1b[200~".to_vec();
            b.extend_from_slice(text.replace('\x1b', "").as_bytes());
            b.extend_from_slice(b"\x1b[201~");
            p.send(&b);
        } else {
            p.send(text.as_bytes());
        }
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;

    #[test]
    fn tab_close_sets() {
        use CloseWhich::*;
        assert_eq!(tabs_to_close(5, 2, This), [2]);
        assert_eq!(tabs_to_close(5, 2, Others), [4, 3, 1, 0]);
        assert_eq!(tabs_to_close(5, 2, Right), [4, 3]);
        assert_eq!(tabs_to_close(5, 2, Left), [1, 0]);
        assert_eq!(tabs_to_close(3, 0, All), [2, 1, 0]);
        assert!(tabs_to_close(3, 0, Left).is_empty());
        assert!(tabs_to_close(3, 2, Right).is_empty());
    }
}
