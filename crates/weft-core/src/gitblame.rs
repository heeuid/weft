//! `git blame --porcelain`: each line of a file with the commit that last
//! changed it (its author, when, its summary). Lines not committed yet come
//! with a hash of zeros.

/// git's arguments for a file's blame (`path` from the work tree's top),
/// its lines as they are in the work tree. `ignore_space`: `-w`.
pub fn args(path: &str, ignore_space: bool) -> Vec<String> {
    let mut a: Vec<String> = ["-c", "core.quotePath=false", "blame", "--porcelain"].map(String::from).to_vec();
    if ignore_space {
        a.push("-w".into());
    }
    a.push("--".into());
    a.push(path.into());
    a
}

#[derive(Clone, Debug, PartialEq)]
pub struct Commit {
    pub hash: String,
    pub author: String,
    /// Seconds since 1970 (0: not committed yet).
    pub time: i64,
    pub summary: String,
    /// The file's path in it (renamed since, another).
    pub path: String,
    /// Not committed yet (a hash of zeros).
    pub uncommitted: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    /// Its commit, in `Blame::commits`.
    pub commit: usize,
    /// Its line number in the file (1-based).
    pub no: u32,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Blame {
    pub commits: Vec<Commit>,
    pub lines: Vec<Line>,
}

/// A line's text kept to this many bytes (a minified file's one line).
const SHOWN_MAX: usize = 10_000;

/// What `git blame --porcelain` printed. A record that is not one git
/// writes (a header without a hash and two numbers) ends the reading.
pub fn parse(out: &str) -> Blame {
    let mut b = Blame::default();
    let mut by_hash: std::collections::HashMap<String, usize> = Default::default();
    let mut cur: Option<(usize, u32)> = None;
    for raw in out.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(text) = raw.strip_prefix('\t') {
            // The line itself (its own \r kept out: shown as the editor does).
            let Some((commit, no)) = cur.take() else { break };
            let text = text.strip_suffix('\r').unwrap_or(text);
            let mut end = text.len().min(SHOWN_MAX);
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            b.lines.push(Line { commit, no, text: text[..end].to_string() });
            continue;
        }
        if line.is_empty() {
            continue;
        }
        match cur {
            None => {
                // "<hash> <orig line> <final line> [<lines in group>]"
                let mut f = line.split(' ');
                let (Some(hash), Some(_orig), Some(fin)) = (f.next(), f.next(), f.next()) else { break };
                let (true, Ok(no)) = (crate::gitlog::full_hash(hash), fin.parse::<u32>()) else { break };
                let i = *by_hash.entry(hash.to_string()).or_insert_with(|| {
                    let uncommitted = hash.bytes().all(|c| c == b'0');
                    b.commits.push(Commit { hash: hash.to_string(), author: String::new(), time: 0, summary: String::new(), path: String::new(), uncommitted });
                    b.commits.len() - 1
                });
                cur = Some((i, no));
            }
            Some((i, _)) => {
                let c = &mut b.commits[i];
                let (key, val) = line.split_once(' ').unwrap_or((line, ""));
                match key {
                    "author" => c.author = val.to_string(),
                    "author-time" => c.time = val.parse().unwrap_or(0),
                    "summary" => c.summary = val.to_string(),
                    "filename" => c.path = crate::gitdiff::unquote(val),
                    _ => {}
                }
            }
        }
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn porcelain_is_read() {
        let a = "a".repeat(40);
        let z = "0".repeat(40);
        let out = format!(
            "{a} 1 1 2\nauthor Ann\nauthor-mail <a@x>\nauthor-time 1700000000\nauthor-tz +0000\nsummary first\nfilename old.rs\n\tfn a() {{\r\n\
             {a} 2 2\n\t}}\n\
             {z} 3 3 1\nauthor Not Committed Yet\nauthor-time 1800000000\nsummary Version of new.rs from new.rs\nfilename new.rs\n\t// new\n"
        );
        let b = parse(&out);
        assert_eq!(b.commits.len(), 2);
        assert_eq!((b.commits[0].author.as_str(), b.commits[0].time, b.commits[0].summary.as_str(), b.commits[0].path.as_str(), b.commits[0].uncommitted), ("Ann", 1_700_000_000, "first", "old.rs", false));
        assert!(b.commits[1].uncommitted);
        let lines: Vec<(usize, u32, &str)> = b.lines.iter().map(|l| (l.commit, l.no, l.text.as_str())).collect();
        assert_eq!(lines, vec![(0, 1, "fn a() {"), (0, 2, "}"), (1, 3, "// new")]);
        // A header git does not write: read no further.
        assert_eq!(parse("--evil 1 1\n\tx\n").lines.len(), 0);
        assert_eq!(parse(&format!("{a} x 1\n\tx\n")).lines.len(), 1, "the original line is not used");
        assert_eq!(parse(&format!("{a} 1 x\n\tx\n")).lines.len(), 0);
    }

    /// Real git: a line changed in the work tree is not committed yet, the
    /// others are the commit's.
    #[test]
    fn git_blames_a_file() {
        let dir = std::env::temp_dir().join(format!("weft-blame-core-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| std::process::Command::new("git").arg("-C").arg(&dir).args(args).output().ok().map(|o| (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()));
        if !git(&["init", "-q"]).is_some_and(|r| r.0) {
            return; // no git here
        }
        for (k, v) in [("user.name", "Ann Example"), ("user.email", "a@example.com"), ("commit.gpgsign", "false")] {
            git(&["config", k, v]);
        }
        std::fs::write(dir.join("f 1.txt"), "one\ntwo\n").unwrap();
        assert!(git(&["add", "."]).unwrap().0 && git(&["commit", "-qm", "the first"]).unwrap().0);
        std::fs::write(dir.join("f 1.txt"), "one\nTWO\n").unwrap();
        let (ok, out) = git(&args("f 1.txt", false).iter().map(String::as_str).collect::<Vec<_>>()).unwrap();
        assert!(ok);
        let b = parse(&out);
        assert_eq!(b.lines.len(), 2);
        let c0 = &b.commits[b.lines[0].commit];
        assert_eq!((c0.author.as_str(), c0.summary.as_str(), c0.uncommitted), ("Ann Example", "the first", false));
        assert!(b.commits[b.lines[1].commit].uncommitted, "changed here");
        assert_eq!(b.lines[1].text, "TWO");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
