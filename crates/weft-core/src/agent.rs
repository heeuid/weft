//! What weft asks of a host's agent, as types (docs/architecture.md 0.3):
//! requests are made only from these. On the wire each is the JSON line the
//! agent reads, `{"op": "list", "path": ..}`; a field left out is the
//! agent's default.

use crate::find::MatchMode;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

fn no(b: &bool) -> bool {
    !*b
}

#[derive(Serialize, Debug, Clone, PartialEq)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum Op {
    /// A folder's entries; `mode`: with their permissions too.
    List {
        path: String,
        hidden: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        ignored: Option<bool>,
        #[serde(skip_serializing_if = "no")]
        mode: bool,
    },
    /// Every file under a folder (at most `max`), for Go to file.
    Tree { path: String, hidden: bool, ignored: bool, max: u64 },
    /// A file's text (or bytes), at most `max` bytes.
    Read { path: String, max: u64 },
    /// A file written; `expect_mtime`: only if it is still that one on
    /// disk, unless `force`.
    Write {
        path: String,
        text: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        expect_mtime: Option<f64>,
        #[serde(skip_serializing_if = "no")]
        force: bool,
    },
    Stat { path: String },
    /// The host's load, memory and disk (the status bar).
    Sys { path: String },
    /// A process's working folder.
    Cwd { pid: u64 },
    /// Names in a folder starting with `prefix`.
    Complete { dir: String, prefix: String },
    Grep {
        job: u64,
        pattern: String,
        path: String,
        icase: bool,
        regex: bool,
        hidden: bool,
        ignored: bool,
        limit: usize,
        scan: usize,
        line_max: usize,
        #[serde(rename = "match")]
        matching: GrepMatch,
    },
    GrepStop { job: u64 },
    Procs,
    Kill { pid: i64, sig: &'static str },
    /// git run in `dir`; `input` written to its stdin.
    Git {
        dir: String,
        args: Vec<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        input: Option<String>,
    },
    Mkdir { path: String },
    Create { path: String },
    Rename { from: String, to: String },
    /// Removed, or moved to the trash.
    Delete { path: String, trash: bool },
    /// The folder above `path` holding one of `markers` (a language
    /// server's root).
    LspRoot { path: String, markers: &'static [&'static str] },
    LspStart { sid: u64, root: String, cmds: Vec<Vec<String>> },
    LspSend { sid: u64, msg: Value },
    LspStop { sid: u64 },
    /// A terminal held there (by tmux): the one of this name, or (`only`:
    /// not) a new one running `cmd`. Then "term" events with its `sid`.
    TermOpen {
        sid: u64,
        name: String,
        cols: u16,
        rows: u16,
        only: bool,
        /// Lines of scrollback kept there.
        history: u32,
        cmd: String,
    },
    /// What is typed in it (base64), or its size. No answer (`Conn::tell`).
    TermSend {
        sid: u64,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<String>,
        #[serde(skip_serializing_if = "Option::is_none")]
        cols: Option<u16>,
        #[serde(skip_serializing_if = "Option::is_none")]
        rows: Option<u16>,
    },
    /// Let go of it; `kill`: its shell ended too.
    TermClose { sid: u64, name: String, kill: bool, idle: bool },
    /// The terminals held there, by any weft.
    TermList {},
    /// Lines of files: path -> line numbers (1-based).
    Lines { files: BTreeMap<String, Vec<u32>> },
    SerialPorts,
    /// A copy's files: every one under `path`.
    Walk { path: String },
    Rchunk { path: String, off: u64, len: u64 },
    Wchunk { path: String, off: u64, b64: String },
    Mkdirs { root: String, dirs: Vec<String> },
    /// A copy's part file put in place as `path`, or removed (`abort`).
    Finish {
        part: String,
        #[serde(skip_serializing_if = "Option::is_none")]
        path: Option<String>,
        #[serde(skip_serializing_if = "no")]
        abort: bool,
    },
}

/// How weft itself matches a grep's lines (fuzzy, glob: wider than the
/// agent's pattern).
#[derive(Serialize, Debug, Clone, PartialEq)]
pub struct GrepMatch {
    pub mode: MatchMode,
    pub query: String,
    pub case: bool,
}

impl Op {
    /// The JSON line's value (without its id).
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).expect("an Op is always JSON")
    }
}

/// Strings for an Op's `args` from string slices.
pub fn strings<S: AsRef<str>>(xs: impl IntoIterator<Item = S>) -> Vec<String> {
    xs.into_iter().map(|s| s.as_ref().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The wire is what the agent has always read (remote/ and host.rs's
    /// local side): the same keys, defaults left out.
    #[test]
    fn ops_are_the_agents_json() {
        let cases = [
            (Op::List { path: "/d".into(), hidden: false, ignored: Some(true), mode: false }, json!({"op": "list", "path": "/d", "hidden": false, "ignored": true})),
            (Op::List { path: "/d".into(), hidden: true, ignored: None, mode: true }, json!({"op": "list", "path": "/d", "hidden": true, "mode": true})),
            (Op::Write { path: "/a".into(), text: "t".into(), expect_mtime: None, force: false }, json!({"op": "write", "path": "/a", "text": "t"})),
            (Op::Write { path: "/a".into(), text: "t".into(), expect_mtime: Some(2.5), force: true }, json!({"op": "write", "path": "/a", "text": "t", "expect_mtime": 2.5, "force": true})),
            (Op::Git { dir: "/r".into(), args: strings(["log", "-1"]), input: None }, json!({"op": "git", "dir": "/r", "args": ["log", "-1"]})),
            (Op::GrepStop { job: 3 }, json!({"op": "grep_stop", "job": 3})),
            (Op::LspRoot { path: "/a.rs".into(), markers: &["Cargo.toml"] }, json!({"op": "lsp_root", "path": "/a.rs", "markers": ["Cargo.toml"]})),
            (Op::SerialPorts, json!({"op": "serial_ports"})),
            (Op::Procs, json!({"op": "procs"})),
            (Op::Kill { pid: 7, sig: "TERM" }, json!({"op": "kill", "pid": 7, "sig": "TERM"})),
            (Op::Finish { part: "/p".into(), path: None, abort: true }, json!({"op": "finish", "part": "/p", "abort": true})),
            (Op::Finish { part: "/p".into(), path: Some("/f".into()), abort: false }, json!({"op": "finish", "part": "/p", "path": "/f"})),
            (Op::Rchunk { path: "/f".into(), off: 0, len: 9 }, json!({"op": "rchunk", "path": "/f", "off": 0, "len": 9})),
        ];
        for (op, want) in cases {
            assert_eq!(op.to_value(), want, "{op:?}");
        }
        let g = Op::Grep {
            job: 1,
            pattern: "x".into(),
            path: "/d".into(),
            icase: true,
            regex: false,
            hidden: false,
            ignored: false,
            limit: 5,
            scan: 50,
            line_max: 400,
            matching: GrepMatch { mode: MatchMode::default(), query: "x".into(), case: false },
        };
        let v = g.to_value();
        assert_eq!((v["op"].as_str(), v["match"]["query"].as_str(), v["match"]["case"].as_bool()), (Some("grep"), Some("x"), Some(false)));
        assert_eq!(v["match"]["mode"], serde_json::to_value(MatchMode::default()).unwrap());
    }
}
