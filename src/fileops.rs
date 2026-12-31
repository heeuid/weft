//! Files: new folder, new file, rename, delete. Asked in a small dialog,
//! done by the host (this PC, or the remote agent), and the folder is
//! listed again.

use crate::app::*;
use crate::theme;
use crate::transfer::base_name;
use egui::{vec2, Key, Modifiers, RichText, TextEdit};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum FileOpKind {
    NewFolder,
    NewFile,
    Rename,
    Delete,
}

/// The dialog, while open.
pub struct FileOp {
    pub kind: FileOpKind,
    pub host: String,
    /// The folder to make it in (new folder / file), else the file or
    /// folder itself.
    pub path: String,
    /// Rename, delete: it is a folder.
    pub dir: bool,
    pub name: String,
    /// Put the keyboard in the name field next frame.
    pub focus: bool,
    /// Delete: for good, not to the trash (asked for in the dialog).
    pub for_good: bool,
    /// Delete: the others picked with it (Files' rows picked together).
    pub more: Vec<String>,
}

/// "/a/b" → "/a", "/a" → "/", "C:/x" → "C:/".
pub fn parent_of(path: &str) -> String {
    let p = path.trim_end_matches('/');
    match p.rsplit_once('/') {
        Some((dir, _)) if dir.is_empty() || dir.ends_with(':') => format!("{dir}/"),
        Some((dir, _)) => dir.to_string(),
        None => String::new(),
    }
}

pub fn join(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

/// Why this can't be a file's name (one path component), if it can't.
/// `windows`: the file is on a Windows disk, which reads some names as
/// something else (`a:b` is a stream of `a`, `name.` is `name`).
pub fn name_problem(name: &str, windows: bool) -> Option<&'static str> {
    let n = name.trim();
    if n.is_empty() {
        Some("type a name")
    } else if n == "." || n == ".." {
        Some("that is not a name")
    } else if n.contains(['/', '\\']) {
        Some("a name, not a path: no / or \\")
    } else if windows && n.contains(['<', '>', ':', '"', '|', '?', '*']) {
        Some("Windows takes none of < > : \" | ? * in a name")
    } else if windows && n.ends_with('.') {
        Some("Windows drops a dot at the end of a name")
    } else {
        None
    }
}

impl App {
    /// The trash a delete there goes to, by its name: this PC's (Windows'
    /// Recycle Bin, macOS' and the desktops' Trash), a remote Linux's or
    /// Mac's; none on a remote Windows (over ssh no one is asked about
    /// what its Recycle Bin will not take: it would go for good, unasked).
    /// (Tests delete for good: the trash is the user's.)
    fn trash_of(&self, host: &str) -> Option<&'static str> {
        if cfg!(test) {
            return None;
        }
        if self.profile(host).is_local() {
            return Some(if cfg!(windows) { "Recycle Bin" } else { "Trash" });
        }
        let platform = self.model.conns.get(host).and_then(|c| c.info.get("platform")).and_then(|p| p.as_str()).unwrap_or("");
        (!platform.starts_with("win")).then_some("Trash")
    }

    /// Delete several rows picked together: asked once for them all.
    pub fn ask_delete_many(&mut self, host: &str, paths: &[String]) {
        let Some((first, rest)) = paths.split_first() else { return };
        // Whether any of them is a folder (said in the question).
        let is_dir = |p: &String| self.model.files.listed.iter().any(|((h, d), l)| h == host && *d == parent_of(p) && l.entries.iter().any(|e| e.dir && join(d, &e.name) == *p));
        let dir = paths.iter().any(is_dir);
        self.ask_file_op(FileOpKind::Delete, host, first, dir);
        if let Some(op) = self.win.file_op.as_mut() {
            op.more = rest.to_vec();
        }
    }

    pub fn ask_file_op(&mut self, kind: FileOpKind, host: &str, path: &str, dir: bool) {
        let name = if kind == FileOpKind::Rename { base_name(path) } else { String::new() };
        self.win.file_op = Some(FileOp { kind, host: host.into(), path: path.into(), dir, name, focus: true, for_good: false, more: Vec::new() });
        // The dialog has the keyboard, not the shell.
        self.win.focus_term = false;
    }

    /// Ask the host to do it; the answer comes as a toast, and the folder
    /// is listed again.
    pub fn run_file_op(&mut self, op: &FileOp) {
        let name = op.name.trim().to_string();
        match op.kind {
            FileOpKind::NewFolder | FileOpKind::NewFile => {
                let path = join(&op.path, &name);
                let req = if op.kind == FileOpKind::NewFolder { weft_core::agent::Op::Mkdir { path } } else { weft_core::agent::Op::Create { path } };
                self.request(&op.host, req, Pending::FileOp { done: format!("created {name}"), refresh: vec![op.path.clone()], renamed: None });
            }
            FileOpKind::Rename => {
                let parent = parent_of(&op.path);
                let to = join(&parent, &name);
                if to == op.path {
                    return;
                }
                self.request(
                    &op.host,
                    weft_core::agent::Op::Rename { from: op.path.clone(), to: to.clone() },
                    Pending::FileOp { done: format!("renamed to {name}"), refresh: vec![parent], renamed: Some((op.path.clone(), to)) },
                );
            }
            FileOpKind::Delete => {
                let trash = self.trash_of(&op.host).filter(|_| !op.for_good);
                // It and the others picked with it, each its own request.
                for path in std::iter::once(&op.path).chain(&op.more) {
                    let name = base_name(path);
                    let done = match trash {
                        Some(bin) => format!("{name} moved to the {bin}"),
                        None => format!("deleted {name}"),
                    };
                    self.request(&op.host, weft_core::agent::Op::Delete { path: path.clone(), trash: trash.is_some() }, Pending::FileOp { done, refresh: vec![parent_of(path)], renamed: None });
                }
                self.win.side.picked.retain(|p| *p != op.path && !op.more.contains(p));
            }
        }
    }

    /// A file or folder got a new name: what was open or expanded under the
    /// old one follows.
    pub fn file_renamed(&mut self, host: &str, from: &str, to: &str) {
        let moved = |p: &str| -> Option<String> {
            if p == from {
                Some(to.to_string())
            } else {
                p.strip_prefix(from).filter(|rest| rest.starts_with('/')).map(|rest| format!("{to}{rest}"))
            }
        };
        // A save or a read on its way finds the file by its path.
        for ((h, _), req) in self.model.pending.iter_mut() {
            if let (true, Pending::Save { path } | Pending::Open { path, .. }) = (h == host, &mut req.what) {
                if let Some(p) = moved(path) {
                    *path = p;
                }
            }
        }
        for f in self.model.docs.iter_mut().map(|(_, d)| d).filter(|f| f.host == host) {
            if let Some(p) = moved(&f.path) {
                f.path = p;
            }
        }
        let open: Vec<(String, String)> = self.win.side.expanded.iter().filter(|(h, _)| h == host).cloned().collect();
        for key in open {
            if let Some(p) = moved(&key.1) {
                self.win.side.expanded.remove(&key);
                self.win.side.expanded.insert((host.to_string(), p));
            }
        }
        if let Some(p) = self.win.side.selected.as_deref().and_then(moved) {
            self.win.side.selected = Some(p);
        }
    }

    pub fn ui_file_op(&mut self, ctx: &egui::Context) {
        let Some(mut op) = self.win.file_op.take() else { return };
        let mut open = true;
        let mut go = false;
        let mut cancel = false;
        let title = match op.kind {
            FileOpKind::NewFolder => "New folder",
            FileOpKind::NewFile => "New file",
            FileOpKind::Rename => "Rename",
            FileOpKind::Delete => "Delete",
        };
        let trash = self.trash_of(&op.host);
        let on_windows = cfg!(windows) && self.profile(&op.host).is_local();
        crate::widgets::dialog(ctx, title, vec2(400.0, 130.0)).question().open(&mut open).resizable(false).show(ctx, |ui| {
            let small = |s: String| RichText::new(s).size(11.5).color(theme::text_faint());
            if op.kind == FileOpKind::Delete {
                if op.more.is_empty() {
                    ui.label(format!("{}{}", weft_core::shown(&base_name(&op.path)), if op.dir { " and everything in it" } else { "" }));
                    ui.label(small(format!("{}:{}", op.host, weft_core::shown(&op.path))));
                } else {
                    // Several: their names (folders with all in them).
                    ui.label(format!("{} items{}:", op.more.len() + 1, if op.dir { ", folders with everything in them" } else { "" }));
                    for p in std::iter::once(&op.path).chain(&op.more).take(8) {
                        ui.label(small(format!("  {}", weft_core::shown(&base_name(p)))));
                    }
                    if op.more.len() + 1 > 8 {
                        ui.label(small(format!("  and {} more", op.more.len() + 1 - 8)));
                    }
                    ui.label(small(format!("on {}", op.host)));
                }
                ui.add_space(4.0);
                match trash {
                    Some(bin) if self.profile(&op.host).is_local() => ui.label(RichText::new(format!("It goes to the {bin}.")).color(theme::text_dim())),
                    Some(bin) => ui.label(RichText::new(format!("It goes to the host's {bin}, which keeps its room on that disk until emptied.")).color(theme::text_dim())),
                    None => ui.label(RichText::new("This cannot be undone.").color(theme::warn())),
                };
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if let Some(bin) = trash {
                        if ui.button(format!("Move to {bin}")).clicked() {
                            go = true;
                        }
                    }
                    if ui.button("Delete for good").clicked() {
                        go = true;
                        op.for_good = trash.is_some();
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
                return;
            }
            let place = if op.kind == FileOpKind::Rename { parent_of(&op.path) } else { op.path.clone() };
            ui.label(small(format!("in {}:{}", op.host, weft_core::shown(&place))));
            let r = crate::widgets::field(ui, TextEdit::singleline(&mut op.name).id(self.win.id("file-op-name")).desired_width(f32::INFINITY).hint_text("name"));
            if op.focus {
                r.request_focus();
                op.focus = false;
            }
            let problem = name_problem(&op.name, on_windows);
            if let Some(p) = problem.filter(|_| !op.name.trim().is_empty()) {
                ui.label(RichText::new(p).size(11.5).color(theme::warn()));
            }
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let label = if op.kind == FileOpKind::Rename { "Rename" } else { "Create" };
                let b = ui.add_enabled(problem.is_none(), egui::Button::new(label));
                if (b.clicked() || enter) && problem.is_none() {
                    go = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
            });
        });
        // Esc closes it wherever the keyboard is (egui drops the focus on
        // Esc before the frame, so the field can't be asked).
        if cancel || ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            open = false;
        }
        if go {
            self.run_file_op(&op);
            self.win.focus_term = true;
        } else if open {
            self.win.file_op = Some(op);
        } else {
            self.win.focus_term = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parents_and_names() {
        assert_eq!(parent_of("/home/me/a.txt"), "/home/me");
        assert_eq!(parent_of("/a"), "/");
        assert_eq!(parent_of("C:/x"), "C:/");
        assert_eq!(parent_of("C:/x/y/"), "C:/x");
        assert_eq!(join("/home/me", "b"), "/home/me/b");
        assert_eq!(join("C:/", "b"), "C:/b");
        assert_eq!(join("/", "b"), "/b");
        for windows in [false, true] {
            assert_eq!(name_problem("notes.md", windows), None);
            assert_eq!(name_problem("  with space  ", windows), None);
            assert_eq!(name_problem(".gitignore", windows), None);
            assert!(name_problem("", windows).is_some() && name_problem("   ", windows).is_some());
            assert!(name_problem("..", windows).is_some() && name_problem(".", windows).is_some());
            assert!(name_problem("a/b", windows).is_some() && name_problem("a\\b", windows).is_some());
        }
        // Names a Windows disk reads as something else; fine elsewhere.
        for name in ["a:b", "what?", "x*y", "a|b", "<tag>", "say \"hi\"", "ends."] {
            assert!(name_problem(name, true).is_some(), "{name}");
            assert_eq!(name_problem(name, false), None, "{name}");
        }
    }
}
