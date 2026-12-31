//! What weft said in its toasts, kept to be read again after they are gone
//! (the Notifications window). In memory only, for all of weft's windows;
//! weft's log has them too, where it is on.

use crate::app::ToastKind;
use std::collections::VecDeque;

/// One thing said, `times` in a row, last at `at` (unix seconds).
pub struct Notice {
    pub text: String,
    pub kind: ToastKind,
    pub at: f64,
    pub times: usize,
}

#[derive(Default)]
pub struct Notices {
    /// The newest last.
    list: VecDeque<Notice>,
    /// The worst said since the list was last looked at.
    unread: Option<ToastKind>,
}

impl Notices {
    const MOST: usize = 300;

    pub fn add(&mut self, text: &str, kind: ToastKind, at: f64) {
        match self.list.back_mut().filter(|n| n.text == text && n.kind == kind) {
            Some(n) => (n.at, n.times) = (at, n.times + 1),
            None => self.list.push_back(Notice { text: text.to_string(), kind, at, times: 1 }),
        }
        if self.list.len() > Self::MOST {
            // (An error is not pushed out by what a program keeps saying.)
            let i = self.list.iter().position(|n| n.kind != ToastKind::Error).unwrap_or(0);
            self.list.remove(i);
        }
        // ("Saved" and the like: nothing to go back for.)
        if kind == ToastKind::Error || (kind == ToastKind::Info && self.unread.is_none()) {
            self.unread = Some(kind);
        }
    }

    /// Kept, not marked as something new: what is so each time.
    pub fn note(&mut self, text: &str, at: f64) {
        let unread = self.unread;
        self.add(text, ToastKind::Info, at);
        self.unread = unread;
    }

    /// What was said beginning so is not so any more.
    pub fn forget(&mut self, begins: &str) {
        self.list.retain(|n| !n.text.starts_with(begins));
    }

    pub fn unread(&self) -> Option<ToastKind> {
        self.unread
    }

    pub fn read(&mut self) {
        self.unread = None;
    }

    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// The newest first: those `query` finds, errors only if asked.
    pub fn found<'a>(&'a self, query: &str, errors: bool) -> impl Iterator<Item = &'a Notice> + 'a {
        let filter = weft_core::find::TextFilter::new(query);
        self.list.iter().rev().filter(move |n| (!errors || n.kind == ToastKind::Error) && filter.hit(&n.text))
    }
}

/// The Notifications window: what is looked for in it.
#[derive(Default)]
pub struct NoticesView {
    pub query: String,
    pub errors: bool,
    /// Shown once: its search had the keyboard.
    pub seen: bool,
    /// When "Copy all" was last pressed: said on the button.
    pub copied: Option<std::time::Instant>,
}

impl NoticesView {
    /// All of them are listed, none left out by what is looked for.
    pub fn all(&self) -> bool {
        !self.errors && self.query.trim().is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::Harness;
    use crate::tools::Tool;
    use serde_json::json;

    #[test]
    fn notices_are_kept_and_counted() {
        let mut n = Notices::default();
        n.add("saved", ToastKind::Ok, 1.0);
        assert!(n.unread().is_none(), "nothing to go back for");
        n.add("no route", ToastKind::Error, 2.0);
        n.add("no route", ToastKind::Error, 3.0);
        n.add("a note", ToastKind::Info, 4.0);
        assert!(n.unread() == Some(ToastKind::Error), "the worst of them");
        let all: Vec<_> = n.found("", false).map(|n| (n.text.as_str(), n.times, n.at)).collect();
        assert_eq!(all, [("a note", 1, 4.0), ("no route", 2, 3.0), ("saved", 1, 1.0)]);
        assert_eq!(n.found("", true).count(), 1);
        assert_eq!(n.found("note", false).count(), 1);
        for i in 0..2 * Notices::MOST {
            n.add(&i.to_string(), ToastKind::Info, 5.0);
        }
        assert_eq!(n.found("", false).count(), Notices::MOST);
        assert_eq!(n.found("", true).count(), 1, "the error still there");
        n.read();
        n.note("so each time", 6.0);
        assert!(n.unread().is_none() && n.found("so each", false).count() == 1);
        n.forget("so each");
        assert_eq!(n.found("so each", false).count(), 0);
        n.clear();
        assert!(n.is_empty() && n.unread().is_none());
    }

    /// From the status bar's bell (again: closed) and the palette's
    /// command: what was said, its toast long gone.
    #[test]
    fn the_notifications_window_lists_what_was_said() {
        let mut h = Harness::new(json!({}));
        h.app.model.notices.clear();
        h.frames(3);
        h.app.toast("the disk is full", ToastKind::Error);
        h.app.toast("a note", ToastKind::Info);
        h.app.win.toasts.clear();
        h.frames(2);
        assert!(!h.shows("the disk is full"));
        h.click_icon("notifications: new ones since you last looked, an error among them");
        h.frames(3);
        assert!(h.app.tool_open(Tool::Notices) && h.shows("the disk is full") && h.shows("a note"));
        assert!(h.app.model.notices.unread().is_none(), "looked at");
        h.type_text("disk");
        h.frames(2);
        assert!(h.shows("the disk is full") && !h.shows("a note"), "opened with the keyboard in its search");
        h.app.win.notices_window.as_mut().unwrap().query.clear();
        h.app.set_tool_minimized(Tool::Notices, true);
        h.frames(2);
        h.app.toast("while minimized", ToastKind::Info);
        h.app.win.toasts.clear();
        h.frames(2);
        assert!(h.app.model.notices.unread().is_some(), "minimized: not looked at");
        h.click_icon("notifications: new ones");
        h.frames(3);
        assert!(h.shows("while minimized") && h.app.model.notices.unread().is_none(), "the bell brings it back");
        h.app.win.notices_window.as_mut().unwrap().errors = true;
        h.frames(2);
        assert!(h.shows("the disk is full") && !h.shows("a note"));
        h.app.toast("left out of the list", ToastKind::Info);
        h.app.win.toasts.clear();
        h.frames(2);
        assert!(h.app.model.notices.unread().is_some(), "not listed: not looked at");
        h.click_text("Copy all");
        h.frames(1);
        assert!(h.shows("Copied") && h.copied.as_deref().is_some_and(|t| t.contains("the disk is full") && !t.contains("a note")));
        h.click_text("Clear");
        h.frames(2);
        assert!(h.app.model.notices.is_empty() && h.shows("nothing said yet"));
        h.click_icon("notifications: what weft said");
        h.frames(2);
        assert!(!h.app.tool_open(Tool::Notices), "the bell again: closed");
        h.app.run_command_id("notifications");
        h.frames(2);
        assert!(h.app.tool_open(Tool::Notices));
    }
}
