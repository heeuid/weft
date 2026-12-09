//! The agent's operations done here, for this PC: files, folders, trash, git, processes, walking, a tree, grep.

use super::*;

/// A user's name as the system has it (the password database, NIS, LDAP,
/// whatever it uses): the one with this id, or this process's.
#[cfg(unix)]
pub fn user_name(uid: Option<u32>) -> Option<String> {
    // SAFETY: getpwuid_r fills our buffer; the name is copied out of it.
    unsafe {
        let uid = uid.unwrap_or_else(|| libc::geteuid());
        let mut pw: libc::passwd = std::mem::zeroed();
        let mut buf = vec![0u8; 16384];
        let mut out: *mut libc::passwd = std::ptr::null_mut();
        let rc = libc::getpwuid_r(uid, &mut pw, buf.as_mut_ptr().cast(), buf.len(), &mut out);
        if rc != 0 || out.is_null() || pw.pw_name.is_null() {
            return None;
        }
        Some(std::ffi::CStr::from_ptr(pw.pw_name).to_string_lossy().into_owned())
    }
}

#[cfg(not(unix))]
pub fn user_name(_uid: Option<u32>) -> Option<String> {
    std::env::var("USERNAME").ok()
}

/// The user's downloads folder as the system has it: Windows' known folder
/// (wherever it was moved), the XDG user dir on Linux and the BSDs (named
/// in the desktop's language: ~/다운로드), ~/Downloads otherwise (macOS).
pub fn downloads_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Com::CoTaskMemFree;
        use windows_sys::Win32::UI::Shell::{FOLDERID_Downloads, SHGetKnownFolderPath};
        // SAFETY: the path is a NUL-ended wide string we free once read.
        unsafe {
            let mut p: windows_sys::core::PWSTR = std::ptr::null_mut();
            let ok = SHGetKnownFolderPath(&FOLDERID_Downloads, 0, std::ptr::null_mut(), &mut p) == 0 && !p.is_null();
            let path = ok.then(|| {
                let len = (0..).take_while(|&i| *p.add(i) != 0).count();
                std::path::PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, len)))
            });
            CoTaskMemFree(p as _);
            path
        }
    }
    #[cfg(not(windows))]
    {
        let home = std::env::var("HOME").ok()?;
        let xdg = std::env::var("XDG_DOWNLOAD_DIR").ok().or_else(|| {
            let config = std::env::var("XDG_CONFIG_HOME").unwrap_or_else(|_| format!("{home}/.config"));
            user_dir(&std::fs::read_to_string(format!("{config}/user-dirs.dirs")).ok()?, "XDG_DOWNLOAD_DIR", &home)
        });
        Some(xdg.unwrap_or_else(|| format!("{home}/Downloads")).into())
    }
}

/// One entry of user-dirs.dirs (`XDG_DOWNLOAD_DIR="$HOME/다운로드"`), its
/// $HOME put in.
#[cfg_attr(windows, allow(dead_code))]
pub(in crate::host) fn user_dir(file: &str, key: &str, home: &str) -> Option<String> {
    let line = file.lines().map(str::trim).find(|l| l.strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('=')))?;
    let v = line.split_once('=')?.1.trim().trim_matches('"');
    let v = v.replace("$HOME", home);
    (!v.is_empty() && v.trim_end_matches('/') != home.trim_end_matches('/')).then_some(v)
}

/// Whether two paths are one file (not a link to it): asked of the file
/// system, whatever its rules for names are.
pub(in crate::host) fn same_file(a: &Path, b: &Path) -> bool {
    let (Ok(ma), Ok(mb)) = (std::fs::symlink_metadata(a), std::fs::symlink_metadata(b)) else { return false };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        ma.dev() == mb.dev() && ma.ino() == mb.ino()
    }
    #[cfg(not(unix))]
    {
        !ma.file_type().is_symlink() && !mb.file_type().is_symlink() && matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
    }
}

/// A file's type and permissions as ls shows them (drwxr-xr-x); on
/// Windows only its type and whether it may be written.
pub fn file_mode(md: &std::fs::Metadata) -> String {
    let t = md.file_type();
    let kind = if t.is_symlink() { 'l' } else if t.is_dir() { 'd' } else { '-' };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = md.permissions().mode();
        let bit = |b: u32, c: char| if m & b != 0 { c } else { '-' };
        let mut s = String::from(kind);
        for (r, w, x) in [(0o400, 0o200, 0o100), (0o040, 0o020, 0o010), (0o004, 0o002, 0o001)] {
            s.push(bit(r, 'r'));
            s.push(bit(w, 'w'));
            s.push(bit(x, 'x'));
        }
        s
    }
    #[cfg(not(unix))]
    {
        format!("{kind}r{}", if md.permissions().readonly() { '-' } else { 'w' })
    }
}

/// What a git command may print for weft (a diff of a big file): more is
/// cut, and said so.
pub(in crate::host) const GIT_MAX: usize = 4 * 1024 * 1024;

/// What a pipe's reader keeps: its first bytes (then it stops reading) or
/// its last ones.
enum Keep {
    Head(usize),
    Tail(usize),
}

/// A pipe read on a thread of its own into what is returned, as it comes
/// (read so far, whenever it is looked at); the receiver hears when it
/// ended or what was kept is full.
fn read_pipe(mut r: impl std::io::Read + Send + 'static, keep: Keep) -> (std::sync::Arc<std::sync::Mutex<Vec<u8>>>, std::sync::mpsc::Receiver<()>) {
    let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let (tx, rx) = std::sync::mpsc::channel();
    let into = buf.clone();
    thread::spawn(move || {
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let n = match r.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let Ok(mut v) = into.lock() else { break };
            v.extend_from_slice(&chunk[..n]);
            match keep {
                Keep::Head(max) if v.len() >= max => break,
                Keep::Tail(max) if v.len() > max => {
                    let extra = v.len() - max;
                    v.drain(..extra);
                }
                _ => {}
            }
        }
        let _ = tx.send(());
    });
    (buf, rx)
}

/// Asked to end (`kill_tree`) and not ended in two seconds (a hook that
/// ignores SIGTERM, holding git's pipes): made to. (Not after it was
/// waited for: `done`.)
fn force_later(pid: u32, done: std::sync::Arc<std::sync::atomic::AtomicBool>) {
    let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
    while std::time::Instant::now() < end {
        if done.load(std::sync::atomic::Ordering::SeqCst) {
            return;
        }
        thread::sleep(std::time::Duration::from_millis(50));
    }
    if !done.load(std::sync::atomic::Ordering::SeqCst) {
        crate::pty::kill_tree_now(pid);
    }
}

/// git in a folder, its arguments as weft gives them (no shell), with what
/// it prints and its exit code (the agent's `git` on this PC).
pub(in crate::host) fn local_git(req: &Value) -> Result<Value, String> {
    let dir = req.get("dir").and_then(|v| v.as_str()).unwrap_or(".");
    let args: Vec<String> = req.get("args").and_then(|v| v.as_array()).map(|a| a.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect()).unwrap_or_default();
    let input = req.get("input").and_then(|v| v.as_str());
    let mut cmd = Command::new("git");
    // Paths as they are ([1] is no pattern, :x no magic), never a prompt,
    // its words in English (weft reads none of them but "not a git
    // repository").
    cmd.arg("-C").arg(dir).args(&args).env("GIT_TERMINAL_PROMPT", "0").env("GIT_EDITOR", "true").env("GIT_LITERAL_PATHSPECS", "1").env("GIT_OPTIONAL_LOCKS", "0").env("LC_ALL", "C");
    cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    // A group of its own: its time limit ends it and what it started (a
    // hook, gpg) with it.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child = cmd.spawn().map_err(|e| if e.kind() == std::io::ErrorKind::NotFound { "git is not installed here".to_string() } else { e.to_string() })?;
    if let Some(text) = input {
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let text = text.to_string();
        // On a thread: a big input and a big output would wait on each other.
        thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
    }
    // Two minutes at most (a hook or a signing key waiting for what never
    // comes), as the agent's.
    let pid = child.id();
    let done = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let killed = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    {
        let (done, killed) = (done.clone(), killed.clone());
        thread::spawn(move || {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(120);
            while !done.load(std::sync::atomic::Ordering::SeqCst) {
                if std::time::Instant::now() > end {
                    killed.store(true, std::sync::atomic::Ordering::SeqCst);
                    crate::pty::kill_tree(pid);
                    force_later(pid, done);
                    return;
                }
                thread::sleep(std::time::Duration::from_millis(200));
            }
        });
    }
    // What it prints read on threads, up to the most shown (a diff of a
    // 1 GB file never held in memory whole; then it is ended). Once git
    // has ended, read a moment more at most: what it started may hold its
    // pipes for ever (a hook's job in a session of its own, a daemon).
    let (text, out_end) = read_pipe(child.stdout.take().ok_or("no stdout")?, Keep::Head(GIT_MAX + 1));
    let (errs, err_end) = read_pipe(child.stderr.take().ok_or("no stderr")?, Keep::Tail(64 * 1024));
    let ended = |child: &mut std::process::Child| matches!(child.try_wait(), Ok(Some(_)));
    loop {
        match out_end.recv_timeout(std::time::Duration::from_millis(200)) {
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !ended(&mut child) => continue,
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                let _ = out_end.recv_timeout(std::time::Duration::from_secs(2));
            }
            _ => {}
        }
        break;
    }
    let cut = text.lock().map_or(0, |t| t.len()) > GIT_MAX;
    if cut {
        crate::pty::kill_tree(pid);
        let done = done.clone();
        thread::spawn(move || force_later(pid, done));
    }
    let status = child.wait().map_err(|e| e.to_string());
    // Ended: no more stopping it (what it left running is not git; it was
    // reported stopped after a checkout that went well), its stderr read a
    // moment more at most.
    let stopped = killed.load(std::sync::atomic::Ordering::SeqCst);
    done.store(true, std::sync::atomic::Ordering::SeqCst);
    let _ = err_end.recv_timeout(std::time::Duration::from_secs(2));
    let status = status?;
    let mut text = text.lock().map(|t| t.clone()).unwrap_or_default();
    let stderr = errs.lock().map(|t| t.clone()).unwrap_or_default();
    if stopped {
        return Ok(json!({"code": -1, "out": "", "err": "stopped after 2 minutes: it waited for something (a hook, a signing key's passphrase): run it in a terminal", "cut": false}));
    }
    text.truncate(GIT_MAX);
    let text = String::from_utf8_lossy(&text).into_owned();
    let err = String::from_utf8_lossy(&stderr);
    let err: String = err.chars().rev().take(4000).collect::<Vec<_>>().into_iter().rev().collect();
    // (Ended for being long: what it printed is the answer.)
    let code = if cut { 0 } else { status.code().unwrap_or(-1) };
    Ok(json!({"code": code, "out": text, "err": err, "cut": cut}))
}

pub fn mtime_of(md: &std::fs::Metadata) -> f64 {
    md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0)
}

/// Whether a directory entry stays out of listings. Dot names and, on Windows,
/// the hidden attribute show only with `show_hidden`; hidden+system entries
/// never show, as in Explorer. Those are OS files and the compatibility links
/// like "My Documents" that refuse to be listed.
pub(in crate::host) fn is_hidden(e: &std::fs::DirEntry, name: &str, show_hidden: bool) -> bool {
    hidden_by(|| e.metadata().ok(), name, show_hidden)
}

/// `is_hidden`, the entry's metadata from `meta` (asked only on Windows).
pub(in crate::host) fn hidden_by(meta: impl FnOnce() -> Option<std::fs::Metadata>, name: &str, show_hidden: bool) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const HIDDEN: u32 = 0x2;
        const SYSTEM: u32 = 0x4;
        let attrs = meta().map(|m| m.file_attributes()).unwrap_or(0);
        if attrs & (HIDDEN | SYSTEM) == HIDDEN | SYSTEM {
            return true;
        }
        if !show_hidden && attrs & HIDDEN != 0 {
            return true;
        }
    }
    #[cfg(not(windows))]
    let _ = meta;
    !show_hidden && name.starts_with('.')
}

/// Said of a write that failed once it began (the agent's says the same).
const CUT_SHORT: &str = "the file on disk may now be cut short; the text is still in the editor: save it again, or elsewhere";

pub(in crate::host) fn local_op(req: &Value) -> Value {
    local_op_until(req, &AtomicBool::new(false))
}

/// `local_op`, a search stopped when `stop` is set (with what it found so far).
pub(in crate::host) fn local_op_until(req: &Value, stop: &AtomicBool) -> Value {
    guarded(|| local_op_inner(req, stop, None))
}

/// What a search found so far, handed on as it goes (the lines found since
/// the last time), before its answer.
pub(in crate::host) type Found<'a> = &'a Mutex<Box<dyn FnMut(Vec<Value>) + Send>>;

/// `local_op_until`, a search's lines handed to `found` as they are found.
pub(in crate::host) fn local_op_found(req: &Value, stop: &AtomicBool, found: Found) -> Value {
    guarded(|| local_op_inner(req, stop, Some(found)))
}

/// An answer, whatever happens making it: a panic (a bug, on a path no test
/// took) is answered as an error, instead of the request never answered
/// and its thread gone (the panic itself is in weft's log: main's hook).
pub(in crate::host) fn guarded(f: impl FnOnce() -> Value) -> Value {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or_else(|p| {
        let what = p.downcast_ref::<&str>().map(|s| s.to_string()).or_else(|| p.downcast_ref::<String>().cloned()).unwrap_or_default();
        json!({"ok": false, "error": format!("internal error: {what}")})
    })
}

fn local_op_inner(req: &Value, stop: &AtomicBool, found: Option<Found>) -> Value {
    let s = |k: &str| req.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    let result: Result<Value, String> = (|| match req.get("op").and_then(|v| v.as_str()).unwrap_or("") {
        "hello" => Ok(local_hello()),
        "list" => {
            let dir = s("path");
            let hidden = req.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false);
            let mut entries = Vec::new();
            for e in std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if is_hidden(&e, &name, hidden) {
                    continue;
                }
                let link = e.file_type().map(|t| t.is_symlink()).unwrap_or(false);
                let md = std::fs::metadata(e.path()).ok();
                let d = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
                let size = md.as_ref().map(|m| if m.is_dir() { 0 } else { m.len() }).unwrap_or(0);
                let m = md.as_ref().map(mtime_of).unwrap_or(0.0) as i64;
                let mut item = json!({"n": name, "d": d, "l": link, "s": size, "m": m});
                if req.get("mode").and_then(|v| v.as_bool()).unwrap_or(false) {
                    item["p"] = json!(std::fs::symlink_metadata(e.path()).map(|m| file_mode(&m)).unwrap_or_default());
                }
                entries.push(item);
            }
            if req.get("ignored").and_then(|v| v.as_bool()) == Some(false) {
                let names: Vec<String> = entries.iter().filter_map(|e| e["n"].as_str().map(String::from)).collect();
                let drop = git_ignored(&dir, &names);
                entries.retain(|e| !e["n"].as_str().is_some_and(|n| drop.contains(n)));
            }
            Ok(json!({"path": dir, "entries": entries}))
        }
        "stat" => {
            let p = s("path");
            Ok(match std::fs::metadata(&p) {
                Ok(md) => json!({"path": p, "exists": true, "dir": md.is_dir(), "size": md.len(), "mtime": mtime_of(&md)}),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({"path": p, "exists": false}),
                Err(e) => return Err(e.to_string()),
            })
        }
        "read" => {
            let p = s("path");
            let md = std::fs::metadata(&p).map_err(|e| e.to_string())?;
            if md.is_dir() {
                return Err("IsADirectoryError: is a directory".into());
            }
            // A device or a pipe (/dev/zero: size 0, and endless) would be
            // read until memory runs out, or for ever.
            if !md.is_file() {
                return Err("not a regular file".into());
            }
            let max = req.get("max").and_then(|v| v.as_u64()).unwrap_or(8 * 1024 * 1024);
            if md.len() > max {
                return Err(format!("file too large ({} bytes)", md.len()));
            }
            use std::io::Read as _;
            // At most that much, whatever its size said (one growing).
            let mut raw = Vec::new();
            std::fs::File::open(&p).and_then(|f| std::io::Read::take(f, max + 1).read_to_end(&mut raw)).map_err(|e| e.to_string())?;
            if raw.len() as u64 > max {
                return Err(format!("file too large (over {max} bytes)"));
            }
            let mut v = json!({"path": p, "size": raw.len(), "mtime": mtime_of(&md)});
            match String::from_utf8(raw) {
                Ok(t) => v["text"] = json!(t),
                Err(e) => v["b64"] = json!(base64::engine::general_purpose::STANDARD.encode(e.into_bytes())),
            }
            Ok(v)
        }
        "write" => {
            let p = s("path");
            if let (Some(expect), false) =
                (req.get("expect_mtime").and_then(|v| v.as_f64()), req.get("force").and_then(|v| v.as_bool()).unwrap_or(false))
            {
                if let Ok(md) = std::fs::metadata(&p) {
                    let cur = mtime_of(&md);
                    if (cur - expect).abs() > 1e-3 {
                        return Ok(json!({"path": p, "conflict": true, "mtime": cur}));
                    }
                }
            }
            let data = match req.get("b64").and_then(|v| v.as_str()) {
                Some(b) => base64::engine::general_purpose::STANDARD.decode(b).map_err(|e| e.to_string())?,
                None => s("text").into_bytes(),
            };
            // In place (its owner, mode and links kept, as editors do). A
            // write that fails once it began (a full disk) has cut the
            // file short: said, the text still in the editor to save.
            let mut f = std::fs::File::create(&p).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut f, &data).and_then(|_| f.sync_all()).map_err(|e| format!("{e} ({CUT_SHORT})"))?;
            drop(f);
            let md = std::fs::metadata(&p).map_err(|e| e.to_string())?;
            Ok(json!({"path": p, "size": data.len(), "mtime": mtime_of(&md)}))
        }
        "complete" => {
            let dir = s("dir");
            let prefix = s("prefix");
            let mut names: Vec<String> = std::fs::read_dir(&dir)
                .map_err(|e| e.to_string())?
                .flatten()
                .filter_map(|e| {
                    let n = e.file_name().to_string_lossy().into_owned();
                    if !n.starts_with(&prefix) {
                        return None;
                    }
                    let isdir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                    Some(if isdir { format!("{n}/") } else { n })
                })
                .collect();
            names.sort();
            Ok(json!({"dir": dir, "prefix": prefix, "names": names}))
        }
        "grep" => {
            let flag = |k: &str| req.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
            let num = |k: &str, d: u64| req.get(k).and_then(|v| v.as_u64()).unwrap_or(d) as usize;
            // Here the matcher itself decides (weft's own; a remote host's grep
            // only narrows the lines down).
            // (Glob and fuzzy only: text and regex are what grep finds, an
            // empty match too: ^$ finds the blank lines.)
            let exact = req.get("match").and_then(|m| {
                let mode: crate::find::MatchMode = serde_json::from_value(m["mode"].clone()).ok()?;
                crate::find::Matcher::build(mode, m["query"].as_str()?, crate::find::Target::Line, m["case"].as_bool()).ok()
            }).filter(|m| m.exact_on_grep());
            // (Ignored files searched unless asked not to, as before.)
            let ignored = req.get("ignored").and_then(|v| v.as_bool()).unwrap_or(true);
            local_grep(&s("path"), &s("pattern"), flag("icase"), flag("regex"), flag("hidden"), ignored, exact.as_ref(), num("limit", 500), num("line_max", 400), stop, found)
        }
        "git" => local_git(req),
        "tree" => Ok(local_tree(
            &s("path"),
            req.get("hidden").and_then(|v| v.as_bool()).unwrap_or(false),
            req.get("ignored").and_then(|v| v.as_bool()).unwrap_or(true),
            req.get("max").and_then(|v| v.as_u64()).unwrap_or(20000) as usize,
        )),
        // File transfer: the same ops as agent.py (see there).
        "walk" => local_walk(&s("path")),
        "rchunk" => {
            use std::io::{Read, Seek};
            let off = req.get("off").and_then(|v| v.as_u64()).unwrap_or(0);
            let n = req.get("len").and_then(|v| v.as_u64()).unwrap_or(MAX_CHUNK).min(MAX_CHUNK);
            let mut f = File::open(s("path")).map_err(|e| e.to_string())?;
            let size = f.metadata().map_err(|e| e.to_string())?.len();
            f.seek(std::io::SeekFrom::Start(off)).map_err(|e| e.to_string())?;
            let mut raw = Vec::with_capacity(n as usize);
            f.take(n).read_to_end(&mut raw).map_err(|e| e.to_string())?;
            let got = raw.len() as u64;
            Ok(json!({"b64": base64::engine::general_purpose::STANDARD.encode(raw), "n": got, "eof": off + got >= size, "size": size}))
        }
        "wchunk" => {
            use std::io::{Seek, Write};
            let off = req.get("off").and_then(|v| v.as_u64()).unwrap_or(0);
            let data = base64::engine::general_purpose::STANDARD.decode(s("b64")).map_err(|e| e.to_string())?;
            let mut f = if off > 0 { OpenOptions::new().write(true).open(s("path")) } else { File::create(s("path")) }.map_err(|e| e.to_string())?;
            f.seek(std::io::SeekFrom::Start(off)).map_err(|e| e.to_string())?;
            f.write_all(&data).map_err(|e| e.to_string())?;
            Ok(json!({"n": data.len()}))
        }
        "finish" => {
            if req.get("abort").and_then(|v| v.as_bool()).unwrap_or(false) {
                let _ = std::fs::remove_file(s("part"));
            } else {
                std::fs::rename(s("part"), s("path")).map_err(|e| e.to_string())?;
            }
            Ok(json!({}))
        }
        "mkdirs" => {
            let root = s("root");
            std::fs::create_dir_all(&root).map_err(|e| e.to_string())?;
            for d in req.get("dirs").and_then(|v| v.as_array()).into_iter().flatten().filter_map(|d| d.as_str()) {
                std::fs::create_dir_all(format!("{root}/{d}")).map_err(|e| e.to_string())?;
            }
            Ok(json!({}))
        }
        "procs" => local_procs(),
        "kill" => {
            let pid = req.get("pid").and_then(|v| v.as_u64()).ok_or("no pid")?;
            local_kill(pid as u32, &s("sig"))?;
            Ok(json!({"pid": pid}))
        }
        "mkdir" => {
            let p = s("path");
            std::fs::create_dir(&p).map_err(|e| e.to_string())?;
            Ok(json!({"path": p}))
        }
        "create" => {
            let p = s("path");
            OpenOptions::new().write(true).create_new(true).open(&p).map_err(|e| e.to_string())?;
            Ok(json!({"path": p}))
        }
        "rename" => {
            let (from, to) = (s("from"), s("to"));
            // Never onto something else (a rename replaces silently). The
            // same file by another name (its letters' case on a file system
            // that ignores case: Windows', macOS') is not something else.
            let same = same_file(Path::new(&from), Path::new(&to));
            if !same && std::fs::symlink_metadata(&to).is_ok() {
                return Err(format!("{} already exists", Path::new(&to).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or(to)));
            }
            std::fs::rename(&from, &to).map_err(|e| e.to_string())?;
            Ok(json!({"path": to}))
        }
        "delete" => {
            let p = s("path");
            if p.trim().is_empty() || Path::new(&p).parent().is_none() {
                return Err("refusing to delete a root".into());
            }
            let md = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
            let trash = req.get("trash").and_then(|v| v.as_bool()).unwrap_or(false);
            if trash {
                to_trash(&p)?;
            } else if md.is_dir() {
                // Links inside are removed, not followed.
                std::fs::remove_dir_all(&p).map_err(|e| e.to_string())?;
            } else {
                // A link to a folder is a folder to Windows, a file elsewhere.
                std::fs::remove_file(&p).or_else(|_| std::fs::remove_dir(&p)).map_err(|e| e.to_string())?;
            }
            Ok(json!({"path": p, "trashed": trash}))
        }
        op => Err(format!("'{op}' is only available on remote hosts")),
    })();
    match result {
        Ok(mut v) => {
            v["ok"] = json!(true);
            v
        }
        Err(e) => json!({"ok": false, "error": e}),
    }
}

/// The processes of this PC, in the rows agent.py makes of `ps`: pid,
/// parent, user, CPU % (of the whole machine, as Task Manager counts it),
/// memory %, time running, command line.
pub(in crate::host) fn local_procs() -> Result<Value, String> {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind, Users};
    // Kept between calls: CPU use is what was used since the call before
    // (so the first list shows none).
    static STATE: std::sync::Mutex<Option<(System, Users)>> = std::sync::Mutex::new(None);
    let mut state = STATE.lock().unwrap_or_else(|e| e.into_inner());
    if state.is_none() {
        let sys = System::new().map_err(|e| format!("{e:?}"))?;
        let users = Users::new_with_refreshed_list().map_err(|e| format!("{e:?}"))?;
        *state = Some((sys, users));
    }
    let Some((sys, users)) = state.as_mut() else { return Err("no process list".into()) };
    sys.refresh_memory();
    let kind = ProcessRefreshKind::nothing().with_cpu().with_memory().with_cmd(UpdateKind::OnlyIfNotSet).with_user(UpdateKind::OnlyIfNotSet).without_tasks();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    let cores = thread::available_parallelism().map(|n| n.get()).unwrap_or(1) as f64;
    let total = sys.total_memory().max(1) as f64;
    let rows: Vec<Value> = sys
        .processes()
        .iter()
        .map(|(pid, p)| {
            let user = p.user_id().and_then(|u| users.get_user_by_id(u)).map(|u| u.name().to_string()).unwrap_or_default();
            let cmd = p.cmd().iter().map(|a| a.to_string_lossy()).collect::<Vec<_>>().join(" ");
            let cmd = if cmd.is_empty() { p.name().to_string_lossy().into_owned() } else { cmd };
            json!([pid.as_u32(), p.parent().map(|p| p.as_u32()).unwrap_or(0), user, p.cpu_usage() as f64 / cores, p.memory() as f64 / total * 100.0, elapsed(p.run_time()), cmd])
        })
        .collect();
    Ok(json!({"procs": rows}))
}

/// Seconds as `ps` writes them: 05:09, 01:02:03, 2-03:04:05.
pub(in crate::host) fn elapsed(t: u64) -> String {
    let (d, h, m, s) = (t / 86400, t % 86400 / 3600, t % 3600 / 60, t % 60);
    match (d, h) {
        (0, 0) => format!("{m:02}:{s:02}"),
        (0, _) => format!("{h:02}:{m:02}:{s:02}"),
        _ => format!("{d}-{h:02}:{m:02}:{s:02}"),
    }
}

/// End a process of this PC. TERM asks it to, where the system has such a
/// thing; Windows has none, and ends it either way.
pub(in crate::host) fn local_kill(pid: u32, sig: &str) -> Result<(), String> {
    use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, Signal, System};
    let mut sys = System::new().map_err(|e| format!("{e:?}"))?;
    let pid = Pid::from_u32(pid);
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing());
    let p = sys.process(pid).ok_or("no such process")?;
    let done = if sig.eq_ignore_ascii_case("KILL") { p.kill() } else { p.kill_with(Signal::Term).unwrap_or_else(|| p.kill()) };
    if done {
        Ok(())
    } else {
        Err("the process could not be ended (it may belong to another user)".into())
    }
}

/// Move a file or folder to the Recycle Bin.
#[cfg(windows)]
pub(in crate::host) fn to_trash(path: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::{SHFileOperationW, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, FOF_WANTNUKEWARNING, FO_DELETE, SHFILEOPSTRUCTW};
    // The shell wants backslashes and a list ending in two NULs.
    let from: Vec<u16> = path.replace('/', "\\").encode_utf16().chain([0, 0]).collect();
    let mut op: SHFILEOPSTRUCTW = unsafe { std::mem::zeroed() };
    op.wFunc = FO_DELETE as _;
    op.pFrom = from.as_ptr();
    // What can't go to the bin (a network share, a drive without one,
    // something too big for it) would be deleted for good, silently:
    // WANTNUKEWARNING has Windows say so and ask, whatever NOCONFIRMATION.
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT | FOF_WANTNUKEWARNING) as _;
    let rc = unsafe { SHFileOperationW(&mut op) };
    if rc != 0 {
        Err(format!("could not move it to the Recycle Bin (error {rc})"))
    } else if op.fAnyOperationsAborted != 0 {
        Err("not deleted".into())
    } else {
        Ok(())
    }
}

/// Move a file or folder to the trash: on macOS its ~/.Trash (or the
/// disk's .Trashes/<uid>); elsewhere the freedesktop.org trash, the one
/// file managers show and put back from: $XDG_DATA_HOME/Trash on the home's
/// disk, else the disk's own .Trash/<uid> (a sticky folder made for it)
/// or .Trash-<uid>.
#[cfg(not(windows))]
pub(in crate::host) fn to_trash(path: &str) -> Result<(), String> {
    let home = PathBuf::from(std::env::var("HOME").map_err(|_| "no home folder to have a trash in".to_string())?);
    let data = std::env::var("XDG_DATA_HOME").ok().filter(|d| d.starts_with('/')).map(PathBuf::from).unwrap_or_else(|| home.join(".local/share"));
    trash_into(path, &home, &data, cfg!(target_os = "macos"))
}

/// `to_trash` with the home and XDG_DATA_HOME given, macOS' way or the
/// freedesktop.org one.
#[cfg(not(windows))]
pub(in crate::host) fn trash_into(path: &str, home: &Path, data: &Path, mac: bool) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let p = std::path::absolute(path).map_err(|e| e.to_string())?;
    let dev = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?.dev();
    let home = home.to_path_buf();
    // SAFETY: getuid never fails.
    let uid = unsafe { libc::getuid() };
    let same_disk = |d: &Path| std::fs::metadata(d).is_ok_and(|m| m.dev() == dev);
    // The top of the disk the file is on: its last parent on that disk.
    let top = || {
        let mut t = p.clone();
        while let Some(up) = t.parent().filter(|u| same_disk(u)) {
            t = up.to_path_buf();
        }
        t
    };
    let name = p.file_name().ok_or("refusing to trash a root")?.to_string_lossy().into_owned();
    if mac {
        let trash = if same_disk(&home) { home.join(".Trash") } else { top().join(".Trashes").join(uid.to_string()) };
        std::fs::create_dir_all(&trash).map_err(|e| format!("{}: {e}", trash.display()))?;
        let to = (1..).map(|k| trash.join(trash_name(&name, k))).find(|t| std::fs::symlink_metadata(t).is_err()).expect("a free name");
        return std::fs::rename(&p, &to).map_err(|e| e.to_string());
    }
    let (trash, relative) = if same_disk(data) || (!data.exists() && same_disk(&home)) {
        (data.join("Trash"), None)
    } else {
        let top = top();
        let shared = top.join(".Trash");
        let sticky = std::fs::symlink_metadata(&shared).is_ok_and(|m| m.is_dir() && m.mode() & 0o1000 != 0);
        (if sticky { shared.join(uid.to_string()) } else { top.join(format!(".Trash-{uid}")) }, Some(top))
    };
    for d in [trash.join("files"), trash.join("info")] {
        std::fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    // The name taken by making its .trashinfo (made new: two trashing at
    // once never take one name), then the file moved in.
    let shown = match &relative {
        Some(top) => p.strip_prefix(top).map(Path::to_path_buf).unwrap_or_else(|_| p.clone()),
        None => p.clone(),
    };
    let info = format!("[Trash Info]\nPath={}\nDeletionDate={}\n", trash_path_url(&shown.to_string_lossy()), chrono::Local::now().format("%Y-%m-%dT%H:%M:%S"));
    for k in 1.. {
        let n = trash_name(&name, k);
        let info_file = trash.join("info").join(format!("{n}.trashinfo"));
        match OpenOptions::new().write(true).create_new(true).open(&info_file) {
            Ok(mut f) => {
                f.write_all(info.as_bytes()).map_err(|e| e.to_string())?;
                return std::fs::rename(&p, trash.join("files").join(&n)).map_err(|e| {
                    let _ = std::fs::remove_file(&info_file);
                    e.to_string()
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", info_file.display())),
        }
    }
    unreachable!()
}

/// A name in the trash: as it was, then "name.2", "name.3"…
#[cfg_attr(windows, allow(dead_code))]
pub(in crate::host) fn trash_name(name: &str, k: u32) -> String {
    if k == 1 { name.to_string() } else { format!("{name}.{k}") }
}

/// A path as .trashinfo writes it: percent-encoded but for its slashes and
/// the characters URLs leave as they are.
#[cfg_attr(windows, allow(dead_code))]
pub(in crate::host) fn trash_path_url(p: &str) -> String {
    p.bytes()
        .map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

/// The names in folder `dir` that git ignores (.gitignore and friends), as
/// agent.py does; none outside a repository or without git.
pub(in crate::host) fn git_ignored(dir: &str, names: &[String]) -> std::collections::HashSet<String> {
    use std::io::Write as _;
    if names.is_empty() {
        return Default::default();
    }
    let mut cmd = std::process::Command::new("git");
    cmd.args(["-C", dir, "check-ignore", "-z", "--stdin"]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // no console window
    }
    let Ok(mut child) = cmd.spawn() else { return Default::default() };
    // Written on a thread of its own while the answer is read: git answers
    // as it reads, and with more names than fit the pipes (a folder of
    // thousands of ignored files) each side waited for the other for good.
    let input = names.join("\0").into_bytes();
    let writer = child.stdin.take().map(|mut stdin| {
        thread::spawn(move || {
            let _ = stdin.write_all(&input);
        })
    });
    let out = child.wait_with_output();
    if let Some(w) = writer {
        let _ = w.join();
    }
    let Ok(out) = out else { return Default::default() };
    // 0: some ignored, 1: none, 128: not a repository.
    if out.status.code() != Some(0) {
        return Default::default();
    }
    String::from_utf8_lossy(&out.stdout).split('\0').filter(|s| !s.is_empty()).map(String::from).collect()
}

/// Largest chunk a transfer reads at once (agent.py has the same).
pub const MAX_CHUNK: u64 = 4 * 1024 * 1024;

/// What a transfer source holds: one file, or a folder's subfolders and
/// files (paths relative to it, '/'-separated, sorted).
pub(in crate::host) fn local_walk(path: &str) -> Result<Value, String> {
    let md = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !md.is_dir() {
        return Ok(json!({"dir": false, "items": [{"p": "", "s": md.len(), "d": false}]}));
    }
    let mut items = Vec::new();
    fn walk(dir: &std::path::Path, rel: &str, items: &mut Vec<Value>) -> Result<(), String> {
        let mut entries: Vec<_> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        let (dirs, files): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.metadata().map(|m| m.is_dir()).unwrap_or(false));
        for f in files {
            let Ok(md) = f.metadata() else { continue };
            let name = f.file_name().to_string_lossy().into_owned();
            items.push(json!({"p": if rel.is_empty() { name } else { format!("{rel}/{name}") }, "s": md.len(), "d": false}));
        }
        for d in dirs {
            let name = d.file_name().to_string_lossy().into_owned();
            let sub = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            items.push(json!({"p": sub, "s": 0, "d": true}));
            walk(&d.path(), &sub, items)?;
        }
        Ok(())
    }
    walk(std::path::Path::new(path), "", &mut items)?;
    Ok(json!({"dir": true, "items": items}))
}

/// Folders listed but not descended into by "tree" (same set as agent.py).
pub(in crate::host) const TREE_SKIP: &[&str] = &[".git", "node_modules", "target", "__pycache__", ".venv", "venv", ".cache", ".tox", "dist", "build"];

/// Every name under `root` as [relative path, is dir], for the file filter.
/// Every name under `root`, the nearest first (a folder at a time, by
/// depth: at the limit what is cut is the deepest, not a folder next to
/// the root that a big one listed before it crowded out); a link to a
/// folder is gone into (~/work → /mnt/…), each real folder once (a link
/// back up goes nowhere). Without `ignored`, what git ignores is left out
/// (and not gone into), as Files lists it: asked of git once a depth for
/// each repository (the root's, and any found under it), not a folder at
/// a time. The folders it could not read (no permission) said: the first
/// 20 with why, and how many.
pub(in crate::host) fn local_tree(root: &str, hidden: bool, ignored: bool, limit: usize) -> Value {
    let mut out = Vec::new();
    let mut unread: Vec<Value> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    if let Ok(real) = std::fs::canonicalize(root) {
        seen.insert(real);
    }
    // (folder, the folder git is asked from: the root, or a repository
    // found under it, its names given relative to that)
    let mut level: Vec<(String, String)> = vec![(String::new(), String::new())];
    while !level.is_empty() {
        // (relative path, name, is dir, a link, git's folder)
        let mut found: Vec<(String, String, bool, bool, String)> = Vec::new();
        for (rel, base) in &level {
            let dir = if rel.is_empty() { PathBuf::from(root) } else { Path::new(root).join(rel) };
            let rd = match std::fs::read_dir(&dir) {
                Ok(rd) => rd,
                Err(e) => {
                    unread.push(json!([rel, e.to_string()]));
                    continue;
                }
            };
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if is_hidden(&e, &name, hidden) {
                    continue;
                }
                let link = e.file_type().map(|t| t.is_symlink()).unwrap_or(false);
                let is_dir = if link { std::fs::metadata(e.path()).map(|m| m.is_dir()).unwrap_or(false) } else { e.file_type().map(|t| t.is_dir()).unwrap_or(false) };
                let r = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
                found.push((r, name, is_dir, link, base.clone()));
            }
        }
        let mut drop = std::collections::HashSet::new();
        if !ignored {
            let mut bases: Vec<&String> = found.iter().map(|f| &f.4).collect();
            bases.sort();
            bases.dedup();
            for b in bases {
                let under = |r: &str| if b.is_empty() { r.to_string() } else { r.strip_prefix(&format!("{b}/")).unwrap_or(r).to_string() };
                let names: Vec<String> = found.iter().filter(|f| &f.4 == b).map(|f| under(&f.0)).collect();
                let dir = if b.is_empty() { root.to_string() } else { format!("{root}/{b}") };
                for n in git_ignored(&dir, &names) {
                    drop.insert(if b.is_empty() { n } else { format!("{b}/{n}") });
                }
            }
        }
        let mut next = Vec::new();
        for (r, name, is_dir, link, base) in found {
            if drop.contains(&r) {
                continue;
            }
            out.push(json!([r, is_dir]));
            if out.len() >= limit {
                return json!({"root": root, "entries": out, "truncated": true, "unread_n": unread.len(), "unread": &unread[..unread.len().min(20)]});
            }
            let path = Path::new(root).join(&r);
            if is_dir && !TREE_SKIP.contains(&name.as_str()) && std::fs::canonicalize(&path).map(|p| seen.insert(p)).unwrap_or(!link) {
                // A repository of its own: git asked from there for what is in it.
                let base = if !ignored && path.join(".git").exists() { r.clone() } else { base };
                next.push((r, base));
            }
        }
        level = next;
    }
    json!({"root": root, "entries": out, "truncated": false, "unread_n": unread.len(), "unread": &unread[..unread.len().min(20)]})
}

/// Search file contents under `root`: the text as typed, or with `regex` a
/// regular expression (the extended syntax the agent's `grep -E` takes).
/// Lines under `root` that `pattern` finds (as grep -E), each decided by
/// `exact` when given; `limit` of them, each at most `line_max` characters.
/// ripgrep's own parts: its folder walk, on every core, leaving out what
/// git ignores unless `ignored` (only in a repository, as git does), and its
/// searcher (it searched all of a workspace's build output, one file after
/// another, read whole: 100 s where ripgrep takes 0.2). The hits sorted by
/// file and line, whichever thread found them. Set, `stop` ends it with
/// what was found ("stopped": a whole home folder read from the disk the
/// first time takes a minute or more).
#[allow(clippy::too_many_arguments)]
pub(in crate::host) fn local_grep(root: &str, pattern: &str, icase: bool, regex: bool, hidden: bool, ignored: bool, exact: Option<&crate::find::Matcher>, limit: usize, line_max: usize, stop: &AtomicBool, found: Option<Found>) -> Result<Value, String> {
    use grep_matcher::LineTerminator;
    use grep_searcher::{BinaryDetection, SearcherBuilder, sinks::Bytes};
    let pat = if regex { pattern.to_string() } else { regex::escape(pattern) };
    // Lines as text.lines() gives them: ^ and $ at each line's ends (as
    // ripgrep, always multi-line), a \r before the \n no part of the line
    // (its --crlf: the matcher's and the searcher's line ends, the same);
    // but where a \r is asked for (\r$: the CRLF lines), as the matcher.
    let cr = regex && crate::find::asks_cr(&pat);
    let matcher = grep_regex::RegexMatcherBuilder::new().case_insensitive(icase).multi_line(true).crlf(!cr).build(&pat).map_err(|e| format!("bad regex: {e}"))?;
    let mut walk = ignore::WalkBuilder::new(root);
    walk.hidden(false).ignore(false).parents(!ignored).git_ignore(!ignored).git_global(!ignored).git_exclude(!ignored).follow_links(false);
    walk.filter_entry(move |e| {
        let name = e.file_name().to_string_lossy();
        if e.depth() == 0 {
            return true;
        }
        // Unless what git ignores is searched, the folders Files leaves out
        // too (a virtual environment, a cache, a build's output read through
        // took most of a home folder's search).
        if e.file_type().is_some_and(|t| t.is_dir()) && (if ignored { &TREE_SKIP[..4] } else { TREE_SKIP }).contains(&name.as_ref()) {
            return false;
        }
        !hidden_by(|| e.metadata().ok(), &name, hidden)
    });
    let hits: Mutex<Vec<(String, u64, String)>> = Mutex::new(Vec::new());
    // A search that went wrong (not a file that could not be read): said,
    // not taken for no hits.
    let failed: Mutex<Option<String>> = Mutex::new(None);
    let full = AtomicBool::new(false);
    // Found since they were last handed on, and when that was: the first
    // at once, then every 0.3 s, looked at with every file read (a big
    // folder's search showed nothing till its end).
    let since: Mutex<(Vec<Value>, Option<std::time::Instant>)> = Mutex::new((Vec::new(), None));
    let held = AtomicBool::new(false);
    let hand_on = |force: bool| {
        let Some(found) = found else { return };
        if !held.load(Ordering::Relaxed) {
            return;
        }
        let mut s = since.lock().unwrap_or_else(|p| p.into_inner());
        if !s.0.is_empty() && (force || s.1.is_none_or(|t| t.elapsed() >= std::time::Duration::from_millis(300))) {
            let new = std::mem::take(&mut s.0);
            s.1 = Some(std::time::Instant::now());
            held.store(false, Ordering::Relaxed);
            // (Handed on holding it: in order.)
            (found.lock().unwrap_or_else(|p| p.into_inner()))(new);
        }
    };
    walk.build_parallel().run(|| {
        let matcher = matcher.clone();
        let (hits, full, failed, since, held, hand_on) = (&hits, &full, &failed, &since, &held, &hand_on);
        let ends = if cr { LineTerminator::byte(b'\n') } else { LineTerminator::crlf() };
        let mut searcher = SearcherBuilder::new().binary_detection(BinaryDetection::quit(0)).line_terminator(ends).line_number(true).build();
        Box::new(move |e| {
            if full.load(Ordering::Relaxed) || stop.load(Ordering::Relaxed) {
                return ignore::WalkState::Quit;
            }
            let Ok(e) = e else { return ignore::WalkState::Continue };
            // A file, or a link to one.
            if e.file_type().is_some_and(|t| t.is_dir()) || !e.path().is_file() {
                return ignore::WalkState::Continue;
            }
            let path = e.path().display().to_string().replace('\\', "/");
            let mut found = Vec::new();
            let r = searcher.search_path(&matcher, e.path(), Bytes(|n, line| {
                let line = String::from_utf8_lossy(line);
                let line = if cr { line.trim_end_matches('\n') } else { line.trim_end_matches(['\n', '\r']) };
                if exact.filter(|m| m.exact_on_grep()).is_none_or(|m| !m.find_in(line).is_empty()) {
                    found.push((path.clone(), n, line.chars().take(line_max).collect()));
                }
                // (A big file left at once when stopped.)
                Ok(found.len() < limit && !stop.load(Ordering::Relaxed))
            }));
            if let Err(err) = r {
                if err.kind() != std::io::ErrorKind::NotFound && err.kind() != std::io::ErrorKind::PermissionDenied && err.raw_os_error().is_none() {
                    failed.lock().unwrap_or_else(|p| p.into_inner()).get_or_insert(err.to_string());
                    return ignore::WalkState::Quit;
                }
            }
            if found.is_empty() {
                hand_on(false);
                return ignore::WalkState::Continue;
            }
            let mut all = hits.lock().unwrap_or_else(|p| p.into_inner());
            // (No more than the answer holds.)
            let room = limit.saturating_sub(all.len());
            since.lock().unwrap_or_else(|p| p.into_inner()).0.extend(found.iter().take(room).map(|(p, n, t)| json!([p, n, t])));
            held.store(true, Ordering::Relaxed);
            all.extend(found.into_iter().take(room));
            let done = all.len() >= limit;
            drop(all);
            hand_on(false);
            if done {
                full.store(true, Ordering::Relaxed);
                return ignore::WalkState::Quit;
            }
            ignore::WalkState::Continue
        })
    });
    if let Some(err) = failed.into_inner().unwrap_or_else(|p| p.into_inner()) {
        return Err(format!("search failed: {err}"));
    }
    hand_on(true);
    let mut hits = hits.into_inner().unwrap_or_else(|p| p.into_inner());
    hits.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
    let truncated = hits.len() >= limit;
    hits.truncate(limit);
    let hits: Vec<Value> = hits.into_iter().map(|(p, n, t)| json!([p, n, t])).collect();
    Ok(json!({"root": root, "pattern": pattern, "hits": hits, "truncated": truncated, "stopped": stop.load(Ordering::Relaxed)}))
}
