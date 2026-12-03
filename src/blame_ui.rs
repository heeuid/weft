//! A blame tab: a file's lines, each with the commit that last changed it
//! (its hash, author and age at the first line of a run of its lines, a
//! band the darker the newer). A click on a line's commit side shows that
//! commit's change to the file (a line not committed yet: the work tree's
//! change), a double-click opens the file there. It is a diff tab of its own kind
//! (DiffSpec::Blame): asked again as the work tree changes.

use crate::app::App;
use crate::diffview::DiffSpec;
use crate::theme;
use egui::{vec2, FontId, RichText, ScrollArea, Sense, Ui};

/// What the blame of a file on `host` at `path` (absolute) is opened from:
/// its work tree found first (asked of git once, then known).
#[derive(Clone, Debug, PartialEq)]
pub struct BlameWanted {
    pub host: String,
    pub dir: String,
    pub name: String,
}

impl App {
    /// Open the blame of the file at `path` on `host`: its work tree asked
    /// for first if not known yet (opened when it is), or said to be none.
    pub fn open_blame(&mut self, host: &str, path: &str) {
        let (dir, name) = match path.trim_end_matches('/').rsplit_once('/') {
            Some(("", n)) => ("/".to_string(), n.to_string()),
            // (C: alone is that drive's current folder: its root is C:/.)
            Some((d, n)) if d.len() == 2 && d.ends_with(':') => (format!("{d}/"), n.to_string()),
            Some((d, n)) => (d.to_string(), n.to_string()),
            None => (".".to_string(), path.to_string()),
        };
        self.git_root_ask_again(host, &dir);
        self.win.git.blame_wanted = Some(BlameWanted { host: host.into(), dir, name });
        self.blame_wanted_now();
    }

    /// The blame asked for, opened once its work tree is known.
    pub fn blame_wanted_now(&mut self) {
        let Some(w) = self.win.git.blame_wanted.clone() else { return };
        match self.git_root_known(&w.host, &w.dir) {
            Some(Some((top, prefix))) => {
                self.win.git.blame_wanted = None;
                let rel = format!("{prefix}{}", w.name);
                self.open_diff(&w.host, &top, DiffSpec::Blame(rel), true);
            }
            Some(None) => {
                self.win.git.blame_wanted = None;
                self.toast(format!("Blame: {} is not in a git work tree", w.name), crate::app::ToastKind::Error);
            }
            // (An error: git's answer to this asking, the old one dropped
            // when it was asked.)
            None => {
                if let Some(e) = self.git_root_error(&w.host, &w.dir) {
                    self.win.git.blame_wanted = None;
                    self.toast(format!("Blame: {e}"), crate::app::ToastKind::Error);
                }
            }
        }
    }

    /// The blame tab at `idx`.
    pub fn ui_blame(&mut self, ui: &mut Ui, idx: usize) {
        let mut prefs = self.model.settings.diff;
        let before = prefs;
        let mut reload = false;
        let mut show: Option<DiffSpec> = None;
        let mut open: Option<(String, usize)> = None;
        let font = FontId::monospace((self.model.settings.font_size - 1.0).max(9.0));
        let host = self.model.docs[self.win.editor.tabs[idx].doc].host.clone();
        let Some(d) = self.win.editor.tabs[idx].diff.as_mut() else { return };
        let DiffSpec::Blame(path) = d.spec.clone() else { return };
        let b = d.blame.clone();
        ui.horizontal_wrapped(|ui| {
            ui.painter().circle_filled(ui.cursor().min + vec2(5.0, 11.0), 3.5, crate::ui_panels::host_color(&host));
            ui.add_space(12.0);
            ui.label(RichText::new(format!("{host}  {}", weft_core::shown(&d.top))).size(11.5).color(theme::text_faint()));
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(weft_core::shown(&path)).strong());
            ui.checkbox(&mut prefs.ignore_space, RichText::new("ignore whitespace").size(12.0)).on_hover_text("a line whose spaces only changed keeps the commit before (git blame -w)");
            if ui.small_button("Reload").on_hover_text("ask git again").clicked() {
                reload = true;
            }
            ui.checkbox(&mut d.keep, RichText::new("keep open").size(12.0)).on_hover_text("another file's blame opens another tab (else it shows here)");
            let n = b.commits.iter().filter(|c| !c.uncommitted).count();
            ui.label(RichText::new(format!("{} line{} · {n} commit{}", b.lines.len(), if b.lines.len() == 1 { "" } else { "s" }, if n == 1 { "" } else { "s" })).size(11.5).color(theme::text_dim()));
            if d.loading {
                ui.spinner();
            }
        });
        if let Some(e) = &d.error {
            ui.colored_label(theme::error(), e);
        }
        if d.cut {
            ui.label(RichText::new("git printed more than can be shown: only the first part is here").size(11.5).color(theme::warn()));
        }
        ui.separator();
        if b.lines.is_empty() && !d.loading && d.error.is_none() {
            ui.label(RichText::new("an empty file").color(theme::text_faint()));
        }
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|t| t.as_secs() as i64).unwrap_or(0);
        // The band's shade: the commits' times, oldest to newest.
        let (lo, hi) = b.commits.iter().filter(|c| !c.uncommitted).fold((i64::MAX, i64::MIN), |(lo, hi), c| (lo.min(c.time), hi.max(c.time)));
        let row_h = ui.fonts(|f| f.row_height(&font)) + 2.0;
        let cw = crate::widgets::text_width(ui.painter(), "M", font.clone());
        let info_w = cw * 34.0;
        let num_w = cw * 6.0;
        let longest = b.lines.iter().map(|l| l.text.chars().count()).max().unwrap_or(0);
        let total_w = info_w + num_w + cw * (longest as f32 + 2.0);
        let top = d.top.clone();
        ui.spacing_mut().item_spacing.y = 0.0;
        ScrollArea::both().id_salt(("blame", d.id)).auto_shrink([false, false]).show_rows(ui, row_h, b.lines.len(), |ui, range| {
            let w = ui.available_width().max(total_w);
            let first = range.start;
            for i in range {
                let l = &b.lines[i];
                let c = &b.commits[l.commit];
                let (rect, resp) = ui.allocate_exact_size(vec2(w, row_h), Sense::click());
                let p = ui.painter();
                let mid = |x: f32| egui::pos2(x, rect.center().y);
                // A run of one commit's lines: its name at the first (and at
                // the top of the view), a line between runs.
                let starts = i == first || b.lines[i - 1].commit != l.commit;
                let shade = if c.uncommitted {
                    theme::tint(theme::warn(), 70)
                } else if hi > lo {
                    theme::tint(theme::accent(), (12 + 80 * (c.time - lo) / (hi - lo)) as u8)
                } else {
                    theme::tint(theme::accent(), 50)
                };
                p.rect_filled(egui::Rect::from_min_size(rect.min, vec2(4.0, row_h)), 0.0, shade);
                if resp.hovered() {
                    p.rect_filled(rect, 0.0, theme::tint(theme::text_faint(), 18));
                }
                if starts && i != first {
                    p.hline(rect.x_range(), rect.top(), egui::Stroke::new(1.0_f32, theme::tint(theme::text_faint(), 40)));
                }
                if starts {
                    let (hash, who, when) = if c.uncommitted {
                        ("--------".to_string(), "uncommitted".to_string(), String::new())
                    } else {
                        (c.hash[..8.min(c.hash.len())].to_string(), c.author.clone(), weft_core::gitlog::ago(c.time, now))
                    };
                    let who: String = if who.chars().count() > 14 { who.chars().take(13).chain(std::iter::once('\u{2026}')).collect() } else { who };
                    p.text(mid(rect.left() + 8.0), egui::Align2::LEFT_CENTER, hash, font.clone(), theme::ansi(3));
                    p.text(mid(rect.left() + 8.0 + cw * 9.0), egui::Align2::LEFT_CENTER, who, font.clone(), theme::text_dim());
                    p.text(mid(rect.left() + info_w - cw), egui::Align2::RIGHT_CENTER, when, font.clone(), theme::text_faint());
                }
                p.text(mid(rect.left() + info_w + num_w - cw), egui::Align2::RIGHT_CENTER, l.no.to_string(), font.clone(), theme::text_faint());
                p.text(mid(rect.left() + info_w + num_w), egui::Align2::LEFT_CENTER, &l.text, font.clone(), theme::text());
                if resp.double_clicked() {
                    open = Some((path.clone(), l.no as usize));
                } else if resp.clicked() && resp.interact_pointer_pos().is_some_and(|p| p.x < rect.left() + info_w) {
                    // (On the commit's side: on the text a click is the
                    // first of a double-click.)
                    show = Some(if c.uncommitted { DiffSpec::Work(vec![path.clone()]) } else { DiffSpec::Commit { rev: c.hash.clone(), paths: vec![c.path.clone()] } });
                }
                let tip = if c.uncommitted {
                    "not committed yet: changed in the work tree\nclick on the left: the change · double-click: open the file here".to_string()
                } else {
                    format!("{}\n{} · {}\n{}\nclick on the left: this commit's change to the file · double-click: open the file here", c.hash, c.author, weft_core::records::local_time(c.time as f64), c.summary)
                };
                resp.on_hover_text(tip);
            }
        });
        if prefs != before {
            let ask = prefs.ignore_space != before.ignore_space;
            self.model.settings.diff = prefs;
            self.save_settings();
            reload |= ask;
        }
        if reload {
            self.ask_diff(idx);
        }
        if let Some(spec) = show {
            self.open_diff(&host, &top, spec, true);
        }
        if let Some((path, line)) = open {
            self.open_file(&host, &format!("{}/{}", top.trim_end_matches('/'), path), line);
        }
    }
}
