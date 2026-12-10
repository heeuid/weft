//! How weft matches what is typed, everywhere: Files' filter, the palette,
//! History, the editor's Find bar, the Search tab and the serial log. One
//! mode means one thing wherever it is used, each by a library made for it:
//!
//! * text: the text as typed, anywhere (any case unless asked);
//! * fuzzy: fzf's matching and scoring (the nucleo matcher, as the Helix
//!   editor uses it): each word of the query, its characters in order
//!   anywhere, any case; runs, word and path-part starts score higher;
//! * glob: ripgrep's (globset): `*.rs`, `src/**/test_*`, `{a,b}.md`,
//!   `[ab]?` — the whole name (a path's, without a `/` in the pattern);
//!   in a line, found anywhere in it (`TODO*fix`), as text is; text with
//!   no wildcard is found anywhere;
//! * regex: the regex crate, smart case (any case unless the query has a
//!   capital letter, or as asked).
//!
//! Text in lines (the editor, the Search tab, a log) is matched line by
//! line with the same matcher. A search on a remote host asks its `grep -E`
//! for the lines that could match (`Matcher::grep`), and the matcher here
//! decides (`exact_on_grep`): the host's grep only narrows them down.

use nucleo_matcher::pattern::{AtomKind, CaseMatching, Normalization, Pattern};
use nucleo_matcher::Utf32Str;
use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;

thread_local! {
    /// nucleo's matcher keeps its working memory between calls: one per
    /// thread, made once.
    static NUCLEO: RefCell<nucleo_matcher::Matcher> = RefCell::new(nucleo_matcher::Matcher::new(nucleo_matcher::Config::DEFAULT));
}

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MatchMode {
    #[default]
    Text,
    Fuzzy,
    Glob,
    Regex,
}

impl MatchMode {
    pub const ALL: [MatchMode; 4] = [MatchMode::Text, MatchMode::Fuzzy, MatchMode::Glob, MatchMode::Regex];

    pub fn label(self) -> &'static str {
        match self {
            MatchMode::Text => "text",
            MatchMode::Fuzzy => "fuzzy",
            MatchMode::Glob => "glob",
            MatchMode::Regex => "regex",
        }
    }

    /// Short: it is the hint in a narrow field too.
    pub fn hint(self) -> &'static str {
        match self {
            MatchMode::Text => "text: as typed, anywhere",
            MatchMode::Fuzzy => "fuzzy: letters in order, e.g. srcmain",
            MatchMode::Glob => "glob: *.rs, *TODO*, {a,b}",
            MatchMode::Regex => "regex: ^src/.*\\.rs$",
        }
    }

    /// The hint in a field that looks for text in lines (the Search tab):
    /// examples of a line's text, not of a path.
    pub fn line_hint(self) -> &'static str {
        match self {
            MatchMode::Text => "text: as typed, e.g. fn main",
            MatchMode::Fuzzy => "fuzzy: letters in order, e.g. fnmain",
            MatchMode::Glob => "glob: TODO*fix, err?r",
            MatchMode::Regex => r"regex: fn \w+\(",
        }
    }

    /// Said on hover: what the mode does, in full.
    pub fn about(self) -> &'static str {
        match self {
            MatchMode::Text => "the text as typed, found anywhere",
            MatchMode::Fuzzy => "fzf's matching: the letters in order (gst finds git status), words typed apart each anywhere, the best first",
            MatchMode::Glob => "ripgrep's glob: * ? [ab] {a,b}; a file's whole name (*.rs), anywhere in a line (TODO*fix); text with no wildcard is found anywhere",
            MatchMode::Regex => "a regular expression, any case unless it has a capital letter (or Aa); $1 in a replacement",
        }
    }

    /// Aa off: any case.
    pub fn ignores_case(self, case: bool) -> bool {
        !case
    }

    /// The characters that make a pattern in the mode, not text: glob's
    /// (its ( ) + are text, as globset has them), regex's; text and fuzzy
    /// have none.
    pub fn pattern_chars(self) -> &'static str {
        match self {
            MatchMode::Glob => "*?[]{}",
            MatchMode::Regex => ".*?[]{}()|^$+",
            MatchMode::Text | MatchMode::Fuzzy => "",
        }
    }

    /// Whether a `\` escapes the character after it, as in glob and regex
    /// (text and fuzzy have no escape).
    pub fn escapes(self) -> bool {
        matches!(self, MatchMode::Glob | MatchMode::Regex)
    }

    /// `s` written so the mode reads it as the text it is (`q \(y\)` in
    /// regex, `\[1\]` in glob).
    pub fn literal(self, s: &str) -> String {
        if !self.escapes() {
            return s.to_string();
        }
        s.chars().fold(String::new(), |mut out, c| {
            if c == '\\' || self.pattern_chars().contains(c) {
                out.push('\\');
            }
            out.push(c);
            out
        })
    }
}

/// What a query is matched against.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// A relative path (Files): a glob's * stays in one folder, and a
    /// glob or text without a `/` is matched against the name.
    Path,
    /// A whole line: a command, a palette label, a line of text.
    Line,
}

enum Kind {
    /// Text, and glob text with no wildcard: found anywhere.
    Contains(Regex),
    Regex(Regex),
    Glob(globset::GlobMatcher),
    Fuzzy(Pattern),
}

pub struct Matcher {
    kind: Kind,
    target: Target,
    /// A path's whole, not only its name.
    full_path: bool,
    mode: MatchMode,
    query: String,
    /// Some(true): case as typed; Some(false): any case; None: the mode's
    /// own (regex smart, the rest any case).
    case: Option<bool>,
}

impl Matcher {
    /// For a path (Files), each mode's own case.
    pub fn new(mode: MatchMode, query: &str) -> Result<Matcher, String> {
        Self::build(mode, query, Target::Path, None)
    }

    /// For a whole line (History's commands, the palette's labels), each
    /// mode's own case.
    pub fn for_lines(mode: MatchMode, query: &str) -> Result<Matcher, String> {
        Self::build(mode, query, Target::Line, None)
    }

    pub fn build(mode: MatchMode, query: &str, target: Target, case: Option<bool>) -> Result<Matcher, String> {
        let any_case = case.map(|c| !c);
        // (crlf: . never takes a line's \r, nor $ comes after it: an
        // editor's text keeps them. Not where a \r is asked for: \r$ finds
        // the CRLF lines, and crlf puts no $ between \r and \n.)
        let regex = |pat: &str, icase: bool| RegexBuilder::new(pat).case_insensitive(icase).multi_line(true).crlf(!asks_cr(pat)).build().map_err(|e| e.to_string().lines().last().unwrap_or("bad regex").trim().to_string());
        let path_whole = |q: &str| target == Target::Line || q.contains('/');
        let (kind, full_path) = match mode {
            MatchMode::Text => (Kind::Contains(regex(&regex::escape(query), any_case.unwrap_or(true))?), path_whole(query)),
            MatchMode::Regex => (Kind::Regex(regex(query, any_case.unwrap_or(!query.chars().any(char::is_uppercase)))?), true),
            MatchMode::Fuzzy => {
                let c = if any_case == Some(false) { CaseMatching::Respect } else { CaseMatching::Ignore };
                (Kind::Fuzzy(Pattern::new(query, c, Normalization::Smart, AtomKind::Fuzzy)), true)
            }
            MatchMode::Glob => {
                // (Spaces are a glob's characters, as globset's and rg's.)
                let q = query;
                if q.is_empty() {
                    return Err("type a pattern".into());
                }
                let icase = any_case.unwrap_or(true);
                if q.contains(['*', '?', '[', '{']) && target == Target::Line {
                    // In a line: anywhere in it, as text (a glob's whole
                    // line asked for * at both ends to find a word).
                    (Kind::Regex(regex(&line_glob(q)?, icase)?), true)
                } else if q.contains(['*', '?', '[', '{']) {
                    let g = globset::GlobBuilder::new(q).case_insensitive(icase).literal_separator(target == Target::Path).backslash_escape(true).empty_alternates(true).build().map_err(|e| e.to_string())?;
                    (Kind::Glob(g.compile_matcher()), path_whole(q))
                } else {
                    (Kind::Contains(regex(&regex::escape(q), icase)?), path_whole(q))
                }
            }
        };
        Ok(Matcher { kind, target, full_path, mode, query: query.to_string(), case })
    }

    /// Score and the matched char positions in `s` (a path or a line), or
    /// None.
    pub fn matches(&self, s: &str) -> Option<(i64, Vec<usize>)> {
        let name_at = if self.full_path { 0 } else { s.rfind('/').map(|i| i + 1).unwrap_or(0) };
        let target = &s[name_at..];
        let skip = s[..name_at].chars().count();
        match &self.kind {
            Kind::Fuzzy(p) => fuzzy(p, s),
            Kind::Contains(re) | Kind::Regex(re) => {
                // (Any match, as grep's and the Search tab's: ^$ is an empty
                // line; only marks leave empty ones out.)
                let m = re.find(target)?;
                let from = skip + target[..m.start()].chars().count();
                Some((0, (from..from + target[m.start()..m.end()].chars().count()).collect()))
            }
            // The whole name (or path, or line) matched: all of it marked.
            Kind::Glob(g) => g.is_match(target).then(|| (0, (skip..skip + target.chars().count()).collect())),
        }
    }

    /// Ranked best first (fuzzy), else in the list's order.
    pub fn ranked(&self) -> bool {
        matches!(self.kind, Kind::Fuzzy(_))
    }

    /// Byte ranges matched in one line (empty matches left out): text,
    /// regex and glob each place, fuzzy from its first character matched
    /// to its last.
    pub fn find_in(&self, line: &str) -> Vec<(usize, usize)> {
        match &self.kind {
            Kind::Contains(re) | Kind::Regex(re) => re.find_iter(line).map(|m| (m.start(), m.end())).filter(|m| m.0 < m.1).collect(),
            Kind::Glob(g) => if !line.is_empty() && g.is_match(line) { vec![(0, line.len())] } else { Vec::new() },
            Kind::Fuzzy(p) => {
                let Some((_, at)) = fuzzy(p, line) else { return Vec::new() };
                let (Some(&first), Some(&last)) = (at.first(), at.last()) else { return Vec::new() };
                let byte = |c: usize| line.char_indices().nth(c).map(|(b, _)| b).unwrap_or(line.len());
                let end = byte(last) + line[byte(last)..].chars().next().map(char::len_utf8).unwrap_or(0);
                vec![(byte(first), end)]
            }
        }
    }

    /// Byte ranges matched in a text of many lines: text and regex over it
    /// all (^ and $ at each line), glob and fuzzy line by line.
    pub fn find_all(&self, text: &str) -> Vec<(usize, usize)> {
        match &self.kind {
            Kind::Contains(re) | Kind::Regex(re) => re.find_iter(text).map(|m| (m.start(), m.end())).filter(|m| m.0 < m.1).collect(),
            _ => {
                let mut out = Vec::new();
                let mut at = 0;
                for line in text.split('\n') {
                    let body = line.strip_suffix('\r').unwrap_or(line);
                    out.extend(self.find_in(body).into_iter().map(|(a, b)| (at + a, at + b)));
                    at += line.len() + 1;
                }
                out
            }
        }
    }

    /// The regex of text and regex modes (what a replacement works on).
    pub fn regex(&self) -> Option<&Regex> {
        match (&self.kind, self.mode) {
            (Kind::Contains(re), MatchMode::Text) | (Kind::Regex(re), MatchMode::Regex) => Some(re),
            _ => None,
        }
    }

    /// What a host's grep is asked for: (pattern, as an extended regex,
    /// any case). For text and regex, the lines that match; for glob and
    /// fuzzy, lines that may (each piece of text a glob must have, a
    /// word's letters in order), matched again here (`exact_on_grep`).
    pub fn grep(&self) -> (String, bool, bool) {
        let icase = self.case.map(|c| !c);
        match (&self.kind, self.mode) {
            (_, MatchMode::Text) => (self.query.clone(), false, icase.unwrap_or(true)),
            (_, MatchMode::Regex) => (self.query.clone(), true, icase.unwrap_or(!self.query.chars().any(char::is_uppercase))),
            (Kind::Contains(_), _) => (ere_escape(&self.query), true, icase.unwrap_or(true)),
            (Kind::Fuzzy(_), _) => {
                let word = fuzzy_words(&self.query).into_iter().max_by_key(|w| w.chars().count()).unwrap_or_default();
                (word.chars().map(fuzzy_class).collect::<Vec<_>>().join(".*"), true, true)
            }
            _ => (glob_pieces(&self.query).iter().map(|p| ere_escape(p)).collect::<Vec<_>>().join(".*"), true, true),
        }
    }

    /// A host's grep only narrowed the lines down: each is matched here.
    pub fn exact_on_grep(&self) -> bool {
        matches!(self.kind, Kind::Glob(_) | Kind::Fuzzy(_)) || (self.mode == MatchMode::Glob && matches!(self.kind, Kind::Regex(_)))
    }

    pub fn target(&self) -> Target {
        self.target
    }

    /// Whether a line's \r is asked for (regex `\r$`, the CRLF lines): its
    /// line ends then as a file has them, \r and all (as rg without
    /// --crlf), not as Windows' line ends taken whole.
    pub fn asks_cr(&self) -> bool {
        self.mode == MatchMode::Regex && asks_cr(&self.query)
    }
}

/// Nothing to look for: nothing typed, or a fuzzy query of spaces alone
/// (they part its words: it has none).
pub fn blank(mode: MatchMode, q: &str) -> bool {
    q.is_empty() || (mode == MatchMode::Fuzzy && q.trim().is_empty())
}

/// Does a regex ask for a carriage return (\r, \x0d, \x{D}, \u{d} or
/// the character itself)? Escape by escape: \\r is a \ and an r.
pub(crate) fn asks_cr(pat: &str) -> bool {
    let mut cs = pat.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '\r' => return true,
            '\\' => match cs.next() {
                Some('r') => return true,
                Some(k @ ('x' | 'u' | 'U')) => {
                    let digits: String = if cs.peek() == Some(&'{') {
                        cs.next();
                        cs.by_ref().take_while(|&d| d != '}').collect()
                    } else {
                        let n = if k == 'x' { 2 } else if k == 'u' { 4 } else { 8 };
                        (0..n).map_while(|_| cs.next_if(char::is_ascii_hexdigit)).collect()
                    };
                    if u32::from_str_radix(digits.trim(), 16) == Ok(13) {
                        return true;
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    false
}

/// A glob as a regex found anywhere in a line: * any run of characters
/// (the fewest), ? one, [ab] [!ab] [a-z] [[:digit:]] a class, {a,b} either,
/// \x the character x; a * at either end says nothing more (and is not
/// marked). Never across lines (`find_all` runs over a whole text).
fn line_glob(g: &str) -> Result<String, String> {
    let cs: Vec<char> = g.chars().collect();
    let lit = |c: char| regex::escape(c.encode_utf8(&mut [0; 4]));
    // None: a *.
    let mut parts: Vec<Option<String>> = Vec::new();
    let mut depth = 0usize;
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '\\' => {
                let Some(&n) = cs.get(i + 1) else { return Err("a \\ at the end: nothing to escape".into()) };
                parts.push(Some(lit(n)));
                i += 1;
            }
            '*' => {
                let from = i;
                while cs.get(i + 1) == Some(&'*') {
                    i += 1;
                }
                // **/ (at the start or after a /): no folder or any, as
                // globset reads it (src/**/x.rs is src/x.rs too).
                if i > from && (from == 0 || cs[from - 1] == '/') && cs.get(i + 1) == Some(&'/') {
                    parts.push(Some("(?:.*?/)?".into()));
                    i += 1;
                } else {
                    parts.push(None);
                }
            }
            '?' => parts.push(Some(".".into())),
            '[' => {
                let mut j = i + 1;
                let not = matches!(cs.get(j), Some('!' | '^'));
                if not {
                    j += 1;
                }
                // Its items: a character (escaped or not: a - between two
                // plain ones is a range) or a [:name:]. Each written as the
                // regex reads it alone: -- && ~~ are set operations to it.
                enum Item {
                    Char(char, bool),
                    Named(String),
                }
                let mut items = Vec::new();
                // (A first ] is in the class.)
                if cs.get(j) == Some(&']') {
                    items.push(Item::Char(']', true));
                    j += 1;
                }
                loop {
                    let Some(&d) = cs.get(j) else { return Err("a [ with no ]".into()) };
                    if d == ']' {
                        break;
                    }
                    if d == '[' && cs.get(j + 1) == Some(&':') {
                        let name = cs[j + 2..].iter().take_while(|c| c.is_ascii_lowercase()).count();
                        if name <= 8 && cs.get(j + 2 + name) == Some(&':') && cs.get(j + 3 + name) == Some(&']') {
                            items.push(Item::Named(cs[j..j + name + 4].iter().collect()));
                            j += name + 4;
                            continue;
                        }
                    }
                    if d == '\\' && j + 1 < cs.len() {
                        items.push(Item::Char(cs[j + 1], true));
                        j += 2;
                        continue;
                    }
                    items.push(Item::Char(d, false));
                    j += 1;
                }
                let mut class = String::from(if not { "[^" } else { "[" });
                let mut k = 0;
                while k < items.len() {
                    match (&items[k], items.get(k + 1), items.get(k + 2)) {
                        (Item::Char(a, _), Some(Item::Char('-', false)), Some(Item::Char(b, _))) => {
                            if a > b {
                                return Err(format!("[{a}-{b}]: a range goes up"));
                            }
                            class.push_str(&format!("{}-{}", lit(*a), lit(*b)));
                            k += 3;
                        }
                        (Item::Char(c, _), _, _) => {
                            class.push_str(&lit(*c));
                            k += 1;
                        }
                        (Item::Named(n), _, _) => {
                            class.push_str(n);
                            k += 1;
                        }
                    }
                }
                if not {
                    class.push_str("\\r\\n");
                }
                class.push(']');
                parts.push(Some(class));
                i = j;
            }
            '{' => {
                depth += 1;
                parts.push(Some("(?:".into()));
            }
            '}' if depth > 0 => {
                depth -= 1;
                parts.push(Some(")".into()));
            }
            ',' if depth > 0 => parts.push(Some("|".into())),
            c => parts.push(Some(lit(c))),
        }
        i += 1;
    }
    if depth > 0 {
        return Err("a { with no }".into());
    }
    while parts.first() == Some(&None) {
        parts.remove(0);
    }
    while parts.last() == Some(&None) {
        parts.pop();
    }
    if parts.is_empty() {
        // Only *: every line with something in it.
        return Ok(".+".into());
    }
    Ok(parts.into_iter().map(|p| p.unwrap_or_else(|| ".*?".into())).collect())
}

/// Escape for extended regex: what both Rust's regex and grep -E read as
/// the character itself (regex::escape also escapes - # & ~, which some
/// greps warn about).
fn ere_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if ".[]()*+?{}|^$\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The runs of plain text a glob must have, in order (outside its
/// wildcards, classes and alternatives): what grep is asked for. Never
/// more than the glob asks: `**` may be no folder at all (the / beside it
/// not required), a class's first ] is in it, an escape in braces too.
fn glob_pieces(g: &str) -> Vec<String> {
    let cs: Vec<char> = g.chars().collect();
    let mut out = vec![String::new()];
    let mut depth = 0;
    let mut i = 0;
    while i < cs.len() {
        match cs[i] {
            '\\' => {
                if let (0, Some(&n)) = (depth, cs.get(i + 1)) {
                    out.last_mut().unwrap().push(n);
                }
                i += 2;
                continue;
            }
            '[' => {
                let mut j = i + 1;
                if matches!(cs.get(j), Some('!' | '^')) {
                    j += 1;
                }
                if cs.get(j) == Some(&']') {
                    j += 1;
                }
                while j < cs.len() && cs[j] != ']' {
                    // (\x is x: \] does not end it, as `line_glob` reads it.)
                    if cs[j] == '\\' {
                        j += 2;
                        continue;
                    }
                    // [:digit:] and its kind: their ] is not the class's (as
                    // globset reads one: up to 8 small letters between).
                    if cs[j] == '[' && cs.get(j + 1) == Some(&':') {
                        let name = cs[j + 2..].iter().take_while(|c| c.is_ascii_lowercase()).count();
                        if name <= 8 && cs.get(j + 2 + name) == Some(&':') && cs.get(j + 3 + name) == Some(&']') {
                            j += name + 4;
                            continue;
                        }
                    }
                    j += 1;
                }
                out.push(String::new());
                i = j + 1;
                continue;
            }
            '{' => {
                depth += 1;
                out.push(String::new());
            }
            '}' if depth > 0 => {
                depth -= 1;
                out.push(String::new());
            }
            '*' if depth == 0 && cs.get(i + 1) == Some(&'*') => {
                let p = out.last_mut().unwrap();
                if p.ends_with('/') {
                    p.pop();
                }
                i += 2;
                if cs.get(i) == Some(&'/') {
                    i += 1;
                }
                out.push(String::new());
                continue;
            }
            '*' | '?' if depth == 0 => out.push(String::new()),
            c if depth == 0 => out.last_mut().unwrap().push(c),
            _ => {}
        }
        i += 1;
    }
    out.retain(|p| !p.is_empty());
    out
}

/// A fuzzy query's words as nucleo reads them: apart at a space, `\ ` a
/// space in a word.
fn fuzzy_words(q: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut cs = q.chars().peekable();
    while let Some(c) = cs.next() {
        match c {
            '\\' if cs.peek() == Some(&' ') => words.last_mut().unwrap().push(cs.next().unwrap()),
            ' ' => words.push(String::new()),
            c => words.last_mut().unwrap().push(c),
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

/// One letter of a fuzzy word for grep: every character nucleo takes for
/// it (any case, and what its own table makes that letter: é for e).
fn fuzzy_class(c: char) -> String {
    let lc = c.to_lowercase().next().unwrap_or(c);
    if !lc.is_ascii_alphabetic() {
        return ere_escape(&c.to_string());
    }
    let mut set = vec![lc, lc.to_ascii_uppercase()];
    set.extend((0x80u32..0x3000).filter_map(char::from_u32).filter(|&x| nucleo_matcher::chars::to_lower_case(nucleo_matcher::chars::normalize(x)) == lc));
    format!("[{}]", set.into_iter().collect::<String>())
}

/// fzf's match of the query's words in `s` (nucleo): its score and the
/// characters matched (their places, for highlighting).
fn fuzzy(pattern: &Pattern, s: &str) -> Option<(i64, Vec<usize>)> {
    if pattern.atoms.is_empty() {
        return Some((0, Vec::new()));
    }
    let mut buf = Vec::new();
    let hay = Utf32Str::new(s, &mut buf);
    let mut at = Vec::new();
    let score = NUCLEO.with(|m| pattern.indices(hay, &mut m.borrow_mut(), &mut at))?;
    at.sort_unstable();
    at.dedup();
    Some((score as i64, at.into_iter().map(|i| i as usize).collect()))
}

/// A list's own filter field (help, keys, memos, processes, fonts, tabs,
/// branches; the terminal's find as one phrase): the text mode, made once
/// for the list.
pub struct TextFilter(Vec<Matcher>);

impl TextFilter {
    /// Each word typed found somewhere, in any order and any case, as VS
    /// Code's keybinding and settings search (ctrl shift f finds
    /// Ctrl+Shift+F, "split down" Split down); nothing typed lets
    /// everything through.
    pub fn new(query: &str) -> TextFilter {
        TextFilter(query.split_whitespace().filter_map(|w| Matcher::build(MatchMode::Text, w, Target::Line, Some(false)).ok()).collect())
    }

    /// The text as one phrase, spaces and all (the terminal's find); any
    /// case unless `case`.
    pub fn with_case(query: &str, case: bool) -> TextFilter {
        TextFilter(if query.is_empty() { Vec::new() } else { Matcher::build(MatchMode::Text, query, Target::Line, Some(case)).into_iter().collect() })
    }

    pub fn hit(&self, s: &str) -> bool {
        self.0.iter().all(|m| m.matches(s).is_some())
    }

    /// Each word found in one of `parts` (a title, a text), none joined.
    pub fn hit_any(&self, parts: &[&str]) -> bool {
        self.0.iter().all(|m| parts.iter().any(|p| m.matches(p).is_some()))
    }

    /// Byte ranges of each place in `s`, in order and joined where they
    /// touch (none when nothing is typed).
    pub fn find_in(&self, s: &str) -> Vec<(usize, usize)> {
        let mut all: Vec<(usize, usize)> = self.0.iter().flat_map(|m| m.find_in(s)).collect();
        all.sort();
        let mut out: Vec<(usize, usize)> = Vec::with_capacity(all.len());
        for (a, b) in all {
            match out.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => out.push((a, b)),
            }
        }
        out
    }
}

/// Matches over `paths`, best first (fuzzy) or in path order (the rest).
pub fn search(m: &Matcher, paths: &[(String, bool)], limit: usize) -> (Vec<(usize, Vec<usize>)>, usize) {
    let mut hits: Vec<(usize, i64, Vec<usize>)> = paths.iter().enumerate().filter_map(|(i, (p, _))| m.matches(p).map(|(s, pos)| (i, s, pos))).collect();
    let total = hits.len();
    if m.ranked() {
        hits.sort_by(|a, b| b.1.cmp(&a.1).then(paths[a.0].0.len().cmp(&paths[b.0].0.len())));
    }
    hits.truncate(limit);
    (hits.into_iter().map(|(i, _, pos)| (i, pos)).collect(), total)
}

/// One folder of a path typed (or its last name), read with a match
/// mode's rules: where it is in the query, and what it stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathPart {
    /// Its bytes in the query, a separator after it left out.
    pub start: usize,
    pub end: usize,
    /// The text it is when the mode reads it so: escapes taken out (glob's
    /// `\[`, regex's `\(`), a regex's `.` the dot it also matches. None: a
    /// pattern that matches other text too (`*.rs`, `a|b`, `\d`).
    pub text: Option<String>,
    /// A pattern of the mode is in it (a regex's `.` too).
    pub pattern: bool,
    /// A folder separator follows it.
    pub sep: bool,
}

/// `q` read with `mode`'s rules folder by folder, as a shell reads a path
/// with wildcards (`../run/qid-*`): `/` separates, and so does `\` where
/// the mode has no escape (text, fuzzy) or, in a Windows path (`windows`),
/// anywhere but before a pattern's character a Windows name may begin with
/// (`C:\p \(x\)`, `\[1\]`, `\{a\}`; no name has `* ? |`, and a name's dot
/// is the dot already: `C:\src\*.rs`, `~\.ssh`); elsewhere a `\` escapes
/// what follows (glob: any character; regex: punctuation, its `\d` `\w`
/// being patterns). What the parts mean as a path is the caller's.
pub fn path_parts(mode: MatchMode, q: &str, windows: bool) -> Vec<PathPart> {
    let special = mode.pattern_chars();
    let win_escaped = match mode {
        MatchMode::Regex => "()[]{}+",
        MatchMode::Glob => "[]{}",
        _ => "",
    };
    let mut parts = Vec::new();
    let (mut start, mut text, mut exact, mut pattern) = (0, String::new(), true, false);
    let mut cs = q.char_indices().peekable();
    while let Some((i, c)) = cs.next() {
        let next = cs.peek().map(|&(_, n)| n);
        let sep = match c {
            '/' => true,
            '\\' if !mode.escapes() => true,
            '\\' if windows && next.is_none_or(|n| !win_escaped.contains(n)) => true,
            '\\' => {
                match next {
                    Some(n) if mode == MatchMode::Glob || !n.is_alphanumeric() => {
                        text.push(n);
                        cs.next();
                    }
                    // (A regex's \d, \b; a \ last: none yet.)
                    _ => {
                        exact = false;
                        pattern = true;
                        if next.is_some() {
                            cs.next();
                        }
                    }
                }
                false
            }
            '.' if mode == MatchMode::Regex => {
                text.push('.');
                pattern = true;
                false
            }
            c if special.contains(c) => {
                exact = false;
                pattern = true;
                false
            }
            c => {
                text.push(c);
                false
            }
        };
        if sep {
            parts.push(PathPart { start, end: i, text: exact.then(|| std::mem::take(&mut text)), pattern, sep: true });
            (start, exact, pattern) = (i + 1, true, false);
            text.clear();
        }
    }
    if start < q.len() || parts.is_empty() {
        parts.push(PathPart { start, end: q.len(), text: exact.then_some(text), pattern, sep: false });
    }
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_read_with_its_modes_rules() {
        let read = |mode, q: &str, windows| path_parts(mode, q, windows).into_iter().map(|p| (p.text, p.pattern, p.sep)).collect::<Vec<_>>();
        let t = |s: &str| Some(s.to_string());
        // Regex: \.\. is .., a . the dot it also matches, (a|b) a pattern.
        assert_eq!(read(MatchMode::Regex, r"\.\./run/qid-(141|ab)-", false), vec![(t(".."), false, true), (t("run"), false, true), (None, true, false)]);
        assert_eq!(read(MatchMode::Regex, "../x", false), vec![(t(".."), true, true), (t("x"), false, false)]);
        assert_eq!(read(MatchMode::Regex, r"p \(x\)\+/\d", false), vec![(t("p (x)+"), false, true), (None, true, false)]);
        // Glob: ( ) are text, * a pattern, \[ the bracket.
        assert_eq!(read(MatchMode::Glob, r"p (x)/\[1\]/*.rs", false), vec![(t("p (x)"), false, true), (t("[1]"), false, true), (None, true, false)]);
        // Text and fuzzy: no escape, \ separates; * is text.
        assert_eq!(read(MatchMode::Fuzzy, r"works\A\b*", false), vec![(t("works"), false, true), (t("A"), false, true), (t("b*"), false, false)]);
        // A Windows path: \ before a letter separates, before ( it escapes;
        // before a dot, a * or _ it separates (no name has *; .ssh is a name).
        assert_eq!(read(MatchMode::Regex, r"C:\Users\p \(x\)", true), vec![(t("C:"), false, true), (t("Users"), false, true), (t("p (x)"), false, false)]);
        assert_eq!(read(MatchMode::Regex, r"C:\me\.ssh\_x\", true), vec![(t("C:"), false, true), (t("me"), false, true), (t(".ssh"), true, true), (t("_x"), false, true)]);
        assert_eq!(read(MatchMode::Glob, r"C:\src\*.rs", true), vec![(t("C:"), false, true), (t("src"), false, true), (None, true, false)]);
        assert_eq!(read(MatchMode::Glob, r"C:\\[1\]\a", true), vec![(t("C:"), false, true), (t("[1]"), false, true), (t("a"), false, false)]);
        assert_eq!(read(MatchMode::Glob, r"\[1\]\a", false), vec![(t("[1]a"), false, false)], "elsewhere \\ escapes any");
        // A leading /, a trailing one: an empty part, none after.
        assert_eq!(read(MatchMode::Text, "/a/", false), vec![(t(""), false, true), (t("a"), false, true)]);
        // Where each is in the query.
        let p = path_parts(MatchMode::Regex, r"\.\./run/q", false);
        assert_eq!((p[1].start, p[1].end, p[2].start), (5, 8, 9));
        assert_eq!(MatchMode::Regex.literal("q (y).rs"), r"q \(y\)\.rs");
        assert_eq!(MatchMode::Glob.literal("[1] (y)"), r"\[1\] (y)");
        assert_eq!(MatchMode::Fuzzy.literal("q (y)"), "q (y)");
    }

    fn names(mode: MatchMode, q: &str, paths: &[&str]) -> Vec<String> {
        let list: Vec<(String, bool)> = paths.iter().map(|p| (p.to_string(), false)).collect();
        let m = Matcher::new(mode, q).unwrap();
        search(&m, &list, 100).0.into_iter().map(|(i, _)| list[i].0.clone()).collect()
    }

    const TREE: &[&str] = &["src", "src/main.rs", "src/md.rs", "src/ui/main_view.rs", "remote/agent.py", "README.md", "docs/architecture.md", "target/x.rs"];

    #[test]
    fn fuzzy_ranks_names_and_runs() {
        let r = names(MatchMode::Fuzzy, "main", TREE);
        assert_eq!(r[0], "src/main.rs");
        assert!(r.contains(&"src/ui/main_view.rs".to_string()));
        assert_eq!(names(MatchMode::Fuzzy, "srcmain", TREE)[0], "src/main.rs");
        // Letters in order, not adjacent: m…rs. md.rs is shorter, so first.
        assert_eq!(names(MatchMode::Fuzzy, "mrs", TREE)[..2], ["src/md.rs", "src/main.rs"]);
        assert!(names(MatchMode::Fuzzy, "zzz", TREE).is_empty());
        assert_eq!(names(MatchMode::Fuzzy, "README", TREE)[0], "README.md", "case-insensitive");
        // Words each anywhere, as fzf.
        assert_eq!(names(MatchMode::Fuzzy, "view main", TREE)[0], "src/ui/main_view.rs");
    }

    /// A folder next to the root found by its path among thousands that
    /// have the same letters spread out (works/abc was not found).
    #[test]
    fn fuzzy_finds_a_path_among_many() {
        let mut list: Vec<String> = Vec::new();
        for i in 0..3000 {
            list.push(format!("projects/work{i}/src/abc_{i}.rs"));
            list.push(format!("w/o/r/k/s/a/b/c{i}"));
        }
        list.extend(["works".into(), "works/abc".into(), "works/abc/readme.md".into()]);
        let refs: Vec<&str> = list.iter().map(String::as_str).collect();
        assert_eq!(names(MatchMode::Fuzzy, "works/abc", &refs)[0], "works/abc");
    }

    #[test]
    fn glob_name_or_path() {
        assert_eq!(names(MatchMode::Glob, "*.md", TREE), ["README.md", "docs/architecture.md"]);
        assert_eq!(names(MatchMode::Glob, "src/*.rs", TREE), ["src/main.rs", "src/md.rs"]);
        assert_eq!(names(MatchMode::Glob, "src/**/*.rs", TREE), ["src/main.rs", "src/md.rs", "src/ui/main_view.rs"]);
        assert_eq!(names(MatchMode::Glob, "{agent,md}.*", TREE), ["src/md.rs", "remote/agent.py"]);
        assert_eq!(names(MatchMode::Glob, "m?.rs", TREE), ["src/md.rs"]);
        assert_eq!(names(MatchMode::Glob, "[!m]*.rs", TREE), ["target/x.rs"]);
    }

    /// Text with no wildcard is found anywhere in the name; a pattern is
    /// the whole name. (Plain text found only a name that was all of it.)
    #[test]
    fn glob_without_a_wildcard_is_contained() {
        assert_eq!(names(MatchMode::Glob, "main", TREE), ["src/main.rs", "src/ui/main_view.rs"]);
        assert_eq!(names(MatchMode::Glob, "MAIN", TREE), ["src/main.rs", "src/ui/main_view.rs"], "any case");
        assert_eq!(names(MatchMode::Glob, "src/m", TREE), ["src/main.rs", "src/md.rs"], "with a slash: in the path");
        assert_eq!(names(MatchMode::Glob, "main*", TREE), ["src/main.rs", "src/ui/main_view.rs"], "a pattern: from the start of the name");
        assert!(names(MatchMode::Glob, "ain*", TREE).is_empty());
        // Commands, as the History panel matches them (the whole line).
        let cmds = ["ssh user@host", "git status", "vim a.txt"];
        let m = Matcher::for_lines(MatchMode::Glob, "ssh").unwrap();
        assert!(m.matches(cmds[0]).is_some() && m.matches(cmds[1]).is_none());
        // A pattern over a whole command: * crosses / there.
        let m = Matcher::for_lines(MatchMode::Glob, "vim *").unwrap();
        assert!(m.matches("vim src/a.txt").is_some() && m.matches("git vim").is_none());
        assert!(Matcher::new(MatchMode::Glob, "a.txt").unwrap().matches(cmds[2]).is_some(), "a dot is a dot");
    }

    #[test]
    fn regex_smart_case_on_path() {
        assert_eq!(names(MatchMode::Regex, r"^src/m.*\.rs$", TREE), ["src/main.rs", "src/md.rs"]);
        assert_eq!(names(MatchMode::Regex, "readme", TREE), ["README.md"]);
        assert!(names(MatchMode::Regex, "Readme", TREE).is_empty(), "uppercase: case-sensitive");
        assert!(Matcher::new(MatchMode::Regex, "(").is_err());
    }

    /// The same matcher in lines of text: text, regex and glob each place
    /// (a glob anywhere in the line, not all of it), fuzzy its letters'
    /// span; and what a host's grep is asked for (glob and fuzzy: lines
    /// that may match, matched again).
    #[test]
    fn in_lines_and_for_grep() {
        let line = "void Start(int x); // start here";
        let marks = |mode, q: &str, case| Matcher::build(mode, q, Target::Line, Some(case)).map(|m| m.find_in(line).into_iter().map(|(a, b)| &line[a..b]).collect::<Vec<_>>()).unwrap_or_default();
        assert_eq!(marks(MatchMode::Text, "start", false), ["Start", "start"]);
        assert_eq!(marks(MatchMode::Text, "start", true), ["start"]);
        assert_eq!(marks(MatchMode::Text, "Start(", true), ["Start("]);
        assert_eq!(marks(MatchMode::Fuzzy, "sti", false), ["Start(i"]);
        assert_eq!(marks(MatchMode::Glob, "*Start(*", false), ["Start("], "a * at either end: nothing more");
        assert_eq!(marks(MatchMode::Glob, "S*(", true), ["Start("], "anywhere in the line, the fewest characters");
        assert_eq!(marks(MatchMode::Glob, "s*e", true), ["start he"]);
        assert_eq!(marks(MatchMode::Glob, "*", false), [line], "only *: the line");
        assert_eq!(marks(MatchMode::Glob, "(i?t x)", false), ["(int x)"], "a ( is a (");
        assert_eq!(marks(MatchMode::Glob, "[!S]tart", true), ["start"], "[!..] none of these");
        assert_eq!(marks(MatchMode::Glob, "{void,int} [[:alpha:]]", false), ["void S", "int x"]);
        assert_eq!(marks(MatchMode::Glob, "\\*", false), Vec::<&str>::new(), "\\* is a *");
        assert!(Matcher::build(MatchMode::Glob, "[ab", Target::Line, None).is_err());
        assert!(Matcher::build(MatchMode::Glob, "{a,b", Target::Line, None).is_err());
        assert_eq!(marks(MatchMode::Glob, "start", false), ["Start", "start"], "no wildcard: anywhere");
        assert_eq!(marks(MatchMode::Regex, r"\w+\(", true), ["Start("]);
        assert!(Matcher::build(MatchMode::Regex, "(", Target::Line, None).is_err());
        let t = "git status\r\ngit stash\nvoid Start(int x);";
        let all = |mode, q: &str| { let m = Matcher::build(mode, q, Target::Line, Some(false)).unwrap(); m.find_all(t).into_iter().map(|(a, b)| t[a..b].to_string()).collect::<Vec<_>>() };
        assert_eq!(all(MatchMode::Fuzzy, "gst"), ["git st", "git st"]);
        assert_eq!(all(MatchMode::Glob, "git st?sh"), ["git stash"]);
        assert_eq!(all(MatchMode::Glob, "git sta*"), ["git sta", "git sta"]);
        assert_eq!(all(MatchMode::Glob, "s*h"), ["stash"], "never across lines");
        assert_eq!(all(MatchMode::Glob, "[!x]void"), Vec::<String>::new(), "a class takes no line end");
        // A CRLF line's \r (the editor keeps it) is no character of it.
        assert_eq!(all(MatchMode::Glob, "status?"), Vec::<String>::new(), "? takes no \\r");
        assert_eq!(all(MatchMode::Glob, "status[!x]"), Vec::<String>::new(), "[!..] takes no \\r");
        assert_eq!(all(MatchMode::Regex, "status."), Vec::<String>::new(), ". takes no \\r");
        assert_eq!(all(MatchMode::Regex, "status$"), ["status"], "$ before the \\r");
        // A class as the glob says: ranges whatever their ends (-- is a
        // set difference to a regex), \- a -.
        assert_eq!(marks(MatchMode::Glob, "[+--]", true), Vec::<&str>::new());
        assert!(Matcher::build(MatchMode::Glob, "x[+--]", Target::Line, None).unwrap().matches("x-").is_some(), "+ to -");
        assert!(Matcher::build(MatchMode::Glob, "a[--z]", Target::Line, None).unwrap().matches("ab").is_some(), "- to z");
        assert!(Matcher::build(MatchMode::Glob, "a[x\\-z]", Target::Line, None).unwrap().matches("ay").is_none(), "\\- is a -, no range");
        assert!(Matcher::build(MatchMode::Glob, "a[&&b]c", Target::Line, None).unwrap().matches("a&c").is_some(), "&& is &");
        assert!(Matcher::build(MatchMode::Glob, "[z-a]", Target::Line, None).is_err(), "a range going down");
        // \r asked for: the CRLF lines (no crlf reading then).
        assert_eq!(all(MatchMode::Regex, "\\r$"), ["\r"], "the CRLF line");
        assert_eq!(all(MatchMode::Regex, "\\x0d$"), ["\r"], "\\x0d is one");
        assert_eq!(all(MatchMode::Regex, "\\u{D}$"), ["\r"], "\\u{{D}} is one");
        assert_eq!(all(MatchMode::Regex, "o\\\\r|status$"), ["status"], "\\\\r is a \\ and an r: CRLF read");
        // A line matches as grep's (the Search tab's): an empty match too.
        let ml = |mode, q: &str, s: &str| Matcher::build(mode, q, Target::Line, None).unwrap().matches(s).is_some();
        assert!(ml(MatchMode::Regex, "^$", "") && !ml(MatchMode::Regex, "^$", "a line") && ml(MatchMode::Text, "", "a line"));
        assert!(all(MatchMode::Fuzzy, "gitvoid").is_empty(), "never across lines");
        // For grep -E: no Rust-only syntax.
        let grep = |mode, q: &str| Matcher::build(mode, q, Target::Line, None).unwrap().grep();
        // Fuzzy: each letter as nucleo takes it, a dot a dot.
        let p = grep(MatchMode::Fuzzy, "a.b").0;
        let re = regex::RegexBuilder::new(&p).case_insensitive(true).build().unwrap();
        assert!(re.is_match("a x.y b") && re.is_match("À.B") && !re.is_match("axb"), "{p}");
        assert_eq!(grep(MatchMode::Glob, "*.rs").0, "\\.rs");
        assert_eq!(grep(MatchMode::Glob, "{src,lib}/*_[ab]x.rs").0, "/.*_.*x\\.rs", "alternatives and classes left out");
        assert_eq!(grep(MatchMode::Glob, "f(x)+1").0, "f\\(x\\)\\+1");
        assert_eq!(grep(MatchMode::Text, "f(x)+1"), ("f(x)+1".into(), false, true));
        // Never more than the glob asks (grep would lose lines it takes).
        let pre = |q: &str| regex::RegexBuilder::new(&grep(MatchMode::Glob, q).0).case_insensitive(true).build().unwrap();
        for (q, line) in [("src/**/x.rs", "src/x.rs"), ("**/x.rs", "x.rs"), ("[]a]x", "]x"), ("x{a\\}b,c}y", "xcy"), ("*\\*z", "a*z"), ("*[[:digit:]]x*", "5x"), ("[[:]{:]]x}", "[:]]x"), ("[\\]a]x", "ax"), ("[\\]a]x", "]x")] {
            let m = Matcher::build(MatchMode::Glob, q, Target::Line, None).unwrap();
            assert!(m.matches(line).is_some() && pre(q).is_match(line), "{q} on {line}: grep {}", grep(MatchMode::Glob, q).0);
        }
        // Fuzzy as nucleo reads it: é for e, "\ " a space in a word.
        let fz = |q: &str| regex::RegexBuilder::new(&grep(MatchMode::Fuzzy, q).0).case_insensitive(true).build().unwrap();
        assert!(Matcher::build(MatchMode::Fuzzy, "cafe", Target::Line, None).unwrap().matches("Café au lait").is_some());
        assert!(fz("cafe").is_match("Café au lait"), "{}", grep(MatchMode::Fuzzy, "cafe").0);
        assert!(grep(MatchMode::Fuzzy, "k").0.contains('\u{212A}'), "the Kelvin sign is a k to nucleo");
        assert!(fz("foo\\ bar").is_match("foo bar") && !grep(MatchMode::Fuzzy, "foo\\ bar").0.contains('\\'));
        // A glob's spaces are its characters (as text's): "fn " no "fnord".
        assert!(Matcher::build(MatchMode::Glob, "", Target::Line, None).is_err());
        let fn_ = Matcher::build(MatchMode::Glob, "fn ", Target::Line, None).unwrap();
        assert!(fn_.matches("fnord").is_none() && fn_.matches("pub fn x").is_some());
        assert!(grep(MatchMode::Glob, "fn ").0.ends_with(' ') && grep(MatchMode::Glob, " a*b ").0 == " a.*b ");
        assert!(super::blank(MatchMode::Fuzzy, "  ") && super::blank(MatchMode::Text, "") && !super::blank(MatchMode::Text, "  "));
        assert!(Matcher::build(MatchMode::Glob, "*.rs", Target::Line, None).unwrap().exact_on_grep());
        assert!(!Matcher::build(MatchMode::Glob, "main", Target::Line, None).unwrap().exact_on_grep());
    }

    /// A list's filter takes words, each anywhere (Ctrl+Shift+F for
    /// "ctrl shift f"), its marks joined; the terminal's takes a phrase.
    #[test]
    fn a_list_filter_takes_words() {
        let tf = TextFilter::new("groceries needle");
        assert!(tf.hit_any(&["Groceries", "the needle line"]) && !tf.hit_any(&["Groceries", "milk"]), "words over parts");
        assert!(TextFilter::new("").hit_any(&[]), "nothing typed: all");
        let f = TextFilter::new("ctrl shift f");
        assert!(f.hit("Find in scrollback  Ctrl+Shift+F") && !f.hit("Ctrl+F"));
        assert!(TextFilter::new("  ").hit("anything"), "nothing typed: everything");
        let s = "Split down";
        let marks = |q: &str| TextFilter::new(q).find_in(s).into_iter().map(|(a, b)| &s[a..b]).collect::<Vec<_>>();
        assert_eq!(marks("down split"), ["Split", "down"]);
        assert_eq!(marks("spl plit"), ["Split"], "joined where they touch");
        assert!(!TextFilter::with_case("split down", false).hit("down split"), "a phrase, in order");
    }

    #[test]
    fn positions_are_chars_for_highlighting() {
        let m = Matcher::new(MatchMode::Glob, "*.md").unwrap();
        let (_, pos) = m.matches("docs/한글.md").unwrap();
        assert_eq!(pos, (5..10).collect::<Vec<_>>());
        let m = Matcher::new(MatchMode::Fuzzy, "글m").unwrap();
        assert_eq!(m.matches("docs/한글.md").unwrap().1, vec![6, 8]);
    }
}
