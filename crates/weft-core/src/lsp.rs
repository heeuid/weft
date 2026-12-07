//! Language servers (the Language Server Protocol), as weft's editor uses
//! them: what a server reads and writes (JSON with a Content-Length header),
//! where a position in a line is (UTF-16 units unless both sides agree on
//! UTF-8), a file's path as a `file:` URI and back, the servers weft knows
//! for each language (tried in order, found where the file is), and one
//! server's side of the conversation. Nothing here starts a process or
//! draws: this PC's servers are started by `LocalServer`, a remote host's
//! by its agent, and the app shows what they say.

use serde_json::{json, Value};
use std::collections::HashMap;

/// A message as it goes to a server: its length, a blank line, the JSON.
pub fn frame(msg: &Value) -> Vec<u8> {
    let body = serde_json::to_vec(msg).unwrap_or_default();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(&body);
    out
}

/// The largest message taken from a server (a workspace's symbols, a huge
/// file's tokens are a few MB): past it the stream is garbage.
const MAX_BODY: usize = 256 << 20;

/// What a server writes, read into messages whatever pieces it comes in.
#[derive(Default)]
pub struct Reader {
    buf: Vec<u8>,
}

impl Reader {
    /// The messages these bytes complete; a header without a length, or a
    /// body that is no JSON, is an Err (and skipped: what follows is read).
    pub fn push(&mut self, bytes: &[u8]) -> Vec<Result<Value, String>> {
        self.buf.extend_from_slice(bytes);
        let mut out = Vec::new();
        loop {
            let Some(end) = self.buf.windows(4).position(|w| w == b"\r\n\r\n") else {
                // A server's stray line (some print a banner before the
                // first header): no header can be that long.
                if self.buf.len() > 64 << 10 {
                    out.push(Err(format!("no header in {} bytes", self.buf.len())));
                    self.buf.clear();
                }
                break;
            };
            let head = String::from_utf8_lossy(&self.buf[..end]).into_owned();
            let len = head.lines().find_map(|l| {
                let (k, v) = l.split_once(':')?;
                k.trim().eq_ignore_ascii_case("content-length").then(|| v.trim().parse::<usize>().ok()).flatten()
            });
            let Some(len) = len.filter(|&n| n <= MAX_BODY) else {
                out.push(Err(format!("a header without a length: {head:?}")));
                self.buf.drain(..end + 4);
                continue;
            };
            if self.buf.len() < end + 4 + len {
                break;
            }
            let body: Vec<u8> = self.buf.drain(..end + 4 + len).skip(end + 4).collect();
            out.push(serde_json::from_slice(&body).map_err(|e| format!("not JSON ({e}): {}", String::from_utf8_lossy(&body[..body.len().min(200)]))));
        }
        out
    }
}

/// What a position's `character` counts: UTF-16 units (the protocol's
/// own), bytes, or characters, as the server and weft agreed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Encoding {
    Utf8,
    #[default]
    Utf16,
    Utf32,
}

impl Encoding {
    /// The server's word for it (`positionEncoding`); UTF-16 for anything
    /// else, as the protocol has it.
    pub fn named(name: &str) -> Encoding {
        match name {
            "utf-8" => Encoding::Utf8,
            "utf-32" => Encoding::Utf32,
            _ => Encoding::Utf16,
        }
    }

    fn units(self, c: char) -> u32 {
        match self {
            Encoding::Utf8 => c.len_utf8() as u32,
            Encoding::Utf16 => c.len_utf16() as u32,
            Encoding::Utf32 => 1,
        }
    }
}

/// Where each line of a text starts, to turn the editor's places (a
/// character's index in the whole text) into the protocol's (a line and a
/// column in `Encoding` units) and back. A line ends at \n, \r\n or a lone
/// \r, as the protocol has it.
pub struct Lines<'a> {
    text: &'a str,
    /// Each line's start: its byte and its character index.
    starts: Vec<(usize, usize)>,
}

impl<'a> Lines<'a> {
    pub fn new(text: &'a str) -> Lines<'a> {
        let mut starts = vec![(0, 0)];
        let mut chars = text.char_indices().enumerate().peekable();
        while let Some((ci, (bi, c))) = chars.next() {
            let next = match c {
                '\n' => Some((bi + 1, ci + 1)),
                '\r' if chars.peek().map(|(_, (_, n))| *n) == Some('\n') => {
                    chars.next();
                    Some((bi + 2, ci + 2))
                }
                '\r' => Some((bi + 1, ci + 1)),
                _ => None,
            };
            if let Some(n) = next {
                starts.push(n);
            }
        }
        Lines { text, starts }
    }

    /// Line `n`'s text, without its end.
    fn line(&self, n: usize) -> &'a str {
        let from = self.starts[n].0;
        let to = self.starts.get(n + 1).map_or(self.text.len(), |s| s.0);
        self.text[from..to].trim_end_matches(['\n', '\r'])
    }

    /// The line and column of character `at` (past the end: the end).
    pub fn position(&self, at: usize, enc: Encoding) -> (u32, u32) {
        let n = self.starts.partition_point(|s| s.1 <= at) - 1;
        let col = self.line(n).chars().take(at - self.starts[n].1).map(|c| enc.units(c)).sum();
        (n as u32, col)
    }

    /// The character at a line and column: past a line's end, its end; past
    /// the last line, the text's end; inside a character (half of a
    /// surrogate pair, a byte of a letter), that character's start.
    pub fn offset(&self, line: u32, col: u32, enc: Encoding) -> usize {
        let Some(&(_, start)) = self.starts.get(line as usize) else {
            return self.text.chars().count();
        };
        let mut left = col;
        let mut k = 0;
        for c in self.line(line as usize).chars() {
            let u = enc.units(c);
            if u > left {
                break;
            }
            left -= u;
            k += 1;
        }
        start + k
    }

    pub fn count(&self) -> usize {
        self.starts.len()
    }
}

/// A path's `file:` URI: `/home/u/a b.rs` → `file:///home/u/a%20b.rs`,
/// `C:\src\x.rs` → `file:///C:/src/x.rs`, `\\srv\share\x` →
/// `file://srv/share/x`. Every byte but letters, digits, `-._~/` (and a
/// drive's colon) is %-escaped, a non-ASCII name as its UTF-8.
pub fn uri_of(path: &str) -> String {
    let esc = |s: &str| {
        let mut out = String::with_capacity(s.len());
        for b in s.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' => out.push(b as char),
                _ => out.push_str(&format!("%{b:02X}")),
            }
        }
        out
    };
    if let Some(unc) = path.strip_prefix(r"\\") {
        let unc = unc.replace('\\', "/");
        let (host, rest) = unc.split_once('/').unwrap_or((&unc, ""));
        return format!("file://{}/{}", esc(host), esc(rest));
    }
    let b = path.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return format!("file:///{}:{}", &path[..1], esc(&path[2..].replace('\\', "/")));
    }
    format!("file://{}", esc(path))
}

/// A `file:` URI's path, as the host writes paths (`windows`: with a drive
/// and backslashes); None for another scheme.
pub fn path_of(uri: &str, windows: bool) -> Option<String> {
    let rest = uri.strip_prefix("file://").or_else(|| uri.strip_prefix("FILE://"))?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let mut bytes = Vec::with_capacity(path.len());
    let pb = path.as_bytes();
    let mut i = 0;
    while i < pb.len() {
        let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
        if pb[i] == b'%' && i + 2 < pb.len() {
            if let (Some(h), Some(l)) = (hex(pb[i + 1]), hex(pb[i + 2])) {
                bytes.push(h << 4 | l);
                i += 3;
                continue;
            }
        }
        bytes.push(pb[i]);
        i += 1;
    }
    let path = String::from_utf8_lossy(&bytes).into_owned();
    if !windows {
        return Some(path);
    }
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return Some(format!(r"\\{host}{}", path.replace('/', "\\")));
    }
    let p = path.as_bytes();
    if p.len() >= 3 && p[0] == b'/' && p[1].is_ascii_alphabetic() && p[2] == b':' {
        return Some(path[1..].replace('/', "\\"));
    }
    Some(path.replace('/', "\\"))
}

/// A language as weft knows it: its files (by extension, or by name), the
/// files that mark its project's root, and the servers tried for it in
/// order, each with what it is started with (as the servers' own docs
/// have it, and Helix's and Neovim's tables).
pub struct Language {
    /// Its key in the settings, and the language a file has when no
    /// extension says otherwise.
    pub id: &'static str,
    pub name: &'static str,
    /// An extension and the protocol's language id for it.
    pub exts: &'static [(&'static str, &'static str)],
    /// Whole file names (Makefile-like), and their language id.
    pub files: &'static [(&'static str, &'static str)],
    pub roots: &'static [&'static str],
    pub servers: &'static [(&'static str, &'static [&'static str])],
    /// How to get a server, said when none is found.
    pub install: &'static str,
}

pub const LANGUAGES: &[Language] = &[
    Language {
        id: "rust",
        name: "Rust",
        exts: &[("rs", "rust")],
        files: &[],
        roots: &["Cargo.toml", "rust-project.json"],
        servers: &[("rust-analyzer", &[])],
        install: "rustup component add rust-analyzer",
    },
    Language {
        id: "python",
        name: "Python",
        exts: &[("py", "python"), ("pyi", "python")],
        files: &[],
        roots: &["pyproject.toml", "setup.py", "setup.cfg", "pyrightconfig.json", "requirements.txt"],
        servers: &[("pyright-langserver", &["--stdio"]), ("basedpyright-langserver", &["--stdio"]), ("pylsp", &[]), ("jedi-language-server", &[])],
        install: "pip install pyright (or: npm install -g pyright; pip install python-lsp-server)",
    },
    Language {
        id: "c",
        name: "C/C++",
        exts: &[("c", "c"), ("h", "c"), ("cc", "cpp"), ("cpp", "cpp"), ("cxx", "cpp"), ("hpp", "cpp"), ("hh", "cpp"), ("hxx", "cpp"), ("m", "objective-c"), ("mm", "objective-cpp")],
        files: &[],
        roots: &["compile_commands.json", "compile_flags.txt", ".clangd", "CMakeLists.txt", "meson.build", "Makefile"],
        servers: &[("clangd", &[])],
        install: "clangd from your system's packages (apt install clangd, brew install llvm) or LLVM's releases",
    },
    Language {
        id: "go",
        name: "Go",
        exts: &[("go", "go")],
        files: &[],
        roots: &["go.work", "go.mod"],
        servers: &[("gopls", &[])],
        install: "go install golang.org/x/tools/gopls@latest",
    },
    Language {
        id: "typescript",
        name: "TypeScript/JavaScript",
        exts: &[("ts", "typescript"), ("mts", "typescript"), ("cts", "typescript"), ("tsx", "typescriptreact"), ("js", "javascript"), ("mjs", "javascript"), ("cjs", "javascript"), ("jsx", "javascriptreact")],
        files: &[],
        roots: &["tsconfig.json", "jsconfig.json", "package.json"],
        servers: &[("typescript-language-server", &["--stdio"])],
        install: "npm install -g typescript typescript-language-server",
    },
    Language {
        id: "shellscript",
        name: "Shell",
        exts: &[("sh", "shellscript"), ("bash", "shellscript")],
        files: &[(".bashrc", "shellscript"), (".bash_profile", "shellscript"), (".profile", "shellscript")],
        roots: &[],
        servers: &[("bash-language-server", &["start"])],
        install: "npm install -g bash-language-server",
    },
    Language {
        id: "lua",
        name: "Lua",
        exts: &[("lua", "lua")],
        files: &[],
        roots: &[".luarc.json", ".luarc.jsonc"],
        servers: &[("lua-language-server", &[])],
        install: "lua-language-server from your system's packages or its releases",
    },
    Language {
        id: "zig",
        name: "Zig",
        exts: &[("zig", "zig"), ("zon", "zig")],
        files: &[],
        roots: &["build.zig"],
        servers: &[("zls", &[])],
        install: "zls from its releases (or your system's packages)",
    },
    Language {
        id: "java",
        name: "Java",
        exts: &[("java", "java")],
        files: &[],
        roots: &["pom.xml", "build.gradle", "build.gradle.kts", "settings.gradle"],
        servers: &[("jdtls", &[])],
        install: "jdtls (Eclipse JDT Language Server) from your system's packages, or its own script on PATH",
    },
    Language {
        id: "ruby",
        name: "Ruby",
        exts: &[("rb", "ruby")],
        files: &[("Gemfile", "ruby"), ("Rakefile", "ruby")],
        roots: &["Gemfile"],
        servers: &[("ruby-lsp", &[]), ("solargraph", &["stdio"])],
        install: "gem install ruby-lsp",
    },
    Language {
        id: "haskell",
        name: "Haskell",
        exts: &[("hs", "haskell"), ("lhs", "haskell")],
        files: &[],
        roots: &["stack.yaml", "cabal.project", "package.yaml", "hie.yaml"],
        servers: &[("haskell-language-server-wrapper", &["--lsp"])],
        install: "ghcup install hls",
    },
    Language {
        id: "ocaml",
        name: "OCaml",
        exts: &[("ml", "ocaml"), ("mli", "ocaml")],
        files: &[],
        roots: &["dune-project", "dune-workspace"],
        servers: &[("ocamllsp", &[])],
        install: "opam install ocaml-lsp-server",
    },
    Language {
        id: "json",
        name: "JSON",
        exts: &[("json", "json"), ("jsonc", "jsonc")],
        files: &[],
        roots: &[],
        servers: &[("vscode-json-language-server", &["--stdio"])],
        install: "npm install -g vscode-langservers-extracted",
    },
    Language {
        id: "yaml",
        name: "YAML",
        exts: &[("yaml", "yaml"), ("yml", "yaml")],
        files: &[],
        roots: &[],
        servers: &[("yaml-language-server", &["--stdio"])],
        install: "npm install -g yaml-language-server",
    },
    Language {
        id: "toml",
        name: "TOML",
        exts: &[("toml", "toml")],
        files: &[],
        roots: &[],
        servers: &[("taplo", &["lsp", "stdio"])],
        install: "cargo install taplo-cli --features lsp",
    },
    Language {
        id: "markdown",
        name: "Markdown",
        exts: &[("md", "markdown"), ("markdown", "markdown")],
        files: &[],
        roots: &[".marksman.toml"],
        servers: &[("marksman", &["server"])],
        install: "marksman from its releases (or brew install marksman)",
    },
];

/// The language of a file (by its name), and the protocol's id for it.
pub fn language_of(path: &str) -> Option<(&'static Language, &'static str)> {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    for l in LANGUAGES {
        if let Some((_, id)) = l.files.iter().find(|(f, _)| *f == name) {
            return Some((l, id));
        }
    }
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase())?;
    LANGUAGES.iter().find_map(|l| l.exts.iter().find(|(e, _)| *e == ext).map(|(_, id)| (l, *id)))
}

pub fn language(id: &str) -> Option<&'static Language> {
    LANGUAGES.iter().find(|l| l.id == id)
}

/// The folder a file's server works in: the nearest one up from it with
/// one of the language's root files, else the nearest with `.git`, else
/// the file's own. `exists` says whether a path is there (this PC's file
/// system, or a remote host's as the agent sees it).
pub fn root_of(file: &str, roots: &[&str], sep: char, exists: impl Fn(&str) -> bool) -> String {
    let dir = match file.rfind(['/', '\\']) {
        Some(0) => file[..1].to_string(),
        // A drive's root keeps its backslash ("C:" alone is another folder).
        Some(i) if file[..i].ends_with(':') => file[..=i].to_string(),
        Some(i) => file[..i].to_string(),
        None => ".".to_string(),
    };
    let ups = || {
        let mut d = Some(dir.clone());
        std::iter::from_fn(move || {
            let cur = d.take()?;
            let trimmed = cur.trim_end_matches(['/', '\\']);
            d = match trimmed.rfind(['/', '\\']) {
                Some(0) => (trimmed.len() > 1).then(|| trimmed[..1].to_string()),
                Some(i) if !trimmed[..i].ends_with(':') => Some(trimmed[..i].to_string()),
                Some(i) => (i + 1 < trimmed.len()).then(|| format!("{}{sep}", &trimmed[..i])),
                None => None,
            };
            Some(cur)
        })
    };
    let join = |d: &str, n: &str| if d.ends_with(['/', '\\']) { format!("{d}{n}") } else { format!("{d}{sep}{n}") };
    for markers in [roots, &[".git"][..]] {
        if markers.is_empty() {
            continue;
        }
        if let Some(d) = ups().find(|d| markers.iter().any(|m| exists(&join(d, m)))) {
            return d;
        }
    }
    dir
}

/// A message from a server, as weft takes it.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// The answer to a request of ours (`method` is what was asked).
    Reply { id: i64, method: String, result: Result<Value, String> },
    /// Something it tells (diagnostics, a log line, progress).
    Note { method: String, params: Value },
    /// Something it asks of weft, answered with `Session::answer`.
    Ask { id: Value, method: String, params: Value },
}

/// Weft's side of one server's conversation: the ids of what was asked,
/// what the server can do and how it counts columns, which files it has
/// open and at which version.
#[derive(Default)]
pub struct Session {
    next: i64,
    asked: HashMap<i64, String>,
    pub encoding: Encoding,
    pub capabilities: Value,
    /// Answered `initialize` (and was told `initialized`).
    pub ready: bool,
    /// Its name and version number ("gopls v0.11.0"), for the toolbar.
    pub server: String,
    /// Its name and version, as it said them (gopls: its build as JSON).
    pub server_said: String,
    versions: HashMap<String, i64>,
    /// What the server is to be given for `workspace/configuration` (the
    /// user's settings for it).
    pub settings: Value,
}

impl Session {
    pub fn new(settings: Value) -> Session {
        Session { next: 1, settings, ..Default::default() }
    }

    /// A request: its id, and the message.
    pub fn request(&mut self, method: &str, params: Value) -> (i64, Value) {
        let id = self.next;
        self.next += 1;
        self.asked.insert(id, method.to_string());
        (id, json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
    }

    pub fn notify(method: &str, params: Value) -> Value {
        json!({"jsonrpc": "2.0", "method": method, "params": params})
    }

    /// Asked, not yet answered.
    pub fn waiting(&self) -> usize {
        self.asked.len()
    }

    /// The first request: who weft is and what it understands (diagnostics,
    /// hover, definitions, references, symbols, whole-text sync; columns
    /// in UTF-8 if the server takes them, else UTF-16).
    pub fn initialize(&mut self, root: &str, pid: u32) -> (i64, Value) {
        let uri = uri_of(root);
        let name = root.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(root).to_string();
        let markup = json!({"contentFormat": ["markdown", "plaintext"]});
        let params = json!({
            "processId": pid,
            "clientInfo": {"name": "weft", "version": env!("CARGO_PKG_VERSION")},
            "rootUri": uri,
            "rootPath": root,
            "workspaceFolders": [{"uri": uri, "name": name}],
            "initializationOptions": self.settings.get("initializationOptions").cloned().unwrap_or(Value::Null),
            "capabilities": {
                "general": {"positionEncodings": ["utf-8", "utf-16"]},
                "workspace": {"configuration": true, "workspaceFolders": true},
                "window": {"workDoneProgress": true},
                "textDocument": {
                    "synchronization": {"dynamicRegistration": false, "didSave": true},
                    "publishDiagnostics": {"relatedInformation": false, "versionSupport": true},
                    "hover": markup,
                    "definition": {"linkSupport": true},
                    "declaration": {"linkSupport": true},
                    "typeDefinition": {"linkSupport": true},
                    "implementation": {"linkSupport": true},
                    "references": {},
                    "documentSymbol": {"hierarchicalDocumentSymbolSupport": true, "symbolKind": {"valueSet": (1..=26).collect::<Vec<u32>>()}},
                },
            },
        });
        self.request("initialize", params)
    }

    /// A message from the server, sorted out; its answer to `initialize`
    /// sets what it can do (and its columns' unit).
    pub fn take(&mut self, msg: Value) -> Option<Incoming> {
        let method = msg.get("method").and_then(Value::as_str).map(String::from);
        let id = msg.get("id").cloned().filter(|v| !v.is_null());
        match (method, id) {
            (Some(method), Some(id)) => Some(Incoming::Ask { id, method, params: msg.get("params").cloned().unwrap_or(Value::Null) }),
            (Some(method), None) => Some(Incoming::Note { method, params: msg.get("params").cloned().unwrap_or(Value::Null) }),
            (None, Some(id)) => {
                let id = id.as_i64()?;
                let method = self.asked.remove(&id)?;
                let result = match msg.get("error") {
                    // Overtaken (cancelled, or the text changed since): an
                    // empty error, nothing to say.
                    Some(e) if matches!(e["code"].as_i64(), Some(-32800 | -32801)) => Err(String::new()),
                    Some(e) => Err(e.get("message").and_then(Value::as_str).map(String::from).unwrap_or_else(|| e.to_string())),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                };
                if method == "initialize" {
                    if let Ok(r) = &result {
                        self.capabilities = r.get("capabilities").cloned().unwrap_or(Value::Null);
                        self.encoding = self.capabilities.get("positionEncoding").and_then(Value::as_str).map(Encoding::named).unwrap_or_default();
                        let info = &r["serverInfo"];
                        let (name, version) = (info["name"].as_str(), info["version"].as_str());
                        self.server = [name.map(str::to_string), version.map(version_number)].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                        self.server_said = [name, version].into_iter().flatten().collect::<Vec<_>>().join(" ");
                        self.ready = true;
                    }
                }
                Some(Incoming::Reply { id, method, result })
            }
            (None, None) => None,
        }
    }

    /// Weft's answer to what a server asks: its settings for each section
    /// it asks for, the folder it works in, and an empty yes to the rest
    /// (registering capabilities, progress tokens): never left waiting.
    pub fn answer(&self, id: Value, method: &str, params: &Value, root: &str) -> Value {
        let result = match method {
            "workspace/configuration" => {
                let items = params["items"].as_array().cloned().unwrap_or_default();
                Value::Array(
                    items
                        .iter()
                        .map(|it| {
                            let section = it["section"].as_str().unwrap_or("");
                            let mut v = &self.settings;
                            for part in section.split('.').filter(|p| !p.is_empty()) {
                                v = v.get(part).unwrap_or(&Value::Null);
                            }
                            v.clone()
                        })
                        .collect(),
                )
            }
            "workspace/workspaceFolders" => {
                let name = root.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(root);
                json!([{"uri": uri_of(root), "name": name}])
            }
            _ => Value::Null,
        };
        json!({"jsonrpc": "2.0", "id": id, "result": result})
    }

    /// A file opened in the editor: the server reads it from what weft has
    /// (not from disk), at version 1.
    pub fn open(&mut self, path: &str, language_id: &str, text: &str) -> Value {
        let uri = uri_of(path);
        self.versions.insert(uri.clone(), 1);
        Self::notify("textDocument/didOpen", json!({"textDocument": {"uri": uri, "languageId": language_id, "version": 1, "text": text}}))
    }

    pub fn is_open(&self, path: &str) -> bool {
        self.versions.contains_key(&uri_of(path))
    }

    /// Its text as it is now, whole (a file's text is sent whole on every
    /// change: simple, and as fast as a server reads it), at the next
    /// version. None when it is not open.
    pub fn change(&mut self, path: &str, text: &str) -> Option<Value> {
        let uri = uri_of(path);
        let v = self.versions.get_mut(&uri)?;
        *v += 1;
        Some(Self::notify("textDocument/didChange", json!({"textDocument": {"uri": uri, "version": *v}, "contentChanges": [{"text": text}]})))
    }

    pub fn version(&self, path: &str) -> Option<i64> {
        self.versions.get(&uri_of(path)).copied()
    }

    pub fn saved(&self, path: &str) -> Option<Value> {
        let uri = uri_of(path);
        self.versions.contains_key(&uri).then(|| Self::notify("textDocument/didSave", json!({"textDocument": {"uri": uri}})))
    }

    pub fn close(&mut self, path: &str) -> Option<Value> {
        let uri = uri_of(path);
        self.versions.remove(&uri)?;
        Some(Self::notify("textDocument/didClose", json!({"textDocument": {"uri": uri}})))
    }

    /// Whether the server said it does this (`hoverProvider` and the like:
    /// true, or its options).
    pub fn can(&self, provider: &str) -> bool {
        match self.capabilities.get(provider) {
            None | Some(Value::Null) | Some(Value::Bool(false)) => false,
            Some(_) => true,
        }
    }
}

/// A place in a file, as a server names it, read to the editor's terms.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: String,
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
}

/// The places in an answer to definition, references and their kind: one
/// Location, a list of them, or LocationLinks (their target's selection).
pub fn places(result: &Value, windows: bool) -> Vec<Place> {
    let one = |v: &Value| -> Option<Place> {
        let uri = v.get("uri").or_else(|| v.get("targetUri"))?.as_str()?;
        let range = v.get("targetSelectionRange").or_else(|| v.get("range")).or_else(|| v.get("targetRange"))?;
        let n = |p: &str, k: &str| range[p][k].as_u64().unwrap_or(0) as u32;
        Some(Place { path: path_of(uri, windows)?, line: n("start", "line"), col: n("start", "character"), end_line: n("end", "line"), end_col: n("end", "character") })
    };
    match result {
        Value::Array(a) => a.iter().filter_map(one).collect(),
        Value::Null => Vec::new(),
        v => one(v).into_iter().collect(),
    }
}

/// A symbol of a file, as its server lists it (documentSymbol): its name,
/// the server's words for it (a signature), what it is (SymbolKind), where
/// its name is, where it starts and ends (line, column), the symbols
/// within it. Columns in the server's units.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Symbol {
    pub name: String,
    pub detail: String,
    pub kind: u32,
    pub line: u32,
    pub col: u32,
    pub start: (u32, u32),
    pub end: (u32, u32),
    pub children: Vec<Symbol>,
}

/// The symbols in an answer to documentSymbol, in the order they are in
/// the file: DocumentSymbol's tree, or SymbolInformation's list (an older
/// server's) made one by where each is (one within another is its child).
pub fn symbols(result: &Value) -> Vec<Symbol> {
    fn at(range: &Value, p: &str) -> (u32, u32) {
        let n = |k: &str| range[p][k].as_u64().unwrap_or(0).min(u32::MAX as u64 - 1) as u32;
        (n("line"), n("character"))
    }
    fn one(v: &Value) -> Option<Symbol> {
        let range = v.get("range").or_else(|| v.get("location").map(|l| &l["range"]))?;
        let (line, col) = at(v.get("selectionRange").unwrap_or(range), "start");
        let mut children: Vec<Symbol> = v["children"].as_array().into_iter().flatten().filter_map(one).collect();
        children.sort_by_key(|s| s.start);
        let detail = v["detail"].as_str().unwrap_or("").to_string();
        Some(Symbol { name: v["name"].as_str()?.to_string(), detail, kind: v["kind"].as_u64().unwrap_or(0) as u32, line, col, start: at(range, "start"), end: at(range, "end"), children })
    }
    /// `s` into the last of `list` it is within, or after it.
    fn place(list: &mut Vec<Symbol>, s: Symbol) {
        match list.last_mut() {
            Some(p) if p.start <= s.start && s.end <= p.end && (p.start, p.end) != (s.start, s.end) => place(&mut p.children, s),
            _ => list.push(s),
        }
    }
    let Some(all) = result.as_array() else { return Vec::new() };
    let mut list: Vec<Symbol> = all.iter().filter_map(one).collect();
    // (The bigger first of two starting at once: it holds the other.)
    list.sort_by(|a, b| a.start.cmp(&b.start).then(b.end.cmp(&a.end)));
    if all.iter().any(|v| v.get("location").is_some()) {
        let mut tree = Vec::new();
        for s in list {
            place(&mut tree, s);
        }
        return tree;
    }
    list
}

/// What a symbol is, in words (LSP's SymbolKind).
pub fn kind_name(kind: u32) -> &'static str {
    const NAMES: [&str; 26] = [
        "file", "module", "namespace", "package", "class", "method", "property", "field", "constructor", "enum", "interface", "function", "variable", "constant", "string", "number", "boolean", "array", "object", "key", "null",
        "enum member", "struct", "event", "operator", "type parameter",
    ];
    kind.checked_sub(1).and_then(|k| NAMES.get(k as usize)).copied().unwrap_or("symbol")
}

/// A hover's text, whatever shape it came in (MarkupContent, a
/// MarkedString, a list of them); a code block's fences kept.
pub fn hover_text(result: &Value) -> String {
    fn one(v: &Value) -> String {
        match v {
            Value::String(s) => s.clone(),
            Value::Object(o) => match (o.get("language").and_then(Value::as_str), o.get("value").and_then(Value::as_str)) {
                (Some(lang), Some(code)) => format!("```{lang}\n{code}\n```"),
                // Plain text as markdown that reads as it: its marks
                // escaped, each line its own, its indent kept (&nbsp;).
                (None, Some(text)) if o.get("kind").and_then(Value::as_str) == Some("plaintext") => text
                    .lines()
                    .map(|l| {
                        let l = l.trim_end();
                        let body = l.trim_start();
                        let indent: usize = l[..l.len() - body.len()].chars().map(|c| if c == '\t' { 4 } else { 1 }).sum();
                        "&nbsp;".repeat(indent) + &body.chars().map(|c| if c.is_ascii_punctuation() { format!("\\{c}") } else { c.to_string() }).collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("  \n"),
                (None, Some(text)) => text.to_string(),
                _ => String::new(),
            },
            Value::Array(a) => a.iter().map(one).filter(|s| !s.is_empty()).collect::<Vec<_>>().join("\n\n"),
            _ => String::new(),
        }
    }
    one(result.get("contents").unwrap_or(&Value::Null)).trim().to_string()
}

/// How bad a diagnostic is (the protocol's 1-4; none said: an error).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error = 1,
    Warning = 2,
    Info = 3,
    Hint = 4,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    pub line: u32,
    pub col: u32,
    pub end_line: u32,
    pub end_col: u32,
    pub severity: Severity,
    pub message: String,
    /// Who said it and its code (`rustc E0308`, `Pyright reportMissingImports`).
    pub source: String,
}

/// A `textDocument/publishDiagnostics`: the file's path, the version of
/// its text they are about (if the server said), and the diagnostics.
pub fn diagnostics(params: &Value, windows: bool) -> Option<(String, Option<i64>, Vec<Diagnostic>)> {
    let path = path_of(params["uri"].as_str()?, windows)?;
    let list = params["diagnostics"].as_array().map(|a| {
        a.iter()
            .map(|d| {
                let n = |p: &str, k: &str| d["range"][p][k].as_u64().unwrap_or(0) as u32;
                let severity = match d["severity"].as_u64() {
                    Some(2) => Severity::Warning,
                    Some(3) => Severity::Info,
                    Some(4) => Severity::Hint,
                    _ => Severity::Error,
                };
                let code = match &d["code"] {
                    Value::String(s) => s.clone(),
                    Value::Number(n) => n.to_string(),
                    _ => String::new(),
                };
                let source = [d["source"].as_str().unwrap_or(""), &code].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join(" ");
                Diagnostic { line: n("start", "line"), col: n("start", "character"), end_line: n("end", "line"), end_col: n("end", "character"), severity, message: d["message"].as_str().unwrap_or("").to_string(), source }
            })
            .collect()
    });
    Some((path, params["version"].as_i64(), list.unwrap_or_default()))
}

/// A language server for tests (weft's and the app's): see lsp_fake.py.
#[doc(hidden)]
pub const FAKE_SERVER: &str = include_str!("lsp_fake.py");

/// Folders where installers put language servers but which a PATH may
/// lack (weft started from a menu or the Dock has a short one): Cargo's,
/// Go's, npm's, pip's --user, Homebrew's, ghcup's.
fn usual_dirs() -> Vec<std::path::PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from);
    let mut v = Vec::new();
    if let Some(h) = &home {
        for d in [".cargo/bin", ".local/bin", "go/bin", ".npm-global/bin", ".ghcup/bin", ".bun/bin"] {
            v.push(h.join(d));
        }
    }
    if cfg!(windows) {
        if let Some(a) = std::env::var_os("APPDATA") {
            v.push(std::path::PathBuf::from(a).join("npm"));
        }
    } else {
        for d in ["/usr/local/bin", "/opt/homebrew/bin", "/opt/local/bin", "/snap/bin"] {
            v.push(d.into());
        }
    }
    v
}

static LOGIN_PATH: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();

/// Whether the login shell's PATH is known (always on Windows, which has
/// none); the first call starts reading it on a thread of its own, as it
/// may take seconds.
pub fn login_path_ready() -> bool {
    static ASKED: std::sync::Once = std::sync::Once::new();
    if cfg!(windows) || LOGIN_PATH.get().is_some() {
        return true;
    }
    ASKED.call_once(|| {
        std::thread::spawn(|| {
            login_path();
        });
    });
    false
}

/// The login shell's PATH on macOS and Linux (`$SHELL -l`), once: what a
/// terminal of the user's has, where weft started from a menu has less.
/// None on Windows, or when the shell says nothing in three seconds.
fn login_path() -> Option<&'static str> {
    LOGIN_PATH.get_or_init(|| {
        if cfg!(windows) {
            return None;
        }
        let shell = std::env::var("SHELL").ok().filter(|s| !s.is_empty())?;
        let mut child = std::process::Command::new(shell)
            .args(["-l", "-c", "printf '\\n@weft-path@%s@\\n' \"$PATH\""])
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let end = std::time::Instant::now() + std::time::Duration::from_secs(3);
        while child.try_wait().ok()?.is_none() {
            if std::time::Instant::now() > end {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let mut out = String::new();
        std::io::Read::read_to_string(&mut child.stdout.take()?, &mut out).ok()?;
        let at = out.rfind("@weft-path@")?;
        out[at + 11..].split('@').next().map(String::from)
    })
    .as_deref()
}

/// Where a server's program is on this PC: a path (with a separator) as it
/// is if it is a file; a name looked for on PATH (on Windows with PATHEXT's
/// endings, as npm's `.cmd` ones), then the login shell's PATH, then the
/// usual install folders.
pub fn find_program(name: &str) -> Option<std::path::PathBuf> {
    if name.contains(['/', '\\']) {
        let p = std::path::PathBuf::from(name);
        return p.is_file().then_some(p);
    }
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(p) = login_path() {
        dirs.extend(std::env::split_paths(p));
    }
    dirs.extend(usual_dirs());
    let exts: Vec<String> = if cfg!(windows) {
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        std::iter::once(String::new()).chain(pathext.split(';').filter(|e| !e.is_empty()).map(|e| e.to_ascii_lowercase())).collect()
    } else {
        vec![String::new()]
    };
    for d in dirs {
        for e in &exts {
            // A name with no ending on Windows is no program (a shell
            // script npm puts beside its .cmd).
            if cfg!(windows) && e.is_empty() && !name.contains('.') {
                continue;
            }
            let p = d.join(format!("{name}{e}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// What a running server said: a message, a message that could not be
/// read, a line of its stderr, its end (and why).
#[derive(Debug)]
pub enum Event {
    Msg(Value),
    Bad(String),
    Log(String),
    End(String),
}

/// A server running on this PC: its messages read on one thread, its
/// stderr on another, what is sent written on a third (a server busy
/// indexing does not read: the window does not wait for it).
pub struct LocalServer {
    tx: Option<std::sync::mpsc::Sender<Vec<u8>>>,
    rx: std::sync::mpsc::Receiver<Event>,
    child: Option<std::process::Child>,
    tree: crate::pty::Tree,
    pub pid: u32,
}

impl LocalServer {
    pub fn start(program: &std::path::Path, args: &[String], root: &str, wake: impl Fn() + Send + Clone + 'static) -> Result<LocalServer, String> {
        use std::io::{BufRead, Read, Write};
        use std::process::{Command, Stdio};
        let mut cmd = Command::new(program);
        cmd.args(args).current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        }
        // A group of its own: ended with what it started (its group was
        // weft's, which kill_tree never ends: nothing was).
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            cmd.process_group(0);
        }
        let mut child = cmd.spawn().map_err(|e| format!("{}: {e}", program.display()))?;
        let pid = child.id();
        // (Ended with weft, should weft end first.)
        let tree = crate::pty::Tree::owned(pid);
        let mut stdin = child.stdin.take().ok_or("no stdin")?;
        let mut stdout = child.stdout.take().ok_or("no stdout")?;
        let stderr = child.stderr.take().ok_or("no stderr")?;
        let (etx, rx) = std::sync::mpsc::channel();
        let (tx, wrx) = std::sync::mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            for bytes in wrx {
                if stdin.write_all(&bytes).and_then(|_| stdin.flush()).is_err() {
                    break;
                }
            }
        });
        let (out_tx, out_wake) = (etx.clone(), wake.clone());
        std::thread::spawn(move || {
            let mut reader = Reader::default();
            let mut buf = vec![0u8; 64 << 10];
            let why = loop {
                match stdout.read(&mut buf) {
                    Ok(0) => break "it ended".to_string(),
                    Ok(n) => {
                        for m in reader.push(&buf[..n]) {
                            let _ = out_tx.send(match m {
                                Ok(v) => Event::Msg(v),
                                Err(e) => Event::Bad(e),
                            });
                        }
                        out_wake();
                    }
                    Err(e) => break e.to_string(),
                }
            };
            let _ = out_tx.send(Event::End(why));
            out_wake();
        });
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stderr).lines() {
                let Ok(line) = line else { break };
                if etx.send(Event::Log(line)).is_err() {
                    break;
                }
                wake();
            }
        });
        Ok(LocalServer { tx: Some(tx), rx, child: Some(child), tree, pid })
    }

    pub fn send(&self, msg: &Value) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(frame(msg));
        }
    }

    pub fn poll(&self) -> Vec<Event> {
        self.rx.try_iter().collect()
    }
}

impl Drop for LocalServer {
    /// Its input closed (a server ends when it reads nothing more), and two
    /// seconds later, if it has not, it and what it started are ended.
    fn drop(&mut self) {
        self.tx = None;
        let Some(mut child) = self.child.take() else { return };
        let tree = std::mem::replace(&mut self.tree, crate::pty::Tree::of(0));
        std::thread::spawn(move || {
            let end = std::time::Instant::now() + std::time::Duration::from_secs(2);
            while std::time::Instant::now() < end {
                if let Ok(Some(_)) = child.try_wait() {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            crate::pty::end_child(&mut child, &tree, std::time::Duration::from_secs(2));
        });
    }
}

/// A server's version as a number: the first word with a digit
/// ("clangd version 18.1.6 windows …": 18.1.6), or gopls's "Version" of
/// the build it says as JSON; a version with no digit as it is.
pub fn version_number(said: &str) -> String {
    let said = said.trim();
    if said.starts_with('{') {
        if let Some(v) = serde_json::from_str::<Value>(said).ok().and_then(|v| v["Version"].as_str().map(str::to_string)) {
            return v;
        }
    }
    said.split_whitespace().map(|w| w.trim_matches(|c: char| c == '(' || c == ')' || c == ',')).find(|w| w.chars().any(|c| c.is_ascii_digit())).unwrap_or(said).chars().take(40).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Messages come whole however a server's output is cut (a byte at a
    /// time, two in one read), a header's case and order and extra fields
    /// as servers write them; a header without a length or a body that is
    /// no JSON is said and skipped, and what follows is still read.
    #[test]
    fn a_servers_messages_are_read_however_they_come() {
        let a = json!({"jsonrpc": "2.0", "id": 1, "result": {"x": "한글 é 👍"}});
        let b = json!({"jsonrpc": "2.0", "method": "window/logMessage", "params": {"message": "hi"}});
        let mut bytes = frame(&a);
        bytes.extend(b"content-type: application/vscode-jsonrpc; charset=utf-8\r\ncontent-length: ");
        let body = serde_json::to_vec(&b).unwrap();
        bytes.extend(format!("{}\r\n\r\n", body.len()).as_bytes());
        bytes.extend(&body);
        let mut r = Reader::default();
        let got: Vec<Value> = bytes.iter().flat_map(|byte| r.push(std::slice::from_ref(byte))).map(Result::unwrap).collect();
        assert_eq!(got, [a.clone(), b.clone()]);
        let mut r = Reader::default();
        assert_eq!(r.push(&bytes).into_iter().map(Result::unwrap).collect::<Vec<_>>(), [a.clone(), b]);
        let mut r = Reader::default();
        let mut bad = b"X-Thing: 1\r\n\r\nContent-Length: 3\r\n\r\n{x}".to_vec();
        bad.extend(frame(&a));
        let got = r.push(&bad);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got[0].is_err() && got[1].is_err());
        assert_eq!(got[2].as_ref().unwrap(), &a);
    }

    /// A column counts UTF-16 units (an emoji is 2, a Korean letter 1),
    /// bytes (a Korean letter is 3) or characters, as agreed; lines end at
    /// \n, \r\n or \r; a column past a line's end or inside a character
    /// lands at the end or that character's start.
    #[test]
    fn places_in_a_line_count_as_agreed() {
        let text = "a한👍b\r\nx\ry\n\nlast";
        let l = Lines::new(text);
        assert_eq!(l.count(), 5);
        // 'b' is character 3 of line 0.
        assert_eq!(l.position(3, Encoding::Utf16), (0, 4));
        assert_eq!(l.position(3, Encoding::Utf8), (0, 1 + 3 + 4));
        assert_eq!(l.position(3, Encoding::Utf32), (0, 3));
        for enc in [Encoding::Utf8, Encoding::Utf16, Encoding::Utf32] {
            for at in 0..text.chars().count() {
                let (line, col) = l.position(at, enc);
                let back = l.offset(line, col, enc);
                // A line end's \n of \r\n is the line's end too.
                assert!(back == at || (text.chars().nth(at) == Some('\n') && back == at - 1), "{enc:?} {at}: {line}:{col} -> {back}");
            }
        }
        // "x" is line 1, "y" line 2 (a lone \r ends a line), "last" line 4.
        assert_eq!(l.offset(1, 0, Encoding::Utf16), 6);
        assert_eq!(l.offset(2, 0, Encoding::Utf16), 8);
        assert_eq!(l.offset(4, 2, Encoding::Utf16), 13);
        // Inside the emoji (its second UTF-16 unit, a middle byte): its start.
        assert_eq!(l.offset(0, 3, Encoding::Utf16), 2);
        assert_eq!(l.offset(0, 5, Encoding::Utf8), 2);
        // Past the line's end, the last line, the text.
        assert_eq!(l.offset(0, 99, Encoding::Utf16), 4);
        assert_eq!(l.offset(9, 0, Encoding::Utf16), text.chars().count());
        assert_eq!(l.position(999, Encoding::Utf16), (4, 4));
    }

    /// Paths as URIs and back, on POSIX and Windows hosts: spaces, %,
    /// #, Korean, a drive, a UNC share; and URIs as servers write them (a
    /// lower-case drive, an escaped colon, localhost).
    #[test]
    fn paths_and_uris_go_both_ways() {
        for p in ["/home/u/a b/x.rs", "/tmp/100%/#1?.py", "/srv/한글/파일.go", "/"] {
            let u = uri_of(p);
            assert!(u.starts_with("file:///") && !u.contains(' ') && !u.contains('#') && !u.contains('?'), "{u}");
            assert_eq!(path_of(&u, false).as_deref(), Some(p));
        }
        assert_eq!(uri_of("/home/u/a b.rs"), "file:///home/u/a%20b.rs");
        assert_eq!(uri_of(r"C:\src\my proj\main.rs"), "file:///C:/src/my%20proj/main.rs");
        assert_eq!(uri_of(r"\\srv\share\x.c"), "file://srv/share/x.c");
        for p in [r"C:\src\my proj\main.rs", r"D:\한글\x.py", r"\\srv\share\x.c"] {
            assert_eq!(path_of(&uri_of(p), true).as_deref(), Some(p));
        }
        assert_eq!(path_of("file:///c%3A/src/x.rs", true).as_deref(), Some(r"c:\src\x.rs"));
        assert_eq!(path_of("file://localhost/C:/x.rs", true).as_deref(), Some(r"C:\x.rs"));
        assert_eq!(path_of("file://localhost/home/u/x.rs", false).as_deref(), Some("/home/u/x.rs"));
        assert_eq!(path_of("untitled:Untitled-1", false), None);
        // A % not followed by two hex digits stays as it is.
        assert_eq!(path_of("file:///a%zz/b%", false).as_deref(), Some("/a%zz/b%"));
    }

    /// A file's language by its extension (any case) or its whole name;
    /// none for others.
    #[test]
    fn a_files_language_is_known_by_its_name() {
        let id = |p: &str| language_of(p).map(|(l, id)| (l.id, id));
        assert_eq!(id("/x/main.rs"), Some(("rust", "rust")));
        assert_eq!(id(r"C:\x\App.TSX"), Some(("typescript", "typescriptreact")));
        assert_eq!(id("/x/lib.h"), Some(("c", "c")));
        assert_eq!(id("/x/Gemfile"), Some(("ruby", "ruby")));
        assert_eq!(id("/x/README"), None);
        assert_eq!(id("/x/.hidden"), None);
        assert!(LANGUAGES.iter().all(|l| !l.servers.is_empty() && !l.install.is_empty()));
        let mut ids: Vec<_> = LANGUAGES.iter().map(|l| l.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), LANGUAGES.len(), "one entry per language");
    }

    /// A server's folder: the nearest with the language's root file, else
    /// with .git, else the file's own; up to / or a drive's root.
    #[test]
    fn a_servers_folder_is_found_up_from_the_file() {
        let have = |set: &'static [&'static str]| move |p: &str| set.contains(&p);
        let roots = &["Cargo.toml"][..];
        assert_eq!(root_of("/w/proj/crates/a/src/lib.rs", roots, '/', have(&["/w/proj/crates/a/Cargo.toml", "/w/proj/Cargo.toml", "/w/.git"])), "/w/proj/crates/a");
        assert_eq!(root_of("/w/proj/src/lib.rs", roots, '/', have(&["/w/.git"])), "/w");
        assert_eq!(root_of("/w/proj/src/lib.rs", roots, '/', have(&[])), "/w/proj/src");
        assert_eq!(root_of("/lib.rs", roots, '/', have(&["/Cargo.toml"])), "/");
        assert_eq!(root_of(r"C:\w\p\src\x.rs", roots, '\\', have(&[r"C:\w\p\Cargo.toml"])), r"C:\w\p");
        assert_eq!(root_of(r"C:\x.rs", roots, '\\', have(&[r"C:\Cargo.toml"])), r"C:\");
        assert_eq!(root_of(r"C:\w\x.rs", roots, '\\', have(&[r"C:\.git"])), r"C:\");
    }

    /// The conversation: a request's answer is matched to what was asked
    /// (an error as Err), initialize's answer sets the columns' unit and
    /// what the server does; the server's own requests are answered (its
    /// settings by section, the folder, null to the rest); files open,
    /// change (whole, version by version) and close.
    #[test]
    fn a_conversation_with_a_server() {
        let mut s = Session::new(json!({"rust-analyzer": {"cargo": {"features": "all"}}, "python": {"analysis": {"typeCheckingMode": "basic"}}}));
        let (id, init) = s.initialize("/w/proj", 42);
        assert_eq!(init["method"], "initialize");
        assert_eq!(init["params"]["rootUri"], "file:///w/proj");
        assert_eq!(init["params"]["capabilities"]["general"]["positionEncodings"], json!(["utf-8", "utf-16"]));
        let got = s.take(json!({"jsonrpc": "2.0", "id": id, "result": {"capabilities": {"positionEncoding": "utf-8", "hoverProvider": true, "definitionProvider": {"workDoneProgress": true}, "referencesProvider": false}, "serverInfo": {"name": "rust-analyzer", "version": "1.84"}}}));
        assert!(matches!(got, Some(Incoming::Reply { ref method, result: Ok(_), .. }) if method == "initialize"), "{got:?}");
        assert!(s.ready && s.encoding == Encoding::Utf8 && s.server == "rust-analyzer 1.84");
        // The number of a version said at length (as rust-analyzer, clangd
        // and gopls say theirs).
        assert_eq!(version_number("1.96.0 (ac68faa2 2026-05-25)"), "1.96.0");
        assert_eq!(version_number("clangd version 18.1.6 windows x86_64-pc-windows-msvc"), "18.1.6");
        assert_eq!(version_number(r#"{"GoVersion":"go1.20.3","Main":{"Version":"v0.11.0"},"Version":"v0.11.0"}"#), "v0.11.0");
        assert_eq!(version_number("nightly"), "nightly");
        assert_eq!(version_number(""), "");
        assert!(s.can("hoverProvider") && s.can("definitionProvider") && !s.can("referencesProvider") && !s.can("renameProvider"));
        let (id2, _) = s.request("textDocument/hover", json!({}));
        assert_eq!(s.waiting(), 1);
        assert_eq!(s.take(json!({"id": id2, "error": {"code": -32801, "message": "content modified"}})), Some(Incoming::Reply { id: id2, method: "textDocument/hover".into(), result: Err(String::new()) }));
        assert_eq!(s.waiting(), 0);
        assert_eq!(s.take(json!({"id": 999, "result": null})), None, "an answer to nothing asked");
        let ask = s.take(json!({"jsonrpc": "2.0", "id": "c1", "method": "workspace/configuration", "params": {"items": [{"section": "rust-analyzer.cargo"}, {"section": "python"}, {"section": "nope"}, {}]}}));
        let Some(Incoming::Ask { id, method, params }) = ask else { panic!("{ask:?}") };
        let a = s.answer(id, &method, &params, "/w/proj");
        assert_eq!(a["id"], "c1");
        assert_eq!(a["result"], json!([{"features": "all"}, {"analysis": {"typeCheckingMode": "basic"}}, null, s.settings]));
        assert_eq!(s.answer(json!(7), "client/registerCapability", &json!({}), "/w")["result"], Value::Null);
        assert_eq!(s.answer(json!(8), "workspace/workspaceFolders", &json!(null), "/w/proj/")["result"], json!([{"uri": "file:///w/proj/", "name": "proj"}]));
        assert!(matches!(s.take(json!({"method": "window/logMessage", "params": {"message": "m"}})), Some(Incoming::Note { .. })));
        assert_eq!(s.change("/w/proj/a.rs", "x"), None, "not open: nothing sent");
        let o = s.open("/w/proj/a.rs", "rust", "fn main() {}");
        assert_eq!(o["params"]["textDocument"]["version"], 1);
        let c = s.change("/w/proj/a.rs", "fn main() { }").unwrap();
        assert_eq!((c["params"]["textDocument"]["version"].as_i64(), c["params"]["contentChanges"][0]["text"].as_str()), (Some(2), Some("fn main() { }")));
        assert_eq!(s.version("/w/proj/a.rs"), Some(2));
        assert!(s.saved("/w/proj/a.rs").is_some() && s.close("/w/proj/a.rs").is_some() && s.close("/w/proj/a.rs").is_none());
    }

    /// A server run on this PC, the whole conversation: started in its
    /// folder, initialized (its settings asked for and given), a file
    /// opened with Korean and an emoji before a word, its diagnostics,
    /// hover, definition and references at the right columns after a
    /// change; then its input closed, it ends. One that dies says so, with
    /// what it wrote to stderr.
    #[test]
    fn a_local_server_from_start_to_end() {
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("weft-lsp-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake.py");
        std::fs::write(&script, FAKE_SERVER).unwrap();
        let Some(py) = find_program(crate::pty::tests::python()) else { return };
        let root = dir.display().to_string();
        let file = dir.join("a.txt").display().to_string();
        let start = |extra: &[&str]| {
            let mut args = vec![script.display().to_string()];
            args.extend(extra.iter().map(|s| s.to_string()));
            LocalServer::start(&py, &args, &root, || {}).unwrap()
        };
        // What came until `want`, each message as the session took it.
        let wait = |srv: &LocalServer, s: &mut Session, want: &dyn Fn(&Event) -> bool| -> Vec<(Event, Option<Incoming>)> {
            let end = Instant::now() + Duration::from_secs(20);
            let mut seen = Vec::new();
            while Instant::now() < end {
                for e in srv.poll() {
                    let took = match &e {
                        Event::Msg(m) => s.take(m.clone()),
                        _ => None,
                    };
                    if let Some(Incoming::Ask { id, method, params }) = &took {
                        srv.send(&s.answer(id.clone(), method, params, &root));
                        continue;
                    }
                    let done = want(&e);
                    seen.push((e, took));
                    if done {
                        return seen;
                    }
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            panic!("not seen in 20 s: {seen:?}");
        };
        let srv = start(&[]);
        let mut s = Session::new(json!({"fake": {"level": 2}}));
        let (_, init) = s.initialize(&root, std::process::id());
        srv.send(&init);
        wait(&srv, &mut s, &|e| matches!(e, Event::Msg(m) if m["id"] == 1));
        assert!(s.ready && s.server == "fake-lsp 1.0" && s.encoding == Encoding::Utf16);
        srv.send(&Session::notify("initialized", json!({})));
        let seen = wait(&srv, &mut s, &|e| matches!(e, Event::Msg(m) if m["method"] == "window/logMessage"));
        assert!(seen.iter().any(|e| matches!(&e.0, Event::Msg(m) if m["params"]["message"] == r#"settings: [{"level": 2}]"#)), "{seen:?}");
        let text = "한👍 bad word\nword bad\n";
        srv.send(&s.open(&file, "plaintext", text));
        let seen = wait(&srv, &mut s, &|e| matches!(e, Event::Msg(m) if m["method"] == "textDocument/publishDiagnostics"));
        let Some((Event::Msg(m), _)) = seen.last() else { panic!() };
        let (path, version, d) = diagnostics(&m["params"], cfg!(windows)).unwrap();
        assert_eq!((path.as_str(), version, d.len()), (file.as_str(), Some(1), 2));
        let lines = Lines::new(text);
        // "bad" is characters 3..6 of the text: 한 is one UTF-16 unit, 👍 two.
        assert_eq!((d[0].line, d[0].col, d[0].end_col), (0, 4, 7));
        assert_eq!(lines.offset(d[0].line, d[0].col, s.encoding), 3);
        let text2 = "한👍 bad word\nword word\n";
        srv.send(&s.change(&file, text2).unwrap());
        let seen = wait(&srv, &mut s, &|e| matches!(e, Event::Msg(m) if m["method"] == "textDocument/publishDiagnostics"));
        let Some((Event::Msg(m), _)) = seen.last() else { panic!() };
        assert_eq!(diagnostics(&m["params"], cfg!(windows)).unwrap().2.len(), 1);
        let lines = Lines::new(text2);
        let (l, c) = lines.position(8, s.encoding); // inside the first "word"
        let at = json!({"textDocument": {"uri": uri_of(&file)}, "position": {"line": l, "character": c}});
        for (method, n) in [("textDocument/hover", 0), ("textDocument/definition", 1), ("textDocument/references", 3)] {
            let (id, req) = s.request(method, at.clone());
            srv.send(&req);
            let mut seen = wait(&srv, &mut s, &|e| matches!(e, Event::Msg(m) if m["id"] == id));
            let Some((_, Some(Incoming::Reply { result: Ok(r), .. }))) = seen.pop() else { panic!("{seen:?}") };
            if method.ends_with("hover") {
                assert_eq!(hover_text(&r), "word `word`");
            } else {
                let p = places(&r, cfg!(windows));
                assert_eq!(p.len(), n, "{method}: {r}");
                assert_eq!((p[0].path.as_str(), lines.offset(p[0].line, p[0].col, s.encoding)), (file.as_str(), 7));
            }
        }
        let (_, bye) = s.request("shutdown", Value::Null);
        srv.send(&bye);
        srv.send(&Session::notify("exit", Value::Null));
        wait(&srv, &mut s, &|e| matches!(e, Event::End(_)));
        drop(srv);
        // One that dies as a file opens: its end, and its stderr.
        let srv = start(&["--crash-on-open"]);
        let mut s = Session::new(Value::Null);
        srv.send(&s.initialize(&root, 1).1);
        srv.send(&s.open(&file, "plaintext", "x"));
        let seen = wait(&srv, &mut s, &|e| matches!(e, Event::End(_)));
        assert!(seen.iter().any(|e| matches!(&e.0, Event::Log(l) if l.contains("crashing as asked"))) || {
            // stderr may come after the end: a moment more for it.
            std::thread::sleep(Duration::from_millis(300));
            srv.poll().iter().any(|e| matches!(e, Event::Log(l) if l.contains("crashing as asked")))
        }, "{seen:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A server on a remote host, through the agent: the first program of
    /// the list that is there is started (none: which were looked for),
    /// its messages come as events in order, weft's are written in the
    /// order sent (a hundred changes, the last one's diagnostics last),
    /// its stderr comes as log lines; stopped, it ends, and the agent's
    /// end ends what it still runs.
    #[test]
    fn a_remote_server_through_the_agent() {
        use std::io::{BufRead, Write};
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("weft-lsp-agent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake.py");
        std::fs::write(&script, FAKE_SERVER).unwrap();
        let py = crate::pty::tests::python();
        let agent = concat!(env!("CARGO_MANIFEST_DIR"), "/../../remote/agent.py");
        let mut child = std::process::Command::new(py)
            .arg("-u")
            .arg(agent)
            .env("PYTHONIOENCODING", "utf-8")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<Value>();
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                let _ = tx.send(serde_json::from_str(&line).unwrap());
            }
        });
        let mut put = |v: Value| writeln!(stdin, "{v}").unwrap();
        let until = |want: &dyn Fn(&Value) -> bool| -> Vec<Value> {
            let end = Instant::now() + Duration::from_secs(20);
            let mut seen = Vec::new();
            while let Ok(v) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                let done = want(&v);
                seen.push(v);
                if done {
                    return seen;
                }
            }
            panic!("not seen in 20 s: {seen:?}");
        };
        until(&|v| v["event"] == "ready");
        // A line that is no request (a number, a list) is passed over: the
        // agent goes on (it ended on one, taken for lsp_send).
        put(json!(5));
        put(json!([1]));
        put(json!({"id": 9, "op": "hello"}));
        assert_eq!(until(&|v| v["id"] == 9).pop().unwrap()["ok"], true, "still answers");
        let root = dir.display().to_string();
        // A file's folder found as root_of finds it; lines of files read.
        let sub = dir.join("proj").join("src");
        std::fs::create_dir_all(&sub).unwrap();
        std::fs::write(dir.join("proj").join("Cargo.toml"), "").unwrap();
        std::fs::write(sub.join("a.rs"), "one\r\ntwo 한\nthree").unwrap();
        let a_rs = sub.join("a.rs").display().to_string();
        put(json!({"id": 10, "op": "lsp_root", "path": a_rs, "markers": ["Cargo.toml"]}));
        let r = until(&|v| v["id"] == 10).pop().unwrap();
        assert_eq!(r["root"].as_str(), Some(dir.join("proj").display().to_string().as_str()), "{r}");
        put(json!({"id": 11, "op": "lsp_root", "path": a_rs, "markers": ["nothing-like-it"]}));
        let r = until(&|v| v["id"] == 11).pop().unwrap();
        assert_eq!(r["root"].as_str(), Some(sub.display().to_string().as_str()), "no marker and no .git: its own folder ({r})");
        put(json!({"id": 12, "op": "lines", "files": {a_rs.clone(): [2, 1, 3], "/no/such/file": [1]}}));
        let r = until(&|v| v["id"] == 12).pop().unwrap();
        assert_eq!(r["files"][&a_rs], json!({"1": "one", "2": "two 한", "3": "three"}));
        assert_eq!(r["files"]["/no/such/file"], json!({}));
        put(json!({"id": 1, "op": "lsp_start", "sid": 7, "root": root, "cmds": [["weft-no-such-server"], ["also-not-there", "--stdio"]]}));
        let r = until(&|v| v["id"] == 1).pop().unwrap();
        assert_eq!((r["ok"].as_bool(), r["error"].as_str()), (Some(false), Some("OSError: not found: weft-no-such-server, also-not-there")));
        let prog = find_program(py).unwrap().display().to_string();
        put(json!({"id": 2, "op": "lsp_start", "sid": 7, "root": root, "cmds": [["weft-no-such-server"], [prog, script.display().to_string()]]}));
        let r = until(&|v| v["id"] == 2).pop().unwrap();
        assert_eq!(r["ok"], true, "{r}");
        let mut s = Session::new(Value::Null);
        let send = |put: &mut dyn FnMut(Value), m: Value| put(json!({"id": 0, "op": "lsp_send", "sid": 7, "msg": m}));
        send(&mut put, s.initialize(&root, 1).1);
        until(&|v| v["event"] == "lsp" && v["msg"]["id"] == 1);
        let file = dir.join("b.txt").display().to_string();
        send(&mut put, s.open(&file, "plaintext", "x"));
        for n in 0..100 {
            send(&mut put, s.change(&file, &format!("{}bad", "x ".repeat(n))).unwrap());
        }
        let seen = until(&|v| v["msg"]["params"]["version"] == 101);
        let versions: Vec<i64> = seen.iter().filter_map(|v| v["msg"]["params"]["version"].as_i64()).collect();
        assert_eq!(versions, (1..=101).collect::<Vec<_>>(), "in the order sent");
        // Its stderr, then its end, as it dies.
        put(json!({"id": 3, "op": "lsp_start", "sid": 8, "root": root, "cmds": [[prog, script.display().to_string(), "--crash-on-open"]]}));
        until(&|v| v["id"] == 3);
        put(json!({"id": 0, "op": "lsp_send", "sid": 8, "msg": s.initialize(&root, 1).1}));
        put(json!({"id": 0, "op": "lsp_send", "sid": 8, "msg": Session::notify("textDocument/didOpen", json!({"textDocument": {"uri": uri_of(&file), "languageId": "x", "version": 1, "text": ""}}))}));
        let seen = until(&|v| v["sid"] == 8 && v.get("end").is_some());
        let logged = seen.iter().any(|v| v["log"].as_str().is_some_and(|l| l.contains("crashing as asked")));
        // stderr may come after the end.
        assert!(logged || !until(&|v| v["sid"] == 8 && v["log"].as_str().is_some_and(|l| l.contains("crashing as asked"))).is_empty());
        put(json!({"id": 4, "op": "lsp_stop", "sid": 7}));
        // Its end comes, then the answer (given once it has ended).
        let seen = until(&|v| v["id"] == 4);
        assert!(seen.iter().any(|v| v["sid"] == 7 && v.get("end").is_some()) && seen.last().unwrap()["ok"] == true, "{seen:?}");
        // Stopped before it was started (weft's stop there first): it is
        // not left running.
        put(json!({"id": 6, "op": "lsp_stop", "sid": 10}));
        until(&|v| v["id"] == 6);
        put(json!({"id": 7, "op": "lsp_start", "sid": 10, "root": root, "cmds": [[prog, script.display().to_string()]]}));
        let r = until(&|v| v["id"] == 7).pop().unwrap();
        assert_eq!((r["ok"].as_bool(), r["error"].as_str()), (Some(false), Some("OSError: stopped before it started")));
        // The agent's end ends a server it still runs.
        put(json!({"id": 5, "op": "lsp_start", "sid": 9, "root": root, "cmds": [[prog, script.display().to_string()]]}));
        let r = until(&|v| v["id"] == 5).pop().unwrap();
        let pid = r["pid"].as_u64().unwrap() as u32;
        drop(stdin);
        let end = Instant::now() + Duration::from_secs(10);
        while child.try_wait().unwrap().is_none() {
            assert!(Instant::now() < end, "the agent did not end");
            std::thread::sleep(Duration::from_millis(50));
        }
        let end = Instant::now() + Duration::from_secs(5);
        while crate::pty::process_alive(pid) {
            assert!(Instant::now() < end, "its server ended with it");
            std::thread::sleep(Duration::from_millis(50));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A program is found by name on PATH (on Windows with its PATHEXT
    /// ending), a path is taken as it is when it is a file, and nothing
    /// is found for a name that is nowhere.
    #[test]
    fn a_servers_program_is_found() {
        let py = find_program(crate::pty::tests::python()).expect("python on PATH");
        assert!(py.is_file());
        assert_eq!(find_program(&py.display().to_string()), Some(py.clone()));
        assert_eq!(find_program("weft-no-such-language-server"), None);
        assert_eq!(find_program("/no/such/dir/x"), None);
    }

    /// Answers read to the editor's terms: definitions as one Location, a
    /// list, LocationLinks (the target's name, not its whole body); hover
    /// in each of its shapes; diagnostics with their severity and source.
    #[test]
    fn answers_are_read_as_the_editor_needs_them() {
        let r = |l: u32, c: u32, el: u32, ec: u32| json!({"start": {"line": l, "character": c}, "end": {"line": el, "character": ec}});
        let loc = json!({"uri": "file:///w/a.rs", "range": r(3, 4, 3, 9)});
        let p = Place { path: "/w/a.rs".into(), line: 3, col: 4, end_line: 3, end_col: 9 };
        assert_eq!(places(&loc, false), [p]);
        assert_eq!(places(&json!([loc.clone(), loc]), false).len(), 2);
        let link = json!([{"targetUri": "file:///C:/w/b.rs", "targetRange": r(10, 0, 20, 1), "targetSelectionRange": r(10, 7, 10, 10)}]);
        assert_eq!(places(&link, true), [Place { path: r"C:\w\b.rs".into(), line: 10, col: 7, end_line: 10, end_col: 10 }]);
        assert!(places(&Value::Null, false).is_empty());
        assert_eq!(hover_text(&json!({"contents": {"kind": "markdown", "value": " **x** "}})), "**x**");
        // A file's symbols: a tree as it is (in the file's order, the name's
        // place its selection's), or a flat list made one by where each is.
        let r = |a: u32, b: u32, c: u32, d: u32| json!({"start": {"line": a, "character": b}, "end": {"line": c, "character": d}});
        let tree = json!([
            {"name": "b", "kind": 12, "range": r(9, 0, 9, 9), "selectionRange": r(9, 3, 9, 4)},
            {"name": "A", "detail": "struct A", "kind": 23, "range": r(0, 0, 5, 1), "selectionRange": r(0, 7, 0, 8), "children": [
                {"name": "y", "kind": 8, "range": r(3, 4, 3, 9)}, {"name": "x", "kind": 8, "range": r(1, 4, 1, 9), "selectionRange": r(1, 4, 1, 5)}]},
        ]);
        let got = symbols(&tree);
        assert_eq!(got.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), ["A", "b"]);
        assert_eq!((got[0].line, got[0].col, got[0].start, got[0].end, got[0].kind, got[0].detail.as_str()), (0, 7, (0, 0), (5, 1), 23, "struct A"));
        assert_eq!(got[0].children.iter().map(|s| (s.name.as_str(), s.line, s.col)).collect::<Vec<_>>(), [("x", 1, 4), ("y", 3, 4)], "in order; no selection: the range's start");
        let loc = |name: &str, kind: u32, range: Value| json!({"name": name, "kind": kind, "location": {"uri": "file:///w/a.py", "range": range}});
        let flat = json!([loc("m", 6, r(1, 4, 2, 8)), loc("f", 12, r(5, 0, 6, 8)), loc("C", 5, r(0, 0, 3, 0)), loc("n", 6, r(3, 0, 3, 0)), loc("v", 13, r(2, 4, 2, 5))]);
        let got = symbols(&flat);
        let names = |l: &[Symbol]| l.iter().map(|s| s.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&got), ["C", "f"], "made a tree by where each is: {got:?}");
        assert_eq!(names(&got[0].children), ["m", "n"]);
        assert_eq!(names(&got[0].children[0].children), ["v"]);
        assert!(symbols(&Value::Null).is_empty() && symbols(&json!([{"kind": 1}])).is_empty());
        assert!(symbols(&json!([{"kind": 12, "range": r(0, 0, 1, 0)}])).is_empty(), "no name: left out");
        let odd = symbols(&json!([{"name": "", "kind": 12, "range": r(4, 0, 5, 0)}, {"name": "far", "kind": 12, "range": r(1, 0, 2, 0), "selectionRange": {"start": {"line": 1u64 << 40, "character": 0}, "end": {"line": 1u64 << 40, "character": 0}}}]));
        assert_eq!(odd.iter().map(|s| (s.name.as_str(), s.start.0)).collect::<Vec<_>>(), [("far", 1), ("", 4)], "in the file's order; an empty name kept");
        assert!(odd[0].line < u32::MAX, "a line past u32 not at its end (no overflow after)");
        let twins = symbols(&json!([loc("a", 12, r(1, 0, 2, 0)), loc("b", 12, r(1, 0, 2, 0))]));
        assert_eq!(names(&twins), ["a", "b"], "two of one range: side by side, not one in the other");
        assert_eq!((kind_name(12), kind_name(23), kind_name(0), kind_name(99)), ("function", "struct", "symbol", "symbol"));
        // Plain text: its marks escaped, its lines kept (hard breaks).
        assert_eq!(hover_text(&json!({"contents": {"kind": "plaintext", "value": "a_b *c*\n- d\n\t e "}})), "a\\_b \\*c\\*  \n\\- d  \n&nbsp;&nbsp;&nbsp;&nbsp;&nbsp;e");
        assert_eq!(hover_text(&json!({"contents": [{"language": "rust", "value": "fn f()"}, "doc"]})), "```rust\nfn f()\n```\n\ndoc");
        assert_eq!(hover_text(&json!({"contents": "plain"})), "plain");
        assert_eq!(hover_text(&json!(null)), "");
        let (path, version, list) = diagnostics(&json!({"uri": "file:///w/a.rs", "version": 4, "diagnostics": [
            {"range": r(1, 2, 1, 5), "severity": 2, "message": "unused", "source": "rustc", "code": "unused_variables"},
            {"range": r(0, 0, 0, 1), "message": "bad", "code": 2304},
        ]}), false)
        .unwrap();
        assert_eq!((path.as_str(), version), ("/w/a.rs", Some(4)));
        assert_eq!((list[0].severity, list[0].source.as_str()), (Severity::Warning, "rustc unused_variables"));
        assert_eq!((list[1].severity, list[1].source.as_str(), list[1].line), (Severity::Error, "2304", 0));
    }
}
