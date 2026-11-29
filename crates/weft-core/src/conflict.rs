//! A file's conflict blocks as git writes them in a merge, rebase,
//! cherry-pick or stash pop:
//!
//! ```text
//! <<<<<<< ours
//! this side's lines
//! ||||||| base          (with merge.conflictStyle diff3 / zdiff3)
//! the lines before both
//! =======
//! the other side's lines
//! >>>>>>> theirs
//! ```
//!
//! Each block is found by its markers at a line's start (seven of the
//! character, then a space or the line's end), and one is put back as one
//! side, the other or both.

use std::ops::Range;

#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    /// The whole block, its markers' lines too (byte offsets).
    pub all: Range<usize>,
    pub ours: Range<usize>,
    pub base: Option<Range<usize>>,
    pub theirs: Range<usize>,
    /// The names after the markers ("HEAD", a branch, a commit).
    pub ours_name: String,
    pub theirs_name: String,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    Ours,
    Theirs,
    /// Ours, then theirs.
    Both,
}

/// What follows a marker of seven `c`s at a line's start: None if it is
/// not one (more of them, or something else right after).
fn marker(line: &str, c: char) -> Option<&str> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    let line = line.strip_suffix('\r').unwrap_or(line);
    let rest = line.strip_prefix(&*c.to_string().repeat(7))?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix(' ')
    }
}

/// The conflict blocks in `text`, in order. One not ended (no `>>>>>>>`)
/// or out of order is not a block (left as it is).
pub fn blocks(text: &str) -> Vec<Block> {
    #[derive(PartialEq)]
    enum At {
        Out,
        Ours,
        Base,
        Theirs,
    }
    let mut out = Vec::new();
    let mut at = At::Out;
    let (mut start, mut ours_start, mut ours_end, mut base, mut theirs_start) = (0, 0, 0, None::<Range<usize>>, 0);
    let mut base_start = 0;
    let mut ours_name = String::new();
    let mut pos = 0;
    for line in text.split_inclusive('\n') {
        let next = pos + line.len();
        match at {
            At::Out => {
                if let Some(n) = marker(line, '<') {
                    (start, ours_start, base, ours_name) = (pos, next, None, n.to_string());
                    at = At::Ours;
                }
            }
            At::Ours | At::Base => {
                if marker(line, '<').is_some() {
                    // Another block begun before this one ended: from it.
                    (start, ours_start, base, ours_name) = (pos, next, None, marker(line, '<').unwrap_or("").to_string());
                    at = At::Ours;
                } else if at == At::Ours && marker(line, '|').is_some() {
                    ours_end = pos;
                    base_start = next;
                    at = At::Base;
                } else if marker(line, '=').is_some() {
                    if at == At::Ours {
                        ours_end = pos;
                    } else {
                        base = Some(base_start..pos);
                    }
                    theirs_start = next;
                    at = At::Theirs;
                }
            }
            At::Theirs => {
                if let Some(n) = marker(line, '>') {
                    out.push(Block { all: start..next, ours: ours_start..ours_end, base: base.take(), theirs: theirs_start..pos, ours_name: std::mem::take(&mut ours_name), theirs_name: n.to_string() });
                    at = At::Out;
                } else if marker(line, '<').is_some() {
                    (start, ours_start, base, ours_name) = (pos, next, None, marker(line, '<').unwrap_or("").to_string());
                    at = At::Ours;
                }
            }
        }
        pos = next;
    }
    out
}

/// `text` with the block `b` (one of blocks(text)) put back as `pick`.
pub fn resolve(text: &str, b: &Block, pick: Pick) -> String {
    let side = |r: &Range<usize>| &text[r.clone()];
    let mut kept = match pick {
        Pick::Ours => side(&b.ours).to_string(),
        Pick::Theirs => side(&b.theirs).to_string(),
        Pick::Both => {
            let mut s = side(&b.ours).to_string();
            // (Ours' last line without an end, before theirs: one added.)
            if !s.is_empty() && !s.ends_with('\n') {
                s.push_str(if text.contains("\r\n") { "\r\n" } else { "\n" });
            }
            s + side(&b.theirs)
        }
    };
    // The block was the file's end with no line end after its last
    // marker: neither is the side kept.
    if b.all.end == text.len() && !text.ends_with('\n') && kept.ends_with('\n') {
        kept.pop();
        if kept.ends_with('\r') {
            kept.pop();
        }
    }
    format!("{}{}{}", &text[..b.all.start], kept, &text[b.all.end..])
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "a\n<<<<<<< HEAD\nours 1\nours 2\n=======\ntheirs\n>>>>>>> feature\nb\n";

    #[test]
    fn blocks_are_found_and_resolved() {
        let b = blocks(T);
        assert_eq!(b.len(), 1);
        assert_eq!((b[0].ours_name.as_str(), b[0].theirs_name.as_str()), ("HEAD", "feature"));
        assert_eq!(&T[b[0].ours.clone()], "ours 1\nours 2\n");
        assert_eq!(&T[b[0].theirs.clone()], "theirs\n");
        assert_eq!(resolve(T, &b[0], Pick::Ours), "a\nours 1\nours 2\nb\n");
        assert_eq!(resolve(T, &b[0], Pick::Theirs), "a\ntheirs\nb\n");
        assert_eq!(resolve(T, &b[0], Pick::Both), "a\nours 1\nours 2\ntheirs\nb\n");
    }

    #[test]
    fn diff3_crlf_and_empty_sides() {
        let t = "<<<<<<< ours\r\nx\r\n||||||| base\r\nold\r\n=======\r\n>>>>>>> theirs\r\nend\r\n";
        let b = blocks(t);
        assert_eq!(b.len(), 1);
        assert_eq!(&t[b[0].base.clone().unwrap()], "old\r\n");
        assert_eq!(&t[b[0].theirs.clone()], "");
        assert_eq!(resolve(t, &b[0], Pick::Theirs), "end\r\n");
        assert_eq!(resolve(t, &b[0], Pick::Both), "x\r\nend\r\n");
    }

    #[test]
    fn markers_must_be_exact() {
        // Eight '<', a marker in a line's middle, one never ended: none.
        assert!(blocks("<<<<<<<< x\n=======\n>>>>>>> y\n").is_empty());
        assert!(blocks("a <<<<<<< x\n=======\n>>>>>>> y\n").is_empty());
        assert!(blocks("<<<<<<< x\nours\n=======\ntheirs\n").is_empty());
        assert!(blocks("=======\n>>>>>>> y\n").is_empty());
        // Two blocks, the second at the file's end with no line end.
        let t = "<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nmid\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b";
        let b = blocks(t);
        assert_eq!(b.len(), 2);
        assert_eq!(resolve(t, &b[1], Pick::Ours), "<<<<<<< a\n1\n=======\n2\n>>>>>>> b\nmid\n3");
        let once = resolve(t, &b[0], Pick::Theirs);
        assert_eq!(once, "2\nmid\n<<<<<<< a\n3\n=======\n4\n>>>>>>> b");
        assert_eq!(blocks(&once).len(), 1, "the other still there");
    }
}
