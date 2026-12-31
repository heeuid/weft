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

mod rows;
mod view;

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

    #[cfg(test)]
    pub fn set_loading(&mut self, on: bool) {
        self.loading = on;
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
        self.show_region(crate::app::Region::Editor);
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
        self.show_tab_in_editor(key);
    }

    /// Next / Previous change: in the diff the focused editor panel shows
    /// (another panel's, behind a window or not shown, stays).
    pub fn step_change(&mut self, by: i32) {
        if !self.win.editor.visible {
            return;
        }
        let Some((host, path)) = self.editor_file_of(self.win.editor_focus) else { return };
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
