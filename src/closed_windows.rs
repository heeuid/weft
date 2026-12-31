//! "Closed windows…": the windows closed while weft went on, kept in
//! state.json (instances.rs), opened again with their tabs, or forgotten.

use crate::app::{App, ToastKind};
use crate::instances::{self, Closed};
use serde_json::Value;
use std::time::{Duration, Instant};
use weft_core::host::ConnStatus;

/// The popup.
#[derive(Default)]
pub struct ClosedView {
    list: Vec<Row>,
    /// When the list was read (another weft may close or open one).
    read: Option<Instant>,
    /// "Forget" pressed once for one whose shells it ends.
    pub armed: Option<(String, Instant)>,
}

/// One in the list, in words.
#[derive(Clone)]
pub struct Row {
    pub id: String,
    pub at: f64,
    /// Its terminals' tabs: a name given, else the host and the folder.
    pub tabs: Vec<String>,
    pub files: usize,
    /// The shells held on hosts for it: the host of each.
    pub shells: Vec<String>,
}

fn panes_of<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match (v.get("a"), v.get("b")) {
        (Some(a), Some(b)) => {
            panes_of(a, out);
            panes_of(b, out);
        }
        _ => out.push(v),
    }
}

fn row(w: &Closed) -> Row {
    let mut out = Row { id: w.id.clone(), at: w.at, tabs: Vec::new(), files: 0, shells: Vec::new() };
    let more = w.state["more"].as_array().into_iter().flatten();
    for w in std::iter::once(&w.state).chain(more) {
        out.files += w["open"]["files"].as_array().map_or(0, Vec::len);
        for tab in w["session"].as_array().into_iter().flatten() {
            let mut panes = Vec::new();
            panes_of(tab, &mut panes);
            let words = |p: &Value| {
                let host = p["host"].as_str().unwrap_or("?");
                let folder = p["cwd"].as_str().unwrap_or("").trim_end_matches(['/', '\\']);
                match folder.rsplit(['/', '\\']).next().filter(|f| !f.is_empty()) {
                    Some(f) => format!("{host}: {f}"),
                    None => host.to_string(),
                }
            };
            out.tabs.push(match tab["name"].as_str().filter(|n| !n.is_empty()) {
                Some(n) => n.to_string(),
                None => panes.iter().map(|p| words(p)).collect::<Vec<_>>().join(" | "),
            });
        }
    }
    let mut shells = Vec::new();
    instances::shells_of(&w.state, &mut shells);
    out.shells = shells.into_iter().map(|s| s.0).collect();
    out
}

impl ClosedView {
    /// The list, read again now and then (`now`: at once).
    pub fn rows(&mut self, data: &crate::host::DataDir, now: bool) -> Vec<Row> {
        if now || self.read.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            // (Not to be read just now: as it was.)
            if let Ok(all) = instances::closed(data) {
                self.list = all.iter().map(row).collect();
            }
            self.read = Some(Instant::now());
        }
        self.list.clone()
    }
}

impl App {
    /// App's window closes, weft goes on: kept, and its shells on hosts
    /// left running. False: it could not be kept.
    pub fn keep_closed(&mut self) -> bool {
        self.write_held(true);
        let state = self.window_state();
        let place = self.state_place();
        if let Err(e) = instances::add_closed(&self.model.data, state, &self.model.process.window_id, place) {
            self.toast(format!("The window stays open: it could not be kept to be opened again (state.json: {e})"), ToastKind::Error);
            return false;
        }
        // (What is on disk is not what was last saved: opened again at once,
        // this weft's place is the same as then, and is to be written.)
        self.model.prefs.state_written.clear();
        let left = self.leave_held();
        if left > 0 {
            let (shells, go) = if left == 1 { ("shell", "goes") } else { ("shells", "go") };
            self.weft_says(format!("The window is closed; its {left} remote {shells} {go} on. \"Closed windows\u{2026}\" (the palette) opens it again"));
        }
        true
    }

    /// Said in the main window: App's is on its way out.
    fn weft_says(&mut self, text: String) {
        self.in_window(0, |a| a.toast(text, ToastKind::Info));
    }

    /// A window closed, opened again in this weft.
    pub fn reopen_closed(&mut self, id: &str) {
        let (mut window, mut shown) = match instances::take_closed(&self.model.data, id, &self.model.process.window_id) {
            Ok(Some(w)) => w,
            Ok(None) => return,
            Err(e) => return self.toast(format!("The window could not be opened: state.json: {e}"), ToastKind::Error),
        };
        shown.extend(self.held_shown());
        if !instances::keep_unshown(&mut window, &shown) {
            return self.toast("All it had is open in another window by now", ToastKind::Info);
        }
        let more = window.as_object_mut().and_then(|w| w.remove("more"));
        self.restore_windows(&[window]);
        if let Some(Value::Array(more)) = more {
            self.restore_windows(&more);
        }
        // (Kept as open from now on.)
        self.save_settings();
    }

    /// Can the host be told to end a shell now?
    pub fn host_there(&self, host: &str) -> bool {
        self.model.conns.get(host).is_some_and(|c| c.status == ConnStatus::Ready)
    }

    /// A window closed, forgotten, and its shells on hosts ended; those of
    /// a host that is away (gone for good, maybe) are left, and said.
    pub fn forget_closed(&mut self, id: &str) {
        let Ok(all) = instances::closed(&self.model.data) else { return };
        let Some(w) = all.into_iter().find(|w| w.id == id) else { return };
        let mut shells = Vec::new();
        instances::shells_of(&w.state, &mut shells);
        match instances::take_closed(&self.model.data, id, &self.model.process.window_id) {
            Ok(Some((_, shown))) => {
                let mut away = std::collections::BTreeSet::new();
                for (host, name) in shells {
                    if shown.contains(&(host.clone(), name.clone())) || self.held_here(&host, &name) {
                        continue;
                    }
                    if self.host_there(&host) {
                        self.end_held(&host, &name, true);
                    } else {
                        away.insert(host);
                    }
                }
                for host in away {
                    self.toast(format!("{host} is not connected: the shells the window had there may go on (Shells\u{2026}, from a terminal there, ends them)"), ToastKind::Info);
                }
            }
            Ok(None) => {}
            Err(e) => self.toast(format!("The window could not be forgotten: state.json: {e}"), ToastKind::Error),
        }
    }
}
