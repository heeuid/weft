//! Memos: Markdown files of weft's own, saved as they are typed.

use super::*;

/// A memo on disk, for the memo list.
#[derive(Clone)]
pub struct MemoInfo {
    pub path: String,
    pub title: String,
    /// The line after the title.
    pub preview: String,
    /// Last change, unix seconds.
    pub modified: f64,
    /// All of it: a memo is found by any of its text. (Shared: the list
    /// is handed out at every frame.)
    pub text: std::sync::Arc<str>,
}

/// What was clicked in the memo list.
pub enum MemoPick {
    Open(String),
    Delete(String),
}

/// A memo's tab name: its first line without markdown marks.
pub fn memo_title(text: &str) -> String {
    const MAX: usize = 24;
    let line = text.lines().map(|l| l.trim_start_matches(|c: char| "#>-*+".contains(c) || c.is_whitespace()).trim_end()).find(|l| !l.is_empty()).unwrap_or("");
    if line.is_empty() {
        return "new memo".into();
    }
    let short: String = line.chars().take(MAX).collect();
    if line.chars().count() > MAX { format!("{short}…") } else { short }
}

/// The memos in `dir` (*.md), newest first.
pub fn read_memos(dir: &str) -> Vec<MemoInfo> {
    let mut list: Vec<MemoInfo> = std::fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .filter(|e| e.file_name().to_string_lossy().ends_with(".md"))
                .filter_map(|e| {
                    let path = e.path().display().to_string().replace('\\', "/");
                    let modified = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs_f64();
                    let text = std::fs::read_to_string(&path).unwrap_or_default();
                    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty());
                    let title = memo_title(lines.next().unwrap_or(""));
                    let preview: String = lines.next().unwrap_or("").chars().take(80).collect();
                    Some(MemoInfo { path, title, preview, modified, text: text.into() })
                })
                .collect()
        })
        .unwrap_or_default();
    list.sort_by(|a, b| b.modified.total_cmp(&a.modified));
    list
}

impl App {
    /// The memo folder, '/'-separated like every editor path.
    pub fn memo_dir(&self) -> String {
        self.model.data.path("memos").display().to_string().replace('\\', "/")
    }

    pub fn is_memo(&self, f: &Document) -> bool {
        f.host == "local" && f.path.starts_with(&format!("{}/", self.memo_dir()))
    }

    /// A new empty memo (memo-N.md), opened with the keyboard in it.
    pub fn new_memo(&mut self) {
        let dir = self.memo_dir();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            self.toast(format!("memo folder: {e}"), ToastKind::Error);
            return;
        }
        let path = (1..).map(|n| format!("{dir}/memo-{n}.md")).find(|p| !std::path::Path::new(p).exists()).unwrap();
        if let Err(e) = std::fs::write(&path, "") {
            self.toast(format!("new memo: {e}"), ToastKind::Error);
            return;
        }
        self.forget_memo_listing();
        self.push_doc_tab(Document::new("local", &path)).rich = true;
        self.show_region(Region::Editor);
        self.win.focus_term = false;
        let id = self.editor_id(self.win.editor.active);
        self.model.ctx.memory_mut(|m| m.request_focus(id));
    }

    /// Write changed memos now. Memos have no Save step: they are written
    /// shortly after a change, when closed, and when weft exits.
    pub fn flush_memos(&mut self) {
        self.model.memos.edited = None;
        let dir = format!("{}/", self.memo_dir());
        let mut failed = Vec::new();
        for (_, f) in self.model.docs.iter_mut().filter(|(_, f)| f.dirty && f.host == "local" && f.path.starts_with(&dir)) {
            match std::fs::write(&f.path, &f.text) {
                Ok(()) => {
                    f.dirty = false;
                    f.saved_at = Some(Instant::now());
                    // Remember the time of this write: with the old one, a later
                    // save took the memo for changed elsewhere and asked to overwrite.
                    if let Ok(md) = std::fs::metadata(&f.path) {
                        f.mtime = Some(crate::host::mtime_of(&md));
                    }
                    f.conflict = false;
                    f.memo_failed = false;
                }
                // Said once (the next try comes in 0.7 s, and again), in
                // the window typed in; kept unsaved, so closing it asks.
                Err(e) => {
                    if !f.memo_failed {
                        failed.push(format!("{}: {e}", f.path));
                    }
                    f.memo_failed = true;
                }
            }
        }
        for e in failed {
            self.notify(format!("memo not saved — {e} (it stays open: closing it asks first)"), ToastKind::Error);
        }
    }

    /// Called every frame: a changed memo is written within DELAY.
    pub(super) fn autosave_memos(&mut self) {
        const DELAY: Duration = Duration::from_millis(700);
        if !self.model.docs.iter().any(|(_, f)| f.dirty && self.is_memo(f)) {
            self.model.memos.edited = None;
            return;
        }
        let since = *self.model.memos.edited.get_or_insert_with(Instant::now);
        if since.elapsed() >= DELAY {
            self.flush_memos();
        } else {
            self.model.ctx.request_repaint_after(DELAY - since.elapsed());
        }
    }

    /// The Files panel lists the memo folder afresh after a memo comes or goes.
    pub(super) fn forget_memo_listing(&mut self) {
        let key = ("local".to_string(), self.memo_dir());
        if self.model.files.listed.remove(&key).is_some() {
            self.list_dir(&key.0, &key.1);
        }
    }

    /// The memos on disk, newest first (re-read at most once a second).
    pub fn memos(&mut self) -> Vec<MemoInfo> {
        if let Some((at, list)) = &self.model.memos.cache {
            if at.elapsed() < Duration::from_secs(1) {
                return list.clone();
            }
        }
        let list = read_memos(&self.memo_dir());
        self.model.memos.cache = Some((Instant::now(), list.clone()));
        list
    }

    /// Delete a memo file, closing its tab if open.
    pub fn delete_memo_file(&mut self, path: &str) {
        if let Some(i) = self.win.editor.tabs.iter().position(|t| self.model.docs[t.doc].host == "local" && self.model.docs[t.doc].path == path) {
            self.delete_memo(i);
        } else {
            let removed = std::fs::remove_file(path);
            self.forget_memo_listing();
            match removed {
                Ok(()) => self.toast(format!("deleted {}", path.rsplit('/').next().unwrap_or(path)), ToastKind::Info),
                Err(e) => self.toast(format!("{path}: not deleted: {e}"), ToastKind::Error),
            }
        }
        self.model.memos.cache = None;
    }

    /// Delete a memo's file and close its tab.
    pub fn delete_memo(&mut self, idx: usize) {
        let Some(id) = self.win.editor.tabs.get(idx).map(|t| t.doc) else { return };
        if !self.is_memo(&self.model.docs[id]) {
            return;
        }
        let path = self.model.docs[id].path.clone();
        // Not deleted (held open elsewhere, no right to): said, and its
        // tab kept (closing it would look like a delete).
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => {
                self.toast(format!("{path}: not deleted: {e}"), ToastKind::Error);
                return;
            }
        }
        self.close_doc(id);
        self.forget_memo_listing();
        self.toast(format!("deleted {}", path.rsplit('/').next().unwrap_or(&path)), ToastKind::Info);
    }
}
