//! The review view of a diff: a tab where the editor is, for a file's
//! changes (in the work tree, staged, new), a commit's, or what is between
//! two commits. git says what changed (weft_core::gitdiff reads it); this
//! shows it inline (removed and added lines one after the other, or a
//! changed line as one line with what went struck out and what came marked)
//! or side by side (the old on the left, the new on the right), what
//! changed inside a changed line marked darker, and goes from change to
//! change (↑ ↓, F7 and Shift+F7). Only the rows in sight are drawn. A
//! work tree's diff stages, unstages or discards a hunk, or the lines
//! picked in it (a patch of them for git apply, weft_core::gitdiff::patch).

use crate::app::{App, Document, Pending};
use crate::theme;
use egui::text::LayoutJob;
use egui::{vec2, Color32, FontId, RichText, ScrollArea, Sense, Stroke, TextFormat, Ui};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use weft_core::gitdiff::{self, FileDiff, Kind, Status};

/// How a diff is shown (kept in settings).
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
#[serde(default)]
pub struct DiffPrefs {
    pub side_by_side: bool,
    /// Inline: a changed line as one line (what went and what came in it).
    pub one_line: bool,
    /// The whole file around the changes, not a few lines.
    pub whole_file: bool,
    pub ignore_space: bool,
    /// A drag moves the view (as it did before text could be selected);
    /// else it selects text. The middle button's drag moves it either way.
    pub drag_scrolls: bool,
}

/// What a diff is of.
#[derive(Clone, Debug, PartialEq)]
pub enum DiffSpec {
    /// The change in the work tree not staged (a rename: both paths).
    Work(Vec<String>),
    Staged(Vec<String>),
    /// A file git does not track yet: all of it new.
    Untracked(String),
    /// A commit's change (to these paths only, if any).
    Commit { rev: String, paths: Vec<String> },
    /// From one commit (or branch, tag) to another.
    Between { from: String, to: String, paths: Vec<String> },
    /// From a commit to the files as they are now.
    Since { rev: String, paths: Vec<String> },
    /// A file's lines, each with the commit that last changed it
    /// (crate::blame_ui), as the work tree has them.
    Blame(String),
}

impl DiffSpec {
    /// git's arguments for it: `context` lines around each change, spaces
    /// ignored or not. Paths as they are, quoted names written out.
    pub fn args(&self, context: u32, ignore_space: bool) -> Vec<String> {
        // (Names written out; a blank line of context as " ", whatever the
        // person's diff.suppressBlankEmpty.)
        let mut a: Vec<String> = ["-c", "core.quotePath=false", "-c", "diff.suppressBlankEmpty=false"].map(String::from).to_vec();
        let opts = |a: &mut Vec<String>, renames: bool| {
            // (The paths' prefixes as read, whatever diff.noprefix or
            // diff.mnemonicPrefix say.)
            a.extend(["--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/"].map(String::from));
            a.push(format!("-U{context}"));
            if renames {
                a.push("-M".into());
            }
            if ignore_space {
                a.push("-w".into());
            }
        };
        if let DiffSpec::Blame(p) = self {
            return weft_core::gitblame::args(p, ignore_space);
        }
        let paths = |a: &mut Vec<String>, p: &[String]| {
            if !p.is_empty() {
                a.push("--".into());
                a.extend(p.iter().cloned());
            }
        };
        match self {
            DiffSpec::Work(p) => {
                a.push("diff".into());
                opts(&mut a, true);
                paths(&mut a, p);
            }
            DiffSpec::Staged(p) => {
                a.push("diff".into());
                opts(&mut a, true);
                a.push("--cached".into());
                paths(&mut a, p);
            }
            DiffSpec::Untracked(p) => {
                a.push("diff".into());
                opts(&mut a, false);
                a.extend(["--no-index", "--", "/dev/null"].map(String::from));
                a.push(p.clone());
            }
            DiffSpec::Commit { rev, paths: p } => {
                a.extend(["show", "--format=", "-m", "--first-parent"].map(String::from));
                opts(&mut a, true);
                a.push(rev.clone());
                paths(&mut a, p);
            }
            DiffSpec::Between { from, to, paths: p } => {
                a.push("diff".into());
                opts(&mut a, true);
                a.push(from.clone());
                a.push(to.clone());
                paths(&mut a, p);
            }
            DiffSpec::Since { rev, paths: p } => {
                a.push("diff".into());
                opts(&mut a, true);
                a.push(rev.clone());
                paths(&mut a, p);
            }
            DiffSpec::Blame(_) => {}
        }
        a
    }

    /// Its tab's name: the whole path (two files of one name are two tabs).
    pub fn title(&self) -> String {
        let path = |p: &[String]| p.first().cloned().unwrap_or_else(|| "all".into());
        match self {
            DiffSpec::Work(p) => format!("Δ {}", path(p)),
            DiffSpec::Staged(p) => format!("Δ {} (staged)", path(p)),
            DiffSpec::Untracked(p) => format!("Δ {p} (new)"),
            DiffSpec::Commit { rev, .. } => format!("Δ {}", rev.chars().take(9).collect::<String>()),
            DiffSpec::Between { from, to, .. } => format!("Δ {from}..{to}"),
            DiffSpec::Since { rev, .. } => format!("Δ {}..now", rev.chars().take(9).collect::<String>()),
            DiffSpec::Blame(p) => format!("Blame {p}"),
        }
    }

    /// Its name in the tab bar: a file's name, a commit's hash, two refs.
    pub fn label(&self) -> String {
        let name = |p: &str| p.rsplit('/').next().unwrap_or(p).to_string();
        match self {
            DiffSpec::Work(p) => format!("Δ {}", name(p.first().map(String::as_str).unwrap_or("all"))),
            DiffSpec::Staged(p) => format!("Δ {} (staged)", name(p.first().map(String::as_str).unwrap_or("all"))),
            DiffSpec::Untracked(p) => format!("Δ {} (new)", name(p)),
            DiffSpec::Commit { rev, .. } => format!("Δ {}", rev.chars().take(7).collect::<String>()),
            DiffSpec::Between { from, to, .. } => format!("Δ {}..{}", from.chars().take(7).collect::<String>(), to.chars().take(7).collect::<String>()),
            DiffSpec::Since { rev, .. } => format!("Δ {}..now", rev.chars().take(7).collect::<String>()),
            DiffSpec::Blame(p) => format!("Blame {}", name(p)),
        }
    }

    /// The paths of a work tree's change it follows.
    fn paths(&self) -> Vec<String> {
        match self {
            DiffSpec::Work(p) | DiffSpec::Staged(p) => p.clone(),
            DiffSpec::Untracked(p) | DiffSpec::Blame(p) => vec![p.clone()],
            _ => Vec::new(),
        }
    }

    /// Changes as the work tree does (asked again when its state does).
    fn live(&self) -> bool {
        matches!(self, DiffSpec::Work(_) | DiffSpec::Staged(_) | DiffSpec::Untracked(_) | DiffSpec::Blame(_))
    }

    pub fn is_blame(&self) -> bool {
        matches!(self, DiffSpec::Blame(_))
    }
}

/// One row of the view.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Row {
    File(usize),
    /// A file's note (binary, a mode, no text change), by its place in
    /// `notes` (usize::MAX: binary, usize::MAX - 1: nothing in text).
    Note(usize, usize),
    Hunk(usize, usize),
    Line(usize, usize, usize),
    /// A changed line as one: the added line (its pair the removed).
    Merged(usize, usize, usize),
    Pair(usize, usize, Option<usize>, Option<usize>),
}

pub struct DiffDoc {
    pub id: u64,
    /// Which asking of it the answer must be (an older one, late, is not).
    asking: u64,
    /// What it was asked with: the whole file, spaces ignored.
    asked_with: (bool, bool),
    /// Kept open: a click on another file in the Git tab opens another tab
    /// (else that click shows its diff here, a preview).
    pub keep: bool,
    /// What git printed last (the same again is not read again).
    out_hash: u64,
    pub top: String,
    pub spec: DiffSpec,
    pub files: Vec<FileDiff>,
    pub cut: bool,
    pub loading: bool,
    pub error: Option<String>,
    asked: Instant,
    /// The work tree's state of its paths when it was asked for (a live
    /// diff is asked again when it changes).
    seen: String,
    rows: Vec<Row>,
    rows_for: Option<(bool, bool)>,
    /// The rows where a run of changes starts, and the one gone to last.
    changes: Vec<usize>,
    cur: usize,
    longest: usize,
    jump: Option<usize>,
    /// A step asked for by Next / Previous change (the keys).
    pub step: i32,
    /// The changed lines picked (file, hunk, line) to stage, unstage or
    /// discard alone, and the one a Shift+click runs from.
    pub picked: BTreeSet<(usize, usize, usize)>,
    anchor: Option<usize>,
    /// A discard pressed once (what, when): it goes at a second press.
    armed: Option<(String, Instant)>,
    /// A patch of it sent to git: its lines are not the file's until it
    /// is read again (nothing more staged or discarded from it till then).
    stale: bool,
    stale_at: Option<Instant>,
    /// A blame's lines (DiffSpec::Blame).
    pub blame: std::sync::Arc<weft_core::gitblame::Blame>,
    /// Its find bar (Ctrl+F), open; what it looked for last (opened again
    /// with it).
    pub find: Option<DiffFind>,
    found_last: String,
    /// The text dragged over, and the drag going on.
    sel: Option<Sel>,
    dragging: bool,
    /// The view held by the middle button, moved as it moves.
    panning: bool,
    /// The row and side a menu was opened on (its "Copy line").
    menu_at: Option<(usize, usize)>,
}

/// A diff tab's find bar: what is looked for (case not minded), the match
/// gone to, and the matches (counted again when it or the rows change).
#[derive(Default)]
pub struct DiffFind {
    pub query: String,
    cur: usize,
    focus: bool,
    /// Go next to the first match from the selection or the top of the
    /// view (it was the first in the diff).
    seek: bool,
    found: Option<(u64, Vec<Hit>)>,
}

/// A match: its row, side (0; side by side 1 the right), and characters.
type Hit = (usize, usize, usize, usize);

impl DiffFind {
    fn hits(&self) -> &[Hit] {
        self.found.as_ref().map(|f| f.1.as_slice()).unwrap_or(&[])
    }

    /// Its matches in `d` as it is now.
    fn refresh(&mut self, d: &DiffDoc) {
        let key = crate::app::text_hash(&format!("{}\0{}\0{:?}\0{}", self.query, d.out_hash, d.rows_for, d.rows.len()));
        if self.found.as_ref().is_none_or(|f| f.0 != key) {
            self.found = Some((key, d.find_hits(&self.query)));
        }
        self.cur = self.cur.min(self.hits().len().saturating_sub(1));
    }
}

/// Text dragged over on one side: from where the drag began to where it
/// is (row, character; usize::MAX the row's end).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Sel {
    side: usize,
    from: (usize, usize),
    to: (usize, usize),
}

impl Sel {
    fn span(&self) -> ((usize, usize), (usize, usize)) {
        if self.from <= self.to { (self.from, self.to) } else { (self.to, self.from) }
    }

    /// The characters of row `r` in it (usize::MAX: on past its end).
    fn of_row(&self, r: usize) -> Option<(usize, usize)> {
        let (a, b) = self.span();
        (a.0..=b.0).contains(&r).then_some((if r == a.0 { a.1 } else { 0 }, if r == b.0 { b.1 } else { usize::MAX }))
    }
}

/// A diff tab's find field (Esc is its own there).
pub fn find_field(id: u64) -> egui::Id {
    egui::Id::new(("diff-find-q", id))
}

/// A diff tab's view with the keyboard (Esc closes its find bar there).
pub fn view_field(id: u64) -> egui::Id {
    egui::Id::new(("diff-view", id))
}

/// What a work tree's diff does to the lines picked or a hunk.
#[derive(Clone, Copy, PartialEq, Debug)]
enum PartAct {
    Stage,
    Unstage,
    Discard,
}

impl PartAct {
    fn word(self) -> &'static str {
        match self {
            PartAct::Stage => "Stage",
            PartAct::Unstage => "Unstage",
            PartAct::Discard => "Discard",
        }
    }

    /// git apply's arguments (the patch on its stdin).
    fn args(self) -> Vec<String> {
        let a: &[&str] = match self {
            PartAct::Stage => &["apply", "--cached", "--recount", "--whitespace=nowarn"],
            PartAct::Unstage => &["apply", "--cached", "-R", "--recount", "--whitespace=nowarn"],
            PartAct::Discard => &["apply", "-R", "--recount", "--whitespace=nowarn"],
        };
        a.iter().map(|s| s.to_string()).collect()
    }
}

/// A line of a diff: its file, hunk and place in the hunk.
type LineAt = (usize, usize, usize);

/// A hunk (file, hunk) and its lines picked (None: all of it).
type HunkPick = (usize, usize, Option<Vec<usize>>);

/// A discard pressed once goes when pressed again within this.
const ARMED: Duration = Duration::from_secs(5);

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A live diff is asked again at most this often while its state stays.
const AGAIN: Duration = Duration::from_secs(10);

impl DiffDoc {
    /// Read as git has it now (not asked again after a command of ours,
    /// nor being asked).
    #[cfg(test)]
    pub fn settled(&self) -> bool {
        !self.stale && !self.loading
    }

    /// The changed lines a row shows (a line, a changed line as one, a pair
    /// side by side); none for the others.
    fn row_lines(&self, r: usize) -> Vec<LineAt> {
        let changed = |fi: usize, hi: usize, li: usize| self.files.get(fi).and_then(|f| f.hunks.get(hi)).and_then(|h| h.lines.get(li)).is_some_and(|l| l.kind != Kind::Same);
        let lines: Vec<LineAt> = match self.rows.get(r) {
            Some(&Row::Line(fi, hi, li)) => vec![(fi, hi, li)],
            Some(&Row::Merged(fi, hi, li)) => {
                let pair = self.files.get(fi).and_then(|f| f.hunks.get(hi)).and_then(|h| h.lines.get(li)).and_then(|l| l.pair);
                std::iter::once(li).chain(pair).map(|i| (fi, hi, i)).collect()
            }
            Some(&Row::Pair(fi, hi, l, r)) => [l, r].into_iter().flatten().map(|i| (fi, hi, i)).collect(),
            _ => Vec::new(),
        };
        lines.into_iter().filter(|&(fi, hi, li)| changed(fi, hi, li)).collect()
    }

    fn build(&mut self, prefs: DiffPrefs) {
        let key = (prefs.side_by_side, prefs.one_line);
        if self.rows_for == Some(key) {
            return;
        }
        self.rows_for = Some(key);
        let mut rows = Vec::new();
        for (fi, f) in self.files.iter().enumerate() {
            rows.push(Row::File(fi));
            if f.binary {
                rows.push(Row::Note(fi, usize::MAX));
            }
            if f.combined {
                rows.push(Row::Note(fi, usize::MAX - 2));
            }
            for ni in 0..f.notes.len() {
                rows.push(Row::Note(fi, ni));
            }
            if f.hunks.is_empty() && !f.binary && f.notes.is_empty() {
                rows.push(Row::Note(fi, usize::MAX - 1));
            }
            for (hi, h) in f.hunks.iter().enumerate() {
                rows.push(Row::Hunk(fi, hi));
                if prefs.side_by_side {
                    rows.extend(gitdiff::side_by_side(h).into_iter().map(|(l, r)| Row::Pair(fi, hi, l, r)));
                } else if prefs.one_line {
                    // A changed line as one where its removed line was, the
                    // lines of its run with no pair after it, as they came
                    // (six lines made one: the one, then the five gone; not
                    // the five first, the one under them as if it had been
                    // all). A run with no pair: its removed, then its added.
                    let (mut gone, mut came) = (Vec::new(), Vec::new());
                    for (l, r) in gitdiff::side_by_side(h) {
                        match (l.map(|i| &h.lines[i]), r) {
                            (Some(old), _) if old.kind == Kind::Same => {
                                rows.append(&mut gone);
                                rows.append(&mut came);
                                rows.push(Row::Line(fi, hi, l.unwrap_or_default()));
                            }
                            (Some(old), Some(a)) if old.pair == Some(a) => {
                                rows.append(&mut gone);
                                rows.append(&mut came);
                                rows.push(Row::Merged(fi, hi, a));
                            }
                            _ => {
                                gone.extend(l.map(|i| Row::Line(fi, hi, i)));
                                came.extend(r.map(|i| Row::Line(fi, hi, i)));
                            }
                        }
                    }
                    rows.append(&mut gone);
                    rows.append(&mut came);
                } else {
                    rows.extend((0..h.lines.len()).map(|li| Row::Line(fi, hi, li)));
                }
            }
        }
        let changed = |r: &Row| match *r {
            Row::Line(fi, hi, li) => self.files[fi].hunks[hi].lines[li].kind != Kind::Same,
            Row::Merged(..) => true,
            Row::Pair(fi, hi, l, r) => {
                let k = |i: Option<usize>| i.map(|i| self.files[fi].hunks[hi].lines[i].kind);
                k(l) != Some(Kind::Same) || k(r) != Some(Kind::Same)
            }
            _ => false,
        };
        self.changes = (0..rows.len()).filter(|&i| changed(&rows[i]) && (i == 0 || !changed(&rows[i - 1]))).collect();
        self.longest = self.files.iter().flat_map(|f| &f.hunks).flat_map(|h| &h.lines).map(|l| shown_len(&l.text)).max().unwrap_or(0);
        self.cur = self.cur.min(self.changes.len().saturating_sub(1));
        self.rows = rows;
        // (A row's place is another's now.)
        (self.anchor, self.sel, self.dragging, self.panning, self.menu_at) = (None, None, false, false, None);
    }

    /// A row's characters on a side as shown, each with whether it is the
    /// line's (a changed line as one shows what went too, not copied);
    /// none for a row with no line there.
    fn cells(&self, r: usize, side: usize) -> Option<Vec<(char, bool)>> {
        let line = |fi: usize, hi: usize, li: usize| self.files.get(fi)?.hunks.get(hi)?.lines.get(li);
        match *self.rows.get(r)? {
            Row::Line(fi, hi, li) if side == 0 => Some(line(fi, hi, li)?.text.chars().map(|c| (c, true)).collect()),
            Row::Merged(fi, hi, li) if side == 0 => Some(line(fi, hi, li)?.merged.iter().flat_map(|(k, s)| s.chars().map(move |c| (c, *k != Kind::Removed))).collect()),
            Row::Pair(fi, hi, l, r) => Some(line(fi, hi, if side == 0 { l? } else { r? })?.text.chars().map(|c| (c, true)).collect()),
            _ => None,
        }
    }

    /// A row's line on a side, as copied.
    fn line_text(&self, r: usize, side: usize) -> Option<String> {
        Some(self.cells(r, side)?.into_iter().filter(|c| c.1).map(|c| c.0).collect())
    }

    /// The text selected, as copied: its lines' text alone (no signs, no
    /// numbers), the rows with none (a file's, a hunk's) left out.
    fn sel_text(&self) -> Option<String> {
        let s = self.sel?;
        let (a, b) = s.span();
        if a == b {
            return None;
        }
        let lines: Vec<String> = (a.0..=b.0)
            .filter_map(|r| {
                let cells = self.cells(r, s.side)?;
                let (x, y) = s.of_row(r)?;
                Some(cells[x.min(cells.len())..y.min(cells.len())].iter().filter(|c| c.1).map(|c| c.0).collect())
            })
            .collect();
        Some(lines.join("\n"))
    }

    /// Where `q` is in the rows' text (case not minded), in order.
    fn find_hits(&self, q: &str) -> Vec<Hit> {
        let low = |c: char| c.to_lowercase().next().unwrap_or(c);
        let q: Vec<char> = q.chars().map(low).collect();
        let mut out = Vec::new();
        if q.is_empty() {
            return out;
        }
        let sides = if self.rows_for.is_some_and(|k| k.0) { 2 } else { 1 };
        for r in 0..self.rows.len() {
            for side in 0..sides {
                let Some(cells) = self.cells(r, side) else { continue };
                let text: Vec<char> = cells.iter().map(|c| low(c.0)).collect();
                let mut i = 0;
                while i + q.len() <= text.len() {
                    if text[i..i + q.len()] == q[..] {
                        out.push((r, side, i, i + q.len()));
                        i += q.len();
                    } else {
                        i += 1;
                    }
                }
            }
        }
        out
    }

    /// The change gone to last (Next / Previous change), and how many.
    #[cfg(test)]
    pub fn at_change(&self) -> (usize, usize) {
        (self.cur, self.changes.len())
    }

    /// Added and removed lines in all its files.
    fn counts(&self) -> (usize, usize) {
        self.files.iter().map(|f| f.counts()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
    }
}

/// A line's width as shown, in columns (a tab four; Korean and other wide
/// characters two).
fn shown_len(s: &str) -> usize {
    s.chars().map(col_w).sum()
}

/// A character's width as shown, in columns.
fn col_w(c: char) -> usize {
    match c {
        '\t' => 4,
        '\x1b' | '\r' => 2,
        c => weft_core::term::char_width(c).max(1),
    }
}

/// Where character `i` of a row starts, in columns.
fn col_of(cells: &[(char, bool)], i: usize) -> usize {
    cells.iter().take(i).map(|c| col_w(c.0)).sum()
}

/// Each character's place in a row's text as drawn (a tab four spaces,
/// an escape two letters), and its end's.
fn shown_places(cells: &[(char, bool)]) -> Vec<usize> {
    let mut at = Vec::with_capacity(cells.len() + 1);
    let mut n = 0;
    for c in cells {
        at.push(n);
        n += match c.0 {
            '\t' => 4,
            '\x1b' | '\r' => 2,
            _ => 1,
        };
    }
    at.push(n);
    at
}

/// A row's text laid out as it is drawn (where its letters are: a wide
/// one, a fallback font's, as wide as it is drawn).
fn laid(ctx: &egui::Context, cells: &[(char, bool)], font: &FontId) -> std::sync::Arc<egui::Galley> {
    let s = shown_text(&cells.iter().map(|c| c.0).collect::<String>());
    ctx.fonts(|f| f.layout_no_wrap(s, font.clone(), Color32::WHITE))
}

/// The character boundary nearest `x` points into a row as drawn.
fn char_near(ctx: &egui::Context, cells: &[(char, bool)], font: &FontId, x: f32) -> usize {
    let j = laid(ctx, cells, font).cursor_from_pos(vec2(x, 0.0)).ccursor.index;
    shown_places(cells).iter().position(|&p| p >= j).unwrap_or(cells.len())
}

/// A line's text as shown: tabs as spaces, escapes written out.
fn shown_text(s: &str) -> String {
    s.replace('\t', "    ").replace('\x1b', "\\e").replace('\r', "\\r")
}

/// The state of `paths` in a work tree, as a string to tell a change by.
pub fn seen_of(state: &weft_core::git::Status, paths: &[String]) -> String {
    state.files.iter().filter(|s| paths.contains(&s.path)).map(|s| format!("{}{}{}{};", s.path, s.index, s.work, s.untracked)).collect()
}

/// A line's text with its marked parts on a darker background, tabs as
/// spaces, escapes written out.
fn line_job(text: &str, marks: &[(usize, usize)], font: &FontId, color: Color32, mark: Color32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut add = |s: &str, bg: Color32| {
        job.append(&shown_text(s), 0.0, TextFormat { font_id: font.clone(), color, background: bg, ..Default::default() });
    };
    let mut at = 0;
    for &(a, b) in marks {
        if a < at || b > text.len() || !text.is_char_boundary(a) || !text.is_char_boundary(b) {
            continue;
        }
        add(&text[at..a], Color32::TRANSPARENT);
        add(&text[a..b], mark);
        at = b;
    }
    add(&text[at..], Color32::TRANSPARENT);
    job
}

/// Where line `li` of a hunk is in the file now: its own number, or for
/// a removed line the next line that is still there.
fn new_line_at(h: &gitdiff::Hunk, li: usize) -> u32 {
    h.lines[li..].iter().find_map(|l| l.new_no).unwrap_or(h.new_start + h.new_len.saturating_sub(1)).max(1)
}

fn status_letter(s: Status) -> &'static str {
    match s {
        Status::Modified => "M",
        Status::Added => "A",
        Status::Deleted => "D",
        Status::Renamed(_) => "R",
        Status::Copied(_) => "C",
    }
}

impl App {
    /// A diff in its tab: the same one if it is open (shown, asked again);
    /// with `preview` (a click in the Git tab) in the diff tab not kept
    /// open, as an editor's preview; else a new tab. A tab's key in the
    /// editor is its own ("diff:<id>"), its name the diff's (two work trees'
    /// same file, two tabs).
    pub fn open_diff(&mut self, host: &str, top: &str, spec: DiffSpec, preview: bool) {
        self.win.editor.visible = true;
        let seen = self.git_seen(host, top, &spec.paths());
        if let Some(i) = self.win.editor.tabs.iter().position(|t| self.model.docs[t.doc].host == host && t.diff.as_ref().is_some_and(|d| d.top == top && d.spec == spec)) {
            self.show_diff_tab(i);
            self.ask_diff(i);
            return;
        }
        if preview {
            // (A blame's preview tab and a diff's, each their own: a commit
            // opened from a blame does not take its place.)
            if let Some(i) = self.win.editor.tabs.iter().position(|f| f.diff.as_ref().is_some_and(|d| !d.keep && d.spec.is_blame() == spec.is_blame())) {
                let t = &mut self.win.editor.tabs[i];
                let f = &mut self.model.docs[t.doc];
                // The panel showing it follows it to the other host (its
                // entry would point at nothing).
                let was = (f.host.clone(), f.path.clone());
                f.host = host.to_string();
                for v in self.win.editor_shows.values_mut() {
                    if *v == was {
                        v.0 = host.to_string();
                    }
                }
                if let Some(d) = t.diff.as_mut() {
                    (d.top, d.spec, d.seen, d.out_hash) = (top.to_string(), spec, seen, 0);
                    (d.files, d.rows, d.rows_for, d.changes, d.cur, d.error) = (Vec::new(), Vec::new(), None, Vec::new(), 0, None);
                    (d.picked, d.anchor, d.armed, d.stale, d.stale_at) = (BTreeSet::new(), None, None, false, None);
                    d.blame = Default::default();
                    // Another file's diff: from its top.
                    d.jump = Some(0);
                }
                self.show_diff_tab(i);
                self.ask_diff(i);
                return;
            }
        }
        let doc = DiffDoc {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            asking: 0,
            asked_with: (false, false),
            keep: !preview,
            out_hash: 0,
            top: top.to_string(),
            spec: spec.clone(),
            files: Vec::new(),
            cut: false,
            loading: true,
            error: None,
            asked: Instant::now(),
            seen,
            rows: Vec::new(),
            rows_for: None,
            changes: Vec::new(),
            cur: 0,
            longest: 0,
            jump: None,
            step: 0,
            picked: BTreeSet::new(),
            anchor: None,
            armed: None,
            stale: false,
            stale_at: None,
            blame: Default::default(),
            find: None,
            found_last: String::new(),
            sel: None,
            dragging: false,
            panning: false,
            menu_at: None,
        };
        let key = format!("diff:{}", doc.id);
        // A tab for a diff: nothing to save or read again from a disk.
        let mut d = Document::new(host, &key);
        d.scratch = true;
        let t = self.push_doc_tab(d);
        t.read = true;
        t.diff = Some(Box::new(doc));
        self.show_diff_tab(self.win.editor.tabs.len() - 1);
        self.ask_diff(self.win.editor.active);
    }

    /// The tab at `idx` shown: in the editor panel showing it already (the
    /// keyboard moved there), else in the focused one.
    fn show_diff_tab(&mut self, idx: usize) {
        self.win.editor.active = idx;
        let Some(f) = self.tab_doc(idx) else { return };
        let key = (f.host.clone(), f.path.clone());
        match self.win.editor_shows.iter().find(|(_, v)| **v == key).map(|(n, _)| *n) {
            Some(n) => self.win.editor_focus = n,
            None => {
                self.win.editor_shows.insert(self.win.editor_focus, key);
            }
        }
    }

    /// Next / Previous change: in the diff the focused editor panel shows
    /// (another panel's, behind a window or not shown, stays).
    pub fn step_change(&mut self, by: i32) {
        if !self.win.editor.visible {
            return;
        }
        let Some((host, path)) = self.win.editor_shows.get(&self.win.editor_focus).cloned() else { return };
        let docs = &self.model.docs;
        if let Some(d) = self.win.editor.tabs.iter_mut().find(|t| docs[t.doc].host == host && docs[t.doc].path == path).and_then(|t| t.diff.as_mut()) {
            d.step = by;
        }
    }

    /// Is the tab at `idx` in sight (shown by an editor panel)?
    fn diff_in_sight(&self, idx: usize) -> bool {
        self.win.editor.visible && self.tab_doc(idx).is_some_and(|f| self.win.editor_shows.values().any(|(h, p)| *h == f.host && *p == f.path))
    }

    pub(crate) fn ask_diff(&mut self, idx: usize) {
        let prefs = self.model.settings.diff;
        let Some(t) = self.win.editor.tabs.get_mut(idx) else { return };
        let host = self.model.docs[t.doc].host.clone();
        let Some(d) = t.diff.as_mut() else { return };
        d.loading = true;
        d.asked = Instant::now();
        d.asking += 1;
        d.asked_with = (prefs.whole_file, prefs.ignore_space);
        let args = d.spec.args(if prefs.whole_file { 1_000_000 } else { 3 }, prefs.ignore_space);
        let (top, id, asking) = (d.top.clone(), d.id, d.asking);
        self.request(&host, weft_core::agent::Op::Git { dir: top.clone(), args, input: None }, Pending::DiffDoc { id, asking });
    }

    /// git's answer for a diff tab.
    pub fn on_diff(&mut self, id: u64, asking: u64, ok: bool, r: &Value, err: String) {
        // (An older asking's answer, late: not this one's.)
        let Some(d) = self.win.editor.tabs.iter_mut().filter_map(|f| f.diff.as_mut()).find(|d| d.id == id && d.asking == asking) else { return };
        d.loading = false;
        // (Asked after the patch went: what git has now.)
        if d.stale_at.is_some_and(|t| d.asked >= t) {
            (d.stale, d.stale_at) = (false, None);
        }
        let code = r["code"].as_i64().unwrap_or(-1);
        // (--no-index ends with 1 when there are differences.)
        if ok && (code == 0 || code == 1) {
            let out = r["out"].as_str().unwrap_or("");
            // The same as shown: not read again (a big diff asked again now
            // and then held the window each time).
            let hash = crate::app::text_hash(out);
            if hash == d.out_hash && d.error.is_none() {
                return;
            }
            d.out_hash = hash;
            if d.spec.is_blame() {
                d.blame = std::sync::Arc::new(weft_core::gitblame::parse(out));
                d.cut = r["cut"].as_bool().unwrap_or(false);
                d.error = None;
                return;
            }
            d.files = gitdiff::parse(out);
            // (Its lines' places are another diff's now.)
            (d.picked, d.anchor, d.armed) = (BTreeSet::new(), None, None);
            d.cut = r["cut"].as_bool().unwrap_or(false);
            d.error = None;
            d.rows_for = None;
        } else {
            d.error = Some(if ok { r["err"].as_str().unwrap_or("git failed").trim().lines().last().unwrap_or("git failed").to_string() } else { err });
        }
    }

    /// A git command of ours there ended: its live diffs asked again (a
    /// line staged leaves a file's state as it was, its diff not).
    pub fn diffs_again(&mut self, host: &str, top: &str) {
        let again: Vec<usize> = (0..self.win.editor.tabs.len()).filter(|&i| self.model.docs[self.win.editor.tabs[i].doc].host == host && self.win.editor.tabs[i].diff.as_ref().is_some_and(|d| d.top == top && d.spec.live())).collect();
        for i in again {
            if let Some(d) = self.win.editor.tabs[i].diff.as_mut() {
                (d.stale, d.stale_at) = (true, Some(Instant::now()));
            }
            self.ask_diff(i);
        }
    }

    /// A work tree's state came: its live diffs whose paths changed are
    /// asked again (those in sight also now and then), what they show kept
    /// meanwhile. A file staged whole goes on as staged, unstaged as
    /// changed, a new one added as staged and unstaged again as new: the
    /// diff shown follows it.
    pub fn diffs_follow(&mut self, host: &str, top: &str, state: &weft_core::git::Status) {
        let mut again = Vec::new();
        let in_sight: Vec<bool> = (0..self.win.editor.tabs.len()).map(|i| self.diff_in_sight(i)).collect();
        for (i, f) in self.win.editor.tabs.iter_mut().enumerate() {
            if self.model.docs[f.doc].host != host {
                continue;
            }
            let Some(d) = f.diff.as_mut().filter(|d| d.top == top && d.spec.live() && !d.loading) else { continue };
            let paths = d.spec.paths();
            if let Some(s) = paths.first().and_then(|p| state.files.iter().find(|s| s.path == *p)) {
                let moved = match &d.spec {
                    DiffSpec::Work(p) if !s.unstaged() && s.staged() => Some(DiffSpec::Staged(p.clone())),
                    DiffSpec::Staged(p) if s.untracked => Some(DiffSpec::Untracked(p[0].clone())),
                    DiffSpec::Staged(p) if !s.staged() && s.unstaged() => Some(DiffSpec::Work(p.clone())),
                    DiffSpec::Untracked(p) if !s.untracked && s.staged() => Some(DiffSpec::Staged(vec![p.clone()])),
                    _ => None,
                };
                if let Some(spec) = moved {
                    d.spec = spec;
                    d.seen = String::new();
                    (d.picked, d.anchor, d.armed) = (BTreeSet::new(), None, None);
                    (d.stale, d.stale_at) = (true, Some(Instant::now()));
                }
            }
            let now = seen_of(state, &d.spec.paths());
            if now != d.seen || (in_sight[i] && d.asked.elapsed() >= AGAIN) {
                d.seen = now;
                again.push(i);
            }
        }
        for i in again {
            self.ask_diff(i);
        }
    }

    /// The diff tab at `idx`.
    pub fn ui_diff(&mut self, ui: &mut Ui, idx: usize) {
        let mut prefs = self.model.settings.diff;
        let before = prefs;
        let mut reload = false;
        let mut open: Option<(String, usize)> = None;
        let font = FontId::monospace((self.model.settings.font_size - 1.0).max(9.0));
        let host = self.model.docs[self.win.editor.tabs[idx].doc].host.clone();
        // Its work tree's state kept asked for while it shows (the Git tab
        // may not be open): a change there asks it again.
        if let Some((top, true)) = self.win.editor.tabs[idx].diff.as_ref().map(|d| (d.top.clone(), d.spec.live())) {
            let _ = self.git_status_at(&host, &top);
        }
        if self.win.editor.tabs[idx].diff.as_ref().is_some_and(|d| !d.loading && d.asked_with != (prefs.whole_file, prefs.ignore_space)) {
            self.ask_diff(idx);
        }
        if self.win.editor.tabs[idx].diff.as_ref().is_some_and(|d| d.spec.is_blame()) {
            self.ui_blame(ui, idx);
            return;
        }
        // (Not while git runs there, nor from lines git has not shown yet.)
        let busy = self.win.editor.tabs[idx].diff.as_ref().and_then(|d| self.git_busy(&host, &d.top).or_else(|| d.stale.then(|| "reading the diff again".to_string())));
        // Copy's keys: the text selected copied while the view has the keyboard.
        let copy_keys: Vec<(crate::ui_panels::Cmd, Vec<crate::keys::Shortcut>)> = self.model.keymap.iter().filter(|(c, _)| matches!(c, crate::ui_panels::Cmd::Copy)).cloned().collect();
        let copy_label = copy_keys.first().and_then(|(_, k)| k.first()).map(|s| s.label()).unwrap_or_default();
        // Two editor panels may show this tab: the keyboard, the find bar,
        // a selection being made and the view held belong to the focused
        // one (as the editor's find does), the other only shows it.
        let mine = self.win.drawing.region != crate::app::Region::Editor || self.win.drawing.n == self.win.editor_focus;
        let Some(d) = self.win.editor.tabs[idx].diff.as_mut() else { return };
        d.build(prefs);
        let view_id = view_field(d.id);
        let q_id = find_field(d.id);
        let (in_view, in_find) = ui.memory(|m| (mine && m.has_focus(view_id), mine && m.has_focus(q_id)));
        let mut copy: Option<String> = None;
        let copy_key = in_view
            && ui.input_mut(|i| {
                let mods = i.modifiers;
                let mut hit = false;
                i.events.retain(|e| {
                    let key = match e {
                        egui::Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
                        egui::Event::Copy => crate::keys::clipboard_key(e, mods),
                        _ => None,
                    };
                    let is = key.and_then(|(k, m)| crate::keys::lookup(&copy_keys, k, m, |_| true)).is_some();
                    hit |= is;
                    !is
                });
                hit
            });
        if copy_key {
            copy = d.sel_text();
        }
        // Find: Ctrl+F (⌘F on a Mac) in the view or its find field.
        let mut open_find = (in_view || in_find) && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::F));
        // A work tree's diff: its hunks and lines staged (unstaged,
        // discarded) here. Not with spaces ignored (the patch would not be
        // the file's), nor a diff cut short.
        let acts: &[PartAct] = match d.spec {
            DiffSpec::Work(_) => &[PartAct::Stage, PartAct::Discard],
            DiffSpec::Staged(_) => &[PartAct::Unstage],
            _ => &[],
        };
        let part_off = if acts.is_empty() {
            None
        } else if prefs.ignore_space || d.asked_with.1 {
            Some("lines are staged here with \u{201c}ignore whitespace\u{201d} off")
        } else if d.files.iter().any(gitdiff::not_utf8) {
            Some("lines are not staged here from a file not in UTF-8: stage the whole file in the Git tab")
        } else if d.cut {
            Some("too long to stage lines here: stage the whole file in the Git tab")
        } else {
            None
        };
        let acts: &[PartAct] = if part_off.is_some() { &[] } else { acts };
        if d.armed.as_ref().is_some_and(|(_, t)| t.elapsed() >= ARMED) {
            d.armed = None;
        }
        if d.armed.is_some() {
            ui.ctx().request_repaint_after(Duration::from_millis(500));
        }
        // What a press asked for: (act, the hunks and lines: None all).
        let mut todo: Option<(PartAct, Vec<HunkPick>)> = None;
        let mut clicks: Vec<(usize, Vec<LineAt>, bool)> = Vec::new();
        let mut hunk_click: Option<(PartAct, usize, usize, bool, String)> = None;
        // The tool bar.
        ui.horizontal_wrapped(|ui| {
            ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, crate::ui_panels::host_color(&host));
            ui.add_space(12.0);
            ui.label(RichText::new(format!("{host}  {}", weft_core::shown(&d.top))).size(11.5).color(theme::text_faint()));
        });
        ui.horizontal_wrapped(|ui| {
            if ui.selectable_label(!prefs.side_by_side, RichText::new("Inline").size(12.5)).on_hover_text("removed and added lines one after the other").clicked() {
                prefs.side_by_side = false;
            }
            if ui.selectable_label(prefs.side_by_side, RichText::new("Side by side").size(12.5)).on_hover_text("the old on the left, the new on the right").clicked() {
                prefs.side_by_side = true;
            }
            if !prefs.side_by_side {
                ui.checkbox(&mut prefs.one_line, RichText::new("changed line as one").size(12.0)).on_hover_text("a changed line once: what went struck out, what came marked");
            }
            ui.checkbox(&mut prefs.whole_file, RichText::new("whole file").size(12.0)).on_hover_text("all of the file, not only a few lines around each change");
            ui.checkbox(&mut prefs.ignore_space, RichText::new("ignore whitespace").size(12.0)).on_hover_text("changes in spaces and indents left out (git diff -w)");
            ui.checkbox(&mut prefs.drag_scrolls, RichText::new("drag scrolls").size(12.0)).on_hover_text("a drag moves the view (no text selected); off: a drag selects text. A middle-button drag moves it either way");
        });
        // From change to change, and how much changed.
        ui.horizontal_wrapped(|ui| {
            let n = d.changes.len();
            if ui.add_enabled(n > 0, egui::Button::new("↑").small()).on_hover_text("the change before (Shift+F7)").clicked() {
                d.cur = (d.cur + n - 1) % n.max(1);
                d.jump = d.changes.get(d.cur).copied();
            }
            if ui.add_enabled(n > 0, egui::Button::new("↓").small()).on_hover_text("the next change (F7)").clicked() {
                d.cur = (d.cur + 1) % n.max(1);
                d.jump = d.changes.get(d.cur).copied();
            }
            if n > 0 {
                ui.label(RichText::new(format!("change {} of {n}", d.cur + 1)).size(11.5).color(theme::text_dim()));
            }
            if ui.small_button("Reload").on_hover_text("ask git again").clicked() {
                reload = true;
            }
            if ui.small_button("Find").on_hover_text(if cfg!(target_os = "macos") { "find in it (⌘F)" } else { "find in it (Ctrl+F)" }).clicked() {
                open_find = true;
            }
            ui.checkbox(&mut d.keep, RichText::new("keep open").size(12.0)).on_hover_text("a click on another file in the Git tab opens another tab (else it shows that file here)");
            let (a, r) = d.counts();
            ui.label(RichText::new(format!("{} file{} · ", d.files.len(), if d.files.len() == 1 { "" } else { "s" })).size(11.5).color(theme::text_dim()));
            ui.label(RichText::new(format!("+{a}")).size(11.5).color(theme::ansi(2)));
            ui.label(RichText::new(format!("−{r}")).size(11.5).color(theme::ansi(1)));
            if d.loading {
                ui.spinner();
            }
        });
        // The lines picked: staged (unstaged, discarded) at once.
        if !acts.is_empty() && !d.picked.is_empty() {
            ui.horizontal_wrapped(|ui| {
                let n = d.picked.len();
                ui.label(RichText::new(format!("{n} line{} picked", if n == 1 { "" } else { "s" })).size(11.5).color(theme::accent()));
                for &a in acts {
                    let what = "discard picked".to_string();
                    let label = match a {
                        PartAct::Discard if d.armed.as_ref().is_some_and(|(w, _)| *w == what) => "Discard them: press again".to_string(),
                        PartAct::Discard => "Discard them\u{2026}".to_string(),
                        a => format!("{} them", a.word()),
                    };
                    let b = egui::Button::new(RichText::new(label).size(11.5).color(if a == PartAct::Discard { theme::error() } else { theme::text() })).small();
                    let tip = if a == PartAct::Discard { "their changes in the file are lost (a second press)" } else { "only these lines' changes" };
                    if ui.add_enabled(busy.is_none(), b).on_hover_text(tip).on_disabled_hover_text(busy.as_deref().map(|b| format!("{b} is still running")).unwrap_or_default()).clicked() {
                        if a == PartAct::Discard && d.armed.as_ref().is_none_or(|(w, _)| *w != what) {
                            d.armed = Some((what, Instant::now()));
                        } else {
                            d.armed = None;
                            let mut by: std::collections::BTreeMap<(usize, usize), Vec<usize>> = Default::default();
                            for &(fi, hi, li) in &d.picked {
                                by.entry((fi, hi)).or_default().push(li);
                            }
                            todo = Some((a, by.into_iter().map(|((fi, hi), l)| (fi, hi, Some(l))).collect()));
                        }
                    }
                }
                if ui.small_button("clear").on_hover_text("none picked").clicked() {
                    (d.picked, d.anchor) = (BTreeSet::new(), None);
                }
            });
        }
        if let Some(why) = part_off {
            ui.label(RichText::new(why).size(11.5).color(theme::text_faint()));
        }
        // The find bar: what it finds marked, ↑ ↓ (Enter, Shift+Enter, F3,
        // Shift+F3) from one to the next; opened from a one-line selection.
        let mut find = if mine { d.find.take() } else { None };
        let mut nav: i32 = 0;
        if open_find {
            let one = d.sel_text().filter(|s| !s.is_empty() && !s.contains('\n'));
            let f = find.get_or_insert_with(|| DiffFind { query: d.found_last.clone(), ..Default::default() });
            if let Some(s) = one {
                f.query = s;
            }
            (f.focus, f.seek) = (true, true);
            nav = 2;
        }
        let mut close = false;
        if let Some(f) = find.as_mut() {
            let shift = ui.input(|i| i.modifiers.shift);
            if in_view || in_find {
                // (Shift+F3 first: F3 alone takes it with Shift held too.)
                if ui.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, egui::Key::F3)) {
                    nav = -1;
                } else if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::F3)) {
                    nav = 1;
                }
            }
            let view: &DiffDoc = d;
            ui.horizontal_wrapped(|ui| {
                let q = crate::widgets::field(ui, egui::TextEdit::singleline(&mut f.query).id(q_id).hint_text("find…").desired_width(220.0));
                if std::mem::take(&mut f.focus) {
                    crate::widgets::focus_all(ui, &q, f.query.chars().count());
                }
                if q.changed() {
                    f.seek = true;
                    nav = 2;
                }
                if q.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    nav = if shift { -1 } else { 1 };
                    q.request_focus();
                }
                // Esc takes the focus first (egui, before the frame).
                if (q.has_focus() || q.lost_focus()) && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                    close = true;
                }
                f.refresh(view);
                let n = f.hits().len();
                if n > 0 {
                    ui.label(RichText::new(format!("{}/{n}", f.cur + 1)).size(11.5).color(theme::text_dim()));
                } else if !f.query.is_empty() {
                    ui.label(RichText::new("no match").size(11.5).color(theme::warn()));
                }
                if ui.add_enabled(n > 0, egui::Button::new("↑").small()).on_hover_text("previous (Shift+Enter, Shift+F3)").clicked() {
                    nav = -1;
                }
                if ui.add_enabled(n > 0, egui::Button::new("↓").small()).on_hover_text("next (Enter, F3)").clicked() {
                    nav = 1;
                }
                if crate::icons::button(ui, crate::icons::Icon::Cross, "close (Esc)").clicked() {
                    close = true;
                }
            });
        }
        // Esc in the view with the bar open: the bar closed (the view kept
        // the keyboard: its lock below).
        if in_view && find.is_some() && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
            close = true;
        }
        if close {
            if let Some(f) = find.take() {
                d.found_last = f.query;
            }
        }
        if in_view {
            // The arrows scroll the view (egui moves the keyboard to the
            // next widget on them otherwise, and Space would press it).
            let escape = find.is_some();
            ui.memory_mut(|m| m.set_focus_lock_filter(view_id, egui::EventFilter { vertical_arrows: true, horizontal_arrows: true, escape, ..Default::default() }));
        }
        // Next / Previous change (F7 / Shift+F7: the commands).
        let step = if mine { std::mem::take(&mut d.step) } else { 0 };
        if step != 0 && !d.changes.is_empty() {
            let n = d.changes.len();
            d.cur = if step > 0 { (d.cur + 1) % n } else { (d.cur + n - 1) % n };
            d.jump = d.changes.get(d.cur).copied();
        }
        if let Some(e) = &d.error {
            ui.colored_label(theme::error(), e);
        }
        if d.cut {
            ui.label(RichText::new("git printed more than can be shown: only the first part is here").size(11.5).color(theme::warn()));
        }
        ui.separator();
        if d.files.is_empty() && !d.loading && d.error.is_none() {
            ui.label(RichText::new("no changes").color(theme::text_faint()));
        }
        let row_h = ui.fonts(|f| f.row_height(&font)) + 2.0;
        let cw = crate::widgets::text_width(ui.painter(), "M", font.clone());
        let num_w = cw * 6.0;
        let text_w = (d.longest as f32 + 2.0) * cw;
        let side = prefs.side_by_side;
        // Side by side: each side half the view (a long line cut at its
        // edge, all of it on hover); inline: as wide as the longest line.
        let total_w = if side { ui.available_width().max(2.0 * (num_w + 12.0 * cw) + cw) } else { 2.0 * num_w + 2.0 * cw + text_w };
        // To the match asked for: its row, and inline its place in a long line.
        let mut jump_x: Option<f32> = None;
        if let Some(f) = find.as_mut() {
            let n = f.hits().len();
            if std::mem::take(&mut f.seek) && n > 0 {
                // (The view's scroll, as egui keeps it for the area below.)
                // (id_salt makes an Id of the salt first.)
                let top = egui::scroll_area::State::load(ui.ctx(), ui.make_persistent_id(egui::Id::new(("diff", d.id)))).map_or(0, |s| (s.offset.y / row_h).ceil() as usize);
                // (Row, side, character: the hits' order, side by side too.)
                let from = d.sel.map_or((top, 0, 0), |s| (s.span().0 .0, s.side, s.span().0 .1));
                f.cur = crate::editfind::first_from(f.hits().iter().map(|h| (h.0, h.1, h.2)), from);
                nav = 2;
            }
            if n > 0 && nav != 0 {
                f.cur = match nav {
                    1 => (f.cur + 1) % n,
                    -1 => (f.cur + n - 1) % n,
                    _ => f.cur.min(n - 1),
                };
                let (r, s, a, _) = f.hits()[f.cur];
                d.jump = Some(r);
                if !side {
                    let x = 2.0 * num_w + 2.0 * cw + d.cells(r, s).map_or(0, |c| col_of(&c, a)) as f32 * cw;
                    let room = ui.available_width();
                    jump_x = Some(if x + 8.0 * cw > room { x - room / 2.0 } else { 0.0 });
                }
            }
        }
        let mut area = ScrollArea::both().id_salt(("diff", d.id)).auto_shrink([false, false]);
        if let Some(r) = d.jump.take_if(|_| mine) {
            area = area.vertical_scroll_offset((r as f32 * row_h - 3.0 * row_h).max(0.0));
        }
        if let Some(x) = jump_x {
            area = area.horizontal_scroll_offset(x);
        }
        let (rem, add) = (theme::ansi(1), theme::ansi(2));
        let (rem_bg, add_bg) = (theme::tint(rem, 28), theme::tint(add, 28));
        let (rem_mark, add_mark) = (theme::tint(rem, 95), theme::tint(add, 95));
        let files = &d.files;
        let rows = &d.rows;
        let picked = &d.picked;
        let armed = &d.armed;
        // The hunks' rows in sight: their buttons put on after the rows.
        let mut hunk_rows: Vec<(egui::Rect, usize, usize)> = Vec::new();
        let shift = ui.input(|i| i.modifiers.shift);
        let pick_tip = "click: pick this line (Shift+click: a run) to stage it alone";
        let view: &DiffDoc = d;
        let hits: &[Hit] = find.as_ref().map(|f| f.hits()).unwrap_or(&[]);
        let hit_cur = find.as_ref().map(|f| f.cur);
        let cur_hit = theme::tint(theme::warn(), 170);
        let (mut sel, mut dragging, mut panning, mut menu_at) = (d.sel, d.dragging, d.panning, d.menu_at);
        // A drag selects text, or moves the view as a scroll area's does.
        let sense = if prefs.drag_scrolls { Sense::click() } else { Sense::click_and_drag() };
        // Pressed (the view takes the keyboard); a menu's Copy (None: the
        // selection; else that row's line).
        let mut pressed = false;
        let (mut menu_copy, mut menu_line): (bool, Option<(usize, usize)>) = (false, None);
        // No space between rows: each is row_h high, and a jump lands
        // where it was asked (the default spacing added 3 px a row).
        ui.spacing_mut().item_spacing.y = 0.0;
        let shown = area.show_rows(ui, row_h, rows.len(), |ui, range| {
            let w = ui.available_width().max(total_w);
            let first_row = range.start;
            let ctx = ui.ctx().clone();
            let (x0, top0) = (ui.cursor().left(), ui.cursor().top());
            let half = (w - cw) / 2.0;
            // Where a side's text starts.
            let text_x = |s: usize| if side { x0 + num_w + if s == 1 { half + cw } else { 0.0 } } else { x0 + 2.0 * num_w + 2.0 * cw };
            // A point's row, side (the one given, else the one it is on) and
            // character; above the rows their start, below their end.
            let place = |pos: egui::Pos2, on: Option<usize>| -> (usize, usize, usize) {
                let s = on.unwrap_or(usize::from(side && pos.x >= x0 + half + cw / 2.0));
                let r = first_row as f32 + ((pos.y - top0) / row_h).floor();
                if r < 0.0 {
                    return (0, s, 0);
                }
                if r as usize >= rows.len() {
                    return (rows.len().saturating_sub(1), s, usize::MAX);
                }
                let r = r as usize;
                (r, s, view.cells(r, s).map_or(0, |c| char_near(&ctx, &c, &font, pos.x - text_x(s))))
            };
            // A drag going on: to where the pointer is, the view scrolled
            // when it is past an edge.
            if dragging && mine {
                if let (Some(pos), Some(s)) = (ui.input(|i| i.pointer.interact_pos()), sel.as_mut()) {
                    let (r, _, c) = place(pos, Some(s.side));
                    s.to = (r, c);
                    let clip = ui.clip_rect();
                    if pos.y < clip.top() {
                        ui.scroll_with_delta(vec2(0.0, row_h));
                    } else if pos.y > clip.bottom() {
                        ui.scroll_with_delta(vec2(0.0, -row_h));
                    }
                }
                if ui.input(|i| i.pointer.primary_down()) {
                    ui.ctx().request_repaint();
                } else {
                    dragging = false;
                }
            }
            // Held by the middle button: moved with the pointer.
            if panning && mine {
                if ui.input(|i| i.pointer.middle_down()) {
                    // (At once: an animated scroll lagged behind the hand.)
                    let by = ui.input(|i| i.pointer.delta());
                    ui.scroll_with_delta_animation(by, egui::style::ScrollAnimation::none());
                } else {
                    panning = false;
                }
            }
            // The keys that move a view: a line, a page, to the top or end.
            if in_view {
                let page = (ui.clip_rect().height() - row_h).max(row_h);
                let all = rows.len() as f32 * row_h + page;
                let by = ui.input_mut(|i| {
                    // (⌘↑ ⌘↓ on a Mac to the top and end, as its text views;
                    // Ctrl+↑ ↓ elsewhere a line, as editors.)
                    let (none, cmd) = (egui::Modifiers::NONE, egui::Modifiers::COMMAND);
                    let cmd_v = if cfg!(target_os = "macos") { all } else { row_h };
                    [(egui::Key::ArrowUp, none, vec2(0.0, row_h)), (egui::Key::ArrowUp, cmd, vec2(0.0, cmd_v)), (egui::Key::ArrowDown, none, vec2(0.0, -row_h)), (egui::Key::ArrowDown, cmd, vec2(0.0, -cmd_v))]
                        .into_iter()
                        .chain([(egui::Key::PageUp, vec2(0.0, page)), (egui::Key::PageDown, vec2(0.0, -page)), (egui::Key::Home, vec2(0.0, all)), (egui::Key::End, vec2(0.0, -all)), (egui::Key::ArrowLeft, vec2(4.0 * cw, 0.0)), (egui::Key::ArrowRight, vec2(-4.0 * cw, 0.0))].into_iter().flat_map(|(k, v)| [(k, none, v), (k, cmd, v)]))
                        .filter(|(k, m, _)| i.consume_key(*m, *k))
                        .map(|(_, _, v)| v)
                        .fold(vec2(0.0, 0.0), |a, b| a + b)
                });
                if by != vec2(0.0, 0.0) {
                    ui.scroll_with_delta(by);
                }
            }
            let mut started = false;
            for (at, row) in rows[range].iter().enumerate() {
                let at = first_row + at;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), sense);
                // A drag selects text on its side; a click lets it go (and
                // picks a line as before).
                if resp.drag_started_by(egui::PointerButton::Primary) && mine {
                    started = true;
                }
                if resp.drag_started_by(egui::PointerButton::Middle) && mine {
                    panning = true;
                }
                pressed |= resp.is_pointer_button_down_on() || resp.secondary_clicked();
                if resp.clicked() {
                    sel = None;
                }
                if resp.secondary_clicked() {
                    menu_at = resp.interact_pointer_pos().map(|pos| {
                        let (r, s, _) = place(pos, None);
                        (r, s)
                    });
                }
                if matches!(row, Row::Line(..) | Row::Merged(..) | Row::Pair(..)) {
                    resp.context_menu(|ui| {
                        let some = sel.is_some_and(|s| s.from != s.to);
                        if ui.add_enabled(some, egui::Button::new("Copy").shortcut_text(copy_label.as_str())).clicked() {
                            menu_copy = true;
                            ui.close_menu();
                        }
                        if ui.button("Copy line").on_hover_text("this line's text, as it is in the file").clicked() {
                            menu_line = menu_at;
                            ui.close_menu();
                        }
                    });
                }
                // Matches and the selection on a side of this row, under its text.
                let sel_now = sel;
                let spans = |p: &egui::Painter, s: usize| {
                    let mut want: Vec<(usize, usize, Color32)> = Vec::new();
                    let from = hits.partition_point(|h| h.0 < at);
                    for (k, h) in hits.iter().enumerate().skip(from).take_while(|(_, h)| h.0 == at) {
                        if h.1 == s {
                            want.push((h.2, h.3, if hit_cur == Some(k) { cur_hit } else { theme::search_hit() }));
                        }
                    }
                    if let Some((a, b)) = sel_now.filter(|x| x.side == s).and_then(|x| x.of_row(at)) {
                        want.push((a, b, theme::selection()));
                    }
                    if want.is_empty() {
                        return;
                    }
                    let Some(cells) = view.cells(at, s) else { return };
                    let (tx, g, places) = (text_x(s), laid(&ctx, &cells, &font), shown_places(&cells));
                    let x_of = |i: usize| tx + g.pos_from_ccursor(egui::text::CCursor::new(places[i])).min.x;
                    for (a, b, c) in want {
                        // (On past its end: its line end too.)
                        let end = b == usize::MAX;
                        let (a, b) = (a.min(cells.len()), b.min(cells.len()));
                        let (xa, xb) = (x_of(a), x_of(b) + if end { cw / 2.0 } else { 0.0 });
                        if xb > xa {
                            p.rect_filled(egui::Rect::from_x_y_ranges(xa..=xb, rect.y_range()), 0.0, c);
                        }
                    }
                };
                // A match in a side's line past where it is cut: its colour
                // on the "…" (the current one's first).
                let hidden = |s: usize, text: &str, room: usize| {
                    let from = hits.partition_point(|h| h.0 < at);
                    hits.iter().enumerate().skip(from).take_while(|(_, h)| h.0 == at).filter(|(_, h)| h.1 == s && text.chars().take(h.3).map(col_w).sum::<usize>() + 2 > room).fold(None, |c, (k, _)| if hit_cur == Some(k) { Some(cur_hit) } else { c.or(Some(theme::search_hit())) })
                };
                let p = ui.painter();
                let x0 = rect.left();
                let mid = |x: f32| egui::pos2(x, rect.center().y);
                let num = |x: f32, n: Option<u32>| {
                    if let Some(n) = n {
                        p.text(mid(x + num_w - cw), egui::Align2::RIGHT_CENTER, n.to_string(), font.clone(), theme::text_faint());
                    }
                };
                let text = |x: f32, job: LayoutJob| {
                    let g = p.layout_job(job);
                    p.galley(egui::pos2(x, rect.center().y - g.size().y / 2.0), g, theme::text());
                };
                match *row {
                    Row::File(fi) => {
                        let f = &files[fi];
                        p.rect_filled(rect, 0.0, theme::tint(theme::text_faint(), 40));
                        let (a, r) = f.counts();
                        let name = match (&f.old_path, &f.new_path, f.status) {
                            (Some(o), Some(n), Status::Renamed(_) | Status::Copied(_)) => format!("{o} → {n}"),
                            _ => f.path().to_string(),
                        };
                        let label = format!("{}  {}   +{a} −{r}", status_letter(f.status), weft_core::shown(&name));
                        p.text(mid(x0 + 6.0), egui::Align2::LEFT_CENTER, label, FontId::proportional(13.0), theme::text());
                        if resp.double_clicked() && f.status != Status::Deleted {
                            open = Some((f.path().to_string(), f.hunks.first().map(|h| h.new_start as usize).unwrap_or(1)));
                        }
                        resp.on_hover_text("double-click: open the file");
                    }
                    Row::Note(fi, ni) => {
                        let f = &files[fi];
                        let note = match ni {
                            usize::MAX => "a binary file: not shown".to_string(),
                            n if n == usize::MAX - 1 && f.status == Status::Added => "an empty file".to_string(),
                            n if n == usize::MAX - 1 => "no change in its text".to_string(),
                            n if n == usize::MAX - 2 => "in conflict: both sides' lines (a mark in the first column: this branch's; in the second: the other's)".to_string(),
                            n => f.notes.get(n).cloned().unwrap_or_default(),
                        };
                        p.text(mid(x0 + 6.0 + num_w), egui::Align2::LEFT_CENTER, note, font.clone(), theme::text_faint());
                    }
                    Row::Hunk(fi, hi) => {
                        let h = &files[fi].hunks[hi];
                        let s = format!("@@ -{},{} +{},{} @@ {}", h.old_start, h.old_len, h.new_start, h.new_len, h.section);
                        p.rect_filled(rect, 0.0, theme::tint(theme::ansi(6), 18));
                        p.text(mid(x0 + 6.0), egui::Align2::LEFT_CENTER, s, font.clone(), theme::ansi(6));
                        if !acts.is_empty() && gitdiff::partial_ok(&files[fi]) {
                            hunk_rows.push((rect, fi, hi));
                        }
                    }
                    Row::Line(fi, hi, li) => {
                        let l = &files[fi].hunks[hi].lines[li];
                        let (bg, mark, sign) = match l.kind {
                            Kind::Removed => (rem_bg, rem_mark, "-"),
                            Kind::Added => (add_bg, add_mark, "+"),
                            Kind::Same => (Color32::TRANSPARENT, Color32::TRANSPARENT, " "),
                        };
                        p.rect_filled(rect, 0.0, bg);
                        if picked.contains(&(fi, hi, li)) {
                            p.rect_filled(rect, 0.0, theme::tint(theme::accent(), 40));
                            p.rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, row_h)), 0.0, theme::accent());
                        }
                        num(x0, l.old_no);
                        num(x0 + num_w, l.new_no);
                        p.text(mid(x0 + 2.0 * num_w), egui::Align2::LEFT_CENTER, sign, font.clone(), theme::text_dim());
                        spans(p, 0);
                        text(x0 + 2.0 * num_w + 2.0 * cw, line_job(&l.text, &l.marks, &font, theme::text(), mark));
                        if l.no_newline {
                            p.text(mid(x0 + 2.0 * num_w + 2.0 * cw + (shown_len(&l.text) as f32 + 1.0) * cw), egui::Align2::LEFT_CENTER, "(no line end)", FontId::proportional(11.0), theme::text_faint());
                        }
                        if resp.double_clicked() && files[fi].status != Status::Deleted {
                            open = Some((files[fi].path().to_string(), new_line_at(&files[fi].hunks[hi], li) as usize));
                        }
                        if !acts.is_empty() && l.kind != Kind::Same && gitdiff::partial_ok(&files[fi]) {
                            if resp.clicked() {
                                clicks.push((at, vec![(fi, hi, li)], shift));
                            }
                            resp.on_hover_text(pick_tip);
                        }
                    }
                    Row::Merged(fi, hi, li) => {
                        let h = &files[fi].hunks[hi];
                        let l = &h.lines[li];
                        let old = l.pair.map(|r| h.lines[r].text.as_str()).unwrap_or("");
                        p.rect_filled(rect, 0.0, theme::tint(theme::text_faint(), 16));
                        if picked.contains(&(fi, hi, li)) {
                            p.rect_filled(rect, 0.0, theme::tint(theme::accent(), 40));
                            p.rect_filled(egui::Rect::from_min_size(rect.min, vec2(3.0, row_h)), 0.0, theme::accent());
                        }
                        num(x0, l.pair.and_then(|r| h.lines[r].old_no));
                        num(x0 + num_w, l.new_no);
                        p.text(mid(x0 + 2.0 * num_w), egui::Align2::LEFT_CENTER, "~", font.clone(), theme::text_dim());
                        let mut job = LayoutJob::default();
                        let _ = old;
                        for (k, s) in &l.merged {
                            let (k, s) = (*k, shown_text(s));
                            let fmt = match k {
                                Kind::Same => TextFormat { font_id: font.clone(), color: theme::text(), ..Default::default() },
                                // (Its letters readable: the text's colour, struck out in red.)
                                Kind::Removed => TextFormat { font_id: font.clone(), color: theme::text_dim(), background: theme::tint(rem, 50), strikethrough: Stroke::new(1.5_f32, rem), ..Default::default() },
                                Kind::Added => TextFormat { font_id: font.clone(), color: theme::text(), background: add_mark, ..Default::default() },
                            };
                            job.append(&s, 0.0, fmt);
                        }
                        spans(p, 0);
                        text(x0 + 2.0 * num_w + 2.0 * cw, job);
                        let ends = (l.pair.map(|r| h.lines[r].no_newline).unwrap_or(false), l.no_newline);
                        if ends.0 != ends.1 {
                            let say = if ends.1 { "(no line end now)" } else { "(a line end added)" };
                            p.text(mid(x0 + 2.0 * num_w + 2.0 * cw + (shown_len(&l.text) as f32 + 1.0) * cw), egui::Align2::LEFT_CENTER, say, FontId::proportional(11.0), theme::warn());
                        }
                        if resp.double_clicked() {
                            open = Some((files[fi].path().to_string(), l.new_no.unwrap_or(1) as usize));
                        }
                        // Both lines it is (the removed one and the added).
                        if !acts.is_empty() && gitdiff::partial_ok(&files[fi]) {
                            if resp.clicked() {
                                clicks.push((at, std::iter::once(li).chain(l.pair).map(|i| (fi, hi, i)).collect(), shift));
                            }
                            resp.on_hover_text(pick_tip);
                        }
                    }
                    Row::Pair(fi, hi, left, right) => {
                        let h = &files[fi].hunks[hi];
                        let half = (w - cw) / 2.0;
                        let room = ((half - num_w) / cw).floor().max(1.0) as usize;
                        let mut cut = false;
                        for (side_x, at, old) in [(x0, left, true), (x0 + half + cw, right, false)] {
                            let cell = egui::Rect::from_min_size(egui::pos2(side_x, rect.top()), vec2(half, row_h));
                            match at.map(|i| &h.lines[i]) {
                                Some(l) => {
                                    let (bg, mark) = match l.kind {
                                        Kind::Removed => (rem_bg, rem_mark),
                                        Kind::Added => (add_bg, add_mark),
                                        Kind::Same => (Color32::TRANSPARENT, Color32::TRANSPARENT),
                                    };
                                    p.rect_filled(cell, 0.0, bg);
                                    if at.is_some_and(|i| picked.contains(&(fi, hi, i))) {
                                        p.rect_filled(cell, 0.0, theme::tint(theme::accent(), 40));
                                        p.rect_filled(egui::Rect::from_min_size(cell.min, vec2(3.0, row_h)), 0.0, theme::accent());
                                    }
                                    num(side_x, if old { l.old_no } else { l.new_no });
                                    let clip = p.with_clip_rect(cell.intersect(p.clip_rect()));
                                    spans(&clip, usize::from(!old));
                                    let g = clip.layout_job(line_job(&l.text, &l.marks, &font, theme::text(), mark));
                                    clip.galley(egui::pos2(side_x + num_w, rect.center().y - g.size().y / 2.0), g, theme::text());
                                    if l.no_newline {
                                        clip.text(egui::pos2(side_x + num_w + (shown_len(&l.text) as f32 + 1.0) * cw, rect.center().y), egui::Align2::LEFT_CENTER, "(no line end)", FontId::proportional(11.0), theme::text_faint());
                                    }
                                    // Longer than its side: said at the edge.
                                    if shown_len(&l.text) > room {
                                        cut = true;
                                        let edge = egui::Rect::from_min_size(egui::pos2(cell.right() - cw * 1.5, rect.top()), vec2(cw * 1.5, row_h));
                                        p.rect_filled(edge, 0.0, theme::bg_term());
                                        if let Some(c) = hidden(usize::from(!old), &l.text, room) {
                                            p.rect_filled(edge, 0.0, c);
                                        }
                                        p.text(edge.center(), egui::Align2::CENTER_CENTER, "…", font.clone(), theme::text_dim());
                                    }
                                }
                                None => {
                                    p.rect_filled(cell, 0.0, theme::tint(theme::text_faint(), 14));
                                }
                            }
                        }
                        p.vline(x0 + half + cw / 2.0, rect.y_range(), Stroke::new(1.0_f32, theme::border()));
                        if resp.double_clicked() && files[fi].status != Status::Deleted {
                            let n = match right {
                                Some(i) => new_line_at(h, i),
                                None => left.map(|i| new_line_at(h, i)).unwrap_or(h.new_start),
                            };
                            open = Some((files[fi].path().to_string(), n as usize));
                        }
                        // Its changed lines (one each side, or one).
                        let changed: Vec<(usize, usize, usize)> = [left, right].into_iter().flatten().filter(|&i| h.lines[i].kind != Kind::Same).map(|i| (fi, hi, i)).collect();
                        if !acts.is_empty() && !changed.is_empty() && gitdiff::partial_ok(&files[fi]) && resp.clicked() {
                            clicks.push((at, changed, shift));
                        }
                        // A line cut at its side's edge: both, whole, on hover.
                        if cut {
                            let whole = |i: Option<usize>| i.map(|i| h.lines[i].text.replace('\t', "    ")).unwrap_or_default();
                            resp.on_hover_text(format!("old: {}\nnew: {}", whole(left), whole(right)));
                        }
                    }
                }
            }
            // Each hunk's own buttons, at the right of the view.
            for (rect, fi, hi) in hunk_rows.drain(..) {
                let n = picked.range((fi, hi, 0)..=(fi, hi, usize::MAX)).count();
                let mut x = ui.clip_rect().right() - 4.0;
                for &a in acts.iter().rev() {
                    let what = format!("discard {fi} {hi}");
                    let more = if a == PartAct::Discard { "\u{2026}" } else { "" };
                    let label = match n {
                        _ if a == PartAct::Discard && armed.as_ref().is_some_and(|(w, _)| *w == what) => "Discard: press again".to_string(),
                        0 => format!("{} hunk{more}", a.word()),
                        n => format!("{} {n} line{}{more}", a.word(), if n == 1 { "" } else { "s" }),
                    };
                    let w = crate::widgets::text_width(ui.painter(), &label, FontId::proportional(11.5)) + 14.0;
                    x -= w;
                    let r = egui::Rect::from_min_size(egui::pos2(x, rect.top() + 1.0), vec2(w, row_h - 2.0));
                    x -= 4.0;
                    let b = egui::Button::new(RichText::new(&label).size(11.5).color(if a == PartAct::Discard { theme::error() } else { theme::text() })).small();
                    let tip = match (a, n) {
                        (PartAct::Discard, 0) => "this hunk's changes in the file are lost (a second press)".to_string(),
                        (PartAct::Discard, _) => "the lines picked in this hunk: their changes in the file are lost (a second press)".to_string(),
                        (_, 0) => format!("{} this hunk (pick lines in it to {} only those)", a.word().to_lowercase(), a.word().to_lowercase()),
                        (_, _) => format!("{} the lines picked in this hunk", a.word().to_lowercase()),
                    };
                    let resp = ui.add_enabled_ui(busy.is_none(), |ui| ui.put(r, b)).inner.on_hover_text(tip);
                    if resp.clicked() {
                        hunk_click = Some((a, fi, hi, n > 0, what));
                    }
                }
            }
            // A drag begun: from where the button went down.
            if started {
                if let Some(o) = ui.input(|i| i.pointer.press_origin()) {
                    let (r, s, c) = place(o, None);
                    sel = Some(Sel { side: s, from: (r, c), to: (r, c) });
                    dragging = true;
                }
            }
        });
        // The view takes the keyboard when pressed (Ctrl+C, Ctrl+F there).
        // (Again after a menu item: its press took the keyboard away.)
        if mine {
            ui.interact(shown.inner_rect, view_id, Sense::focusable_noninteractive());
            if pressed || menu_copy || menu_line.is_some() {
                ui.memory_mut(|m| m.request_focus(view_id));
            }
            (d.sel, d.dragging, d.panning, d.menu_at, d.find) = (sel, dragging, panning, menu_at, find);
        }
        if menu_copy {
            copy = d.sel_text();
        } else if let Some((r, s)) = menu_line {
            copy = d.line_text(r, s);
        }
        if let Some(t) = copy.filter(|t| !t.is_empty()) {
            ui.ctx().copy_text(t);
        }
        let picked_now: Vec<(usize, usize, usize)> = d.picked.iter().copied().collect();
        // A line clicked: picked (again: let go); with Shift, the run from
        // the one clicked before (in its hunk): the rows between, all their
        // lines (a row as shown is both its lines, or none).
        for (at, lines, shift) in clicks {
            let Some(&first) = lines.first() else { continue };
            match d.anchor.filter(|&a| shift && d.row_lines(a).first().is_some_and(|l| (l.0, l.1) == (first.0, first.1))) {
                Some(a) => {
                    for r in a.min(at)..=a.max(at) {
                        for l in d.row_lines(r) {
                            if (l.0, l.1) == (first.0, first.1) {
                                d.picked.insert(l);
                            }
                        }
                    }
                }
                None => {
                    if lines.iter().all(|l| d.picked.contains(l)) {
                        for l in &lines {
                            d.picked.remove(l);
                        }
                    } else {
                        d.picked.extend(lines.iter().copied());
                    }
                    d.anchor = Some(at);
                }
            }
        }
        if let Some((a, fi, hi, some, what)) = hunk_click {
            if a == PartAct::Discard && d.armed.as_ref().is_none_or(|(w, _)| *w != what) {
                d.armed = Some((what, Instant::now()));
            } else {
                d.armed = None;
                let lines = some.then(|| picked_now.iter().filter(|p| (p.0, p.1) == (fi, hi)).map(|p| p.2).collect());
                todo = Some((a, vec![(fi, hi, lines)]));
            }
        }
        // The patch of what was asked, for git apply.
        let mut apply: Option<(String, Vec<String>, String)> = None;
        let mut no_patch: Option<String> = None;
        if let Some((a, picks)) = todo {
            let mut patch = String::new();
            let mut n_lines = 0;
            let mut refused = false;
            for fi in picks.iter().map(|p| p.0).collect::<BTreeSet<_>>() {
                let of: Vec<(usize, Option<&[usize]>)> = picks.iter().filter(|p| p.0 == fi).map(|p| (p.1, p.2.as_deref())).collect();
                n_lines += of.iter().map(|(_, l)| l.map_or(0, |l| l.len())).sum::<usize>();
                match d.files.get(fi).and_then(|f| gitdiff::patch(f, &of, a != PartAct::Stage)) {
                    Some(p) => patch.push_str(&p),
                    None => refused = true,
                }
            }
            if refused {
                // (The file's last line, with no line end, kept as it is
                // with a line after it: git would join the two.)
                patch.clear();
                no_patch = Some(format!("{}: pick the change of the file's last line too (it has no line end), or the whole hunk", a.word()));
            }
            if !patch.is_empty() {
                let what = if n_lines > 0 { format!("{} {n_lines} line{}", a.word().to_lowercase(), if n_lines == 1 { "" } else { "s" }) } else { format!("{} hunk", a.word().to_lowercase()) };
                apply = Some((what, a.args(), patch));
                (d.picked, d.anchor, d.stale, d.stale_at) = (BTreeSet::new(), None, true, None);
            }
        }
        let top = d.top.clone();
        if prefs != before {
            let ask = prefs.whole_file != before.whole_file || prefs.ignore_space != before.ignore_space;
            self.model.settings.diff = prefs;
            self.save_settings();
            if ask {
                reload = true;
            }
        }
        if reload {
            self.ask_diff(idx);
        }
        if let Some((path, line)) = open {
            self.open_file(&host, &format!("{}/{}", top.trim_end_matches('/'), path), line);
        }
        if let Some((what, args, patch)) = apply {
            self.git_command_input(&host, &top, &what, args, patch);
        }
        if let Some(why) = no_patch {
            self.toast(why, crate::app::ToastKind::Info);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// git's arguments for each kind of diff: names written out, the lines
    /// around asked for, spaces ignored when asked, paths after "--".
    #[test]
    fn each_diff_asks_git_for_its_own() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(DiffSpec::Work(s(&["a.rs"])).args(3, false), s(&["-c", "core.quotePath=false", "-c", "diff.suppressBlankEmpty=false", "diff", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-U3", "-M", "--", "a.rs"]));
        assert_eq!(DiffSpec::Staged(s(&["new.rs", "old.rs"])).args(3, true), s(&["-c", "core.quotePath=false", "-c", "diff.suppressBlankEmpty=false", "diff", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-U3", "-M", "-w", "--cached", "--", "new.rs", "old.rs"]));
        assert_eq!(DiffSpec::Untracked("n.txt".into()).args(5, false)[4..], s(&["diff", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-U5", "--no-index", "--", "/dev/null", "n.txt"]));
        assert_eq!(DiffSpec::Commit { rev: "abc1234".into(), paths: Vec::new() }.args(3, false)[4..], s(&["show", "--format=", "-m", "--first-parent", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-U3", "-M", "abc1234"]));
        assert_eq!(DiffSpec::Between { from: "main".into(), to: "dev".into(), paths: Vec::new() }.args(3, false)[4..], s(&["diff", "--no-color", "--no-ext-diff", "--src-prefix=a/", "--dst-prefix=b/", "-U3", "-M", "main", "dev"]));
        assert_eq!(DiffSpec::Staged(s(&["src/lib.rs"])).label(), "Δ lib.rs (staged)");
    }

    /// The rows for each way of showing it: inline every line; a changed
    /// line as one (the removed one folded into the added); side by side.
    #[test]
    fn rows_for_each_way() {
        let text = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,3 +1,3 @@\n a\n-f(a, b, c)\n+f(a, dd)\n z\n";
        let mut d = DiffDoc { id: 0, asking: 0, asked_with: (false, false), keep: true, out_hash: 0, top: String::new(), spec: DiffSpec::Work(Vec::new()), files: gitdiff::parse(text), cut: false, loading: false, error: None, asked: Instant::now(), seen: String::new(), rows: Vec::new(), rows_for: None, changes: Vec::new(), cur: 0, longest: 0, jump: None, step: 0, picked: BTreeSet::new(), anchor: None, armed: None, stale: false, stale_at: None, blame: Default::default(), find: None, found_last: String::new(), sel: None, dragging: false, panning: false, menu_at: None };
        d.build(DiffPrefs::default());
        assert_eq!(d.rows, [Row::File(0), Row::Hunk(0, 0), Row::Line(0, 0, 0), Row::Line(0, 0, 1), Row::Line(0, 0, 2), Row::Line(0, 0, 3)]);
        assert_eq!(d.changes, [3], "one run of changes");
        d.build(DiffPrefs { one_line: true, ..Default::default() });
        assert_eq!(d.rows[2..], [Row::Line(0, 0, 0), Row::Merged(0, 0, 2), Row::Line(0, 0, 3)]);
        d.build(DiffPrefs { side_by_side: true, ..Default::default() });
        assert_eq!(d.rows[2..], [Row::Pair(0, 0, Some(0), Some(0)), Row::Pair(0, 0, Some(1), Some(2)), Row::Pair(0, 0, Some(3), Some(3))]);
        assert_eq!(d.counts(), (1, 1));
        // What a row picks (a Shift+click run is its rows' lines, whole):
        // a pair both its lines, a line kept as it is none.
        assert_eq!(d.row_lines(3), [(0, 0, 1), (0, 0, 2)]);
        assert!(d.row_lines(2).is_empty() && d.row_lines(0).is_empty());
        d.build(DiffPrefs { one_line: true, ..Default::default() });
        assert_eq!(d.row_lines(3), [(0, 0, 2), (0, 0, 1)], "the added line and the removed it took the place of");
    }

    /// A changed line as one stays where its removed line was: a call over
    /// three lines made one shows the one, then the two gone (not the two
    /// first, as if the call had ended at "f("); a run with no pair, its
    /// removed then its added; the lines after it after it.
    #[test]
    fn a_changed_line_as_one_stays_in_its_place() {
        let text = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,6 +1,4 @@\n a\n-q = f(\n-  b ? c : d,\n-  false);\n+q = f(c, false);\n z\n-old one\n+brand new\n";
        let mut d = DiffDoc { id: 0, asking: 0, asked_with: (false, false), keep: true, out_hash: 0, top: String::new(), spec: DiffSpec::Work(Vec::new()), files: gitdiff::parse(text), cut: false, loading: false, error: None, asked: Instant::now(), seen: String::new(), rows: Vec::new(), rows_for: None, changes: Vec::new(), cur: 0, longest: 0, jump: None, step: 0, picked: BTreeSet::new(), anchor: None, armed: None, stale: false, stale_at: None, blame: Default::default(), find: None, found_last: String::new(), sel: None, dragging: false, panning: false, menu_at: None };
        let h = &d.files[0].hunks[0];
        assert_eq!(h.lines[1].pair, Some(4), "q = f( and its line made one");
        assert_eq!((h.lines[6].pair, h.lines[7].pair), (None, None), "not alike: no pair");
        d.build(DiffPrefs { one_line: true, ..Default::default() });
        assert_eq!(d.rows[2..], [Row::Line(0, 0, 0), Row::Merged(0, 0, 4), Row::Line(0, 0, 2), Row::Line(0, 0, 3), Row::Line(0, 0, 5), Row::Line(0, 0, 6), Row::Line(0, 0, 7)]);
        assert_eq!(d.changes, [3, 7], "two runs of changes");
        d.build(DiffPrefs::default());
        assert_eq!(d.rows[2..], (0..8).map(|li| Row::Line(0, 0, li)).collect::<Vec<_>>()[..], "inline: as git has them");
    }

    /// A selection copies its lines' text (a changed line as one without
    /// what went; dragged up the same as down; the file's and hunk's rows
    /// left out), and find finds in each side, case not minded.
    #[test]
    fn selection_copies_text_and_find_finds_each_side() {
        let text = "diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1,3 +1,3 @@\n a\n-f(a, b, c)\n+f(a, dd)\n z\n";
        let mut d = DiffDoc { id: 0, asking: 0, asked_with: (false, false), keep: true, out_hash: 0, top: String::new(), spec: DiffSpec::Work(Vec::new()), files: gitdiff::parse(text), cut: false, loading: false, error: None, asked: Instant::now(), seen: String::new(), rows: Vec::new(), rows_for: None, changes: Vec::new(), cur: 0, longest: 0, jump: None, step: 0, picked: BTreeSet::new(), anchor: None, armed: None, stale: false, stale_at: None, blame: Default::default(), find: None, found_last: String::new(), sel: None, dragging: false, panning: false, menu_at: None };
        d.build(DiffPrefs { one_line: true, ..Default::default() });
        d.sel = Some(Sel { side: 0, from: (4, 1), to: (1, 0) });
        assert_eq!(d.sel_text().as_deref(), Some("a\nf(a, dd)\nz"));
        d.sel = Some(Sel { side: 0, from: (3, 2), to: (3, 2) });
        assert_eq!(d.sel_text(), None, "nothing dragged over");
        assert_eq!(d.line_text(3, 0).as_deref(), Some("f(a, dd)"));
        assert_eq!(d.find_hits("Z"), [(4, 0, 0, 1)]);
        d.build(DiffPrefs { side_by_side: true, ..Default::default() });
        assert_eq!(d.sel, None, "rows built again: let go");
        assert_eq!(d.find_hits("F(A"), [(3, 0, 0, 3), (3, 1, 0, 3)]);
        d.sel = Some(Sel { side: 1, from: (3, 0), to: (4, usize::MAX) });
        assert_eq!(d.sel_text().as_deref(), Some("f(a, dd)\nz"));
    }
}
