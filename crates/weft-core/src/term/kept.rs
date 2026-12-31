//! What a terminal knows of its shell besides the text, kept while that
//! shell goes on without it (crate::held): the command blocks, whether
//! pasted text is bracketed. The text comes back from the host, without
//! the marks; the blocks find their lines in it again by what is on them.

use super::{Block, BlockState, Term};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// The blocks kept at most: the last ones.
const BLOCKS: usize = 1000;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
pub struct Kept {
    #[serde(default)]
    pub blocks: Vec<KeptBlock>,
    /// The program there wants pasted text marked.
    #[serde(default)]
    pub paste: bool,
    /// Its shell marks where a command starts.
    #[serde(default)]
    pub starts: bool,
}

/// A block, its places as lines of text (a long one that wraps is one:
/// the width may be another when it comes back).
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct KeptBlock {
    line: u64,
    /// What its prompt's line begins with.
    text: String,
    /// Lines after `line`, and the cells into it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    input: Option<(u64, usize)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    out: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    exit: Option<i32>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    command: String,
    /// Seconds since 1970, and how long it took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    started: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    took: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    folded: bool,
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Term {
    /// Where each line of text begins (an absolute line), in order.
    fn text_lines(&self) -> Vec<u64> {
        let mut starts = Vec::new();
        let mut goes_on = false;
        for abs in self.first_line()..self.end_line() {
            if !goes_on {
                starts.push(abs);
            }
            goes_on = self.line(abs).is_some_and(|r| r.wrapped);
        }
        starts
    }

    fn text_line(&self, starts: &[u64], n: usize) -> String {
        let to = starts.get(n + 1).copied().unwrap_or(self.end_line());
        self.lines_text(starts[n], to).trim_end().to_string()
    }

    /// What to keep of it. (Not a command typed with a leading space, nor
    /// blocks guessed: those are guessed again.)
    pub fn keep(&self) -> Kept {
        let starts = self.text_lines();
        let of = |abs: u64| starts.partition_point(|s| *s <= abs).saturating_sub(1);
        let now = unix_now();
        let from = self.blocks.len().saturating_sub(BLOCKS);
        let blocks = self.blocks[from..]
            .iter()
            .filter(|b| !b.guessed && !b.private && b.prompt_line >= self.first_line())
            .map(|b| {
                let line = of(b.prompt_line);
                let after = |abs: u64| (of(abs).max(line) - line) as u64;
                let input = b.input.map(|(abs, col)| (after(abs), abs.saturating_sub(starts[of(abs)]) as usize * self.cols + col));
                let mut text = self.text_line(&starts, line);
                if let (BlockState::Prompt, Some((abs, col))) = (b.state(), b.input) {
                    // (What is typed at it may change.)
                    if of(abs) == line {
                        text = self.text_between((starts[line], 0), (abs, col)).trim_end().to_string();
                    }
                }
                KeptBlock {
                    line: line as u64,
                    text: text.chars().take(200).collect(),
                    input,
                    out: b.out_line.map(after),
                    end: b.end_line.map(after),
                    exit: b.exit,
                    command: b.command.clone(),
                    started: b.started.map(|s| now.saturating_sub(s.elapsed().as_secs())),
                    took: b.duration.map(|d| d.as_secs_f64()),
                    folded: b.folded,
                }
            })
            .collect();
        Kept { blocks, paste: self.bracketed_paste, starts: self.saw_start }
    }

    /// The blocks kept, put to the text come back. `idle`: its shell waits
    /// at a prompt now (None: not known).
    pub fn take_back(&mut self, kept: &Kept, idle: Option<bool>) {
        let starts = self.text_lines();
        let lines: Vec<String> = (0..starts.len()).map(|n| self.text_line(&starts, n)).collect();
        // Lines may have gone off the top: all moved up by as many. By how
        // many, most of the blocks' own lines tell (prompts look alike:
        // the commands after them do not).
        let mut votes: HashMap<i64, usize> = HashMap::new();
        for b in kept.blocks.iter().rev().take(100).filter(|b| !b.text.is_empty()) {
            for (n, _) in lines.iter().enumerate().filter(|(_, l)| l.starts_with(&b.text)) {
                *votes.entry((n as i64).wrapping_sub(b.line as i64)).or_default() += 1;
            }
        }
        let by = votes.into_iter().max_by_key(|(by, n)| (*n, std::cmp::Reverse(by.unsigned_abs()), *by)).map_or(0, |v| v.0);
        let place = |line: u64| usize::try_from((line as i64).wrapping_add(by)).ok().filter(|n| *n < starts.len());
        let now = unix_now();
        self.blocks.clear();
        for b in &kept.blocks {
            let Some(line) = place(b.line).filter(|n| lines[*n].starts_with(&b.text)) else { continue };
            let last = starts.len() - 1;
            let abs = |after: u64| starts[line.saturating_add(after as usize).min(last)];
            let id = self.next_block;
            self.next_block += 1;
            self.blocks.push(Block {
                id,
                prompt_line: starts[line],
                input: b.input.map(|(after, col)| (abs(after).saturating_add((col / self.cols) as u64), col % self.cols)),
                out_line: b.out.map(abs),
                end_line: b.end.map(abs),
                exit: b.exit,
                command: b.command.clone(),
                started: b.started.and_then(|s| Instant::now().checked_sub(Duration::from_secs(now.saturating_sub(s)))),
                duration: b.took.and_then(|s| Duration::try_from_secs_f64(s).ok()),
                folded: b.folded,
                guessed: false,
                private: false,
            });
        }
        // The last one, as its shell is now.
        let here = (self.cursor_abs(), self.cx);
        let row = |abs: u64| starts.partition_point(|s| *s <= abs);
        let state = self.blocks.last().map(|b| (b.state(), b.input));
        match (idle, state) {
            // Its command ended meanwhile (how is not known), or others
            // ran: at a new prompt.
            (Some(true), Some((BlockState::Prompt, Some(at)))) if row(at.0) == row(here.0) => {}
            // (Nothing kept of it: whether it marks its prompts is not known.)
            (Some(true), _) if !self.alt_active && (kept.starts || !kept.blocks.is_empty()) => {
                if let Some(b) = self.blocks.last_mut() {
                    if b.state() == BlockState::Running {
                        (b.end_line, b.started) = (Some(here.0.max(b.out_line.unwrap_or(0))), None);
                    }
                }
                self.mark_prompt();
                self.mark_input();
            }
            // One was started since.
            (Some(false), Some((BlockState::Prompt, Some(at)))) => {
                let next = starts.get(row(at.0)).copied().unwrap_or(self.end_line());
                let command = self.text_between(at, (next.saturating_sub(1), usize::MAX)).trim().to_string();
                if let Some(b) = self.blocks.last_mut() {
                    (b.out_line, b.command) = (Some(next), command);
                }
            }
            _ => {}
        }
        self.saw_start = kept.starts;
        self.integrated = kept.starts || !self.blocks.is_empty();
        if idle != Some(true) {
            self.bracketed_paste = kept.paste;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fed(cols: usize, rows: usize, s: &str) -> Term {
        let mut t = Term::new(cols, rows);
        t.feed(&mut vte::Parser::new(), s.as_bytes());
        t
    }

    fn cmd(c: &str, out: &str, code: i32) -> String {
        format!("\x1b]133;A\x07$ \x1b]133;B\x07{c}\r\n\x1b]133;C\x07{out}\x1b]133;D;{code}\x07")
    }

    fn without_marks(s: &str) -> String {
        let mut out = String::new();
        let mut rest = s;
        while let Some(i) = rest.find("\x1b]133;") {
            out.push_str(&rest[..i]);
            rest = &rest[i + rest[i..].find('\x07').unwrap() + 1..];
        }
        out + rest
    }

    /// The blocks are on their commands again: at another width, with lines
    /// gone off the top, with the same command more than once.
    #[test]
    fn blocks_find_their_lines_again() {
        let long = "y".repeat(50);
        let text = cmd("ls", "a\r\nb\r\n", 0) + &cmd("make", &format!("{long}\r\n"), 2) + &cmd("ls", "a\r\n", 0) + "\x1b]133;A\x07$ \x1b]133;B\x07";
        let t = fed(40, 8, &text);
        let kept: Kept = serde_json::from_str(&serde_json::to_string(&t.keep()).unwrap()).unwrap();
        assert_eq!(kept, t.keep(), "as it was written");
        for (cols, cut) in [(40, ""), (20, ""), (80, "$ ls\r\na\r\nb\r\n")] {
            let plain = without_marks(&text);
            let mut back = fed(cols, 8, plain.strip_prefix(cut).unwrap());
            back.take_back(&kept, Some(true));
            let of = |t: &Term| t.blocks.iter().map(|b| (b.command.clone(), b.exit, t.block_output(b), b.state())).collect::<Vec<_>>();
            assert_eq!(of(&back), of(&t)[usize::from(!cut.is_empty())..], "{cols} columns");
            assert!(back.at_prompt() && back.integrated);
            // And go on from there.
            back.feed(&mut vte::Parser::new(), b"pwd\r\n\x1b]133;C\x07/x\r\n\x1b]133;D;0\x07\x1b]133;A\x07$ \x1b]133;B\x07");
            let b = &back.blocks[back.blocks.len() - 2];
            assert_eq!((b.command.as_str(), b.exit, back.block_output(b).as_str()), ("pwd", Some(0), "/x"));
        }
    }

    /// What ran when weft went is running, or ended meanwhile.
    #[test]
    fn the_last_block_is_as_its_shell_is_now() {
        let t = fed(40, 8, &(cmd("ls", "a\r\n", 0) + "\x1b]133;A\x07$ \x1b]133;B\x07make\r\n\x1b]133;C\x07one\r\n"));
        let kept = t.keep();
        let mut back = fed(40, 8, "$ ls\r\na\r\n$ make\r\none\r\ntwo\r\n");
        back.take_back(&kept, Some(false));
        let b = back.blocks.last().unwrap();
        assert!(back.running() && b.command == "make" && b.elapsed().is_some());
        let mut back = fed(40, 8, "$ ls\r\na\r\n$ make\r\none\r\ntwo\r\n$ ");
        back.take_back(&kept, Some(true));
        let b = &back.blocks[1];
        assert_eq!((b.command.as_str(), b.exit, back.block_output(b).as_str(), b.elapsed()), ("make", None, "one\ntwo", None));
        assert!(back.at_prompt() && back.blocks.len() == 3);
        // Started after it was last kept.
        let kept = fed(40, 8, "\x1b]133;A\x07$ \x1b]133;B\x07").keep();
        let mut back = fed(40, 8, "$ sleep 9\r\n");
        back.take_back(&kept, Some(false));
        assert!(back.running() && back.blocks[0].command == "sleep 9");
        // Nothing kept (another computer's weft): as its shell marks it.
        let mut back = fed(40, 8, "$ ls\r\na\r\n$ ");
        back.take_back(&Kept::default(), Some(true));
        assert!(back.blocks.is_empty() && !back.integrated);
        // Kept with no command run yet: a prompt to go on from.
        back.take_back(&Kept { starts: true, ..Default::default() }, Some(true));
        assert!(back.at_prompt() && back.blocks.len() == 1);
    }

    /// What was kept is another shell's, or nonsense: no block on lines
    /// not its own, no end of weft.
    #[test]
    fn blocks_that_are_not_there() {
        let kept = fed(40, 8, &cmd("ls", "a\r\n", 0)).keep();
        let mut back = fed(40, 8, "other\r\n");
        back.take_back(&kept, None);
        assert!(back.blocks.is_empty());
        let odd: Kept = serde_json::from_str(
            r#"{"blocks":[{"line":18446744073709551615,"text":"","input":[18446744073709551615,99999],"out":18446744073709551615,"end":3},{"line":0,"text":"other","input":[0,18446744073709551615],"out":18446744073709551615,"took":-1.0}]}"#,
        )
        .unwrap();
        for idle in [None, Some(false), Some(true)] {
            back.take_back(&odd, idle);
            back.blocks.iter().for_each(|b| drop(back.block_output(b)));
            let _ = back.keep();
        }
        // A command typed after a space is not written anywhere.
        let t = fed(40, 8, &cmd(" secret", "a\r\n", 0));
        assert!(!serde_json::to_string(&t.keep()).unwrap().contains("secret"));
    }
}
