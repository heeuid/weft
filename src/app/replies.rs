//! What the agents are asked, and their answers.

use super::*;

impl Pending {
    /// How long its answer may take (docs/architecture.md 0.4); past it, the
    /// request fails in the window that asked, as if its agent were gone.
    /// None: what was started to take as long as it takes (a git command,
    /// a search, a copy of a tree, a language server's), which ends with
    /// its connection when that is gone (ssh's keepalive).
    pub fn deadline(&self) -> Option<Duration> {
        let secs = match self {
            Pending::GitDone { .. } | Pending::Grep(_) | Pending::FileOp { .. } | Pending::Lsp(_) | Pending::Xfer { step: crate::transfer::Step::Walk, .. } => return None,
            // A whole file over a slow link, a big tree or work tree.
            Pending::Open { .. } | Pending::Save { .. } | Pending::Tree { .. } | Pending::GitStatus { .. } | Pending::Xfer { .. } => 120,
            // (Several at once are opened one after another.)
            Pending::GitLog { .. } | Pending::DiffDoc { .. } | Pending::TermOpen { .. } => 60,
            _ => 30,
        };
        Some(Duration::from_secs(secs))
    }

    /// Only for the view of the window that asked (a search's results, a
    /// history, a diff): dropped when that window is gone.
    pub fn for_window_only(&self) -> bool {
        matches!(
            self,
            Pending::Procs | Pending::Grep(_) | Pending::GrepStop | Pending::DiffDoc { .. } | Pending::GitDetails { .. } | Pending::GitLog { .. } | Pending::GitRefs { .. } | Pending::GitLastMessage { .. } | Pending::Lsp(crate::lsp_app::Asked::Lines { .. })
        )
    }
}

pub enum Pending {
    /// An editor file's time on disk (is it still the one opened?).
    EditorStat { path: String, generation: u64 },
    /// A terminal held on its host, opened (held.rs).
    TermOpen { pane: usize, sid: u64 },
    /// The shells a host holds; one of them ended (the list again).
    TermList,
    HeldEnded,
    /// One of those ended before weft closes.
    HeldQuit { pane: usize },
    /// Asked for, whatever came of it (the log has it).
    Told,
    /// A path typed in the Files filter (crate::app::GoTo).
    GoTo { path: String },
    List { path: String },
    /// git: the work tree a folder is in; its state; a command of ours;
    /// a file's diff (crate::gitui).
    GitRoot { dir: String },
    GitStatus { top: String },
    GitDone { top: String, what: String },
    /// A diff tab's diff (crate::diffview), by its id.
    DiffDoc { id: u64, asking: u64 },
    /// The names in a work tree's git folder: a merge, a rebase in progress.
    GitUnderway { top: String },
    /// The names in its rebase-apply folder (git am or a rebase), with the
    /// git folder's.
    GitUnderwayApply { top: String, names: Vec<String> },
    /// A page of a work tree's log (crate::gitlog_ui), by its asking.
    GitLog { top: String, asking: u64 },
    /// A commit in the Git tab's History told whole (crate::gitlog_ui),
    /// for which commit and path searched.
    GitDetails { top: String, want: (String, Vec<String>) },
    /// The branches and tags a work tree's log may show.
    GitRefs { top: String, asking: u64 },
    /// The last commit's message (Amend ticked).
    GitLastMessage { top: String },
    /// The Branches section's refs, its stashes.
    GitRefList { top: String, asking: u64 },
    GitStashList { top: String, asking: u64 },
    /// The stashes read again just before a pop or drop of this one.
    GitStashThen { top: String, hash: String, pop: bool },
    /// A Files widget's folder (wls), listed for it.
    WidgetFiles { pane: usize, id: String },
    Open { path: String, line: usize },
    Save { path: String },
    Complete { pane: usize },
    Procs,
    Sys,
    /// The search of that number.
    Grep(u64),
    /// Stop asked of a search (nothing to do with its answer: the search's
    /// own comes, with what it found).
    GrepStop,
    Kill,
    Tree { root: String, shown: (bool, bool) },
    Cwd { pane: usize },
    /// A file transfer's request (see transfer.rs).
    Xfer { t: u64, step: crate::transfer::Step },
    /// The serial ports of a host, for the Serial console dialog.
    SerialPorts { host: String },
    /// A file operation asked from Files (fileops.rs): what to say when it
    /// is done, the folders to list again, and what was renamed to what.
    FileOp { done: String, refresh: Vec<String>, renamed: Option<(String, String)> },
    /// A language server's request of the agent (crate::lsp_app).
    Lsp(crate::lsp_app::Asked),
}

impl App {
    pub fn request(&mut self, host: &str, req: weft_core::agent::Op, pending: Pending) {
        self.ensure_conn(host);
        let id = self.model.conns.get_mut(host).unwrap().request(req);
        self.model.pending.insert((host.to_string(), id), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: self.win.win_no }, what: pending });
    }

    /// Requests past their deadline fail now, in the window that asked,
    /// the way those of an agent that is gone do: a folder stops "loading",
    /// a save says it failed (the file stays unsaved) instead of waiting
    /// for good on a stuck disk or agent.
    pub(super) fn fail_overdue(&mut self) {
        let now = Instant::now();
        let mut overdue = Vec::new();
        let mut next: Option<Duration> = None;
        for (k, r) in &self.model.pending {
            let Some(limit) = r.what.deadline() else { continue };
            let gone = now.saturating_duration_since(r.sent);
            if gone >= limit {
                overdue.push((k.clone(), limit.as_secs()));
            } else {
                next = Some(next.map_or(limit - gone, |n| n.min(limit - gone)));
            }
        }
        overdue.sort();
        for ((host, id), secs) in overdue {
            self.model.data.log(&format!("request {id} [{host}]: no answer in {secs} s, failed"));
            self.model.overdue.insert((host.clone(), id));
            self.handle_response(&host, json!({"id": id, "ok": false, "error": format!("no answer in {secs} s")}));
        }
        // Idle, nothing else draws a frame: one comes at the next deadline.
        if let Some(n) = next {
            self.model.ctx.request_repaint_after(n + Duration::from_millis(50));
        }
    }

    /// An agent's answer, handled in the window that asked; that window
    /// closed: what it brings for all is kept, what was only for its view
    /// is not (docs/architecture.md 0.3).
    pub(super) fn handle_response(&mut self, host: &str, r: Value) {
        let Some(id) = r.get("id").and_then(|v| v.as_u64()) else { return };
        // A search's lines as found: shown in the window that asked, its
        // answer still to come.
        if r.get("partial") == Some(&Value::Bool(true)) {
            if let Some(crate::model::Request { origin, what: Pending::Grep(job), .. }) = self.model.pending.get(&(host.to_string(), id)) {
                let (win, job) = (origin.win, *job);
                if self.has_window(win) {
                    self.in_window(win, |a| a.grep_found(job, r));
                }
            }
            return;
        }
        let Some(crate::model::Request { origin, what, .. }) = self.model.pending.remove(&(host.to_string(), id)) else {
            // Failed already for want of it (fail_overdue): its answer is
            // only told to the log (the agent's has it whole).
            if self.model.overdue.remove(&(host.to_string(), id)) {
                let ok = r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
                let err = r.get("error").and_then(|v| v.as_str()).map(|e| format!(": {e}")).unwrap_or_default();
                self.model.data.log(&format!("request {id} [{host}]: answered after its deadline (ok: {ok}{err})"));
            }
            return;
        };
        if self.has_window(origin.win) {
            self.in_window(origin.win, |a| a.on_reply(host, what, r));
        } else if !what.for_window_only() {
            self.on_reply(host, what, r);
        }
    }

    /// An answer to request `pending`, in App's window (the one that asked).
    pub(super) fn on_reply(&mut self, host: &str, pending: Pending, r: Value) {
        let ok = r.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
        let err = r.get("error").and_then(|v| v.as_str()).unwrap_or("error").to_string();
        match pending {
            Pending::Xfer { t, step } => self.on_transfer(t, step, ok, &r, err),
            Pending::TermOpen { pane, sid } => self.on_held_open(pane, sid, ok, &r, err),
            Pending::Told => {}
            Pending::HeldEnded => self.list_held(host),
            Pending::HeldQuit { pane } => self.on_held_quit(pane, ok, err),
            Pending::TermList => self.on_held_list(host, ok, &r, err),
            Pending::WidgetFiles { pane, id } => self.on_widget_files(host, pane, id, ok, &r, err),
            Pending::DiffDoc { id, asking } => self.on_diff(id, asking, ok, &r, err),
            Pending::Lsp(asked) => self.on_lsp_reply(host, asked, ok, &r, err),
            Pending::GitLog { top, asking } => self.on_git_log(host, top, asking, ok, &r, err),
            Pending::GitDetails { top, want } => self.on_git_details(host, top, want, ok, &r, err),
            Pending::GitRefs { top, asking } => self.on_git_refs(host, top, asking, ok, &r),
            Pending::GitLastMessage { top } => self.on_git_last_message(host, top, ok, &r),
            Pending::GitRefList { top, asking } => self.on_git_ref_list(host, top, asking, false, ok, &r, err),
            Pending::GitStashList { top, asking } => self.on_git_ref_list(host, top, asking, true, ok, &r, err),
            Pending::GitStashThen { top, hash, pop } => self.on_git_stash_then(host, top, hash, pop, ok, &r),
            p @ (Pending::GitRoot { .. } | Pending::GitStatus { .. } | Pending::GitDone { .. } | Pending::GitUnderway { .. } | Pending::GitUnderwayApply { .. }) => self.on_git(host, p, ok, &r, err),
            Pending::SerialPorts { host } => {
                if let Some(d) = self.win.serial_dialog.as_mut().filter(|d| d.host == host) {
                    d.ports = Some(if ok { Ok(crate::serial_ui::parse_ports(&r)) } else { Err(err) });
                }
            }
            Pending::List { path } => self.on_list(host, path, ok, &r, err),
            Pending::GoTo { path } => self.on_go_to(host, path, ok, &r, err),
            Pending::EditorStat { path, generation } => self.on_editor_stat(host, path, generation, ok, &r),
            Pending::Open { path, line } => self.on_open(host, path, line, ok, &r, err),
            Pending::Save { path } => self.on_save(host, path, ok, &r, err),
            Pending::Complete { pane } => self.on_complete(pane, ok, &r),
            Pending::Procs => {
                // A late answer from the host shown before: its pids are
                // not this host's (Kill would end the wrong process).
                if host != self.win.side.procs_host {
                    return;
                }
                self.win.side.procs_at = Some(Instant::now());
                self.win.side.procs = Some(if ok { Ok(r["procs"].as_array().cloned().unwrap_or_default()) } else { Err(err) });
            }
            Pending::Sys => {
                if ok {
                    self.model.sys.insert(host.into(), r);
                }
            }
            Pending::GrepStop => {}
            Pending::Grep(job) => self.on_grep(job, ok, r, err),
            Pending::Tree { root, shown } => self.on_tree(host, root, shown, ok, &r, err),
            Pending::Cwd { pane } => {
                if let (true, Some(cwd), Some(p)) = (ok, r["cwd"].as_str(), self.model.panes.get_mut(&pane)) {
                    p.term.set_cwd_from_process(cwd.to_string());
                    let events = std::mem::take(&mut p.term.events);
                    for e in events {
                        self.handle_term_event(pane, e);
                    }
                }
            }
            Pending::FileOp { done, refresh, renamed } => self.on_file_op(host, done, refresh, renamed, ok, err),
            Pending::Kill => {
                if ok {
                    self.toast(format!("signal sent to {}", r["pid"]), ToastKind::Ok);
                    self.win.actions.push(Action::Procs);
                } else {
                    self.toast(format!("kill failed: {err}"), ToastKind::Error);
                }
            }
        }
    }

    /// `wls`'s folder, listed by the agent.
    fn on_widget_files(&mut self, host: &str, pane: usize, id: String, ok: bool, r: &Value, err: String) {
        if !ok {
            self.model.data.log(&format!("pane {pane} [{host}]: wls: {err}"));
            return;
        }
        let entries = widget_entries(r);
        if let Some(w) = self.model.panes.get_mut(&pane).and_then(|p| p.widgets.iter_mut().find(|w| w.id == id)) {
            w.kind = WidgetKind::Files { dir: r["path"].as_str().unwrap_or("").into(), entries };
        }
    }

    /// A folder listed.
    fn on_list(&mut self, host: &str, path: String, ok: bool, r: &Value, err: String) {
        self.model.files.listing.remove(&(host.to_string(), path.clone()));
        if !ok {
            self.model.files.listed.insert((host.into(), path), DirListing { entries: Vec::new(), at: Instant::now(), error: Some(err) });
            return;
        }
        let mut entries: Vec<DirEntry> = r["entries"]
            .as_array()
            .map(|a| {
                a.iter()
                    .map(|e| DirEntry {
                        name: e["n"].as_str().unwrap_or("").into(),
                        dir: e["d"].as_bool().unwrap_or(false),
                        link: e["l"].as_bool().unwrap_or(false),
                        size: e["s"].as_u64().unwrap_or(0),
                    })
                    .collect()
            })
            .unwrap_or_default();
        entries.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        self.model.files.listed.insert((host.into(), path), DirListing { entries, at: Instant::now(), error: None });
    }

    /// Is there what was typed in the Files filter?
    fn on_go_to(&mut self, host: &str, path: String, ok: bool, r: &Value, err: String) {
        let Some(g) = self.win.side.goto.as_mut().filter(|g| g.host == host && g.path == path) else { return };
        g.seen = if !ok {
            GoToSeen::Failed(err.to_string())
        } else if r["exists"].as_bool() == Some(true) {
            GoToSeen::There(r["dir"].as_bool().unwrap_or(false), r["path"].as_str().filter(|p| !p.is_empty()).unwrap_or(&path).to_string())
        } else {
            GoToSeen::Missing
        };
        if g.go {
            self.go_to_typed();
        }
    }

    /// An open file looked at on disk: changed or gone meanwhile?
    fn on_editor_stat(&mut self, host: &str, path: String, generation: u64, ok: bool, r: &Value) {
        let Some(f) = self.model.docs.find(host, |p| p == path).map(|id| &mut self.model.docs[id]) else { return };
        // Asked before a read or a save of its own: not about it.
        if !ok || generation != f.disk_gen || f.loading || f.saving {
            return;
        }
        f.outdated = if !r["exists"].as_bool().unwrap_or(true) {
            Some(Outdated::Gone)
        } else {
            match (r["mtime"].as_f64(), f.mtime) {
                (Some(disk), Some(mine)) if (disk - mine).abs() > 0.001 => Some(Outdated::Changed),
                _ => None,
            }
        };
    }

    /// A file read, for the editor.
    fn on_open(&mut self, host: &str, path: String, line: usize, ok: bool, r: &Value, err: String) {
        let Some(id) = self.model.docs.find(host, |p| p == path) else { return };
        let f = &mut self.model.docs[id];
        f.loading = false;
        f.outdated = None;
        f.disk_gen += 1;
        // A folder, told so by the agent: shown in Files.
        let is_dir = r.get("is_dir").and_then(|v| v.as_bool()).unwrap_or(false);
        if !ok || is_dir {
            if is_dir {
                self.close_doc(id);
                self.show_region(Region::Side);
                self.win.side.tab = SideTab::Files;
                self.set_root(host, &path);
            } else {
                f.error = Some(err);
            }
            return;
        }
        f.mtime = r["mtime"].as_f64();
        f.dirty = false;
        f.error = None;
        if let Some(t) = r["text"].as_str() {
            f.text = t.to_string();
            f.binary = false;
            f.bytes = None;
        } else {
            use base64::Engine;
            f.bytes = r["b64"].as_str().and_then(|b| base64::engine::general_purpose::STANDARD.decode(b).ok()).map(std::sync::Arc::new);
            f.binary = true;
            f.text = format!("binary file, {} bytes — not editable", r["size"].as_u64().unwrap_or(0));
        }
        if line > 0 {
            for t in self.win.editor.tabs.iter_mut().filter(|t| t.doc == id) {
                t.goto = Some(line);
            }
        }
    }

    /// A file written.
    fn on_save(&mut self, host: &str, path: String, ok: bool, r: &Value, err: String) {
        // settings.json saved in the editor: applied at once (the
        // timed save reads it first).
        if ok && host == "local" && path.replace('\\', "/") == self.model.data.path("settings.json").display().to_string().replace('\\', "/") {
            self.model.prefs.checked = Instant::now().checked_sub(Duration::from_secs(5)).unwrap_or(self.model.prefs.checked);
        }
        let Some(f) = self.model.docs.find(host, |p| p == path).map(|id| &mut self.model.docs[id]) else {
            // Its tab closed meanwhile (no question asked, or "Close
            // anyway"): a failure is still said, not dropped.
            if !ok {
                self.toast(format!("{path}: not saved: {err} (its tab was closed: what it had is gone)"), ToastKind::Error);
            } else if r["conflict"].as_bool().unwrap_or(false) {
                self.toast(format!("{path}: not saved: changed on disk meanwhile (its tab was closed: what it had is gone)"), ToastKind::Error);
            }
            return;
        };
        f.saving = false;
        if !ok {
            self.toast(format!("save failed: {err}"), ToastKind::Error);
        } else if r["conflict"].as_bool().unwrap_or(false) {
            f.conflict = true;
        } else {
            // On disk is what was sent. Typed since (the answer
            // takes a moment: the write waits its turn): still
            // unsaved, and not marked "saved".
            let same = f.saving_of.take().is_none_or(|sent| sent == text_hash(&f.text));
            f.dirty = !same;
            f.mtime = r["mtime"].as_f64();
            f.outdated = None;
            f.disk_gen += 1;
            // Said quietly in the editor's toolbar ("✓ saved"), not a toast.
            if same {
                f.saved_at = Some(Instant::now());
            }
            self.lsp_saved(host, &path);
        }
    }

    /// The composer's path: what it may go on as.
    fn on_complete(&mut self, pane: usize, ok: bool, r: &Value) {
        let Some(p) = self.model.panes.get_mut(&pane) else { return };
        let Some(c) = p.composer.as_mut() else { return };
        c.pending = false;
        if ok {
            c.cands = r["names"].as_array().map(|a| a.iter().filter_map(|n| n.as_str().map(String::from)).collect()).unwrap_or_default();
            c.cand_idx = usize::MAX;
            apply_completion(c);
        }
    }

    /// A search in files ended.
    fn on_grep(&mut self, job: u64, ok: bool, r: Value, err: String) {
        if job != self.win.side.grep_job {
            return;
        }
        self.win.side.grep_busy = false;
        self.win.side.grep_on = None;
        if ok {
            let mut r = r;
            if let Some(hits) = r["hits"].as_array_mut() {
                if self.grep_keep(hits) {
                    r["truncated"] = json!(true);
                }
            }
            self.win.side.grep = Some(r);
        } else {
            // Under the field, where it was asked (a host's rg that
            // reads a regex otherwise, a folder gone); what it found
            // before, kept, said so.
            self.win.side.grep_err = Some(format!("search failed: {err}"));
            if let Some(g) = self.win.side.grep.as_mut().filter(|g| g["partial"] == true) {
                g["partial"] = Value::Null;
                g["failed"] = json!(true);
            }
        }
    }

    /// Every name under a folder, for the Files filter.
    fn on_tree(&mut self, host: &str, root: String, shown: (bool, bool), ok: bool, r: &Value, err: String) {
        self.model.files.naming.remove(&(host.to_string(), root.clone()));
        if ok {
            let mut entries: Vec<(String, bool)> = r["entries"]
                .as_array()
                .map(|a| a.iter().filter_map(|e| Some((e[0].as_str()?.to_string(), e[1].as_bool().unwrap_or(false)))).collect())
                .unwrap_or_default();
            entries.sort();
            let generation = self.model.files.names.values().map(|i| i.generation).max().unwrap_or(0) + 1;
            let truncated = r["truncated"].as_bool().unwrap_or(false);
            let full = entries.iter().map(|(rel, d)| (join(&root, rel), *d)).collect();
            let unread: Vec<(String, String)> = r["unread"].as_array().into_iter().flatten().filter_map(|u| Some((u[0].as_str()?.to_string(), u[1].as_str().unwrap_or("").to_string()))).collect();
            let unread_n = r["unread_n"].as_u64().map_or(unread.len(), |n| n as usize);
            self.model.files.names.insert((host.to_string(), root), FindIndex { full, entries, truncated, unread, unread_n, at: Instant::now(), generation, shown });
        } else {
            self.toast(format!("file filter: {err}"), ToastKind::Error);
        }
    }

    /// A file made, renamed, deleted or copied.
    fn on_file_op(&mut self, host: &str, done: String, refresh: Vec<String>, renamed: Option<(String, String)>, ok: bool, err: String) {
        if ok {
            self.toast(done, ToastKind::Ok);
            if let Some((from, to)) = renamed {
                self.file_renamed(host, &from, &to);
            }
            for dir in refresh {
                self.model.files.listing.remove(&(host.to_string(), dir.clone()));
                self.list_dir(host, &dir);
            }
        } else {
            self.toast(err, ToastKind::Error);
        }
    }
}
