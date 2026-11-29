//! A work tree's branches, remote branches, tags and stashes as git lists
//! them (fields and records apart by control characters), and git's
//! arguments for what is done with them: check out, make, rename, delete,
//! stash, apply, pop, drop.

use crate::gitlog::option_like;

/// `git for-each-ref`'s arguments: each ref's full name, its commit, `*`
/// for the one checked out, its upstream and how far from it, its time
/// and its subject (an annotated tag's own message). (for-each-ref's
/// `%1f` is a byte by its hex, as log's `%x1f`.)
pub const REF_ARGS: [&str; 5] = [
    "for-each-ref",
    "--format=%(refname)%1f%(objectname)%1f%(objecttype)%1f%(*objecttype)%1f%(HEAD)%1f%(upstream:short)%1f%(upstream:track,nobracket)%1f%(creatordate:unix)%1f%(contents:subject)%1e",
    "refs/heads",
    "refs/remotes",
    "refs/tags",
];

/// `git stash list`'s arguments: its name (stash@{0}), commit, time, what it says.
pub const STASH_ARGS: [&str; 3] = ["stash", "list", "--format=%gd%x1f%H%x1f%ct%x1f%gs%x1e"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefKind {
    Branch,
    Remote,
    Tag,
}

impl RefKind {
    pub fn of(full: &str) -> Option<RefKind> {
        if full.starts_with("refs/heads/") {
            Some(RefKind::Branch)
        } else if full.starts_with("refs/remotes/") {
            Some(RefKind::Remote)
        } else if full.starts_with("refs/tags/") {
            Some(RefKind::Tag)
        } else {
            None
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ref {
    /// refs/heads/main, refs/remotes/origin/main, refs/tags/v1.
    pub full: String,
    pub kind: RefKind,
    /// Its full hash (a tag's own, for an annotated one).
    pub hash: String,
    /// The branch checked out.
    pub head: bool,
    pub upstream: String,
    /// "ahead 1, behind 2", "gone", or nothing (up to date or none).
    pub track: String,
    pub time: i64,
    pub subject: String,
}

impl Ref {
    /// Its name as people say it: main, origin/main, v1.
    pub fn name(&self) -> &str {
        crate::gitlog::ref_short(&self.full)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stash {
    /// stash@{0}: its place now (the next ones move up when one goes).
    pub name: String,
    pub hash: String,
    pub time: i64,
    /// "WIP on main: 1234567 subject", "On main: the message given".
    pub subject: String,
}

/// `git` with `REF_ARGS`, read: a remote's HEAD (only a pointer to one of
/// its branches) and a tag of no commit (a tree's, a file's) left out; so
/// is a record that is none (a tag's message may hold the marks itself:
/// a made-up one's name or hash would reach git).
pub fn parse_refs(out: &str) -> Vec<Ref> {
    crate::gitlog::records(out)
        .into_iter()
        .filter_map(|rec| {
            let f: Vec<&str> = rec.splitn(9, '\x1f').collect();
            if f.len() < 9 || !crate::gitlog::full_hash(f[1]) || !(f[2] == "commit" || f[3] == "commit") {
                return None;
            }
            let full = f[0].to_string();
            let kind = RefKind::of(&full)?;
            let name = crate::gitlog::ref_short(&full);
            if name.is_empty() || option_like(name) || name.contains(|c: char| c.is_whitespace() || c.is_control()) || (kind == RefKind::Remote && full.ends_with("/HEAD")) {
                return None;
            }
            Some(Ref {
                full,
                kind,
                hash: f[1].to_string(),
                head: f[4].trim() == "*",
                upstream: f[5].to_string(),
                track: f[6].to_string(),
                time: f[7].trim().parse().ok()?,
                subject: f[8].trim_end_matches(['\n', '\r']).to_string(),
            })
        })
        .collect()
}

/// stash@{N}.
fn stash_name(s: &str) -> bool {
    s.strip_prefix("stash@{").and_then(|r| r.strip_suffix('}')).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// `git` with `STASH_ARGS`, read.
pub fn parse_stashes(out: &str) -> Vec<Stash> {
    crate::gitlog::records(out)
        .into_iter()
        .filter_map(|rec| {
            let f: Vec<&str> = rec.trim_start_matches(['\n', '\r']).splitn(4, '\x1f').collect();
            if f.len() < 4 || !stash_name(f[0]) || !crate::gitlog::full_hash(f[1]) {
                return None;
            }
            Some(Stash { name: f[0].to_string(), hash: f[1].to_string(), time: f[2].trim().parse().ok()?, subject: f[3].trim_end_matches(['\n', '\r']).to_string() })
        })
        .collect()
}

/// What can be done to a ref or a stash: git's arguments for it.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// A branch checked out; a remote branch as a new local one following
    /// it; a tag, its commit (no branch: detached).
    Checkout(Ref),
    Rename { from: String, to: String },
    /// `force`: one not merged yet too (git -D).
    DeleteBranch { name: String, force: bool },
    DeleteTag(String),
    /// The changes put away (untracked files too), with what it says.
    Stash(String),
    /// A stash's changes back, by its hash (its number moves when another
    /// is put away).
    Apply(String),
    /// By its number (git takes no hash here): the number as it is now,
    /// asked just before.
    Pop(String),
    Drop(String),
}

impl Act {
    /// git's arguments, None for a name git would read as an option (or none).
    pub fn args(&self) -> Option<Vec<String>> {
        let ok = |n: &str| !n.trim().is_empty() && !option_like(n);
        let v = |a: &[&str]| Some(a.iter().map(|s| s.to_string()).collect());
        match self {
            Act::Checkout(r) if ok(r.name()) => match r.kind {
                RefKind::Branch => v(&["switch", r.name()]),
                // Its full name: a local branch called origin/x is not
                // taken for it (git names the new one x).
                RefKind::Remote => v(&["switch", "--track", &r.full]),
                RefKind::Tag => v(&["switch", "--detach", &r.full]),
            },
            Act::Rename { from, to } if ok(from) && ok(to) => v(&["branch", "-m", from, to.trim()]),
            Act::DeleteBranch { name, force } if ok(name) => v(&["branch", if *force { "-D" } else { "-d" }, name]),
            Act::DeleteTag(name) if ok(name) => v(&["tag", "-d", name]),
            Act::Stash(msg) if msg.trim().is_empty() => v(&["stash", "push", "--include-untracked"]),
            Act::Stash(msg) => v(&["stash", "push", "--include-untracked", "-m", msg.trim()]),
            Act::Apply(h) if crate::gitlog::full_hash(h) => v(&["stash", "apply", h]),
            Act::Pop(s) if stash_name(s) => v(&["stash", "pop", s]),
            Act::Drop(s) if stash_name(s) => v(&["stash", "drop", s]),
            _ => None,
        }
    }

    /// In a few words, for the busy line and what it says after.
    pub fn what(&self) -> String {
        match self {
            Act::Checkout(r) => format!("check out {}", r.name()),
            Act::Rename { from, to } => format!("rename {from} to {}", to.trim()),
            Act::DeleteBranch { name, .. } => format!("delete branch {name}"),
            Act::DeleteTag(n) => format!("delete tag {n}"),
            Act::Stash(_) => "stash".into(),
            Act::Apply(h) => format!("apply stash {}", &h[..h.len().min(7)]),
            Act::Pop(s) => format!("pop {s}"),
            Act::Drop(s) => format!("drop {s}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Refs and stashes read: each field, the one checked out, a remote's
    /// HEAD left out, any character in a subject.
    #[test]
    fn refs_and_stashes_are_read() {
        let hx = |s: &str| format!("{s:0<40}");
        let (a, d, t) = (hx("abc1234"), hx("def5678"), hx("0123456"));
        let rec = |f: [&str; 9]| f.join("\x1f") + "\x1e\n";
        let out = rec(["refs/heads/main", &a, "commit", "", "*", "origin/main", "ahead 1, behind 2", "1700000000", "fix: \"x\" | y"])
            + &rec(["refs/heads/side", &d, "commit", "", " ", "", "", "1700000001", "side"])
            + &rec(["refs/remotes/origin/HEAD", &a, "commit", "", " ", "", "", "1", ""])
            + &rec(["refs/remotes/origin/main", &a, "commit", "", " ", "", "", "1", "fix"])
            + &rec(["refs/tags/v1", &t, "tag", "commit", " ", "", "", "1700000002", "release one"])
            + &rec(["refs/tags/of-a-tree", &t, "tag", "tree", " ", "", "", "1700000002", "a tree"]);
        let r = parse_refs(&out);
        assert_eq!(r.iter().map(|r| (r.name(), r.kind)).collect::<Vec<_>>(), [("main", RefKind::Branch), ("side", RefKind::Branch), ("origin/main", RefKind::Remote), ("v1", RefKind::Tag)]);
        assert!(r[0].head && !r[1].head);
        assert_eq!((r[0].upstream.as_str(), r[0].track.as_str(), r[0].time, r[0].subject.as_str()), ("origin/main", "ahead 1, behind 2", 1_700_000_000, "fix: \"x\" | y"));
        // A tag's message holding the marks: no ref made up from it.
        let evil = rec(["refs/tags/v2", &t, "tag", "commit", " ", "", "", "1", "x\x1erefs/heads/--output=/tmp/x\x1f0000\x1fcommit\x1f\x1f*\x1f\x1f\x1f1\x1fy"]);
        assert_eq!(parse_refs(&evil).iter().map(|r| r.name()).collect::<Vec<_>>(), ["v2"]);
        // Nor a real-looking one (a branch "checked out"): a field's own.
        let fake = rec(["refs/tags/v3", &t, "tag", "commit", " ", "", "", "1", &format!("x\x1erefs/heads/main\x1f{a}\x1fcommit\x1f\x1f*\x1f\x1f\x1f1\x1fy")]);
        assert_eq!(parse_refs(&fake).iter().map(|r| r.name()).collect::<Vec<_>>(), ["v3"]);
        let (s0, s1) = (hx("a1b2c3"), hx("d4e5f6"));
        let s = parse_stashes(&format!("stash@{{0}}\x1f{s0}\x1f1700000000\x1fOn main: half done\x1e\nstash@{{1}}\x1f{s1}\x1f1600000000\x1fWIP on side: 1234567 x\x1e\n"));
        assert_eq!((s.len(), s[0].name.as_str(), s[0].subject.as_str(), s[1].hash.as_str()), (2, "stash@{0}", "On main: half done", s1.as_str()));
        let evil = format!("stash@{{0}}\x1f{s0}\x1f1\x1fOn main: x\x1estash@{{9}}\x1f--output=/tmp/x\x1f1\x1fy\x1e");
        assert_eq!(parse_stashes(&evil).len(), 1, "a stash made up from a message: left out");
        assert!(parse_refs("").is_empty() && parse_stashes("\n").is_empty());
    }

    /// Each act asks git for its own; a name git would take for an
    /// option is never sent.
    #[test]
    fn each_act_asks_git() {
        let r = |full: &str| Ref { full: full.into(), kind: RefKind::of(full).unwrap(), hash: String::new(), head: false, upstream: String::new(), track: String::new(), time: 0, subject: String::new() };
        let a = |x: Act| x.args().map(|v| v.join(" "));
        assert_eq!(a(Act::Checkout(r("refs/heads/side"))).as_deref(), Some("switch side"));
        assert_eq!(a(Act::Checkout(r("refs/remotes/origin/feat"))).as_deref(), Some("switch --track refs/remotes/origin/feat"));
        assert_eq!(a(Act::Checkout(r("refs/tags/v1"))).as_deref(), Some("switch --detach refs/tags/v1"));
        assert_eq!(a(Act::Rename { from: "side".into(), to: " next ".into() }).as_deref(), Some("branch -m side next"));
        assert_eq!(a(Act::Rename { from: "side".into(), to: "--force".into() }), None);
        assert_eq!(a(Act::DeleteBranch { name: "side".into(), force: false }).as_deref(), Some("branch -d side"));
        assert_eq!(a(Act::DeleteBranch { name: "side".into(), force: true }).as_deref(), Some("branch -D side"));
        assert_eq!(a(Act::DeleteTag("v1".into())).as_deref(), Some("tag -d v1"));
        assert_eq!(a(Act::Stash(" ".into())).as_deref(), Some("stash push --include-untracked"));
        assert_eq!(a(Act::Stash("half done".into())).as_deref(), Some("stash push --include-untracked -m half done"));
        assert_eq!(a(Act::Pop("stash@{1}".into())).as_deref(), Some("stash pop stash@{1}"));
        let h = format!("{:0<40}", "a1");
        assert_eq!(a(Act::Apply(h.clone())), Some(format!("stash apply {h}")));
        assert_eq!(a(Act::Apply("stash@{0}".into())), None, "applied by its hash only");
        assert_eq!(a(Act::Drop("--all".into())), None);
        assert_eq!(a(Act::Drop("stash@{0} --x".into())), None);
        assert_eq!(a(Act::Checkout(r("refs/heads/--orphan"))), None, "a name git takes for an option");
    }
}
