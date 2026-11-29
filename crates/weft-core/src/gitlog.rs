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

/// `git log` with `FORMAT`, read.
pub fn parse(out: &str) -> Vec<Commit> {
    out.split('\x1e')
        .filter_map(|rec| {
            let rec = rec.trim_start_matches(['\n', '\r']);
            if rec.is_empty() {
                return None;
            }
            let f: Vec<&str> = rec.splitn(7, '\x1f').collect();
            if f.len() < 7 || f[0].len() < 7 {
                return None;
            }
            Some(Commit {
                hash: f[0].to_string(),
                parents: f[1].split_whitespace().map(String::from).collect(),
                author: f[2].to_string(),
                email: f[3].to_string(),
                time: f[4].trim().parse().unwrap_or(0),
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
            Find::Message => "words in the commit message",
            Find::Author => "the author's name or mail",
            Find::Path => "a file or a folder (relative to the work tree)",
            Find::Content => "text added or removed by the commit (git log -S)",
            Find::Hash => "a commit's hash, a branch or a tag",
        }
    }
}

/// A name typed for git (a branch, a tag, a commit to look for) that git
/// would read as an option instead.
pub fn option_like(name: &str) -> bool {
    name.trim().starts_with('-')
}

/// git's arguments for a page of the log: `count` commits after `skip`,
/// all branches or the one checked out, found by `find` (none: all).
pub fn args(all: bool, find: Option<(Find, &str)>, skip: usize, count: usize) -> Vec<String> {
    // (log.showSignature would print gpg's words before each record.)
    let mut a: Vec<String> = vec!["-c".into(), "log.showSignature=false".into(), "log".into(), FORMAT.into(), "--topo-order".into(), format!("-n{count}"), format!("--skip={skip}"), "--no-color".into()];
    let mut path = None;
    match find.filter(|(_, q)| !q.trim().is_empty()) {
        Some((Find::Message, q)) => a.extend(["-i".into(), "-F".into(), format!("--grep={q}")]),
        Some((Find::Author, q)) => a.extend(["-i".into(), "-F".into(), format!("--author={q}")]),
        Some((Find::Content, q)) => a.push(format!("-S{q}")),
        Some((Find::Path, q)) => path = Some(q.trim().to_string()),
        // That commit and what came before it (never an option).
        Some((Find::Hash, q)) if !option_like(q) => a.push(q.trim().to_string()),
        Some((Find::Hash, _)) => {}
        None => {}
    }
    if all && !matches!(find, Some((Find::Hash, q)) if !q.trim().is_empty()) {
        // (Not the stash's commits.)
        a.push("--exclude=refs/stash".into());
        a.push("--all".into());
    }
    if let Some(p) = path {
        a.push("--".into());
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

    fn rec(h: &str, p: &str, refs: &str, subject: &str) -> String {
        format!("{h}\x1f{p}\x1fAnn\x1fann@example.com\x1f1700000000\x1f{refs}\x1f{subject}\x1e\n")
    }

    /// The log read: each commit's fields, its branches and tags, a
    /// subject with any character in it.
    #[test]
    fn a_log_is_read() {
        let out = rec("c3c3c3c3", "b2b2b2b2", "HEAD -> main, origin/main, tag: v1", "merge: \"x\" | y") + &rec("b2b2b2b2", "a1a1a1a1", "", "second");
        let c = parse(&out);
        assert_eq!(c.len(), 2);
        assert_eq!((c[0].short(), c[0].parents.as_slice(), c[0].refs.len()), ("c3c3c3c", &["b2b2b2b2".to_string()][..], 3));
        assert_eq!(c[0].subject, "merge: \"x\" | y");
        assert_eq!((c[1].author.as_str(), c[1].time), ("Ann", 1_700_000_000));
    }

    /// The graph: a branch and its merge. main: m (merge of a and f), a, f
    /// on the side branch, b the base both came from.
    #[test]
    fn a_branch_and_its_merge_are_drawn() {
        let commits = [("m", "a f"), ("f", "b"), ("a", "b"), ("b", "")];
        let mut lanes = Lanes::default();
        let rows: Vec<GraphRow> = commits.iter().map(|(h, p)| lanes.row(&Commit { hash: format!("{h}000000"), parents: p.split_whitespace().map(|x| format!("{x}000000")).collect(), author: String::new(), email: String::new(), time: 0, refs: Vec::new(), subject: String::new() })).collect();
        assert_eq!(rows[0], GraphRow { node: 0, pass: vec![], into: vec![], out: vec![0, 1] }, "the merge: two parents, two lanes");
        assert_eq!(rows[1], GraphRow { node: 1, pass: vec![0], into: vec![1], out: vec![1] }, "f on its lane, main's going by");
        assert_eq!(rows[2], GraphRow { node: 0, pass: vec![1], into: vec![0], out: vec![0] }, "a on main's lane");
        assert_eq!((rows[3].node, rows[3].into.clone()), (0, vec![0, 1]), "b: both lanes come into it");
    }

    /// Each way of finding asks git for its own; all branches or the one.
    #[test]
    fn finding_asks_git() {
        let a = args(true, Some((Find::Message, "fix bug")), 0, 200);
        assert!(a.contains(&"--grep=fix bug".to_string()) && a.contains(&"-F".to_string()) && a.contains(&"--all".to_string()));
        let a = args(false, Some((Find::Path, "src/app.rs")), 200, 200);
        assert_eq!(a[a.len() - 2..], ["--".to_string(), "src/app.rs".to_string()]);
        assert!(a.contains(&"--skip=200".to_string()) && !a.contains(&"--all".to_string()));
        assert!(args(true, Some((Find::Content, "needle")), 0, 10).contains(&"-Sneedle".to_string()));
        let a = args(true, Some((Find::Hash, "v1.2")), 0, 10);
        assert!(a.contains(&"v1.2".to_string()) && !a.contains(&"--all".to_string()), "from that commit");
        let a = args(true, None, 0, 10);
        assert_eq!(a[..3], ["-c".to_string(), "log.showSignature=false".into(), "log".into()], "gpg's words never in the records");
        assert!(a.contains(&"--exclude=refs/stash".to_string()), "not the stash");
        assert!(option_like(" --output=x") && !option_like("v1.2"));
        assert!(!args(false, Some((Find::Hash, "--output=x")), 0, 10).iter().any(|a| a.contains("output")), "never an option");
        assert_eq!(ago(1000, 1030), "just now");
        assert_eq!(ago(0, 7200), "2 h ago");
    }
}
