//! The hosts: their agents, passwords, and the shells weft starts there, those that fail too.

use super::*;

/// "Shells…": the choices being edited.
#[derive(Clone, Default)]
pub struct ShellsWindow {
    /// The remote host whose shell is chosen (the terminal's that had the
    /// keyboard; none: a local one).
    pub host: Option<String>,
    pub remote: String,
    pub unix: String,
    pub local: host::LocalShell,
    /// The host's terminals go on when weft or the connection ends
    /// (held.rs). None: it cannot hold any (no remote Linux or macOS).
    pub keep: Option<bool>,
    /// "End all" was pressed once, then.
    pub end_all: Option<Instant>,
    /// This computer's choices as they were when the window opened: only
    /// what is changed here is saved (a local shell set elsewhere while it
    /// was open was put back).
    pub was: Option<(host::LocalShell, String)>,
}

/// What to say of a shell weft has less than everything in (none: all of
/// it is there).
pub fn shell_notice_text(name: &str) -> Option<String> {
    const SEE: &str = "Shells… (command palette) lists what weft has in each shell, and lets you choose another";
    match host::shell_info(name) {
        Some(i) if i.support == host::ShellSupport::Full => None,
        Some(i) => Some(format!("{} has part of weft's shell integration. Not there: {}. {SEE}", i.title, i.missing.join("; "))),
        None => {
            let name = if name.is_empty() { "this shell" } else { name };
            Some(format!("{name} has no shell integration in weft: a terminal as any other. Not there: {}. {SEE}", host::NOT_INTEGRATED.join("; ")))
        }
    }
}

/// The toast of a password ssh could not hand to weft (the whole reason is
/// in the status bar's hover).
pub(super) const ASKPASS_BROKE_SAID: &str = "ssh could not start weft to take the password, so it was not tried (the status bar's \"agent offline\" says why)";

/// What ssh itself says when it could not connect or log in (OpenSSH's
/// words are English on every system); none of it: ssh got in, and what
/// failed ran on the host.
pub fn ssh_failed(said: &str) -> bool {
    const SSH_WORDS: &[&str] = &[
        "ssh: ",
        "Permission denied",
        "Host key verification failed",
        "Connection closed by",
        "Connection reset by",
        "Connection refused",
        "Connection timed out",
        "kex_exchange_identification",
        "Too many authentication failures",
        "Received disconnect from",
        "Unable to negotiate",
        "Bad configuration option",
        "Bad owner or permissions",
        "No route to host",
        "Could not resolve hostname",
    ];
    SSH_WORDS.iter().any(|w| said.contains(w))
}

/// ssh's words for a connection that was lost after it got in.
pub fn connection_lost(said: &str) -> bool {
    ["closed by remote host", "Broken pipe", "Connection reset", "Connection timed out", "Connection aborted", "Timeout, server"].iter().any(|w| said.contains(w))
}

impl App {
    /// A terminal of an ssh (or custom) host ended before weft's shell
    /// integration started there, not as it should (code 0) and not with
    /// ssh's own failure (no connection, refused keys or password: said in
    /// ssh's own words, which are English everywhere; its code, 255, says
    /// nothing on its own, as cmd ends with whatever the last piece of
    /// weft's command it ran did): the host ran weft's command and its
    /// shell could not. Which
    /// shell it is, is found by trying in turn and kept with the profile:
    /// a POSIX sh (weft's `exec sh -c …`), else Windows' cmd or PowerShell
    /// (cmd's "'exec' is not recognized…", in its own language: weft starts
    /// PowerShell there), else one weft does not know (a plain ssh, no
    /// agent). The terminal starts again, and the agent, as the shell is.
    /// How long after a terminal ends what it said is read (ssh's own
    /// error: Windows' console passes the last output on after the
    /// process has ended; without it, ssh's failure was taken for the
    /// shell's).
    pub(super) const JUDGE_AFTER: Duration = Duration::from_millis(500);

    /// How soon a refusal (or a shell that did not start) ends the terminal.
    pub(crate) const AT_ONCE: Duration = Duration::from_secs(20);

    /// The shell chosen for `host` did not start: its login shell, said once.
    pub(crate) fn shell_choice_quit(&mut self, id: usize, host: &str, choice: &str, how: &str) {
        if self.model.shells.choice_off.insert(host.to_string()) {
            self.model.data.log(&format!("pane {id} [{host}]: the chosen shell {choice} {how} before its prompt; its login shell instead"));
            self.toast(format!("{host}: the shell chosen for it, {choice}, did not start (it {how}): its login shell is used instead. Shells… (command palette) to choose another"), ToastKind::Info);
        }
        self.win.actions.push(Action::Restart(id));
    }

    pub(super) fn shell_failed(&mut self, id: usize, host: &str, code: Option<u32>, said: &str) {
        // No code: ended by a signal (stopped), not refused.
        let Some(code) = code else { return };
        if said.contains(crate::host::NO_DECODER_SAID) {
            return;
        }
        let refused = self.model.panes.get(&id).is_some_and(|p| p.exec_refused || (p.may_be_refused() && host::says_exec_unknown(said)));
        let (boot_ran, chose) = self.model.panes.get(&id).map(|p| (p.boot_ran || p.shell_pid.is_some(), p.started_shell.clone())).unwrap_or_default();
        // Started with the shell chosen for the host, which did not start:
        // its login shell instead, said (once: other terminals of the host
        // may have failed with it too).
        // (Where weft's command ran there. Not by its "shell" event: the
        // bash branch starts bash before it, and a chosen bash that did not
        // start had no fallback so.) ssh's words on the screen do not
        // count here: weft's command ran, so ssh got in ("Permission denied,
        // please try again" from a mistyped password before stopped this).
        // A connection lost just then is not the shell's: ssh ends with 255
        // and says so. (255 alone is not that: a shell killed by a signal
        // as it starts, pwsh without libicu say, ends ssh with 255 too.)
        let lost = code == 255 && connection_lost(said);
        if let Some(choice) = chose.filter(|_| boot_ran && code != 0 && !lost) {
            self.shell_choice_quit(id, host, &choice, &format!("ended with code {code}"));
            return;
        }
        if boot_ran {
            return;
        }
        // Ended with 0 and no word of `exec`: what the host runs instead (a
        // bastion's menu left with one line, a tmux detached, a note and
        // its end) ended as it does. Windows' refusal names exec in quotes,
        // in cmd and PowerShell alike, whatever its code.
        if code == 0 && !refused {
            return;
        }
        // ssh's own failure (it never got in), unless a shell there refused
        // weft's command: a mistyped password first ("Permission denied,
        // please try again") left ssh's words on the screen of one that did.
        if ssh_failed(said) && !refused {
            return;
        }
        let profile = self.profile(host);
        if !matches!(profile.kind, HostKind::Ssh { .. } | HostKind::Custom { .. }) {
            return;
        }
        let current = profile.remote_shell();
        // A custom profile's way in is its own (docker, kubectl, anything):
        // its failures say nothing weft can know in any tool's words. A
        // POSIX one moves on only where a shell refused weft's command in
        // so many words (cmd's and PowerShell's exec); a container not
        // running is left as it is (it was saved as Windows', then
        // "Other"). Once moved on, the next try's end counts as ever.
        if matches!(profile.kind, HostKind::Custom { .. }) && current == RemoteShell::Posix && !refused {
            return;
        }
        // Started for a shell already given up on (another terminal of the
        // host failed first): it starts again for the one tried now.
        if self.model.panes.get(&id).is_some_and(|p| p.started_as != current) {
            self.win.actions.push(Action::Restart(id));
            return;
        }
        if current == RemoteShell::Other {
            return;
        }
        let tried = self.model.shells.tried.entry(host.to_string()).or_default();
        if !tried.contains(&current) {
            tried.push(current);
        }
        // The ones weft supports not tried yet in this run, in turn (a
        // saved one may be wrong: the host was put in again with another
        // system); none left: a shell weft does not support.
        let next = [RemoteShell::Posix, RemoteShell::Windows].into_iter().find(|s| !tried.contains(s)).unwrap_or(RemoteShell::Other);
        let was = match current {
            RemoteShell::Posix => "a POSIX sh",
            _ => "Windows' cmd or PowerShell",
        };
        let now = match next {
            RemoteShell::Posix => "trying a POSIX sh",
            RemoteShell::Windows => "trying Windows' PowerShell",
            RemoteShell::Other => "a shell weft does not support: a plain ssh, without its shell integration; Files, editor and search do not run there",
        };
        self.model.data.log(&format!("pane {id} [{host}]: weft's command for {was} ended with {code} before the shell started; {now}"));
        self.mark_shell(host, next);
        if next == RemoteShell::Other {
            self.toast(format!("{host}: {}", crate::host::UNSUPPORTED_SHELL), ToastKind::Info);
        }
        self.win.actions.push(Action::Restart(id));
    }

    /// The shell chosen to run on this host instead of its login shell
    /// ("Shells…"): a remote host's, or on macOS and Linux this computer's.
    /// None where it did not start in this run.
    pub fn shell_choice(&self, host: &str) -> Option<String> {
        if self.model.shells.choice_off.contains(host) {
            return None;
        }
        let chosen = if self.profile(host).is_local() {
            if cfg!(windows) {
                return None;
            }
            self.model.settings.unix_shell.trim()
        } else {
            self.model.settings.remote_shells.get(host).map(|s| s.trim()).unwrap_or("")
        };
        (!chosen.is_empty()).then(|| chosen.to_string())
    }

    /// A host's shell is this one: where weft has less than everything in
    /// it, what is not there is said, once a run for a host and shell.
    pub fn shell_notice(&mut self, host: &str, name: &str) {
        let Some(text) = shell_notice_text(name) else { return };
        if !self.model.shells.notes.insert(format!("{host}\n{name}")) {
            return;
        }
        self.model.data.log(&format!("[{host}] {text}"));
        self.toast(format!("{host}: {text}"), ToastKind::Info);
    }

    /// A host kept as one whose shell weft does not support is tried again
    /// once a run, as its first terminal opens (it may have one now; with a
    /// plain ssh nothing fails, so nothing else would find out).
    pub(super) fn recheck_shell(&mut self, host: &str) {
        if self.model.shells.tried.contains_key(host) {
            return;
        }
        let profile = self.profile(host);
        if !matches!(profile.kind, HostKind::Ssh { .. } | HostKind::Custom { .. }) {
            return;
        }
        self.model.shells.tried.insert(host.to_string(), Vec::new());
        if profile.remote_shell() == RemoteShell::Other {
            self.model.data.log(&format!("[{host}]: kept as a shell weft does not support; trying a POSIX sh and Windows' PowerShell again"));
            self.mark_shell(host, RemoteShell::Posix);
        }
    }

    /// The host's shell is (to be tried as) this one: kept with its
    /// profile, and its connection's copy, whose agent starts again.
    pub(super) fn mark_shell(&mut self, host: &str, to: RemoteShell) {
        let profile = self.profile(host);
        let mut kept = false;
        for p in self.model.settings.profiles.iter_mut().filter(|p| p.name == host) {
            p.set_remote_shell(to);
            kept = true;
        }
        // One made in Connect has connected: the host ran weft's command.
        // Kept now (with a plain shell its prompt is never seen).
        if let Some(i) = self.model.trial_profiles.iter().position(|p| p.name == host) {
            let mut p = self.model.trial_profiles.remove(i);
            p.set_remote_shell(to);
            self.model.data.log(&format!("profile \"{host}\" kept: it connected"));
            self.model.settings.profiles.push(p);
            kept = true;
        }
        if !kept {
            // A host known by its name alone (~/.ssh/config): it becomes a
            // profile, so what was found stays with it.
            let mut p = profile;
            p.set_remote_shell(to);
            self.model.settings.profiles.push(p);
        }
        self.save_settings();
        // (Said while its shell was not known.)
        self.model.notices.forget(&crate::held::not_held_said(host));
        // The connection keeps its own copy of the profile.
        let marked = self.profile(host);
        if let Some(c) = self.model.conns.get_mut(host) {
            c.profile = marked;
            self.reconnect(host);
        }
    }

    /// A profile made in Connect is kept in settings once it has connected:
    /// a terminal of it showed its prompt, or its agent is up.
    pub fn keep_connected_profiles(&mut self) {
        let connected = |app: &App, name: &str| {
            app.model.panes.values().any(|p| p.host == name && p.seen.1) || app.model.conns.get(name).is_some_and(|c| c.status == ConnStatus::Ready)
        };
        let (done, rest): (Vec<Profile>, Vec<Profile>) = std::mem::take(&mut self.model.trial_profiles).into_iter().partition(|p| connected(self, &p.name));
        self.model.trial_profiles = rest;
        if !done.is_empty() {
            for p in done {
                self.model.data.log(&format!("profile \"{}\" kept: it connected", p.name));
                self.model.settings.profiles.push(p);
            }
            self.save_settings();
        }
    }

    pub fn profile(&self, name: &str) -> Profile {
        if let Some(p) = self.model.settings.profiles.iter().chain(self.model.trial_profiles.iter()).find(|p| p.name == name) {
            return p.clone();
        }
        if name == "local" {
            return Profile::local();
        }
        Profile::ssh(name)
    }

    pub fn ensure_conn(&mut self, host: &str) {
        if !self.model.conns.contains_key(host) {
            let secret = self.model.auth.secrets.get(host).map(|s| s.to_string());
            let conn = Conn::open_with_pythons(self.profile(host), &self.model.data, self.wake(), secret, Some(self.model.settings.remote_python.clone()));
            self.model.conns.insert(host.to_string(), conn);
        }
    }

    /// The Pythons tried on remote hosts (settings "remote_python"): kept,
    /// and given to every connection (each has its own: they no longer
    /// read one list of the whole program).
    pub fn set_remote_python(&mut self, list: Vec<String>) {
        self.model.settings.remote_python = if list.is_empty() { crate::host::DEFAULT_PYTHONS.iter().map(|s| s.to_string()).collect() } else { list };
        crate::host::set_pythons(&self.model.settings.remote_python);
        for c in self.model.conns.values_mut() {
            c.pythons = Some(self.model.settings.remote_python.clone());
        }
    }

    pub fn reconnect(&mut self, host: &str) {
        let wake = self.wake();
        let secret = self.model.auth.secrets.get(host).map(|s| s.to_string());
        if let Some(c) = self.model.conns.get_mut(host) {
            c.connect(wake, secret);
        }
    }

    /// Remember a password for this session only (never saved) and retry the agent.
    pub fn set_password(&mut self, host: &str, password: String) {
        let password = zeroize::Zeroizing::new(password);
        let given = !password.is_empty();
        if password.is_empty() {
            self.model.auth.secrets.remove(host);
        } else {
            self.model.auth.secrets.insert(host, password);
        }
        self.model.agent_retried.insert(host.to_string());
        self.model.auth.prompted.remove(host);
        if self.model.conns.contains_key(host) {
            self.reconnect(host);
        }
        // Its terminals that have not got in, waiting at a question before
        // any shell (ssh's password, as all of a session's do after a start;
        // told by its shape, in any words) or ended: started again with it,
        // instead of each asking for it once more. One that got in is left
        // as it is.
        if given {
            let waiting: Vec<usize> = self
                .model.panes
                .iter()
                .filter(|(_, p)| p.host == host && !p.seen.1 && (p.exited || p.term.at_prompt_question()))
                .map(|(id, _)| *id)
                .collect();
            for id in waiting {
                self.model.data.log(&format!("pane {id} [{host}] started again with the password given"));
                self.win.actions.push(Action::Restart(id));
            }
        }
    }
}
