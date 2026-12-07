//! A host as weft reaches it: its profile (kind, command, shell), the local shells, quoting for each shell, askpass, ssh's config.

use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum HostKind {
    Local,
    Ssh {
        target: String,
        #[serde(default)]
        args: Vec<String>,
        /// X11 forwarding: GUI programs run there show here (see x11.rs).
        #[serde(default)]
        x11: bool,
        /// The shell it runs commands with: weft's terminal and agent start
        /// in its language. Found by trying, kept here; can be set by hand.
        #[serde(default, skip_serializing_if = "RemoteShell::is_posix")]
        shell: RemoteShell,
        /// weft 0.10.5's word for a host whose shell was not POSIX: read as
        /// `shell: windows` (Profile::remote_shell), not written again.
        #[serde(default, skip_serializing)]
        plain: bool,
    },
    /// Any command that behaves like `ssh HOST CMD` (receives the remote
    /// command string as its last argument), e.g. `["wsl", "-e", "sh", "-c"]`.
    Custom {
        pty: Vec<String>,
        agent: Vec<String>,
        /// As Ssh's.
        #[serde(default, skip_serializing_if = "RemoteShell::is_posix")]
        shell: RemoteShell,
        #[serde(default, skip_serializing)]
        plain: bool,
    },
    /// A serial console (UART): `port` on the host named `via` ("local": a
    /// COM port opened by weft; a remote host: remote/serial.py run there).
    Serial { via: String, port: String, baud: u32 },
}

/// The profile for what was typed in Connect: one of that name, else one
/// for the same host with the same options (under any name), else a new
/// one (added to `profiles`). Its name is returned. (The same host on two
/// ports got one profile, the first port's.)
pub fn connect_profile(profiles: &mut Vec<Profile>, typed: &str) -> String {
    if typed == "local" || profiles.iter().any(|p| p.name == typed) {
        return typed.to_string();
    }
    let new = Profile::ssh(typed);
    let same = |p: &Profile| matches!((&p.kind, &new.kind), (HostKind::Ssh { target: a, args: x, .. }, HostKind::Ssh { target: b, args: y, .. }) if a == b && x == y);
    if let Some(p) = profiles.iter().find(|p| same(p)) {
        return p.name.clone();
    }
    let name = new.name.clone();
    profiles.push(new);
    name
}

/// The name of an ssh profile: the host, ":port" for `-p N` (or `-pN`),
/// then any other options as typed.
pub fn ssh_name(host: &str, args: &[String]) -> String {
    let mut name = host.to_string();
    let mut rest: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if a == "-p" && i + 1 < args.len() {
            name = format!("{name}:{}", args[i + 1]);
            i += 2;
            continue;
        }
        match a.strip_prefix("-p").filter(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit())) {
            Some(port) => name = format!("{name}:{port}"),
            None => rest.push(a),
        }
        i += 1;
    }
    if !rest.is_empty() {
        name = format!("{name} {}", rest.join(" "));
    }
    name
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Profile {
    pub name: String,
    #[serde(flatten)]
    pub kind: HostKind,
}

impl Profile {
    pub fn local() -> Profile {
        Profile { name: "local".into(), kind: HostKind::Local }
    }

    /// An ssh profile from what is typed in Connect ("user@host -p 2222 …").
    /// Its name tells it apart from the same host on another port or with
    /// other options: "user@host:2222" (it was the host alone, so a second
    /// port got the first one's profile).
    pub fn ssh(target: &str) -> Profile {
        let mut parts = target.split_whitespace().map(String::from);
        let host = parts.next().unwrap_or_default();
        let args: Vec<String> = parts.collect();
        Profile { name: ssh_name(&host, &args), kind: HostKind::Ssh { target: host, args, x11: false, shell: RemoteShell::Posix, plain: false } }
    }

    /// The shell a remote host runs commands with (POSIX for this PC and
    /// a serial port, which have none of their own). 0.10.5's `plain` is
    /// Windows.
    pub fn remote_shell(&self) -> RemoteShell {
        match &self.kind {
            HostKind::Ssh { shell, plain, .. } | HostKind::Custom { shell, plain, .. } => {
                if *plain && shell.is_posix() {
                    RemoteShell::Windows
                } else {
                    *shell
                }
            }
            HostKind::Local | HostKind::Serial { .. } => RemoteShell::Posix,
        }
    }

    /// Keep what its shell was found to be.
    pub fn set_remote_shell(&mut self, to: RemoteShell) {
        if let HostKind::Ssh { shell, plain, .. } | HostKind::Custom { shell, plain, .. } = &mut self.kind {
            *shell = to;
            *plain = false;
        }
    }

    pub fn is_local(&self) -> bool {
        matches!(self.kind, HostKind::Local)
    }

    /// argv for an interactive pane.  With `password` the ssh password comes
    /// from weft's askpass (see `askpass_env`) instead of the terminal.
    pub fn pty_argv(&self, cwd: Option<&str>, password: bool) -> Vec<String> {
        self.pty_argv_with(cwd, password, None)
    }

    /// `pty_argv`, starting this shell there (a name on the host's PATH or a
    /// path; POSIX hosts) instead of the user's login shell.
    pub fn pty_argv_with(&self, cwd: Option<&str>, password: bool, shell: Option<&str>) -> Vec<String> {
        match &self.kind {
            HostKind::Local => local_shell(LocalShell::Auto).0,
            HostKind::Ssh { target, args, x11, .. } => {
                let mut v = vec!["ssh".to_string(), "-tt".to_string()];
                if password {
                    v.extend(["-o".to_string(), "NumberOfPasswordPrompts=1".to_string()]);
                }
                // GUI programs show here (trusted forwarding: with -X many fail).
                if *x11 {
                    v.push("-Y".to_string());
                }
                v.extend(args.iter().cloned());
                v.push(target.clone());
                v.extend(self.shell_command(cwd, shell));
                v
            }
            HostKind::Custom { pty, .. } => {
                let mut v = pty.clone();
                v.extend(self.shell_command(cwd, shell));
                v
            }
            // Built from the host it is reached through (App::start_pty).
            HostKind::Serial { .. } => Vec::new(),
        }
    }

    /// The command a terminal of it starts with, in its shell's language
    /// (none: a plain ssh, its own shell as it is).
    pub(in crate::host) fn shell_command(&self, cwd: Option<&str>, shell: Option<&str>) -> Option<String> {
        match self.remote_shell() {
            RemoteShell::Posix => Some(remote_shell_command_with(cwd, shell)),
            RemoteShell::Windows => Some(windows_shell_command(cwd)),
            RemoteShell::Other => None,
        }
    }

    /// argv for a serial console on a remote host: this host's terminal
    /// command with the bridge instead of a shell (a POSIX host's only:
    /// the bridge is termios; none elsewhere, see App::start_serial).
    pub fn serial_argv(&self, port: &str, baud: u32, password: bool) -> Vec<String> {
        self.serial_argv_with(port, baud, password, None)
    }

    /// `serial_argv`, the bridge run by one of these Pythons.
    pub fn serial_argv_with(&self, port: &str, baud: u32, password: bool, pythons: Option<&[String]>) -> Vec<String> {
        if !self.remote_shell().is_posix() {
            return Vec::new();
        }
        let cmd = match pythons {
            Some(list) => serial_command_of(port, baud, list),
            None => serial_command(port, baud),
        };
        match &self.kind {
            HostKind::Ssh { target, args, .. } => {
                let mut v = vec!["ssh".to_string(), "-tt".to_string()];
                if password {
                    v.extend(["-o".to_string(), "NumberOfPasswordPrompts=1".to_string()]);
                }
                v.extend(args.iter().cloned());
                v.push(target.clone());
                v.push(cmd);
                v
            }
            HostKind::Custom { pty, .. } => {
                let mut v = pty.clone();
                v.push(cmd);
                v
            }
            HostKind::Local | HostKind::Serial { .. } => Vec::new(),
        }
    }

    /// argv for the agent side channel (None: served locally).  Without a
    /// password it never prompts (keys / ssh-agent only); with one, the
    /// password is answered by weft's askpass.
    pub fn agent_argv(&self, password: bool) -> Option<Vec<String>> {
        self.agent_argv_with(password, None)
    }

    /// `agent_argv`, its agent trying these Pythons (none: the process's).
    pub fn agent_argv_with(&self, password: bool, pythons: Option<&[String]>) -> Option<Vec<String>> {
        match &self.kind {
            // A serial console has no file system of its own: served locally.
            HostKind::Local | HostKind::Serial { .. } => None,
            HostKind::Ssh { target, args, .. } => {
                let auth = if password { "NumberOfPasswordPrompts=1" } else { "BatchMode=yes" };
                let mut v: Vec<String> = ["ssh", "-T", "-o", auth, "-o", "ConnectTimeout=10"].iter().map(|s| s.to_string()).collect();
                v.extend(args.iter().cloned());
                // A link gone quiet (a VPN dropped, the PC slept) ends the
                // agent in about 45 s, and what waited on it fails, instead
                // of waiting on TCP for hours. After the profile's own
                // arguments: ssh keeps the first value given, so theirs win.
                v.extend(["-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3"].iter().map(|s| s.to_string()));
                v.push(target.clone());
                v.push(self.agent_command(pythons));
                Some(v)
            }
            HostKind::Custom { agent, .. } => {
                let mut v = agent.clone();
                v.push(self.agent_command(pythons));
                Some(v)
            }
        }
    }

    /// The agent's command, in its shell's language.
    pub(in crate::host) fn agent_command(&self, pythons: Option<&[String]>) -> String {
        let process = PYTHONS.read().unwrap_or_else(|e| e.into_inner()).clone();
        let list = pythons.unwrap_or(&process);
        match self.remote_shell() {
            RemoteShell::Windows => windows_agent_command_of(list),
            _ => agent_command_of(list),
        }
    }

    /// The language its terminals' shell most likely speaks, where the
    /// terminal itself does not say (see `ShellLang::of_local`): a Windows
    /// host's PowerShell, this PC's own (PowerShell on Windows, a POSIX sh
    /// on macOS and Linux), else a POSIX sh.
    pub fn shell_lang(&self) -> ShellLang {
        if self.remote_shell() == RemoteShell::Windows && !self.is_local() {
            ShellLang::PowerShell { remote_windows: true }
        } else if self.is_local() && cfg!(windows) {
            ShellLang::PowerShell { remote_windows: false }
        } else {
            ShellLang::Posix
        }
    }

    /// Shell command that changes directory, quoted for this host's shell.
    pub fn cd_command(&self, path: &str) -> String {
        self.shell_lang().cd(path)
    }

    pub fn quote_path(&self, path: &str) -> String {
        self.shell_lang().quote(path)
    }
}

/// What a terminal's shell takes a cd and a path in. (This PC's terminals
/// were all taken for PowerShell: on macOS and Linux "cd here" typed
/// Set-Location into bash, and a path went in with PowerShell's quotes.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ShellLang {
    #[default]
    Posix,
    /// A Windows host's paths come as /C:/…: made C:/… for it.
    PowerShell { remote_windows: bool },
    Cmd,
    Nu,
}

impl ShellLang {
    /// A local terminal's, by the program it starts (on Windows: Windows
    /// PowerShell, pwsh, cmd, nu; macOS and Linux start sh, whatever shell
    /// it then runs).
    pub fn of_local(program: &str) -> ShellLang {
        let name = Path::new(program).file_stem().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
        match name.as_str() {
            "powershell" | "pwsh" => ShellLang::PowerShell { remote_windows: false },
            "cmd" => ShellLang::Cmd,
            "nu" => ShellLang::Nu,
            _ => ShellLang::Posix,
        }
    }

    /// The shell weft's command started on a POSIX host, or on macOS and
    /// Linux here, by the name it said: nu and pwsh have their own; the
    /// rest (bash, zsh, fish, the sh family) take a POSIX sh's.
    pub fn of_started(name: &str) -> ShellLang {
        match ShellLang::of_local(name) {
            ShellLang::Cmd => ShellLang::Posix,
            lang => lang,
        }
    }

    pub fn cd(self, path: &str) -> String {
        match self {
            ShellLang::PowerShell { remote_windows } => {
                let p = if remote_windows { windows_path(path) } else { path.to_string() };
                format!("Set-Location -LiteralPath '{}'", ps_single(&p))
            }
            // (No " can be in a Windows path.)
            ShellLang::Cmd => format!("cd /d \"{path}\""),
            ShellLang::Nu => format!("cd {}", nu_quote(path)),
            ShellLang::Posix => format!("cd -- {}", sh_quote(path)),
        }
    }

    pub fn quote(self, path: &str) -> String {
        match self {
            ShellLang::PowerShell { remote_windows } => {
                let p = if remote_windows { windows_path(path) } else { path.to_string() };
                if p.contains([' ', '(', ')', '&', ';', '$', '`', '{', '}', '@', ',', '#', '|', '<', '>']) || p.contains(PS_QUOTES) || p.contains(['"', '“', '”', '„']) {
                    format!("'{}'", ps_single(&p))
                } else {
                    p
                }
            }
            // A / unquoted is a switch to cmd's own commands (dir C:/Users).
            ShellLang::Cmd if !path.chars().all(|c| c.is_ascii_alphanumeric() || "\\._-:".contains(c)) => format!("\"{path}\""),
            ShellLang::Nu if !path.chars().all(|c| c.is_ascii_alphanumeric() || "/\\._-+~:".contains(c)) => nu_quote(path),
            ShellLang::Posix if !path.chars().all(|c| c.is_ascii_alphanumeric() || "/._-+~:@%".contains(c)) => sh_quote(path),
            _ => path.to_string(),
        }
    }
}

/// The characters PowerShell takes for a single quote: each is doubled
/// inside one (not ' alone: C:/Bob’s ended the string at ’).
pub(in crate::host) const PS_QUOTES: [char; 5] = ['\'', '‘', '’', '‚', '‛'];

/// `s` for inside PowerShell's single quotes.
pub(in crate::host) fn ps_single(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        out.push(c);
        if PS_QUOTES.contains(&c) {
            out.push(c);
        }
    }
    out
}

/// A string in nu: double quotes, \ and " escaped.
pub(in crate::host) fn nu_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Environment that makes ssh ask weft (`weft --askpass`) instead of a
/// terminal.  The secret only lives in this process environment: it is never
/// written to settings or logs.  `DISPLAY` lets OpenSSH < 8.4 use askpass too.
pub fn askpass_env(secret: &str) -> Vec<(String, String)> {
    let exe = std::env::current_exe().map(|p| askpass_program(&live_exe(p), cfg!(windows)).0).unwrap_or_else(|_| "weft".into());
    vec![
        ("SSH_ASKPASS".into(), exe),
        ("SSH_ASKPASS_REQUIRE".into(), "force".into()),
        ("DISPLAY".into(), std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into())),
    ]
    .into_iter()
    // Not the password itself: a one-time ticket for it (see secret.rs).
    .chain(crate::secret::ticket_env(secret))
    .collect()
}

/// weft as ssh's SSH_ASKPASS, and the folder ssh is to be started in for
/// it to be found there. Windows' OpenSSH cannot start a program whose
/// path has other than ASCII letters ("CreateProcessW failed error:2",
/// weft under C:\Users\<a Korean name>): there it is `.\weft.exe`, ssh
/// started in weft's folder (where a path is ASCII, nothing changes).
pub fn askpass_program(exe: &std::path::Path, windows: bool) -> (String, Option<std::path::PathBuf>) {
    let full = exe.display().to_string();
    match (exe.parent(), exe.file_name().and_then(|n| n.to_str())) {
        (Some(dir), Some(name)) if windows && !full.is_ascii() && name.is_ascii() => (format!(".\\{name}"), Some(dir.to_path_buf())),
        _ => (full, None),
    }
}

/// The folder ssh is to be started in for the askpass in `env` (none:
/// where it would be).
pub fn askpass_dir(env: &[(String, String)]) -> Option<std::path::PathBuf> {
    env.iter().any(|(k, v)| k == "SSH_ASKPASS" && v.starts_with(".\\")).then(|| std::env::current_exe().ok().and_then(|p| askpass_program(&p, cfg!(windows)).1)).flatten()
}

/// weft's program file as it is now: Linux names one replaced while it
/// runs "/usr/bin/weft (deleted)", the new one being at "/usr/bin/weft".
pub fn live_exe(exe: std::path::PathBuf) -> std::path::PathBuf {
    match exe.to_str().and_then(|s| s.strip_suffix(" (deleted)")) {
        Some(s) => s.into(),
        None => exe,
    }
}

/// The askpass in `env` as the file it is (`.\\weft.exe` in its folder),
/// none: no askpass.
fn askpass_file(env: &[(String, String)]) -> Option<std::path::PathBuf> {
    let (_, ask) = env.iter().find(|(k, _)| k == "SSH_ASKPASS")?;
    Some(match askpass_dir(env) {
        Some(dir) => dir.join(ask.trim_start_matches(".\\")),
        None => std::path::PathBuf::from(ask),
    })
}

/// The askpass in `env`, for saying which program ssh was to start.
pub fn askpass_shown(env: &[(String, String)]) -> Option<String> {
    askpass_file(env).map(|p| p.display().to_string())
}

/// What weft's reason says when ssh could not start weft's askpass.
pub const ASKPASS_BROKE: &str = "ssh could not start weft to take the password";

/// ssh's word that it could not start weft's askpass (`program`; none: it
/// was not weft's) as weft's reason: the password was never tried, and the
/// "Permission denied" ssh says after it is not about it. OpenSSH starts
/// every such line with "ssh_askpass: " (Windows' "posix_spawnp: No such
/// file or directory", "exec(...): Permission denied" elsewhere), and says
/// nothing so when it could start it.
pub fn askpass_failed(said: &str, program: Option<&str>) -> Option<String> {
    let program = program?;
    said.trim_start().starts_with("ssh_askpass: ").then(|| format!("weft: {ASKPASS_BROKE} ({said}; the program it was given: {program}), so the password was not tried. Log in with a key meanwhile; the agent's log (logs/agent-*.log) has this too."))
}

/// Whether ssh can start the askpass in `env` (none: nothing to start).
/// Windows lets a running weft's program file be deleted or moved (a
/// launcher clearing old copies, an install): ssh then fails with
/// "CreateProcessW failed error:2" and the password is never asked.
pub fn askpass_ready(env: &[(String, String)]) -> Result<(), String> {
    let Some(path) = askpass_file(env) else { return Ok(()) };
    // A name, not a path (weft's own not to be had): ssh looks for it.
    if !path.is_absolute() {
        return Ok(());
    }
    if path.is_file() {
        Ok(())
    } else {
        Err(format!(
            "weft's program file is no longer there ({}): it was deleted or moved while this weft ran, so ssh cannot ask weft for the password. Start weft again, then log in.",
            path.display()
        ))
    }
}

/// What `weft --askpass PROMPT` answers: host key questions go to the user
/// (never auto-accepted), password/passphrase prompts get the secret.
pub enum AskpassAnswer {
    ConfirmHostKey,
    Secret(String),
    Refuse,
}

pub fn askpass_answer(prompt: &str, secret: Option<String>) -> AskpassAnswer {
    if prompt.contains("(yes/no") {
        return AskpassAnswer::ConfirmHostKey;
    }
    match secret {
        Some(s) if !s.is_empty() => AskpassAnswer::Secret(s),
        _ => AskpassAnswer::Refuse,
    }
}

pub fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The local shell for new panes (settings "local_shell").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LocalShell {
    /// pwsh if installed, else Windows PowerShell.
    #[default]
    Auto,
    Pwsh,
    Powershell,
    Cmd,
    Nu,
}

impl LocalShell {
    pub fn label(self) -> &'static str {
        match self {
            LocalShell::Auto => "auto (pwsh, else Windows PowerShell)",
            LocalShell::Pwsh => "PowerShell 7 (pwsh)",
            LocalShell::Powershell => "Windows PowerShell 5.1",
            LocalShell::Cmd => "cmd",
            LocalShell::Nu => "nushell",
        }
    }
}

/// cmd has no hooks, but its PROMPT can carry escapes ($E): mark the prompt
/// (133 A/B), end the previous command (a bare 133;D: cmd can't report exit
/// codes) and report the directory ($P) as OSC 9;9. Enter starts a command.
pub(in crate::host) fn cmd_prompt() -> String {
    let user = std::env::var("PROMPT").ok().filter(|p| !p.is_empty() && !p.contains("133;")).unwrap_or_else(|| "$P$G".into());
    format!("$E]133;D$E\\$E]9;9;$P$E\\$E]133;A$E\\{user}$E]133;B$E\\")
}

/// argv and extra environment for a local pane's shell.
pub fn local_shell(choice: LocalShell) -> (Vec<String>, Vec<(String, String)>) {
    if !cfg!(windows) {
        return (posix_local_argv(&posix_sh()), Vec::new());
    }
    match choice {
        LocalShell::Cmd => (vec!["cmd.exe".into(), "/k".into(), "chcp 65001 >nul".into()], vec![("PROMPT".into(), cmd_prompt())]),
        LocalShell::Nu if which("nu.exe").is_some() => (
            vec!["nu.exe".into(), "-e".into(), "try { $env.config.shell_integration.osc133 = true; $env.config.shell_integration.osc7 = true } catch { $env.config.shell_integration = true }".into()],
            Vec::new(),
        ),
        LocalShell::Powershell => (powershell_argv("powershell.exe"), Vec::new()),
        _ => (local_shell_argv(), Vec::new()),
    }
}

/// A local terminal on macOS and Linux: the user's shell ($SHELL) with
/// weft's integration, started as on a remote host, by the same command
/// without ssh (it was the bare shell: no prompt marks, exit codes,
/// folder or w* commands).
pub fn posix_local_argv(sh: &str) -> Vec<String> {
    posix_local_argv_with(sh, None)
}

/// `posix_local_argv`, with this shell (settings "unix_shell") instead of
/// the user's login shell.
pub fn posix_local_argv_with(sh: &str, shell: Option<&str>) -> Vec<String> {
    vec![sh.into(), "-c".into(), remote_shell_command_with(None, shell)]
}

/// The local shell: Windows' by `choice`; on macOS and Linux `unix_shell`
/// (a name or path; empty: the login shell).
pub fn local_shell_with(choice: LocalShell, unix_shell: &str) -> (Vec<String>, Vec<(String, String)>) {
    if !cfg!(windows) {
        return (posix_local_argv_with(&posix_sh(), Some(unix_shell)), Vec::new());
    }
    local_shell(choice)
}

pub(in crate::host) fn powershell_argv(exe: &str) -> Vec<String> {
    let utf16: Vec<u8> = PWSH_PS1.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    vec![exe.into(), "-NoLogo".into(), "-NoExit".into(), "-EncodedCommand".into(), encoded]
}

pub(in crate::host) fn local_shell_argv() -> Vec<String> {
    let init = PWSH_PS1;
    let utf16: Vec<u8> = init.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let encoded = base64::engine::general_purpose::STANDARD.encode(utf16);
    let shell = if cfg!(windows) {
        if which("pwsh.exe").is_some() {
            "pwsh.exe"
        } else {
            "powershell.exe"
        }
    } else {
        return vec![std::env::var("SHELL").unwrap_or_else(|_| posix_sh()), "-i".into()];
    };
    vec![shell.into(), "-NoLogo".into(), "-NoExit".into(), "-EncodedCommand".into(), encoded]
}

/// The POSIX sh: the one on PATH (POSIX names no path for it: Termux has
/// none at /bin), /bin/sh where PATH has none.
pub fn posix_sh() -> String {
    which("sh").map(|p| p.display().to_string()).unwrap_or_else(|| "/bin/sh".into())
}

/// Git for Windows' bash, wherever Git is (its bin/ is beside the cmd/ on
/// PATH), or at its usual place.
pub fn git_bash() -> Option<PathBuf> {
    let by_git = which("git.exe").and_then(|g| Some(g.parent()?.parent()?.join("bin").join("bash.exe")));
    by_git.into_iter().chain([PathBuf::from("C:/Program Files/Git/bin/bash.exe")]).find(|p| p.is_file())
}

pub fn which(exe: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|d| d.join(exe)).find(|p| p.is_file()))
}

/// `Host` entries (no wildcards) from ~/.ssh/config.
pub fn ssh_config_hosts() -> Vec<String> {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    let Ok(text) = std::fs::read_to_string(Path::new(&home).join(".ssh").join("config")) else {
        return Vec::new();
    };
    ssh_config_hosts_in(&text)
}

/// The `Host` names of an ssh config's text, as ssh reads them: a name in
/// "double quotes" is the name without them (it was handed to ssh quotes
/// and all, which then matched no Host and resolved no address).
pub fn ssh_config_hosts_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        let mut it = line.splitn(2, |c: char| c.is_whitespace() || c == '=');
        if it.next().map(|k| k.eq_ignore_ascii_case("host")).unwrap_or(false) {
            let rest = it.next().unwrap_or("").trim_start_matches(|c: char| c.is_whitespace() || c == '=');
            let mut words: Vec<String> = Vec::new();
            let mut cur = String::new();
            let mut quoted = false;
            for c in rest.chars() {
                match c {
                    '"' => quoted = !quoted,
                    c if c.is_whitespace() && !quoted => {
                        if !cur.is_empty() {
                            words.push(std::mem::take(&mut cur));
                        }
                    }
                    c => cur.push(c),
                }
            }
            if !cur.is_empty() {
                words.push(cur);
            }
            for h in words {
                if !h.contains(['*', '?', '!']) && !out.contains(&h) {
                    out.push(h);
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Data directory (next to the executable) and logging
// ---------------------------------------------------------------------------
