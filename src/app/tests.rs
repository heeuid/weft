use super::*;

/// A command's text split into columns as it was printed: at runs of
/// white space (the last column keeps its spaces), or at tabs; short
/// rows filled out.
#[test]
fn a_tables_text_is_split_into_its_columns() {
    let (h, d) = table_of_text("USER  PID COMMAND\nroot    1 /sbin/init splash\n\nme     42 vim\n");
    assert_eq!(h, ["USER", "PID", "COMMAND"]);
    assert_eq!(d, [vec!["root", "1", "/sbin/init splash"], vec!["me", "42", "vim"]]);
    let (h, d) = table_of_text("a\tb c\tz\n1\t2 3\n");
    assert_eq!(h, ["a", "b c", "z"]);
    assert_eq!(d, [vec!["1", "2 3", ""]]);
    assert_eq!(table_of_text("\n \n"), (Vec::<String>::new(), Vec::<Vec<String>>::new()));
}

/// wls' entries come from the agent's list: folders first, by name,
/// each with its path and mode.
#[test]
fn wls_entries_come_from_the_agents_list() {
    let r = serde_json::json!({"path": "/d/", "entries": [
        {"n": "b.txt", "d": false, "l": false, "s": 5, "m": 9, "p": "-rw-r--r--"},
        {"n": "Sub", "d": true, "l": false, "s": 0, "m": 1, "p": "drwxr-xr-x"},
        {"n": "a.txt", "d": false, "l": false, "s": 1, "m": 2},
    ]});
    let e = widget_entries(&r);
    assert_eq!(e.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Sub/", "a.txt", "b.txt"]);
    assert_eq!(e[0].path, "/d/Sub");
    assert_eq!((e[2].size, e[2].mode.as_str()), (5, "-rw-r--r--"));
}

/// A process list that arrives late from the host shown before is not
/// taken for this host's: Kill would end a process here with a pid from
/// there.
#[test]
fn a_widget_goes_below_one_whose_text_has_not_come() {
    let w = |anchor: u64, came: u64, rows: usize| InlineWidget { id: String::new(), anchor, came, rows, kind: WidgetKind::Progress { pct: 0.0, label: String::new() }, sort: None, chosen: None };
    // The first, or one that comes after the text of the one before:
    // where the cursor is.
    assert_eq!(widget_line(None, 7), (7, 7));
    assert_eq!(widget_line(Some(&w(0, 0, 3)), 3), (3, 3));
    assert_eq!(widget_line(Some(&w(0, 0, 3)), 40), (40, 40));
    // The cursor still on the first one's line, or part way through
    // its text: below it. And so on down a run of them: the third
    // comes with the cursor still where the first came.
    assert_eq!(widget_line(Some(&w(0, 0, 3)), 0), (3, 0));
    assert_eq!(widget_line(Some(&w(0, 0, 3)), 2), (3, 0));
    assert_eq!(widget_line(Some(&w(3, 0, 1)), 0), (4, 0));
    assert_eq!(widget_line(Some(&w(4, 0, 3)), 0), (7, 0));
    // The text of the first two has come by now: the cursor is where
    // the third is to be, and the fourth goes below that.
    assert_eq!(widget_line(Some(&w(4, 0, 3)), 4), (7, 0));
    // A cursor above where the run began is somewhere else (a program
    // drawing higher up on the screen): left where it is.
    assert_eq!(widget_line(Some(&w(13, 10, 3)), 8), (8, 8));
}

#[test]
fn a_process_list_from_another_host_is_dropped() {
    let mut h = crate::testkit::Harness::new(json!({}));
    let row = json!([4242, 1, "root", 0.0, 0.1, "00:01", "sshd"]);
    h.app.win.side.procs_host = "local".into();
    h.app.win.side.procs = None;
    h.app.model.pending.insert(("elsewhere".into(), 7), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Procs });
    h.app.handle_response("elsewhere", json!({"id": 7, "ok": true, "procs": [row.clone()]}));
    assert!(h.app.win.side.procs.is_none(), "another host's list is not shown");
    h.app.model.pending.insert(("local".into(), 8), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Procs });
    h.app.handle_response("local", json!({"id": 8, "ok": true, "procs": [row]}));
    assert_eq!(h.app.win.side.procs.as_ref().and_then(|p| p.as_ref().ok()).map(|p| p.len()), Some(1));
}

/// An answer goes to the window that asked, whichever is App's now; that
/// window closed: a file's save is still kept, a process list for its
/// panel is dropped (docs/architecture.md 0.3).
#[test]
fn an_answer_goes_to_the_window_that_asked() {
    use crate::model::{Origin, Request};
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.open_window();
    let other = h.app.others[0].win_no;
    let row = json!([4242, 1, "root", 0.0, 0.1, "00:01", "sshd"]);
    (h.app.win.side.procs_host, h.app.win.side.procs) = ("local".into(), None);
    (h.app.others[0].side.procs_host, h.app.others[0].side.procs) = ("local".into(), None);
    h.app.model.pending.insert(("local".into(), 31), Request { sent: Instant::now(), origin: Origin { win: other }, what: Pending::Procs });
    h.app.handle_response("local", json!({"id": 31, "ok": true, "procs": [row.clone()]}));
    assert!(h.app.win.side.procs.is_none(), "not in the window drawn now");
    assert!(h.app.others[0].side.procs.is_some(), "in the window that asked");
    // Asked in a window closed since: its panel's list is dropped.
    h.app.others[0].side.procs = None;
    h.app.model.pending.insert(("local".into(), 32), Request { sent: Instant::now(), origin: Origin { win: 99 }, what: Pending::Procs });
    h.app.handle_response("local", json!({"id": 32, "ok": true, "procs": [row]}));
    assert!(h.app.win.side.procs.is_none() && h.app.others[0].side.procs.is_none());
    // ...a file's save is not: the document is saved.
    h.app.open_scratch("x", "one".into());
    let i = h.app.win.editor.tabs.len() - 1;
    let f = h.app.tab_doc_mut(i).unwrap();
    (f.host, f.path, f.scratch, f.dirty, f.saving, f.saving_of) = ("local".into(), "/d/a.txt".into(), false, true, true, Some(text_hash("one")));
    h.app.model.pending.insert(("local".into(), 33), Request { sent: Instant::now(), origin: Origin { win: 99 }, what: Pending::Save { path: "/d/a.txt".into() } });
    h.app.handle_response("local", json!({"id": 33, "ok": true, "mtime": 5.0}));
    let f = h.app.tab_doc(i).unwrap();
    assert!(!f.dirty && !f.saving && f.mtime == Some(5.0));
    // ...nor the names a file filter indexes (every window's, and
    // waited on by any window filtering that folder).
    h.app.model.files.naming.insert(("local".into(), "/d".into()));
    h.app.model.pending.insert(("local".into(), 34), Request { sent: Instant::now(), origin: Origin { win: 99 }, what: Pending::Tree { root: "/d".into(), shown: (false, false) } });
    h.app.handle_response("local", json!({"id": 34, "ok": true, "entries": [["a.txt", false]]}));
    assert!(h.app.model.files.naming.is_empty() && h.app.model.files.names.contains_key(&("local".to_string(), "/d".to_string())));
}

/// A search's lines found so far are shown before its answer (a big
/// folder's showed nothing till its end), in the window that asked,
/// matched again and by file and line; its answer then takes their
/// place. Another search's (an older one's) are not shown.
#[test]
fn a_search_shows_its_lines_as_found() {
    use crate::model::{Origin, Request};
    let mut h = crate::testkit::Harness::new(json!({}));
    let s = &mut h.app.win.side;
    (s.grep_job, s.grep_busy, s.grep, s.grep_q) = (5, true, None, "needle".into());
    s.grep_key = Some(("local".into(), "/d".into(), crate::find::MatchMode::Text, "needle".into(), true, false, false));
    s.grep_matcher = Some(std::sync::Arc::new(crate::find::Matcher::build(crate::find::MatchMode::Text, "needle", crate::find::Target::Line, Some(false)).unwrap()));
    let asked = |h: &mut crate::testkit::Harness, id, job| h.app.model.pending.insert(("local".into(), id), Request { sent: Instant::now(), origin: Origin { win: 0 }, what: Pending::Grep(job) });
    asked(&mut h, 41, 5);
    let lines = |h: &crate::testkit::Harness| h.app.win.side.grep.as_ref().map(|g| g["hits"].as_array().unwrap().iter().map(|x| format!("{}:{}", x[0].as_str().unwrap(), x[1])).collect::<Vec<_>>());
    h.app.handle_response("local", json!({"id": 41, "ok": true, "partial": true, "hits": [["/d/b.txt", 3, "a needle"], ["/d/b.txt", 9, "no match here"]]}));
    h.app.handle_response("local", json!({"id": 41, "ok": true, "partial": true, "hits": [["/d/a.txt", 2, "Needle"]]}));
    assert_eq!(lines(&h), Some(vec!["/d/a.txt:2".to_string(), "/d/b.txt:3".into()]), "matched again, by file and line");
    let g = h.app.win.side.grep.clone().unwrap();
    assert!(g["partial"] == true && g["root"] == "/d" && g["hits"][0][3] == json!([[0, 6]]), "{g}");
    assert!(h.app.win.side.grep_busy && h.app.model.pending.contains_key(&("local".into(), 41)), "still going on");
    // An older search's: not shown.
    asked(&mut h, 40, 4);
    h.app.handle_response("local", json!({"id": 40, "ok": true, "partial": true, "hits": [["/d/old.txt", 1, "needle"]]}));
    assert_eq!(lines(&h).unwrap().len(), 2);
    // The answer: in their place.
    h.app.handle_response("local", json!({"id": 41, "ok": true, "root": "/d", "hits": [["/d/a.txt", 2, "Needle"], ["/d/b.txt", 3, "a needle"], ["/d/c.txt", 1, "needle"]], "stopped": false}));
    assert_eq!(lines(&h).unwrap().len(), 3);
    assert!(h.app.win.side.grep.as_ref().unwrap()["partial"].is_null() && !h.app.win.side.grep_busy);
    // One that fails after some were found: they stay, said so.
    (h.app.win.side.grep_job, h.app.win.side.grep) = (6, None);
    asked(&mut h, 42, 6);
    h.app.handle_response("local", json!({"id": 42, "ok": true, "partial": true, "hits": [["/d/a.txt", 2, "Needle"]]}));
    h.app.handle_response("local", json!({"id": 42, "ok": false, "error": "agent offline"}));
    let g = h.app.win.side.grep.clone().unwrap();
    assert!(g["partial"].is_null() && g["failed"] == true && g["hits"].as_array().unwrap().len() == 1, "{g}");
    assert!(h.app.win.side.grep_err.as_deref().is_some_and(|e| e.contains("agent offline")));
}

/// An open folder that could not be listed says why under it (it
/// showed nothing, as an empty one); one being listed says so, an
/// empty one too; Files' search says the folders it could not read.
#[test]
fn files_say_why_a_folder_shows_nothing() {
    let mut h = crate::testkit::Harness::new(json!({}));
    let dir = std::env::temp_dir().join(format!("weft-files-unread-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("notes").join("run")).unwrap();
    std::fs::create_dir_all(dir.join("notes").join("none")).unwrap();
    let root = dir.join("notes").display().to_string().replace('\\', "/");
    h.app.win.state.sidebar = true;
    h.app.win.side.tab = SideTab::Files;
    h.app.win.side.follow = false;
    h.app.set_root("local", &root);
    assert!(h.wait_for(10.0, |h| h.has("run")), "listed");
    let run = format!("{root}/run");
    let none = format!("{root}/none");
    for p in [&run, &none] {
        h.app.win.side.expanded.insert(("local".into(), p.clone()));
    }
    assert!(h.wait_for(10.0, |h| h.has("empty")), "an empty folder says so");
    // (Both listed, none still coming to take the place of the next.)
    let done = |h: &crate::testkit::Harness| h.app.model.files.listing.is_empty() && [&run, &none].iter().all(|p| h.app.model.files.listed.contains_key(&("local".to_string(), p.to_string())));
    assert!(h.wait_for(10.0, done), "both listed");
    // Its listing failed (no permission, no answer in time): why.
    let failed = DirListing { entries: Vec::new(), at: Instant::now(), error: Some("Permission denied (os error 13)".into()) };
    h.app.model.files.listed.insert(("local".into(), run.clone()), failed);
    h.frames(2);
    assert!(h.has("Permission denied (os error 13)"), "why it shows nothing");
    // The search's index: the folders it could not read.
    h.app.model.files.names.insert(
        ("local".into(), root.clone()),
        FindIndex { entries: vec![("run".into(), true)], full: vec![(run.clone(), true)], truncated: false, unread: vec![("run".into(), "Permission denied".into())], unread_n: 1, at: Instant::now(), generation: 99, shown: (h.app.model.settings.show_hidden, h.app.model.settings.show_ignored) },
    );
    h.app.win.side.filter = "zz".into();
    h.frames(3);
    assert!(h.has("could not read 1 folder: run"), "the search says it");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a window keeps between frames is its own: its egui ids differ
/// from another's, its tab bar's state is in it (not egui's memory,
/// which is every window's), and searches are numbered across windows.
#[test]
fn a_windows_own_state_is_its_own() {
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.open_window();
    assert_ne!(h.app.win.id("tab-list"), h.app.others[0].id("tab-list"));
    h.app.others[0].tabbar.drag = Some(0);
    h.app.others[0].tabbar.list_query = "abc".into();
    h.frame(Vec::new());
    assert!(h.app.win.tabbar.drag.is_none() && h.app.win.tabbar.list_query.is_empty());
    let a = h.app.next_grep_job();
    let b = h.app.with_win(0, |a| a.next_grep_job());
    assert_ne!(a, b);
}

/// An app-wide notice shows in the window last focused; a terminal's in
/// the window it is in, whichever window is App's now
/// (docs/architecture.md 0.4).
#[test]
fn notices_go_to_their_window() {
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.open_window();
    let other = h.app.others[0].win_no;
    let shown = |w: &crate::window::WindowView, s: &str| w.toasts.iter().any(|t| t.text == s);
    h.app.model.focused_win = other;
    h.app.notify("app-wide", ToastKind::Info);
    assert!(shown(&h.app.others[0], "app-wide") && !shown(&h.app.win, "app-wide"));
    h.app.model.focused_win = 0;
    h.app.notify("again", ToastKind::Info);
    assert!(shown(&h.app.win, "again"));
    let mut ids = Vec::new();
    h.app.others[0].tabs[0].root.leaves(&mut ids);
    h.app.pane_toast(ids[0], "its terminal", ToastKind::Info);
    assert!(shown(&h.app.others[0], "its terminal") && !shown(&h.app.win, "its terminal"));
    // A window closed since: the focused one is gone, App's shows it.
    h.app.model.focused_win = 99;
    h.app.notify("orphan", ToastKind::Info);
    assert!(shown(&h.app.win, "orphan"));
}

/// Typed on while a save was on its way: when the answer comes the file
/// is still unsaved, and closing it asks (it was marked clean, and what
/// was typed after Ctrl+S was dropped without a word).
#[test]
fn a_save_answered_after_more_typing_leaves_the_file_unsaved() {
    let mut h = crate::testkit::Harness::new(json!({}));
    let open = |h: &mut crate::testkit::Harness, path: &str, text: &str| {
        h.app.open_scratch("x", text.into());
        let f = h.app.tab_doc_mut(h.app.win.editor.tabs.len() - 1).unwrap();
        (f.host, f.path, f.scratch, f.dirty) = ("local".into(), path.into(), false, true);
        h.app.win.editor.tabs.len() - 1
    };
    // Saved, then typed on before the answer.
    let i = open(&mut h, "/d/a.txt", "one");
    h.app.model.docs[h.app.win.editor.tabs[i].doc].saving = true;
    h.app.model.docs[h.app.win.editor.tabs[i].doc].saving_of = Some(text_hash("one"));
    h.app.model.docs[h.app.win.editor.tabs[i].doc].text.push_str(" two");
    h.app.model.pending.insert(("local".into(), 21), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Save { path: "/d/a.txt".into() } });
    h.app.handle_response("local", json!({"id": 21, "ok": true, "mtime": 7.0}));
    let f = h.app.tab_doc(i).unwrap();
    assert!(f.dirty && !f.saving && f.saved_at.is_none(), "still unsaved, and not marked saved");
    assert_eq!(f.mtime, Some(7.0), "the file on disk is the one that was written");
    // Saved and left alone: clean.
    let j = open(&mut h, "/d/b.txt", "same");
    h.app.model.docs[h.app.win.editor.tabs[j].doc].saving = true;
    h.app.model.docs[h.app.win.editor.tabs[j].doc].saving_of = Some(text_hash("same"));
    h.app.model.pending.insert(("local".into(), 22), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Save { path: "/d/b.txt".into() } });
    h.app.handle_response("local", json!({"id": 22, "ok": true, "mtime": 8.0}));
    let f = h.app.tab_doc(j).unwrap();
    assert!(!f.dirty && f.saved_at.is_some());
}

/// The agent died with a save on its way: the save fails (and says so)
/// instead of staying "saving" for good, with a "Save and close"
/// waiting behind it.
#[test]
fn what_waited_for_a_dead_agent_fails() {
    let mut h = crate::testkit::Harness::new(json!({}));
    // The harness's host "t" has an agent that exits at once.
    assert!(h.wait_for(20.0, |h| matches!(h.app.model.conns.get("t").map(|c| &c.status), Some(ConnStatus::Failed(_)))), "the agent is gone");
    h.app.open_scratch("x", "text".into());
    let f = h.app.tab_doc_mut(h.app.win.editor.tabs.len() - 1).unwrap();
    (f.host, f.path, f.scratch, f.saving, f.dirty) = ("t".into(), "/d/a.txt".into(), false, true, true);
    h.app.model.pending.insert(("t".into(), 9001), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Save { path: "/d/a.txt".into() } });
    h.frames(3);
    let f = h.app.tab_doc(h.app.win.editor.tabs.len() - 1).unwrap();
    assert!(!f.saving && f.dirty, "the save failed: not saving any more, still unsaved");
    assert!(!h.app.model.pending.contains_key(&("t".to_string(), 9001)));
    assert!(h.app.win.toasts.iter().any(|t| t.text.contains("save failed")), "and it is said");
    // A request made now is answered too.
    h.app.save_file(h.app.win.editor.tabs.len() - 1, false);
    h.frames(3);
    assert!(!h.app.model.docs[h.app.win.editor.tabs.last().unwrap().doc].saving);
}

/// ssh could not start weft for the password (its words "Permission
/// denied" quoted in weft's reason): said once, the password kept, not
/// asked for again as if it was rejected.
#[test]
fn a_password_ssh_could_not_hand_over_is_not_asked_again() {
    let mut h = crate::testkit::Harness::new(json!({}));
    assert!(h.wait_for(20.0, |h| matches!(h.app.model.conns.get("t").map(|c| &c.status), Some(ConnStatus::Failed(_)))), "the agent is gone");
    h.app.model.auth.secrets.insert("t", String::from("pw").into());
    h.app.model.auth.prompted.remove("t");
    let why = host::askpass_failed("ssh_askpass: exec(/x/weft): Permission denied", Some("/x/weft")).unwrap();
    h.app.model.conns.get_mut("t").unwrap().status = ConnStatus::Failed(why);
    h.frames(3);
    assert!(h.app.model.auth.prompt.is_none(), "not asked again");
    assert!(h.app.model.auth.secrets.get("t").is_some(), "the password kept");
    assert_eq!(h.app.win.toasts.iter().filter(|t| t.text.contains(host::ASKPASS_BROKE)).count(), 1, "said once");
    assert!(!h.app.win.toasts.iter().any(|t| t.text.contains("rejected")));
    h.frames(3);
    assert_eq!(h.app.win.toasts.iter().filter(|t| t.text.contains(host::ASKPASS_BROKE)).count(), 1, "and not again");
}

/// A window closed while its search runs: the search is stopped on its
/// host (its answer would go to no window), the main window's not.
#[test]
fn a_closed_windows_search_is_stopped() {
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.open_window();
    h.app.win.side.grep_on = Some(("local".into(), Instant::now()));
    let w = &mut h.app.others[0];
    (w.side.grep_on, w.side.grep_job, w.window_closed) = (Some(("local".into(), Instant::now())), 7, true);
    h.app.draw_windows_closed();
    assert!(h.app.others.is_empty());
    let stops: Vec<u64> = h.app.model.pending.iter().filter(|(_, r)| matches!(r.what, Pending::GrepStop)).map(|(k, _)| k.1).collect();
    assert_eq!(stops.len(), 1, "one stop, the closed window's");
    let log = std::fs::read_dir(h.app.model.data.root.join("logs")).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("agent-local")).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<String>();
    assert!(log.contains(r#""job":7"#) && log.contains("grep_stop"), "{log}");
}

/// A memo that can't be written (its folder gone, a full disk) is not
/// "saved by itself": said once, and closing its tab asks first
/// instead of losing what it has. Written again: closes as ever.
#[test]
fn a_memo_not_written_asks_before_it_closes() {
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.new_memo();
    let i = h.app.win.editor.tabs.len() - 1;
    let path = h.app.tab_doc(i).unwrap().path.clone();
    // Its path a folder now: no write can go there.
    let _ = std::fs::remove_file(&path);
    std::fs::create_dir_all(&path).unwrap();
    let f = h.app.tab_doc_mut(i).unwrap();
    (f.text, f.dirty) = ("keep this".into(), true);
    h.app.flush_memos();
    h.app.flush_memos();
    let said = h.app.win.toasts.iter().filter(|t| t.text.starts_with("memo not saved")).count();
    assert_eq!(said, 1, "said once");
    h.app.ask_close_files(i, CloseWhich::This);
    assert!(h.app.win.confirm.is_some(), "asked first");
    assert_eq!(h.app.tab_doc(i).map(|f| f.text.as_str()), Some("keep this"));
    // Writable again: written, and closed without a question.
    h.app.win.confirm = None;
    std::fs::remove_dir_all(&path).unwrap();
    h.app.ask_close_files(i, CloseWhich::This);
    assert!(h.app.win.confirm.is_none());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep this");
}

/// A save that fails after its tab was closed is still said.
#[test]
fn a_failed_save_of_a_closed_tab_is_said() {
    use crate::model::{Origin, Request};
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.model.pending.insert(("local".into(), 51), Request { sent: Instant::now(), origin: Origin { win: h.app.win.win_no }, what: Pending::Save { path: "/d/gone.txt".into() } });
    h.app.handle_response("local", json!({"id": 51, "ok": false, "error": "No space left on device"}));
    assert!(h.app.win.toasts.iter().any(|t| t.text == "/d/gone.txt: not saved: No space left on device (its tab was closed: what it had is gone)"));
}

/// A damaged state.json is said at the start, once, not only logged.
#[test]
fn a_damaged_state_is_said() {
    let mut h = crate::testkit::Harness::new(json!({}));
    let state = h.app.model.data.path("state.json");
    std::fs::write(&state, "{\"windows\": [cut short").unwrap();
    // Started again without this one saving on its way out.
    let reopen = |h: &mut crate::testkit::Harness| {
        h.app.model.process.lock = None;
        h.app = App::new_in(h.ctx.clone(), crate::host::DataDir::at(&h.dir));
    };
    reopen(&mut h);
    let said = |h: &crate::testkit::Harness| h.app.win.toasts.iter().any(|t| t.text.starts_with("state.json was damaged"));
    assert!(said(&h));
    assert!(h.app.model.data.path("state.json.bad").exists());
    // Its state saved (as it does while it runs): whole again.
    assert!(h.app.save_state(true));
    reopen(&mut h);
    assert!(!said(&h), "once");
}

/// weft ended on a panic: the next start says so, once, with where.
#[test]
fn a_crash_is_told_at_the_next_start() {
    let mut h = crate::testkit::Harness::new(json!({}));
    let marker = h.app.model.data.path("crashed");
    std::fs::write(&marker, "panicked at src/x.rs:1:1: boom").unwrap();
    h.restart();
    assert!(h.app.win.toasts.iter().any(|t| t.text == "weft ended unexpectedly last time: panicked at src/x.rs:1:1: boom (its log in data/logs says where)"));
    assert!(!marker.exists(), "said once");
}

/// No answer by its deadline (a stuck disk, a stuck agent): the request
/// fails in the window that asked, and the log says so. A folder stops
/// "loading", a save says it failed and the file stays unsaved; what is
/// meant to take long (a git command) waits on; a late answer is only
/// logged, the file still unsaved.
#[test]
fn a_request_without_an_answer_fails_at_its_deadline() {
    use crate::model::{Origin, Request};
    let mut h = crate::testkit::Harness::new(json!({}));
    let long_ago = Instant::now().checked_sub(Duration::from_secs(200)).unwrap();
    let ask = |h: &mut crate::testkit::Harness, id: u64, sent: Instant, what: Pending| {
        h.app.model.pending.insert(("local".into(), id), Request { sent, origin: Origin { win: h.app.win.win_no }, what });
    };
    h.app.model.files.listing.insert(("local".into(), "/d".into()));
    ask(&mut h, 41, long_ago, Pending::List { path: "/d".into() });
    ask(&mut h, 42, long_ago, Pending::GitDone { top: "/d".into(), what: "push".into() });
    ask(&mut h, 43, Instant::now(), Pending::Procs);
    h.app.open_scratch("x", "one".into());
    let i = h.app.win.editor.tabs.len() - 1;
    let f = h.app.tab_doc_mut(i).unwrap();
    (f.host, f.path, f.scratch, f.dirty, f.saving, f.saving_of) = ("local".into(), "/d/a.txt".into(), false, true, true, Some(text_hash("one")));
    ask(&mut h, 44, long_ago, Pending::Save { path: "/d/a.txt".into() });

    h.app.fail_overdue();
    let mut left: Vec<u64> = h.app.model.pending.keys().map(|k| k.1).collect();
    left.sort();
    assert_eq!(left, [42, 43], "a git command and a fresh request wait on");
    assert!(h.app.model.files.listing.is_empty(), "the folder is not loading any more");
    let listed = h.app.model.files.listed.get(&("local".to_string(), "/d".to_string()));
    assert_eq!(listed.and_then(|l| l.error.as_deref()), Some("no answer in 30 s"));
    let f = h.app.tab_doc(i).unwrap();
    assert!(f.dirty && !f.saving, "unsaved, and not saving");
    assert!(h.app.win.toasts.iter().any(|t| t.text == "save failed: no answer in 120 s"));

    h.app.handle_response("local", json!({"id": 44, "ok": true, "mtime": 5.0}));
    assert!(h.app.tab_doc(i).unwrap().dirty, "a late answer changes nothing");
    assert_eq!(h.app.model.overdue.iter().map(|k| k.1).collect::<Vec<_>>(), [41], "answered: forgotten");
    let log = std::fs::read_dir(h.app.model.data.root.join("logs")).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("weft-")).map(|e| std::fs::read_to_string(e.path()).unwrap_or_default()).collect::<String>();
    assert!(log.contains("request 41 [local]: no answer in 30 s, failed"), "{log}");
    assert!(log.contains("request 44 [local]: answered after its deadline (ok: true)"), "{log}");
}

/// The network went away a while (a VPN dropped): the agent ended and
/// its one try again was spent at once. The terminal started again
/// (Enter) gets in: the agent tries again too, and again at the next.
#[test]
fn a_terminal_that_gets_in_again_brings_the_agent_back() {
    let runs = std::env::temp_dir().join(format!("weft-agent-runs-{}", std::process::id()));
    let _ = std::fs::remove_file(&runs);
    let py = crate::testkit::py();
    let agent = format!("open(r'{}', 'a').write('x')", runs.display());
    let shell = "import sys, time\nsys.stdout.write('\\x1b]133;A\\x07$ \\x1b]133;B\\x07')\nsys.stdout.flush()\ntime.sleep(120)\n";
    let mut h = crate::testkit::Harness::new(json!({"profiles": [{"name": "v", "kind": "custom", "pty": [py, "-c", shell], "agent": [py, "-c", agent]}], "session": [{"t": "Pane", "host": "v", "cwd": null}]}));
    let count = || std::fs::read_to_string(&runs).map(|s| s.len()).unwrap_or(0);
    let failed = |h: &crate::testkit::Harness| matches!(h.app.model.conns.get("v").map(|c| &c.status), Some(ConnStatus::Failed(_)));
    assert!(h.wait_for(30.0, |h| failed(h) && h.app.model.panes.values().any(|p| p.seen.1)), "the agent ended, the terminal got in");
    h.frames(10);
    let before = count();
    assert!(before >= 1 && failed(&h));
    let id = h.app.active_pane_id().unwrap();
    for n in 1..=2 {
        h.app.win.actions.push(Action::Restart(id));
        assert!(h.wait_for(30.0, |h| count() > before + n - 1 && failed(h)), "start {n}: the agent tried again ({} runs)", count());
    }
    let _ = std::fs::remove_file(&runs);
}

/// A file renamed while its save is on its way: the answer still finds
/// it (it stayed "saving" for good, and a later "Save and close" waited
/// on it for ever).
#[test]
fn a_save_finds_its_file_after_a_rename() {
    let mut h = crate::testkit::Harness::new(json!({}));
    h.app.open_scratch("x", "text".into());
    let f = h.app.tab_doc_mut(h.app.win.editor.tabs.len() - 1).unwrap();
    (f.host, f.path, f.scratch, f.saving, f.dirty) = ("local".into(), "/d/old.txt".into(), false, true, true);
    h.app.model.pending.insert(("local".into(), 9), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Save { path: "/d/old.txt".into() } });
    h.app.file_renamed("local", "/d/old.txt", "/d/new.txt");
    h.app.handle_response("local", json!({"id": 9, "ok": true, "mtime": 5.0}));
    let f = h.app.tab_doc(h.app.win.editor.tabs.len() - 1).unwrap();
    assert_eq!((f.path.as_str(), f.saving, f.dirty), ("/d/new.txt", false, false));
    // A folder renamed: what is under it follows too.
    h.app.model.pending.insert(("local".into(), 10), crate::model::Request { sent: Instant::now(), origin: crate::model::Origin { win: 0 }, what: Pending::Save { path: "/d/new.txt".into() } });
    h.app.file_renamed("local", "/d", "/e");
    assert_eq!(h.app.model.docs[h.app.win.editor.tabs.last().unwrap().doc].path, "/e/new.txt");
    assert!(matches!(h.app.model.pending.get(&("local".to_string(), 10)), Some(crate::model::Request { what: Pending::Save { path }, .. }) if path == "/e/new.txt"));
}

#[test]
fn memo_list_newest_first_with_titles() {
    let d = std::env::temp_dir().join(format!("weft-memos-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("memo-1.md"), "# 회의 메모\n\n결정: 금요일 배포\n").unwrap();
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(d.join("memo-2.md"), "- [ ] buy milk\n- [ ] eggs\n").unwrap();
    std::fs::write(d.join("notes.txt"), "not a memo").unwrap();
    let list = read_memos(&d.display().to_string());
    let got: Vec<(&str, &str)> = list.iter().map(|m| (m.title.as_str(), m.preview.as_str())).collect();
    assert_eq!(got, [("[ ] buy milk", "- [ ] eggs"), ("회의 메모", "결정: 금요일 배포")]);
    assert!(list[0].path.ends_with("memo-2.md") && list[0].modified >= list[1].modified);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn paths() {
    assert_eq!(join("/a", "b"), "/a/b");
    assert_eq!(join("/", "b"), "/b");
    assert_eq!(parent("/a/b"), "/a");
    assert_eq!(parent("/a"), "/");
    assert_eq!(parent("C:/Users"), "C:/");
}

#[test]
fn completion_lcp_then_cycle() {
    let mut c = Composer::new("cat sr".into());
    c.token_start = 4;
    c.cands = vec!["src/".into(), "srv.txt".into()];
    apply_completion(&mut c);
    assert_eq!(c.text, "cat sr");
    c.cand_idx = 1;
    apply_completion(&mut c);
    assert_eq!(c.text, "cat srv.txt");
    c.cand_idx = 0;
    apply_completion(&mut c);
    assert_eq!(c.text, "cat src/");
    let mut c = Composer::new("vim ma".into());
    c.token_start = 4;
    c.cands = vec!["main.rs".into()];
    apply_completion(&mut c);
    assert_eq!(c.text, "vim main.rs ");
}

#[test]
fn layout_split_and_remove() {
    let mut n = Node::Leaf(1);
    assert!(n.split_leaf(1, 2, true));
    assert!(n.split_leaf(2, 3, false));
    let mut v = Vec::new();
    n.leaves(&mut v);
    assert_eq!(v, vec![1, 2, 3]);
    let n = n.remove(2).unwrap();
    let mut v = Vec::new();
    n.leaves(&mut v);
    assert_eq!(v, vec![1, 3]);
}
