//! What starts a shell or the agent on a host: the shell integrations and the agent as one bundle, the commands that unpack and run them (POSIX sh, Windows' PowerShell), the Pythons tried, the shells weft knows, a serial console's command.

use super::*;

/// Shell integrations (prompt and command marks, current directory), one per
/// shell. They travel to a remote host as one gzipped bundle in memory.
pub const BASH_SH: &str = include_str!("../../../../shell/bash.sh");
pub const ZSH_ZSH: &str = include_str!("../../../../shell/zsh.zsh");
pub const FISH_FISH: &str = include_str!("../../../../shell/fish.fish");
pub const PWSH_PS1: &str = include_str!("../../../../shell/pwsh.ps1");
pub const SH_SH: &str = include_str!("../../../../shell/sh.sh");

/// All integrations in one text: sections start with `#@<name>` lines; the
/// bootstrap cuts out the one it needs with awk. Comment and blank lines are
/// left out (the command line that carries it is limited to about 8 KB).
pub fn integration_bundle() -> String {
    let mut out = String::new();
    for (name, src) in [("boot", SHELL_BOOT), ("bash", BASH_SH), ("zsh", ZSH_ZSH), ("fish", FISH_FISH), ("pwsh", PWSH_PS1), ("sh", SH_SH)] {
        out.push_str(&format!("#@{name}\n{}", strip_comments(src)));
    }
    out
}

/// Without whole-line comments and blank lines (`#!` lines stay), and an
/// indent of four spaces made one (the shells do not care, and the Python
/// in bash.sh keeps its steps: every block there is indented by fours;
/// lines indented otherwise, continuations inside brackets, stay as they
/// are). No section has a here document or here-string whose body is
/// indented.
pub(in crate::host) fn strip_comments(src: &str) -> String {
    src.lines()
        .filter(|l| {
            let t = l.trim_start();
            // Comments go, the #! line stays.
            let comment = t.starts_with('#') && !t.starts_with("#!");
            !t.is_empty() && !comment
        })
        .map(|l| {
            let t = l.trim_start_matches(' ');
            let n = l.len() - t.len();
            if n % 4 == 0 { format!("{}{t}\n", " ".repeat(n / 4)) } else { format!("{l}\n") }
        })
        .collect()
}
pub const AGENT_PY: &str = include_str!("../../../../remote/agent.py");

/// Pane bootstrap (run via `eval` by sh): start the shell with its
/// integration from the bundle in $W. Which shell: the one chosen for the
/// host (its name or path in $WS64, base64; WEFT_SHELL in tests), else the
/// user's login shell ($SHELL). A chosen one that is not there: said
/// (OSC 7777 "shell-missing"), and the login shell.
/// bash `--rcfile <(...)`, fish `-C`, pwsh `-Command`, nushell's own OSC 133
/// switched on, zsh through WEFT_ZSH typed in by weft (see shell/zsh.zsh),
/// the POSIX shells with no hooks (ksh, mksh, dash, ash, sh) through ENV on
/// a descriptor (shell/sh.sh; the two lines after its `exec` are the here
/// document), where /dev/fd/3 can be opened (FreeBSD without fdescfs has
/// /dev/fd/0-2 only: there, the shell as it is, no ENV left behind). Any
/// other shell starts as is, with no integration.
pub(in crate::host) const SHELL_BOOT: &str = r##"WW=; [ -n "$WS64" ] && WW=$(printf %s "$WS64" | $D 2>/dev/null); [ -n "$WEFT_SHELL" ] && WW=$WEFT_SHELL; WP=${WW:-$SHELL}; if [ -n "$WW" ] && ! command -v "$WW" >/dev/null 2>&1; then WP=$SHELL; WU=${WP##*/}; WU=${WU%.exe}; printf '\033]7777;{"t":"shell-missing","wanted":"%s","using":"%s"}\007' "$WW" "${WU:-sh}"; fi; unset WS64 WEFT_SHELL; WS=${WP##*/}; WS=${WS%.exe}; export WEFT=1; case "$WS" in bash|'') WY=bash; [ -n "$WS" ] && WY=$WP; if command -v "$WY" >/dev/null 2>&1; then R=$(sect bash); export R D WEFT_CWD; exec "$WY" -c '[ ${BASH_VERSINFO[0]} -ge 4 ] && exec "$BASH" --rcfile <(printf %s "$R") -i; WEFT_RC3=1 exec "$BASH" --rcfile /dev/fd/3 -i 3<<<"$R"'; fi ;; esac; WS=${WS:-sh}; WP=${WP:-sh}; WEFT_AT=; [ -n "$WEFT_CWD" ] && C=$(printf %s "$WEFT_CWD" | $D 2>/dev/null) && [ -d "$C" ] && cd "$C" && WEFT_AT=$C; unset WEFT_CWD; printf '\033]7777;{"t":"shell","name":"%s","pid":%s}\007' "$WS" "$$"; case "$WS" in zsh) WEFT_ZSH=$(sect zsh); export WEFT_ZSH; printf '\033]7777;{"t":"inject","shell":"zsh"}\007'; exec "$WP" -l -i ;; fish) WEFT_FISH=$(sect fish); export WEFT_FISH; exec "$WP" -l -C 'eval $WEFT_FISH' ;; nu) exec "$WP" -l -e 'try { $env.config.shell_integration.osc133 = true; $env.config.shell_integration.osc7 = true } catch { $env.config.shell_integration = true }' ;; pwsh|powershell) WEFT_PS=$(sect pwsh); export WEFT_PS; exec "$WP" -NoLogo -NoExit -Command '. ([ScriptBlock]::Create($env:WEFT_PS))' ;; ksh|ksh93|mksh|dash|ash|sh) if (exec 3</dev/null; [ -r /dev/fd/3 ]) 2>/dev/null; then R=$(sect sh); WEFT_SH=$WS; ENV=/dev/fd/3; export WEFT_SH WEFT_AT ENV; exec "$WP" -i 3<<WEFT_EOF
$R
WEFT_EOF
fi ;; esac; exec "$WP" -i"##;

/// On the command line: find a base64 decoder and gunzip among POSIX tools (or
/// python), unpack the bundle in $W and run its `boot` section. Nothing
/// unpacked (none of the tools there): said, and the user's shell as it is
/// (it ended at once with code 0, and the terminal closed without a word).
pub(in crate::host) const SHELL_UNPACK: &str = r##"printf '\033]7777;{"t":"sh"}\007'; t() { printf QQ== | $D >/dev/null 2>&1; }; D="base64 -d"; t || D="base64 -D"; t || D="openssl base64 -d -A"; t || D="python3 -m base64 -d"; z() { gzip -dc 2>/dev/null || python3 -c "import sys,gzip;sys.stdout.buffer.write(gzip.decompress(sys.stdin.buffer.read()))"; }; WB=$(printf %s "$W" | $D 2>/dev/null | z 2>/dev/null); sect() { printf %s "$WB" | awk -v s="#@$1" '$0==s{f=1;next} /^#@/{f=0} f'; }; BT=$(sect boot 2>/dev/null); if [ -z "$BT" ]; then echo "weft: cannot unpack its shell integration here: a plain shell"; exec "${SHELL:-sh}" -i; fi; eval "$BT""##;

/// Windows ConPTY truncates command lines around 8 KB, so the rc travels gzipped.
pub(in crate::host) fn gz_b64(s: &str) -> String {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::best());
    e.write_all(s.as_bytes()).expect("gzip to memory");
    base64::engine::general_purpose::STANDARD.encode(e.finish().expect("gzip to memory"))
}

/// The Pythons tried on a remote host, in order, until one is 3.6 or newer
/// (settings "remote_python", "Python on remote hosts…"): names on its PATH
/// or paths, `*` allowed. Distributions put it in different places (a
/// minimal RHEL / Rocky 8 has only /usr/libexec/platform-python).
pub const DEFAULT_PYTHONS: &[&str] = &["python3", "python", "py", "/usr/libexec/platform-python", "/usr/local/bin/python3", "/opt/homebrew/bin/python3"];

pub(in crate::host) static PYTHONS: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());

/// The list the agent and the serial bridge try (empty: DEFAULT_PYTHONS).
pub fn set_pythons(list: &[String]) {
    *PYTHONS.write().unwrap_or_else(|e| e.into_inner()) = list.to_vec();
}

pub(in crate::host) fn pythons_b64() -> String {
    pythons_b64_of(&PYTHONS.read().unwrap_or_else(|e| e.into_inner()))
}

/// A list as the agent's and the bridge's commands carry it.
pub fn pythons_b64_of(list: &[String]) -> String {
    if list.is_empty() {
        b64(&DEFAULT_PYTHONS.join("\n"))
    } else {
        b64(&list.join("\n"))
    }
}

/// What the panels say for a host whose shell is none weft knows.
pub const UNSUPPORTED_SHELL: &str = "none of the shells weft supports started on this host (a POSIX sh; Windows' cmd or PowerShell): the terminal is a plain ssh, without weft's shell integration, and the Files panel, editor and search do not run there. Shells... (command palette) lists what weft supports";

/// The shell a remote host runs commands with (ssh's command, or what a
/// custom transport is given). weft's terminal integration and agent
/// start with a command in its language; which one it is, is found by
/// trying (App::shell_failed) and kept with the profile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RemoteShell {
    /// sh, bash, zsh, fish, ksh…: what weft's commands are written in.
    #[default]
    Posix,
    /// Windows' cmd or PowerShell (Windows' OpenSSH): weft starts
    /// PowerShell there, with its integration, and the agent through it.
    Windows,
    /// Neither: the terminal is a plain ssh, without weft's integration,
    /// and there is no agent (UNSUPPORTED_SHELL).
    Other,
}

impl RemoteShell {
    pub fn is_posix(&self) -> bool {
        *self == RemoteShell::Posix
    }
}

/// PowerShell's -EncodedCommand: the script as UTF-16LE, in base64.
pub(in crate::host) fn ps_encoded(script: &str) -> String {
    let utf16: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16)
}

/// A folder as weft keeps it ("/C:/Users/me", or msys's "/c/Users/me") as
/// Windows writes it ("C:/Users/me").
pub fn windows_path(p: &str) -> String {
    let b = p.as_bytes();
    if b.len() >= 3 && b[0] == b'/' && b[1].is_ascii_alphabetic() && b[2] == b':' {
        return p[1..].to_string();
    }
    if b.len() >= 2 && b[0] == b'/' && b[1].is_ascii_alphabetic() && (b.len() == 2 || b[2] == b'/') {
        return format!("{}:{}", &p[1..2], if b.len() == 2 { "/" } else { &p[2..] });
    }
    p.to_string()
}

/// A Windows host's terminal: PowerShell (from cmd or PowerShell alike),
/// saying it has started (as weft's sh one does), in `cwd`, with weft's
/// integration (shell/pwsh.ps1: prompt marks, the folder).
pub fn windows_shell_command(cwd: Option<&str>) -> String {
    let mut s = String::from("[Console]::Write([char]27 + ']7777;{\"t\":\"shell\",\"name\":\"powershell\",\"pid\":' + $PID + '}' + [char]7)\n");
    if let Some(c) = cwd {
        s.push_str(&format!("Set-Location -LiteralPath '{}' -ErrorAction SilentlyContinue\n", ps_single(&windows_path(c))));
    }
    s.push_str(PWSH_PS1);
    format!("powershell -NoLogo -NoExit -EncodedCommand {}", ps_encoded(&s))
}

/// PowerShell: the first of the list (PY64) that runs as Python 3.6+, as
/// FIND_PY does in sh; none: what was tried and what to do. Then the agent
/// as on any host: its source on stdin, run in memory.
pub(in crate::host) const WIN_AGENT_PS: &str = r#"$ErrorActionPreference = 'SilentlyContinue'
$list = @([Text.Encoding]::UTF8.GetString([Convert]::FromBase64String('PY64')) -split "`n" | ForEach-Object { $_.Trim() } | Where-Object { $_ })
$py = $null
foreach ($e in $list) {
    $cands = if ($e -match '[*?]') { @(Resolve-Path -Path $e | ForEach-Object { $_.Path }) } else { @($e) }
    foreach ($c in $cands) {
        try {
            & $c -c 'import sys; sys.exit(sys.version_info < (3, 6))' *> $null
            if ($LASTEXITCODE -eq 0) { $py = $c; break }
        } catch { }
    }
    if ($py) { break }
}
if (-not $py) {
    [Console]::Error.WriteLine('weft: no Python 3.6 or newer found on this host: the Files panel, editor, search and serial consoles need one. Check Python is installed there (where python), or add its name or path in Python on remote hosts (command palette). Tried: ' + ($list -join ' '))
    exit 127
}
& $py -u -c 'import sys;exec(sys.stdin.buffer.read(int(sys.stdin.buffer.readline())))'
exit $LASTEXITCODE
"#;

/// A Windows host's agent: WIN_AGENT_PS with the list of Pythons.
pub fn windows_agent_command() -> String {
    windows_agent_command_of(&PYTHONS.read().unwrap_or_else(|e| e.into_inner()))
}

pub fn windows_agent_command_of(list: &[String]) -> String {
    format!("powershell -NoLogo -NoProfile -NonInteractive -EncodedCommand {}", ps_encoded(&WIN_AGENT_PS.replace("PY64", &pythons_b64_of(list))))
}

/// What a remote host says when none of the list is Python 3.6+.
pub const NO_PYTHON: &str = "weft: no Python 3.6 or newer found on this host";

/// sh: $P becomes the first of the list in $PY64 (base64, a line each; a
/// `*` matches) that runs as Python 3.6+; none: it says what was tried and
/// what to do, and ends. macOS' /usr/bin/python3 is not run where the
/// Command Line Tools are not installed (wpy): it is no Python there, only
/// asks to install them, in a window on that Mac.
pub(in crate::host) const FIND_PY: &str = r#"PL=$(printf %s "$PY64" | base64 -d 2>/dev/null || printf %s "$PY64" | base64 -D 2>/dev/null || printf %s "$PY64" | openssl base64 -d -A 2>/dev/null); wpy() { [ "$(command -v "$1" 2>/dev/null)" != /usr/bin/python3 ] || [ "$(uname 2>/dev/null)" != Darwin ] || xcode-select -p >/dev/null 2>&1; }; P=$(printf '%s\n' "$PL" | while IFS= read -r e; do IFS='|'; set +f; for c in $e; do if wpy "$c" && "$c" -c 'import sys; sys.exit(sys.version_info < (3, 6))' >/dev/null 2>&1; then printf %s "$c"; exit 0; fi; done; done); set -f; if [ -z "$P" ]; then T=; for e in $PL; do T="$T $e"; done; M=; wpy python3 || M=" On macOS python3 comes with the Command Line Tools (xcode-select --install there), or install Python (python.org, Homebrew)."; echo "weft: no Python 3.6 or newer found on this host: the Files panel, editor, search and serial consoles need one. Check python3 is installed there (command -v python3), or add its name or path in Python on remote hosts (command palette).$M Tried:$T" >&2; exit 127; fi"#;

/// Agent bootstrap: find Python (FIND_PY), read `<len>\n<source>` from stdin
/// and exec it in memory.
/// With no locale (a command run by ssh often has none) the agent gets a
/// UTF-8 one the host has: Python 3.6 there took every name and argument
/// for ASCII (a folder named in Korean could not be opened, a search for
/// é failed). A locale the user set is kept.
pub(in crate::host) const AGENT_BOOT: &str = r#"case ${LC_ALL:-${LC_CTYPE:-$LANG}} in ''|C|POSIX) for l in C.UTF-8 C.utf8 en_US.UTF-8 en_US.utf8; do if locale -a 2>/dev/null | grep -qx $l; then LC_ALL=$l; export LC_ALL; break; fi; done;; esac; exec "$P" -u -c "import sys;exec(sys.stdin.buffer.read(int(sys.stdin.buffer.readline())))""#;

pub fn b64(s: &str) -> String {
    b64_bytes(s.as_bytes())
}

pub fn b64_bytes(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Wrap a POSIX script so the command string contains no `"` or `\`: it
/// survives any login shell (sh/bash/zsh/fish) and any Windows argv parser
/// (MSVCRT ssh.exe, msys/cygwin ssh and bash), which re-quote differently.
/// What a terminal does where weft's command cannot even be decoded: says
/// so and is the user's shell as it is. (No quote or backslash in it: see
/// posix_wrap.)
/// How a host with none of the decoders starts weft's command: it ran
/// there (a POSIX sh), it could not unpack (the app does not try another
/// shell for it).
pub const NO_DECODER_SAID: &str = "weft: no base64, openssl or python3 here";

/// A Windows shell said it does not know `exec` (weft's POSIX command was
/// run by cmd or PowerShell): the name in quotes, which quotes depending on
/// the language ('exec' in English and Korean, "exec" in German, „exec“ in
/// Czech). weft's own command has it after a space (`exec sh -c`).
pub fn says_exec_unknown(text: &str) -> bool {
    const QUOTES: &[char] = &['\'', '"', '„', '“', '”', '‘', '’', '‚', '«', '»', '「', '」'];
    // (One space between the quote and the name is skipped: French puts a
    // no-break one inside « ».)
    let quote = |mut cs: std::iter::Peekable<Box<dyn Iterator<Item = char> + '_>>| {
        if cs.peek().is_some_and(|c| matches!(c, ' ' | '\u{a0}' | '\u{202f}')) {
            cs.next();
        }
        cs.next().is_some_and(|c| QUOTES.contains(&c))
    };
    text.match_indices("exec").any(|(i, _)| {
        let before: Box<dyn Iterator<Item = char>> = Box::new(text[..i].chars().rev());
        let after: Box<dyn Iterator<Item = char>> = Box::new(text[i + 4..].chars());
        quote(before.peekable()) && quote(after.peekable())
    })
}
pub(in crate::host) const PLAIN_SHELL: &str = "echo weft: no base64, openssl or python3 h$()ere: a plain shell, without its integration; IFS=; exec ${SHELL:-sh} -i";
/// And the agent, or the serial bridge: says so and ends.
pub(in crate::host) const NO_DECODER: &str = "echo weft: no base64, openssl or python3 h$()ere: the Files panel, editor and search do not run >&2; exit 127";
pub(in crate::host) const NO_DECODER_SERIAL: &str = "echo weft: no base64, openssl or python3 h$()ere: no serial console >&2; exit 127";

pub(in crate::host) fn posix_wrap(vars: &[(&str, String)], script: &str, fail: &str) -> String {
    let mut s = String::from("exec sh -c '");
    for (k, v) in vars {
        s.push_str(&format!("{k}={v}; "));
    }
    let b = b64(script);
    s.push_str(&format!(
        "B={b}; set -f; d() {{ printf %s $B | $* 2>/dev/null; }}; S=$(d base64 -d) || S=$(d base64 -D) || S=$(d openssl base64 -d -A) || S=$(d python3 -m base64 -d) || {{ {fail}; }}; eval $S'"
    ));
    s
}

pub fn remote_shell_command(cwd: Option<&str>) -> String {
    remote_shell_command_with(cwd, None)
}

/// `remote_shell_command`, starting this shell (a name on the host's PATH,
/// or a path) instead of the user's login shell.
pub fn remote_shell_command_with(cwd: Option<&str>, shell: Option<&str>) -> String {
    let shell = shell.map(str::trim).filter(|s| !s.is_empty());
    posix_wrap(
        &[("W", gz_b64(&integration_bundle())), ("WEFT_CWD", cwd.map(b64).unwrap_or_default()), ("WS64", shell.map(b64).unwrap_or_default())],
        SHELL_UNPACK,
        PLAIN_SHELL,
    )
}

/// How far weft's integration goes in a shell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShellSupport {
    /// Prompts, commands, their output and exit codes, the folder: exact.
    Full,
    /// Some of it; `ShellInfo::missing` says what is not there.
    Partial,
    /// None: a terminal as any other.
    None,
}

/// A shell weft knows, and what it has there.
pub struct ShellInfo {
    /// The names it goes by (the file name of the shell's program).
    pub names: &'static [&'static str],
    pub title: &'static str,
    pub support: ShellSupport,
    /// What is not there (empty with full support).
    pub missing: &'static [&'static str],
    /// It can be the local shell on Windows / on macOS and Linux.
    pub local_windows: bool,
    pub local_unix: bool,
    /// It can be a remote host's shell.
    pub remote: bool,
}

pub(in crate::host) const NO_CODES: &str = "exit codes (the shell does not tell them)";
pub(in crate::host) const NO_TEXT: &str = "the text of a command you type (none kept in history, no rerun of it; weft's own runs keep theirs)";
/// FreeBSD's sh, and NetBSD's without promptcmds, run no command in a
/// prompt: the integration leaves the prompt as it was there.
pub(in crate::host) const NO_BSD_SH: &str = "all of it on FreeBSD's sh and NetBSD's without promptcmds (no command runs in their prompt)";
pub(in crate::host) const NO_HELPERS: &str = "the w* helper commands (wopen, wls, ...; bash only)";
/// What no integration at all leaves out.
pub const NOT_INTEGRATED: &[&str] = &["command blocks (where a command and its output start and end)", "exit codes", "command history", "the folder, unless weft's command started the shell and the host has Python for weft's agent (not a plain ssh)", NO_HELPERS];

/// The shells weft has an integration for. Any other: `ShellSupport::None`.
pub const SHELLS: &[ShellInfo] = &[
    ShellInfo { names: &["bash"], title: "bash", support: ShellSupport::Full, missing: &[], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["zsh"], title: "zsh", support: ShellSupport::Full, missing: &[NO_HELPERS], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["fish"], title: "fish", support: ShellSupport::Full, missing: &[NO_HELPERS], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["pwsh", "powershell"], title: "PowerShell (pwsh 7, Windows PowerShell 5.1)", support: ShellSupport::Full, missing: &[NO_HELPERS], local_windows: true, local_unix: true, remote: true },
    ShellInfo { names: &["nu"], title: "nushell", support: ShellSupport::Full, missing: &[NO_HELPERS], local_windows: true, local_unix: true, remote: true },
    ShellInfo { names: &["cmd"], title: "cmd", support: ShellSupport::Partial, missing: &[NO_CODES, NO_HELPERS], local_windows: true, local_unix: false, remote: false },
    ShellInfo { names: &["ksh", "ksh93"], title: "ksh", support: ShellSupport::Partial, missing: &[NO_TEXT, NO_HELPERS], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["mksh"], title: "mksh", support: ShellSupport::Partial, missing: &[NO_TEXT, NO_HELPERS], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["dash"], title: "dash", support: ShellSupport::Partial, missing: &[NO_TEXT, NO_HELPERS], local_windows: false, local_unix: true, remote: true },
    ShellInfo { names: &["ash", "sh"], title: "ash, sh (busybox, a plain POSIX sh)", support: ShellSupport::Partial, missing: &[NO_TEXT, NO_HELPERS, NO_BSD_SH], local_windows: false, local_unix: true, remote: true },
];

/// What weft has in the shell of this name (its program's file name, or a
/// path to it); none it knows: no support.
pub fn shell_info(name: &str) -> Option<&'static ShellInfo> {
    let name = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let name = name.strip_suffix(".exe").unwrap_or(name).to_ascii_lowercase();
    SHELLS.iter().find(|s| s.names.contains(&name.as_str()))
}

pub fn agent_command() -> String {
    posix_wrap(&[("PY64", pythons_b64())], &format!("{FIND_PY}; {AGENT_BOOT}"), NO_DECODER)
}

/// `agent_command` with these Pythons.
pub fn agent_command_of(list: &[String]) -> String {
    posix_wrap(&[("PY64", pythons_b64_of(list))], &format!("{FIND_PY}; {AGENT_BOOT}"), NO_DECODER)
}

pub const SERIAL_PY: &str = include_str!("../../../../remote/serial.py");

/// Speeds offered for serial consoles.
/// (Any other can be typed: 74880 for an ESP8266's boot, say.)
pub const BAUDS: &[u32] = &[9600, 19200, 38400, 57600, 74880, 115200, 230400, 250000, 460800, 500000, 921600, 1000000, 1500000, 2000000, 3000000];

/// What the bridge prints once the port is open (serial logs keep what
/// was typed only from then on: not an answer or a sudo password before).
pub const SERIAL_READY: &str = "connected to ";

/// The remote command for a serial console: the bridge, sent in the command
/// itself (base64) so nothing is written on the host. When the port may not
/// be opened and sudo is asked for, the bridge ends with 77 and runs again
/// under sudo (its password prompt in the terminal).
pub fn serial_command(port: &str, baud: u32) -> String {
    serial_command_of(port, baud, &PYTHONS.read().unwrap_or_else(|e| e.into_inner()).clone())
}

/// `serial_command` with these Pythons.
pub fn serial_command_of(port: &str, baud: u32, list: &[String]) -> String {
    // Gzipped: the bridge with sudo and its holders grew past what a
    // Windows console takes on a command line (about 8 KB).
    // sudo runs the Python by its path: a name found on the user's PATH
    // (pyenv, conda, ~/.local/bin) is not on sudo's secure_path.
    // In sh whatever the login shell (fish's and tcsh's own words broke
    // it): the script base64 as the agent's, the bridge beside it.
    let src = gz_b64(SERIAL_PY);
    let port = sh_quote(port);
    let script = format!(
        "{FIND_PY}; S=\"import base64,zlib;exec(zlib.decompress(base64.b64decode('$SRC'),47))\"; \"$P\" -c \"$S\" {port} {baud}; s=$?; \
         [ $s = 77 ] && exec sudo -p '[sudo] password for %u: ' \"$(command -v \"$P\")\" -c \"$S\" {port} {baud}; exit $s"
    );
    posix_wrap(&[("PY64", pythons_b64_of(list)), ("SRC", src)], &script, NO_DECODER_SERIAL)
}
