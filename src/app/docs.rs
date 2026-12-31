//! The files open in the editor: read, saved, closed, looked at on disk.

use super::*;

/// The text field of editor tab `idx` (showing `path`) of window `win_no`
/// (`App::editor_id`).
pub fn editor_id(win_no: u64, idx: usize, path: &str) -> egui::Id {
    egui::Id::new(("editor", win_no, idx, path))
}

/// A file's content as weft has it: the app's, one for every tab of any
/// window showing it (docs/architecture.md 0.1.1). In `model.docs`.
pub struct Document {
    pub host: String,
    pub path: String,
    pub text: String,
    pub dirty: bool,
    pub mtime: Option<f64>,
    /// Changed or gone on disk since it was opened or saved (asked every
    /// couple of seconds while shown: check_editor_on_disk).
    pub outdated: Option<Outdated>,
    /// When its file on disk was last asked about; which read or save it
    /// was asked after (an answer from before one is not about it).
    pub disk_asked: Option<Instant>,
    pub disk_gen: u64,
    pub binary: bool,
    /// Not a file (a scratch text, a diff tab's place): its tab's own,
    /// never shared, never found by opening a file.
    pub scratch: bool,
    pub loading: bool,
    pub saving: bool,
    /// What is being saved (a hash of the text sent): the answer makes the
    /// file clean only if nothing was typed since.
    pub saving_of: Option<u64>,
    pub conflict: bool,
    /// When it was last saved (a moment of "✓").
    pub saved_at: Option<Instant>,
    /// A memo whose last write failed: unsaved like any file (its tab asks
    /// before it closes), not "saved by itself".
    pub memo_failed: bool,
    pub error: Option<String>,
    /// Raw bytes of a non-text file (images are shown, not edited).
    pub bytes: Option<std::sync::Arc<Vec<u8>>>,
}

impl Document {
    /// `path` of `host`, nothing in it yet.
    pub fn new(host: &str, path: &str) -> Document {
        Document {
            host: host.into(),
            path: path.into(),
            text: String::new(),
            dirty: false,
            mtime: None,
            outdated: None,
            disk_asked: None,
            disk_gen: 0,
            binary: false,
            scratch: false,
            loading: false,
            saving: false,
            saving_of: None,
            conflict: false,
            saved_at: None,
            memo_failed: false,
            error: None,
            bytes: None,
        }
    }
}

/// An editor tab: a window's view of a document (docs/architecture.md
/// 0.1.1). In `win.editor.tabs`.
pub struct EditorTab {
    /// The document shown (`model.docs`).
    pub doc: crate::model::DocId,
    pub goto: Option<usize>,
    /// Find bar matches (byte ranges) to paint, and the current one.
    pub marks: std::sync::Arc<Vec<(usize, usize)>>,
    pub mark_cur: Option<(usize, usize)>,
    /// Markdown shown rendered in place, an SVG as a picture (false: plain
    /// source).
    pub rich: bool,
    /// Read mode: selectable and copyable, not editable (markdown fully
    /// rendered, its markup never shown at the cursor).
    pub read: bool,
    /// When it was last copied with the Copy button (a moment of "✓").
    pub copied_at: Option<Instant>,
    pub image: crate::media::ImageState,
    pub pdf: crate::media::PdfState,
    pub svg: crate::svg::SvgState,
    /// A diff's tab (crate::diffview), not a file.
    pub diff: Option<Box<crate::diffview::DiffDoc>>,
    /// A tool panel's tab (Help, Settings…: tools.rs), not a file.
    pub tool: Option<crate::tools::Tool>,
}

impl EditorTab {
    /// A tab showing `doc`.
    pub fn new(doc: crate::model::DocId) -> EditorTab {
        EditorTab {
            doc,
            goto: None,
            marks: Default::default(),
            mark_cur: None,
            rich: false,
            read: false,
            copied_at: None,
            image: Default::default(),
            pdf: Default::default(),
            svg: Default::default(),
            diff: None,
            tool: None,
        }
    }
}

/// How a file open in the editor differs from its file on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outdated {
    Changed,
    Gone,
}

pub struct EditorState {
    pub tabs: Vec<EditorTab>,
    pub active: usize,
    pub visible: bool,
    /// The find / replace bar, while open (applies to the active file).
    pub find: Option<crate::editfind::FindBar>,
    /// A char range to select in the active file next (a find result).
    pub select: Option<(usize, usize)>,
}

/// A text's hash, to tell whether it is still the one that was saved.
pub fn text_hash(text: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

impl App {
    /// The editor tabs `which` closes around tab `at`, highest first.
    pub fn files_to_close(&self, at: usize, which: CloseWhich) -> Vec<usize> {
        let tabs = &self.win.editor.tabs;
        if which != CloseWhich::Kind {
            return tabs_to_close(tabs.len(), at, which);
        }
        let memo_dir = format!("{}/", self.memo_dir());
        let kind = |i: usize| crate::ui_panels::TabKind::of(&tabs[i], &self.model.docs[tabs[i].doc], &memo_dir);
        let Some(k) = (at < tabs.len()).then(|| kind(at)) else { return Vec::new() };
        (0..tabs.len()).rev().filter(|&i| kind(i) == k).collect()
    }

    /// Close editor files around tab `at` (tab context menu).
    pub fn close_files(&mut self, at: usize, which: CloseWhich) {
        let kept = self.win.editor.tabs.get(self.win.editor.active).map(|t| t.doc);
        let target = self.win.editor.tabs.get(at).map(|t| t.doc);
        self.flush_memos();
        let mut discarded = 0;
        let mut emptied = false;
        for i in self.files_to_close(at, which) {
            let id = self.win.editor.tabs.remove(i).doc;
            // Shown in another tab still (this window's or another's): kept.
            if self.doc_shown(id) {
                continue;
            }
            let Some(f) = self.model.docs.remove(id) else { continue };
            if f.dirty && !f.scratch {
                discarded += 1;
            }
            // A memo closed without anything in it is not kept.
            if self.is_memo(&f) && f.text.trim().is_empty() && std::fs::remove_file(&f.path).is_ok() {
                emptied = true;
            }
        }
        if emptied {
            self.forget_memo_listing();
        }
        if discarded > 0 {
            self.toast(format!("closed {discarded} file(s) with unsaved changes discarded"), ToastKind::Info);
        }
        // Stay on the right-clicked file when it is still open, else on the one before.
        let tabs = &self.win.editor.tabs;
        let find = |k: Option<crate::model::DocId>| k.and_then(|k| tabs.iter().position(|t| t.doc == k));
        self.win.editor.active = find(target).or(find(kept)).unwrap_or(self.win.editor.active).min(tabs.len().saturating_sub(1));
    }

    /// Open a file, at `line` (0: no place in it asked for).
    pub fn open_file(&mut self, host: &str, path: &str, line: usize) {
        self.show_region(Region::Editor);
        // (On a Windows drive a file is the same whatever its case or
        // slashes; not on a share as \\wsl$, Linux's.)
        let drive = self.host_windows(host) && path.as_bytes().get(1) == Some(&b':');
        let same = |p: &str| p == path || drive && p.replace('\\', "/").eq_ignore_ascii_case(&path.replace('\\', "/"));
        // Open already (in any window): this window shows the same document.
        if let Some(id) = self.model.docs.find(host, same) {
            match self.win.editor.tabs.iter().position(|t| t.doc == id) {
                Some(i) => self.front_tab(i),
                None => {
                    let mut t = EditorTab::new(id);
                    t.rich = crate::media::opens_rendered(path, line);
                    self.win.editor.tabs.push(t);
                    self.front_tab(self.win.editor.tabs.len() - 1);
                }
            }
            let t = &mut self.win.editor.tabs[self.win.editor.active];
            t.goto = Some(line.max(1));
            // A place in an SVG's source: shown there, not as a picture.
            t.rich &= crate::media::opens_rendered(path, line);
            return;
        }
        let mut d = Document::new(host, path);
        d.loading = true;
        let t = self.push_doc_tab(d);
        t.goto = Some(line.max(1));
        t.rich = crate::media::opens_rendered(path, line);
        self.request(host, Op::Read { path: path.into(), max: crate::media::read_limit(path) }, Pending::Open { path: path.into(), line });
    }

    pub fn open_scratch(&mut self, title: &str, text: String) {
        let mut d = Document::new("scratch", title);
        d.text = text;
        d.scratch = true;
        self.push_doc_tab(d);
        self.show_region(Region::Editor);
    }

    /// Document `d` added to the app's, shown in a new tab of this window
    /// (the active one).
    pub fn push_doc_tab(&mut self, d: Document) -> &mut EditorTab {
        let id = self.model.docs.add(d);
        self.win.editor.tabs.push(EditorTab::new(id));
        self.front_tab(self.win.editor.tabs.len() - 1);
        self.win.editor.tabs.last_mut().unwrap()
    }

    /// Is document `id` shown in a tab of any window?
    pub fn doc_shown(&self, id: crate::model::DocId) -> bool {
        std::iter::once(&self.win).chain(&self.others).any(|w| w.editor.tabs.iter().any(|t| t.doc == id))
    }

    /// Document `id` gone (its file deleted, a folder): its tabs closed in
    /// every window, without asking.
    pub fn close_doc(&mut self, id: crate::model::DocId) {
        for w in std::iter::once(&mut self.win).chain(&mut self.others) {
            let e = &mut w.editor;
            let before = e.tabs.iter().take(e.active).filter(|t| t.doc == id).count();
            e.tabs.retain(|t| t.doc != id);
            e.active = e.active.saturating_sub(before).min(e.tabs.len().saturating_sub(1));
        }
        self.model.docs.remove(id);
    }

    /// The documents no tab shows any more (their windows closed) let go of.
    pub fn drop_unused_docs(&mut self) {
        let shown: std::collections::HashSet<crate::model::DocId> = std::iter::once(&self.win).chain(&self.others).flat_map(|w| w.editor.tabs.iter().map(|t| t.doc)).collect();
        self.model.docs.retain(|id| shown.contains(&id));
    }

    /// Editor tab `idx`'s text field (its cursor, its undo): this window's
    /// own, another window showing the same document has its own.
    pub fn editor_id(&self, idx: usize) -> egui::Id {
        let path = self.win.editor.tabs.get(idx).map(|t| self.model.docs[t.doc].path.as_str()).unwrap_or_default();
        editor_id(self.win.win_no, idx, path)
    }

    /// The document of editor tab `idx` of this window.
    pub fn tab_doc(&self, idx: usize) -> Option<&Document> {
        self.win.editor.tabs.get(idx).map(|t| &self.model.docs[t.doc])
    }

    /// The document of editor tab `idx` of this window, to change.
    pub fn tab_doc_mut(&mut self, idx: usize) -> Option<&mut Document> {
        self.win.editor.tabs.get(idx).map(|t| &mut self.model.docs[t.doc])
    }

    pub fn save_file(&mut self, idx: usize, force: bool) {
        // Memos save themselves (Ctrl+S on one just does it now).
        if self.tab_doc(idx).is_some_and(|f| self.is_memo(f)) {
            self.flush_memos();
            return;
        }
        let Some(f) = self.tab_doc_mut(idx) else { return };
        if f.scratch || f.binary || f.loading {
            return;
        }
        f.saving = true;
        f.saving_of = Some(text_hash(&f.text));
        f.conflict = false;
        let req = Op::Write { path: f.path.clone(), text: f.text.clone(), expect_mtime: f.mtime, force };
        let (host, path) = (f.host.clone(), f.path.clone());
        self.request(&host, req, Pending::Save { path });
    }

    pub fn reload_file(&mut self, idx: usize) {
        let Some(f) = self.tab_doc_mut(idx) else { return };
        if f.scratch {
            return;
        }
        f.loading = true;
        f.conflict = false;
        f.disk_gen += 1;
        let (host, path) = (f.host.clone(), f.path.clone());
        self.request(&host, Op::Read { max: crate::media::read_limit(&path), path: path.clone() }, Pending::Open { path, line: 0 });
    }

    /// The file shown in the editor, asked about on disk every two seconds
    /// while the window is looked at (changed or deleted by another program:
    /// said above it). None of it while weft is not looked at.
    pub(super) fn check_editor_on_disk(&mut self) {
        const EVERY: Duration = Duration::from_secs(2);
        if !self.win.editor.visible || !self.model.ctx.input(|i| i.focused) {
            return;
        }
        let ctx = self.model.ctx.clone();
        let Some(f) = self.tab_doc_mut(self.win.editor.active) else { return };
        if f.scratch || f.loading || f.saving || f.mtime.is_none() {
            return;
        }
        ctx.request_repaint_after(EVERY);
        if f.disk_asked.is_some_and(|t| t.elapsed() < EVERY) {
            return;
        }
        f.disk_asked = Some(Instant::now());
        let (host, path, generation) = (f.host.clone(), f.path.clone(), f.disk_gen);
        self.request(&host, Op::Stat { path: path.clone() }, Pending::EditorStat { path, generation });
    }
}
