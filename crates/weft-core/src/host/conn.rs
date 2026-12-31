//! A connection to a host's agent (or this PC's backend on a thread): requests out, answers and events in, its log; weft's data folder.

use super::*;

#[derive(Clone)]
pub struct DataDir {
    pub root: PathBuf,
}

impl DataDir {
    pub fn locate() -> DataDir {
        let root = std::env::var_os("WEFT_DATA_DIR").map(PathBuf::from).unwrap_or_else(|| {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("data")))
                .unwrap_or_else(|| PathBuf::from("data"))
        });
        DataDir::at(root)
    }

    /// This folder as the data folder (tests each have their own: the
    /// environment is one for the whole process).
    pub fn at(root: impl AsRef<Path>) -> DataDir {
        let root = root.as_ref().to_path_buf();
        for sub in ["", "logs", "history"] {
            let _ = std::fs::create_dir_all(root.join(sub));
        }
        DataDir { root }
    }

    pub fn path(&self, rel: &str) -> PathBuf {
        self.root.join(rel)
    }

    pub fn open_log(&self, name: &str) -> Option<File> {
        OpenOptions::new().create(true).append(true).open(self.root.join("logs").join(name)).ok()
    }

    /// weft's own log, one file a day (logs/weft-<date>.log); nothing when
    /// switched off in the records settings.
    pub fn log(&self, line: &str) {
        if !crate::records::app_log_on() {
            return;
        }
        if let Some(mut f) = self.open_log(&format!("weft-{}.log", crate::records::today())) {
            let _ = writeln!(f, "{} {}", timestamp(), line);
        }
    }
}

/// An agent log's file name for a host and day.
pub fn agent_log_name(host: &str, day: &str) -> String {
    format!("agent-{}-{day}.log", safe_name(host))
}

pub fn timestamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    format!("{secs:.3}")
}

pub fn safe_name(s: &str) -> String {
    s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect()
}

pub(in crate::host) fn truncate_for_log(s: &str) -> String {
    if s.len() <= 1500 {
        return s.to_string();
    }
    let mut end = 1500;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…(+{} bytes)", &s[..end], s.len() - end)
}

// ---------------------------------------------------------------------------
// Connections
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum ConnStatus {
    Connecting,
    Ready,
    Failed(String),
}

pub(in crate::host) enum AgentMsg {
    Line(Value),
    Stderr(String),
    Exit,
    /// A request its writer could not send (the pipe closed), and why.
    Unsent(u64, String),
}

pub(in crate::host) enum Backend {
    /// Served by a thread of ours: listing a big folder, a search or a slow
    /// disk never holds up a frame.
    Local { tx: Sender<Value>, rx: Receiver<Value> },
    /// Requests are written by a thread of its own: a big one (a file
    /// saved, a language server's text) over a slow link never holds up a
    /// frame.
    Remote { stdin: Option<Sender<(u64, String)>>, queued: Arc<AtomicUsize>, rx: Receiver<AgentMsg>, child: Child, tree: crate::pty::Tree },
    Dead,
}

pub struct Conn {
    pub profile: Profile,
    pub status: ConnStatus,
    pub info: Value,
    next_id: u64,
    backend: Backend,
    /// logs/agent-<host>-<date>.log, opened for the day it is.
    log_dir: PathBuf,
    log: Option<(String, File)>,
    stderr_tail: String,
    /// The program ssh was given as its askpass (none: no password).
    askpass: Option<String>,
    /// Failures for requests that could not even be sent; delivered by `poll`.
    backend_failures: Vec<Value>,
    /// Requests sent to a remote agent and not answered yet: answered as
    /// failed if it ends first (a save waits for its answer).
    waiting: HashSet<u64>,
    /// The Pythons its agent tries (settings "remote_python"; none: the
    /// process's list, set_pythons).
    pub pythons: Option<Vec<String>>,
}

impl Conn {
    pub fn open(profile: Profile, data: &DataDir, wake: impl Fn() + Send + Clone + 'static, password: Option<String>) -> Conn {
        Self::open_with_pythons(profile, data, wake, password, None)
    }

    /// `open`, its agent trying these Pythons.
    pub fn open_with_pythons(profile: Profile, data: &DataDir, wake: impl Fn() + Send + Clone + 'static, password: Option<String>, pythons: Option<Vec<String>>) -> Conn {
        let mut conn = Conn {
            pythons,
            log_dir: data.path("logs"),
            log: None,
            profile,
            status: ConnStatus::Connecting,
            info: Value::Null,
            next_id: 1,
            backend: Backend::Dead,
            stderr_tail: String::new(),
            askpass: None,
            backend_failures: Vec::new(),
            waiting: HashSet::new(),
        };
        conn.connect(wake, password);
        conn
    }

    /// (Re)start the agent.  `password`: answer ssh's password prompt with
    /// it; `None`: keys / ssh-agent only, never prompt.
    pub fn connect(&mut self, wake: impl Fn() + Send + Clone + 'static, password: Option<String>) {
        self.stderr_tail.clear();
        self.unanswered("agent restarted");
        // A shell weft does not know: the agent cannot start there.
        if self.profile.remote_shell() == RemoteShell::Other {
            self.write_log(&format!("no agent: {UNSUPPORTED_SHELL}"));
            self.status = ConnStatus::Failed(UNSUPPORTED_SHELL.into());
            self.backend = Backend::Dead;
            return;
        }
        let env = password.as_deref().map(askpass_env).unwrap_or_default();
        match self.profile.agent_argv_with(password.is_some(), self.pythons.as_deref()) {
            None => {
                self.status = ConnStatus::Ready;
                self.info = local_hello();
                let (tx, requests) = mpsc::channel::<Value>();
                let (answers, rx) = mpsc::channel::<Value>();
                thread::spawn(move || {
                    // The search going on: its job and what stops it.
                    let searching: Arc<Mutex<(Value, Arc<AtomicBool>)>> = Arc::new(Mutex::new((Value::Null, Arc::new(AtomicBool::new(false)))));
                    // In order, as they were asked; ends when the Conn goes.
                    for req in requests {
                        // Stops that search (not one started since).
                        if req["op"] == "grep_stop" {
                            let now = searching.lock().unwrap_or_else(|p| p.into_inner());
                            if now.0 == req["job"] {
                                now.1.store(true, Ordering::Relaxed);
                            }
                            drop(now);
                            if answers.send(json!({"id": req["id"].clone(), "ok": true})).is_err() {
                                break;
                            }
                            wake();
                            continue;
                        }
                        // git and a search on a thread of their own: a commit
                        // waiting on a hook or a key, a big work tree's status,
                        // a search of a whole home folder held up every other
                        // answer here (Files, opening a file). A search stops
                        // the one before it.
                        if req["op"] == "git" || req["op"] == "grep" {
                            let stop = Arc::new(AtomicBool::new(false));
                            if req["op"] == "grep" {
                                let mut now = searching.lock().unwrap_or_else(|p| p.into_inner());
                                now.1.store(true, Ordering::Relaxed);
                                *now = (req["job"].clone(), stop.clone());
                            }
                            let (answers, wake) = (answers.clone(), wake.clone());
                            thread::spawn(move || {
                                // A search's lines as found, before its answer
                                // (as an agent's: "partial").
                                let (to, woken, id) = (answers.clone(), wake.clone(), req["id"].clone());
                                let found: Mutex<Box<dyn FnMut(Vec<Value>) + Send>> = Mutex::new(Box::new(move |hits| {
                                    let _ = to.send(json!({"id": id, "ok": true, "partial": true, "hits": hits}));
                                    woken();
                                }));
                                let mut res = if req["op"] == "grep" { local_op_found(&req, &stop, &found) } else { local_op_until(&req, &stop) };
                                res["id"] = req["id"].clone();
                                let _ = answers.send(res);
                                wake();
                            });
                            continue;
                        }
                        let mut res = local_op(&req);
                        res["id"] = req["id"].clone();
                        if answers.send(res).is_err() {
                            break;
                        }
                        wake();
                    }
                });
                self.backend = Backend::Local { tx, rx };
                self.write_log("local backend ready");
            }
            Some(argv) => {
                self.status = ConnStatus::Connecting;
                self.askpass = askpass_shown(&env);
                let auth = match &self.askpass {
                    Some(p) => format!("password via askpass {p}"),
                    None => "keys/ssh-agent".into(),
                };
                self.write_log(&format!("spawn agent ({auth}): {}", truncate_for_log(&argv.join(" "))));
                match askpass_ready(&env).and_then(|_| spawn_agent(&argv, &env, wake)) {
                    Ok(b) => self.backend = b,
                    Err(e) => {
                        self.write_log(&format!("spawn failed: {e}"));
                        self.status = ConnStatus::Failed(e);
                        self.backend = Backend::Dead;
                    }
                }
            }
        }
    }

    pub(in crate::host) fn write_log(&mut self, line: &str) {
        if !crate::records::agent_log_on() {
            return;
        }
        let day = crate::records::today();
        if self.log.as_ref().map(|l| l.0 != day).unwrap_or(true) {
            let path = self.log_dir.join(agent_log_name(&self.profile.name, &day));
            self.log = OpenOptions::new().create(true).append(true).open(path).ok().map(|f| (day, f));
        }
        if let Some((_, f)) = self.log.as_mut() {
            let _ = writeln!(f, "{} {}", timestamp(), line);
        }
    }

    /// Send a request; the response arrives later from `poll` with the same id.
    pub fn request(&mut self, op: crate::agent::Op) -> u64 {
        self.request_value(op.to_value())
    }

    /// A request as its JSON (the tests' own, the agent's side tried with
    /// what weft does not send).
    pub(crate) fn request_value(&mut self, mut req: Value) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        req["id"] = json!(id);
        let line = req.to_string();
        self.write_log(&format!("-> {}", truncate_for_log(&line)));
        match &mut self.backend {
            Backend::Local { tx, .. } => {
                if tx.send(req).is_err() {
                    self.backend_failures.push(json!({"id": id, "ok": false, "error": "local backend stopped"}));
                }
            }
            Backend::Remote { stdin: Some(stdin), queued, .. } => {
                queued.fetch_add(line.len(), Ordering::Relaxed);
                self.waiting.insert(id);
                if stdin.send((id, line)).is_err() {
                    self.waiting.remove(&id);
                    self.status = ConnStatus::Failed("agent pipe closed".into());
                    // Whoever asked gets an answer (a save waits for one).
                    self.backend_failures.push(json!({"id": id, "ok": false, "error": "agent offline: its pipe closed"}));
                }
            }
            _ => {
                let err = match &self.status {
                    ConnStatus::Failed(e) => format!("agent offline: {e}"),
                    _ => "agent not connected yet".into(),
                };
                self.backend_failures.push(json!({"id": id, "ok": false, "error": err}));
            }
        }
        id
    }

    /// What has no answer, sent: a held terminal's keys and size. Not in the
    /// log (a password may be typed in one).
    pub fn tell(&mut self, op: crate::agent::Op) {
        if let Backend::Remote { stdin: Some(stdin), queued, .. } = &mut self.backend {
            let line = op.to_value().to_string();
            queued.fetch_add(line.len(), Ordering::Relaxed);
            // (Its pipe gone is seen by what reads the answers.)
            let _ = stdin.send((0, line));
        }
    }

    /// Bytes of requests not yet written to a remote agent (a slow link):
    /// what can wait (a language server's text) waits while it is large.
    pub fn backlog(&self) -> usize {
        match &self.backend {
            Backend::Remote { queued, .. } => queued.load(Ordering::Relaxed),
            _ => 0,
        }
    }

    /// Every request still waiting answered as failed (its agent ended).
    pub(in crate::host) fn unanswered(&mut self, why: &str) {
        let mut ids: Vec<u64> = self.waiting.drain().collect();
        ids.sort_unstable();
        for id in ids {
            self.backend_failures.push(json!({"id": id, "ok": false, "error": format!("agent offline: {why}")}));
        }
    }

    /// Responses that arrived since the last call.
    pub fn poll(&mut self) -> Vec<Value> {
        let mut out: Vec<Value> = std::mem::take(&mut self.backend_failures);
        let mut logs = Vec::new();
        let mut exited = false;
        match &mut self.backend {
            Backend::Local { rx, .. } => {
                // A failure in its log, as an agent's answers all are (the
                // window may say nothing of it: a completion, a stat).
                for v in rx.try_iter() {
                    if v.get("ok") == Some(&Value::Bool(false)) {
                        logs.push(format!("<- {}", truncate_for_log(&v.to_string())));
                    }
                    out.push(v);
                }
            }
            Backend::Remote { rx, .. } => {
                while let Ok(msg) = rx.try_recv() {
                    match msg {
                        AgentMsg::Line(v) => {
                            // (What a held terminal shows is not for the log.)
                            if v["event"] != "term" {
                                logs.push(format!("<- {}", truncate_for_log(&v.to_string())));
                            }
                            if v.get("event").and_then(|e| e.as_str()) == Some("ready") {
                                self.status = ConnStatus::Ready;
                                self.info = v;
                            } else {
                                // (A search's lines as found: its answer is
                                // still to come.)
                                if let Some(id) = v.get("id").and_then(Value::as_u64).filter(|_| v.get("partial") != Some(&Value::Bool(true))) {
                                    self.waiting.remove(&id);
                                }
                                out.push(v);
                            }
                        }
                        AgentMsg::Stderr(s) => {
                            logs.push(format!("stderr: {s}"));
                            // (Only as it logs in: what the host says after is the host's.)
                            let s = if matches!(self.status, ConnStatus::Connecting) { askpass_failed(&s, self.askpass.as_deref()).unwrap_or(s) } else { s };
                            // weft's own word on why (no Python…) stays the
                            // reason over what ssh says after it.
                            if !self.stderr_tail.starts_with("weft: ") || s.starts_with("weft: ") {
                                self.stderr_tail = s;
                            }
                        }
                        AgentMsg::Exit => exited = true,
                        AgentMsg::Unsent(id, e) => {
                            self.waiting.remove(&id);
                            logs.push(format!("not sent ({e}): request {id}"));
                            self.status = ConnStatus::Failed("agent pipe closed".into());
                            out.push(json!({"id": id, "ok": false, "error": "agent offline: its pipe closed"}));
                        }
                    }
                }
            }
            Backend::Dead => {}
        }
        for l in logs {
            self.write_log(&l);
        }
        if exited {
            let reason = if self.stderr_tail.is_empty() { "agent exited".to_string() } else { self.stderr_tail.clone() };
            self.write_log(&format!("agent exited: {reason}"));
            self.status = ConnStatus::Failed(reason.clone());
            self.backend = Backend::Dead;
            self.unanswered(&reason);
            out.append(&mut self.backend_failures);
        }
        out
    }

    pub fn home(&self) -> Option<String> {
        self.info.get("home").and_then(|v| v.as_str()).map(|s| s.replace('\\', "/"))
    }
}

impl Drop for Conn {
    fn drop(&mut self) {
        if let Backend::Remote { child, stdin, tree, .. } = &mut self.backend {
            stdin.take();
            if !tree.kill() {
                let _ = child.kill();
            }
        }
    }
}

/// Ship the agent source through stdin: it is exec'd in memory remotely.
/// ssh may have ended before taking it (keys refused: "Permission denied",
/// no python…): that is no error here, what ssh said is read from its
/// stderr and becomes the reason, so a password is asked for. (A Mac's
/// pipe holds 16 KB, less than the agent: there it failed with only "send
/// agent: Broken pipe".)
pub(in crate::host) fn ship_agent(stdin: &mut impl Write) -> Result<(), String> {
    let header = format!("{}\n", AGENT_PY.len());
    match stdin.write_all(header.as_bytes()).and_then(|_| stdin.write_all(AGENT_PY.as_bytes())).and_then(|_| stdin.flush()) {
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        Err(e) => Err(format!("send agent: {e}")),
        Ok(()) => Ok(()),
    }
}

pub(in crate::host) fn spawn_agent(argv: &[String], env: &[(String, String)], wake: impl Fn() + Send + Clone + 'static) -> Result<Backend, String> {
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]).envs(env.iter().cloned()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = askpass_dir(env) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", argv[0]))?;
    // It and what it starts (ssh, a ProxyCommand), ended together.
    let tree = crate::pty::Tree::of(child.id());
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let stderr = child.stderr.take().ok_or("no stderr")?;
    ship_agent(&mut stdin)?;
    let (tx, rx) = mpsc::channel();
    let tx2 = tx.clone();
    let wake2 = wake.clone();
    // The writer: each request a line, in the order asked; once the pipe
    // has closed, those still waiting are answered as unsent.
    let (wtx, wrx) = mpsc::channel::<(u64, String)>();
    let (tx3, wake3) = (tx.clone(), wake.clone());
    let queued = Arc::new(AtomicUsize::new(0));
    let queued2 = queued.clone();
    thread::spawn(move || {
        let mut stdin = stdin;
        let mut failed: Option<String> = None;
        for (id, line) in wrx {
            let n = line.len();
            if failed.is_none() {
                if let Err(e) = stdin.write_all(line.as_bytes()).and_then(|_| stdin.write_all(b"\n")).and_then(|_| stdin.flush()) {
                    failed = Some(e.to_string());
                }
            }
            queued2.fetch_sub(n, Ordering::Relaxed);
            if let Some(e) = &failed {
                let _ = tx3.send(AgentMsg::Unsent(id, e.clone()));
                wake3();
            }
        }
    });
    // (Its exit said once what it said on stderr is in: `weft: no Python`
    // came after the end of stdout, and "agent exited" was the reason. Not
    // waiting for good: a stderr kept open by another.)
    let (ended, stderr_ended) = mpsc::channel::<()>();
    thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            match serde_json::from_str::<Value>(&line) {
                Ok(v) => {
                    let _ = tx.send(AgentMsg::Line(v));
                    wake();
                }
                Err(_) if !line.trim().is_empty() => {
                    let cut: String = line.chars().take(300).collect();
                    let _ = tx.send(AgentMsg::Stderr(format!("(on stdout, not an answer) {cut}")));
                    wake();
                }
                Err(_) => {}
            }
        }
        let _ = stderr_ended.recv_timeout(std::time::Duration::from_secs(2));
        let _ = tx.send(AgentMsg::Exit);
        wake();
    });
    thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            let Ok(line) = line else { break };
            if !line.trim().is_empty() {
                let _ = tx2.send(AgentMsg::Stderr(line));
                wake2();
            }
        }
        let _ = ended.send(());
    });
    Ok(Backend::Remote { stdin: Some(wtx), queued, rx, child, tree })
}

// ---------------------------------------------------------------------------
// Local backend: the agent protocol served with std::fs
// ---------------------------------------------------------------------------

pub(in crate::host) fn local_hello() -> Value {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    json!({
        "ok": true,
        "home": home.replace('\\', "/"),
        "cwd": std::env::current_dir().map(|p| p.display().to_string().replace('\\', "/")).unwrap_or_default(),
        // The OS's own names (not COMPUTERNAME/USERNAME, Windows' only:
        // Linux showed "localhost").
        "host": sysinfo::System::host_name().unwrap_or_else(|_| "localhost".into()),
        "user": user_name(None).unwrap_or_default(),
        "platform": std::env::consts::OS,
    })
}
