//! Files: a host's folders as a tree, the filter's matches, what a right-click on picked files offers.

use super::*;

mod header;
mod row_menu;
mod tree;

impl App {
    pub(in crate::ui_panels) fn ui_files(&mut self, ui: &mut Ui) {
        let filter_id = self.win.panel_id("files-filter");
        if self.win.side.root.is_none() {
            let host = self.active_host();
            let dir = self
                .active_pane()
                .and_then(|p| p.term.cwd.clone().or(p.initial_cwd.clone()))
                .or_else(|| self.model.conns.get(&host).and_then(|c| c.home()));
            match dir {
                Some(d) => self.set_root(&host, &d),
                None => {
                    ui.label(RichText::new("waiting for the shell to report its directory…").color(theme::text_faint()));
                    return;
                }
            }
        }
        let (host, root) = self.win.side.root.clone().unwrap();
        // The active terminal can be sent to the browsed folder when it is on
        // this host and waiting at a prompt.
        let cd_target = self.active_pane_id().filter(|id| self.model.panes.get(id).map(|p| p.host == host && p.term.at_prompt()).unwrap_or(false));
        let cd_to = self.files_header(ui, &host, &root, cd_target.is_some());
        if let (Some(dir), Some(id)) = (cd_to, cd_target) {
            self.win.actions.push(Action::Run(id, self.cd_in(id, &dir)));
        }
        let mut open_first = self.files_filter(ui, filter_id);
        ui.add_space(2.0);
        // A path typed (`/home/me/src/`, `~/x`, `../x`, `works/a/`), read
        // with the match mode's rules first (`\.\.` in regex is `..`), then
        // as a path (`read_typed`): a full one matched with each file's full
        // path, narrowing as it is typed, as VS Code's Quick Open; any asked
        // of its host as well (the names are only the folder's first 20000,
        // and one outside the folder is in none of them), its folder listed.
        let ask = self.typed_query(&host, &root);
        match &ask {
            Some(t) => {
                // (A Windows path pasted, a pattern in it as the mode reads
                // it: `C:\Program Files (x86)\`, the path as it is.)
                open_first = match t.whole || t.pasted {
                    true => self.ui_go_to(ui, &host, &t.lit, open_first, t.outside),
                    false => {
                        self.win.side.goto = None;
                        open_first
                    }
                };
                open_first = self.ui_typed_folder(ui, &host, t, open_first);
            }
            None => self.win.side.goto = None,
        }
        if !self.win.side.filter.trim().is_empty() {
            self.ui_find_results(ui, &host, &root, open_first, ask.as_ref().filter(|t| t.full));
            return;
        }
        self.files_tree(ui, host, root);
    }

    /// A path typed in the filter made full: `~` the host's home, `.` and
    /// `..` the folder shown, a Windows host's `\\` as `/`; its own `.` and
    /// `..` taken out, a trailing slash kept (`/a/b/` is what is in b).
    fn full_typed(&self, host: &str, root: &str, typed: &str) -> String {
        let home = self.typed_home(host);
        let mut path = match (typed.strip_prefix('~'), &home) {
            (Some(rest), Some(h)) if !h.is_empty() => format!("{}{rest}", h.trim_end_matches(['/', '\\'])),
            _ if typed.starts_with('.') => format!("{}/{typed}", root.trim_end_matches(['/', '\\'])),
            _ => typed.to_string(),
        };
        if self.host_windows(host) {
            path = path.replace('\\', "/");
        }
        let tidy = tidy_path(&path);
        let last = path.rsplit(['/', '\\']).next().unwrap_or("");
        if (path.ends_with(['/', '\\']) || last == "." || last == "..") && !tidy.ends_with('/') {
            tidy + "/"
        } else {
            tidy
        }
    }

    /// The home a typed `~` is (the host's, as it says).
    fn typed_home(&self, host: &str) -> Option<String> {
        self.model.conns.get(host).and_then(|c| c.home()).or_else(|| (host == "local").then(|| std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default().replace('\\', "/")))
    }

    /// The filter read as a path (`read_typed`), made full: its `~`, `.`,
    /// `..` the home and the folder shown.
    fn typed_query(&self, host: &str, root: &str) -> Option<TypedQuery> {
        let typed = self.win.side.filter.trim();
        let t = read_typed(typed, self.model.settings.find_mode)?;
        // (A pattern in the folder shown: found among its names, as ever.)
        if !t.full && t.lit.is_none() {
            return None;
        }
        let windows = self.host_windows(host);
        let resolve = |p: &str| match t.full {
            true => self.full_typed(host, root, p),
            false => self.full_typed(host, root, &crate::app::join(root, p)),
        };
        let folder = resolve(&t.folder);
        Some(TypedQuery {
            // (One with a pattern in it as typed: a pasted Windows path's.)
            lit: resolve(t.lit.as_deref().unwrap_or(typed)),
            whole: t.lit.is_some(),
            pasted: t.lit.is_none() && windows && t.windows,
            // (Its folders made whole: `~/a/../b/*.rs` is in ~/b.)
            base: resolve(&t.plain),
            rest: typed[t.plain_at.min(typed.len())..].to_string(),
            outside: !under(&folder, root, windows),
            folder,
            last: t.last,
            last_at: t.last_at,
            full: t.full,
        })
    }

    /// A path typed: what its host says of it; there, one row, a click on
    /// it or Enter goes there (a folder) or opens it (a file). Not there
    /// (yet, while it is typed): nothing, and Enter left to the names found
    /// (true). `outside` the folder shown, so in none of its names.
    fn ui_go_to(&mut self, ui: &mut Ui, host: &str, full: &str, enter: bool, outside: bool) -> bool {
        let path = tidy_path(full);
        if self.win.side.goto.as_ref().is_none_or(|g| g.host != host || g.path != path) {
            self.win.side.goto = Some(GoTo { host: host.to_string(), path: path.clone(), seen: GoToSeen::Asking, go: false });
            self.request(host, weft_core::agent::Op::Stat { path: path.clone() }, Pending::GoTo { path: path.clone() });
        }
        let seen = self.win.side.goto.as_ref().map(|g| g.seen.clone()).unwrap_or(GoToSeen::Asking);
        let (dir, shown) = match &seen {
            GoToSeen::There(dir, full) => (*dir, full.clone()),
            GoToSeen::Failed(e) => {
                ui.label(RichText::new(format!("{path}: {}", e.lines().last().unwrap_or(e))).size(11.0).color(theme::error()));
                return enter;
            }
            GoToSeen::Asking | GoToSeen::Missing => return enter,
        };
        let place = if outside { "outside this folder" } else { "this path" };
        let word = format!("{place} \u{00b7} click or Enter: {}", if dir { "show it" } else { "open it" });
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 38.0), Sense::click());
        let p = ui.painter();
        if resp.hovered() {
            p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
        }
        icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if dir { Icon::Folder } else { Icon::File }, if dir { theme::ansi(4) } else { theme::text_faint() });
        let clip = rect.shrink2(vec2(4.0, 0.0));
        p.with_clip_rect(clip).text(pos2(rect.left() + 26.0, rect.top() + 11.0), Align2::LEFT_CENTER, &shown, FontId::proportional(13.0), theme::text());
        p.with_clip_rect(clip).text(pos2(rect.left() + 26.0, rect.top() + 28.0), Align2::LEFT_CENTER, word, FontId::proportional(11.0), theme::text_faint());
        if resp.clicked() || enter {
            if let Some(g) = self.win.side.goto.as_mut() {
                g.go = true;
            }
            self.go_to_typed();
        }
        ui.add_space(2.0);
        false
    }

    /// The folder of a path typed, read as a shell does: what in it starts
    /// with the name typed after it (`works/a/do`: `doc.html` in works/a),
    /// or what the mode's pattern there matches (`../run/qid-(1|2)`: a
    /// regex from a name's start, a glob a whole name, fuzzy as ever), as
    /// the names are only the folder's first 20000, nearest first (the files
    /// of a folder deep in a home folder were not among them), and none
    /// outside it. A click (or Enter) on a folder goes on into it in the
    /// filter, on a file opens it. Enter taken (false) when it did.
    fn ui_typed_folder(&mut self, ui: &mut Ui, host: &str, t: &TypedQuery, enter: bool) -> bool {
        let mode = self.model.settings.find_mode;
        let typed = self.win.side.filter.trim().to_string();
        let found = match &t.last {
            Some((raw, text, pattern)) => {
                let dir = dir_of(&t.folder);
                let (raw, text, pattern, whole) = (raw.clone(), text.clone(), *pattern, t.whole);
                let what = format!("{mode:?}\0{raw}\0{whole}");
                let found = self.folder_found(host, &dir, &what, move |names| match (mode, &text) {
                    // A name begun: what starts so, as a shell completes it (the
                    // one typed whole is the row above).
                    (MatchMode::Fuzzy, _) if !raw.is_empty() => matched(&names, MatchMode::Fuzzy, &raw, None),
                    (_, Some(text)) if !pattern || mode == MatchMode::Text => Ok(names.into_iter().filter(|(n, _)| n.to_lowercase().starts_with(&text.to_lowercase()) && !(whole && n == text)).collect()),
                    (MatchMode::Regex, _) => matched(&names, mode, &format!("^(?:{raw})"), Some(raw.chars().any(char::is_uppercase))),
                    _ => matched(&names, mode, &raw, None),
                });
                let Some(found) = found else { return enter };
                Some((dir, found))
            }
            None => None,
        };
        // A Windows path pasted, its ( ) a pattern's, finding none there
        // (`C:\Program Files (x86)\`): the path as it is.
        let (dir, found, literal) = match found {
            Some((dir, found)) if !t.pasted || found.as_ref().as_ref().is_ok_and(|f| !f.is_empty()) => (dir, found, false),
            _ if t.pasted => {
                let (dir, start) = match t.lit.ends_with('/') {
                    true => (dir_of(&t.lit), String::new()),
                    false => (dir_of(&crate::app::parent(&t.lit)), t.lit.rsplit('/').next().unwrap_or("").to_lowercase()),
                };
                let found = self.folder_found(host, &dir, &format!("as it is\0{start}"), move |names| Ok(names.into_iter().filter(|(n, _)| n.to_lowercase().starts_with(&start)).collect()));
                let Some(found) = found else { return enter };
                (dir, found, true)
            }
            _ => {
                // (Past one folder: only the names under the folder shown have that.)
                if t.outside {
                    ui.label(RichText::new("outside this folder, a pattern only in the last name").size(11.0).color(theme::text_faint()));
                }
                return enter;
            }
        };
        let names = match found.as_ref() {
            Ok(names) => names,
            // (A pattern still being typed, `qid-(ab`: said, as the results say it.)
            Err(e) => {
                ui.label(RichText::new(e.lines().last().unwrap_or(e)).size(11.0).color(theme::error()));
                return enter;
            }
        };
        // Gone on into a folder: the filter up to the name, the name as the
        // mode reads it in a folder (`q \(y\)` in regex); a path as it is,
        // as it is.
        let head = match literal {
            true => typed_head(&typed, mode).to_string(),
            false => typed[..t.last_at.min(typed.len())].to_string(),
        };
        self.ui_folder_names(ui, host, &dir, names, enter, |name| format!("{head}{}/", if literal { name.to_string() } else { folder_literal(mode, name) }))
    }

    /// The names in a folder (read again from its host after a while) that
    /// `pick` keeps, kept till the folder is read again or `what` (what
    /// `pick` looks for) changes: not matched again each frame. None until
    /// they come.
    fn folder_found(&mut self, host: &str, dir: &str, what: &str, pick: impl FnOnce(Vec<(String, bool)>) -> Result<Vec<(String, bool)>, String>) -> Option<crate::app::NamesFound> {
        let key = (host.to_string(), dir.to_string());
        if self.model.files.listed.get(&key).is_none_or(|l| l.at.elapsed() > Duration::from_secs(10)) {
            self.list_dir(host, dir);
        }
        let l = self.model.files.listed.get(&key)?;
        let k = crate::app::text_hash(&format!("{host}\0{dir}\0{:?}\0{what}", l.at));
        if let Some((_, f)) = self.win.side.typed_found.iter().find(|(h, _)| *h == k) {
            return Some(f.clone());
        }
        let f = std::sync::Arc::new(pick(l.entries.iter().map(|e| (e.name.clone(), e.dir)).collect()));
        // (Two at a time: a pasted path's own reading and its as it is.)
        let kept = &mut self.win.side.typed_found;
        kept.insert(0, (k, f.clone()));
        kept.truncate(2);
        Some(f)
    }

    /// The names found in a folder typed, a click (or Enter, on the first)
    /// going on into a folder (`into` makes the filter for it) or opening a
    /// file. Enter taken (false) when it did.
    fn ui_folder_names(&mut self, ui: &mut Ui, host: &str, dir: &str, found: &[(String, bool)], enter: bool, into: impl Fn(&str) -> String) -> bool {
        if found.is_empty() {
            return enter;
        }
        const MAX: usize = 50;
        ui.label(RichText::new(format!("in {dir}{}", if found.len() > MAX { format!(" \u{00b7} first {MAX} of {}", found.len()) } else { String::new() })).size(11.0).color(theme::text_faint()));
        let mut chosen: Option<(String, bool)> = enter.then(|| found[0].clone());
        for (name, is_dir) in found.iter().take(MAX) {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
            }
            icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if *is_dir { Icon::Folder } else { Icon::File }, if *is_dir { theme::ansi(4) } else { theme::text_faint() });
            let shown = if *is_dir { format!("{name}/") } else { name.clone() };
            p.with_clip_rect(rect).text(pos2(rect.left() + 24.0, rect.center().y), Align2::LEFT_CENTER, shown, FontId::proportional(13.0), if *is_dir { theme::text() } else { theme::text_dim() });
            if resp.clicked() {
                chosen = Some((name.clone(), *is_dir));
            }
        }
        ui.add_space(4.0);
        match chosen {
            Some((name, true)) => {
                self.win.side.filter = into(&name);
                false
            }
            Some((name, false)) => {
                self.win.side.goto = None;
                self.win.side.filter.clear();
                self.open_file(host, &crate::app::join(dir, &name), 0);
                false
            }
            None => enter,
        }
    }

    /// The filter's matches under the root (instead of the tree while
    /// typing): with the names under it, or with their full paths when a
    /// full path is typed (`full`, see `typed_query`).
    fn ui_find_results(&mut self, ui: &mut Ui, host: &str, root: &str, open_first: bool, full: Option<&TypedQuery>) {
        let key = (host.to_string(), root.to_string());
        // The names as hidden and git-ignored files are shown now (made
        // the other way, hidden files were still found after they were
        // turned off).
        let shown = (self.model.settings.show_hidden, self.model.settings.show_ignored);
        let index = self.model.files.names.get(&key).filter(|i| i.shown == shown);
        let stale = index.map(|i| i.at.elapsed() > Duration::from_secs(60)).unwrap_or(true);
        if stale && !self.model.files.naming.contains(&key) {
            self.model.files.naming.insert(key.clone());
            let req = weft_core::agent::Op::Tree { path: root.to_string(), hidden: shown.0, ignored: shown.1, max: 20000 };
            self.request(host, req, Pending::Tree { root: root.to_string(), shown });
        }
        let Some(index) = self.model.files.names.get(&key).filter(|i| i.shown == shown) else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("indexing names under this folder\u{2026}").size(12.0).color(theme::text_faint()));
            });
            return;
        };
        let typed = self.win.side.filter.trim().to_string();
        let rkey = (host.to_string(), root.to_string(), typed.clone(), self.model.settings.find_mode, index.generation);
        if self.win.find_result.as_ref().map(|r| r.key != rkey).unwrap_or(true) {
            let names = if full.is_some() { &index.full } else { &index.entries };
            let run = |mode, query: &str, case| match find::Matcher::build(mode, query, find::Target::Path, case) {
                Ok(m) => {
                    let (h, t) = find::search(&m, names, 500);
                    (mode, h, t, None)
                }
                Err(e) => (mode, Vec::new(), 0, Some(e)),
            };
            // A full path typed: the folder its `/`, `~`, `.`, `..` name as
            // a path (as the mode reads a text; a Windows host's any case),
            // what follows as typed (`~/src/.*\.rs$`, `../run/qid-(1|2)`,
            // `~/src/*.rs`); text and fuzzy the path as it is. One that is
            // no pattern (a Windows path pasted, `C:\Program Files (x86)\`:
            // \P), or that finds none with a Windows host's `\` in it
            // (`C:\Windows\System32`: \W \S, the names have /): the path as
            // it is (a pattern still being typed elsewhere: said). A glob as
            // the engine reads one: with no * ? [ { the text it is.
            let windows = self.host_windows(host);
            let (mode, hits, total, error) = match (full, self.model.settings.find_mode) {
                (Some(f), mode @ (MatchMode::Text | MatchMode::Fuzzy)) => run(mode, &f.lit, None),
                (Some(f), MatchMode::Glob) if f.whole || !f.rest.contains(['*', '?', '[', '{']) => run(MatchMode::Text, &f.lit, None),
                (Some(f), mode) => {
                    let as_path = || run(MatchMode::Text, &f.lit, None);
                    let (base, rest) = (&f.base, &f.rest);
                    let (q, case) = match mode {
                        MatchMode::Regex if windows => (format!("^(?i:{}){rest}", regex::escape(base)), Some(rest.chars().any(char::is_uppercase))),
                        MatchMode::Regex => (format!("^{}{rest}", regex::escape(base)), Some(rest.chars().any(char::is_uppercase))),
                        _ => (format!("{}{rest}", mode.literal(base)), None),
                    };
                    match run(mode, &q, case) {
                        _ if f.pasted && f.rest.is_empty() => as_path(),
                        none @ ((_, _, _, Some(_)) | (_, _, 0, _)) if f.pasted => Some(as_path()).filter(|r| r.2 > 0).unwrap_or(none),
                        found => found,
                    }
                }
                (None, mode) => run(mode, &typed, None),
            };
            self.win.find_result = Some(FindResult { key: rkey, mode, hits, total, error });
        }
        let index = &self.model.files.names[&key];
        let Some(res) = self.win.find_result.as_ref() else { return };
        let (status, color) = match &res.error {
            Some(e) => (e.lines().last().unwrap_or(e).to_string(), theme::error()),
            None => (
                format!(
                    "{} {} \u{00b7} {} names{}{}",
                    res.total,
                    if res.total == 1 { "match" } else { "matches" },
                    index.entries.len(),
                    if index.truncated { " (first 20000)" } else { "" },
                    if res.total > res.hits.len() { " \u{00b7} first 500 shown" } else { "" }
                ) + if res.mode != res.key.3 { " \u{00b7} found as the path it is" } else { "" },
                theme::text_faint(),
            ),
        };
        ui.label(RichText::new(status).size(11.0).color(color));
        // Folders it could not read (no permission): their names not found,
        // said (they were left out with nothing said).
        if index.unread_n > 0 {
            let first: Vec<String> = index.unread.iter().map(|(rel, _)| if rel.is_empty() { ".".to_string() } else { rel.clone() }).collect();
            let more = index.unread_n.saturating_sub(first.len());
            let words = format!("could not read {} {}: {}{}", index.unread_n, if index.unread_n == 1 { "folder" } else { "folders" }, first.iter().take(3).cloned().collect::<Vec<_>>().join(", "), if index.unread_n > 3 { ", \u{2026}" } else { "" });
            let tip = index.unread.iter().map(|(rel, why)| format!("{}: {why}", if rel.is_empty() { "." } else { rel })).collect::<Vec<_>>().join("\n") + &if more > 0 { format!("\n\u{2026} and {more} more") } else { String::new() };
            ui.label(RichText::new(words).size(11.0).color(theme::warn())).on_hover_text(tip);
        }
        let selected = self.win.side.selected.clone();
        let mut select: Option<String> = None;
        let mut open: Option<(String, bool)> = None;
        let mut menu: Option<(String, bool, &'static str)> = None;
        if open_first {
            if let Some((i, _)) = res.hits.first() {
                let (rel, dir) = &index.entries[*i];
                open = Some((join(root, rel), *dir));
            }
        }
        let can_insert = self.pane_of(host).is_some();
        ScrollArea::vertical().id_salt("find-results").auto_shrink([false, false]).show_rows(ui, 22.0, res.hits.len(), |ui, range| {
            for (i, pos) in &res.hits[range] {
                let (rel, dir) = &index.entries[*i];
                let abs = join(root, rel);
                let shift = if full.is_some() { abs.chars().count() - rel.chars().count() } else { 0 };
                let shifted: Vec<usize>;
                let pos = if shift > 0 {
                    shifted = pos.iter().filter(|&&k| k >= shift).map(|k| k - shift).collect();
                    &shifted
                } else {
                    pos
                };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), Sense::click());
                let p = ui.painter();
                if selected.as_deref() == Some(abs.as_str()) {
                    p.rect_filled(rect, CornerRadius::same(4), theme::tint(theme::accent(), 45));
                } else if resp.hovered() {
                    p.rect_filled(rect, CornerRadius::same(4), theme::bg_hover());
                }
                icons::paint(p, egui::Rect::from_min_size(pos2(rect.left() + 4.0, rect.top() + 3.0), vec2(16.0, 16.0)), if *dir { Icon::Folder } else { Icon::File }, if *dir { theme::ansi(4) } else { theme::text_faint() });
                // Name first, then its folder; matched characters in the accent color.
                let chars: Vec<char> = rel.chars().collect();
                let name_at = chars.iter().rposition(|&c| c == '/').map(|k| k + 1).unwrap_or(0);
                let mut job = LayoutJob::default();
                let put = |job: &mut LayoutJob, range: std::ops::Range<usize>, base: Color32, size: f32| {
                    for (c, of) in weft_core::shown_chars(&chars[range.clone()]) {
                        let hit = (of.start + range.start..of.end + range.start).any(|k| pos.contains(&k));
                        let fmt = egui::TextFormat { font_id: FontId::proportional(size), color: if hit { theme::accent() } else { base }, underline: if hit { Stroke::new(1.0_f32, theme::accent()) } else { Stroke::NONE }, ..Default::default() };
                        job.append(&c.to_string(), 0.0, fmt);
                    }
                };
                put(&mut job, name_at..chars.len(), if *dir { theme::text() } else { theme::text_dim() }, 13.0);
                if name_at > 0 {
                    job.append("   ", 0.0, egui::TextFormat { font_id: FontId::proportional(11.0), ..Default::default() });
                    put(&mut job, 0..name_at - 1, theme::text_faint(), 11.0);
                }
                let galley = ui.fonts(|f| f.layout_job(job));
                ui.painter().with_clip_rect(rect).galley(pos2(rect.left() + 24.0, rect.center().y - galley.size().y / 2.0), galley, theme::text());
                if resp.clicked() {
                    select = Some(abs.clone());
                }
                if resp.double_clicked() {
                    open = Some((abs.clone(), *dir));
                }
                let (abs_m, dir_m) = (abs.clone(), *dir);
                resp.on_hover_text(if *dir { "double-click: show in the tree" } else { "double-click: open in editor" }).context_menu(|ui| {
                    for (label, act) in [("Open in editor", "open"), ("Show in the tree", "reveal"), ("Insert path at prompt", "insert"), ("Copy path", "copy")] {
                        // (Insert: into a terminal of this host only.)
                        let on = act != "insert" || can_insert;
                        if (act != "open" || !dir_m) && ui.add_enabled(on, egui::Button::new(label)).on_disabled_hover_text("no terminal of this host is the active one").clicked() {
                            menu = Some((abs_m.clone(), dir_m, act));
                            ui.close_menu();
                        }
                    }
                });
            }
        });
        if let Some(s) = select {
            self.win.side.selected = Some(s);
        }
        match open {
            Some((path, false)) => self.win.actions.push(Action::OpenFile(host.to_string(), path, 0)),
            Some((path, true)) => self.reveal(host, root, &path),
            None => {}
        }
        if let Some((path, dir, act)) = menu {
            match act {
                "open" => self.win.actions.push(Action::OpenFile(host.to_string(), path, 0)),
                "reveal" => self.reveal(host, root, &path),
                "insert" => {
                    if let Some(id) = self.pane_of(host) {
                        let q = self.quote_in(id, &path);
                        self.win.actions.push(Action::Send(id, format!("{q} ").into_bytes()));
                    }
                }
                _ => self.win.actions.push(Action::Copy(path)),
            }
            let _ = dir;
        }
    }

    /// Clear the filter and show `path` in the tree: its folders expanded, it selected.
    pub(in crate::ui_panels) fn reveal(&mut self, host: &str, root: &str, path: &str) {
        let rel = path.strip_prefix(root).unwrap_or(path).trim_start_matches('/');
        let mut acc = root.to_string();
        let parts: Vec<&str> = rel.split('/').filter(|p| !p.is_empty()).collect();
        let is_dir = self.model.files.names.get(&(host.to_string(), root.to_string())).and_then(|i| i.entries.iter().find(|e| e.0 == rel)).map(|e| e.1).unwrap_or(false);
        let n = if is_dir { parts.len() } else { parts.len().saturating_sub(1) };
        for part in &parts[..n] {
            acc = join(&acc, part);
            self.win.side.expanded.insert((host.to_string(), acc.clone()));
            self.win.actions.push(Action::ListDir(host.to_string(), acc.clone()));
        }
        self.win.side.selected = Some(path.to_string());
        self.win.side.reveal = Some((host.to_string(), path.to_string(), std::time::Instant::now()));
        self.win.side.filter.clear();
    }

    // ---- editor -----------------------------------------------------------------------
}

/// A path typed in the filter, not a name looked for: `/…`, `~`, `~/…`,
/// `C:\…` or `C:/…`, `\\server\…`, and the folder shown's `.`, `..`,
/// `./…`, `../…`.
fn typed_path(q: &str) -> Option<String> {
    let q = q.trim();
    let b = q.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\');
    let from = |p: &str| q == p || q.starts_with(&format!("{p}/")) || q.starts_with(&format!("{p}\\"));
    (q.starts_with('/') || from("~") || from(".") || from("..") || drive || q.starts_with("\\\\")).then(|| q.to_string())
}

/// A path typed in the filter, read with the match mode's rules first
/// (`find::path_parts`: `\.\.` in regex, `\[1\]` in glob are `..`, `[1]`),
/// then with Files': where it starts (a root `/`, `C:\`, `\\server`, or
/// `~`, `.`, `..`; the folder shown for `works/a/`), the folders after that
/// up to the mode's first pattern, and the name typed last. None: no path,
/// a name looked for (`main`, `.git`, `a|b/c`, a wildcard in text or fuzzy:
/// `sub/*.txt`).
#[derive(Debug, PartialEq)]
struct Typed {
    /// Its start: `/`, `C:/`, `//server/`, `~/`, `../` and on.
    anchor: String,
    /// A full path, not one in the folder shown.
    full: bool,
    /// Written as a Windows path is, with \ (`C:\`, `\\server`, `~\`).
    windows: bool,
    /// The anchor and the folders after it that are text: the folder to
    /// list.
    folder: String,
    /// The anchor and the folders after it with no pattern in them (a
    /// regex's `p .x.` matches `p (x)` too), and where what follows them
    /// begins in the filter: a full path's folder and pattern.
    plain: String,
    plain_at: usize,
    /// The name typed after that folder, as typed, its text (no pattern),
    /// whether a pattern of the mode is in it; None: what follows the
    /// folder spans folders (`../a/*/b`).
    last: Option<(String, Option<String>, bool)>,
    /// Where `last` begins in the filter.
    last_at: usize,
    /// The whole as a path, when no part is a pattern only.
    lit: Option<String>,
}

fn read_typed(q: &str, mode: MatchMode) -> Option<Typed> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    let b = q.as_bytes();
    let drive = b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && (b[2] == b'/' || b[2] == b'\\');
    let share = q.starts_with("\\\\");
    // (Written with \ as a Windows path is: `C:/` is written with /, its \
    // the mode's escapes.)
    let windows = drive && b[2] == b'\\' || share || ["~\\", ".\\", "..\\"].iter().any(|p| q.starts_with(p));
    let off = if share { 2 } else { 0 };
    let parts: Vec<find::PathPart> = find::path_parts(mode, &q[off..], windows)
        .into_iter()
        .map(|mut p| {
            p.start += off;
            p.end += off;
            p
        })
        .collect();
    let text = |i: usize| parts.get(i).and_then(|p| p.text.as_deref());
    let (mut anchor, mut k) = (String::new(), 0);
    if share {
        anchor = format!("//{}/", text(0)?);
        k = 1;
    } else if parts[0].sep && text(0) == Some("") {
        anchor.push('/');
        k = 1;
    } else if drive || text(0) == Some("~") {
        anchor = format!("{}/", text(0)?);
        k = 1;
    }
    while let Some(dots @ ("." | "..")) = text(k) {
        anchor.push_str(dots);
        anchor.push('/');
        k += 1;
    }
    let full = !anchor.is_empty();
    let mut plain = anchor.clone();
    let mut i = k;
    while let Some(p) = parts.get(i).filter(|p| p.sep && !p.pattern) {
        let Some(t) = &p.text else { break };
        plain.push_str(t);
        plain.push('/');
        i += 1;
    }
    // One in the folder shown: a folder typed first, no wildcard meant in
    // a mode that has none (no Windows name has * ?).
    if !full && (!parts[0].sep || text(0).is_none_or(str::is_empty) || matches!(mode, MatchMode::Text | MatchMode::Fuzzy) && q.contains(['*', '?'])) {
        return None;
    }
    let mut folder = anchor.clone();
    let mut j = k;
    while let Some(p) = parts.get(j).filter(|p| p.sep) {
        let Some(t) = &p.text else { break };
        folder.push_str(t);
        folder.push('/');
        j += 1;
    }
    let last = match parts.get(j) {
        None => Some((String::new(), Some(String::new()), false)),
        Some(p) if !p.sep => Some((q[p.start..].to_string(), p.text.clone(), p.pattern)),
        Some(_) => None,
    };
    let lit = match &last {
        Some((_, Some(t), _)) if j + 1 >= parts.len() => Some(format!("{folder}{t}")),
        _ => None,
    };
    let at = |i: usize| parts.get(i).map(|p| p.start).unwrap_or(q.len());
    Some(Typed { anchor, full, windows, folder, plain, plain_at: at(i), last, last_at: at(j), lit })
}

/// A path typed (`read_typed`), made full.
pub(in crate::ui_panels) struct TypedQuery {
    /// The path as it is (no part a pattern only), else as typed.
    lit: String,
    /// No part a pattern only: a path that may be there.
    whole: bool,
    /// Not so, with a Windows host's `\` in it: a path pasted (its `(x86)`
    /// as the mode reads it a pattern), also taken as it is.
    pasted: bool,
    /// The folders it names with no pattern in them, made whole, and what
    /// follows them as typed.
    base: String,
    rest: String,
    /// The folder to list (its start and the folders after it that are
    /// text, made whole), and what to look for in it (see `Typed`).
    folder: String,
    last: Option<(String, Option<String>, bool)>,
    last_at: usize,
    full: bool,
    /// Its folder is not under the folder shown.
    outside: bool,
}

/// A folder to list: no trailing `/` but a root's (`/`, `C:/`).
fn dir_of(p: &str) -> String {
    let d = p.trim_end_matches('/');
    if d.is_empty() || d.ends_with(':') {
        format!("{d}/")
    } else {
        d.to_string()
    }
}

/// The names that `query` matches in `mode` (best first in fuzzy), or
/// why it is no pattern of it.
fn matched(names: &[(String, bool)], mode: MatchMode, query: &str, case: Option<bool>) -> Result<Vec<(String, bool)>, String> {
    let m = find::Matcher::build(mode, query, find::Target::Path, case)?;
    Ok(find::search(&m, names, usize::MAX).0.into_iter().map(|(i, _)| names[i].clone()).collect())
}

/// A name written as a folder of a path typed in `mode`: what the mode
/// would read as a pattern escaped (`q \(y\)`), a regex's dot left (a
/// folder's dot is the dot).
fn folder_literal(mode: MatchMode, name: &str) -> String {
    name.chars().fold(String::new(), |mut out, c| {
        if mode.escapes() && (c == '\\' || mode.pattern_chars().contains(c) && c != '.') {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

/// The filter as typed up to its last folder (an escaping \ is none), to
/// go on into one from.
fn typed_head(q: &str, mode: MatchMode) -> &str {
    let esc = mode.escapes() && typed_path(q).is_none();
    let (mut end, mut cs) = (0, q.char_indices());
    while let Some((i, c)) = cs.next() {
        match c {
            '\\' if esc => {
                cs.next();
            }
            '/' | '\\' => end = i + 1,
            _ => {}
        }
    }
    &q[..end]
}

/// A full path in the folder shown (or it): matched among its names.
fn under(full: &str, root: &str, windows: bool) -> bool {
    let (f, r) = (tidy_path(full), tidy_path(root));
    let (f, r) = if windows { (f.to_lowercase(), r.to_lowercase()) } else { (f, r) };
    f == r || f.starts_with(&format!("{}/", r.trim_end_matches('/')))
}

/// A path with its `.` and `..` taken out and no trailing slash, its root
/// (`/`, `C:/`, `//server`) kept: `/a/./b/../c/` is `/a/c`; `..` past the
/// root stays at the root, as a shell's `cd`.
fn tidy_path(p: &str) -> String {
    let b = p.as_bytes();
    let (root, rest) = if b.len() >= 2 && b[1] == b':' {
        (format!("{}/", &p[..2]), p[2..].trim_start_matches('/'))
    } else if let Some(rest) = p.strip_prefix("//") {
        ("//".to_string(), rest)
    } else if let Some(rest) = p.strip_prefix('/') {
        ("/".to_string(), rest)
    } else {
        (String::new(), p)
    };
    let mut parts: Vec<&str> = Vec::new();
    for seg in rest.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                // (A share's server name is not a folder to leave.)
                if parts.len() > usize::from(root == "//") {
                    parts.pop();
                }
            }
            s => parts.push(s),
        }
    }
    format!("{root}{}", parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typed_path_is_tidied() {
        assert_eq!(tidy_path("/home/A/B/C/"), "/home/A/B/C");
        assert_eq!(tidy_path("/home/A/./B/../C"), "/home/A/C");
        assert_eq!(tidy_path("/home/../.."), "/");
        assert_eq!(tidy_path("/"), "/");
        assert_eq!(tidy_path("C:/Users/me/../you/"), "C:/Users/you");
        assert_eq!(tidy_path("C:/.."), "C:/");
        assert_eq!(tidy_path("//server/share/../.."), "//server");
        for q in ["/x", "~", "~/x", "..", "../x", ".", "./x", "..\\x", "C:\\x", "c:/x", "\\\\srv\\x"] {
            assert!(typed_path(q).is_some(), "{q}");
        }
        for q in ["main", "src/main", ".git", "..x", "~x", "C:x"] {
            assert!(typed_path(q).is_none(), "{q}");
        }
        // A path in the folder: a folder typed first, read as the mode does.
        let lit = |q: &str, mode| read_typed(q, mode).filter(|t| !t.full).and_then(|t| t.lit);
        for q in ["works/A/B", "Program Files (x86)/x", "C++/src/", "[2024]/a", "a$/b^"] {
            assert!(lit(q, MatchMode::Text).is_some() && lit(q, MatchMode::Fuzzy).is_some(), "{q}");
        }
        assert!(lit("Program Files (x86)/x", MatchMode::Glob).is_some() && lit("C++/src", MatchMode::Glob).is_some());
        assert!(lit("src/*.rs", MatchMode::Glob).is_none() && read_typed("[2024]/a", MatchMode::Glob).is_none());
        assert!(read_typed("a|b/c", MatchMode::Regex).is_none() && read_typed("C++/src", MatchMode::Regex).is_none());
        // Escaped as the mode does: the character itself; regex's \d a pattern.
        assert_eq!(lit("Program Files \\(x86\\)/x", MatchMode::Regex).as_deref(), Some("Program Files (x86)/x"));
        assert_eq!(lit("C\\+\\+/src/main\\.rs", MatchMode::Regex).as_deref(), Some("C++/src/main.rs"));
        assert_eq!(lit("\\[2024\\]/a", MatchMode::Glob).as_deref(), Some("[2024]/a"));
        assert!(read_typed("works\\d+/x", MatchMode::Regex).is_none() && lit("a/b\\", MatchMode::Regex).is_none());
        // A \ in text and fuzzy: a Windows path's.
        assert_eq!(lit("works\\A\\B", MatchMode::Fuzzy).as_deref(), Some("works/A/B"));
        assert!(read_typed("sub/*.txt", MatchMode::Fuzzy).is_none() && read_typed("main", MatchMode::Text).is_none() && read_typed(".git", MatchMode::Regex).is_none());
        // Its start, the folder to list, the name after it: `\.\.` in regex
        // is `..`, the pattern after the folders matched there.
        for q in ["\\.\\./notes/run/qid-(141|ab)-", "../notes/run/qid-(141|ab)-"] {
            let t = read_typed(q, MatchMode::Regex).unwrap();
            assert!(t.full && t.anchor == "../" && t.folder == "../notes/run/", "{q}: {t:?}");
            assert_eq!(t.last, Some(("qid-(141|ab)-".to_string(), None, true)), "{q}");
            assert_eq!(&q[t.last_at..], "qid-(141|ab)-");
        }
        // A full path's folder and pattern: the folders with no pattern in
        // them (a regex's `p .x.` matches `p (x)` too).
        let t = read_typed("/r/p .x.\\+/.*\\.txt$", MatchMode::Regex).unwrap();
        assert!(t.plain == "/r/" && t.folder == "/r/p .x.+/", "{t:?}");
        let t = read_typed("~/a/../b/*.rs", MatchMode::Glob).unwrap();
        assert!(t.plain == "~/a/../b/" && t.lit.is_none(), "{t:?}");
        // A Windows path: its \ before a dot a folder's end.
        let t = read_typed("C:\\Users\\me\\.ssh\\", MatchMode::Regex).unwrap();
        assert!(t.folder == "C:/Users/me/.ssh/" && t.lit.as_deref() == Some("C:/Users/me/.ssh/"), "{t:?}");
        assert_eq!(folder_literal(MatchMode::Regex, "a.b(1)"), "a.b\\(1\\)");
        assert_eq!(folder_literal(MatchMode::Glob, "[1]*"), "\\[1\\]\\*");
        let t = read_typed("~/.config/nvim/in", MatchMode::Regex).unwrap();
        assert!(t.anchor == "~/" && t.folder == "~/.config/nvim/" && t.lit.as_deref() == Some("~/.config/nvim/in"), "a regex's . the dot too: {t:?}");
        let t = read_typed("/a/*/b", MatchMode::Glob).unwrap();
        assert!(t.folder == "/a/" && t.last.is_none() && t.lit.is_none(), "past one folder: {t:?}");
        let t = read_typed("C:\\Users\\p \\(x\\)\\", MatchMode::Regex).unwrap();
        assert!(t.anchor == "C:/" && t.folder == "C:/Users/p (x)/" && t.last == Some((String::new(), Some(String::new()), false)), "{t:?}");
        let t = read_typed("\\\\srv\\share\\x", MatchMode::Text).unwrap();
        assert!(t.anchor == "//srv/" && t.lit.as_deref() == Some("//srv/share/x"), "{t:?}");
        // Going on into a folder from a path as it is: after the last folder typed.
        assert_eq!(typed_head("works\\A\\b", MatchMode::Fuzzy), "works\\A\\");
        assert_eq!(typed_head("C:\\x\\y", MatchMode::Regex), "C:\\x\\");
    }
}
