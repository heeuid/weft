//! Hosts and connections.
//!
//! weft is a thick local client.  For a remote host it opens
//!   * one `ssh -tt` PTY per pane running bash with weft's integration rc, and
//!   * one shared `ssh -T` side channel running a tiny python agent,
//!
//! and nothing is ever copied to the remote disk: the rc file arrives through
//! bash process substitution, the agent source through python's stdin.
//! The local host (Windows here) needs no agent; the same JSON operations are
//! served directly by Rust.
//!
//! In parts: `boot` (what starts a shell or the agent on a host), `profile`
//! (a host's profile, shells, quoting), `conn` (a connection to an agent),
//! `local_ops` (the operations done here). Their tests are here.

mod boot;
mod profile;
mod conn;
mod local_ops;

pub use self::boot::*;
pub use self::profile::*;
pub use self::conn::*;
pub use self::local_ops::*;

use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::UNIX_EPOCH;

#[cfg(test)]
mod tests {
    use super::*;

    /// One file by two names is told by the file system: its case on one
    /// that ignores case; two files are two; a missing one is none.
    #[test]
    fn the_same_file_is_asked_of_the_file_system() {
        let d = std::env::temp_dir().join(format!("weft-same-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.txt"), "a").unwrap();
        std::fs::write(d.join("b.txt"), "b").unwrap();
        assert!(same_file(&d.join("a.txt"), &d.join("a.txt")));
        assert!(!same_file(&d.join("a.txt"), &d.join("b.txt")));
        assert!(!same_file(&d.join("a.txt"), &d.join("none.txt")));
        let ignores_case = d.join("A.TXT").exists();
        assert_eq!(same_file(&d.join("a.txt"), &d.join("A.TXT")), ignores_case);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The trash, freedesktop.org's: the file in files/, its .trashinfo
    /// saying where it was (percent-encoded) and when; a second of the same
    /// name as name.2. macOS': into ~/.Trash.
    #[test]
    #[cfg(unix)]
    fn deleting_to_the_trash_keeps_where_it_was() {
        let d = std::env::temp_dir().join(format!("weft-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (home, data) = (d.join("home"), d.join("home/.local/share"));
        std::fs::create_dir_all(home.join("work")).unwrap();
        for _ in 0..2 {
            std::fs::write(home.join("work/a b%.txt"), "x").unwrap();
            trash_into(&home.join("work/a b%.txt").display().to_string(), &home, &data, false).unwrap();
        }
        assert!(!home.join("work/a b%.txt").exists(), "moved out");
        assert!(data.join("Trash/files/a b%.txt").is_file() && data.join("Trash/files/a b%.txt.2").is_file(), "both in, two names");
        let info = std::fs::read_to_string(data.join("Trash/info/a b%.txt.trashinfo")).unwrap();
        assert!(info.starts_with("[Trash Info]\nPath=") && info.contains("/work/a%20b%25.txt\n") && info.contains("DeletionDate=20"), "{info}");
        // A folder, macOS' way.
        std::fs::create_dir_all(home.join("work/dir/in")).unwrap();
        trash_into(&home.join("work/dir").display().to_string(), &home, &data, true).unwrap();
        assert!(home.join(".Trash/dir/in").is_dir(), "a folder whole in ~/.Trash");
        // The agent's, for a remote Linux or Mac: the same.
        let agent_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote");
        std::fs::write(home.join("work/b.txt"), "x").unwrap();
        let code = format!("import sys; sys.dont_write_bytecode = True; sys.path.insert(0, {agent_dir:?}); import agent; agent._trash({:?}, {:?}, False)", home.join("work/b.txt").display().to_string(), home.display().to_string());
        let out = Command::new(crate::pty::tests::python()).args(["-c", &code]).env("XDG_DATA_HOME", &data).stdin(Stdio::null()).output().unwrap();
        assert!(data.join("Trash/files/b.txt").is_file() && std::fs::read_to_string(data.join("Trash/info/b.txt.trashinfo")).unwrap().contains("/work/b.txt"), "the agent's trash: {}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// weft's git takes a path as it is: discarding b[1].txt leaves b1.txt
    /// alone (as a pattern, [1] matched b1.txt too and threw its change
    /// away), and a name starting ":" is a name.
    #[test]
    fn git_paths_are_taken_as_they_are() {
        let dir = std::env::temp_dir().join(format!("weft-gitpath-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.display().to_string();
        let git = |args: &[&str]| local_op(&json!({"op": "git", "dir": d, "args": args}));
        if git(&["init", "-q"])["code"] != 0 {
            return; // no git here
        }
        for (k, v) in [("user.name", "t"), ("user.email", "t@example.com"), ("commit.gpgsign", "false")] {
            git(&["config", k, v]);
        }
        for n in ["b[1].txt", "b1.txt", ":x.txt"] {
            std::fs::write(dir.join(n), "one\n").unwrap_or_default();
        }
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "first"]);
        for n in ["b[1].txt", "b1.txt"] {
            std::fs::write(dir.join(n), "two\n").unwrap();
        }
        assert_eq!(git(&["checkout", "-q", "--", "b[1].txt"])["code"], 0);
        assert_eq!(std::fs::read_to_string(dir.join("b[1].txt")).unwrap().trim(), "one", "that one back");
        assert_eq!(std::fs::read_to_string(dir.join("b1.txt")).unwrap().trim(), "two", "the other left alone");
        if dir.join(":x.txt").exists() {
            std::fs::write(dir.join(":x.txt"), "two\n").unwrap();
            assert_eq!(git(&["add", "--", ":x.txt"])["code"], 0, "a name, not magic");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// git ended well while what it started still holds its stderr (a
    /// hook's job left running): its answer as it was, in a moment (the
    /// pipe was read till that job ended, and then said stopped).
    #[test]
    fn git_answers_when_it_ends() {
        let dir = std::env::temp_dir().join(format!("weft-gitend-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.display().to_string();
        let git = |args: &[&str]| local_op(&json!({"op": "git", "dir": d, "args": args}));
        if git(&["init", "-q"])["code"] != 0 {
            return; // no git here
        }
        let start = std::time::Instant::now();
        let r = git(&["-c", "alias.held=!echo said; (sleep 20 >&2 &); true", "held"]);
        assert!(start.elapsed() < std::time::Duration::from_secs(10), "in a moment: {:?}", start.elapsed());
        assert_eq!((r["code"].as_i64(), r["out"].as_str().map(str::trim)), (Some(0), Some("said")), "{r}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The downloads folder is the system's: an XDG user dir in the
    /// desktop's language, $HOME put in; Windows' known folder is there.
    #[test]
    fn the_downloads_folder_is_the_systems() {
        let dirs = "# written by xdg-user-dirs-update
XDG_DESKTOP_DIR=\"$HOME/바탕화면\"
XDG_DOWNLOAD_DIR=\"$HOME/다운로드\"
";
        assert_eq!(user_dir(dirs, "XDG_DOWNLOAD_DIR", "/home/u").as_deref(), Some("/home/u/다운로드"));
        assert_eq!(user_dir(dirs, "XDG_MUSIC_DIR", "/home/u"), None);
        // Set to the home itself: none of its own (the default then).
        assert_eq!(user_dir("XDG_DOWNLOAD_DIR=\"$HOME/\"
", "XDG_DOWNLOAD_DIR", "/home/u/"), None);
        let d = downloads_dir().expect("a downloads folder");
        if cfg!(windows) {
            assert!(d.is_absolute() && d.is_dir(), "{d:?}");
        }
    }

    #[test]
    fn local_grep_modes_and_hidden() {
        use crate::find::{MatchMode, Matcher, Target};
        let d = std::env::temp_dir().join(format!("weft-grep-modes-{}", std::process::id()));
        std::fs::create_dir_all(d.join(".hid")).unwrap();
        std::fs::write(d.join("a.txt"), "git status\nvoid Start(int x);\n\nstash it\n").unwrap();
        std::fs::write(d.join(".env"), "git status hidden\n").unwrap();
        std::fs::write(d.join(".hid").join("b.txt"), "git status in hidden dir\n").unwrap();
        let root = d.display().to_string();
        // As the Search tab does it: grep asked for what may match, the
        // matcher deciding (glob and fuzzy).
        let search = |mode: MatchMode, q: &str, icase: bool, hidden| -> Vec<String> {
            let m = Matcher::build(mode, q, Target::Line, Some(!icase)).unwrap();
            let (p, regex, icase) = m.grep();
            let v = local_grep(&root, &p, icase, regex, hidden, true, Some(&m), 500, 400, &AtomicBool::new(false), None).unwrap();
            let mut l: Vec<String> = v["hits"].as_array().unwrap().iter().map(|h| h[2].as_str().unwrap().to_string()).collect();
            l.sort();
            l
        };
        assert_eq!(search(MatchMode::Fuzzy, "gst", true, false), ["git status"]);
        assert_eq!(search(MatchMode::Glob, "*Start*(int*", false, false), ["void Start(int x);"]);
        assert_eq!(search(MatchMode::Glob, "st?sh*", false, false), ["stash it"]);
        assert_eq!(search(MatchMode::Glob, "s?a*h", false, false), ["stash it"], "a part of a line");
        assert!(search(MatchMode::Glob, "x*Start", false, false).is_empty(), "in order");
        assert_eq!(search(MatchMode::Glob, "stash", false, false), ["stash it"], "no wildcard: anywhere");
        assert_eq!(search(MatchMode::Regex, r"^(git|stash) ", false, false), ["git status", "stash it"]);
        assert_eq!(search(MatchMode::Regex, r"^$", false, false), [""], "an empty match: the blank line");
        assert_eq!(search(MatchMode::Text, "GIT", true, false), ["git status"], "ignore case on");
        assert!(search(MatchMode::Text, "GIT", false, false).is_empty(), "ignore case off");
        assert_eq!(search(MatchMode::Text, "git status", false, true), ["git status", "git status hidden", "git status in hidden dir"], "hidden on");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn local_grep_text_or_regex() {
        let d = std::env::temp_dir().join(format!("weft-grep-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.c"), "void Start(int x);\nStart here\nrestart(\n").unwrap();
        let root = d.display().to_string();
        let lines = |p: &str, icase, rx| -> Result<Vec<String>, String> {
            let v = local_grep(&root, p, icase, rx, false, true, None, 500, 400, &AtomicBool::new(false), None)?;
            Ok(v["hits"].as_array().unwrap().iter().map(|h| h[2].as_str().unwrap().to_string()).collect())
        };
        assert_eq!(lines("Start(", false, false).unwrap(), ["void Start(int x);"], "text: ( is a character");
        assert_eq!(lines(r"Start\(", false, true).unwrap(), ["void Start(int x);"], r"regex: \( is a bracket");
        assert_eq!(lines(r"(St|st)art\(", false, true).unwrap(), ["void Start(int x);", "restart("]);
        assert_eq!(lines("start here", true, false).unwrap(), ["Start here"], "ignore case");
        assert!(lines("Start(", false, true).unwrap_err().contains("bad regex"), "an unclosed group is an error, not zero hits");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A search stops: by its stop, with what it found (none read once
    /// stopped); this PC's on a thread of its own, a stop of another search
    /// leaving the one going on alone, the next request answered meanwhile.
    /// The agent's the same, by rg, grep or Python: one asked before but
    /// started after the one going on is stopped at once.
    #[test]
    fn a_search_is_stopped() {
        let d = std::env::temp_dir().join(format!("weft-grep-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("sub")).unwrap();
        std::fs::write(d.join("a.txt"), "needle one\n").unwrap();
        std::fs::write(d.join("sub/b.txt"), "a needle two\n").unwrap();
        let root = d.display().to_string().replace('\\', "/");
        let stop = AtomicBool::new(true);
        let v = local_grep(&root, "needle", false, false, false, true, None, 500, 400, &stop, None).unwrap();
        assert_eq!((v["stopped"].as_bool(), v["hits"].as_array().unwrap().len()), (Some(true), 0), "stopped: none read");
        let v = local_grep(&root, "needle", false, false, false, true, None, 500, 400, &AtomicBool::new(false), None).unwrap();
        assert_eq!((v["stopped"].as_bool(), v["hits"].as_array().unwrap().len()), (Some(false), 2));

        let data = std::env::temp_dir().join(format!("weft-grep-stop-data-{}", std::process::id()));
        let mut conn = Conn::open(Profile::local(), &DataDir::at(data.clone()), || {}, None);
        let ask = |conn: &mut Conn, req: Value| conn.request_value(req);
        let first = ask(&mut conn, json!({"op": "grep", "job": 1, "path": root, "pattern": "needle"}));
        let second = ask(&mut conn, json!({"op": "grep", "job": 2, "path": root, "pattern": "needle"}));
        let stop_first = ask(&mut conn, json!({"op": "grep_stop", "job": 1}));
        let list = ask(&mut conn, json!({"op": "list", "path": root}));
        let mut got = std::collections::HashMap::new();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while got.len() < 4 && std::time::Instant::now() < end {
            // (Not the lines found so far: the answers.)
            for r in conn.poll().into_iter().filter(|r| r["partial"] != true) {
                got.insert(r["id"].as_u64().unwrap(), r);
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(got.len(), 4, "all answered: {got:?}");
        assert_eq!(got[&stop_first]["ok"], true);
        assert_eq!(got[&list]["ok"], true, "a listing answered too");
        assert_eq!(got[&second]["stopped"], false, "the stop of the first leaves the second alone");
        assert_eq!(got[&second]["hits"].as_array().unwrap().len(), 2);
        assert_eq!(got[&first]["ok"], true, "the first answered (stopped by the second, or done before it)");

        // The agent: each way it searches.
        let agent_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote").replace('\\', "/");
        let code = format!(
            r#"
import sys, threading
sys.dont_write_bytecode = True
sys.path.insert(0, {agent_dir:?})
import agent
root = {root:?}
stop = threading.Event(); stop.set()
assert agent._grep_python(root, "needle", False, False, 500, stop=stop) == [], "python: none read"
assert len(agent._grep_python(root, "needle", False, False, 500)) == 2
import shutil
rg = shutil.which("rg")
if rg:
    assert agent._grep_rg(rg, root, "needle", False, False, True, 500, 400, stop) == [], "rg: killed"
if agent._grep_kind():
    assert agent._grep_grep(root, "needle", False, False, True, 500, 400, stop) in ([], None), "grep: killed"
r = agent.op_grep({{"job": 5, "path": root, "pattern": "needle"}})
assert r["stopped"] is False and len(r["hits"]) == 2, r
assert agent._searching[0] == 5
r = agent.op_grep({{"job": 4, "path": root, "pattern": "needle"}})
assert r["stopped"] is True and agent._searching[0] == 5, "an older one started late: stopped at once"
agent.op_grep_stop({{"job": 4}})
assert not agent._searching[1].is_set(), "the stop of another leaves it"
agent.op_grep_stop({{"job": 5}})
assert agent._searching[1].is_set(), "its own stop"
print("agent ok")
"#
        );
        let out = Command::new(crate::pty::tests::python()).args(["-c", &code]).stdin(Stdio::null()).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("agent ok"), "{}", String::from_utf8_lossy(&out.stderr));
        drop(conn);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&data);
    }

    /// A search's lines are handed on as found, before its answer (a big
    /// folder's showed nothing till its end): here, through a Conn, and by
    /// the agent each way it searches; all of them, none past the limit.
    /// The folders Files leaves out are left out; the agent's Python reads
    /// a fuzzy word on a long line in one pass, and GNU grep gets \d as
    /// [0-9].
    #[test]
    fn a_search_shows_what_it_found_so_far() {
        let d = std::env::temp_dir().join(format!("weft-grep-found-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for i in 0..30 {
            let sub = d.join(format!("d{i}"));
            std::fs::create_dir_all(&sub).unwrap();
            std::fs::write(sub.join("f.txt"), format!("needle {i}\nhay\nneedle again {i}\n")).unwrap();
        }
        for skip in [".venv", "venv", "build", "dist", ".cache", ".tox"] {
            std::fs::create_dir_all(d.join(skip)).unwrap();
            std::fs::write(d.join(skip).join("s.txt"), "needle skipped\n").unwrap();
        }
        let root = d.display().to_string().replace('\\', "/");
        // Here: every line handed on, each once.
        for limit in [500, 7] {
            let all = Arc::new(Mutex::new(Vec::new()));
            let into = all.clone();
            let found: Mutex<Box<dyn FnMut(Vec<Value>) + Send>> = Mutex::new(Box::new(move |h| into.lock().unwrap().extend(h)));
            let v = local_grep(&root, "needle", false, false, true, false, None, limit, 400, &AtomicBool::new(false), Some(&found)).unwrap();
            let hits = v["hits"].as_array().unwrap();
            assert_eq!(hits.len(), 60.min(limit), "the skipped folders left out: {hits:?}");
            let mut handed: Vec<String> = all.lock().unwrap().iter().map(|h| h.to_string()).collect();
            let mut answered: Vec<String> = hits.iter().map(|h| h.to_string()).collect();
            handed.sort();
            answered.sort();
            assert_eq!(handed, answered, "limit {limit}");
        }
        // What git ignores searched: those folders too (a build folder git
        // keeps is no build output).
        let v = local_grep(&root, "needle", false, false, true, true, None, 500, 400, &AtomicBool::new(false), None).unwrap();
        assert_eq!(v["hits"].as_array().unwrap().len(), 66);
        // The first line handed on at once, not with the answer: a file
        // found, then a long read (a stop at the first line handed on).
        {
            let stop = Arc::new(AtomicBool::new(false));
            let s2 = stop.clone();
            let found: Mutex<Box<dyn FnMut(Vec<Value>) + Send>> = Mutex::new(Box::new(move |_| s2.store(true, Ordering::Relaxed)));
            let v = local_grep(&root, "needle", false, false, true, false, None, 500, 400, &stop, Some(&found)).unwrap();
            assert!(v["stopped"] == true && v["hits"].as_array().unwrap().len() < 60, "handed on before the end: {}", v["hits"].as_array().unwrap().len());
        }
        // Through a Conn: the lines before the answer, with its id.
        let data = std::env::temp_dir().join(format!("weft-grep-found-data-{}", std::process::id()));
        let mut conn = Conn::open(Profile::local(), &DataDir::at(data.clone()), || {}, None);
        let id = conn.request_value(json!({"op": "grep", "job": 1, "path": root, "pattern": "needle", "hidden": true, "ignored": false}));
        let (mut parts, mut answer) = (0, None);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while answer.is_none() && std::time::Instant::now() < end {
            for r in conn.poll() {
                assert_eq!(r["id"].as_u64(), Some(id));
                if r["partial"] == true {
                    assert!(answer.is_none(), "after the answer");
                    parts += r["hits"].as_array().unwrap().len();
                } else {
                    answer = Some(r);
                }
            }
            thread::sleep(std::time::Duration::from_millis(10));
        }
        let answer = answer.expect("answered");
        assert_eq!((parts, answer["hits"].as_array().unwrap().len()), (60, 60));

        // The agent: each way, what it sends (send) before its answer.
        let agent_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote").replace('\\', "/");
        let code = format!(
            r#"
import sys, time, shutil
sys.dont_write_bytecode = True
sys.path.insert(0, {agent_dir:?})
import agent
root = {root:?}
sent = []
agent.send = sent.append
which = shutil.which
for blocked in ("", "rg", "rg grep"):
    if blocked == "" and not which("rg") or blocked == "rg" and not agent._grep_kind():
        continue
    shutil.which = lambda n, *a: None if n in blocked.split() else which(n, *a)
    for limit in (500, 7):
        del sent[:]
        r = agent.op_grep({{"id": 9, "job": 1, "path": root, "pattern": "needle", "hidden": True, "ignored": False, "limit": limit}})
        assert all(m["id"] == 9 and m["partial"] is True for m in sent), sent
        handed = sorted(map(repr, sum((m["hits"] for m in sent), [])))
        assert len(r["hits"]) == min(60, limit) and handed == sorted(map(repr, r["hits"])), (blocked, limit, len(handed), r)
    # No id (a test's, an old weft's): nothing before the answer.
    del sent[:]
    r = agent.op_grep({{"job": 1, "path": root, "pattern": "needle", "hidden": True}})
    assert sent == [] and len(r["hits"]) == 66, (sent, len(r["hits"]))
shutil.which = which
# The first at once; one found within 0.3 s of it sent by the timer, no
# more found after it (a long read with none).
del sent[:]
f = agent._Found(3)
f.add([["a", 1, "x"]])
f.add([["b", 1, "x"]])
assert len(sent) == 1, sent
time.sleep(0.8)
assert len(sent) == 2, sent
f.close()
assert len(sent) == 2 and not f.new
# A fuzzy word's letters on a long line without its last: one pass (as one
# regex Python tried every way).
long = "a" * 3000 + "b" * 3000 + "c" * 3000
search = agent._in_turn("a.*b.*c.*d.*e.*f.*g", 0)
t = time.time()
assert not search(long) and search("xaybzc d e f g")
assert time.time() - t < 1, time.time() - t
assert agent._in_turn("abc", 0) is None, "one piece: one regex"
assert agent._ere_gnu(r"\d+[\d]\D\b\.") == r"[^[:space:]]+[\d].\.", agent._ere_gnu(r"\d+[\d]\D\b\.")
assert agent._ere_lacks(r"\s\w\b\d", True) == "" and agent._ere_lacks(r"\s", False) == r"\s"
assert agent._ere_lacks(r"[\d]", True) == r"\ in brackets" and agent._ere_lacks("[[:digit:]]x", True) == ""
# What grep reads otherwise, never searched by it (it lost lines).
for p in (r"foo\b{{end}}", r"x\B{{2}}", r"[\]]", r"[\-a]", "[[a-z]]", "[a-z&&[^aeiou]]", "[a--b]", "[a~~b]"):
    assert agent._ere_lacks(p, True), p
assert agent._ere_lacks("[]a]x[^]b][[:alpha:]-]", True) == ""
# Rust's regex, where Python's re searches: read as Rust reads it, or
# wider (weft matches each line again). Each line was not found.
import re, os, tempfile
for p, line in ((r"\<main\>", "int main(void)"), (r"\bmain\b{{end}}", "main("), ("[a-z&&[^m]]", "k"), ("[[a-z]x]", "a"),
                ("(?<n>ab)c", "abc"), (r"\x{{41}}B", "AB"), (r"\p{{L}}\d", "é1"), ("a(?i)B", "ab"), (r"end\z", "the end"),
                ("a(?x) b c # c", "abc"), ("(a(?x) b) c", "ab c"), ("[[:^alpha:]]", "1"), ("[:alpha:]", "h"), ("a**b", "aab"), ("a*+a", "aa"), ("x{{2}}*y", "y"),
                ("(?x)a(?-x) b", "a b"), ("a(?x:(?-x) b)", "a b"), ("(?x) foo # [note\n bar", "foobar"), ("(?x) a {{ 2 }}", "aa"),
                ("[a[:b]c:]", "b"), ("(?P<a.b>x)", "x"), (r"caf\w\b", "cafe\u0301"), (r"[\w]+$", "e\u0301"),
                (r"\bm\b", "10 m\u00b2"), (r"m\>", "m\u00b2"), (r"\W", "\u00bd"), (r"[^\w]", "\u00b2"), (r"[\W]", "\u00b2"), (r"a\Sb", "a\x1cb"),
                (r"[^\s]", "\x1c"), ("a{{ 2 }}", "aa"), ("(?x)[ a - c ]", "b"), ("(?x)[ ^a ]", "b"), (r"(?x)\p {{L}}", "b"), (r"(?x)\x {{41}}", "A"), ("[a||b]", "b"),
                (r"\b?a", "a"), (r"\b*a", "a"), (r"^\b*a", "a"), (r"a|\b+", "x"), (r"(\b+)", "x"), (r"\<+a", "a"), (r"a+\b??", "a"),
                (r"a+?\b+", "a"), (r"(?x)a+ \b ?? a", "aa"), (r"a+\B+a", "aa"), (r"x+\b+", "x"), (r"\b{{start-half}}+a", "a")):
    assert re.search(agent._rust_re(p), line), (p, agent._rust_re(p))
assert re.fullmatch(agent._rust_re("[[:alpha:]]x"), "qx")
assert not re.search(agent._rust_re("[:alpha:]"), "b"), "Rust's [:alpha:] alone: those letters"
assert not re.search(agent._rust_re("(a(?x) b) c"), "abc"), "(?x) to its group's end"
assert not re.search(agent._rust_re("(?x)a(?-x) b"), "ab"), "(?-x) ends it"
assert agent._rust_re("a+?b") == "a+?b" and agent._rust_re("a{{2,3}}") == "a{{2,3}}"
# A \r asked for as find.rs's asks_cr sees it.
assert agent._asks_cr(r"\r$") and agent._asks_cr(r"\x0de") and agent._asks_cr(r"\u{{d}}") and agent._asks_cr("a\r")
assert not agent._asks_cr(r"\\r") and not agent._asks_cr(r"\x0e") and not agent._asks_cr("ab")
# Lines as rg's: parted at \n alone (a form feed parted them: line 3 was
# said for line 2), the \r of a CRLF line kept only where asked for.
t = tempfile.mkdtemp()
with open(os.path.join(t, "f.txt"), "wb") as f:
    f.write(b"a\x0cb\r\nneedle\r\nlast")
assert [h[1:] for h in agent._grep_python(t, "needle", False, False, 50)] == [[2, "needle"]]
assert [h[1:] for h in agent._grep_python(t, "needle$", False, False, 50)] == [[2, "needle"]]
assert [h[1:] for h in agent._grep_python(t, "needle\\r$", False, False, 50, cr=True)] == [[2, "needle\r"]]
assert [h[1:] for h in agent._grep_python(t, "last", False, False, 50)] == [[3, "last"]]
shutil.rmtree(t)
print("agent ok")
"#
        );
        let out = Command::new(crate::pty::tests::python()).args(["-c", &code]).stdin(Stdio::null()).output().unwrap();
        assert!(String::from_utf8_lossy(&out.stdout).contains("agent ok"), "{}", String::from_utf8_lossy(&out.stderr));
        drop(conn);
        let _ = std::fs::remove_dir_all(&d);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[cfg(windows)]
    #[test]
    fn listing_leaves_out_protected_windows_links() {
        let home = std::env::var("USERPROFILE").unwrap();
        for hidden in [false, true] {
            let v = local_op(&json!({"op": "list", "path": home, "hidden": hidden}));
            let names: Vec<&str> = v["entries"].as_array().unwrap().iter().map(|e| e["n"].as_str().unwrap()).collect();
            for link in ["My Documents", "Application Data", "Local Settings", "NetHood"] {
                assert!(!names.contains(&link), "{link} listed (hidden={hidden})");
            }
            assert!(names.contains(&"Documents"), "{names:?}");
        }
        let v = local_op(&json!({"op": "list", "path": home, "hidden": false}));
        assert!(!v["entries"].as_array().unwrap().iter().any(|e| e["n"] == "NTUSER.DAT"));
    }

    #[test]
    fn bootstrap_commands_survive_any_argv_parser() {
        for cmd in [remote_shell_command(Some("/tmp/a b")), agent_command()] {
            assert!(!cmd.contains('"') && !cmd.contains('\\'), "{cmd}");
            let inner = cmd.strip_prefix("exec sh -c '").unwrap().strip_suffix('\'').unwrap();
            assert!(!inner.contains('\''));
        }
    }

    /// Windows ConPTY cuts command lines around 8 KB, and the ssh argv also
    /// carries the target and options.
    #[test]
    fn bootstrap_fits_the_command_line() {
        // What the app knows the no-decoder host by: in what sh prints, not
        // in the command's own text (Windows PowerShell 5.1 prints that
        // back when it refuses it, and it was taken for weft's command run).
        assert!(PLAIN_SHELL.replace("$()", "").contains(NO_DECODER_SAID) && NO_DECODER.replace("$()", "").contains(NO_DECODER_SAID));
        for cmd in [remote_shell_command(None), remote_shell_command_with(None, Some("fish"))] {
            assert!(!cmd.contains(NO_DECODER_SAID), "the words are not in the command itself");
        }
        assert!(SHELL_UNPACK.starts_with(r#"printf '\033]7777;{"t":"sh"}\007'; "#), "it says it runs before anything else");
        // The boot section runs in the unpacker's shell: it must not set the
        // names the unpacker keeps (the bundle in WB once had the bash
        // integration read back empty).
        for name in ["W", "WB", "D", "B", "S", "BT", "t", "z", "d", "sect"] {
            let set = [format!("; {name}="), format!(" {name}=$"), format!("{name}() {{")];
            assert!(!set.iter().any(|s| SHELL_BOOT.contains(s.as_str())), "the boot section sets {name}, the unpacker's");
        }
        let n = remote_shell_command(Some("/home/someone/projects/a long directory name")).len();
        println!("remote shell command: {n} bytes");
        assert!(n < 7000, "{n} bytes");
        // With a shell chosen by its path too.
        let n = remote_shell_command_with(Some("/home/someone/projects/a long directory name"), Some("/opt/homebrew/Cellar/fish/3.7.1/bin/fish")).len();
        println!("with a chosen shell: {n} bytes");
        assert!(n < 7000, "with a chosen shell: {n} bytes");
    }

    /// cmd's and PowerShell's refusal of `exec`, in the languages' own
    /// quotes; not weft's own command or a word that has exec in it.
    #[test]
    fn a_refusal_of_exec_is_told_in_any_language() {
        for said in [
            "'exec' is not recognized as an internal or external command,",
            "'exec'은(는) 내부 또는 외부 명령, 실행할 수 있는 프로그램, 또는",
            "Der Befehl \"exec\" ist entweder falsch geschrieben oder",
            "Die Benennung \"exec\" wurde nicht als Name eines Cmdlet",
            "Příkaz „exec“ nebyl nalezen",
            "exec : The term 'exec' is not recognized as the name of a cmdlet",
            // French: a no-break space inside « ».
            "Le terme «\u{a0}exec\u{a0}» n'est pas reconnu comme nom d'applet de commande",
            "« exec » n'est pas reconnu",
        ] {
            assert!(says_exec_unknown(said), "{said}");
        }
        for said in ["exec sh -c 'printf hi'", "executable not found", "sh: exec: line 1: no such file", "\"execute\""] {
            assert!(!says_exec_unknown(said), "{said}");
        }
    }

    /// Each shell's integration is cut out of the bundle intact.
    #[test]
    fn bundle_sections_are_intact() {
        let b = integration_bundle();
        let sect = |name: &str| -> String {
            let mut out = String::new();
            let mut on = false;
            for l in b.lines() {
                if l == format!("#@{name}") {
                    on = true;
                    continue;
                }
                if l.starts_with("#@") {
                    on = false;
                }
                if on {
                    out.push_str(l);
                    out.push('\n');
                }
            }
            out
        };
        for (name, src) in [("boot", SHELL_BOOT), ("bash", BASH_SH), ("zsh", ZSH_ZSH), ("fish", FISH_FISH), ("pwsh", PWSH_PS1), ("sh", SH_SH)] {
            assert_eq!(sect(name), strip_comments(src), "{name}");
            assert!(!src.lines().any(|l| l.starts_with("#@")), "{name} must not contain section markers");
        }
        assert!(ZSH_ZSH.contains("precmd_functions") && ZSH_ZSH.contains("preexec_functions"));
        assert!(FISH_FISH.contains("fish_preexec") && FISH_FISH.contains("fish_prompt"));
        // bash's helpers need no Python on the host (wls is listed by the
        // agent, wtable split by weft), nor base64 for their events.
        let bash = strip_comments(BASH_SH);
        assert!(!bash.contains("python") && !bash.contains("__weft_py"), "no shell-side Python");
        assert!(!bash.lines().any(|l| l.contains("__weft_ev") && l.contains("base64")), "events as plain JSON");
    }

    /// A Windows host's terminal and agent commands: PowerShell, from cmd
    /// or PowerShell alike, saying it started, in the folder asked, with
    /// weft's integration; the agent finding Python by the same list and
    /// saying the same when there is none (but `where python`). 0.10.5's
    /// "plain" is a Windows host. Its folders are Windows' paths.
    #[test]
    fn windows_hosts_get_powershell() {
        let decode = |cmd: &str| -> String {
            let b64 = cmd.rsplit(' ').next().unwrap();
            let bytes = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
            String::from_utf16(&bytes.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).unwrap()
        };
        let term = windows_shell_command(Some("/C:/Users/me/it's"));
        assert!(term.starts_with("powershell -NoLogo -NoExit -EncodedCommand "));
        let script = decode(&term);
        assert!(script.contains("]7777;{\"t\":\"shell\""), "it says it started");
        assert!(script.contains("Set-Location -LiteralPath 'C:/Users/me/it''s'"), "in the folder: {script}");
        assert!(script.contains("133;A") && script.contains("]7;file://"), "weft's integration");
        let agent = decode(&windows_agent_command_of(&["py".into(), "C:/Python3*/python.exe".into()]));
        assert!(agent.contains(&format!("FromBase64String('{}')", b64("py\nC:/Python3*/python.exe"))));
        assert!(agent.contains(NO_PYTHON) && agent.contains("where python") && agent.contains("Python on remote hosts"));
        assert_eq!(windows_path("/C:/Users/me"), "C:/Users/me");
        assert_eq!(windows_path("/c/Users/me"), "c:/Users/me");
        assert_eq!(windows_path("/d"), "d:/");
        assert_eq!(windows_path("C:/x"), "C:/x");
        // The kinds of shell, kept; 0.10.5's plain read as Windows.
        let old: Profile = serde_json::from_str(r#"{"name": "w", "kind": "ssh", "target": "u@w", "plain": true}"#).unwrap();
        assert_eq!(old.remote_shell(), RemoteShell::Windows);
        assert!(old.pty_argv(None, false).last().unwrap().starts_with("powershell "), "its terminal is PowerShell");
        assert!(old.agent_argv(false).unwrap().last().unwrap().starts_with("powershell "), "and its agent");
        assert!(old.serial_argv("COM3", 9600, false).is_empty(), "no serial bridge (termios)");
        assert_eq!(old.cd_command("/C:/x y"), "Set-Location -LiteralPath 'C:/x y'");
        // Each shell's cd and quotes; this PC's by its program.
        assert_eq!(ShellLang::Posix.cd("/a b/it's"), r"cd -- '/a b/it'\''s'");
        assert_eq!(ShellLang::Posix.quote("/tmp/$x*"), "'/tmp/$x*'");
        assert_eq!(ShellLang::Posix.quote("/usr/lib"), "/usr/lib");
        assert_eq!(ShellLang::PowerShell { remote_windows: false }.quote("C:/$x"), "'C:/$x'");
        assert_eq!(ShellLang::Cmd.cd("C:/a b"), "cd /d \"C:/a b\"");
        assert_eq!(ShellLang::Cmd.quote("C:/a&b"), "\"C:/a&b\"");
        assert_eq!(ShellLang::Nu.cd(r#"C:\a "b""#), r#"cd "C:\\a \"b\"""#);
        assert_eq!(ShellLang::of_local("C:/Windows/System32/cmd.exe"), ShellLang::Cmd);
        assert_eq!(ShellLang::of_local("nu"), ShellLang::Nu);
        assert_eq!(ShellLang::of_local("pwsh.exe"), ShellLang::PowerShell { remote_windows: false });
        assert_eq!(ShellLang::of_local("/bin/sh"), ShellLang::Posix);
        // PowerShell's other single quotes are doubled too (C:/Bob’s ended
        // the string at ’); a Windows host's /C:/… is C:/… in a path too.
        let ps = ShellLang::PowerShell { remote_windows: false };
        assert_eq!(ps.quote("C:/Bob’s"), "'C:/Bob’’s'");
        assert_eq!(ps.cd("C:/it's"), "Set-Location -LiteralPath 'C:/it''s'");
        assert_eq!(ShellLang::PowerShell { remote_windows: true }.quote("/C:/Users/x"), "C:/Users/x");
        // cmd: a / unquoted is a switch (dir C:/Users).
        assert_eq!(ShellLang::Cmd.quote("C:/Users"), "\"C:/Users\"");
        assert_eq!(ShellLang::Cmd.quote("notes.txt"), "notes.txt");
        // By the name the boot says: nu and pwsh have their own.
        assert_eq!(ShellLang::of_started("nu"), ShellLang::Nu);
        assert_eq!(ShellLang::of_started("/usr/bin/pwsh"), ShellLang::PowerShell { remote_windows: false });
        assert_eq!(ShellLang::of_started("fish"), ShellLang::Posix);
        assert_eq!(ShellLang::Nu.cd("/home/u/it's"), "cd \"/home/u/it's\"", "no --: nu has no such flag");
        let saved = serde_json::to_string(&{
            let mut p = old.clone();
            p.set_remote_shell(RemoteShell::Windows);
            p
        })
        .unwrap();
        assert!(saved.contains("\"shell\":\"windows\"") && !saved.contains("plain"), "{saved}");
        let mut other = Profile::ssh("u@h");
        assert_eq!(other.remote_shell(), RemoteShell::Posix);
        assert!(!serde_json::to_string(&other).unwrap().contains("shell"), "POSIX is not written");
        other.set_remote_shell(RemoteShell::Other);
        assert_eq!(other.pty_argv(None, false).last().unwrap(), "u@h", "a plain ssh");
    }

    /// What weft puts on a command line stays well under the limits there:
    /// Windows' console (ConPTY) takes about 8 KB, cmd 8191 characters.
    /// (The agent itself goes through ssh's stdin, any size: a pipe's
    /// buffer only says how much at once.)
    #[test]
    fn the_commands_fit_a_command_line() {
        let long_cwd = "/home/someone/a/fairly/long/path/to/a/project/folder/with/more/in/it";
        for (what, cmd) in [
            ("POSIX terminal", remote_shell_command(Some(long_cwd))),
            ("POSIX agent", agent_command()),
            ("Windows terminal", windows_shell_command(Some(long_cwd))),
            ("Windows agent", windows_agent_command()),
            ("serial bridge", serial_command("/dev/ttyUSB0", 115200)),
        ] {
            assert!(cmd.len() < 8000, "{what}: {} bytes", cmd.len());
        }
    }

    /// weft's bash reads a login shell's startup files as bash does: the
    /// system's (/etc/profile) first, then the first of ~/.bash_profile,
    /// ~/.bash_login and ~/.profile; ~/.bash_logout as it ends (issue #5:
    /// a server whose /etc/profile.d loads ~/.bashrc got none of it).
    #[test]
    fn bash_reads_a_login_shells_files() {
        use std::io::Write;
        let bash = if cfg!(windows) { PathBuf::from("C:/Program Files/Git/bin/bash.exe") } else { which("bash").unwrap_or_default() };
        if !bash.is_file() {
            return;
        }
        let slash = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
        let dir = std::env::temp_dir().join(format!("weft-login-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let home = dir.join("home");
        std::fs::create_dir_all(&home).unwrap();
        // In place of /etc/profile: a system's that loads ~/.bashrc.
        let etc = dir.join("profile");
        std::fs::write(&etc, "SYS=1\n[ -r ~/.bashrc ] && . ~/.bashrc\n").unwrap();
        std::fs::write(home.join(".bashrc"), "RC=1\n").unwrap();
        std::fs::write(home.join(".bash_logout"), "echo bye > \"$HOME/logged-out\"\n").unwrap();
        let rc = dir.join("rc");
        std::fs::write(&rc, BASH_SH.replace("/etc/profile", &slash(&etc))).unwrap();
        let got = || {
            let mut child = std::process::Command::new(&bash)
                .args(["--rcfile", &slash(&rc), "-i"])
                .env("HOME", slash(&home))
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .stderr(std::process::Stdio::null())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(b"echo \"got SYS=$SYS RC=$RC P=$P L=$L Q=$Q\"; exit\n").unwrap();
            let out = String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).to_string();
            out.lines().find(|l| l.starts_with("got ")).unwrap_or_default().to_string()
        };
        // No startup file of the user's: the system's, and the ~/.bashrc it loads.
        assert_eq!(got(), "got SYS=1 RC=1 P= L= Q=");
        assert!(home.join("logged-out").is_file(), "~/.bash_logout as it ended");
        // The user's: the first that is there, only.
        std::fs::write(home.join(".bash_login"), "L=1\n").unwrap();
        std::fs::write(home.join(".profile"), "Q=1\n").unwrap();
        assert_eq!(got(), "got SYS=1 RC=1 P= L=1 Q=");
        std::fs::write(home.join(".bash_profile"), "P=1\n").unwrap();
        assert_eq!(got(), "got SYS=1 RC=1 P=1 L= Q=");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The agent's parts for a Windows host, run here on Windows' Python:
    /// search with no grep, processes, memory and disk.
    #[test]
    #[cfg(windows)]
    fn the_agent_runs_on_windows() {
        let Some(py) = which("python.exe").filter(|p| !p.display().to_string().contains("WindowsApps")) else { return };
        let dir = std::env::temp_dir().join(format!("weft-win-agent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::create_dir_all(dir.join(".hidden")).unwrap();
        std::fs::write(dir.join("src").join("a.txt"), "one\nTwo needle\nthree\n").unwrap();
        std::fs::write(dir.join(".hidden").join("b.txt"), "needle\n").unwrap();
        std::fs::write(dir.join("bin.dat"), b"needle\0\x01").unwrap();
        let probe = format!(
            r#"
import json, os, sys
src = open(r'{agent}', encoding='utf-8').read().replace('\nmain()\n', '\n')
g = {{'__name__': 'agent'}}
exec(compile(src, 'agent.py', 'exec'), g)
hits = g['_grep_python'](r'{dir}', 'NEEDLE', True, False, 50)
procs = g['op_procs']({{}})['procs']
mine = [p for p in procs if p[0] == os.getpid()]
s = g['op_sys']({{'path': r'{dir}'}})
print(json.dumps({{'hits': hits, 'mine': mine, 'sys': s, 'path': g['_path']('/C:/Windows')}}))
"#,
            agent = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py"),
            dir = dir.display()
        );
        let out = Command::new(py).args(["-c", &probe]).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let v: Value = serde_json::from_slice(&out.stdout).unwrap();
        let hits = v["hits"].as_array().unwrap();
        assert_eq!(hits.len(), 1, "one hit: not in .hidden, not in a binary file: {hits:?}");
        assert!(hits[0][0].as_str().unwrap().ends_with("a.txt") && hits[0][1] == 2 && hits[0][2] == "Two needle");
        let mine = v["mine"].as_array().unwrap();
        assert_eq!(mine.len(), 1, "its own process among them");
        assert!(mine[0][6].as_str().unwrap().to_lowercase().contains("python"), "{mine:?}");
        assert!(v["sys"]["mem_total"].as_u64().unwrap_or(0) > 0 && v["sys"]["disk_total"].as_u64().unwrap_or(0) > 0, "{}", v["sys"]);
        assert_eq!(v["path"].as_str().unwrap().to_lowercase(), "c:\\windows");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Host names in ~/.ssh/config, quoted ones without their quotes.
    #[test]
    fn ssh_config_host_names() {
        let text = "Host pi  \"54:22008__FUSE_TEST_r8\" *.lan\n  HostName 10.0.0.2\nhost=other\nHost \"my board\"\nHost !bad\nMatch all\n";
        assert_eq!(ssh_config_hosts_in(text), vec!["pi", "54:22008__FUSE_TEST_r8", "other", "my board"]);
    }

    /// One host on two ports is two profiles, each running ssh with its own
    /// port. (Both got the first one's: the profile was named by the host
    /// alone, and the second found the first's name.)
    #[test]
    fn one_host_on_two_ports_is_two_profiles() {
        let args = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(ssh_name("u@h", &[]), "u@h");
        assert_eq!(ssh_name("u@h", &args(&["-p", "22024"])), "u@h:22024");
        assert_eq!(ssh_name("u@h", &args(&["-p22008"])), "u@h:22008");
        assert_eq!(ssh_name("u@h", &args(&["-i", "key", "-p", "2"])), "u@h:2 -i key");
        let mut profiles = vec![Profile { name: "local".into(), kind: HostKind::Local }];
        let a = connect_profile(&mut profiles, "u@10.20.20.54 -p 22008");
        let b = connect_profile(&mut profiles, "u@10.20.20.54 -p 22024");
        assert_eq!((a.as_str(), b.as_str()), ("u@10.20.20.54:22008", "u@10.20.20.54:22024"));
        let port = |name: &str| {
            let p = profiles.iter().find(|p| p.name == name).unwrap();
            let argv = p.pty_argv(None, false);
            argv.iter().position(|a| a == "-p").map(|i| argv[i + 1].clone())
        };
        assert_eq!((port(&a), port(&b)), (Some("22008".into()), Some("22024".into())), "each ssh with its own port");
        // Again: the same profiles, none added; by name too.
        assert_eq!(connect_profile(&mut profiles, "u@10.20.20.54   -p 22024"), b);
        assert_eq!(connect_profile(&mut profiles, "u@10.20.20.54:22008"), a);
        assert_eq!(profiles.len(), 3);
        // A profile made before, named by the host alone, is found by its
        // host and options, under that name.
        let mut old = vec![Profile { name: "u@h".into(), kind: HostKind::Ssh { target: "u@h".into(), args: args(&["-p", "22008"]), x11: false, shell: RemoteShell::Posix, plain: false } }];
        assert_eq!(connect_profile(&mut old, "u@h -p 22008"), "u@h");
        assert_eq!(connect_profile(&mut old, "u@h -p 22024"), "u@h:22024");
        assert_eq!(old.len(), 2);
    }

    #[test]
    fn askpass_answers() {
        let s = || Some("pw".to_string());
        assert!(matches!(askpass_answer("sunghee@192.168.30.85's password: ", s()), AskpassAnswer::Secret(p) if p == "pw"));
        assert!(matches!(askpass_answer("(sunghee@host) Password:", s()), AskpassAnswer::Secret(_)));
        assert!(matches!(
            askpass_answer("Are you sure you want to continue connecting (yes/no/[fingerprint])? ", s()),
            AskpassAnswer::ConfirmHostKey
        ));
        assert!(matches!(askpass_answer("x's password: ", None), AskpassAnswer::Refuse));
    }

    #[test]
    fn password_switches_agent_off_batch_mode() {
        let p = Profile::ssh("u@h -p 2222");
        let keys = p.agent_argv(false).unwrap();
        let pw = p.agent_argv(true).unwrap();
        assert!(keys.contains(&"BatchMode=yes".to_string()));
        assert!(!pw.contains(&"BatchMode=yes".to_string()));
        assert!(pw.contains(&"NumberOfPasswordPrompts=1".to_string()));
        // A link gone quiet ends the agent; the profile's own -o comes first
        // (ssh keeps the first value), so it wins.
        assert!(keys.contains(&"ServerAliveInterval=15".to_string()));
        let mine = Profile::ssh("u@h -o ServerAliveInterval=60").agent_argv(false).unwrap();
        let at = |v: &str| mine.iter().position(|a| a == v).unwrap();
        assert!(at("ServerAliveInterval=60") < at("ServerAliveInterval=15"));
        let env = askpass_env("s3cret");
        assert!(env.iter().all(|(_, v)| !v.contains("s3cret")), "the password is not in ssh's environment");
        assert!(env.iter().any(|(k, _)| k == crate::secret::TICKET_VAR));
    }

    /// weft as ssh's askpass: its full path, but on Windows with a path
    /// not all ASCII (a Korean user name) `.\weft.exe` from its folder, as
    /// Windows' OpenSSH cannot start it by that path.
    #[test]
    fn askpass_is_found_by_windows_openssh() {
        use std::path::{Path, PathBuf};
        let ascii = Path::new(r"C:\Users\kim\AppData\Local\Programs\weft\weft.exe");
        assert_eq!(askpass_program(ascii, true), (ascii.display().to_string(), None));
        let korean = Path::new(r"C:\Users\김\AppData\Local\Programs\weft\weft.exe");
        if cfg!(windows) {
            assert_eq!(askpass_program(korean, true), (r".\weft.exe".to_string(), Some(PathBuf::from(r"C:\Users\김\AppData\Local\Programs\weft"))));
        }
        assert_eq!(askpass_program(korean, false).1, None, "elsewhere its path as it is");
        let unix = Path::new("/home/김/weft/weft");
        assert_eq!(askpass_program(unix, false), ("/home/김/weft/weft".to_string(), None));
        assert_eq!(askpass_dir(&[("SSH_ASKPASS".into(), "/x/weft".into())]), None);
    }

    /// A weft whose program file was deleted or moved while it ran (as
    /// Windows allows) says so, instead of ssh's "CreateProcessW failed".
    #[test]
    fn askpass_gone_is_said() {
        assert_eq!(askpass_ready(&[]), Ok(()), "no password: nothing to start");
        assert_eq!(askpass_ready(&askpass_env("pw")), Ok(()), "this test's own program is there");
        let gone = std::env::temp_dir().join("weft-askpass-gone").join("weft.exe");
        let e = askpass_ready(&[("SSH_ASKPASS".into(), gone.display().to_string())]).unwrap_err();
        assert!(e.contains("no longer there") && e.contains("Start weft again"), "{e}");
        assert_eq!(askpass_ready(&[("SSH_ASKPASS".into(), "weft".into())]), Ok(()), "a name: ssh looks for it");
        assert_eq!(askpass_shown(&[("SSH_ASKPASS".into(), "C:\\w\\weft.exe".into())]).as_deref(), Some("C:\\w\\weft.exe"));
        assert_eq!(askpass_shown(&[]), None);
        assert_eq!(askpass_failed("ssh_askpass: exec(x): No such file", None), None, "not weft's askpass: ssh's words as they are");
        assert_eq!(askpass_failed("echo ssh_askpass: x", Some("w")), None, "only ssh's own line");
        assert_eq!(live_exe("/usr/bin/weft (deleted)".into()), std::path::PathBuf::from("/usr/bin/weft"), "Linux, replaced while it ran");
        assert_eq!(live_exe("/usr/bin/weft".into()), std::path::PathBuf::from("/usr/bin/weft"));
    }

    /// Procs on this PC: the list has this very process, in `ps`-like rows,
    /// and kill ends one.
    #[test]
    fn local_processes_list_and_kill() {
        let v = local_op(&json!({"op": "procs"}));
        assert_eq!(v["ok"], json!(true), "{v}");
        let rows = v["procs"].as_array().unwrap();
        let me = std::process::id() as u64;
        let mine = rows.iter().find(|r| r[0].as_u64() == Some(me)).expect("this process is listed");
        assert_eq!(mine.as_array().unwrap().len(), 7);
        assert!(mine[6].as_str().unwrap().to_lowercase().contains("weft"), "its command line: {mine}");
        assert!(mine[3].is_number() && mine[4].as_f64().unwrap() > 0.0, "cpu and memory: {mine}");
        assert!(mine[5].as_str().unwrap().contains(':'), "time running: {mine}");
        assert_eq!((elapsed(309), elapsed(3723), elapsed(183845)), ("05:09".to_string(), "01:02:03".to_string(), "2-03:04:05".to_string()));

        let mut child = Command::new(crate::pty::tests::python()).args(["-c", "import time; time.sleep(120)"]).spawn().expect("python");
        let k = local_op(&json!({"op": "kill", "pid": child.id(), "sig": "KILL"}));
        assert_eq!(k["ok"], json!(true), "{k}");
        let t = std::time::Instant::now();
        while child.try_wait().unwrap().is_none() {
            assert!(t.elapsed().as_secs() < 10, "the process ended");
            thread::sleep(std::time::Duration::from_millis(50));
        }
        let gone = local_op(&json!({"op": "kill", "pid": 0xFFFF_FFF0u32, "sig": "TERM"}));
        assert_eq!(gone["ok"], json!(false));
    }

    /// A folder with thousands of ignored files is still listed (asking git
    /// about them all at once used to wait for ever).
    #[test]
    fn a_folder_of_thousands_of_ignored_files_is_listed() {
        let dir = std::env::temp_dir().join(format!("weft-ignored-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| Command::new("git").arg("-C").arg(&dir).args(args).output().map(|o| o.status.success()).unwrap_or(false);
        if !git(&["init", "-q"]) {
            eprintln!("no git: skipped");
            return;
        }
        std::fs::write(dir.join(".gitignore"), "*.tmp\n").unwrap();
        for i in 0..4000 {
            std::fs::write(dir.join(format!("a-rather-long-name-for-a-build-product-number-{i:05}.tmp")), "").unwrap();
        }
        std::fs::write(dir.join("kept.txt"), "").unwrap();
        let path = dir.display().to_string().replace('\\', "/");
        let (done, wait) = mpsc::channel();
        thread::spawn(move || {
            let _ = done.send(local_op(&json!({"op": "list", "path": path, "hidden": true, "ignored": false})));
        });
        let v = wait.recv_timeout(std::time::Duration::from_secs(60)).expect("the listing came back");
        // In the folder's own order (the panel sorts): ext4's is not by name.
        let mut names: Vec<&str> = v["entries"].as_array().unwrap().iter().filter_map(|e| e["n"].as_str()).filter(|n| *n != ".git").collect();
        names.sort();
        assert_eq!(names, [".gitignore", "kept.txt"], "the 4000 ignored ones are left out");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same file operations as the remote agent does them (agent.py,
    /// run here by python): what happens, and what is refused, matches
    /// this PC's.
    #[test]
    fn agent_file_operations_match_the_local_ones() {
        let dir = std::env::temp_dir().join(format!("weft-agentops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let script = r#"
import json, os, sys
src = open(sys.argv[1], encoding='utf-8').read().split('\ndef main')[0]
exec(src)
root = sys.argv[2]
at = lambda n: os.path.join(root, n)
def run(op, **req):
    try:
        OPS[op](req)
        return True
    except Exception as e:
        return str(e)
out = {}
out['mkdir'] = run('mkdir', path=at('sub'))
out['mkdir_again'] = run('mkdir', path=at('sub'))
out['create'] = run('create', path=at('sub/a.txt'))
open(at('sub/a.txt'), 'w').write('kept')
out['create_again'] = run('create', path=at('sub/a.txt'))
open(at('sub/b.txt'), 'w').write('other')
out['rename_clash'] = run('rename', **{'from': at('sub/a.txt'), 'to': at('sub/b.txt')})
out['rename'] = run('rename', **{'from': at('sub/a.txt'), 'to': at('sub/c.txt')})
out['rename_dir'] = run('rename', **{'from': at('sub'), 'to': at('moved')})
out['delete_file'] = run('delete', path=at('moved/b.txt'))
out['left'] = sorted(os.listdir(at('moved')))
out['kept'] = open(at('moved/c.txt')).read()
out['delete_dir'] = run('delete', path=at('moved'))
out['gone'] = not os.path.exists(at('moved'))
out['delete_missing'] = run('delete', path=at('nothing'))
out['delete_root'] = run('delete', path=os.path.abspath(os.sep))
out['delete_empty'] = run('delete', path='')
print(json.dumps(out))
"#;
        let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py");
        let out = Command::new(crate::pty::tests::python()).args(["-c", script, agent, &dir.display().to_string()]).output().expect("python");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let v: Value = serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stdout)));
        for done in ["mkdir", "create", "rename", "rename_dir", "delete_file", "delete_dir", "gone"] {
            assert_eq!(v[done], json!(true), "{done}: {v}");
        }
        for refused in ["mkdir_again", "create_again", "delete_missing", "delete_root", "delete_empty"] {
            assert!(v[refused].is_string(), "{refused} is refused: {v}");
        }
        assert!(v["rename_clash"].as_str().unwrap().contains("b.txt already exists"), "{v}");
        assert_eq!(v["left"], json!(["c.txt"]));
        assert_eq!(v["kept"], json!("kept"), "the file that was never to be replaced");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// New folder, new file, rename, delete: what Files asks of this PC.
    #[test]
    fn file_operations() {
        let dir = std::env::temp_dir().join(format!("weft-fileops-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| format!("{}/{n}", dir.display().to_string().replace('\\', "/"));
        let ok = |v: &Value| v["ok"] == json!(true);
        assert!(ok(&local_op(&json!({"op": "mkdir", "path": at("sub")}))));
        assert!(dir.join("sub").is_dir());
        assert!(!ok(&local_op(&json!({"op": "mkdir", "path": at("sub")}))), "it is already there");
        assert!(ok(&local_op(&json!({"op": "create", "path": at("sub/a.txt")}))));
        assert_eq!(std::fs::read(dir.join("sub/a.txt")).unwrap(), b"");
        std::fs::write(dir.join("sub/a.txt"), "kept").unwrap();
        assert!(!ok(&local_op(&json!({"op": "create", "path": at("sub/a.txt")}))), "never over a file that exists");
        assert_eq!(std::fs::read(dir.join("sub/a.txt")).unwrap(), b"kept");
        // Rename; never onto another file.
        std::fs::write(dir.join("sub/b.txt"), "other").unwrap();
        let clash = local_op(&json!({"op": "rename", "from": at("sub/a.txt"), "to": at("sub/b.txt")}));
        assert!(!ok(&clash) && clash["error"].as_str().unwrap().contains("b.txt already exists"), "{clash}");
        assert_eq!(std::fs::read(dir.join("sub/b.txt")).unwrap(), b"other");
        assert!(ok(&local_op(&json!({"op": "rename", "from": at("sub/a.txt"), "to": at("sub/c.txt")}))));
        assert!(!dir.join("sub/a.txt").exists() && std::fs::read(dir.join("sub/c.txt")).unwrap() == b"kept");
        assert!(ok(&local_op(&json!({"op": "rename", "from": at("sub"), "to": at("moved")}))), "a folder too");
        // Delete: a file, then a folder with what is in it; never a root.
        assert!(ok(&local_op(&json!({"op": "delete", "path": at("moved/b.txt")}))));
        assert!(!dir.join("moved/b.txt").exists() && dir.join("moved/c.txt").exists());
        assert!(ok(&local_op(&json!({"op": "delete", "path": at("moved")}))));
        assert!(!dir.join("moved").exists());
        assert!(!ok(&local_op(&json!({"op": "delete", "path": at("gone")}))), "nothing there");
        for root in ["/", "C:/", ""] {
            let r = local_op(&json!({"op": "delete", "path": root}));
            assert!(!ok(&r), "{root:?}: {r}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// stat: a path not there is not there; one that can't be looked at
    /// (no right to its folder) is an error, not a file gone.
    #[cfg(unix)]
    #[test]
    fn a_file_that_cannot_be_looked_at_is_not_gone() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("weft-stat-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("in")).unwrap();
        std::fs::write(dir.join("in/f"), "x").unwrap();
        let stat = |p: &std::path::Path| local_op(&json!({"op": "stat", "path": p.display().to_string()}));
        assert_eq!(stat(&dir.join("none"))["exists"], false);
        std::fs::set_permissions(dir.join("in"), std::fs::Permissions::from_mode(0o000)).unwrap();
        let r = stat(&dir.join("in/f"));
        std::fs::set_permissions(dir.join("in"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        // (root reads it all the same.)
        if r["ok"] == true {
            assert_eq!(r["exists"], true);
        } else {
            assert!(r["error"].as_str().unwrap().to_lowercase().contains("denied"), "{r}");
        }
    }

    /// A device read as a file (/dev/zero: size 0, endless) is refused,
    /// instead of read until memory runs out.
    #[cfg(unix)]
    #[test]
    fn a_device_is_not_read() {
        let r = local_op(&json!({"op": "read", "path": "/dev/zero"}));
        assert_eq!((r["ok"].as_bool(), r["error"].as_str()), (Some(false), Some("not a regular file")));
    }

    /// A panic making an answer is answered as an error: the request isn't
    /// left without one (waiting for good) and the thread goes on.
    #[test]
    fn a_panic_is_answered_as_an_error() {
        let r = local_ops::guarded(|| panic!("bug {}", 7));
        assert_eq!((r["ok"].as_bool(), r["error"].as_str()), (Some(false), Some("internal error: bug 7")));
        assert_eq!(local_ops::guarded(|| json!({"ok": true}))["ok"], true);
    }

    #[test]
    fn local_backend_roundtrip() {
        let dir = std::env::temp_dir().join(format!("weft-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt").display().to_string().replace('\\', "/");
        let w = local_op(&json!({"op": "write", "path": p, "text": "héllo"}));
        assert_eq!(w["ok"], true);
        let r = local_op(&json!({"op": "read", "path": p}));
        assert_eq!(r["text"], "héllo");
        let c = local_op(&json!({"op": "write", "path": p, "text": "x", "expect_mtime": 1.0}));
        assert_eq!(c["conflict"], true);
        let l = local_op(&json!({"op": "list", "path": dir.display().to_string()}));
        assert_eq!(l["entries"][0]["n"], "a.txt");
        let g = local_op(&json!({"op": "grep", "path": dir.display().to_string(), "pattern": "LL", "icase": true}));
        assert_eq!(g["hits"][0][1], 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The file filter's name list: local (Rust) and remote (agent.py) agree,
    /// heavy folders are listed but not descended into, dot files skipped.
    #[test]
    fn tree_lists_names_like_the_agent() {
        let dir = std::env::temp_dir().join(format!("weft-tree-{}", std::process::id()));
        for d in ["src/ui", "node_modules/pkg", ".git"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        for f in ["src/main.rs", "src/ui/view.rs", "node_modules/pkg/index.js", ".env", "README.md"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let root = dir.display().to_string().replace('\\', "/");
        let names = |v: &Value| {
            let mut n: Vec<String> = v["entries"].as_array().unwrap().iter().map(|e| format!("{}{}", e[0].as_str().unwrap(), if e[1].as_bool().unwrap() { "/" } else { "" })).collect();
            n.sort();
            n
        };
        let local = names(&local_op(&json!({"op": "tree", "path": root})));
        assert_eq!(local, ["README.md", "node_modules/", "src/", "src/main.rs", "src/ui/", "src/ui/view.rs"]);
        // The same op in the agent (its functions, without starting the loop).
        let script = format!("import json,sys\nsrc=open(r'{}/remote/agent.py',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(op_tree({{'path': sys.argv[1]}})))", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        if let Ok(out) = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).output() {
            if out.status.success() {
                let v: Value = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(names(&v), local, "agent.py op_tree");
            }
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A folder it may not read (another user's): said, with why, by the
    /// local list and the agent's alike (it was left out, and Files'
    /// search found nothing in it with nothing said); the rest listed.
    #[test]
    fn tree_says_the_folders_it_could_not_read() {
        let dir = std::env::temp_dir().join(format!("weft-tree-unread-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let locked = dir.join("notes").join("run");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("x.log"), "x").unwrap();
        std::fs::write(dir.join("notes").join("a.md"), "a").unwrap();
        // Locked: no one may read it (Windows: denied to Everyone).
        let lock = |on: bool| {
            #[cfg(windows)]
            {
                let d = locked.display().to_string();
                let args: &[&str] = if on { &["/deny", "*S-1-1-0:(RD)"] } else { &["/remove:d", "*S-1-1-0"] };
                let _ = std::process::Command::new("icacls").arg(&d).args(args).output();
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(if on { 0o000 } else { 0o755 }));
            }
        };
        lock(true);
        // (Root reads it anyway: nothing to see then.)
        if std::fs::read_dir(&locked).is_ok() {
            lock(false);
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let root = dir.display().to_string().replace('\\', "/");
        let local = local_op(&json!({"op": "tree", "path": root}));
        let script = format!("import json,sys\nsrc=open(r'{}/remote/agent.py',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(op_tree({{'path': sys.argv[1]}})))", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let out = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).output().expect("python");
        lock(false);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let agent: Value = serde_json::from_slice(&out.stdout).unwrap();
        for (who, v) in [("local", local), ("agent", agent)] {
            assert_eq!(v["unread_n"], 1, "{who}: {v}");
            assert_eq!(v["unread"][0][0], "notes/run", "{who}: {v}");
            assert!(!v["unread"][0][1].as_str().unwrap_or("").is_empty(), "{who}: why: {v}");
            let names: Vec<&str> = v["entries"].as_array().unwrap().iter().filter_map(|e| e[0].as_str()).collect();
            assert!(names.contains(&"notes/a.md") && names.contains(&"notes/run"), "{who}: the rest listed: {names:?}");
        }
    }

    /// The nearest names first: at the limit a folder next to the root is
    /// there however big a deep one is (all of one folder was listed
    /// before the next: works/abc was not found); a link to a folder is
    /// gone into, a link back up is not gone round. Local and agent alike.
    #[test]
    fn tree_lists_the_nearest_first_and_through_links() {
        let dir = std::env::temp_dir().join(format!("weft-tree2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("aaa/b/c/d")).unwrap();
        std::fs::create_dir_all(dir.join("works/abc")).unwrap();
        for n in 0..40 {
            std::fs::write(dir.join(format!("aaa/b/c/d/f{n}.txt")), "x").unwrap();
        }
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(dir.join("works"), dir.join("linked")).unwrap();
            std::os::unix::fs::symlink(&dir, dir.join("works/up")).unwrap();
        }
        let root = dir.display().to_string().replace('\\', "/");
        let names = |v: &Value| v["entries"].as_array().unwrap().iter().map(|e| e[0].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let script = format!("import json,sys\nsrc=open(r'{}/remote/agent.py',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(op_tree({{'path': sys.argv[1], 'max': int(sys.argv[2])}})))", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let agent = |max: usize| -> Option<Value> {
            let out = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).arg(max.to_string()).output().ok()?;
            out.status.success().then(|| serde_json::from_slice(&out.stdout).unwrap())
        };
        for (who, v) in [("local", Some(local_op(&json!({"op": "tree", "path": root, "max": 12})))), ("agent", agent(12))] {
            let Some(v) = v else { continue };
            assert!(v["truncated"].as_bool().unwrap(), "{who}: cut");
            // (Through the link to it, on Unix, if that came first: one real
            // folder is listed once.)
            let n = names(&v);
            assert!(n.contains(&"works/abc".to_string()) || n.contains(&"linked/abc".to_string()), "{who}: the near folder kept: {n:?}");
            // Whatever order the folders are read in: every name nearer
            // than the deepest one kept is kept.
            let all = if who == "local" { names(&local_op(&json!({"op": "tree", "path": root}))) } else { agent(20000).map(|v| names(&v)).unwrap_or_default() };
            let depth = |p: &str| p.matches('/').count();
            let deepest = n.iter().map(|p| depth(p)).max().unwrap_or(0);
            for p in all.iter().filter(|p| depth(p) < deepest) {
                assert!(n.contains(p), "{who}: {p} is nearer than what was kept: {n:?}");
            }
        }
        #[cfg(unix)]
        for (who, v) in [("local", Some(local_op(&json!({"op": "tree", "path": root})))), ("agent", agent(20000))] {
            let Some(v) = v else { continue };
            let n = names(&v);
            // (One real folder listed once: through the link or not.)
            assert!(n.contains(&"linked/abc".to_string()) || n.contains(&"works/abc".to_string()), "{who}: {n:?}");
            assert!(n.contains(&"linked".to_string()) && (n.contains(&"works/up".to_string()) || n.contains(&"linked/up".to_string())), "{who}: the links themselves listed: {n:?}");
            assert!(!v["truncated"].as_bool().unwrap() && n.len() < 100, "{who}: the link back up not gone round: {}", n.len());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// The file filter's names without what git ignores, as Files lists
    /// them: under a folder that is no repository, each repository under
    /// it by its own .gitignore (a nested one's too), an ignored folder
    /// not gone into; local and agent.py alike.
    #[test]
    fn tree_can_leave_out_what_git_ignores() {
        let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().is_ok_and(|o| o.status.success());
        let dir = std::env::temp_dir().join(format!("weft-tree-ignored-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        let inner = repo.join("lib").join("inner");
        std::fs::create_dir_all(repo.join("out").join("deep")).unwrap();
        std::fs::create_dir_all(&inner).unwrap();
        if !git(&repo, &["init", "-q"]) || !git(&inner, &["init", "-q"]) {
            return; // no git here
        }
        std::fs::write(repo.join(".gitignore"), "out/\n*.log\n").unwrap();
        std::fs::write(inner.join(".gitignore"), "secret.txt\n").unwrap();
        for f in ["repo/a.txt", "repo/x.log", "repo/out/deep/f.txt", "repo/lib/b.txt", "repo/lib/y.log", "repo/lib/inner/secret.txt", "repo/lib/inner/kept.txt", "loose.log"] {
            std::fs::write(dir.join(f), "x").unwrap();
        }
        let root = dir.display().to_string().replace('\\', "/");
        let names = |v: &Value| {
            let mut n: Vec<String> = v["entries"].as_array().unwrap().iter().map(|e| e[0].as_str().unwrap().to_string()).collect();
            n.sort();
            n
        };
        let want = ["loose.log", "repo", "repo/a.txt", "repo/lib", "repo/lib/b.txt", "repo/lib/inner", "repo/lib/inner/kept.txt"];
        let kept = names(&local_op(&json!({"op": "tree", "path": root, "ignored": false})));
        assert_eq!(kept, want, "local: git's ignores left out, the nested repository's by its own");
        let all = names(&local_op(&json!({"op": "tree", "path": root})));
        assert!(all.contains(&"repo/out/deep/f.txt".to_string()) && all.contains(&"repo/lib/inner/secret.txt".to_string()), "with them: everything {all:?}");
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py").replace('\\', "/");
        let script = format!("import json,sys\nsrc=open(r'{src}',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(op_tree({{'path': sys.argv[1], 'ignored': False}})))");
        let out = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).output().expect("python");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(names(&serde_json::from_slice(&out.stdout).unwrap()), want, "agent.py the same");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Search leaves out what git ignores when asked to, as Files does:
    /// each repository under the folder by its own .gitignore (a nested
    /// one's too), an ignored folder not read; asked to search it, all of
    /// it. Local (ripgrep's walk) and agent.py with rg, with grep and with
    /// neither alike.
    #[test]
    fn grep_can_leave_out_what_git_ignores() {
        let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().is_ok_and(|o| o.status.success());
        let dir = std::env::temp_dir().join(format!("weft-grep-ignored-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let repo = dir.join("repo");
        let inner = repo.join("lib").join("inner");
        std::fs::create_dir_all(repo.join("out").join("deep")).unwrap();
        std::fs::create_dir_all(&inner).unwrap();
        if !git(&repo, &["init", "-q"]) || !git(&inner, &["init", "-q"]) {
            return; // no git here
        }
        std::fs::write(repo.join(".gitignore"), "out/\n*.log\n").unwrap();
        std::fs::write(inner.join(".gitignore"), "secret.txt\n").unwrap();
        for f in ["repo/a.txt", "repo/x.log", "repo/out/deep/f.txt", "repo/lib/b.txt", "repo/lib/y.log", "repo/lib/inner/secret.txt", "repo/lib/inner/kept.txt", "loose.log"] {
            std::fs::write(dir.join(f), "one\nthe needle\n").unwrap();
        }
        let root = dir.display().to_string().replace('\\', "/");
        let files = |v: &Value| -> Vec<String> {
            let mut n: Vec<String> = v["hits"].as_array().unwrap_or_else(|| panic!("{v}")).iter().map(|h| {
                assert_eq!((h[1].as_u64(), h[2].as_str()), (Some(2), Some("the needle")), "{h}");
                h[0].as_str().unwrap().replace('\\', "/").strip_prefix(&format!("{root}/")).unwrap_or_else(|| panic!("{h} under {root}")).to_string()
            }).collect();
            n.sort();
            n
        };
        let want = ["loose.log", "repo/a.txt", "repo/lib/b.txt", "repo/lib/inner/kept.txt"];
        let every = ["loose.log", "repo/a.txt", "repo/lib/b.txt", "repo/lib/inner/kept.txt", "repo/lib/inner/secret.txt", "repo/lib/y.log", "repo/out/deep/f.txt", "repo/x.log"];
        assert_eq!(files(&local_op(&json!({"op": "grep", "path": root, "pattern": "needle", "ignored": false}))), want, "local");
        assert_eq!(files(&local_op(&json!({"op": "grep", "path": root, "pattern": "needle", "ignored": true}))), every, "local, all of it");
        assert_eq!(files(&local_op(&json!({"op": "grep", "path": root, "pattern": "needle"}))), every, "local, as before when not said");
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py").replace('\\', "/");
        let have = |tool: &str| std::process::Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success());
        // rg (if here), then grep (if here) kept from it, then neither.
        let mut tried = 0;
        for (blocked, runs) in [("", have("rg")), ("rg", have("grep")), ("rg grep", true)] {
            if !runs {
                continue;
            }
            tried += 1;
            for (ignored, expect) in [(false, &want[..]), (true, &every[..])] {
                let script = format!("import json,sys,shutil\nsrc=open(r'{src}',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nw=shutil.which\nshutil.which=lambda n,*a: None if n in sys.argv[2].split() else w(n,*a)\nprint(json.dumps(op_grep({{'path': sys.argv[1], 'pattern': 'needle', 'ignored': {}}})))", if ignored { "True" } else { "False" });
                let out = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).arg(blocked).output().expect("python");
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(files(&serde_json::from_slice(&out.stdout).unwrap()), expect, "agent.py without {blocked:?}, ignored {ignored}");
            }
        }
        assert!(tried > 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// rg or grep with much to say on stderr (a search of / : "Permission
    /// denied" for every folder it can't read) while it finds: the agent
    /// reads both as they come, instead of the two waiting on each other
    /// for good once that pipe is full.
    #[test]
    fn a_search_with_many_errors_ends() {
        let dir = std::env::temp_dir().join(format!("weft-grep-loud-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("f.txt"), "x\n").unwrap();
        let root = dir.display().to_string();
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py").replace('\\', "/");
        // Each search's program, whatever it is asked: 300 KB of errors,
        // then one line found (rg's form, grep's), and "trouble" (2).
        let script = format!(
            r#"import json,sys,subprocess
src=open(r'{src}',encoding='utf-8').read().split('\ndef main')[0]
exec(src)
real=subprocess.Popen
def loud(found):
    code="import sys;sys.stderr.write('denied\\n'*60000);sys.stderr.flush();sys.stdout.write(%r);sys.stdout.flush();sys.exit(2)" % found
    return lambda cmd,*a,**k: real([sys.executable,'-c',code],*a,**k)
subprocess.Popen=loud('f.txt'+chr(0)+'1:x\n')
rg=_grep_rg('rg',sys.argv[1],'x',False,False,True,100,200)
subprocess.Popen=loud('f.txt:1:x\n')
gr=_grep_grep(sys.argv[1],'x',False,False,True,100,200)
print(json.dumps([len(rg),len(gr)]))"#
        );
        let mut child = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().expect("python");
        let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
        while child.try_wait().unwrap().is_none() && std::time::Instant::now() < end {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let ended = child.try_wait().unwrap().is_some();
        if !ended {
            let _ = child.kill();
        }
        let out = child.wait_with_output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(ended, "the search ended");
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "[1, 1]", "{}", String::from_utf8_lossy(&out.stderr));
    }

    /// A fixture file is hidden, is ignored (None: never searched).
    type Kind = Option<(bool, bool)>;

    /// A folder with every kind of file search must tell apart: hidden
    /// (a dot name, in a dot folder), git-ignored (by a repository's
    /// .gitignore, a nested one's, an ignored folder), both, always left
    /// out (node_modules, a binary file), and lines with grep's special
    /// characters, Korean, é, CRLF ends. Each file with whether it is
    /// hidden and whether git ignores it; None: never searched.
    fn search_fixture(tag: &str) -> Option<(PathBuf, Vec<(&'static str, Kind)>)> {
        let git = |dir: &std::path::Path, args: &[&str]| std::process::Command::new("git").arg("-C").arg(dir).args(args).output().is_ok_and(|o| o.status.success());
        let dir = std::env::temp_dir().join(format!("weft-search-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let text = "the needle\nNEEDLE upper\nfoo.bar and fooXbar\n(a+b)*[x] {1} | ^$ \\ end\nC:\\path\\to\n$HOME/x\n\n한글 검색\nCafé É é\nvoid Start(int x);\nstash it\ngit status\n";
        let files: Vec<(&'static str, &str, Kind)> = vec![
            ("a.txt", text, Some((false, false))),
            ("crlf.txt", "needle crlf\r\nend$ test\r\n\r\nCafé\r\n", Some((false, false))),
            (".env", "needle hidden\nfoo.bar\n", Some((true, false))),
            (".hid/b.txt", "needle in hidden dir\n", Some((true, false))),
            ("node_modules/m.js", "needle skipped\n", None),
            ("repo/.gitignore", "out/\n*.log\n.stash/\n", Some((true, false))),
            ("repo/src.txt", "needle src\nfoo.bar\nstash it\n", Some((false, false))),
            ("repo/x.log", "needle log\nCafé\n", Some((false, true))),
            ("repo/out/deep/o.txt", "needle out\n(a+b)*\n", Some((false, true))),
            ("repo/.stash/c.txt", "needle stashed\n", Some((true, true))),
            ("repo/lib/inner/.gitignore", "secret.txt\n", Some((true, false))),
            ("repo/lib/inner/secret.txt", "needle secret\ngit status\n", Some((false, true))),
            ("repo/lib/inner/kept.txt", "needle kept\n한글\n", Some((false, false))),
        ];
        for (f, body, _) in &files {
            let path = dir.join(f);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
        }
        std::fs::write(dir.join("bin.dat"), b"needle\0\x01").unwrap();
        if !git(&dir.join("repo"), &["init", "-q"]) || !git(&dir.join("repo/lib/inner"), &["init", "-q"]) {
            return None; // no git here
        }
        let mut list: Vec<(&'static str, Kind)> = files.iter().map(|(f, _, k)| (*f, *k)).collect();
        list.push(("bin.dat", None));
        Some((dir, list))
    }

    /// Search in files, every way it can be asked: each mode (text, fuzzy,
    /// glob, regex), case, hidden and git-ignored files in or out, finds
    /// the lines weft's own matcher says match, in the files those say,
    /// and nothing else; here (ripgrep's parts) and on a remote host by
    /// agent.py with rg, with grep and with neither alike. The lines as
    /// the Search panel shows them (what a host's grep only narrowed down
    /// matched again, as the app does).
    #[test]
    fn search_finds_the_same_every_way() {
        use crate::find::{MatchMode, Matcher, Target};
        let Some((dir, files)) = search_fixture("matrix") else { return };
        let root = dir.display().to_string().replace('\\', "/");
        let queries: &[(MatchMode, &[&str])] = &[
            (MatchMode::Text, &["needle", "NEEDLE", "foo.bar", "(a+b)*", "C:\\path", "$HOME", "^$", "한글", "é", "end$", "café"]),
            (MatchMode::Regex, &["^needle", "foo\\.bar", "(n|N)eedle [a-z]+$", "^$", "\\{1\\}", "é$", "^(git|stash) ", "Start\\(int", "[[:digit:]]", "\\d", "(?i)needle", "ne+?dle", "\\bstash\\b", "^\\w+\\s\\w+$", "\\sstatus", "[\\d]", "\\D\\d",
                // Rust's own, Python's re read otherwise (lines missed with no rg or grep);
                // a \r asked for: the CRLF lines.
                "\\<stash\\>", "\\bneedle\\b{end}", "[a-z&&[^x]]eedle", "(?<w>ne)edle", "\\x{6E}eedle", "\\p{L}eedle", "a(?i)FE", "\\r$", "crlf\\r$"]),
            (MatchMode::Glob, &["*needle*", "needle", "st?sh*", "*(int*", "*.bar*", "[Cc]af*", "*$", "needle "]),
            (MatchMode::Fuzzy, &["ndl", "gst", "cafe", "한글", "nee crlf", "ndl hid"]),
        ];
        struct Case { mode: MatchMode, q: &'static str, icase: bool, hidden: bool, ignored: bool, m: Matcher }
        let mut cases = Vec::new();
        for (mode, qs) in queries {
            for q in qs.iter() {
                for icase in [true, false] {
                    for hidden in [false, true] {
                        for ignored in [false, true] {
                            let m = Matcher::build(*mode, q, Target::Line, Some(!icase)).unwrap();
                            cases.push(Case { mode: *mode, q, icase, hidden, ignored, m });
                        }
                    }
                }
            }
        }
        // What should be found: every line of the files searched, as the
        // matcher decides (text and regex: its regex, an empty match too).
        let expect = |c: &Case| -> Vec<String> {
            let mut out = Vec::new();
            for (f, kind) in &files {
                let Some((is_hidden, is_ignored)) = kind else { continue };
                if (*is_hidden && !c.hidden) || (*is_ignored && !c.ignored) {
                    continue;
                }
                let body = std::fs::read_to_string(dir.join(f)).unwrap();
                // (A line's \r its own where asked for.)
                let lines: Vec<&str> = if c.m.asks_cr() { body.strip_suffix('\n').unwrap_or(&body).split('\n').collect() } else { body.lines().collect() };
                for (i, line) in lines.into_iter().enumerate() {
                    let hit = match c.m.regex() { Some(re) => re.is_match(line), None => !c.m.find_in(line).is_empty() };
                    if hit {
                        out.push(format!("{f}:{}:{line}", i + 1));
                    }
                }
            }
            out.sort();
            out
        };
        // What the panel shows of a host's answer: every line matched again
        // by weft's matcher (as the app does).
        let shown = |c: &Case, v: &Value| -> Result<Vec<String>, String> {
            let hits = v["hits"].as_array().ok_or_else(|| format!("{v}"))?;
            let mut out: Vec<String> = hits.iter().filter_map(|h| {
                let t = h[2].as_str().unwrap();
                let t = if c.m.asks_cr() { t } else { t.strip_suffix('\r').unwrap_or(t) };
                if !c.m.regex().map_or_else(|| !c.m.find_in(t).is_empty(), |re| re.is_match(t)) {
                    return None;
                }
                let p = h[0].as_str().unwrap().replace('\\', "/");
                Some(format!("{}:{}:{t}", p.strip_prefix(&format!("{root}/")).unwrap_or(&p), h[1]))
            }).collect();
            out.sort();
            Ok(out)
        };
        let request = |c: &Case| {
            let (pattern, regex, icase) = c.m.grep();
            json!({"op": "grep", "path": root, "pattern": pattern, "icase": icase, "regex": regex, "hidden": c.hidden, "ignored": c.ignored,
                   "limit": 10000, "scan": 10000, "line_max": 4000, "match": {"mode": c.mode, "query": c.q, "case": !c.icase}})
        };
        let mut wrong = Vec::new();
        for c in &cases {
            let got = shown(c, &local_op(&request(c)));
            if got.as_ref() != Ok(&expect(c)) {
                wrong.push(format!("local {:?} {:?} icase={} hidden={} ignored={}: {got:?}\n  want {:?}", c.mode, c.q, c.icase, c.hidden, c.ignored, expect(c)));
            }
        }
        // The agent: every case in one Python, with rg, with grep, with neither.
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py").replace('\\', "/");
        let have = |tool: &str| std::process::Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success());
        let reqs: Vec<Value> = cases.iter().map(request).collect();
        let reqs_file = dir.with_extension("json");
        std::fs::write(&reqs_file, serde_json::to_string(&reqs).unwrap()).unwrap();
        // BusyBox's grep (Alpine's), where there is a busybox: as `grep`
        // first on the PATH.
        let busybox = dir.with_extension("bin");
        let _ = std::fs::create_dir_all(&busybox);
        #[cfg(unix)]
        let has_busybox = std::process::Command::new("sh").arg("-c").arg("command -v busybox").output().ok().filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .is_some_and(|b| std::os::unix::fs::symlink(b, busybox.join("grep")).is_ok());
        #[cfg(not(unix))]
        let has_busybox = false;
        for (blocked, runs, path) in [("", have("rg"), None), ("rg", have("grep"), None), ("rg", has_busybox, Some(&busybox)), ("rg grep", true, None)] {
            if !runs {
                continue;
            }
            let blocked_as = if path.is_some() { "rg (BusyBox grep)" } else { blocked };
            let script = format!("import json,sys,shutil\nsrc=open(r'{src}',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nw=shutil.which\nshutil.which=lambda n,*a: None if n in sys.argv[2].split() else w(n,*a)\nout=[]\nfor r in json.load(open(sys.argv[1],encoding='utf-8')):\n    try:\n        out.append(op_grep(r))\n    except Exception as e:\n        out.append({{'error': str(e)}})\nsys.stdout.buffer.write(json.dumps(out).encode('utf-8'))");
            let mut py = std::process::Command::new(crate::pty::tests::python());
            py.arg("-c").arg(&script).arg(&reqs_file).arg(blocked).env("PYTHONIOENCODING", "utf-8");
            if let Some(bin) = path {
                py.env("PATH", format!("{}:{}", bin.display(), std::env::var("PATH").unwrap_or_default()));
            }
            // As a command run by ssh often is: no locale (grep's -i then
            // knew only A-Z), and Python taking it as 3.6 does (names and
            // arguments ASCII: a search for é failed).
            if cfg!(unix) {
                py.env("LC_ALL", "C").env("LANG", "C").env_remove("LC_CTYPE").env("PYTHONUTF8", "0").env("PYTHONCOERCECLOCALE", "0");
            }
            let out = py.output().expect("python");
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let answers: Vec<Value> = serde_json::from_slice(&out.stdout).unwrap();
            for (c, v) in cases.iter().zip(&answers) {
                // How it searched, said: rg with none; else a note why not.
                let via = v["via"].as_str().unwrap_or("");
                let fits = match blocked_as {
                    "" => via == "rg" && v["note"].is_null(),
                    "rg" => (via == "grep" || via == "python") && v["note"].is_string(),
                    _ => via == "python" && v["note"].is_string(),
                };
                if !fits && v["error"].is_null() {
                    wrong.push(format!("agent without {blocked_as:?} {:?} {:?}: searched via {via:?}, note {}", c.mode, c.q, v["note"]));
                }
                let got = shown(c, v);
                if got.as_ref() != Ok(&expect(c)) {
                    wrong.push(format!("agent without {blocked_as:?} {:?} {:?} icase={} hidden={} ignored={}: {got:?}\n  want {:?}", c.mode, c.q, c.icase, c.hidden, c.ignored, expect(c)));
                }
            }
        }
        let _ = std::fs::remove_file(&reqs_file);
        let _ = std::fs::remove_dir_all(&busybox);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(wrong.is_empty(), "{} of {} cases wrong:\n{}", wrong.len(), cases.len(), wrong.join("\n"));
    }

    /// The names typed in Files are looked for in: hidden and git-ignored
    /// names in or out each way, here and by agent.py alike.
    #[test]
    fn tree_follows_hidden_and_ignored_every_way() {
        let Some((dir, files)) = search_fixture("tree") else { return };
        let root = dir.display().to_string().replace('\\', "/");
        let src = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py").replace('\\', "/");
        for hidden in [false, true] {
            for ignored in [false, true] {
                let names = |v: &Value| -> Vec<String> {
                    let mut n: Vec<String> = v["entries"].as_array().unwrap_or_else(|| panic!("{v}")).iter().filter(|e| e[1] == false).map(|e| e[0].as_str().unwrap().to_string()).collect();
                    n.sort();
                    n
                };
                let mut want: Vec<String> = files.iter().filter_map(|(f, kind)| match kind {
                    Some((h, i)) if (hidden || !h) && (ignored || !i) => Some(f.to_string()),
                    // A binary file is listed (only its contents are not searched).
                    None if f.ends_with(".dat") => Some(f.to_string()),
                    _ => None,
                }).collect();
                want.sort();
                let local = names(&local_op(&json!({"op": "tree", "path": root, "hidden": hidden, "ignored": ignored})));
                assert_eq!(local, want, "local, hidden={hidden} ignored={ignored}");
                let script = format!("import json,sys\nsrc=open(r'{src}',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(op_tree({{'path': sys.argv[1], 'hidden': {}, 'ignored': {}}})))", if hidden { "True" } else { "False" }, if ignored { "True" } else { "False" });
                let out = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).output().expect("python");
                assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                assert_eq!(names(&serde_json::from_slice(&out.stdout).unwrap()), want, "agent.py, hidden={hidden} ignored={ignored}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn list_can_leave_out_what_git_ignores() {
        // This repository ignores target/ (where cargo builds).
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..").replace('\\', "/");
        let names = |v: &Value| v["entries"].as_array().unwrap().iter().map(|e| e["n"].as_str().unwrap().to_string()).collect::<Vec<_>>();
        let all = names(&local_op(&json!({"op": "list", "path": root, "ignored": true})));
        let kept = names(&local_op(&json!({"op": "list", "path": root, "ignored": false})));
        assert!(all.contains(&"target".to_string()) && all.contains(&"src".to_string()), "{all:?}");
        if all.len() == kept.len() {
            return; // no git here
        }
        assert!(!kept.contains(&"target".to_string()) && kept.contains(&"src".to_string()), "{kept:?}");
        // The agent the same.
        let script = format!("import json,sys\nsrc=open(r'{root}/remote/agent.py',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\nprint(json.dumps(sorted(e['n'] for e in op_list({{'path': sys.argv[1], 'ignored': False}})['entries'])))");
        if let Ok(out) = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&script).arg(&root).output() {
            if out.status.success() {
                let mut want = kept.clone();
                want.retain(|n| !n.starts_with('.'));
                want.sort();
                let got: Vec<String> = serde_json::from_slice(&out.stdout).unwrap();
                assert_eq!(got, want, "agent.py list without ignored");
            }
        }
    }

    /// The agent and the bridge run on Python 3.6 (RHEL / Rocky 8's
    /// platform-python): nothing newer in their grammar. (Their library
    /// calls are kept to 3.6 by hand: no capture_output, no text=.)
    #[test]
    fn remote_python_stays_3_6() {
        for (name, src) in [("agent.py", AGENT_PY), ("serial.py", SERIAL_PY)] {
            assert!(!src.contains("capture_output") && !src.contains("text=True"), "{name}: 3.7+ subprocess arguments");
            // ast's feature_version is 3.8+; an older Python (Rocky 8's 3.6)
            // compiles it with its own grammar, which is the very check.
            let check = "import ast,sys\nsrc = sys.stdin.buffer.read()\nif sys.version_info >= (3, 8):\n    ast.parse(src, feature_version=(3, 6))\nelse:\n    compile(src, 'agent', 'exec')";
            let Ok(mut child) = Command::new(crate::pty::tests::python()).args(["-c", check]).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn() else { return };
            child.stdin.take().unwrap().write_all(src.as_bytes()).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(out.status.success(), "{name} is not 3.6 grammar: {}", String::from_utf8_lossy(&out.stderr));
        }
    }

    /// The remote bridge run for real on a pseudo-terminal standing for the
    /// device: a long paste reaches the device whole (it was written
    /// without waiting, and the rest dropped), what the device sends comes
    /// as it sent it (shown with CRLF by weft, logged as it came), what is
    /// typed before Ctrl+] goes, and an unplugged device ends it (it read
    /// nothing for good, a core busy).
    #[test]
    #[cfg(unix)]
    fn the_serial_bridge_on_a_device() {
        use std::time::{Duration, Instant};
        if Command::new(crate::pty::tests::python()).arg("-V").output().is_err() {
            return;
        }
        let open = || {
            let (mut master, mut slave) = (0, 0);
            let mut name = [0 as libc::c_char; 128];
            // SAFETY: openpty fills the two descriptors and the name.
            let rc = unsafe { libc::openpty(&mut master, &mut slave, name.as_mut_ptr(), std::ptr::null_mut(), std::ptr::null_mut()) };
            assert_eq!(rc, 0, "a pseudo-terminal");
            // (Not handed on to what other tests start meanwhile: held
            // there too, it would not be unplugged when closed here.)
            for fd in [master, slave] {
                // SAFETY: our descriptors, just opened.
                unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
            }
            // SAFETY: the name is NUL-ended by openpty.
            let name = unsafe { std::ffi::CStr::from_ptr(name.as_ptr()) }.to_string_lossy().into_owned();
            (master, slave, name)
        };
        let read_dev = move |fd: i32, want: usize, secs: u64| {
            let mut got = Vec::new();
            let end = Instant::now() + Duration::from_secs(secs);
            while got.len() < want && Instant::now() < end {
                let mut buf = [0u8; 65536];
                let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
                // SAFETY: plain descriptors and a buffer of ours.
                if unsafe { libc::poll(&mut p, 1, 100) } > 0 {
                    let n = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
                    if n > 0 {
                        got.extend_from_slice(&buf[..n as usize]);
                    }
                }
            }
            got
        };
        let (master, slave, dev) = open();
        // Only the device's side held here (the bridge would see this
        // process holding its end, and ask).
        // SAFETY: our descriptor, closed once.
        unsafe { libc::close(slave) };
        // The device's side as raw as a UART: no echo, no LF made CRLF.
        // SAFETY: termios of our own descriptor.
        unsafe {
            let mut t: libc::termios = std::mem::zeroed();
            libc::tcgetattr(master, &mut t);
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(master, libc::TCSANOW, &t);
        }
        let argv = vec!["sh".to_string(), "-c".to_string(), serial_command(&dev, 115200)];
        let mut pty = crate::pty::Pty::spawn(&argv, None, &[], 100, 30, || {}).unwrap();
        let mut seen = Vec::new();
        let wait_for = |pty: &mut crate::pty::Pty, seen: &mut Vec<u8>, what: &[u8], secs: u64| {
            let end = Instant::now() + Duration::from_secs(secs);
            while Instant::now() < end {
                seen.extend(pty.read());
                if seen.windows(what.len()).any(|w| w == what) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        assert!(wait_for(&mut pty, &mut seen, SERIAL_READY.as_bytes(), 30), "connected: {}", String::from_utf8_lossy(&seen));
        // A long paste, whole.
        let paste: Vec<u8> = (0..65536u32).map(|i| b'a' + (i % 26) as u8).collect();
        // (The device reads as it comes, as a UART does.)
        let n = paste.len();
        let reading = std::thread::spawn(move || read_dev(master, n, 30));
        pty.write(&paste);
        let got = reading.join().unwrap();
        assert_eq!(got.len(), paste.len(), "all of it reached the device");
        assert!(got == paste, "as it was sent");
        // What the device sends: as it sent it.
        // SAFETY: a buffer of ours.
        unsafe { libc::write(master, b"one\ntwo\r\n".as_ptr().cast(), 9) };
        assert!(wait_for(&mut pty, &mut seen, b"one\ntwo\r\n", 10), "a lone LF as it came: {:?}", String::from_utf8_lossy(&seen));
        // Typed before Ctrl+]: sent, then it ends.
        // (The device reads as it comes: from before it is sent.)
        let reading = std::thread::spawn(move || read_dev(master, 3, 10));
        pty.write(b"bye\x1d");
        assert_eq!(reading.join().unwrap(), b"bye", "what came before Ctrl+]");
        assert!(wait_for(&mut pty, &mut seen, b"disconnected", 10), "ended by Ctrl+]");
        // SAFETY: our descriptor, closed once.
        unsafe { libc::close(master) };
        // Unplugged: the bridge ends, not spinning.
        let (master, slave, dev) = open();
        // SAFETY: as above.
        unsafe { libc::close(slave) };
        let argv = vec!["sh".to_string(), "-c".to_string(), serial_command(&dev, 115200)];
        let mut pty = crate::pty::Pty::spawn(&argv, None, &[], 100, 30, || {}).unwrap();
        seen.clear();
        assert!(wait_for(&mut pty, &mut seen, SERIAL_READY.as_bytes(), 30), "connected again");
        // SAFETY: as above.
        unsafe { libc::close(master) };
        assert!(wait_for(&mut pty, &mut seen, b"went away", 10), "unplugged: said so: {}", String::from_utf8_lossy(&seen));
        let end = Instant::now() + Duration::from_secs(10);
        while !pty.exited() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(pty.exited(), "and ended");
    }

    /// Who else has a port open, found by the agent for every port in one
    /// pass over the processes' open files (and by one lsof where there is
    /// one that answers in fields, as on macOS), and by the bridge before
    /// it opens one: the process holding one port, none for the other.
    #[test]
    #[cfg(unix)]
    fn who_holds_a_port_is_found_in_one_pass() {
        if Command::new(crate::pty::tests::python()).arg("-V").output().is_err() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("weft-holders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let strip = |src: &str| src.rsplit_once("\nmain()").map(|(a, _)| a.to_string()).unwrap();
        std::fs::write(dir.join("agent.py"), strip(AGENT_PY)).unwrap();
        std::fs::write(dir.join("serial.py"), strip(SERIAL_PY)).unwrap();
        let check = r#"
import os, pty, subprocess, sys, time
g, b = {}, {}
exec(open(sys.argv[1]).read(), g)
exec(open(sys.argv[2]).read(), b)
ports = []
for _ in range(2):
    m, s = pty.openpty()
    ports.append(os.ttyname(s))
    os.close(s)
held, free = ports
holder = subprocess.Popen(["sleep", "30"], stdin=open(held, "rb"))
time.sleep(0.3)
try:
    got = g["_port_holders"]([held, free])
    assert [h["pid"] for h in got[held]] == [holder.pid] and got[free] == [], got
    assert [int(h[0]) for h in b["holders"](held)] == [holder.pid] and b["holders"](free) == [], "bridge"
    # Where there is an lsof that answers in fields (BusyBox's, Alpine's,
    # lists every file as a table whatever it is asked: the agent uses
    # lsof only where there is no /proc, as on macOS, which has the real one).
    own = subprocess.run(["sh", "-c", "lsof -Fp -p $$"], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, universal_newlines=True).stdout
    if own.startswith("p"):
        got = g["_lsof_holders"]([held, free])
        assert [int(h[0]) for h in got[held]] == [holder.pid] and got[free] == [], got
finally:
    holder.kill()
"#;
        let out = Command::new(crate::pty::tests::python()).args(["-c", check]).arg(dir.join("agent.py")).arg(dir.join("serial.py")).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn serial_bridge_and_command() {
        // The bridge compiles (it runs on the remote host only: no termios here).
        let check = format!("compile(open(r'{}/remote/serial.py', encoding='utf-8').read(), 'serial.py', 'exec')", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        if let Ok(out) = std::process::Command::new(crate::pty::tests::python()).arg("-c").arg(&check).output() {
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        }
        // The command carries it whole, the port quoted; all of it in sh
        // (`exec sh -c '…'` with no quote in it: any login shell runs it).
        let wrapped = serial_command("/dev/tty USB0", 115200);
        assert!(wrapped.starts_with("exec sh -c '") && wrapped.matches('\'').count() == 2, "{wrapped}");
        let b = wrapped.split("B=").nth(1).and_then(|s| s.split(';').next()).unwrap();
        let cmd = String::from_utf8(base64::engine::general_purpose::STANDARD.decode(b).unwrap()).unwrap();
        assert!(cmd.contains("'/dev/tty USB0' 115200"), "{cmd}");
        let b64 = wrapped.split("SRC=").nth(1).and_then(|s| s.split(';').next()).unwrap();
        let gz = base64::engine::general_purpose::STANDARD.decode(b64).unwrap();
        let mut whole = String::new();
        std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&gz[..]), &mut whole).unwrap();
        assert_eq!(whole, SERIAL_PY, "the bridge, whole (gzipped)");
        assert_eq!(wrapped.matches("SRC=").count(), 1, "the bridge is sent once, also for sudo");
        assert!(SERIAL_PY.contains("SUDO_EXIT = 77") && cmd.contains("[ $s = 77 ] && exec sudo"), "sudo when the bridge asks for it");
        assert!(SERIAL_PY.contains(&format!("\"\\x1b[2m{SERIAL_READY}")), "the bridge says it is ready as the logs expect");
        // Through ssh: the target, then the bridge instead of a shell.
        let argv = Profile::ssh("pi").serial_argv("/dev/ttyUSB0", 9600, false);
        assert_eq!(&argv[..3], ["ssh", "-tt", "pi"]);
        assert!(argv[3].starts_with("exec sh -c '") && argv[3].contains("SRC="));
        // A serial host has no agent of its own.
        assert_eq!(Profile { name: "COM3".into(), kind: HostKind::Serial { via: "local".into(), port: "COM3".into(), baud: 115200 } }.agent_argv(false), None);
    }

    #[test]
    fn transfer_ops_copy_a_folder_in_chunks() {
        let dir = std::env::temp_dir().join(format!("weft-xfer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/sub")).unwrap();
        std::fs::create_dir_all(dir.join("src/empty")).unwrap();
        let big: Vec<u8> = (0..10_000u32).map(|i| (i * 7 % 251) as u8).collect();
        std::fs::write(dir.join("src/big.bin"), &big).unwrap();
        std::fs::write(dir.join("src/sub/한글.txt"), "안녕").unwrap();
        std::fs::write(dir.join("src/zero"), "").unwrap();
        let root = dir.display().to_string().replace('\\', "/");
        let op = |v: Value| {
            let r = local_op(&v);
            assert_eq!(r["ok"], true, "{v} -> {r}");
            r
        };
        let walk = op(json!({"op": "walk", "path": format!("{root}/src")}));
        assert_eq!(walk["dir"], true);
        let items: Vec<(String, u64, bool)> = walk["items"].as_array().unwrap().iter().map(|i| (i["p"].as_str().unwrap().to_string(), i["s"].as_u64().unwrap(), i["d"].as_bool().unwrap())).collect();
        let files: Vec<&str> = items.iter().filter(|i| !i.2).map(|i| i.0.as_str()).collect();
        assert_eq!(files, ["big.bin", "zero", "sub/한글.txt"]);
        let dirs: Vec<String> = items.iter().filter(|i| i.2).map(|i| i.0.clone()).collect();
        op(json!({"op": "mkdirs", "root": format!("{root}/dst"), "dirs": dirs}));
        // Every file in 4 KB chunks, into a .weft-part renamed at the end.
        for (rel, size, _) in items.iter().filter(|i| !i.2) {
            let part = format!("{root}/dst/{rel}.weft-part");
            let mut off = 0;
            loop {
                let c = op(json!({"op": "rchunk", "path": format!("{root}/src/{rel}"), "off": off, "len": 4096}));
                op(json!({"op": "wchunk", "path": part, "off": off, "b64": c["b64"]}));
                off += c["n"].as_u64().unwrap();
                if c["eof"] == true {
                    break;
                }
            }
            assert_eq!(off, *size);
            op(json!({"op": "finish", "part": part, "path": format!("{root}/dst/{rel}")}));
        }
        assert_eq!(std::fs::read(dir.join("dst/big.bin")).unwrap(), big);
        assert_eq!(std::fs::read_to_string(dir.join("dst/sub/한글.txt")).unwrap(), "안녕");
        assert_eq!(std::fs::read(dir.join("dst/zero")).unwrap(), b"");
        assert!(dir.join("dst/empty").is_dir());
        assert!(!dir.join("dst/big.bin.weft-part").exists());
        // An aborted part goes away.
        std::fs::write(dir.join("x.weft-part"), "half").unwrap();
        op(json!({"op": "finish", "part": format!("{root}/x.weft-part"), "abort": true}));
        assert!(!dir.join("x.weft-part").exists());
        // The agent walks the same and copies the same, through its functions.
        let script = format!(
            "import json,sys\nsrc=open(r'{}/remote/agent.py',encoding='utf-8').read().split('\\ndef main')[0]\nexec(src)\n\
             r=sys.argv[1]\nw=op_walk({{'path': r+'/src'}})\nop_mkdirs({{'root': r+'/dst2', 'dirs': [i['p'] for i in w['items'] if i['d']]}})\n\
             for i in w['items']:\n    if i['d']: continue\n    off=0\n    while True:\n        c=op_rchunk({{'path': r+'/src/'+i['p'], 'off': off, 'len': 4096}})\n        op_wchunk({{'path': r+'/dst2/'+i['p']+'.weft-part', 'off': off, 'b64': c['b64']}})\n        off+=c['n']\n        if c['eof']: break\n    op_finish({{'part': r+'/dst2/'+i['p']+'.weft-part', 'path': r+'/dst2/'+i['p']}})\n\
             print(json.dumps(w))",
            concat!(env!("CARGO_MANIFEST_DIR"), "/../..")
        );
        if let Ok(out) = std::process::Command::new(crate::pty::tests::python()).env("PYTHONIOENCODING", "utf-8").arg("-c").arg(&script).arg(&root).output() {
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let w: Value = serde_json::from_slice(&out.stdout).unwrap();
            assert_eq!(w["items"], walk["items"], "agent.py op_walk");
            assert_eq!(std::fs::read(dir.join("dst2/big.bin")).unwrap(), big);
            assert_eq!(std::fs::read_to_string(dir.join("dst2/sub/한글.txt")).unwrap(), "안녕");
            assert!(dir.join("dst2/empty").is_dir() && dir.join("dst2/zero").is_file());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// End-to-end checks against a POSIX shell standing in for a remote host
/// (Git Bash on Windows).  Run with `cargo test -- --ignored`.
#[cfg(test)]
mod loopback {
    use super::*;
    use crate::pty::Pty;
    use crate::term::{BlockState, Term, TermEvent};
    use std::time::{Duration, Instant};

    fn bash() -> Option<String> {
        let p = "C:/Program Files/Git/bin/bash.exe";
        if std::path::Path::new(p).is_file() {
            Some(p.into())
        } else {
            which("bash").map(|p| p.display().to_string())
        }
    }

    fn profile() -> Option<Profile> {
        let b = bash()?;
        Some(Profile { name: "loop".into(), kind: HostKind::Custom { pty: vec![b.clone(), "-c".into()], agent: vec![b, "-c".into()], shell: RemoteShell::Posix, plain: false } })
    }

    fn pump(pty: &mut Pty, t: &mut Term, p: &mut vte::Parser, until: impl Fn(&Term) -> bool, secs: u64) -> bool {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            let b = pty.read();
            if !b.is_empty() {
                t.feed(p, &b);
                let r = std::mem::take(&mut t.replies);
                pty.write(&r);
            }
            if until(t) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        false
    }

    /// A command's block time is the command, not the user's prompt: starship
    /// (or oh-my-posh) takes 50-150 ms per prompt and used to be counted in.
    /// Uses the real local PowerShell with the user's profile.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn powershell_block_time_is_the_command_only() {
        let home = std::env::var("USERPROFILE").unwrap();
        let mut pty = Pty::spawn(&local_shell_argv(), Some(&home), &[], 120, 30, || {}).expect("spawn");
        let mut t = Term::new(120, 30);
        let mut p = vte::Parser::new();
        // Read often: the block times are taken when the bytes are parsed.
        let mut pump = |pty: &mut Pty, t: &mut Term, until: &dyn Fn(&Term) -> bool, secs: u64| {
            let end = Instant::now() + Duration::from_secs(secs);
            while Instant::now() < end {
                let b = pty.read();
                if !b.is_empty() {
                    t.feed(&mut p, &b);
                    let r = std::mem::take(&mut t.replies);
                    pty.write(&r);
                }
                if until(t) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            false
        };
        assert!(pump(&mut pty, &mut t, &|t| !t.blocks.is_empty(), 30), "first prompt");
        pump(&mut pty, &mut t, &|_| false, 1);
        let mut times = Vec::new();
        for _ in 0..3 {
            let done = t.blocks.iter().filter(|b| b.duration.is_some()).count();
            pty.write(b"cd .\r");
            assert!(pump(&mut pty, &mut t, &|t| t.blocks.iter().filter(|b| b.duration.is_some()).count() > done, 10), "command finished");
            times.push(t.blocks.iter().rev().find_map(|b| b.duration).unwrap());
            pump(&mut pty, &mut t, &|_| false, 1);
        }
        println!("cd block times: {times:?}");
        assert!(times.iter().all(|d| *d < Duration::from_millis(50)), "{times:?}");
    }

    /// While typing at the PowerShell prompt the cursor sits on the cell
    /// after the last character (the user saw it covering a character).
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn powershell_cursor_follows_typing() {
        let home = std::env::var("USERPROFILE").unwrap();
        let mut pty = Pty::spawn(&local_shell_argv(), Some(&home), &[], 120, 30, || {}).expect("spawn");
        let mut t = Term::new(120, 30);
        let mut p = vte::Parser::new();
        assert!(pump(&mut pty, &mut t, &mut p, |t| !t.blocks.is_empty(), 30), "first prompt");
        pump(&mut pty, &mut t, &mut p, |_| false, 1);
        let typed = "cd ..\\claude-workspace\\";
        let mut report = Vec::new();
        for (n, ch) in typed.chars().enumerate() {
            pty.write(ch.to_string().as_bytes());
            let want: String = typed.chars().take(n + 1).collect();
            pump(&mut pty, &mut t, &mut p, |t| t.screen[t.cy].text().trim_end().ends_with(want.as_str()), 3);
            // Let PSReadLine finish redrawing (prediction text, cursor move).
            pump(&mut pty, &mut t, &mut p, |_| false, 1);
            let row = t.screen[t.cy].text();
            let line = row.trim_end();
            let under = t.screen[t.cy].cells.get(t.cx).map(|c| c.ch).unwrap_or(' ');
            report.push(format!("{:>2} typed={:?} cx={} line_end={} under={:?} line={:?}", n + 1, ch, t.cx, line.chars().count(), under, line));
        }
        for r in &report {
            println!("{r}");
        }
        let last = t.screen[t.cy].text();
        assert!(last.trim_end().ends_with(typed), "{last:?}");
        assert_eq!(t.cx, last.trim_end().chars().count(), "cursor right after the text");
        pty.write(b"\x03");
    }

    /// A local PowerShell (ConPTY) made narrower, wider, taller, shorter:
    /// ConPTY paints its screen again each time, and each block's marks
    /// stay on its prompt and output (they were left below the lines when
    /// the screen grew wider, the text moved up).
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn powershell_blocks_stay_on_their_lines_through_resizes() {
        let home = std::env::var("USERPROFILE").unwrap();
        let (argv, env) = local_shell(LocalShell::Auto);
        let mut pty = Pty::spawn(&argv, Some(&home), &env, 120, 20, || {}).expect("spawn");
        let mut t = Term::new(120, 20);
        t.conpty = true;
        let mut p = vte::Parser::new();
        assert!(pump(&mut pty, &mut t, &mut p, |t| !t.blocks.is_empty(), 30), "first prompt");
        pump(&mut pty, &mut t, &mut p, |_| false, 1);
        for i in 0..4 {
            pty.write(format!("echo ('line{i} ' + ('x' * 70))\r").as_bytes());
            let n = i + 2;
            assert!(pump(&mut pty, &mut t, &mut p, |t| t.blocks.len() >= n && t.blocks.iter().filter(|b| b.end_line.is_some()).count() >= n - 1, 15), "command {i}");
            pump(&mut pty, &mut t, &mut p, |_| false, 1);
        }
        // The prompt's first line (any prompt: its block's first line).
        let prompt_text = t.line(t.blocks[0].prompt_line).unwrap().text().trim_end().to_string();
        for (w, h) in [(60, 20), (120, 20), (90, 12), (140, 30), (50, 8), (120, 25)] {
            t.resize(w, h);
            pty.resize(w as u16, h as u16);
            pump(&mut pty, &mut t, &mut p, |_| false, 2);
            for b in &t.blocks {
                let at = |l: u64| t.line(l).map(|r| r.text().trim_end().to_string()).unwrap_or_default();
                assert_eq!(at(b.prompt_line), prompt_text, "{w}x{h}: block {}'s prompt", b.id);
                if let (Some(o), Some(_)) = (b.out_line, b.end_line) {
                    assert!(at(o).starts_with("line"), "{w}x{h}: block {}'s output: {:?}", b.id, at(o));
                }
            }
        }
        pty.write(b"exit\r");
    }

    /// A shell weft knows nothing about (dash: no OSC 133): prompts and
    /// commands are still found, by guessing.
    #[test]
    #[ignore]
    #[cfg(windows)]
    fn unknown_shell_blocks_are_guessed() {
        let dash = "C:/Program Files/Git/usr/bin/dash.exe";
        if !Path::new(dash).is_file() {
            return;
        }
        let mut pty = Pty::spawn(&[dash.to_string(), "-i".to_string()], None, &[], 80, 24, || {}).expect("spawn");
        let mut t = Term::new(80, 24);
        let mut p = vte::Parser::new();
        let mut wait = |pty: &mut Pty, t: &mut Term, until: &dyn Fn(&Term) -> bool, secs: u64| {
            let end = Instant::now() + Duration::from_secs(secs);
            while Instant::now() < end {
                let b = pty.read();
                if !b.is_empty() {
                    t.feed(&mut p, &b);
                    let r = std::mem::take(&mut t.replies);
                    pty.write(&r);
                }
                t.tick();
                if until(t) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        assert!(wait(&mut pty, &mut t, &|t| !t.blocks.is_empty(), 20), "prompt guessed: {:?}", screen(&t));
        assert!(!t.integrated);
        pty.write(b"echo hi");
        wait(&mut pty, &mut t, &|t| t.screen[t.cy].text().contains("echo hi"), 5);
        t.user_typed();
        t.user_enter();
        pty.write(b"\r");
        assert!(wait(&mut pty, &mut t, &|t| t.blocks.first().map(|b| b.state() == BlockState::Done).unwrap_or(false), 10), "end guessed: {:?}", screen(&t));
        let b = &t.blocks[0];
        assert_eq!(b.command, "echo hi");
        assert!(b.guessed && b.exit.is_none());
        assert_eq!(t.line(b.out_line.unwrap()).unwrap().text().trim_end(), "hi");
        assert_eq!(b.end_line.unwrap() - b.out_line.unwrap(), 1, "one line of output");
        assert_eq!(t.blocks.len(), 2, "and the next prompt");
    }

    fn screen(t: &Term) -> Vec<String> {
        (0..t.rows).map(|y| t.screen[y].text()).filter(|s| !s.is_empty()).collect()
    }

    /// The bootstrap starts the shell named by WEFT_SHELL (normally the login
    /// shell, $SHELL) with its integration; `cmd` runs and its block must end
    /// with `exit` (None: guessed, no code).
    fn login_shell_check(shell: &str, cmd: &str, exit: Option<i32>, integrated: bool) {
        let Some(prof) = profile() else { return };
        if !Path::new(shell).is_file() {
            println!("skip: {shell} not installed");
            return;
        }
        let env = [("WEFT_SHELL".to_string(), shell.to_string())];
        let mut pty = Pty::spawn(&prof.pty_argv(Some("/"), false), None, &env, 100, 30, || {}).unwrap();
        let mut t = Term::new(100, 30);
        let mut p = vte::Parser::new();
        let mut wait = |pty: &mut Pty, t: &mut Term, until: &dyn Fn(&Term) -> bool, secs: u64| {
            let end = Instant::now() + Duration::from_secs(secs);
            while Instant::now() < end {
                let b = pty.read();
                if !b.is_empty() {
                    t.feed(&mut p, &b);
                    let r = std::mem::take(&mut t.replies);
                    pty.write(&r);
                }
                t.tick();
                if until(t) {
                    return true;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            false
        };
        assert!(wait(&mut pty, &mut t, &|t| !t.blocks.is_empty(), 40), "{shell}: no prompt: {:?}", screen(&t));
        assert_eq!(t.integrated, integrated, "{shell}: integration");
        // The bootstrap names the shell and its process (for its directory
        // from outside when it has no integration).
        let named = t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell" && value["pid"].as_u64().is_some()));
        assert!(named, "{shell}: shell/pid event");
        wait(&mut pty, &mut t, &|_| false, 1);
        pty.write(cmd.as_bytes());
        wait(&mut pty, &mut t, &|t| t.screen[t.cy].text().contains(cmd), 5);
        // As the app does: Enter goes through user_enter.
        t.user_typed();
        t.user_enter();
        pty.write(b"\r");
        let done = wait(&mut pty, &mut t, &|t| t.blocks.iter().any(|b| b.command.contains(cmd) && b.state() == BlockState::Done), 20);
        assert!(done, "{shell}: blocks {:?} screen {:?}", t.blocks.iter().map(|b| (&b.command, b.exit)).collect::<Vec<_>>(), screen(&t));
        let b = t.blocks.iter().find(|b| b.command.contains(cmd)).unwrap();
        assert_eq!(b.exit, exit, "{shell}: exit code");
        if integrated {
            assert!(t.cwd.is_some(), "{shell}: OSC 7 cwd");
        }
    }

    /// A local pane with each local shell choice: marks, cwd, exit codes
    /// where the shell has them. (The choices are Windows' shells.)
    #[cfg(windows)]
    fn local_shell_check(choice: LocalShell, cmd: &str, exit: Option<i32>) {
        let (argv, env) = local_shell(choice);
        argv_check(&format!("{choice:?}"), &argv, &env, cmd, exit, true);
    }

    /// A terminal started so has weft's integration: a prompt, a command
    /// with its exit code and output; `here`: started in the repository's
    /// folder, which it reports.
    fn argv_check(choice: &str, argv: &[String], env: &[(String, String)], cmd: &str, exit: Option<i32>, here: bool) {
        if which(&argv[0]).is_none() && !Path::new(&argv[0]).is_file() {
            println!("skip: {} not installed", argv[0]);
            return;
        }
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).canonicalize().unwrap();
        let _turn = crate::pty::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut pty = Pty::spawn(argv, here.then_some(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")), env, 100, 30, || {}).unwrap();
        let mut t = Term::new(100, 30);
        let mut p = vte::Parser::new();
        // zsh takes its integration typed in (as the app does on this event).
        let asked = |t: &Term| t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "inject"));
        pump(&mut pty, &mut t, &mut p, |t| t.integrated || asked(t), 30);
        if asked(&t) && !t.integrated {
            pty.write(b" eval \"$WEFT_ZSH\"\r");
        }
        // nushell reports the directory only from its first command on.
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.integrated && !t.blocks.is_empty(), 60), "{choice:?}: prompt: {:?}", screen(&t));
        assert!(t.integrated, "{choice:?}");
        let missing = t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell-missing"));
        assert!(!missing, "{choice:?}: the shell asked for is the one running");
        pump(&mut pty, &mut t, &mut p, |_| false, 1);
        pty.write(cmd.as_bytes());
        pump(&mut pty, &mut t, &mut p, |t| t.screen[t.cy].text().contains(cmd), 5);
        t.user_typed();
        t.user_enter();
        pty.write(b"\r");
        // A shell with part of the integration (the login shell is busybox
        // ash on Alpine, dash or ksh elsewhere) tells no command text: its
        // block is the one that printed the output, with its exit code.
        let shell = t.events.iter().find_map(|e| match e {
            TermEvent::Weft { value, .. } if value["t"] == "shell" => value["name"].as_str().map(String::from),
            _ => None,
        });
        let partial = shell.as_deref().and_then(shell_info).is_some_and(|i| i.support == ShellSupport::Partial);
        let ours = |t: &Term, b: &crate::term::Block| if partial { b.command.is_empty() && t.block_output(b).trim() == "weft-ok" } else { b.command.contains(cmd) };
        let done = pump(&mut pty, &mut t, &mut p, |t| t.blocks.iter().any(|b| ours(t, b) && b.state() == BlockState::Done), 15);
        assert!(done, "{choice:?} ({shell:?}): {:?} {:?}", t.blocks.iter().map(|b| (&b.command, b.exit)).collect::<Vec<_>>(), screen(&t));
        let b = t.blocks.iter().find(|b| ours(&t, b) && b.state() == BlockState::Done).unwrap();
        assert_eq!(b.exit, exit, "{choice:?}: {:?} {:?}", t.blocks.iter().map(|b| (&b.command, b.exit, b.state())).collect::<Vec<_>>(), screen(&t));
        assert_eq!(t.block_output(b).trim(), "weft-ok", "{choice:?}");
        if here {
            let name = root.file_name().unwrap().to_string_lossy().to_string();
            assert!(t.cwd.as_deref().map(|c| c.trim_end_matches('/').ends_with(&name)).unwrap_or(false), "{choice:?}: cwd {:?}", t.cwd);
        }
    }

    /// No $SHELL and no bash (a container run by docker or kubectl exec,
    /// Alpine's): sh, with its integration. It went past the sh family's
    /// branch (an empty name) to a plain sh. Here busybox alone on PATH.
    #[test]
    #[cfg(unix)]
    fn no_shell_variable_and_no_bash_gets_sh_with_its_integration() {
        let Some(busybox) = which("busybox").or_else(|| ["/usr/local/bin/ash", "/bin/busybox"].iter().map(PathBuf::from).find(|p| p.is_file())) else { return };
        let list = Command::new(&busybox).arg("--list").output().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
        if !list.lines().any(|l| l == "base64") || !list.lines().any(|l| l == "gzip") {
            return;
        }
        let dir = std::env::temp_dir().join(format!("weft-bb-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for applet in list.lines().filter(|l| !l.is_empty()) {
            let _ = std::os::unix::fs::symlink(&busybox, dir.join(applet));
        }
        let path = dir.display().to_string();
        let argv = vec![format!("{path}/sh"), "-c".to_string(), remote_shell_command(None)];
        let env = [("PATH".to_string(), path.clone()), ("SHELL".to_string(), String::new()), ("HOME".to_string(), path.clone())];
        let _turn = crate::pty::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut pty = Pty::spawn(&argv, None, &env, 100, 30, || {}).unwrap();
        let mut t = Term::new(100, 30);
        let mut p = vte::Parser::new();
        let named = |t: &Term| t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell" && value["name"] == "sh"));
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.integrated && named(t), 30), "sh, integrated: {:?}", screen(&t));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A PS1 the user's profile exports goes, with weft's call in it, to
    /// the shells started from this one (`sh`, vi's :sh), where the
    /// function is not: their prompts say nothing of it (they said
    /// "__weft_p: not found" at each).
    #[test]
    #[cfg(unix)]
    fn an_exported_ps1_leaves_the_shells_started_from_it_quiet() {
        let Some(dash) = which("dash") else { return };
        let dir = std::env::temp_dir().join(format!("weft-ps1-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sh.sh"), SH_SH).unwrap();
        std::fs::write(dir.join(".profile"), "PS1='mine$ '; export PS1\n").unwrap();
        let mut c = Command::new(&dash)
            .arg("-i")
            .env("HOME", &dir)
            .env("WEFT_SH", "dash")
            .env("ENV", dir.join("sh.sh"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        c.stdin.take().unwrap().write_all(format!("env -u ENV {} -i\necho child-ran\nexit\nexit\n", dash.display()).as_bytes()).unwrap();
        let o = c.wait_with_output().unwrap();
        let all = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        assert!(all.contains("child-ran") && all.contains("mine$"), "{all}");
        assert!(!all.contains("not found"), "the child's prompt: {all}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// FreeBSD's sh runs no command in its prompt, NetBSD's only with
    /// promptcmds: there the prompt is left as it was (no `__weft_p` shown),
    /// and the rest of the integration still runs (a failed `set` once ended
    /// its reading in dash). Here dash, as `sh`, with uname saying so.
    #[test]
    #[cfg(unix)]
    fn a_bsd_sh_keeps_its_prompt() {
        let Some(dash) = which("dash") else { return };
        let dir = std::env::temp_dir().join(format!("weft-bsd-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("sh.sh"), SH_SH).unwrap();
        for (os, prompt) in [("Linux", "`__weft_p`"), ("FreeBSD", ""), ("NetBSD", "")] {
            let uname = dir.join("bin/uname");
            std::fs::write(&uname, format!("#!/bin/sh\necho {os}\n")).unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&uname, std::fs::Permissions::from_mode(0o755)).unwrap();
            let path = format!("{}:{}", dir.join("bin").display(), std::env::var("PATH").unwrap_or_default());
            // The integration reads /etc/profile first: Debian's and
            // Alpine's set PATH anew, and this uname is not the one it runs.
            let seen = Command::new(&dash).args(["-c", ". /etc/profile >/dev/null 2>&1; uname -s"]).env("PATH", &path).stderr(Stdio::null()).output().unwrap();
            if String::from_utf8_lossy(&seen.stdout).trim() != os {
                eprintln!("skipped: /etc/profile sets PATH here");
                break;
            }
            let mut c = Command::new(&dash)
                .arg("-i")
                .env("PATH", path)
                .env("HOME", &dir)
                .env("WEFT_SH", "sh")
                .env("ENV", dir.join("sh.sh"))
                .env("PS1", "$ ")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            use std::io::Write;
            c.stdin.take().unwrap().write_all(b"echo \"PS1=[$PS1] WEFT=$WEFT\"\nexit\n").unwrap();
            let out = String::from_utf8_lossy(&c.wait_with_output().unwrap().stdout).to_string();
            // (root's /etc/profile may have made it `# `.)
            let line = out.lines().find(|l| l.starts_with("PS1=[")).unwrap_or_else(|| panic!("{os}: {out}"));
            assert!(line.ends_with("] WEFT=1") && line.contains("__weft_p") != prompt.is_empty(), "{os}: {line}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Every shell weft has an integration for, of those installed here
    /// (Git's bash and dash on Windows; CI's Linuxes have the others),
    /// started by weft's command as the chosen shell: the full ones through
    /// `argv_check`; the partial ones (POSIX shells with no hooks) tell each
    /// prompt, the exit code and the folder, not the command's text; one
    /// weft has nothing for (tcsh) starts as it is and says its name.
    #[test]
    fn each_shell_here_gets_what_weft_has_for_it() {
        let sh = std::env::var("WEFT_TEST_SH").unwrap_or_else(|_| if cfg!(windows) { "C:/Program Files/Git/bin/sh.exe" } else { "/bin/sh" }.to_string());
        let sh = sh.as_str();
        if !Path::new(sh).is_file() {
            return;
        }
        let there = |name: &str| Command::new(sh).args(["-c", &format!("command -v {name}")]).output().map(|o| o.status.success()).unwrap_or(false);
        let argv = |name: &str| vec![sh.to_string(), "-c".to_string(), remote_shell_command_with(None, Some(name))];
        // With another sh given, its PATH too: a terminal on Windows takes
        // PATH from the registry, not from this process.
        let mut env: Vec<(String, String)> = Vec::new();
        if std::env::var("WEFT_TEST_SH").is_ok() {
            env.push(("PATH".to_string(), std::env::var("PATH").unwrap_or_default()));
        }
        // zsh with none of the user's startup files starts its new-user menu
        // (zsh-newuser-install; not for root), as in any terminal: an empty
        // ~/.zshrc of its own, as nearly every zsh user has.
        let zdot = std::env::temp_dir().join(format!("weft-zdot-{}", std::process::id()));
        std::fs::create_dir_all(&zdot).unwrap();
        std::fs::write(zdot.join(".zshrc"), "").unwrap();
        env.push(("ZDOTDIR".to_string(), zdot.display().to_string().replace('\\', "/")));
        let with = |more: &[(&str, &str)]| env.iter().cloned().chain(more.iter().map(|(k, v)| (k.to_string(), v.to_string()))).collect::<Vec<_>>();
        let mut tried = Vec::new();
        for name in ["bash", "zsh", "fish", "ksh", "mksh", "dash", "ash", "tcsh"] {
            if !there(name) {
                continue;
            }
            tried.push(name);
            let info = shell_info(name);
            match info.map(|i| i.support) {
                Some(ShellSupport::Full) => {
                    argv_check(name, &argv(name), &env, "echo weft-ok", Some(0), true);
                    // And as the login shell, nothing chosen: what a host
                    // whose user has this shell gets.
                    let path = Command::new(sh).args(["-c", &format!("command -v {name}")]).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
                    let login = vec![sh.to_string(), "-c".to_string(), remote_shell_command(None)];
                    argv_check(&format!("login {name}"), &login, &with(&[("SHELL", &path)]), "echo weft-ok", Some(0), true);
                    // fish with vi bindings: its mode prompt ([I]) is drawn
                    // before the prompt, and was taken for the command's
                    // output.
                    if name == "fish" {
                        let cfg = std::env::temp_dir().join(format!("weft-fishvi-{}", std::process::id()));
                        std::fs::create_dir_all(cfg.join("fish")).unwrap();
                        std::fs::write(cfg.join("fish").join("config.fish"), "set -g fish_key_bindings fish_vi_key_bindings\n").unwrap();
                        let xdg = cfg.display().to_string().replace('\\', "/");
                        argv_check("fish in vi mode", &argv(name), &with(&[("XDG_CONFIG_HOME", &xdg)]), "echo weft-ok", Some(0), true);
                        let _ = std::fs::remove_dir_all(&cfg);
                    }
                }
                Some(ShellSupport::Partial) => {
                    let _turn = crate::pty::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
                    let mut pty = Pty::spawn(&argv(name), Some(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")), &env, 100, 30, || {}).unwrap();
                    let mut t = Term::new(100, 30);
                    let mut p = vte::Parser::new();
                    assert!(pump(&mut pty, &mut t, &mut p, |t| t.integrated && t.blocks.last().is_some_and(|b| b.state() == BlockState::Prompt), 40), "{name}: prompt: {:?}", screen(&t));
                    let named = t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell" && value["name"] == name));
                    assert!(named, "{name}: it says which shell it is");
                    let run = |t: &mut Term, pty: &mut Pty, p: &mut vte::Parser, cmd: &str| -> crate::term::Block {
                        let before = t.blocks.iter().filter(|b| b.state() == BlockState::Done).count();
                        pty.write(cmd.as_bytes());
                        pump(pty, t, p, |t| t.screen[t.cy].text().contains(cmd), 5);
                        t.user_typed();
                        t.user_enter();
                        pty.write(b"\r");
                        let done = pump(pty, t, p, |t| t.blocks.iter().filter(|b| b.state() == BlockState::Done).count() > before && t.blocks.last().is_some_and(|b| b.state() == BlockState::Prompt), 15);
                        assert!(done, "{name}: {cmd}: {:?}", screen(t));
                        t.blocks.iter().rfind(|b| b.state() == BlockState::Done).unwrap().clone()
                    };
                    let b = run(&mut t, &mut pty, &mut p, "echo weft-ok");
                    assert_eq!((b.exit, t.block_output(&b).trim()), (Some(0), "weft-ok"), "{name}: exit code and output");
                    assert!(b.command.is_empty() && !b.guessed, "{name}: no text of the command, and nothing guessed");
                    let b = run(&mut t, &mut pty, &mut p, "(exit 3)");
                    assert_eq!(b.exit, Some(3), "{name}: a failing command's code");
                    let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).canonicalize().unwrap();
                    let dir = root.file_name().unwrap().to_string_lossy().to_string();
                    assert!(t.cwd.as_deref().is_some_and(|c| c.trim_end_matches('/').ends_with(&dir)), "{name}: cwd {:?}", t.cwd);
                }
                _ => {
                    let _turn = crate::pty::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
                    let mut pty = Pty::spawn(&argv(name), None, &env, 100, 30, || {}).unwrap();
                    let mut t = Term::new(100, 30);
                    let mut p = vte::Parser::new();
                    let named = |t: &Term| t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell" && value["name"] == name));
                    assert!(pump(&mut pty, &mut t, &mut p, named, 30), "{name}: it says which shell it is: {:?}", screen(&t));
                    pump(&mut pty, &mut t, &mut p, |_| false, 2);
                    // Backquotes and expr: what tcsh reads as sh does (its $(( )) is an error that drops the line).
                    pty.write(b"echo weft-`expr 40 + 2`\r");
                    assert!(pump(&mut pty, &mut t, &mut p, |t| screen(t).iter().any(|l| l.contains("weft-42")), 15), "{name}: it runs: {:?}", screen(&t));
                    assert!(!t.integrated, "{name}: no integration");
                }
            }
        }
        println!("shells tried: {tried:?}");
        assert!(tried.contains(&"bash") || !cfg!(windows), "Git's bash at least");
        // A chosen shell that is not there: said, and the login shell.
        let _turn = crate::pty::tests::TURN.lock().unwrap_or_else(|e| e.into_inner());
        let mut pty = Pty::spawn(&argv("no-such-shell"), None, &with(&[("SHELL", "/bin/sh")]), 100, 30, || {}).unwrap();
        let mut t = Term::new(100, 30);
        let mut p = vte::Parser::new();
        let missing = |t: &Term| t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["t"] == "shell-missing" && value["wanted"] == "no-such-shell" && value["using"] == "sh"));
        assert!(pump(&mut pty, &mut t, &mut p, missing, 30), "the missing one is said: {:?} {:?}", screen(&t), t.events.iter().filter_map(|e| if let TermEvent::Weft { value, .. } = e { Some(value.to_string()) } else { None }).collect::<Vec<_>>());
        // That login shell is a sh (bash as sh, here and on many systems):
        // it has the sh family's part, and its prompt comes without an error.
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.integrated && t.blocks.last().is_some_and(|b| b.state() == BlockState::Prompt), 20), "the login sh's prompt: {:?}", screen(&t));
        pump(&mut pty, &mut t, &mut p, |_| false, 1);
        assert!(!screen(&t).iter().any(|l| l.contains("syntax error")), "its prompt has no error: {:?}", screen(&t));
        pty.write(b"echo weft-$((40 + 2))\r");
        assert!(pump(&mut pty, &mut t, &mut p, |t| screen(t).iter().any(|l| l.contains("weft-42")), 15), "and the login shell runs: {:?}", screen(&t));
        // The table: names, paths, what is not known.
        assert_eq!(shell_info("/usr/bin/zsh").map(|i| i.support), Some(ShellSupport::Full));
        assert_eq!(shell_info("C:\\Windows\\System32\\cmd.exe").map(|i| i.support), Some(ShellSupport::Partial));
        assert!(shell_info("dash").is_some_and(|i| !i.missing.is_empty()) && shell_info("tcsh").is_none());
    }

    /// Over a real ssh, where one is given (CI: WEFT_TEST_SSH=localhost, each
    /// system to itself): the terminal has weft's integration, a command
    /// runs with its exit code, and the agent's command starts the agent.
    #[test]
    fn over_ssh_where_one_is_given() {
        let Ok(target) = std::env::var("WEFT_TEST_SSH") else { return };
        let mut prof = Profile::ssh(&target);
        if std::env::var("WEFT_TEST_SSH_SHELL").as_deref() == Ok("windows") {
            prof.set_remote_shell(RemoteShell::Windows);
        }
        argv_check(&format!("ssh {target}"), &prof.pty_argv(None, false), &[], "echo weft-ok", Some(0), false);
        // The agent: its hello over the same ssh.
        let argv = prof.agent_argv(false).unwrap();
        let mut child = Command::new(&argv[0]).args(&argv[1..]).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        ship_agent(&mut stdin).unwrap();
        use std::io::BufRead;
        let mut out = std::io::BufReader::new(child.stdout.take().unwrap());
        let mut first = String::new();
        let _ = out.read_line(&mut first);
        drop(stdin);
        let _ = child.kill();
        let _ = child.wait();
        assert!(first.contains("\"ready\""), "the agent said it is ready over ssh: {first:?}");
    }

    /// bash with a user's ~/.bash_profile that has `set -u` and a
    /// PROMPT_COMMAND array (bash 5.1+ runs each element) whose second
    /// element sets PS1 anew: weft's marks are still on every prompt (only
    /// the array's first element was weft's: the later one wiped them), and
    /// nothing is unbound. (bash < 4.4's `set -u` case: CI's old bash.)
    /// A PROMPT_COMMAND string ending in `;` too.
    #[test]
    fn bash_keeps_its_marks_with_a_users_prompt_command_array_and_set_u() {
        let sh = if cfg!(windows) { "C:/Program Files/Git/bin/sh.exe" } else { "/bin/sh" };
        if !Path::new(sh).is_file() || which("bash").is_none() && !cfg!(windows) {
            return;
        }
        // An array; a string that ends in `;` (`history -a; $PROMPT_COMMAND`
        // with it empty: joined with `;`, an error at every prompt).
        for (what, profile) in [("a PROMPT_COMMAND array", "PROMPT_COMMAND=(true 'PS1=\"arr> \"')"), ("a PROMPT_COMMAND ending in ;", "PROMPT_COMMAND='history -a; '")] {
            let home = std::env::temp_dir().join(format!("weft-bashprof-{}", std::process::id()));
            std::fs::create_dir_all(&home).unwrap();
            std::fs::write(home.join(".bash_profile"), format!("set -u\n{profile}\n")).unwrap();
            let home = home.display().to_string().replace('\\', "/");
            let argv = vec![sh.to_string(), "-c".to_string(), remote_shell_command_with(None, Some("bash"))];
            argv_check(&format!("bash with {what}"), &argv, &[("HOME".to_string(), home.clone())], "echo weft-ok", Some(0), true);
            let _ = std::fs::remove_dir_all(&home);
        }
    }

    /// A local terminal on macOS and Linux has weft's integration (the
    /// remote bootstrap run by the local sh): tried here with Git's sh, its
    /// bash.
    #[test]
    fn a_posix_local_terminal_is_integrated() {
        let sh = if cfg!(windows) { "C:/Program Files/Git/bin/sh.exe" } else { "/bin/sh" };
        if !Path::new(sh).is_file() {
            return;
        }
        #[cfg(not(windows))]
        assert_eq!(local_shell(LocalShell::Auto).0, posix_local_argv(&posix_sh()), "macOS and Linux start it so");
        argv_check("posix local", &posix_local_argv(sh), &[], "echo weft-ok", Some(0), true);
    }

    #[test]
    #[ignore]
    #[cfg(windows)]
    fn local_cmd() {
        local_shell_check(LocalShell::Cmd, "echo weft-ok", None);
    }

    #[test]
    #[ignore]
    #[cfg(windows)]
    fn local_nushell() {
        local_shell_check(LocalShell::Nu, "echo weft-ok", Some(0));
    }

    #[test]
    #[ignore]
    #[cfg(windows)]
    fn local_windows_powershell() {
        local_shell_check(LocalShell::Powershell, "Write-Output weft-ok", Some(0));
    }

    #[test]
    #[ignore]
    fn login_shell_nushell() {
        login_shell_check("C:/Program Files/nu/bin/nu.exe", "echo weft-ok", Some(0), true);
    }

    #[test]
    #[ignore]
    fn login_shell_pwsh_remote_style() {
        let pwsh = which("pwsh.exe").map(|p| p.display().to_string().replace('\\', "/")).unwrap_or_default();
        login_shell_check(&pwsh, "Write-Output weft-ok", Some(0), true);
    }

    #[test]
    #[ignore]
    fn login_shell_windows_powershell() {
        login_shell_check("C:/WINDOWS/System32/WindowsPowerShell/v1.0/powershell.exe", "Write-Output weft-ok", Some(0), true);
    }

    #[test]
    #[ignore]
    fn login_shell_unknown_is_guessed() {
        login_shell_check("C:/Program Files/Git/usr/bin/dash.exe", "echo weft-ok", None, false);
    }

    #[test]
    #[ignore]
    fn shell_integration_over_in_memory_rc() {
        let Some(prof) = profile() else { return };
        let argv = prof.pty_argv(Some("/"), false);
        let mut pty = Pty::spawn(&argv, None, &[], 100, 30, || {}).unwrap();
        let mut t = Term::new(100, 30);
        let mut p = vte::Parser::new();
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.at_prompt(), 20), "no prompt: {:?}", screen(&t));
        assert_eq!(t.cwd.as_deref(), Some("/"), "OSC 7 cwd");
        pty.write(b"echo weft-ok\r");
        let ok = pump(&mut pty, &mut t, &mut p, |t| t.blocks.iter().any(|b| b.command == "echo weft-ok" && b.state() == BlockState::Done), 10);
        assert!(ok, "blocks {:?} screen {:?}", t.blocks.iter().map(|b| (&b.command, b.exit)).collect::<Vec<_>>(), screen(&t));
        let b = t.blocks.iter().find(|b| b.command == "echo weft-ok").unwrap().clone();
        assert_eq!(b.exit, Some(0));
        assert_eq!(t.block_output(&b), "weft-ok");
        pty.write(b"false\r");
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.blocks.iter().any(|b| b.command == "false" && b.exit == Some(1)), 10));
        pty.write(b"wnotify hello there\r");
        let ok = pump(
            &mut pty,
            &mut t,
            &mut p,
            |t| t.events.iter().any(|e| matches!(e, TermEvent::Weft { value, .. } if value["msg"] == "hello there")),
            10,
        );
        assert!(ok, "screen {:?}", screen(&t));
        pty.write(b"wls\r");
        let ok = pump(
            &mut pty,
            &mut t,
            &mut p,
            |t| {
                t.events.iter().any(|e| {
                    matches!(e, TermEvent::Weft { value, .. }
                    if value["kind"] == "files" && value["rows"].as_u64() == Some(value["entries"].as_array().map(|a| a.len() as u64 + 1).unwrap_or(0)))
                })
            },
            10,
        );
        assert!(ok, "wls widget missing; screen {:?}", screen(&t));
    }

    #[test]
    #[ignore]
    fn closing_a_pane_is_quick() {
        let Some(prof) = profile() else { return };
        let mut pty = Pty::spawn(&prof.pty_argv(Some("/"), false), None, &[], 80, 24, || {}).unwrap();
        let mut t = Term::new(80, 24);
        let mut p = vte::Parser::new();
        assert!(pump(&mut pty, &mut t, &mut p, |t| t.at_prompt(), 20));
        let started = Instant::now();
        drop(pty);
        let took = started.elapsed();
        eprintln!("dropping a pane took {took:?}");
        assert!(took < Duration::from_millis(100), "closing a pane blocked the UI for {took:?}");
    }

    /// ssh refused before the agent was sent (keys not accepted, here with
    /// the agent's stdin closed): the reason is what ssh said, so weft asks
    /// for a password; it was "send agent: Broken pipe" on a Mac.
    #[test]
    fn an_agent_refused_before_it_is_sent_says_why() {
        let Some(b) = bash() else { return };
        let script = "exec 0<&-; echo 'user@host: Permission denied (publickey,password).' >&2; sleep 1".to_string();
        let prof = Profile { name: "refused".into(), kind: HostKind::Custom { pty: vec![b.clone(), "-c".into()], agent: vec![b, "-c".into(), script], shell: RemoteShell::Posix, plain: false } };
        let data = DataDir { root: std::env::temp_dir().join(format!("weft-test-refused-{}", std::process::id())) };
        let _ = std::fs::create_dir_all(data.root.join("logs"));
        let mut c = Conn::open(prof, &data, || {}, None);
        let end = Instant::now() + Duration::from_secs(20);
        while !matches!(c.status, ConnStatus::Failed(_)) && Instant::now() < end {
            c.poll();
            std::thread::sleep(Duration::from_millis(50));
        }
        match &c.status {
            ConnStatus::Failed(why) => assert!(why.contains("Permission denied") && !why.contains("Broken pipe"), "{why}"),
            s => panic!("{s:?}"),
        }
        drop(c);
        let _ = std::fs::remove_dir_all(&data.root);
    }

    /// ssh could not start weft as its askpass (Windows' ssh: "CreateProcessW
    /// failed error:2"): that is the reason, not the "Permission denied"
    /// after it, which had weft say the password was rejected and ask again.
    #[test]
    fn an_askpass_ssh_could_not_start_is_the_reason() {
        let Some(b) = bash() else { return };
        // (Its own words may say "Permission denied" too: exec(...) of one not executable.)
        let script = "exec 0<&-; echo 'CreateProcessW failed error:2' >&2; echo 'ssh_askpass: exec(/x/weft): Permission denied' >&2; echo 'user@host: Permission denied (publickey,password).' >&2; sleep 1".to_string();
        let prof = Profile { name: "askpass".into(), kind: HostKind::Custom { pty: vec![b.clone(), "-c".into()], agent: vec![b, "-c".into(), script], shell: RemoteShell::Posix, plain: false } };
        let data = DataDir { root: std::env::temp_dir().join(format!("weft-test-askpass-{}", std::process::id())) };
        let _ = std::fs::create_dir_all(data.root.join("logs"));
        let mut c = Conn::open(prof, &data, || {}, Some("pw".into()));
        let end = Instant::now() + Duration::from_secs(20);
        while !matches!(c.status, ConnStatus::Failed(_)) && Instant::now() < end {
            c.poll();
            std::thread::sleep(Duration::from_millis(50));
        }
        let exe = std::env::current_exe().unwrap().display().to_string();
        match &c.status {
            ConnStatus::Failed(why) => assert!(why.starts_with("weft: ") && why.contains(ASKPASS_BROKE) && why.contains("exec(/x/weft)") && why.contains(&exe) && !why.contains("publickey"), "{why}"),
            s => panic!("{s:?}"),
        }
        drop(c);
        let _ = std::fs::remove_dir_all(&data.root);
    }

    /// Requests an agent took and never answered (it ended): each answered
    /// as failed, so whoever waits (a save) is not left waiting.
    #[test]
    fn requests_an_agent_ended_on_are_answered() {
        let Some(b) = bash() else { return };
        let script = "exec 2>/dev/null; cat >/dev/null & sleep 2".to_string();
        let prof = Profile { name: "mute".into(), kind: HostKind::Custom { pty: vec![b.clone(), "-c".into()], agent: vec![b, "-c".into(), script], shell: RemoteShell::Posix, plain: false } };
        let data = DataDir { root: std::env::temp_dir().join(format!("weft-test-mute-{}", std::process::id())) };
        let _ = std::fs::create_dir_all(data.root.join("logs"));
        let mut c = Conn::open(prof, &data, || {}, None);
        let ids = [c.request_value(json!({"op": "write_file", "path": "/x", "data": "y"})), c.request_value(json!({"op": "lsp_start", "sid": 1}))];
        let mut got = Vec::new();
        let end = Instant::now() + Duration::from_secs(20);
        while got.len() < 2 && Instant::now() < end {
            got.extend(c.poll());
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(matches!(c.status, ConnStatus::Failed(_)), "{:?}", c.status);
        let answered: Vec<(u64, bool)> = got.iter().filter_map(|v| Some((v["id"].as_u64()?, v["ok"].as_bool()?))).collect();
        assert_eq!(answered, vec![(ids[0], false), (ids[1], false)], "{got:?}");
        drop(c);
        let _ = std::fs::remove_dir_all(&data.root);
    }

    /// Sending the agent to an ssh that has already ended (its end of the
    /// pipe closed) is not the failure: ssh's own words are.
    #[test]
    fn shipping_to_an_ended_ssh_is_no_error() {
        let Some(b) = bash() else { return };
        let mut child = Command::new(b).args(["-c", "exit 255"]).stdin(Stdio::piped()).spawn().unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let _ = child.wait();
        // Nobody at the other end. (A process another test forks in that
        // moment holds the pipe's far end until it execs: a write can still
        // go in then. Again until it is gone.)
        let mut raw = Ok(());
        for _ in 0..100 {
            raw = stdin.write_all(AGENT_PY.as_bytes()).and_then(|_| stdin.flush());
            if raw.is_err() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(raw.map_err(|e| e.kind()), Err(std::io::ErrorKind::BrokenPipe), "nobody at the other end");
        assert_eq!(ship_agent(&mut stdin), Ok(()));
        struct Failing;
        impl Write for Failing {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::Error::other("disk on fire"))
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        assert_eq!(ship_agent(&mut Failing), Err("send agent: disk on fire".into()), "other errors still are");
    }

    /// The agent's command finds Python by the list (settings), runs the
    /// first that is 3.6 or newer, and says what to do when none is. Here
    /// through Git Bash with a PATH of its own: a Python under an odd name
    /// from the list, a Python 2 before it (passed over), none at all.
    /// A stand-in program: a script, runnable where that takes the mode
    /// (MSYS goes by its #! line).
    fn script(path: &Path, text: &str) {
        std::fs::write(path, text).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
    }

    #[test]
    fn the_agent_finds_python_by_the_list() {
        assert!(!agent_command().contains('"') && !agent_command().contains('\\'), "still nothing a shell or argv parser re-quotes");
        assert!(serial_command("/dev/ttyS0", 9600).contains("PY64="), "the serial bridge too");
        let (Some(b), Some(py)) = (bash(), which(crate::pty::tests::python())) else { return };
        let dir = std::env::temp_dir().join(format!("weft-find-py-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("opt/py-3.x/bin")).unwrap();
        let unix = |p: &std::path::Path| p.display().to_string().replace('\\', "/");
        // A Python 2 (any python that is not 3.6+ fails the check) and the
        // real one under a name no default has.
        script(&dir.join("bin/python3"), "#!/bin/sh\nexit 1\n");
        script(&dir.join("opt/py-3.x/bin/py3odd"), &format!("#!/bin/sh\nexec '{}' \"$@\"\n", unix(&py)));
        let run = |list: &[&str]| -> String {
            let list: Vec<String> = list.iter().map(|s| s.replace("$D", &unix(&dir))).collect();
            let cmd = posix_wrap(&[("PY64", b64(&list.join("\n")))], &format!("{FIND_PY}; echo found=$P"), NO_DECODER);
            let out = Command::new(&b)
                .args(["-c", &format!("export PATH='{}/bin:/usr/bin:/bin'; eval \"$1\"", unix(&dir)), "x", &cmd])
                .output()
                .unwrap();
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
        };
        // ("nothere": a name no system has; a Linux has a real "python".)
        let got = run(&["python3", "nothere", "$D/opt/*/bin/py3odd"]);
        assert!(got.contains(&format!("found={}/opt/py-3.x/bin/py3odd", unix(&dir))), "the odd one, by a pattern; python3 (2.x here) passed over: {got}");
        let got = run(&["python3", "nothere"]);
        let said: Vec<&str> = got.lines().filter(|l| l.starts_with("weft: ")).collect();
        assert_eq!(said.len(), 1, "the reason on one line (the status bar keeps one): {got}");
        assert!(said[0].starts_with(NO_PYTHON) && said[0].ends_with("Tried: python3 nothere") && said[0].contains("command -v python3") && said[0].contains("Python on remote hosts") && !got.contains("found="), "{got}");
        assert!(!FIND_PY.contains('\n'), "no newline in the script: eval of it unquoted makes it a space");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// macOS' /usr/bin/python3 where the Command Line Tools are not
    /// installed only asks to install them (a window on that Mac): it is
    /// not run, and what to do is said. With the tools it is Python.
    #[test]
    fn a_macs_python_that_only_asks_to_install_is_not_run() {
        let (Some(b), Some(py)) = (bash(), which(crate::pty::tests::python())) else { return };
        let dir = std::env::temp_dir().join(format!("weft-mac-py-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        // As the shell there names it (Git Bash: /c/Users/…).
        let unix = |p: &std::path::Path| {
            let s = p.display().to_string().replace('\\', "/");
            match s.as_bytes() {
                [d, b':', ..] if cfg!(windows) => format!("/{}{}", (*d as char).to_ascii_lowercase(), &s[2..]),
                _ => s,
            }
        };
        let stub = format!("{}/bin/python3", unix(&dir));
        script(&dir.join("bin/uname"), "#!/bin/sh\necho Darwin\n");
        script(&dir.join("bin/python3"), &format!("#!/bin/sh\necho ran > '{}/ran'\nexec '{}' \"$@\"\n", unix(&dir), py.display().to_string().replace('\\', "/")));
        let tools = |there: bool| script(&dir.join("bin/xcode-select"), &format!("#!/bin/sh\nexit {}\n", if there { 0 } else { 2 }));
        let run = || -> String {
            let find = FIND_PY.replace("/usr/bin/python3", &stub);
            let cmd = posix_wrap(&[("PY64", b64("python3\nnothere"))], &format!("{find}; echo found=$P"), NO_DECODER);
            let out = Command::new(&b).args(["-c", &format!("export PATH='{}/bin':/usr/bin:/bin; eval \"$1\"", unix(&dir)), "x", &cmd]).output().unwrap();
            format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))
        };
        tools(false);
        let got = run();
        assert!(!dir.join("ran").exists(), "not run: {got}");
        assert!(got.contains(NO_PYTHON) && got.contains("xcode-select --install") && got.contains("Tried: python3 nothere") && !got.contains("found="), "{got}");
        tools(true);
        let got = run();
        assert!(got.contains("found=python3") && dir.join("ran").exists(), "with the tools it is Python: {got}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A host with none of the tools weft's command needs to unpack itself
    /// (base64 or openssl, gzip, awk; or python3): the terminal says so and
    /// is the user's shell as it is. (It ended at once with code 0: the
    /// terminal closed without a word.) The agent says so and ends.
    #[test]
    fn a_host_that_cannot_unpack_gets_a_plain_shell() {
        use std::io::Write;
        let sh = if cfg!(windows) { PathBuf::from("C:/Program Files/Git/bin/sh.exe") } else { PathBuf::from("/bin/sh") };
        if !sh.is_file() {
            return;
        }
        let run = |script: &str| -> (String, Option<i32>) {
            let mut c = Command::new(&sh);
            c.args(["-c", script]).env("SHELL", "/bin/sh").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
            let mut child = c.spawn().unwrap();
            child.stdin.take().unwrap().write_all(b"echo plain-$((40 + 2))\nexit\n").unwrap();
            let out = child.wait_with_output().unwrap();
            (format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)), out.status.code())
        };
        // What ssh hands the login shell is `exec sh -c '<this>'`.
        let inner = |cmd: &str| cmd.strip_prefix("exec sh -c '").and_then(|c| c.strip_suffix('\'')).expect("exec sh -c '…'").to_string();
        // No decoder at all (nothing on the PATH): said, and a shell.
        let nothing = "PATH=/weft-nothing-here; ";
        let (got, _) = run(&format!("{nothing}{}", inner(&remote_shell_command(None))));
        assert!(got.contains("weft: no base64, openssl or python3 here") && got.contains("plain-42"), "{got}");
        // The agent: said, and ended as failed.
        let (got, code) = run(&format!("{nothing}{}", inner(&agent_command())));
        assert!(got.contains("weft: no base64, openssl or python3 here") && code == Some(127), "{code:?} {got}");
        // Decoded, but the bundle does not unpack (no gzip or awk there: here
        // a bundle that is none): said, and a shell.
        let (got, _) = run(&format!("W=AAAA; {SHELL_UNPACK}"));
        assert!(got.contains("weft: cannot unpack its shell integration") && got.contains("plain-42"), "{got}");
        // And as ever where they are there.
        assert!(!PLAIN_SHELL.contains(['"', '\\', '\'']) && !NO_DECODER.contains(['"', '\\', '\'']), "nothing a shell or argv parser re-quotes");
    }

    #[test]
    #[ignore]
    fn agent_shipped_over_stdin() {
        let Some(prof) = profile() else { return };
        let data = DataDir { root: std::env::temp_dir().join("weft-test-data") };
        let _ = std::fs::create_dir_all(data.root.join("logs"));
        let mut c = Conn::open(prof, &data, || {}, None);
        let end = Instant::now() + Duration::from_secs(20);
        while c.status != ConnStatus::Ready && Instant::now() < end {
            c.poll();
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(c.status, ConnStatus::Ready);
        let id = c.request_value(json!({"op": "list", "path": concat!(env!("CARGO_MANIFEST_DIR"), "/../..")}));
        let mut got = None;
        while got.is_none() && Instant::now() < end {
            got = c.poll().into_iter().find(|r| r["id"] == id);
            std::thread::sleep(Duration::from_millis(50));
        }
        let r = got.expect("list response");
        assert_eq!(r["ok"], true);
        assert!(r["entries"].as_array().unwrap().iter().any(|e| e["n"] == "Cargo.toml"));
    }
}

