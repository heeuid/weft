//! A diff as git prints it (`git diff`, unified, `-z` off), read into its
//! files, hunks and lines, and what changed inside a changed line: a removed
//! line and the added one that took its place are compared word by word and
//! sign by sign (the `similar` crate), so `f(a, b, c)` → `f(a, dd)` marks
//! `b, c` gone and `dd` new. Shown inline (one column, or one line with both)
//! or side by side; git decides which lines changed, this only how to show
//! them.

use similar::{capture_diff_slices_deadline, get_diff_ratio, Algorithm, DiffOp};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Same,
    Removed,
    Added,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub kind: Kind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
    /// Byte ranges of what changed in it, against the line it pairs with
    /// (none: the whole line, or nothing paired).
    pub marks: Vec<(usize, usize)>,
    /// The line it pairs with in the hunk (a removed one and the added one
    /// that took its place).
    pub pair: Option<usize>,
    /// The file's last line, with no line end.
    pub no_newline: bool,
    /// It ended with CRLF (its \r not shown).
    pub cr: bool,
    /// An added line paired with a removed one: both as one line, what
    /// stayed, went and came in order (made once, with the marks).
    pub merged: Vec<(Kind, String)>,
    /// The line as git printed it, when `text` was cut (a patch of it
    /// needs all of it).
    pub full: Option<String>,
}

impl Line {
    /// The line as git printed it: all of it, its \r too.
    pub fn raw(&self) -> String {
        let t = self.full.clone().unwrap_or_else(|| self.text.clone());
        if self.cr {
            t + "\r"
        } else {
            t
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hunk {
    pub old_start: u32,
    pub old_len: u32,
    pub new_start: u32,
    pub new_len: u32,
    /// What git says the hunk is in (the function, after @@).
    pub section: String,
    pub lines: Vec<Line>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Modified,
    Added,
    Deleted,
    /// Renamed, and how alike (percent).
    Renamed(u8),
    Copied(u8),
}

#[derive(Clone, Debug, PartialEq)]
pub struct FileDiff {
    pub old_path: Option<String>,
    pub new_path: Option<String>,
    pub status: Status,
    pub binary: bool,
    /// A conflict's combined diff (`diff --cc`): a line's kind is either side's.
    pub combined: bool,
    /// What git said besides the lines: a mode changed, a submodule.
    pub notes: Vec<String>,
    pub hunks: Vec<Hunk>,
}

impl FileDiff {
    /// Its path (the new one, else the old).
    pub fn path(&self) -> &str {
        self.new_path.as_deref().or(self.old_path.as_deref()).unwrap_or("")
    }

    /// Lines added and removed.
    pub fn counts(&self) -> (usize, usize) {
        let n = |k| self.hunks.iter().flat_map(|h| &h.lines).filter(|l| l.kind == k).count();
        (n(Kind::Added), n(Kind::Removed))
    }
}

/// A path as git writes it: "a/x", or C-quoted ("\"a/x\\ty\"") when it has
/// a quote, a backslash or a control character in it.
pub(crate) fn unquote(s: &str) -> String {
    let s = s.trim_end_matches('\t');
    let Some(body) = s.strip_prefix('"').and_then(|b| b.strip_suffix('"')) else { return s.to_string() };
    let mut bytes = Vec::new();
    let mut cs = body.bytes().peekable();
    while let Some(c) = cs.next() {
        if c != b'\\' {
            bytes.push(c);
            continue;
        }
        match cs.next() {
            Some(b'n') => bytes.push(b'\n'),
            Some(b't') => bytes.push(b'\t'),
            Some(b'r') => bytes.push(b'\r'),
            Some(b'a') => bytes.push(7),
            Some(b'b') => bytes.push(8),
            Some(b'f') => bytes.push(12),
            Some(b'v') => bytes.push(11),
            Some(d @ b'0'..=b'7') => {
                let mut v = (d - b'0') as u32;
                for _ in 0..2 {
                    match cs.peek() {
                        Some(&o @ b'0'..=b'7') => {
                            v = v * 8 + (o - b'0') as u32;
                            cs.next();
                        }
                        _ => break,
                    }
                }
                bytes.push(v as u8);
            }
            Some(o) => bytes.push(o),
            None => {}
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A side's path: "a/x" without its "a/", or None for /dev/null.
fn side_path(s: &str) -> Option<String> {
    let p = unquote(s.trim_end());
    if p == "/dev/null" {
        return None;
    }
    Some(p.get(2..).filter(|_| p.starts_with("a/") || p.starts_with("b/")).map(String::from).unwrap_or(p))
}

/// The two paths of "diff --git a/X b/Y" (each maybe quoted); with spaces
/// unquoted, the two halves when they are the same path.
fn header_paths(rest: &str) -> (Option<String>, Option<String>) {
    if let Some(r) = rest.strip_prefix('"') {
        if let Some(end) = r.find("\" ") {
            let (a, b) = (&rest[..end + 2], &rest[end + 3..]);
            return (side_path(a), side_path(b));
        }
    }
    if rest.len() >= 5 && (rest.len() - 5).is_multiple_of(2) {
        let n = (rest.len() - 5) / 2;
        if rest.is_char_boundary(2 + n) && rest.is_char_boundary(5 + n) && rest.starts_with("a/") && &rest[2 + n..5 + n] == " b/" && rest[2..2 + n] == rest[5 + n..] {
            let p = rest[2..2 + n].to_string();
            return (Some(p.clone()), Some(p));
        }
    }
    match rest.split_once(" b/") {
        Some((a, b)) => (side_path(a), Some(b.to_string())),
        None => (None, None),
    }
}

/// `git diff`'s output, read.
/// The longest a line is shown (a minified file's one line is laid out
/// every frame).
pub const SHOWN_MAX: usize = 10_000;

/// A line as shown: its CRLF's \r not (a Windows repo's every line ended
/// in a visible one), and cut past SHOWN_MAX characters.
fn shown_text(text: String) -> String {
    let t = text.strip_suffix('\r').map(str::to_string).unwrap_or(text);
    match t.char_indices().nth(SHOWN_MAX) {
        Some((at, _)) => format!("{}…", &t[..at]),
        None => t,
    }
}

pub fn parse(text: &str) -> Vec<FileDiff> {
    let until = Instant::now() + DIFF_TIME;
    let mut files: Vec<FileDiff> = Vec::new();
    let lines: Vec<&str> = text.split('\n').collect();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        let combined = l.starts_with("diff --cc ") || l.starts_with("diff --combined ");
        if l.starts_with("diff --git ") || combined {
            let (old_path, new_path) = if combined {
                let p = unquote(l.split_once(' ').map(|x| x.1).unwrap_or("").split_once(' ').map(|x| x.1).unwrap_or(""));
                (Some(p.clone()), Some(p))
            } else {
                header_paths(&l["diff --git ".len()..])
            };
            files.push(FileDiff { old_path, new_path, status: Status::Modified, binary: false, combined, notes: Vec::new(), hunks: Vec::new() });
            i += 1;
            continue;
        }
        let Some(f) = files.last_mut() else {
            i += 1;
            continue;
        };
        if let Some(h) = l.strip_prefix("@@") {
            let (hunk, used) = read_hunk(h, &lines[i + 1..], f.combined);
            f.hunks.push(hunk);
            i += 1 + used;
            continue;
        }
        if l.starts_with("new file mode") {
            f.status = Status::Added;
        } else if l.starts_with("deleted file mode") {
            f.status = Status::Deleted;
        } else if let Some(p) = l.strip_prefix("rename from ") {
            f.old_path = Some(unquote(p));
            f.status = Status::Renamed(match f.status {
                Status::Renamed(n) => n,
                _ => 100,
            });
        } else if let Some(p) = l.strip_prefix("rename to ") {
            f.new_path = Some(unquote(p));
        } else if let Some(p) = l.strip_prefix("copy from ") {
            f.old_path = Some(unquote(p));
            f.status = Status::Copied(100);
        } else if let Some(p) = l.strip_prefix("copy to ") {
            f.new_path = Some(unquote(p));
        } else if let Some(n) = l.strip_prefix("similarity index ").and_then(|n| n.trim_end_matches('%').parse::<u8>().ok()) {
            f.status = match f.status {
                Status::Copied(_) => Status::Copied(n),
                _ => Status::Renamed(n),
            };
        } else if let Some(p) = l.strip_prefix("--- ") {
            f.old_path = side_path(p).or(if f.status == Status::Added { None } else { f.old_path.take() });
            if p.trim_end() == "/dev/null" {
                f.old_path = None;
                f.status = Status::Added;
            }
        } else if let Some(p) = l.strip_prefix("+++ ") {
            if p.trim_end() == "/dev/null" {
                f.new_path = None;
                f.status = Status::Deleted;
            } else if let Some(n) = side_path(p) {
                f.new_path = Some(n);
            }
        } else if l.starts_with("Binary files ") || l.starts_with("GIT binary patch") {
            f.binary = true;
        } else if l.starts_with("old mode") || l.starts_with("new mode") || l.starts_with("Submodule ") {
            f.notes.push(l.to_string());
        }
        i += 1;
    }
    // A rename from git's "similarity index" before "rename from": a rename.
    for f in files.iter_mut() {
        if let Status::Renamed(_) = f.status {
            if f.old_path == f.new_path && f.old_path.is_some() {
                f.status = Status::Modified;
            }
        }
        for h in f.hunks.iter_mut() {
            pair_changes(h, until);
        }
        // A line whose line ending alone changed looks the same on both
        // sides: said.
        let ending = f.hunks.iter().any(|h| {
            h.lines.iter().any(|a| a.kind == Kind::Removed && h.lines.iter().any(|b| b.kind == Kind::Added && b.text == a.text && b.cr != a.cr))
        });
        if ending {
            f.notes.push("some lines changed only their line ending (CRLF and LF): they look the same".into());
        }
    }
    files
}

/// A path in a patch's header as git writes one: C-quoted when it has a
/// quote, a backslash or a control character in it.
fn quoted(prefix: &str, path: &str) -> String {
    let p = format!("{prefix}{path}");
    if !p.chars().any(|c| c == '"' || c == '\\' || c.is_control()) {
        return p;
    }
    let mut q = String::from("\"");
    for c in p.chars() {
        match c {
            '"' => q.push_str("\\\""),
            '\\' => q.push_str("\\\\"),
            '\n' => q.push_str("\\n"),
            '\t' => q.push_str("\\t"),
            '\r' => q.push_str("\\r"),
            c if c.is_control() => q.push_str(&format!("\\{:03o}", c as u32)),
            c => q.push(c),
        }
    }
    q.push('"');
    q
}

/// A patch of a file's diff for `git apply`: of its hunks given, each
/// with the lines picked in it (their places in the hunk; None: all its
/// changes). `reverse`: for `git apply -R` (taking a change back:
/// unstaging, discarding), else to apply it (staging). A line not picked
/// stays as the file it goes to has it: applied, an added one is left out
/// and a removed one kept (as context); reversed, an added one is kept and
/// a removed one left out. None: nothing picked to change, or a diff no
/// patch is made of (binary, a conflict's, a file added, deleted or
/// renamed: whole only).
pub fn patch(f: &FileDiff, picks: &[(usize, Option<&[usize]>)], reverse: bool) -> Option<String> {
    if !partial_ok(f) {
        return None;
    }
    let path = f.path();
    let mut out = format!("diff --git {} {}\n--- {}\n+++ {}\n", quoted("a/", path), quoted("b/", path), quoted("a/", path), quoted("b/", path));
    let mut any = false;
    for (hunk, picked) in picks {
        // A line kept as it is that has no line end, then a line after it:
        // git would join the two (the change before it is needed too).
        let mut kept_end = false;
        let Some(h) = f.hunks.get(*hunk) else { continue };
        let is_picked = |i: usize| picked.is_none_or(|p| p.contains(&i));
        let mut body = String::new();
        let mut changes = false;
        let (mut old_n, mut new_n) = (0u32, 0u32);
        for (i, l) in h.lines.iter().enumerate() {
            let sign = match (l.kind, is_picked(i)) {
                (Kind::Same, _) => ' ',
                (Kind::Added, true) => '+',
                (Kind::Removed, true) => '-',
                // Not picked: as the side it goes to has it.
                (Kind::Added, false) if reverse => ' ',
                (Kind::Removed, false) if !reverse => ' ',
                _ => continue,
            };
            if kept_end {
                return None;
            }
            kept_end = sign == ' ' && l.no_newline;
            match sign {
                ' ' => (old_n, new_n) = (old_n + 1, new_n + 1),
                '-' => (old_n, changes) = (old_n + 1, true),
                _ => (new_n, changes) = (new_n + 1, true),
            }
            body.push(sign);
            body.push_str(&l.raw());
            body.push('\n');
            if l.no_newline {
                body.push_str("\\ No newline at end of file\n");
            }
        }
        if !changes {
            continue;
        }
        any = true;
        // (git apply --recount reads the counts from the lines; the starts
        // are where it looks first.)
        let old_start = if old_n == 0 { h.old_start.saturating_sub(1) } else { h.old_start };
        let new_start = if new_n == 0 { h.new_start.saturating_sub(1) } else { h.new_start };
        out.push_str(&format!("@@ -{old_start},{old_n} +{new_start},{new_n} @@\n{body}"));
    }
    any.then_some(out)
}

/// Can a part of this file's diff be staged (or taken back)? Not a binary
/// file's, a conflict's, nor one added, deleted or renamed (whole only).
pub fn partial_ok(f: &FileDiff) -> bool {
    !f.binary && !f.combined && f.status == Status::Modified && !f.hunks.is_empty() && !not_utf8(f)
}

/// A diff whose text was not UTF-8 (read with U+FFFD in its place): a
/// patch of its lines would write that, not the file's bytes.
pub fn not_utf8(f: &FileDiff) -> bool {
    f.hunks.iter().any(|h| h.lines.iter().any(|l| l.text.contains('\u{FFFD}')))
}

/// "@@ -a,b +c,d @@ section" and the hunk's lines, counted by its sizes (a
/// removed "--- x" in it is no header). How many lines it took.
fn read_hunk(header: &str, rest: &[&str], combined: bool) -> (Hunk, usize) {
    let at = header.trim_start_matches('@');
    let (ranges, section) = at.split_once(" @@").map(|(r, s)| (r, s.trim_start_matches('@').trim())).unwrap_or((at, ""));
    let mut old = (1u32, 1u32);
    let mut new = (1u32, 1u32);
    let num = |s: &str| -> (u32, u32) {
        let (a, b) = s.split_once(',').unwrap_or((s, "1"));
        (a.parse().unwrap_or(0), b.parse().unwrap_or(0))
    };
    for r in ranges.split_whitespace() {
        if let Some(o) = r.strip_prefix('-') {
            old = num(o);
        } else if let Some(n) = r.strip_prefix('+') {
            new = num(n);
        }
    }
    let mut h = Hunk { old_start: old.0, old_len: old.1, new_start: new.0, new_len: new.1, section: section.to_string(), lines: Vec::new() };
    let (mut o, mut n) = (old.0, new.0);
    let (mut old_left, mut new_left) = (old.1, new.1);
    let cols = if combined { 2 } else { 1 };
    let mut used = 0;
    for l in rest {
        // A line of a hunk starts with a space, + or - (or \ for "no line
        // end"); anything else ends it, whatever its header counted. A
        // combined diff's counts are its columns': ended by that alone.
        // (An empty line while lines are owed: a blank one, as git writes
        // it with diff.suppressBlankEmpty.)
        let blank = l.is_empty() && !combined && (old_left > 0 || new_left > 0);
        if !l.starts_with([' ', '+', '-', '\\']) && !blank {
            break;
        }
        if !combined && old_left == 0 && new_left == 0 && !l.starts_with('\\') {
            break;
        }
        if l.starts_with('\\') {
            if let Some(last) = h.lines.last_mut() {
                last.no_newline = true;
            }
            used += 1;
            continue;
        }
        // (An empty line in a hunk is a blank context line whose space a
        // mail or an editor took away.)
        let head: String = l.chars().take(cols).collect();
        let text = l.get(head.len()..).unwrap_or("").to_string();
        let kind = if head.contains('+') {
            Kind::Added
        } else if head.contains('-') {
            Kind::Removed
        } else {
            Kind::Same
        };
        let (old_no, new_no) = match kind {
            Kind::Same => {
                o += 1;
                n += 1;
                old_left = old_left.saturating_sub(1);
                new_left = new_left.saturating_sub(1);
                (Some(o - 1), Some(n - 1))
            }
            Kind::Removed => {
                o += 1;
                old_left = old_left.saturating_sub(1);
                (Some(o - 1), None)
            }
            Kind::Added => {
                n += 1;
                new_left = new_left.saturating_sub(1);
                (None, Some(n - 1))
            }
        };
        let cr = text.ends_with('\r');
        let full = (text.trim_end_matches('\r').chars().nth(SHOWN_MAX).is_some()).then(|| text.strip_suffix('\r').unwrap_or(&text).to_string());
        let text = shown_text(text);
        h.lines.push(Line { kind, old_no, new_no, text, marks: Vec::new(), pair: None, no_newline: false, merged: Vec::new(), cr, full });
        used += 1;
    }
    (h, used)
}

/// A line's words and signs: runs of letters, digits and _ (any language),
/// runs of spaces, and each other character alone.
fn tokens(s: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start = 0;
    let class = |c: char| if c.is_alphanumeric() || c == '_' { 1 } else if c.is_whitespace() { 2 } else { 0 };
    let mut prev: Option<u8> = None;
    for (i, c) in s.char_indices() {
        let k = class(c);
        if let Some(p) = prev {
            if p != k || k == 0 {
                out.push((start, &s[start..i]));
                start = i;
            }
        }
        prev = Some(k);
    }
    if start < s.len() {
        out.push((start, &s[start..]));
    }
    out
}

/// Byte ranges in a line.
pub type Marks = Vec<(usize, usize)>;

/// How alike two lines are to be shown as one changed (else as one gone and
/// another new).
const ALIKE: f32 = 0.4;

/// A line longer than this (a minified bundle's) is shown changed whole:
/// comparing its words took the window with it.
const LONGEST: usize = 10_000;

/// How long one pair of lines, and a whole diff, may be compared.
const PAIR_TIME: Duration = Duration::from_millis(50);
const DIFF_TIME: Duration = Duration::from_millis(500);

/// What changed between a removed line and the added one: the byte ranges
/// in each, or None when they are not alike enough to be one line changed.
pub fn changed_parts(old: &str, new: &str) -> Option<(Marks, Marks)> {
    changed_parts_by(old, new, Instant::now() + PAIR_TIME)
}

/// `changed_parts`, compared until `deadline` (then roughly), not at all
/// for a line too long.
fn changed_parts_by(old: &str, new: &str, deadline: Instant) -> Option<(Marks, Marks)> {
    if old.len() > LONGEST || new.len() > LONGEST {
        return None;
    }
    let (a, b) = (tokens(old), tokens(new));
    let (ta, tb): (Vec<&str>, Vec<&str>) = (a.iter().map(|t| t.1).collect(), b.iter().map(|t| t.1).collect());
    let ops = capture_diff_slices_deadline(Algorithm::Patience, &ta, &tb, Some(deadline));
    if get_diff_ratio(&ops, ta.len(), tb.len()) < ALIKE {
        return None;
    }
    let range = |t: &[(usize, &str)], from: usize, len: usize| -> Option<(usize, usize)> {
        let first = t.get(from)?;
        let last = t.get(from + len - 1)?;
        Some((first.0, last.0 + last.1.len()))
    };
    let (mut om, mut nm) = (Vec::new(), Vec::new());
    for op in ops {
        match op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete { old_index, old_len, .. } => om.extend(range(&a, old_index, old_len)),
            DiffOp::Insert { new_index, new_len, .. } => nm.extend(range(&b, new_index, new_len)),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                om.extend(range(&a, old_index, old_len));
                nm.extend(range(&b, new_index, new_len));
            }
        }
    }
    Some((merge(om, old), merge(nm, new)))
}

/// Ranges next to each other (or apart only by spaces) as one.
fn merge(mut v: Vec<(usize, usize)>, s: &str) -> Vec<(usize, usize)> {
    v.sort();
    let mut out: Vec<(usize, usize)> = Vec::new();
    for (a, b) in v {
        match out.last_mut() {
            Some(last) if s[last.1..a].trim().is_empty() => last.1 = last.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out
}

/// One line with both: what stayed, what went and what came, in order
/// (a changed line shown as one).
pub fn merged(old: &str, new: &str) -> Vec<(Kind, String)> {
    let (a, b) = (tokens(old), tokens(new));
    let (ta, tb): (Vec<&str>, Vec<&str>) = (a.iter().map(|t| t.1).collect(), b.iter().map(|t| t.1).collect());
    let mut out: Vec<(Kind, String)> = Vec::new();
    let mut push = |k: Kind, s: String| match out.last_mut() {
        Some((lk, ls)) if *lk == k => ls.push_str(&s),
        _ => out.push((k, s)),
    };
    for op in capture_diff_slices_deadline(Algorithm::Patience, &ta, &tb, Some(Instant::now() + PAIR_TIME)) {
        let join = |t: &[&str], from: usize, len: usize| t[from..from + len].concat();
        match op {
            DiffOp::Equal { old_index, len, .. } => push(Kind::Same, join(&ta, old_index, len)),
            DiffOp::Delete { old_index, old_len, .. } => push(Kind::Removed, join(&ta, old_index, old_len)),
            DiffOp::Insert { new_index, new_len, .. } => push(Kind::Added, join(&tb, new_index, new_len)),
            DiffOp::Replace { old_index, old_len, new_index, new_len } => {
                push(Kind::Removed, join(&ta, old_index, old_len));
                push(Kind::Added, join(&tb, new_index, new_len));
            }
        }
    }
    out
}

/// In each run of removed lines followed by added ones, the lines that took
/// each other's place, alike enough, paired and their changed parts marked.
fn pair_changes(h: &mut Hunk, until: Instant) {
    let mut i = 0;
    while i < h.lines.len() {
        if h.lines[i].kind != Kind::Removed {
            i += 1;
            continue;
        }
        let r0 = i;
        while i < h.lines.len() && h.lines[i].kind == Kind::Removed {
            i += 1;
        }
        let a0 = i;
        while i < h.lines.len() && h.lines[i].kind == Kind::Added {
            i += 1;
        }
        for k in 0..(a0 - r0).min(i - a0) {
            // The whole diff's time used up: the rest shown changed whole.
            let now = Instant::now();
            if now >= until {
                return;
            }
            let (r, a) = (r0 + k, a0 + k);
            if h.lines[r].no_newline != h.lines[a].no_newline && h.lines[r].text == h.lines[a].text {
                continue;
            }
            if let Some((om, nm)) = changed_parts_by(&h.lines[r].text, &h.lines[a].text, (now + PAIR_TIME).min(until)) {
                h.lines[a].merged = merged(&h.lines[r].text, &h.lines[a].text);
                h.lines[r].marks = om;
                h.lines[a].marks = nm;
                h.lines[r].pair = Some(a);
                h.lines[a].pair = Some(r);
            }
        }
    }
}

/// A hunk side by side: each row's line on the left (the old) and on the
/// right (the new), by their places in the hunk. A line as it was on both;
/// removed and added in a run next to each other; one side empty where the
/// other has more.
pub fn side_by_side(h: &Hunk) -> Vec<(Option<usize>, Option<usize>)> {
    let mut rows = Vec::new();
    let mut i = 0;
    while i < h.lines.len() {
        match h.lines[i].kind {
            Kind::Same => {
                rows.push((Some(i), Some(i)));
                i += 1;
            }
            _ => {
                let r0 = i;
                while i < h.lines.len() && h.lines[i].kind == Kind::Removed {
                    i += 1;
                }
                let a0 = i;
                while i < h.lines.len() && h.lines[i].kind == Kind::Added {
                    i += 1;
                }
                let (nr, na) = (a0 - r0, i - a0);
                for k in 0..nr.max(na) {
                    rows.push(((k < nr).then_some(r0 + k), (k < na).then_some(a0 + k)));
                }
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,5 +1,5 @@ mod x
 use std::io;
-fn f(a, b, c) {
+fn f(a, dd) {
     body();
--- not a header
+++ not one either
 }
diff --git a/my file.txt b/my file.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/my file.txt
@@ -0,0 +1,2 @@
+one
+two
\\ No newline at end of file
diff --git a/old.rs b/new.rs
similarity index 90%
rename from old.rs
rename to new.rs
index 4444444..5555555 100644
--- a/old.rs
+++ b/new.rs
@@ -2 +2 @@
-let x = 1;
+let x = 2;
diff --git a/gone.txt b/gone.txt
deleted file mode 100644
--- a/gone.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/logo.png b/logo.png
index 6666666..7777777 100644
Binary files a/logo.png and b/logo.png differ
diff --git \"a/tab\\there.txt\" \"b/tab\\there.txt\"
--- \"a/tab\\there.txt\"
+++ \"b/tab\\there.txt\"
@@ -1 +1 @@
-x
+y
";

    /// git's diff read: each file, its status and paths (spaces, quoted
    /// names, renames, new, gone, binary), its hunks' lines with their
    /// numbers; a removed "--- x" in a hunk is a line, not a header.
    #[test]
    fn a_diff_is_read() {
        let f = parse(SAMPLE);
        assert_eq!(f.len(), 6);
        assert_eq!((f[0].path(), f[0].status, f[0].counts()), ("src/lib.rs", Status::Modified, (2, 2)));
        let h = &f[0].hunks[0];
        assert_eq!((h.old_start, h.new_start, h.section.as_str()), (1, 1, "mod x"));
        assert_eq!(h.lines[4].text, "-- not a header", "a removed line starting --");
        assert_eq!((h.lines[4].kind, h.lines[4].old_no), (Kind::Removed, Some(4)));
        assert_eq!((h.lines[5].kind, h.lines[5].text.as_str()), (Kind::Added, "++ not one either"));
        assert_eq!((h.lines[6].kind, h.lines[6].old_no, h.lines[6].new_no), (Kind::Same, Some(5), Some(5)));
        assert_eq!((f[1].path(), f[1].status, f[1].old_path.clone()), ("my file.txt", Status::Added, None));
        assert!(f[1].hunks[0].lines[1].no_newline);
        assert_eq!((f[2].old_path.as_deref(), f[2].new_path.as_deref(), f[2].status), (Some("old.rs"), Some("new.rs"), Status::Renamed(90)));
        assert_eq!((f[3].path(), f[3].status), ("gone.txt", Status::Deleted));
        assert!(f[4].binary && f[4].hunks.is_empty());
        assert_eq!(f[5].path(), "tab\there.txt", "a quoted name, unquoted");
    }

    /// A changed line: what went and what came within it, word by word and
    /// sign by sign; lines not alike are shown whole.
    #[test]
    fn within_a_changed_line() {
        let (old, new) = ("fn f(a, b, c) {", "fn f(a, dd) {");
        let (om, nm) = changed_parts(old, new).unwrap();
        assert_eq!(om.iter().map(|&(a, b)| &old[a..b]).collect::<Vec<_>>(), ["b, c"]);
        assert_eq!(nm.iter().map(|&(a, b)| &new[a..b]).collect::<Vec<_>>(), ["dd"]);
        let m = merged(old, new);
        assert_eq!(m, [(Kind::Same, "fn f(a, ".into()), (Kind::Removed, "b, c".into()), (Kind::Added, "dd".into()), (Kind::Same, ") {".into())]);
        assert!(changed_parts("let total = compute(items);", "}").is_none(), "not alike: whole lines");
        // Paired in the hunk.
        let f = parse(SAMPLE);
        let h = &f[0].hunks[0];
        assert_eq!((h.lines[1].pair, h.lines[2].pair), (Some(2), Some(1)));
        assert_eq!(&h.lines[2].text[h.lines[2].marks[0].0..h.lines[2].marks[0].1], "dd");
        // Korean words are words.
        let (_, nm) = changed_parts("이름 = 홍길동", "이름 = 김철수").unwrap();
        assert_eq!(nm.len(), 1);
    }

    /// A conflict's combined diff (counted by its columns) ends where its
    /// lines do, the next file's header not taken in; a line too long to
    /// compare is shown changed whole, at once.
    #[test]
    fn a_combined_diff_and_a_long_line() {
        let text = "diff --cc both.txt\nindex 1,2..3\n--- a/both.txt\n+++ b/both.txt\n@@@ -1,3 -1,3 +1,7 @@@\n  a\n++<<<<<<< HEAD\n +ours\n++=======\n+ theirs\n++>>>>>>> other\n  z\ndiff --git a/next.txt b/next.txt\n--- a/next.txt\n+++ b/next.txt\n@@ -1 +1 @@\n-x\n+y\n";
        let f = parse(text);
        assert_eq!(f.len(), 2, "the next file is a file");
        assert!(f[0].combined && f[0].hunks[0].lines.len() == 7);
        assert_eq!(f[1].path(), "next.txt");
        let long_old = "x ".repeat(6000);
        let long_new = "y ".repeat(6000);
        let t = Instant::now();
        assert!(changed_parts(&long_old, &long_new).is_none());
        assert!(t.elapsed() < Duration::from_millis(200));
    }

    /// Side by side: a line as it was on both sides; a removed run and the
    /// added one next to each other, the shorter side empty.
    #[test]
    fn side_by_side_rows() {
        let text = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,5 +1,3 @@\n a\n-b\n-c\n+B\n d\n-e\n";
        let f = parse(text);
        let h = &f[0].hunks[0];
        assert_eq!(side_by_side(h), [(Some(0), Some(0)), (Some(1), Some(3)), (Some(2), None), (Some(4), Some(4)), (Some(5), None)]);
    }

    /// A CRLF file's lines show no \r; a minified line is cut for showing.
    #[test]
    fn a_line_is_shown_as_read() {
        let crlf = "diff --git a/w.txt b/w.txt\n--- a/w.txt\n+++ b/w.txt\n@@ -1 +1 @@\n-old\r\n+new\r\n";
        let f = parse(crlf);
        assert_eq!(f[0].hunks[0].lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>(), ["old", "new"]);
        assert!(f[0].notes.is_empty());
        // Only the line ending changed: said, as both look the same.
        let ending = "diff --git a/w.txt b/w.txt\n--- a/w.txt\n+++ b/w.txt\n@@ -1 +1 @@\n-same\r\n+same\n";
        assert!(parse(ending)[0].notes.iter().any(|n| n.contains("line ending")));
        let long = format!("diff --git a/m.js b/m.js\n--- a/m.js\n+++ b/m.js\n@@ -0,0 +1 @@\n+{}\n", "x".repeat(SHOWN_MAX + 50));
        let t = &parse(&long)[0].hunks[0].lines[0].text;
        assert!(t.ends_with('…') && t.chars().count() == SHOWN_MAX + 1);
        let l = &parse(&long)[0].hunks[0].lines[0];
        assert_eq!(l.raw().len(), SHOWN_MAX + 50, "the line all there for a patch");
    }

    /// Lines picked in a hunk staged, unstaged and discarded with git's
    /// own apply: only those change (CRLF lines, a name with a space and a
    /// quote, a last line with no line end).
    #[test]
    fn a_patch_that_git_would_misread_is_none() {
        // The file's last line had no line end; a line added after it.
        let f = &parse("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,2 +1,3 @@\n one\n-five\n\\ No newline at end of file\n+five\n+six\n\\ No newline at end of file\n")[0];
        assert!(f.hunks[0].lines[1].no_newline);
        // "six" alone: "five" kept with no line end, then "six" (git: "fivesix").
        assert_eq!(patch(f, &[(0, Some(&[3]))], false), None);
        // With the change of "five": right.
        assert!(patch(f, &[(0, Some(&[1, 2, 3]))], false).is_some());
        assert!(patch(f, &[(0, None)], false).is_some());
        // Taken back, the kept line is the last: fine.
        assert!(patch(f, &[(0, Some(&[3]))], true).is_some());
        // A diff read with U+FFFD for bytes not UTF-8: not in part.
        let g = &parse("diff --git a/y b/y\n--- a/y\n+++ b/y\n@@ -1 +1 @@\n-caf\u{FFFD}\n+cafe\n")[0];
        assert!(not_utf8(g) && !partial_ok(g) && patch(g, &[(0, None)], false).is_none());
    }

    #[test]
    fn picked_lines_are_staged_unstaged_and_discarded() {
        use std::io::Write as _;
        use std::process::{Command, Stdio};
        let dir = std::env::temp_dir().join(format!("weft-patch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str], input: Option<&str>| {
            let mut c = Command::new("git").arg("-C").arg(&dir).args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
            if let Some(i) = input {
                c.stdin.as_mut().unwrap().write_all(i.as_bytes()).unwrap();
            }
            drop(c.stdin.take());
            let o = c.wait_with_output().unwrap();
            (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr))
        };
        if !git(&["init", "-q"], None).0 {
            return; // no git here
        }
        for (k, v) in [("user.name", "t"), ("user.email", "t@x"), ("commit.gpgsign", "false"), ("core.autocrlf", "false")] {
            git(&["config", k, v], None);
        }
        // (Windows takes no " in a name.)
        let name = if cfg!(windows) { "a b.txt" } else { "a \"b\".txt" };
        let file = dir.join(name);
        std::fs::write(&file, "one\r\ntwo\r\nthree\r\nfour\r\nfive").unwrap();
        assert!(git(&["add", "-A"], None).0 && git(&["commit", "-qm", "x"], None).0);
        // Two lines changed, one added at the end (its line end too).
        std::fs::write(&file, "one\r\nTWO\r\nthree\r\nFOUR\r\nfive\r\nsix").unwrap();
        let diff = |cached: bool| {
            let mut a = vec!["-c", "core.quotePath=false", "diff", "--no-color", "--src-prefix=a/", "--dst-prefix=b/", "-U3"];
            if cached {
                a.push("--cached");
            }
            parse(&git(&a, None).1)
        };
        let apply = |patch: &str, args: &[&str]| {
            let mut a = vec!["apply", "--recount", "--whitespace=nowarn"];
            a.extend_from_slice(args);
            let r = git(&a, Some(patch));
            assert!(r.0, "git apply {args:?}: {}\n{patch}", r.1);
        };
        let w = diff(false);
        assert_eq!(w.len(), 1);
        let h = &w[0].hunks[0];
        let at = |text: &str, k: Kind| h.lines.iter().position(|l| l.text == text && l.kind == k).unwrap();
        // Staged: "two" -> "TWO" only.
        let p = patch(&w[0], &[(0, Some(&[at("two", Kind::Removed), at("TWO", Kind::Added)][..]))], false).unwrap();
        apply(&p, &["--cached"]);
        let c = diff(true);
        let changed = |d: &[FileDiff]| d.iter().flat_map(|f| &f.hunks).flat_map(|h| &h.lines).filter(|l| l.kind != Kind::Same).map(|l| format!("{:?} {}", l.kind, l.text)).collect::<Vec<_>>();
        assert_eq!(changed(&c), ["Removed two", "Added TWO"], "only the line picked staged");
        assert_eq!(changed(&diff(false)), ["Removed four", "Removed five", "Added FOUR", "Added five", "Added six"]);
        // Unstaged again, from the staged diff.
        apply(&patch(&c[0], &[(0, None)], true).unwrap(), &["--cached", "-R"]);
        assert!(diff(true).is_empty(), "nothing staged");
        // Discarded: "FOUR" back to "four", the rest kept.
        let w = diff(false);
        let h = &w[0].hunks[0];
        let at = |text: &str, k: Kind| h.lines.iter().position(|l| l.text == text && l.kind == k).unwrap();
        apply(&patch(&w[0], &[(0, Some(&[at("four", Kind::Removed), at("FOUR", Kind::Added)][..]))], true).unwrap(), &["-R"]);
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "one\r\nTWO\r\nthree\r\nfour\r\nfive\r\nsix", "only that line back");
        // The end staged: the new last line and the line end before it.
        let w = diff(false);
        let h = &w[0].hunks[0];
        let ends: Vec<usize> = (0..h.lines.len()).filter(|&i| h.lines[i].kind != Kind::Same && h.lines[i].text != "two" && h.lines[i].text != "TWO").collect();
        apply(&patch(&w[0], &[(0, Some(&ends[..]))], false).unwrap(), &["--cached"]);
        assert_eq!(git(&["show", &format!(":{name}")], None).1, "one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
        // Nothing picked, or a file added: no patch.
        assert!(patch(&w[0], &[(0, Some(&[][..]))], false).is_none());
        let added = parse("diff --git a/n b/n\nnew file mode 100644\n--- /dev/null\n+++ b/n\n@@ -0,0 +1 @@\n+x\n");
        assert!(patch(&added[0], &[(0, None)], false).is_none(), "a new file: whole only");
        // Two hunks at once, staged in one patch.
        let long: String = (1..=30).map(|n| format!("l{n}\n")).collect();
        let f2 = dir.join("two.txt");
        std::fs::write(&f2, &long).unwrap();
        assert!(git(&["add", "two.txt"], None).0 && git(&["commit", "-qm", "y"], None).0);
        std::fs::write(&f2, long.replace("l2\n", "L2\n").replace("l28\n", "L28\n")).unwrap();
        let mut a = vec!["diff", "--no-color", "--src-prefix=a/", "--dst-prefix=b/", "-U3", "--", "two.txt"];
        let d = parse(&git(&a, None).1);
        assert_eq!(d[0].hunks.len(), 2);
        apply(&patch(&d[0], &[(0, None), (1, None)], false).unwrap(), &["--cached"]);
        a.insert(1, "--cached");
        assert_eq!(parse(&git(&a, None).1)[0].hunks.len(), 2, "both hunks staged");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
