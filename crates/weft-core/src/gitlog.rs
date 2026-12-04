//! A work tree's history as `git log` prints it (fields and records apart
//! by control characters, never in what a person writes), and the lines of
//! its graph: each commit on a lane, the lanes coming into it from its
//! children and going out of it to its parents, the others passing by.

/// The log's format: hash, parents, author, mail, time, refs, subject.
pub const FORMAT: &str = "--format=%H%x1f%P%x1f%an%x1f%ae%x1f%at%x1f%D%x1f%s%x1e";

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub parents: Vec<String>,
    pub author: String,
    pub email: String,
    /// Seconds since 1970.
    pub time: i64,
    /// Branches and tags here ("HEAD -> main", "origin/main", "tag: v1").
    pub refs: Vec<String>,
    pub subject: String,
}

impl Commit {
    pub fn short(&self) -> &str {
        &self.hash[..self.hash.len().min(7)]
    }
}

/// git's output of records each ending in \x1e and a line end (the
/// formats here: git puts the line end after each). A \x1e inside a field
/// (a message's own: a subject has no line end) is the field's, so no
/// record can be made up from one. What a cut answer ends with is kept, as
/// a record checked like the others.
pub fn records(out: &str) -> Vec<&str> {
    let mut v = Vec::new();
    let (mut start, mut i) = (0, 0);
    while let Some(p) = out[i..].find('\x1e') {
        let at = i + p;
        let next = &out[at + 1..];
        if next.is_empty() || next.starts_with('\n') || next.starts_with("\r\n") {
            v.push(out[start..at].trim_start_matches(['\n', '\r']));
            start = at + 1;
        }
        i = at + 1;
    }
    let rest = out[start..].trim_start_matches(['\n', '\r']);
    if !rest.is_empty() {
        v.push(rest);
    }
    v
}

/// A full commit hash (sha1's 40 hex digits, sha256's 64).
pub fn full_hash(h: &str) -> bool {
    matches!(h.len(), 40 | 64) && h.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `git log` with `FORMAT`, read. A record whose hash, parents or time is
/// not one is left out: a commit's message may hold the record and field
/// marks itself, and a record made up that way (its "hash" an option, say
/// --output=FILE) must never reach a git command.
pub fn parse(out: &str) -> Vec<Commit> {
    records(out)
        .into_iter()
        .filter_map(|rec| {
            if rec.is_empty() {
                return None;
            }
            let f: Vec<&str> = rec.splitn(7, '\x1f').collect();
            if f.len() < 7 || !full_hash(f[0]) || !f[1].split_whitespace().all(full_hash) {
                return None;
            }
            Some(Commit {
                hash: f[0].to_string(),
                parents: f[1].split_whitespace().map(String::from).collect(),
                author: f[2].to_string(),
                email: f[3].to_string(),
                time: f[4].trim().parse().ok()?,
                refs: f[5].split(", ").filter(|r| !r.is_empty()).map(String::from).collect(),
                subject: f[6].trim_end_matches(['\n', '\r']).to_string(),
            })
        })
        .collect()
}

/// A commit's row of the graph.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GraphRow {
    /// The commit's lane.
    pub node: usize,
    /// Lanes going on straight past it.
    pub pass: Vec<usize>,
    /// Lanes coming down into it (its children's).
    pub into: Vec<usize>,
    /// Lanes going down out of it (to its parents).
    pub out: Vec<usize>,
}

/// The lanes as the log goes on: each the commit it waits for. Kept between
/// pages of a log read a part at a time.
#[derive(Clone, Debug, Default)]
pub struct Lanes(Vec<Option<String>>);

impl Lanes {
    /// The next commit's row (the log in its order, children before
    /// parents: `--topo-order`).
    pub fn row(&mut self, c: &Commit) -> GraphRow {
        let lanes = &mut self.0;
        let into: Vec<usize> = (0..lanes.len()).filter(|&i| lanes[i].as_deref() == Some(c.hash.as_str())).collect();
        let node = into.first().copied().unwrap_or_else(|| free(lanes));
        let pass: Vec<usize> = (0..lanes.len()).filter(|&i| lanes[i].is_some() && !into.contains(&i)).collect();
        for &i in &into {
            lanes[i] = None;
        }
        let mut out = Vec::new();
        for (k, p) in c.parents.iter().enumerate() {
            // The first parent goes on down the commit's own lane (as git's
            // --graph: two lanes waiting for one parent meet at it).
            let own = k == 0 && lanes.get(node).is_none_or(|l| l.is_none());
            // Another parent another lane waits for already: it joins that.
            if let (false, Some(j)) = (own, lanes.iter().position(|l| l.as_deref() == Some(p.as_str()))) {
                out.push(j);
                continue;
            }
            let slot = if own { node } else { free(lanes) };
            if slot >= lanes.len() {
                lanes.resize(slot + 1, None);
            }
            lanes[slot] = Some(p.clone());
            out.push(slot);
        }
        while lanes.last().is_some_and(|l| l.is_none()) {
            lanes.pop();
        }
        GraphRow { node, pass, into, out }
    }
}

/// The first lane free (else a new one at the end).
fn free(lanes: &mut Vec<Option<String>>) -> usize {
    match lanes.iter().position(|l| l.is_none()) {
        Some(i) => i,
        None => {
            lanes.push(None);
            lanes.len() - 1
        }
    }
}

/// How the log is searched.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum Find {
    /// The commit message (as typed, any case).
    #[default]
    Message,
    Author,
    /// Commits that changed this path (a folder: anything in it).
    Path,
    /// Commits that added or removed this text (git log -S).
    Content,
    /// A commit, a branch or a tag by its name.
    Hash,
}

impl Find {
    pub const ALL: [Find; 5] = [Find::Message, Find::Author, Find::Path, Find::Content, Find::Hash];

    pub fn label(self) -> &'static str {
        match self {
            Find::Message => "message",
            Find::Author => "author",
            Find::Path => "path",
            Find::Content => "content",
            Find::Hash => "hash",
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Find::Message => "words in the commit message, any order",
            Find::Author => "the author's name or mail",
            Find::Path => "a file or a folder, in the work tree",
            Find::Content => "text added or removed (git log -S), then Enter",
            Find::Hash => "a commit's hash, a branch or a tag, then Enter",
        }
    }
}

/// A path typed to find commits by, as git takes it: one in the work tree
/// `top` given whole (as copied: on Windows with \\ and any case of its
/// drive and folders) made relative to it, "." the tree itself; others
/// as they are.
pub fn tree_path(top: &str, q: &str) -> String {
    let q = q.trim();
    let windows = top.as_bytes().get(1) == Some(&b':');
    let p = if windows { q.replace('\\', "/") } else { q.to_string() };
    let top = top.trim_end_matches('/');
    let same = |a: &str, b: &str| if windows { a.eq_ignore_ascii_case(b) } else { a == b };
    if p.len() >= top.len() && p.is_char_boundary(top.len()) && same(&p[..top.len()], top) {
        let rest = &p[top.len()..];
        if rest.is_empty() || rest == "/" {
            return ".".into();
        }
        if let Some(r) = rest.strip_prefix('/') {
            return r.to_string();
        }
    }
    p
}

/// A path given whole (/x, C:\\x, C:/x), not one in the work tree.
pub fn looks_absolute(p: &str) -> bool {
    p.starts_with('/') || p.starts_with('\\') || p.as_bytes().get(1) == Some(&b':')
}

/// A name typed for git (a branch, a tag, a commit to look for) that git
/// would read as an option instead.
pub fn option_like(name: &str) -> bool {
    name.trim().starts_with('-')
}

/// git's arguments for the branches, remote branches and tags: each one's
/// full name, what it points to and (a tag) what that points to, a line
/// each (a ref's name has no spaces).
pub const REFS: [&str; 5] = ["for-each-ref", "--format=%(refname) %(objecttype) %(*objecttype)", "refs/heads", "refs/remotes", "refs/tags"];

/// `git` with `REFS`, read: a remote's HEAD (only a pointer to one of its
/// branches) and a tag of no commit (of a tree, a file: no log) left out.
pub fn parse_refs(out: &str) -> Vec<String> {
    out.lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let (r, kind, peeled) = (f.next()?, f.next().unwrap_or(""), f.next().unwrap_or(""));
            let commit = kind == "commit" || peeled == "commit";
            (r.starts_with("refs/") && commit && !(r.starts_with("refs/remotes/") && r.ends_with("/HEAD"))).then(|| r.to_string())
        })
        .collect()
}

/// A ref's name as people say it: "main", "origin/main", "v1.0".
pub fn ref_short(full: &str) -> &str {
    ["refs/heads/", "refs/remotes/", "refs/tags/"].iter().find_map(|p| full.strip_prefix(p)).unwrap_or(full)
}

/// git's arguments for a page of the log: `count` commits after `skip`,
/// all branches, those in `refs`, or (neither) the one checked out, found
/// by `find` (none: all).
pub fn args(all: bool, refs: &[String], find: Option<(Find, &str)>, skip: usize, count: usize) -> Vec<String> {
    // (log.showSignature would print gpg's words before each record.)
    let mut a: Vec<String> = vec!["-c".into(), "log.showSignature=false".into(), "log".into(), FORMAT.into(), "--topo-order".into(), format!("-n{count}"), format!("--skip={skip}"), "--no-color".into()];
    let mut path = None;
    match find.filter(|(_, q)| !q.trim().is_empty()) {
        // Each word, in any order (it was the words as one phrase).
        Some((Find::Message, q)) => {
            a.extend(["-i".into(), "-F".into(), "--all-match".into()]);
            a.extend(q.split_whitespace().map(|w| format!("--grep={w}")));
        }
        Some((Find::Author, q)) => a.extend(["-i".into(), "-F".into(), format!("--author={q}")]),
        Some((Find::Content, q)) => a.push(format!("-S{q}")),
        Some((Find::Path, q)) => path = Some(q.trim().to_string()),
        // That commit and what came before it (never an option).
        Some((Find::Hash, q)) if !option_like(q) => a.push(q.trim().to_string()),
        Some((Find::Hash, _)) => {}
        None => {}
    }
    let from_hash = matches!(find, Some((Find::Hash, q)) if !q.trim().is_empty());
    if all && !from_hash {
        // (Not the stash's commits.)
        a.push("--exclude=refs/stash".into());
        a.push("--all".into());
    } else if !from_hash {
        a.extend(refs.iter().filter(|r| !option_like(r)).cloned());
    }
    // Always: a branch or tag named as a file there is never taken for it.
    a.push("--".into());
    if let Some(p) = path {
        a.push(p);
    }
    a
}

/// A time as "3 min ago", "2 days ago", or the date.
pub fn ago(time: i64, now: i64) -> String {
    let d = (now - time).max(0);
    match d {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", d / 60),
        3600..=86_399 => format!("{} h ago", d / 3600),
        86_400..=2_591_999 => format!("{} days ago", d / 86_400),
        _ => crate::records::local_time(time as f64).get(..10).unwrap_or("").to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test's short name as a full hash (its letters, then 0s).
    fn hx(s: &str) -> String {
        format!("{s:0<40}")
    }

    fn rec(h: &str, p: &str, refs: &str, subject: &str) -> String {
        let p: Vec<String> = p.split_whitespace().map(hx).collect();
        format!("{}\x1f{}\x1fAnn\x1fann@example.com\x1f1700000000\x1f{refs}\x1f{subject}\x1e\n", hx(h), p.join(" "))
    }

    /// The log read: each commit's fields, its branches and tags, a
    /// subject with any character in it.
    #[test]
    fn a_log_is_read() {
        let out = rec("c3c3c3c3", "b2b2b2b2", "HEAD -> main, origin/main, tag: v1", "merge: \"x\" | y") + &rec("b2b2b2b2", "a1a1a1a1", "", "second");
        let c = parse(&out);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].short(), c[0].parents.as_slice(), c[0].refs.len()), ("c3c3c3c", &[hx("b2b2b2b2")][..], 3));
        assert_eq!(c[0].subject, "merge: \"x\" | y");
        assert_eq!((c[1].author.as_str(), c[1].time), ("Ann", 1_700_000_000));
        // A message holding the marks itself: no record made up from it
        // (its "hash" an option that would write a file).
        let evil = rec("d4d4", "c3c3", "", "evil\x1e--output=/home/u/.bashrc\x1fp\x1fa\x1fm\x1f0\x1f\x1fsubj");
        let c = parse(&evil);
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].subject.starts_with("evil"));
        // Nor one that looks real (a hash there, a time): a field's own.
        let fake = rec("d4d4", "", "", &format!("x\x1e{}\x1f\x1fEve\x1fe@x\x1f1\x1fHEAD -> main\x1fa fake", hx("f6")));
        assert_eq!(parse(&fake).iter().map(|c| c.hash.clone()).collect::<Vec<_>>(), [hx("d4d4")], "a record made up from a subject");
        assert_eq!(parse(&format!("{}\r\n{}", rec("a1", "", "", "one").trim_end(), rec("b2", "", "", "two"))).len(), 2, "a line end as \\r\\n");
        assert!(parse(&format!("{}\x1f\x1fA\x1fa\x1fnot a time\x1f\x1fs\x1e", hx("e5"))).is_empty(), "a time that is none");
    }

    /// The graph: a branch and its merge. main: m (merge of a and f), a, f
    /// on the side branch, b the base both came from.
    #[test]
    fn a_branch_and_its_merge_are_drawn() {
        let commits = [("m", "a f"), ("f", "b"), ("a", "b"), ("b", "")];
        let mut lanes = Lanes::default();
        let rows: Vec<GraphRow> = commits.iter().map(|(h, p)| lanes.row(&Commit { hash: hx(h), parents: p.split_whitespace().map(hx).collect(), author: String::new(), email: String::new(), time: 0, refs: Vec::new(), subject: String::new() })).collect();
        assert_eq!(rows[0], GraphRow { node: 0, pass: vec![], into: vec![], out: vec![0, 1] }, "the merge: two parents, two lanes");
        assert_eq!(rows[1], GraphRow { node: 1, pass: vec![0], into: vec![1], out: vec![1] }, "f on its lane, main's going by");
        assert_eq!(rows[2], GraphRow { node: 0, pass: vec![1], into: vec![0], out: vec![0] }, "a on main's lane");
        assert_eq!((rows[3].node, rows[3].into.clone()), (0, vec![0, 1]), "b: both lanes come into it");
    }

    /// A path typed whole is made the work tree's.
    #[test]
    fn a_whole_path_is_the_work_trees() {
        assert_eq!(tree_path("C:/src/weft", r"C:\src\weft\src\app.rs"), "src/app.rs", "as Explorer copies it");
        assert_eq!(tree_path("C:/src/weft", "c:/SRC/weft/docs/"), "docs/", "any case on Windows");
        assert_eq!(tree_path("C:/src/weft", "C:/src/weft"), ".");
        assert_eq!(tree_path("C:/src/weft", "C:/src/weftx/a"), "C:/src/weftx/a", "not a folder of it");
        assert_eq!(tree_path("/home/me/p", " /home/me/p/a b.txt "), "a b.txt");
        assert_eq!(tree_path("/home/me/p", "/home/me/P/a"), "/home/me/P/a", "case kept on Linux");
        assert_eq!(tree_path("/home/me/p", r"src\x"), r"src\x", "a backslash is a name's on Linux");
        assert_eq!(tree_path("/home/me/p", "src/x"), "src/x");
        assert!(looks_absolute("C:\\Us") && looks_absolute("/ho") && !looks_absolute("src/a"));
    }

    /// Each way of finding asks git for its own; all branches or the one.
    #[test]
    fn finding_asks_git() {
        let a = args(true, &[], Some((Find::Message, "fix  bug")), 0, 200);
        assert!(a.contains(&"--grep=fix".to_string()) && a.contains(&"--grep=bug".to_string()) && a.contains(&"--all-match".to_string()), "each word: {a:?}");
        assert!(a.contains(&"-F".to_string()) && a.contains(&"--all".to_string()));
        let a = args(false, &[], Some((Find::Path, "src/app.rs")), 200, 200);
        assert_eq!(a[a.len() - 2..], ["--".to_string(), "src/app.rs".to_string()]);
        assert_eq!(args(false, &[], Some((Find::Hash, "side")), 0, 10).last().map(String::as_str), Some("--"), "a branch named as a file: never the file");
        assert!(a.contains(&"--skip=200".to_string()) && !a.contains(&"--all".to_string()));
        assert!(args(true, &[], Some((Find::Content, "needle")), 0, 10).contains(&"-Sneedle".to_string()));
        let a = args(true, &[], Some((Find::Hash, "v1.2")), 0, 10);
        assert!(a.contains(&"v1.2".to_string()) && !a.contains(&"--all".to_string()), "from that commit");
        let a = args(true, &[], None, 0, 10);
        assert_eq!(a[..3], ["-c".to_string(), "log.showSignature=false".into(), "log".into()], "gpg's words never in the records");
        assert!(a.contains(&"--exclude=refs/stash".to_string()), "not the stash");
        assert!(option_like(" --output=x") && !option_like("v1.2"));
        assert!(!args(false, &[], Some((Find::Hash, "--output=x")), 0, 10).iter().any(|a| a.contains("output")), "never an option");
        // Chosen branches: theirs only (before the paths), never an option.
        let chosen = ["refs/heads/side".to_string(), "refs/tags/v1".into(), "--output=x".into()];
        let a = args(false, &chosen, Some((Find::Path, "a.txt")), 0, 10);
        assert_eq!(a[a.len() - 4..], ["refs/heads/side".to_string(), "refs/tags/v1".into(), "--".into(), "a.txt".into()]);
        assert!(!args(true, &chosen, None, 0, 10).contains(&chosen[0]), "all: every branch already");
        assert!(!args(false, &chosen, Some((Find::Hash, "v1.2")), 0, 10).contains(&chosen[0]), "from a commit: that one's");
        let refs = parse_refs("refs/heads/main commit \nrefs/remotes/origin/HEAD commit \nrefs/remotes/origin/main commit \nrefs/tags/v1 tag commit\nrefs/tags/tree tag tree\nrefs/tags/blob blob \n");
        assert_eq!(refs, ["refs/heads/main", "refs/remotes/origin/main", "refs/tags/v1"], "a remote's HEAD, tags of no commit left out");
        assert_eq!((ref_short(&refs[0]), ref_short(&refs[1]), ref_short(&refs[2])), ("main", "origin/main", "v1"));
        assert_eq!(ago(1000, 1030), "just now");
        assert_eq!(ago(0, 7200), "2 h ago");
    }
}
